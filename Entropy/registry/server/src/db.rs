//! The database: seal tags, the log, the replay records of two days, and one row of counters. A
//! registration, its log entry and its replay record are one transaction. No column holds anything
//! about who asked (tests/schema.rs).

use std::path::Path;
use std::time::Duration;

use kcr_core::merkle::Entry;
use kcr_core::note::{Checkpoint, Origin};
use kcr_core::snapshot::{MAX_ENTRIES, entry};
use kcr_core::{Day, Hash, Tag, log};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Rows, Transaction, TransactionBehavior, params,
};

use crate::Error;

const SCHEMA: &str = "
CREATE TABLE tags (
    tag BLOB PRIMARY KEY CHECK (length(tag) = 32),
    count INTEGER NOT NULL CHECK (count BETWEEN 1 AND 65535),
    first_day INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE TABLE log (
    position INTEGER PRIMARY KEY CHECK (position >= 0),
    tag BLOB NOT NULL CHECK (length(tag) = 32),
    day INTEGER NOT NULL
) STRICT;
CREATE TRIGGER log_is_append_only_update BEFORE UPDATE ON log BEGIN SELECT RAISE(ABORT, 'log'); END;
CREATE TRIGGER log_is_append_only_delete BEFORE DELETE ON log BEGIN SELECT RAISE(ABORT, 'log'); END;
CREATE TABLE pow_seen (
    day INTEGER NOT NULL,
    digest BLOB NOT NULL CHECK (length(digest) = 16),
    PRIMARY KEY (day, digest)
) STRICT, WITHOUT ROWID;
CREATE TABLE meta (
    only INTEGER PRIMARY KEY CHECK (only = 1),
    version INTEGER NOT NULL CHECK (version = 1),
    origin TEXT NOT NULL,
    seals INTEGER NOT NULL CHECK (seals BETWEEN 0 AND 4194304),
    exported INTEGER NOT NULL,
    installed INTEGER NOT NULL,
    installed_day INTEGER NOT NULL,
    installed_size INTEGER NOT NULL,
    installed_root BLOB NOT NULL CHECK (length(installed_root) = 32)
) STRICT;
";
/// Entries a KCP1 proof can count in one bucket.
const MAX_BUCKET: i64 = u16::MAX as i64;

/// What a registration did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registered {
    /// The seal's count now.
    Count(u16),
    /// A new seal, and no room for it in a snapshot or in its bucket's proof.
    Full,
}

/// What an export holds.
pub struct Export {
    pub number: u64,
    pub entries: Vec<Entry>,
    pub size: u64,
    pub root: Hash,
}

/// The installed snapshot's number and day, and its checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstalledMark {
    pub number: u64,
    pub day: u32,
    pub head: Checkpoint,
}

/// A database connection.
pub struct Db {
    connection: Connection,
    origin: Origin,
}

impl Db {
    /// Makes a new database. An existing file is refused.
    pub fn create(path: &Path, origin: &Origin) -> Result<(), Error> {
        if path.exists() {
            return Err(Error::Write);
        }
        let mut connection = connect(path, OpenFlags::SQLITE_OPEN_CREATE)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Exclusive)?;
        transaction.execute_batch(SCHEMA)?;
        transaction.execute(
            "INSERT INTO meta VALUES (1, 1, ?1, 0, 0, 0, 0, 0, ?2)",
            params![origin.as_str(), log::Head::default().root()],
        )?;
        Ok(transaction.commit()?)
    }

    /// Opens an existing database.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let connection = connect(path, OpenFlags::empty())?;
        let (version, origin): (i64, String) =
            connection.query_row("SELECT version, origin FROM meta", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
        if version != 1 {
            return Err(Error::Database);
        }
        let origin = Origin::new(&origin)?;
        Ok(Self { connection, origin })
    }

    /// The log's origin, fixed at `create`.
    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// Counts a registration: all of it or nothing. A proof of work seen before answers the present
    /// count and changes nothing. A count at 65,535 stays there, with no log entry.
    pub fn register(
        &mut self,
        tag: &Tag,
        work: &[u8; 16],
        work_day: Day,
        today: Day,
    ) -> Result<Registered, Error> {
        let transaction = self.begin()?;
        transaction.execute(
            "DELETE FROM pow_seen WHERE day < ?1",
            params![today.previous()?.get()],
        )?;
        let fresh = transaction.execute(
            "INSERT INTO pow_seen (day, digest) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            params![work_day.get(), work],
        )? == 1;
        let count = count(&transaction, tag)?;
        let count = match count {
            None if !fresh || is_full(&transaction, tag)? => return Ok(Registered::Full),
            None => {
                transaction.execute(
                    "INSERT INTO tags (tag, count, first_day) VALUES (?1, 1, ?2)",
                    params![tag.0, today.get()],
                )?;
                transaction.execute("UPDATE meta SET seals = seals + 1", [])?;
                append(&transaction, tag, today)?;
                1
            }
            Some(count) if fresh && count < u16::MAX => {
                transaction.execute(
                    "UPDATE tags SET count = ?2 WHERE tag = ?1",
                    params![tag.0, count + 1],
                )?;
                append(&transaction, tag, today)?;
                count + 1
            }
            Some(count) => count,
        };
        transaction.commit()?;
        Ok(Registered::Count(count))
    }

    /// The next export: every tag's entry, and the log's head, from one view of the database. Takes
    /// the next snapshot number first, so no two exports share one.
    pub fn export(&mut self) -> Result<Export, Error> {
        let transaction = self.begin()?;
        transaction.execute("UPDATE meta SET exported = exported + 1", [])?;
        let number =
            unsigned(transaction.query_row("SELECT exported FROM meta", [], |r| r.get(0))?)?;
        transaction.commit()?;
        let view = self.connection.transaction()?;
        let entries = entries(&view)?;
        let mut head = log::Head::default();
        with_leaves(&view, |leaves| {
            leaves.for_each(|leaf| head.push(leaf));
            Ok(())
        })?;
        Ok(Export {
            number,
            entries,
            size: head.size(),
            root: head.root(),
        })
    }

    /// The log's levels up to `head.size`, if the log's root there is `head.root`, and at the
    /// installed checkpoint's size the installed root.
    pub fn check_log(&mut self, head: &Checkpoint) -> Result<log::Levels, Error> {
        let installed = self.installed()?;
        let earlier = (installed.head.size, &installed.head.root);
        let view = self.connection.transaction()?;
        with_leaves(&view, |leaves| {
            Ok(log::check(leaves, head.size, &head.root, Some(earlier))?)
        })
    }

    /// The log entries of a range, or None if one of them is missing.
    pub fn log_entries(
        &self,
        range: core::ops::Range<u64>,
    ) -> Result<Option<Vec<(Tag, Day)>>, Error> {
        let mut statement = self.connection.prepare(
            "SELECT tag, day FROM log WHERE position >= ?1 AND position < ?2 ORDER BY position",
        )?;
        let mut rows = statement.query(params![signed(range.start)?, signed(range.end)?])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push((Tag(row.get(0)?), Day::new(row.get(1)?)?));
        }
        Ok((out.len() as u64 == range.end - range.start).then_some(out))
    }

    /// What is installed; number 0 is nothing yet.
    pub fn installed(&self) -> Result<InstalledMark, Error> {
        let (number, day, size, root): (i64, u32, i64, Hash) = self.connection.query_row(
            "SELECT installed, installed_day, installed_size, installed_root FROM meta",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        Ok(InstalledMark {
            number: unsigned(number)?,
            day,
            head: Checkpoint {
                size: unsigned(size)?,
                root,
            },
        })
    }

    /// Makes a verified snapshot and checkpoint the installed ones. The number and the day must be
    /// above, and the log no smaller than, those installed now.
    pub fn set_installed(&mut self, mark: &InstalledMark) -> Result<(), Error> {
        let transaction = self.begin()?;
        let changed = transaction.execute(
            "UPDATE meta SET installed = ?1, installed_day = ?2, installed_size = ?3,
             installed_root = ?4
             WHERE installed < ?1 AND installed_day < ?2 AND installed_size <= ?3",
            params![
                signed(mark.number)?,
                mark.day,
                signed(mark.head.size)?,
                mark.head.root
            ],
        )?;
        if changed != 1 {
            return Err(Error::NotNewer);
        }
        Ok(transaction.commit()?)
    }

    fn begin(&mut self) -> Result<Transaction<'_>, Error> {
        Ok(self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }
}

fn connect(path: &Path, more: OpenFlags) -> Result<Connection, Error> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX | more;
    let connection = Connection::open_with_flags(path, flags)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    // Full durability; a pruned replay record is overwritten, not only unlinked; no temporary files.
    connection.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA secure_delete = ON;
         PRAGMA foreign_keys = ON; PRAGMA trusted_schema = OFF; PRAGMA temp_store = MEMORY;",
    )?;
    Ok(connection)
}

fn count(transaction: &Transaction<'_>, tag: &Tag) -> Result<Option<u16>, Error> {
    Ok(transaction
        .query_row(
            "SELECT count FROM tags WHERE tag = ?1",
            params![tag.0],
            |row| row.get(0),
        )
        .optional()?)
}

/// Whether a new tag has no room: in a snapshot, or in its bucket's proof.
fn is_full(transaction: &Transaction<'_>, tag: &Tag) -> Result<bool, Error> {
    let seals: i64 = transaction.query_row("SELECT seals FROM meta", [], |row| row.get(0))?;
    if seals >= MAX_ENTRIES as i64 {
        return Ok(true);
    }
    let mut low = [0u8; 32];
    let mut high = [0xffu8; 32];
    for bound in [&mut low, &mut high] {
        bound[..2].copy_from_slice(&tag.0[..2]);
        bound[2] = bound[2] & 0x0f | tag.0[2] & 0xf0;
    }
    let here: i64 = transaction.query_row(
        "SELECT count(*) FROM tags WHERE tag BETWEEN ?1 AND ?2",
        params![low, high],
        |row| row.get(0),
    )?;
    Ok(here >= MAX_BUCKET)
}

fn append(transaction: &Transaction<'_>, tag: &Tag, day: Day) -> Result<(), Error> {
    let last: Option<i64> =
        transaction.query_row("SELECT max(position) FROM log", [], |row| row.get(0))?;
    let next = match last {
        Some(last) => last.checked_add(1).ok_or(Error::Database)?,
        None => 0,
    };
    transaction.execute(
        "INSERT INTO log (position, tag, day) VALUES (?1, ?2, ?3)",
        params![next, tag.0, day.get()],
    )?;
    Ok(())
}

/// The snapshot's entries, ascending. Two tags with the same first 16 bytes (2^64 work to make) become
/// one entry with both counts, so neither registration is hidden.
fn entries(transaction: &Transaction<'_>) -> Result<Vec<Entry>, Error> {
    let mut statement = transaction.prepare("SELECT tag, count FROM tags ORDER BY tag")?;
    let mut rows = statement.query([])?;
    let mut out: Vec<Entry> = Vec::new();
    while let Some(row) = rows.next()? {
        let (short, count) = (Tag(row.get(0)?).short(), row.get::<_, u16>(1)?);
        match out.last_mut() {
            Some(last) if last[..16] == short => {
                *last = entry(
                    &short,
                    kcr_core::snapshot::count_of(last).saturating_add(count),
                );
            }
            _ => out.push(entry(&short, count)),
        }
        if out.len() > MAX_ENTRIES {
            return Err(Error::Full);
        }
    }
    Ok(out)
}

/// Runs `read` over every leaf in order. A gap in the positions or a database error is an error,
/// whatever `read` made of the leaves before it.
fn with_leaves<T>(
    view: &Transaction<'_>,
    read: impl FnOnce(&mut dyn Iterator<Item = Hash>) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut statement = view.prepare("SELECT position, tag, day FROM log ORDER BY position")?;
    let mut rows = statement.query([])?;
    let mut next: i64 = 0;
    let mut failed = None;
    let mut leaves = std::iter::from_fn(|| match next_leaf(&mut rows, &mut next) {
        Ok(leaf) => leaf,
        Err(error) => {
            failed = Some(error);
            None
        }
    });
    let result = read(&mut leaves);
    match failed {
        Some(error) => Err(error),
        None => result,
    }
}

fn next_leaf(rows: &mut Rows<'_>, next: &mut i64) -> Result<Option<Hash>, Error> {
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    if row.get::<_, i64>(0)? != *next {
        return Err(Error::Database);
    }
    *next += 1;
    Ok(Some(log::leaf(&Tag(row.get(1)?), Day::new(row.get(2)?)?)))
}

fn unsigned(value: i64) -> Result<u64, Error> {
    u64::try_from(value).map_err(|_| Error::Database)
}

fn signed(value: u64) -> Result<i64, Error> {
    i64::try_from(value).map_err(|_| Error::Database)
}
