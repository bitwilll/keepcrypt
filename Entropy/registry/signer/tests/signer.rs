//! The signer on exports made here with the test registry seed. No key file is committed: each test
//! writes its own into a fresh temporary directory.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use base64ct::{Base64, Encoding};
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use kcr_core::log::Head;
use kcr_core::merkle::Entry;
use kcr_core::note::{self, Checkpoint, Origin};
use kcr_core::snapshot::{self, Header};
use kcr_core::{Day, Error as CoreError, Hash, rotate as statement};
use kcr_signer::{Error, Last, parse_key, read_key, rotate, sign};
use sha2::{Digest, Sha256};

fn seed(label: &str) -> [u8; 32] {
    Sha256::digest(label.as_bytes()).into()
}

fn test_key() -> SigningKey {
    SigningKey::from_bytes(&seed("KCE/test/registry-key/v1"))
}

fn pem(seed: &[u8; 32]) -> String {
    let mut der = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend(seed);
    let mut buffer = [0u8; 64];
    let text = Base64::encode(&der, &mut buffer).expect("64 characters");
    format!("-----BEGIN PRIVATE KEY-----\n{text}\n-----END PRIVATE KEY-----\n")
}

/// A fresh directory, removed at the end.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("kcr-signer-{}-{n}", std::process::id()));
        std::fs::create_dir(&path).expect("a fresh directory");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("removed");
    }
}

fn origin() -> Origin {
    Origin::new("registry.test/log").expect("an origin")
}

fn root(n: u64) -> Hash {
    let mut head = Head::default();
    for i in 0..n {
        head.push([i as u8; 32]);
    }
    head.root()
}

fn entries(counts: &[u16]) -> Vec<Entry> {
    let tags = 1..;
    tags.zip(counts)
        .map(|(tag, count)| snapshot::entry(&[tag; 16], *count))
        .collect()
}

/// An export of the given counts; `size` is its checkpoint's.
fn export(dir: &Path, number: u64, day: u32, counts: &[u16], size: u64) {
    let entries = entries(counts);
    let day = Day::new(day).expect("a date");
    let mut file = Header::of_body(number, day, &entries)
        .expect("a header")
        .encode()
        .to_vec();
    file.extend(entries.as_flattened());
    let text = Checkpoint {
        size,
        root: root(size),
    }
    .text(&origin())
    .expect("text");
    std::fs::create_dir(dir).expect("a directory");
    std::fs::write(dir.join("unsigned.kcr"), file).expect("written");
    std::fs::write(dir.join("unsigned.checkpoint"), text).expect("written");
}

fn last(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    (dir.join(name), dir.join("checkpoint"))
}

fn sign_after(dir: &Dir, input: &str, out: &str, before: &str, day: &str) -> Result<(), Error> {
    let (snapshot, checkpoint) = last(&dir.join(before), &format!("keepcrypt-registry-{day}.kcr"));
    let last = Last {
        snapshot: &snapshot,
        checkpoint: &checkpoint,
        key: test_key().verifying_key(),
    };
    sign(
        &test_key(),
        &origin(),
        &dir.join(input),
        &dir.join(out),
        Some(last),
    )
}

#[test]
fn keys_are_read_strictly() {
    let seed = seed("KCE/test/registry-key/v1");
    let good = pem(&seed);
    assert_eq!(good.len(), 119);
    assert_eq!(
        parse_key(good.as_bytes()).map(|k| k.verifying_key()),
        Ok(test_key().verifying_key())
    );
    let body = &good[28..92];
    let wrong_oid = good.replace("MC4CAQAwBQYDK2Vw", "MC4CAQAwBQYDK2Vx");
    assert_ne!(wrong_oid, good);
    for bad in [
        String::new(),
        good.trim_end().to_owned(),
        format!("{good}\n"),
        format!("\n{good}"),
        good.replace('\n', "\r\n"),
        good.replace("PRIVATE KEY", "ENCRYPTED PRIVATE KEY"),
        good.replace(body, &body[..60]),
        good.replace(body, &format!("{}\n{}", &body[..32], &body[33..])),
        good.replace(body, &format!("{}====", &body[..60])),
        wrong_oid,
        good.replacen("MC4C", "MC8C", 1),
    ] {
        assert!(
            matches!(parse_key(bad.as_bytes()), Err(Error::BadKeyFile)),
            "{bad:?}"
        );
    }
    let dir = Dir::new();
    let path = dir.join("key.pem");
    std::fs::write(&path, &good).expect("written");
    assert!(read_key(&path).is_ok());
    std::fs::write(&path, format!("{good}{good}")).expect("written");
    assert!(matches!(read_key(&path), Err(Error::BadKeyFile)));
    assert!(matches!(read_key(&dir.join("none")), Err(Error::Read)));
}

#[test]
fn a_chain_of_signed_days_passes_the_devices_verifier() {
    let dir = Dir::new();
    export(&dir.join("in1"), 1, 20261129, &[1, 2], 3);
    sign(
        &test_key(),
        &origin(),
        &dir.join("in1"),
        &dir.join("out1"),
        None,
    )
    .expect("signed");
    export(&dir.join("in2"), 5, 20261130, &[1, 2, 65_535], 65_538);
    sign_after(&dir, "in2", "out2", "out1", "2026-11-29").expect("signed");
    let file = std::fs::read(dir.join("out2").join("keepcrypt-registry-2026-11-30.kcr"))
        .expect("the file");
    let device = keepcrypt_core::verify_snapshot(&file).expect("the device's verifier");
    assert_eq!((device.number(), device.entry_count()), (5, 3));
    let text = std::fs::read_to_string(dir.join("out2").join("checkpoint")).expect("the note");
    let checkpoint = note::verify_checkpoint(&text, &origin(), &test_key().verifying_key());
    assert_eq!(
        checkpoint,
        Ok(Checkpoint {
            size: 65_538,
            root: root(65_538)
        })
    );
    // Signing the same export twice gives the same bytes: Ed25519 draws nothing.
    sign_after(&dir, "in2", "out3", "out1", "2026-11-29").expect("signed");
    let again = std::fs::read(dir.join("out3").join("keepcrypt-registry-2026-11-30.kcr"))
        .expect("the file");
    assert_eq!(again, file);
}

#[test]
fn refuses_what_does_not_come_after_the_last() {
    let dir = Dir::new();
    export(&dir.join("in1"), 4, 20261129, &[1, 2], 3);
    sign(
        &test_key(),
        &origin(),
        &dir.join("in1"),
        &dir.join("out1"),
        None,
    )
    .expect("signed");
    for (name, number, day, counts, size, want) in [
        ("a", 4, 20261130, &[1u16, 2][..], 3, Error::OldNumber),
        ("b", 3, 20261130, &[1, 2], 3, Error::OldNumber),
        ("c", 5, 20261129, &[1, 2], 3, Error::OldDay),
        ("d", 5, 20261128, &[1, 2], 3, Error::OldDay),
        ("e", 5, 20261130, &[1, 1], 2, Error::OldLog),
        ("f", 5, 20261130, &[1, 2], 4, Error::CountsMismatch),
    ] {
        export(&dir.join(name), number, day, counts, size);
        let out = format!("{name}-out");
        assert_eq!(
            sign_after(&dir, name, &out, "out1", "2026-11-29"),
            Err(want),
            "{name}"
        );
        assert!(!dir.join(&out).exists(), "{name}");
    }
    // The same size with another root.
    export(&dir.join("g"), 5, 20261130, &[1, 2], 3);
    let other = Checkpoint {
        size: 3,
        root: [9; 32],
    }
    .text(&origin())
    .expect("text");
    std::fs::write(dir.join("g").join("unsigned.checkpoint"), other).expect("written");
    assert_eq!(
        sign_after(&dir, "g", "g-out", "out1", "2026-11-29"),
        Err(Error::OldLog)
    );
    // A last file signed by another key, or changed.
    export(&dir.join("h"), 5, 20261130, &[1, 2], 3);
    let (snapshot_path, checkpoint_path) =
        last(&dir.join("out1"), "keepcrypt-registry-2026-11-29.kcr");
    let run = |key: VerifyingKey, checkpoint: &Path| {
        let last = Last {
            snapshot: &snapshot_path,
            checkpoint,
            key,
        };
        sign(
            &test_key(),
            &origin(),
            &dir.join("h"),
            &dir.join("h-out"),
            Some(last),
        )
    };
    let other_key = SigningKey::from_bytes(&seed("KCE/test/other-key/v1"));
    assert_eq!(
        run(other_key.verifying_key(), &checkpoint_path),
        Err(Error::Last(CoreError::BadSignature))
    );
    let forged = dir.join("forged");
    let text = Checkpoint {
        size: 2,
        root: root(2),
    }
    .text(&origin())
    .expect("text");
    let note = note::signed(
        &text,
        "registry.test/log",
        &test_key().verifying_key(),
        &test_key().sign(text.as_bytes()).to_bytes(),
    );
    std::fs::write(&forged, note.expect("a note")).expect("written");
    assert_eq!(
        run(test_key().verifying_key(), &forged),
        Err(Error::Last(CoreError::LogMismatch))
    );
    // After a rotation the last files carry the old key, named by the operator.
    let last = Last {
        snapshot: &snapshot_path,
        checkpoint: &checkpoint_path,
        key: test_key().verifying_key(),
    };
    sign(
        &other_key,
        &origin(),
        &dir.join("h"),
        &dir.join("h-out"),
        Some(last),
    )
    .expect("signed");
}

#[test]
fn refuses_a_wrong_export_and_never_overwrites() {
    let dir = Dir::new();
    export(&dir.join("in"), 1, 20261129, &[1, 2], 3);
    let good = std::fs::read(dir.join("in").join("unsigned.kcr")).expect("the export");
    let run = |bytes: &[u8]| {
        std::fs::write(dir.join("in").join("unsigned.kcr"), bytes).expect("written");
        let result = sign(
            &test_key(),
            &origin(),
            &dir.join("in"),
            &dir.join("out"),
            None,
        );
        assert_eq!(result.is_ok(), dir.join("out").exists());
        result
    };
    // A bit of every byte of the header and the body but the number and the date, which the last
    // signed files check.
    for byte in (0..good.len()).filter(|byte| !(6..18).contains(byte)) {
        let bit = 8 * byte + byte % 8;
        let mut flipped = good.clone();
        flipped[bit / 8] ^= 1 << (bit % 8);
        assert!(matches!(run(&flipped), Err(Error::Export(_))), "bit {bit}");
    }
    for len in [0, 57, 58, good.len() - 1] {
        assert!(matches!(run(&good[..len]), Err(Error::Export(_))), "{len}");
    }
    let mut longer = good.clone();
    longer.push(0);
    assert_eq!(run(&longer), Err(Error::Export(CoreError::BadLength)));
    let mut date = good.clone();
    date[14..18].copy_from_slice(&20260229u32.to_be_bytes());
    assert_eq!(run(&date), Err(Error::Export(CoreError::BadDate)));
    // Another log's checkpoint.
    let elsewhere = Origin::new("other.test/log").expect("an origin");
    let result = sign(
        &test_key(),
        &elsewhere,
        &dir.join("in"),
        &dir.join("out"),
        None,
    );
    assert!(matches!(result, Err(Error::Export(_))));
    assert_eq!(run(&good), Ok(()));
    assert_eq!(
        sign(
            &test_key(),
            &origin(),
            &dir.join("in"),
            &dir.join("out"),
            None
        ),
        Err(Error::Write)
    );
}

#[test]
fn rotation_statements() {
    let dir = Dir::new();
    let new = SigningKey::from_bytes(&seed("KCE/test/other-key/v1")).verifying_key();
    let day = Day::new(20261129).expect("a date");
    let out = dir.join("statement");
    rotate(&test_key(), &new, day, &out).expect("written");
    let bytes = std::fs::read(&out).expect("the statement");
    assert_eq!(bytes.len(), 154);
    assert_eq!(&bytes[..22], b"KCE/v1/registry-rotate");
    assert_eq!(
        statement::verify(&bytes, &test_key().verifying_key()),
        Ok((new, day))
    );
    assert_eq!(rotate(&test_key(), &new, day, &out), Err(Error::Write));
    assert_eq!(
        rotate(
            &test_key(),
            &test_key().verifying_key(),
            day,
            &dir.join("same")
        ),
        Err(Error::Rotation(CoreError::BadRotation))
    );
}

#[test]
fn the_command() {
    let dir = Dir::new();
    let key = dir.join("key.pem");
    std::fs::write(&key, pem(&seed("KCE/test/registry-key/v1"))).expect("written");
    let run = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kcr-signer"))
            .args(arguments)
            .current_dir(&dir.0)
            .output()
            .expect("it runs")
    };
    let public = run(&["public", "--key", "key.pem"]);
    assert!(public.status.success());
    assert_eq!(
        public.stdout,
        b"42e9fa0e206d4bdf410f987ac7ded54fb02fb49ef277cc425d5fdfdb72c3b94b\n"
    );
    export(&dir.join("in"), 1, 20261129, &[1], 1);
    let base = [
        "sign",
        "--key",
        "key.pem",
        "--origin",
        "registry.test/log",
        "--in",
        "in",
        "--out",
        "out",
    ];
    let with = |more: &[&str]| run(&[&base[..], more].concat());
    // Neither --first nor the last files: refused, so a first snapshot is never signed by mistake.
    assert!(!with(&[]).status.success());
    assert!(
        !with(&["--first", "--last-snapshot", "x", "--last-checkpoint", "y"])
            .status
            .success()
    );
    assert!(!with(&["--first", "--first"]).status.success());
    assert!(!with(&["--first", "--force"]).status.success());
    assert!(!dir.join("out").exists());
    let signed = with(&["--first"]);
    assert!(signed.status.success() && signed.stdout.is_empty() && signed.stderr.is_empty());
    assert!(
        dir.join("out")
            .join("keepcrypt-registry-2026-11-29.kcr")
            .exists()
    );
    let secret = pem(&seed("KCE/test/registry-key/v1"));
    for bad in [
        &["public", "--key", "in"][..],
        &["public"],
        &[],
        &["keygen"],
        &["public", "--key", "/dev/null"],
    ] {
        let output = run(bad);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let shown = String::from_utf8(output.stderr).expect("text");
        assert!(
            !shown.contains(&secret[28..92]) && !shown.contains("/dev/null"),
            "{shown}"
        );
    }
    let other = kcr_core::to_hex(
        &SigningKey::from_bytes(&seed("KCE/test/other-key/v1"))
            .verifying_key()
            .to_bytes(),
    );
    assert!(
        run(&[
            "rotate", "--key", "key.pem", "--new", &other, "--day", "20261129", "--out", "r"
        ])
        .status
        .success()
    );
    assert!(
        !run(&[
            "rotate", "--key", "key.pem", "--new", &other, "--day", "20260229", "--out", "s"
        ])
        .status
        .success()
    );
}
