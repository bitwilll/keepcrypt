//! The log's checkpoint: a C2SP tlog-checkpoint (origin, size, root in base64) as a C2SP signed note
//! with one Ed25519 signature line, whose key name is the origin. The key id is
//! SHA-256(name || 0x0A || 0x01 || public key)[..4].

use base64ct::{Base64, Encoding};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::{Error, Hash, array};

const DASH: &str = "\u{2014} ";
/// The longest checkpoint any of our tools reads.
pub const MAX_BYTES: usize = 1024;

/// A log's origin, `<registry host>/log`: the checkpoint's first line and its key's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin(String);

impl Origin {
    /// A host of lowercase letters, digits, dots and dashes (and a port, for a test registry), then
    /// `/log`.
    pub fn new(text: &str) -> Result<Self, Error> {
        let Some(host) = text.strip_suffix("/log") else {
            return Err(Error::BadOrigin);
        };
        let allowed = |b: u8| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b':');
        if host.is_empty() || host.len() > 253 || !host.bytes().all(allowed) {
            return Err(Error::BadOrigin);
        }
        Ok(Self(text.to_owned()))
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A tree head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checkpoint {
    pub size: u64,
    pub root: Hash,
}

impl Checkpoint {
    /// The note text the registry key signs: three lines, each with its newline.
    pub fn text(&self, origin: &Origin) -> Result<String, Error> {
        let mut buffer = [0u8; 44];
        Ok(format!(
            "{}\n{}\n{}\n",
            origin.0,
            self.size,
            base64(&self.root, &mut buffer)?
        ))
    }

    /// Reads a note text: exactly what `text` writes for this origin, or `BadCheckpoint`.
    pub fn parse(text: &str, origin: &Origin) -> Result<Self, Error> {
        let mut lines = text.split('\n');
        let (Some(_), Some(size), Some(root)) = (lines.next(), lines.next(), lines.next()) else {
            return Err(Error::BadCheckpoint);
        };
        let Ok(size) = size.parse::<u64>() else {
            return Err(Error::BadCheckpoint);
        };
        let mut hash = [0u8; 32];
        match Base64::decode(root, &mut hash) {
            Ok(bytes) if bytes.len() == 32 => {}
            _ => return Err(Error::BadCheckpoint),
        }
        let checkpoint = Self { size, root: hash };
        if checkpoint.text(origin)? != text {
            return Err(Error::BadCheckpoint);
        }
        Ok(checkpoint)
    }
}

fn base64<'a>(bytes: &[u8], buffer: &'a mut [u8]) -> Result<&'a str, Error> {
    match Base64::encode(bytes, buffer) {
        Ok(text) => Ok(text),
        Err(_) => Err(Error::BadCheckpoint),
    }
}

/// The signature line's key id.
pub fn key_id(name: &str, key: &VerifyingKey) -> [u8; 4] {
    let digest: Hash = Sha256::new()
        .chain_update(name.as_bytes())
        .chain_update([0x0a, 0x01])
        .chain_update(key.as_bytes())
        .finalize()
        .into();
    array(&digest[..4])
}

/// The signed note: the text, an empty line, and the one signature line.
pub fn signed(
    text: &str,
    name: &str,
    key: &VerifyingKey,
    signature: &[u8; 64],
) -> Result<String, Error> {
    let mut raw = [0u8; 68];
    raw[..4].copy_from_slice(&key_id(name, key));
    raw[4..].copy_from_slice(signature);
    let mut buffer = [0u8; 92];
    Ok(format!(
        "{text}\n{DASH}{name} {}\n",
        base64(&raw, &mut buffer)?
    ))
}

/// The text of a note with exactly one signature, by `key` under `name`.
pub fn verify<'a>(note: &'a str, name: &str, key: &VerifyingKey) -> Result<&'a str, Error> {
    let Some(cut) = note.rfind("\n\n") else {
        return Err(Error::BadCheckpoint);
    };
    let (text, line) = (&note[..=cut], &note[cut + 2..]);
    let Some(encoded) = line
        .strip_prefix(DASH)
        .and_then(|rest| rest.strip_prefix(name))
        .and_then(|rest| rest.strip_prefix(' '))
        .and_then(|rest| rest.strip_suffix('\n'))
    else {
        return Err(Error::BadCheckpoint);
    };
    let mut raw = [0u8; 68];
    match Base64::decode(encoded, &mut raw) {
        Ok(bytes) if bytes.len() == 68 => {}
        _ => return Err(Error::BadCheckpoint),
    }
    if raw[..4] != key_id(name, key) {
        return Err(Error::BadSignature);
    }
    let signature = Signature::from_bytes(&array(&raw[4..]));
    if key.verify_strict(text.as_bytes(), &signature).is_err() {
        return Err(Error::BadSignature);
    }
    Ok(text)
}

/// Checks a signed checkpoint of `origin`'s log.
pub fn verify_checkpoint(
    note: &str,
    origin: &Origin,
    key: &VerifyingKey,
) -> Result<Checkpoint, Error> {
    Checkpoint::parse(verify(note, origin.as_str(), key)?, origin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    // The published example of Go's golang.org/x/mod/sumdb/note, which C2SP signed-note describes:
    // the key id and the signature of an implementation that is not ours.
    #[test]
    fn the_sumdb_example_note() {
        let mut raw = [0u8; 33];
        let decoded = Base64::decode("ARpc2QcUPDhMQegwxbzhKqiBfsVkmqq/LDE4izWy10TW", &mut raw)
            .map(<[u8]>::len);
        assert_eq!(decoded, Ok(33));
        assert_eq!(raw[0], 1);
        let key = crate::public_key(&array(&raw[1..])).expect("a key");
        assert_eq!(key_id("PeterNeumann", &key), [0xc7, 0x4f, 0x20, 0xa3]);
        let text = "If you think cryptography is the answer to your problem,\n\
                    then you don't know what your problem is.\n";
        let note = format!(
            "{text}\n\u{2014} PeterNeumann x08go/ZJkuBS9UG/SffcvIAQxVBtiFupLLr8pAcElZInNIuGUgYN1FFYC2pZSNXgKvqfqdngotpRZb6KE6RyyBwJnAM=\n"
        );
        assert_eq!(verify(&note, "PeterNeumann", &key), Ok(text));
        assert_eq!(
            verify(&note.replace("answer", "Answer"), "PeterNeumann", &key),
            Err(Error::BadSignature)
        );
    }

    #[test]
    fn checkpoints_are_read_strictly() {
        let key = SigningKey::from_bytes(&[3; 32]);
        let public = key.verifying_key();
        let origin = Origin::new("registry.example/log").expect("an origin");
        let checkpoint = Checkpoint {
            size: 7,
            root: [0xab; 32],
        };
        let text = checkpoint.text(&origin).expect("text");
        assert_eq!(
            text,
            "registry.example/log\n7\nq6urq6urq6urq6urq6urq6urq6urq6urq6urq6urq6s=\n"
        );
        let sign = |text: &str, name: &str| {
            signed(text, name, &public, &key.sign(text.as_bytes()).to_bytes()).expect("a note")
        };
        let note = sign(&text, origin.as_str());
        assert!(note.len() < MAX_BYTES);
        assert_eq!(verify_checkpoint(&note, &origin, &public), Ok(checkpoint));
        // Each of these is signed, and still not a checkpoint of this log.
        for bad in [
            text.replace("\n7\n", "\n07\n"),
            text.replace("\n7\n", "\n+7\n"),
            text.replace("\n7\n", "\n-7\n"),
            text.replace("q6s=", "q6t="),
            text.replace("q6s=", "q6s"),
            text.replace("registry.example", "other.example"),
            format!("{text}extension\n"),
            text.trim_end().to_owned(),
            "registry.example/log\n7\n".to_owned(),
        ] {
            assert!(
                verify_checkpoint(&sign(&bad, origin.as_str()), &origin, &public).is_err(),
                "{bad:?}"
            );
        }
        // Another name, another key, a second signature, a missing or extra byte.
        let other = SigningKey::from_bytes(&[4; 32]).verifying_key();
        assert!(verify_checkpoint(&sign(&text, "other/log"), &origin, &public).is_err());
        assert!(verify_checkpoint(&note, &origin, &other).is_err());
        let line = note.lines().last().expect("a line");
        assert!(verify_checkpoint(&format!("{note}{line}\n"), &origin, &public).is_err());
        for at in 0..note.len() {
            if note.is_char_boundary(at) {
                assert!(
                    verify_checkpoint(&note[..at], &origin, &public).is_err(),
                    "{at}"
                );
            }
        }
        assert!(verify_checkpoint(&format!("{note}\n"), &origin, &public).is_err());
    }

    #[test]
    fn origins() {
        for good in ["registry.example/log", "127.0.0.1:8080/log", "a/log"] {
            assert_eq!(Origin::new(good).as_ref().map(Origin::as_str), Ok(good));
        }
        for bad in [
            "",
            "/log",
            "registry.example",
            "registry.example/log/",
            "Registry.example/log",
            "registry example/log",
            "a+b/log",
            "https://registry.example/log",
            "a\n/log",
        ] {
            assert_eq!(Origin::new(bad), Err(Error::BadOrigin), "{bad:?}");
        }
    }
}
