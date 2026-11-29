//! KCP1 bucket proofs (docs/seal-watchonly-braille.md, "Go-ahead QR"): `KCP1` || the 58-byte header
//! || its signature || the bucket (3 bytes) || k (u16) || k entries || 20 siblings: 771 + 18k bytes.
//! Served as a record (registry/README.md): u32 length, the proof, zeros to the fixed size F.
//! The checks and their order are core/src/seal/proof.rs's.

use ed25519_dalek::VerifyingKey;

use crate::merkle::{BUCKET_BITS, BUCKETS, ENTRY_BYTES, Entry, Tree, bucket_entries, root_of_path};
use crate::snapshot::{Header, SIGNED_BYTES, check_entries, read_signed_header};
use crate::{Error, Hash};

const MAGIC: &[u8; 4] = b"KCP1";
const PREFIX_BYTES: usize = 4 + SIGNED_BYTES + 3 + 2;
/// A proof with no entries.
pub const BASE_BYTES: usize = PREFIX_BYTES + 32 * BUCKET_BITS;
/// A record's size is a multiple of this.
const PAD: usize = 1024;

/// F: the size of every record of a snapshot whose largest bucket holds `largest` entries.
pub fn record_bytes(largest: usize) -> usize {
    (4 + BASE_BYTES + ENTRY_BYTES * largest).next_multiple_of(PAD)
}

/// The KCP1 proof of `bucket`. `entries` is the snapshot's whole body, and `tree` its tree.
pub fn build(
    signed: &[u8; SIGNED_BYTES],
    entries: &[Entry],
    tree: &Tree,
    bucket: u32,
) -> Result<Vec<u8>, Error> {
    let siblings = tree.siblings(bucket)?;
    let here = bucket_entries(entries, bucket);
    let Ok(k) = u16::try_from(here.len()) else {
        return Err(Error::BucketTooLarge);
    };
    let mut out = Vec::with_capacity(BASE_BYTES + ENTRY_BYTES * here.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(signed);
    out.extend_from_slice(&bucket.to_be_bytes()[1..]);
    out.extend_from_slice(&k.to_be_bytes());
    out.extend_from_slice(here.as_flattened());
    out.extend_from_slice(siblings.as_flattened());
    Ok(out)
}

/// The padded record of `bucket`: exactly `record_bytes(tree.largest_bucket())` bytes.
pub fn record(
    signed: &[u8; SIGNED_BYTES],
    entries: &[Entry],
    tree: &Tree,
    bucket: u32,
) -> Result<Vec<u8>, Error> {
    let size = record_bytes(tree.largest_bucket());
    let proof = build(signed, entries, tree, bucket)?;
    let Ok(length) = u32::try_from(proof.len()) else {
        return Err(Error::BucketTooLarge);
    };
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&proof);
    if out.len() > size {
        return Err(Error::BucketTooLarge);
    }
    out.resize(size, 0);
    Ok(out)
}

/// A checked proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof {
    pub header: Header,
    pub bucket: u32,
    pub entries: Vec<Entry>,
}

/// Checks KCP1 bytes against `key`.
pub fn verify(proof: &[u8], key: &VerifyingKey) -> Result<Proof, Error> {
    if proof.len() < BASE_BYTES {
        return Err(Error::TooShort);
    }
    let Some((magic, rest)) = proof.split_first_chunk::<4>() else {
        return Err(Error::TooShort);
    };
    if magic != MAGIC {
        return Err(Error::BadMagic);
    }
    let Some((signed, rest)) = rest.split_first_chunk::<SIGNED_BYTES>() else {
        return Err(Error::TooShort);
    };
    let header = read_signed_header(signed, key)?;
    let Some((&[b0, b1, b2, k0, k1], rest)) = rest.split_first_chunk::<5>() else {
        return Err(Error::TooShort);
    };
    let bucket = u32::from_be_bytes([0, b0, b1, b2]);
    if bucket >= BUCKETS {
        return Err(Error::BucketOutOfRange);
    }
    let k = usize::from(u16::from_be_bytes([k0, k1]));
    if rest.len() != ENTRY_BYTES * k + 32 * BUCKET_BITS {
        return Err(Error::BadLength);
    }
    if k > header.count {
        return Err(Error::ProofCount);
    }
    let (entry_part, path_part) = rest.split_at(ENTRY_BYTES * k);
    let (entries, _) = entry_part.as_chunks::<ENTRY_BYTES>();
    check_entries(entries, Some(bucket))?;
    let (siblings, _) = path_part.as_chunks::<32>();
    let Ok(siblings) = <&[Hash; BUCKET_BITS]>::try_from(siblings) else {
        return Err(Error::BadLength);
    };
    if root_of_path(bucket, entries, siblings) != header.root {
        return Err(Error::RootMismatch);
    }
    Ok(Proof {
        header,
        bucket,
        entries: entries.to_vec(),
    })
}

/// The proof inside a record, after checking its length and its zero padding.
pub fn open_record(record: &[u8]) -> Result<&[u8], Error> {
    let Some((length, rest)) = record.split_first_chunk::<4>() else {
        return Err(Error::TooShort);
    };
    let length = match usize::try_from(u32::from_be_bytes(*length)) {
        Ok(length) if length <= rest.len() => length,
        _ => return Err(Error::BadLength),
    };
    let (proof, padding) = rest.split_at(length);
    if !record.len().is_multiple_of(PAD) || padding.iter().any(|&byte| byte != 0) {
        return Err(Error::BadLength);
    }
    Ok(proof)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_sizes() {
        assert_eq!(BASE_BYTES, 771);
        for (largest, size) in [
            (0, 1024),
            (13, 1024),
            (14, 2048),
            (70, 2048),
            (71, 3072),
            (75, 3072),
        ] {
            assert_eq!(record_bytes(largest), size, "{largest}");
            assert!(4 + 771 + 18 * largest <= size);
        }
        assert_eq!(record_bytes(65_535), 1_180_672);
    }
}
