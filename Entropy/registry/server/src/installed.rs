//! The signed snapshot and checkpoint being served, both verified against the pinned key before any
//! byte of them is served, and held in memory: the file, its bucket tree (64 MiB) and the log's upper
//! tile levels.

use axum::body::Bytes;
use ed25519_dalek::VerifyingKey;
use kcr_core::log::{Levels, Tile};
use kcr_core::merkle::{BUCKETS, ENTRY_BYTES, Entry, Tree};
use kcr_core::note::{self, Checkpoint};
use kcr_core::proof;
use kcr_core::snapshot::{self, SIGNED_BYTES, Snapshot};

use crate::Error;
use crate::db::{Db, InstalledMark};

/// What the server serves.
pub struct Installed {
    file: Bytes,
    note: Bytes,
    tree: Tree,
    levels: Levels,
    mark: InstalledMark,
    name: String,
}

impl Installed {
    /// Verifies a signed snapshot and its checkpoint against `key` and this database's log. This is
    /// the only way to make one.
    pub fn verify(
        file: Vec<u8>,
        note: String,
        key: &VerifyingKey,
        db: &mut Db,
    ) -> Result<Self, Error> {
        let checked = Snapshot::verify(&file, key)?;
        let head = note::verify_checkpoint(&note, db.origin(), key)?;
        if snapshot::total(checked.entries) != head.size {
            return Err(Error::Unpaired);
        }
        let tree = Tree::build(checked.entries)?;
        if tree.root() != &checked.header.root {
            return Err(Error::Refused(kcr_core::Error::RootMismatch));
        }
        let levels = db.check_log(&head)?;
        let mark = InstalledMark {
            number: checked.header.number,
            day: checked.header.day.get(),
            head,
        };
        let name = snapshot::file_name(checked.header.day);
        let installed = Self {
            file: Bytes::from(file),
            note: Bytes::from(note),
            tree,
            levels,
            mark,
            name,
        };
        // The first and last buckets' records, through the proof verifier, before any is served.
        for bucket in [0, BUCKETS - 1] {
            proof::verify(proof::open_record(&installed.record(bucket)?)?, key)?;
        }
        Ok(installed)
    }

    /// A bucket's padded proof record.
    pub fn record(&self, bucket: u32) -> Result<Vec<u8>, Error> {
        let Some((signed, body)) = self.file.split_first_chunk::<SIGNED_BYTES>() else {
            return Err(Error::Refused(kcr_core::Error::TooShort));
        };
        let (entries, _): (&[Entry], _) = body.as_chunks::<ENTRY_BYTES>();
        Ok(proof::record(signed, entries, &self.tree, bucket)?)
    }

    /// The whole `.kcr`.
    pub fn file(&self) -> Bytes {
        self.file.clone()
    }

    /// The signed checkpoint.
    pub fn note(&self) -> Bytes {
        self.note.clone()
    }

    /// The snapshot's published file name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its number, day and checkpoint.
    pub fn mark(&self) -> &InstalledMark {
        &self.mark
    }

    /// The checkpoint's tree head.
    pub fn head(&self) -> &Checkpoint {
        &self.mark.head
    }

    /// A hash tile of level 1 or more.
    pub fn upper_tile(&self, tile: &Tile) -> Option<Vec<u8>> {
        self.levels.tile(tile)
    }
}
