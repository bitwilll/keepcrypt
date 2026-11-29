//! KCR1 snapshots (docs/seal-watchonly-braille.md, "Snapshot format"): a 58-byte header, its Ed25519
//! signature, and the entries. The checks and their order are core/src/seal/snapshot.rs's: length,
//! magic, version, signature, date, count, exact length, entries, root.
//!
//! An unsigned export is the header and the body with no signature between them.

use ed25519_dalek::{Signature, VerifyingKey};

use crate::merkle::{ENTRY_BYTES, Entry, bucket_of, root};
use crate::{Day, Error, Hash, array};

const MAGIC: &[u8; 4] = b"KCR1";
const VERSION: u16 = 1;
/// The header: magic 4, version 2, number 8, date 4, count 8, root 32.
pub const HEADER_BYTES: usize = 58;
/// The header and its signature.
pub const SIGNED_BYTES: usize = HEADER_BYTES + 64;
/// The most entries a snapshot may hold.
pub const MAX_ENTRIES: usize = 1 << 22;
/// The longest snapshot file.
pub const MAX_FILE_BYTES: usize = SIGNED_BYTES + ENTRY_BYTES * MAX_ENTRIES;

/// A header's fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub number: u64,
    pub day: Day,
    /// At most 2^22.
    pub count: usize,
    pub root: Hash,
}

impl Header {
    /// The header of a body: its entries are checked, counted and hashed here.
    pub fn of_body(number: u64, day: Day, entries: &[Entry]) -> Result<Self, Error> {
        if entries.len() > MAX_ENTRIES {
            return Err(Error::TooManyEntries);
        }
        check_entries(entries, None)?;
        Ok(Self {
            number,
            day,
            count: entries.len(),
            root: root(entries),
        })
    }

    /// The 58 bytes.
    pub fn encode(&self) -> [u8; HEADER_BYTES] {
        let mut out = [0u8; HEADER_BYTES];
        out[..4].copy_from_slice(MAGIC);
        out[4..6].copy_from_slice(&VERSION.to_be_bytes());
        out[6..14].copy_from_slice(&self.number.to_be_bytes());
        out[14..18].copy_from_slice(&self.day.get().to_be_bytes());
        out[18..26].copy_from_slice(&(self.count as u64).to_be_bytes());
        out[26..].copy_from_slice(&self.root);
        out
    }

    /// Magic and version, then the signature if one is needed, then the date and the count.
    fn decode(
        header: &[u8; HEADER_BYTES],
        signature: Option<(&[u8], &VerifyingKey)>,
    ) -> Result<Self, Error> {
        if &header[..4] != MAGIC {
            return Err(Error::BadMagic);
        }
        if header[4..6] != VERSION.to_be_bytes() {
            return Err(Error::BadVersion);
        }
        if let Some((signature, key)) = signature {
            let signature = Signature::from_bytes(&array(signature));
            if key.verify_strict(header, &signature).is_err() {
                return Err(Error::BadSignature);
            }
        }
        let day = Day::new(u32::from_be_bytes(array(&header[14..18])))?;
        let count = match usize::try_from(u64::from_be_bytes(array(&header[18..26]))) {
            Ok(count) if count <= MAX_ENTRIES => count,
            _ => return Err(Error::TooManyEntries),
        };
        Ok(Self {
            number: u64::from_be_bytes(array(&header[6..14])),
            day,
            count,
            root: array(&header[26..]),
        })
    }
}

/// The header of a signed snapshot or proof, checked against `key`.
pub(crate) fn read_signed_header(
    signed: &[u8; SIGNED_BYTES],
    key: &VerifyingKey,
) -> Result<Header, Error> {
    let Some((header, signature)) = signed.split_first_chunk::<HEADER_BYTES>() else {
        return Err(Error::TooShort);
    };
    Header::decode(header, Some((signature, key)))
}

/// Each entry in its bucket (when one is given), above the one before, with a non-zero count.
pub(crate) fn check_entries(entries: &[Entry], bucket: Option<u32>) -> Result<(), Error> {
    let mut previous: Option<&[u8]> = None;
    for entry in entries {
        if let Some(bucket) = bucket
            && bucket_of(entry) != bucket
        {
            return Err(Error::EntryOutsideBucket);
        }
        let tag = &entry[..16];
        if let Some(previous) = previous {
            match tag.cmp(previous) {
                core::cmp::Ordering::Equal => return Err(Error::Duplicate),
                core::cmp::Ordering::Less => return Err(Error::Unsorted),
                core::cmp::Ordering::Greater => {}
            }
        }
        if entry[16..] == [0, 0] {
            return Err(Error::ZeroCount);
        }
        previous = Some(tag);
    }
    Ok(())
}

/// An entry: T[0..16] and its count.
pub fn entry(tag: &[u8; 16], count: u16) -> Entry {
    let mut out = [0u8; ENTRY_BYTES];
    out[..16].copy_from_slice(tag);
    out[16..].copy_from_slice(&count.to_be_bytes());
    out
}

/// An entry's count.
pub fn count_of(entry: &Entry) -> u16 {
    u16::from_be_bytes([entry[16], entry[17]])
}

/// The sum of the counts: the number of registrations, and so of log entries.
pub fn total(entries: &[Entry]) -> u64 {
    entries.iter().map(|entry| u64::from(count_of(entry))).sum()
}

/// A checked snapshot or export, over its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot<'a> {
    pub header: Header,
    pub entries: &'a [Entry],
}

impl<'a> Snapshot<'a> {
    /// Checks a signed snapshot against `key`.
    pub fn verify(file: &'a [u8], key: &VerifyingKey) -> Result<Self, Error> {
        let Some((signed, body)) = file.split_first_chunk::<SIGNED_BYTES>() else {
            return Err(Error::TooShort);
        };
        Self::check(read_signed_header(signed, key)?, body)
    }

    /// Checks an unsigned export: everything but the signature.
    pub fn check_unsigned(file: &'a [u8]) -> Result<Self, Error> {
        let Some((header, body)) = file.split_first_chunk::<HEADER_BYTES>() else {
            return Err(Error::TooShort);
        };
        Self::check(Header::decode(header, None)?, body)
    }

    fn check(header: Header, body: &'a [u8]) -> Result<Self, Error> {
        let (entries, rest) = body.as_chunks::<ENTRY_BYTES>();
        if !rest.is_empty() || entries.len() != header.count {
            return Err(Error::BadLength);
        }
        check_entries(entries, None)?;
        if root(entries) != header.root {
            return Err(Error::RootMismatch);
        }
        Ok(Self { header, entries })
    }
}

/// A snapshot's published file name.
pub fn file_name(day: Day) -> String {
    format!("keepcrypt-registry-{}.kcr", day.dashed())
}
