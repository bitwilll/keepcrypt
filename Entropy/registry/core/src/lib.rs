//! The registry's formats (registry/README.md; docs/seal-watchonly-braille.md, "Registry service
//! spec"). No network, no clock, no files, no randomness.
//!
//! - `code`: a seal code in its canonical form, and its tag T.
//! - `day`: a real UTC date as the decimal number YYYYMMDD.
//! - `merkle`, `snapshot`, `proof`: the bucket tree, KCR1 and KCP1.
//! - `log`, `note`: the RFC 6962 log, its C2SP tiles, and the signed checkpoint.
//! - `pow`: the proof of work. `rotate`: the key rotation statement.
#![forbid(unsafe_code)]

pub mod code;
pub mod day;
pub mod error;
pub mod log;
pub mod merkle;
pub mod note;
pub mod pow;
pub mod proof;
pub mod rotate;
pub mod snapshot;

pub use code::{SealCode, Tag};
pub use day::Day;
pub use error::Error;

use ed25519_dalek::VerifyingKey;

/// A SHA-256 digest.
pub type Hash = [u8; 32];

/// `N` bytes copied from a slice the caller has cut to exactly `N`.
pub(crate) fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    out.copy_from_slice(bytes);
    out
}

/// A registry public key: a point, and not a weak (small-order) one.
pub fn public_key(bytes: &[u8; 32]) -> Result<VerifyingKey, Error> {
    match VerifyingKey::from_bytes(bytes) {
        Ok(key) if !key.is_weak() => Ok(key),
        _ => Err(Error::BadKey),
    }
}

/// A registry public key from its 64 lowercase hex digits.
pub fn public_key_from_hex(text: &str) -> Result<VerifyingKey, Error> {
    public_key(&hex::<32>(text.as_bytes()).ok_or(Error::BadKey)?)
}

/// Exactly `N` bytes from `2 * N` lowercase hex digits.
pub fn hex<const N: usize>(text: &[u8]) -> Option<[u8; N]> {
    let (pairs, rest) = text.as_chunks::<2>();
    if !rest.is_empty() || pairs.len() != N {
        return None;
    }
    let mut out = [0u8; N];
    for (byte, &[high, low]) in out.iter_mut().zip(pairs) {
        *byte = hex_digit(high)? << 4 | hex_digit(low)?;
    }
    Some(out)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// A key as 64 lowercase hex digits.
pub fn to_hex(bytes: &[u8; 32]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_is_strict() {
        assert_eq!(hex::<2>(b"0aff"), Some([0x0a, 0xff]));
        for bad in ["0aF0", "0a", "0aff0", "0aff00", "0g00", " aff", ""] {
            assert_eq!(hex::<2>(bad.as_bytes()), None, "{bad}");
        }
        assert_eq!(to_hex(&[0x0a; 32]), "0a".repeat(32));
    }

    #[test]
    fn weak_and_undecodable_keys_are_refused() {
        let mut identity = [0u8; 32];
        identity[0] = 1;
        assert_eq!(public_key(&identity), Err(Error::BadKey));
        let mut off_curve = [0u8; 32];
        off_curve[0] = 2;
        assert_eq!(public_key(&off_curve), Err(Error::BadKey));
    }
}
