//! The operator's commands (registry/README.md, "Daily export"), and the files under the data
//! directory: `registry.db`, and `installed/<number>/` with the signed snapshot and checkpoint. The
//! installed number in the database is what makes a directory the installed one, so an install takes
//! effect in one commit.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use ed25519_dalek::VerifyingKey;
use kcr_core::Day;
use kcr_core::merkle::Tree;
use kcr_core::note::{self, Checkpoint, Origin};
use kcr_core::snapshot::{self, Header};

use crate::Error;
use crate::db::Db;
use crate::installed::Installed;

const SNAPSHOT: &str = "snapshot.kcr";
const CHECKPOINT: &str = "checkpoint";

/// The database file of a data directory.
pub fn database(data: &Path) -> PathBuf {
    data.join("registry.db")
}

/// Makes a new registry in an existing, empty data directory.
pub fn init(data: &Path, origin: &Origin) -> Result<(), Error> {
    make_dir(&data.join("installed"))?;
    Db::create(&database(data), origin)
}

/// Writes `unsigned.kcr` and `unsigned.checkpoint` into `out`, a directory made here.
pub fn export(data: &Path, out: &Path, today: Day) -> Result<(), Error> {
    let mut db = Db::open(&database(data))?;
    let export = db.export()?;
    if snapshot::total(&export.entries) != export.size {
        return Err(Error::CountsMismatch);
    }
    let header = Header::of_body(export.number, today, &export.entries)?;
    if Tree::build(&export.entries)?.root() != &header.root {
        return Err(Error::Refused(kcr_core::Error::RootMismatch));
    }
    let mut file = header.encode().to_vec();
    file.extend_from_slice(export.entries.as_flattened());
    let checkpoint = Checkpoint {
        size: export.size,
        root: export.root,
    };
    let text = checkpoint.text(db.origin())?;
    make_dir(out)?;
    write_new(&out.join("unsigned.kcr"), &file)?;
    write_new(&out.join("unsigned.checkpoint"), text.as_bytes())?;
    sync_dir(out)
}

/// Verifies a signed snapshot and checkpoint and installs them. A running server serves them after
/// SIGHUP.
pub fn install(data: &Path, dir: &Path, key: &VerifyingKey) -> Result<(), Error> {
    let mut db = Db::open(&database(data))?;
    let file = read(&the_snapshot(dir)?, snapshot::MAX_FILE_BYTES)?;
    let text = read_text(&dir.join(CHECKPOINT), note::MAX_BYTES)?;
    let verified = Installed::verify(file, text, key, &mut db)?;
    let mark = *verified.mark();
    let before = db.installed()?;
    if mark.number <= before.number || mark.day <= before.day || mark.head.size < before.head.size {
        return Err(Error::NotNewer);
    }
    let root = data.join("installed");
    let home = root.join(mark.number.to_string());
    // Left by an install that stopped before its commit; nothing refers to it.
    if home.exists() {
        std::fs::remove_dir_all(&home).map_err(|_| Error::Write)?;
    }
    make_dir(&home)?;
    write_new(&home.join(SNAPSHOT), &verified.file())?;
    write_new(&home.join(CHECKPOINT), &verified.note())?;
    sync_dir(&home)?;
    sync_dir(&root)?;
    db.set_installed(&mark)?;
    if before.number != 0 {
        std::fs::remove_dir_all(root.join(before.number.to_string())).map_err(|_| Error::Write)?;
    }
    Ok(())
}

/// The installed snapshot and checkpoint, verified again; None if nothing is installed yet.
pub fn load(data: &Path, key: &VerifyingKey) -> Result<Option<Installed>, Error> {
    let mut db = Db::open(&database(data))?;
    let mark = db.installed()?;
    if mark.number == 0 {
        return Ok(None);
    }
    let home = data.join("installed").join(mark.number.to_string());
    let file = read(&home.join(SNAPSHOT), snapshot::MAX_FILE_BYTES)?;
    let text = read_text(&home.join(CHECKPOINT), note::MAX_BYTES)?;
    let installed = Installed::verify(file, text, key, &mut db)?;
    if installed.mark() != &mark {
        return Err(Error::Unpaired);
    }
    Ok(Some(installed))
}

/// The one `keepcrypt-registry-*.kcr` in a directory.
fn the_snapshot(dir: &Path) -> Result<PathBuf, Error> {
    let mut found = None;
    for item in std::fs::read_dir(dir).map_err(|_| Error::Read)? {
        let path = item.map_err(|_| Error::Read)?.path();
        let is_snapshot = match path.file_name().and_then(|name| name.to_str()) {
            Some(name) => name.starts_with("keepcrypt-registry-") && name.ends_with(".kcr"),
            None => false,
        };
        if is_snapshot && found.replace(path).is_some() {
            return Err(Error::Unpaired);
        }
    }
    found.ok_or(Error::Read)
}

/// A file of at most `most` bytes.
pub(crate) fn read(path: &Path, most: usize) -> Result<Vec<u8>, Error> {
    let file = File::open(path).map_err(|_| Error::Read)?;
    let mut out = Vec::new();
    file.take(most as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::Read)?;
    if out.len() > most {
        return Err(Error::Read);
    }
    Ok(out)
}

fn read_text(path: &Path, most: usize) -> Result<String, Error> {
    String::from_utf8(read(path, most)?).map_err(|_| Error::Read)
}

fn make_dir(path: &Path) -> Result<(), Error> {
    DirBuilder::new().create(path).map_err(|_| Error::Write)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| Error::Write)?;
    file.write_all(bytes).map_err(|_| Error::Write)?;
    file.sync_all().map_err(|_| Error::Write)
}

fn sync_dir(path: &Path) -> Result<(), Error> {
    File::open(path)
        .map_err(|_| Error::Write)?
        .sync_all()
        .map_err(|_| Error::Write)
}
