//! A registration's proof of work (registry/README.md): SHA-256("KCE/v1/register-pow" || day as 4
//! bytes || the code's 26 characters || the 8-byte nonce) has at least 20 leading zero bits. Its
//! first 16 bytes are the replay record.

use sha2::{Digest, Sha256};

use crate::{Day, Hash, SealCode};

const DOMAIN: &[u8] = b"KCE/v1/register-pow";
/// Leading zero bits required.
pub const ZERO_BITS: u32 = 20;

/// The replay record of a sufficient proof of work, or None.
pub fn check(day: Day, code: &SealCode, nonce: [u8; 8]) -> Option<[u8; 16]> {
    let digest = digest(day, code, nonce);
    sufficient(&digest).then(|| crate::array(&digest[..16]))
}

fn digest(day: Day, code: &SealCode, nonce: [u8; 8]) -> Hash {
    Sha256::new()
        .chain_update(DOMAIN)
        .chain_update(day.get().to_be_bytes())
        .chain_update(code.as_ascii())
        .chain_update(nonce)
        .finalize()
        .into()
}

fn sufficient(digest: &Hash) -> bool {
    u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]).leading_zeros() >= ZERO_BITS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boundary_is_20_bits() {
        let mut d = [0xffu8; 32];
        for (first, ok) in [
            ([0x00, 0x00, 0x0f, 0xff], true),
            ([0x00, 0x00, 0x10, 0x00], false),
            ([0x00, 0x00, 0x00, 0x00], true),
            ([0x00, 0x01, 0x00, 0x00], false),
        ] {
            d[..4].copy_from_slice(&first);
            assert_eq!(sufficient(&d), ok, "{first:02x?}");
        }
    }

    // The digest's exact bytes, against a SHA-256 over one hand-built buffer, and the bindings: the
    // day, the code and the nonce each change it.
    #[test]
    fn the_exact_bytes() {
        let code = |text: &[u8]| SealCode::parse(text).expect("canonical");
        let a = code(b"JXP3RDXYACJZ1NAX3RGQDJCJJN");
        let day = Day::new(20261129).expect("a date");
        let mut message = b"KCE/v1/register-pow".to_vec();
        message.extend([0x01, 0x35, 0x29, 0x09]);
        message.extend(b"JXP3RDXYACJZ1NAX3RGQDJCJJN");
        message.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(message.len(), 57);
        let nonce = [1, 2, 3, 4, 5, 6, 7, 8];
        let want: Hash = Sha256::digest(&message).into();
        assert_eq!(digest(day, &a, nonce), want);
        assert_ne!(digest(Day::new(20261130).expect("a date"), &a, nonce), want);
        assert_ne!(
            digest(day, &code(b"JXP3RDXYACJZ1NAX3RGQDJCJJM"), nonce),
            want
        );
        assert_ne!(digest(day, &a, [0; 8]), want);
    }

    #[test]
    fn a_found_nonce_passes_and_binds_the_day() {
        let code = SealCode::parse(b"JXP3RDXYACJZ1NAX3RGQDJCJJN").expect("canonical");
        let day = Day::new(20261129).expect("a date");
        let mut nonce = 0u64;
        let record = loop {
            if let Some(record) = check(day, &code, nonce.to_be_bytes()) {
                break record;
            }
            nonce += 1;
        };
        assert_eq!(record[..], digest(day, &code, nonce.to_be_bytes())[..16]);
        assert_eq!(record[..2], [0, 0]);
        assert_eq!(
            check(
                Day::new(20261128).expect("a date"),
                &code,
                nonce.to_be_bytes()
            ),
            None
        );
    }
}
