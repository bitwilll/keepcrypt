//! The key rotation statement (registry/README.md, "Rotation"): "KCE/v1/registry-rotate" || the old
//! public key || the new public key || day as 4 bytes, then the old key's Ed25519 signature over
//! those bytes: 154 bytes in all.

use ed25519_dalek::{Signature, VerifyingKey};

use crate::{Day, Error, array, public_key};

const DOMAIN: &[u8; 22] = b"KCE/v1/registry-rotate";
/// The signed bytes: the domain, both keys and the day.
pub const MESSAGE_BYTES: usize = 22 + 32 + 32 + 4;
/// The whole statement.
pub const STATEMENT_BYTES: usize = MESSAGE_BYTES + 64;

/// The bytes the old key signs. The two keys must differ.
pub fn message(
    old: &VerifyingKey,
    new: &VerifyingKey,
    day: Day,
) -> Result<[u8; MESSAGE_BYTES], Error> {
    if old == new || old.is_weak() || new.is_weak() {
        return Err(Error::BadRotation);
    }
    let mut out = [0u8; MESSAGE_BYTES];
    out[..22].copy_from_slice(DOMAIN);
    out[22..54].copy_from_slice(old.as_bytes());
    out[54..86].copy_from_slice(new.as_bytes());
    out[86..].copy_from_slice(&day.get().to_be_bytes());
    Ok(out)
}

/// The new key and the day of a statement signed by `old`.
pub fn verify(statement: &[u8], old: &VerifyingKey) -> Result<(VerifyingKey, Day), Error> {
    if statement.len() != STATEMENT_BYTES {
        return Err(Error::BadRotation);
    }
    let (signed, signature) = statement.split_at(MESSAGE_BYTES);
    if old
        .verify_strict(signed, &Signature::from_bytes(&array(signature)))
        .is_err()
    {
        return Err(Error::BadSignature);
    }
    let new = public_key(&array(&signed[54..86]))?;
    let day = Day::new(u32::from_be_bytes(array(&signed[86..])))?;
    if message(old, &new, day)?[..] != *signed {
        return Err(Error::BadRotation);
    }
    Ok((new, day))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn a_statement_binds_both_keys_and_the_day() {
        let old = SigningKey::from_bytes(&[1; 32]);
        let new = SigningKey::from_bytes(&[2; 32]).verifying_key();
        let day = Day::new(20261129).expect("a date");
        let message = message(&old.verifying_key(), &new, day).expect("a message");
        let mut statement = message.to_vec();
        statement.extend(old.sign(&message).to_bytes());
        assert_eq!(verify(&statement, &old.verifying_key()), Ok((new, day)));
        assert_eq!(verify(&statement, &new), Err(Error::BadSignature));
        for bit in 0..8 * statement.len() {
            let mut flipped = statement.clone();
            flipped[bit / 8] ^= 1 << (bit % 8);
            assert!(verify(&flipped, &old.verifying_key()).is_err(), "bit {bit}");
        }
        for len in 0..statement.len() {
            assert!(verify(&statement[..len], &old.verifying_key()).is_err());
        }
        assert!(super::message(&new, &new, day).is_err());
    }
}
