//! The registration log (registry/README.md, "Log"): RFC 6962 hashing over entries of T and a day,
//! laid out as C2SP tlog-tiles. Leaf = SHA-256(0x00 || T || day), node = SHA-256(0x01 || l || r).
//!
//! Hash tiles of level 0 are computed from the entries when asked; those above come from `Levels`,
//! which keeps the root of every whole run of 256, 65,536, ... entries.

use sha2::{Digest, Sha256};

use crate::merkle::node;
use crate::{Day, Error, Hash, Tag};

/// Bytes of an entry: T and the day.
pub const ENTRY_BYTES: usize = 36;
/// Hashes in a full tile, and entries in a full bundle.
pub const TILE_WIDTH: u64 = 256;
/// The highest tile level tlog-tiles allows.
const MAX_LEVEL: u8 = 5;

/// An entry's 36 bytes.
pub fn entry(tag: &Tag, day: Day) -> [u8; ENTRY_BYTES] {
    let mut out = [0u8; ENTRY_BYTES];
    out[..32].copy_from_slice(&tag.0);
    out[32..].copy_from_slice(&day.get().to_be_bytes());
    out
}

/// An entry's leaf hash.
pub fn leaf(tag: &Tag, day: Day) -> Hash {
    Sha256::new()
        .chain_update([0x00])
        .chain_update(entry(tag, day))
        .finalize()
        .into()
}

/// An entry bundle: each entry as a u16 length and its 36 bytes.
pub fn bundle(entries: &[(Tag, Day)]) -> Vec<u8> {
    const LENGTH: [u8; 2] = (ENTRY_BYTES as u16).to_be_bytes();
    let mut out = Vec::with_capacity(entries.len() * (2 + ENTRY_BYTES));
    for (tag, day) in entries {
        out.extend_from_slice(&LENGTH);
        out.extend_from_slice(&entry(tag, *day));
    }
    out
}

/// A running tree head: the roots of the whole subtrees, largest first.
#[derive(Debug, Default, Clone)]
pub struct Head {
    size: u64,
    peaks: Vec<(u32, Hash)>,
}

impl Head {
    /// Adds a leaf.
    pub fn push(&mut self, leaf: Hash) {
        let mut hash = leaf;
        let mut level = 0;
        while let Some((at, left)) = self.peaks.last()
            && *at == level
        {
            hash = node(left, &hash);
            level += 1;
            self.peaks.pop();
        }
        self.peaks.push((level, hash));
        self.size += 1;
    }

    /// The number of leaves.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// RFC 6962's MTH: SHA-256 of nothing for an empty log.
    pub fn root(&self) -> Hash {
        let mut peaks = self.peaks.iter().rev();
        let Some((_, last)) = peaks.next() else {
            return Sha256::digest([]).into();
        };
        peaks.fold(*last, |right, (_, left)| node(left, &right))
    }
}

/// The root over the given hashes.
fn root_of(hashes: &[Hash]) -> Hash {
    let mut head = Head::default();
    for hash in hashes {
        head.push(*hash);
    }
    head.root()
}

/// The hashes of tile levels 1 and up, built by one pass over the leaves: 32 bytes for every 256
/// entries.
#[derive(Debug, Default)]
pub struct Levels {
    head: Head,
    pending: Vec<Hash>,
    upper: Vec<Vec<Hash>>,
}

impl Levels {
    /// Adds a leaf.
    pub fn push(&mut self, leaf: Hash) {
        self.head.push(leaf);
        self.pending.push(leaf);
        if self.pending.len() as u64 != TILE_WIDTH {
            return;
        }
        let mut hash = root_of(&self.pending);
        self.pending.clear();
        for level in 0.. {
            if level == self.upper.len() {
                self.upper.push(Vec::new());
            }
            let row = &mut self.upper[level];
            row.push(hash);
            if !(row.len() as u64).is_multiple_of(TILE_WIDTH) {
                break;
            }
            hash = root_of(&row[row.len() - TILE_WIDTH as usize..]);
        }
    }

    /// The tree head of everything pushed.
    pub fn head(&self) -> &Head {
        &self.head
    }

    /// A hash tile of level 1 or more, or None where this log has none.
    pub fn tile(&self, tile: &Tile) -> Option<Vec<u8>> {
        let row = self.upper.get(usize::from(tile.level?).checked_sub(1)?)?;
        let range = tile.range()?;
        let (Ok(start), Ok(end)) = (usize::try_from(range.start), usize::try_from(range.end))
        else {
            return None;
        };
        Some(row.get(start..end)?.as_flattened().to_vec())
    }
}

/// A tile's coordinates: a hash tile's level, or None for an entry bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub level: Option<u8>,
    pub index: u64,
    /// 1 to 256.
    pub width: u64,
}

impl Tile {
    /// Reads the path after `/log/tile/`: `<L>/<N>[.p/<W>]` or `entries/<N>[.p/<W>]`, where N is in
    /// 3-digit groups, every one but the last with an x before it (1234067 is x001/x234/067).
    pub fn parse(path: &str) -> Option<Self> {
        let (kind, rest) = path.split_once('/')?;
        let level = if kind == "entries" {
            None
        } else {
            match kind.as_bytes() {
                &[digit @ b'0'..=b'9'] if digit - b'0' <= MAX_LEVEL => Some(digit - b'0'),
                _ => return None,
            }
        };
        let (number, width) = match rest.split_once(".p/") {
            None => (rest, TILE_WIDTH),
            Some((number, width)) => (number, partial_width(width)?),
        };
        let mut index: u64 = 0;
        let mut groups = number.split('/').peekable();
        let mut first = true;
        while let Some(group) = groups.next() {
            let last = groups.peek().is_none();
            let digits = if last {
                group
            } else {
                group.strip_prefix('x')?
            };
            let &[a @ b'0'..=b'9', b @ b'0'..=b'9', c @ b'0'..=b'9'] = digits.as_bytes() else {
                return None;
            };
            let value = u64::from(a - b'0') * 100 + u64::from(b - b'0') * 10 + u64::from(c - b'0');
            if first && !last && value == 0 {
                return None;
            }
            index = index.checked_mul(1000)?.checked_add(value)?;
            first = false;
        }
        Some(Self {
            level,
            index,
            width,
        })
    }

    /// The positions it covers at its level.
    pub fn range(&self) -> Option<core::ops::Range<u64>> {
        let start = self.index.checked_mul(TILE_WIDTH)?;
        Some(start..start.checked_add(self.width)?)
    }
}

/// A partial tile's width: 1 to 255, no leading zero.
fn partial_width(text: &str) -> Option<u64> {
    if text.is_empty() || text.len() > 3 || text.starts_with('0') {
        return None;
    }
    let mut value = 0;
    for byte in text.bytes() {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u64::from(byte - b'0');
    }
    (value < TILE_WIDTH).then_some(value)
}

/// The log's levels up to `size`, checked against a checkpoint's root. Also gives the root at
/// `earlier`, a smaller size, for the consistency check.
pub fn check(
    leaves: impl Iterator<Item = Hash>,
    size: u64,
    root: &Hash,
    earlier: Option<(u64, &Hash)>,
) -> Result<Levels, Error> {
    let mut levels = Levels::default();
    let mut leaves = leaves;
    if let Some((earlier_size, earlier_root)) = earlier {
        extend(&mut levels, &mut leaves, earlier_size);
        if levels.head.size != earlier_size || levels.head.root() != *earlier_root {
            return Err(Error::LogMismatch);
        }
    }
    extend(&mut levels, &mut leaves, size);
    if levels.head.size != size || levels.head.root() != *root {
        return Err(Error::LogMismatch);
    }
    Ok(levels)
}

fn extend(levels: &mut Levels, leaves: &mut impl Iterator<Item = Hash>, size: u64) {
    while levels.head.size < size {
        let Some(leaf) = leaves.next() else {
            return;
        };
        levels.push(leaf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf_number(n: u64) -> Hash {
        let mut tag = [0u8; 32];
        tag[..8].copy_from_slice(&n.to_be_bytes());
        leaf(&Tag(tag), Day::new(20261129).expect("a date"))
    }

    // RFC 6962 section 2.1, written directly: split at the largest power of two below n.
    fn mth(leaves: &[Hash]) -> Hash {
        match leaves.len() {
            0 => Sha256::digest([]).into(),
            1 => leaves[0],
            n => {
                let mut k = 1;
                while 2 * k < n {
                    k *= 2;
                }
                let mut message = vec![1u8];
                message.extend(mth(&leaves[..k]));
                message.extend(mth(&leaves[k..]));
                Sha256::digest(&message).into()
            }
        }
    }

    #[test]
    fn heads_match_the_recursive_definition() {
        assert_eq!(
            crate::to_hex(&Head::default().root()),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let leaves: Vec<Hash> = (0..600).map(leaf_number).collect();
        let mut head = Head::default();
        for n in 0..leaves.len() {
            assert_eq!(head.root(), mth(&leaves[..n]), "{n}");
            assert_eq!(head.size(), n as u64);
            head.push(leaves[n]);
        }
        // RFC 6962's leaf prefix and the exact 36 bytes.
        let mut message = vec![0u8];
        message.extend([7; 32]);
        message.extend([0x01, 0x35, 0x29, 0x09]);
        let want: Hash = Sha256::digest(&message).into();
        assert_eq!(
            leaf(&Tag([7; 32]), Day::new(20261129).expect("a date")),
            want
        );
    }

    // Every tile of levels 1 and 2 against roots of whole runs, at sizes around the boundaries.
    #[test]
    fn upper_tiles_match_the_recursive_definition() {
        let leaves: Vec<Hash> = (0..65_536 + 256 + 3).map(leaf_number).collect();
        let runs: Vec<Hash> = leaves
            .as_chunks::<256>()
            .0
            .iter()
            .map(|run| mth(run))
            .collect();
        for size in [0, 1, 255, 256, 257, 65_535, 65_536, 65_792, leaves.len()] {
            let levels = check(
                leaves.iter().copied(),
                size as u64,
                &mth(&leaves[..size]),
                None,
            )
            .expect("the log");
            let level_1 = size / 256;
            for n in 0..2 {
                for width in [1, 2, 255, 256] {
                    let tile = Tile {
                        level: Some(1),
                        index: n,
                        width,
                    };
                    let (start, width) = (n as usize * 256, width as usize);
                    let want =
                        (start + width <= level_1).then(|| runs[start..start + width].concat());
                    assert_eq!(levels.tile(&tile), want, "{size} {tile:?}");
                }
            }
            let top = Tile {
                level: Some(2),
                index: 0,
                width: 1,
            };
            let want = (size >= 65_536).then(|| mth(&leaves[..65_536]).to_vec());
            assert_eq!(levels.tile(&top), want, "{size}");
            let above = Tile {
                level: Some(3),
                ..top
            };
            assert_eq!(levels.tile(&above), None);
        }
    }

    #[test]
    fn the_check_refuses_another_root_a_short_log_and_a_rewritten_start() {
        let leaves: Vec<Hash> = (0..300).map(leaf_number).collect();
        let root = mth(&leaves);
        let early = mth(&leaves[..290]);
        let run = |leaves: &[Hash], earlier| {
            check(leaves.iter().copied(), 300, &root, earlier).map(|l| l.head.size)
        };
        assert_eq!(run(&leaves, None), Ok(300));
        assert_eq!(run(&leaves, Some((290, &early))), Ok(300));
        assert_eq!(run(&leaves, Some((289, &early))), Err(Error::LogMismatch));
        assert_eq!(run(&leaves, Some((300, &root))), Ok(300));
        assert_eq!(run(&leaves, Some((301, &root))), Err(Error::LogMismatch));
        assert_eq!(run(&leaves[..299], None), Err(Error::LogMismatch));
        let mut rewritten = leaves.clone();
        rewritten[3] = leaf_number(1000);
        assert_eq!(run(&rewritten, None), Err(Error::LogMismatch));
        // More entries than the checkpoint covers are fine: they are later registrations.
        assert_eq!(
            check((0..400).map(leaf_number), 300, &root, None).map(|l| l.head.size),
            Ok(300)
        );
    }

    #[test]
    fn tile_paths() {
        let tile = |level, index, width| {
            Some(Tile {
                level,
                index,
                width,
            })
        };
        for (path, want) in [
            ("0/000", tile(Some(0), 0, 256)),
            ("0/005.p/1", tile(Some(0), 5, 1)),
            ("5/999.p/255", tile(Some(5), 999, 255)),
            ("1/x001/x234/067", tile(Some(1), 1_234_067, 256)),
            ("entries/x001/000.p/17", tile(None, 1000, 17)),
            ("entries/000", tile(None, 0, 256)),
        ] {
            assert_eq!(Tile::parse(path), want, "{path}");
        }
        for bad in [
            "",
            "0",
            "0/",
            "0/0",
            "0/00",
            "0/0000",
            "6/000",
            "00/000",
            "-1/000",
            "data/000",
            "0/x000/001",
            "0/001/002",
            "0/x001",
            "0/X001/002",
            "0/000.p/0",
            "0/000.p/256",
            "0/000.p/01",
            "0/000.p/",
            "0/000.p",
            "0/000.p/1/2",
            "0/000/",
            "0//000",
            "0/0a0",
            "0/000.p/+1",
            "entries/x999/x999/x999/x999/x999/x999/999",
            "0/../000",
            "entries/000.q/1",
        ] {
            assert_eq!(Tile::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn bundles() {
        let day = Day::new(20261129).expect("a date");
        let bytes = bundle(&[(Tag([1; 32]), day), (Tag([2; 32]), day)]);
        assert_eq!(bytes.len(), 2 * 38);
        assert_eq!(bytes[..2], [0, 36]);
        assert_eq!(bytes[2..34], [1; 32]);
        assert_eq!(bytes[34..38], [0x01, 0x35, 0x29, 0x09]);
        assert_eq!(bytes[38..40], [0, 36]);
        assert_eq!(bundle(&[]), Vec::<u8>::new());
    }
}
