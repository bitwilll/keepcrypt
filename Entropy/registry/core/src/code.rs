//! Seal codes and tags. A code is 26 Crockford base32 characters, uppercase, no dashes: 130 bits
//! exactly, so there are no spare bits, and the one canonical form is the one the device hashes.
//! Crockford's reading aids (lowercase, O, I, L, U) are refused, never corrected.

use sha2::digest::zeroize::Zeroizing;
use sha2::{Digest, Sha256};

use crate::error::Error;

/// Characters in a seal code.
pub const CODE_CHARS: usize = 26;
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const TAG_DOMAIN: &[u8] = b"KCE/v1/seal-tag";

/// A canonical seal code: wiped on drop, and it cannot be printed, compared or copied.
pub struct SealCode(Zeroizing<[u8; CODE_CHARS]>);

impl SealCode {
    /// Exactly the canonical form, or `BadCode`.
    pub fn parse(text: &[u8]) -> Result<Self, Error> {
        if text.len() != CODE_CHARS {
            return Err(Error::BadCode);
        }
        let mut code = Self(Zeroizing::new([0; CODE_CHARS]));
        for (to, from) in code.0.iter_mut().zip(text) {
            if !ALPHABET.contains(from) {
                return Err(Error::BadCode);
            }
            *to = *from;
        }
        Ok(code)
    }

    /// T = SHA-256("KCE/v1/seal-tag" || the 26 characters).
    pub fn tag(&self) -> Tag {
        Tag(Sha256::new()
            .chain_update(TAG_DOMAIN)
            .chain_update(self.as_ascii())
            .finalize()
            .into())
    }

    pub(crate) fn as_ascii(&self) -> &[u8; CODE_CHARS] {
        &self.0
    }
}

/// A seal tag T. Public.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tag(pub [u8; 32]);

impl Tag {
    /// T[0..16], what a snapshot holds.
    pub fn short(&self) -> [u8; 16] {
        crate::array(&self.0[..16])
    }

    /// The tag's bucket: its first 20 bits.
    pub fn bucket(&self) -> u32 {
        crate::merkle::bucket_of(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "JXP3RDXYACJZ1NAX3RGQDJCJJN";

    #[test]
    fn only_the_canonical_form() {
        assert!(SealCode::parse(CODE.as_bytes()).is_ok());
        let bad = [
            "".to_owned(),
            CODE[..25].to_owned(),
            format!("{CODE}0"),
            CODE.to_ascii_lowercase(),
            "JXP3R-DXYAC-JZ1NA-X3RGQ-DJCJJN".to_owned(),
            format!(" {}", &CODE[1..]),
            CODE.replace('0', "O").replace('1', "I"),
            CODE.replace('1', "L"),
            format!("U{}", &CODE[1..]),
            format!("\u{e9}{}", &CODE[2..]),
            format!("{}\n", &CODE[..25]),
        ];
        for text in bad {
            assert!(SealCode::parse(text.as_bytes()).is_err(), "{text:?}");
        }
        // Every byte value in the last place: exactly the 32 symbols, and 32 different tags.
        let mut tags = Vec::new();
        for byte in 0..=u8::MAX {
            let mut text = CODE.as_bytes().to_vec();
            text[25] = byte;
            match SealCode::parse(&text) {
                Ok(code) => tags.push(code.tag()),
                Err(error) => assert_eq!(error, Error::BadCode),
            }
        }
        tags.sort();
        tags.dedup();
        assert_eq!(tags.len(), 32);
    }

    #[test]
    fn the_seal_vector() {
        let Ok(code) = SealCode::parse(CODE.as_bytes()) else {
            panic!("canonical");
        };
        let tag = code.tag();
        assert_eq!(
            crate::to_hex(&tag.0),
            "2b8103c8dd64611df5c8c28b8fbf864a1005372f5da06a5777f92708ce79cb5c"
        );
        assert_eq!(tag.bucket(), 0x2b810);
        assert_eq!(tag.short(), tag.0[..16]);
    }
}
