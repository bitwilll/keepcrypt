//! The bucket tree (docs/seal-watchonly-braille.md, "Snapshot format"): 2^20 buckets, one per 20-bit
//! prefix of T, leaf = SHA-256(0x00 || "KCE/v1/bucket" || index as 3 bytes || the bucket's entries),
//! node = SHA-256(0x01 || left || right).

use sha2::{Digest, Sha256};

use crate::{Error, Hash};

/// Bits of a bucket index.
pub const BUCKET_BITS: usize = 20;
/// The number of buckets.
pub const BUCKETS: u32 = 1 << BUCKET_BITS;
/// Bytes of an entry: T[0..16] and a u16 count.
pub const ENTRY_BYTES: usize = 18;
/// One snapshot entry.
pub type Entry = [u8; ENTRY_BYTES];

const LEAF_DOMAIN: &[u8] = b"KCE/v1/bucket";
const LEAVES: usize = 1 << BUCKET_BITS;

/// The bucket of a tag, T[0..16] or an entry: its first 20 bits.
pub fn bucket_of<const N: usize>(tag: &[u8; N]) -> u32 {
    const { assert!(N >= 3, "a bucket needs 3 bytes") };
    u32::from_be_bytes([0, tag[0], tag[1], tag[2]]) >> 4
}

/// The leaf of bucket `index` holding `entries`.
pub fn leaf(index: u32, entries: &[Entry]) -> Hash {
    let mut state = Sha256::new()
        .chain_update([0x00])
        .chain_update(LEAF_DOMAIN)
        .chain_update(&index.to_be_bytes()[1..]);
    state.update(entries.as_flattened());
    state.finalize().into()
}

/// The node over two children (also RFC 6962's).
pub fn node(left: &Hash, right: &Hash) -> Hash {
    Sha256::new()
        .chain_update([0x01])
        .chain_update(left)
        .chain_update(right)
        .finalize()
        .into()
}

/// Calls `each` with every bucket and its entries, in index order. The entries are ascending.
fn buckets(entries: &[Entry], mut each: impl FnMut(u32, &[Entry])) {
    let mut rest = entries;
    for index in 0..BUCKETS {
        let here = rest
            .iter()
            .take_while(|entry| bucket_of(entry) == index)
            .count();
        let (bucket, after) = rest.split_at(here);
        each(index, bucket);
        rest = after;
    }
}

/// The root over ascending entries, in one pass with at most 21 pending nodes.
pub fn root(entries: &[Entry]) -> Hash {
    let mut pending = [[0u8; 32]; BUCKET_BITS + 1];
    buckets(entries, |index, bucket| {
        let mut hash = leaf(index, bucket);
        let mut level = 0;
        while index >> level & 1 == 1 {
            hash = node(&pending[level], &hash);
            level += 1;
        }
        pending[level] = hash;
    });
    pending[BUCKET_BITS]
}

/// The root a bucket's entries and its path give.
pub fn root_of_path(index: u32, entries: &[Entry], siblings: &[Hash; BUCKET_BITS]) -> Hash {
    let mut hash = leaf(index, entries);
    for (level, sibling) in siblings.iter().enumerate() {
        hash = if index >> level & 1 == 1 {
            node(sibling, &hash)
        } else {
            node(&hash, sibling)
        };
    }
    hash
}

/// The whole tree: 2^21 nodes, 64 MiB, root at 1 and the children of i at 2i and 2i + 1.
pub struct Tree {
    nodes: Box<[Hash]>,
    largest: usize,
}

impl Tree {
    /// The tree over ascending entries. `BucketTooLarge` if a bucket holds more than a KCP1 proof's
    /// u16 count can say.
    pub fn build(entries: &[Entry]) -> Result<Self, Error> {
        let mut nodes = vec![[0u8; 32]; 2 * LEAVES].into_boxed_slice();
        let mut largest = 0;
        let (inner, leaves) = nodes.split_at_mut(LEAVES);
        let mut at = leaves.iter_mut();
        buckets(entries, |index, bucket| {
            largest = largest.max(bucket.len());
            if let Some(slot) = at.next() {
                *slot = leaf(index, bucket);
            }
        });
        for i in (LEAVES / 2..LEAVES).rev() {
            inner[i] = node(&leaves[2 * i - LEAVES], &leaves[2 * i + 1 - LEAVES]);
        }
        for i in (1..LEAVES / 2).rev() {
            inner[i] = node(&inner[2 * i], &inner[2 * i + 1]);
        }
        if largest > usize::from(u16::MAX) {
            return Err(Error::BucketTooLarge);
        }
        Ok(Self { nodes, largest })
    }

    /// The root.
    pub fn root(&self) -> &Hash {
        &self.nodes[1]
    }

    /// The most entries in one bucket.
    pub fn largest_bucket(&self) -> usize {
        self.largest
    }

    /// A bucket's 20 siblings, leaf level first. The index must be below 2^20.
    pub fn siblings(&self, index: u32) -> Result<[Hash; BUCKET_BITS], Error> {
        if index >= BUCKETS {
            return Err(Error::BucketOutOfRange);
        }
        let mut at = LEAVES + index as usize;
        let mut out = [[0u8; 32]; BUCKET_BITS];
        for sibling in &mut out {
            *sibling = self.nodes[at ^ 1];
            at /= 2;
        }
        Ok(out)
    }
}

/// The entries of one bucket among ascending entries.
pub fn bucket_entries(entries: &[Entry], bucket: u32) -> &[Entry] {
    let start = entries.partition_point(|entry| bucket_of(entry) < bucket);
    let end = entries.partition_point(|entry| bucket_of(entry) <= bucket);
    &entries[start..end]
}
