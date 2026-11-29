//! Reading with a size limit, and writing files that were not there before.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

use crate::Error;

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

/// A UTF-8 file of at most `most` bytes.
pub(crate) fn read_text(path: &Path, most: usize) -> Result<String, Error> {
    String::from_utf8(read(path, most)?).map_err(|_| Error::Read)
}

/// A directory that was not there before.
pub(crate) fn make_dir(path: &Path) -> Result<(), Error> {
    DirBuilder::new().create(path).map_err(|_| Error::Write)
}

/// A file that was not there before, flushed to the disk.
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| Error::Write)?;
    file.write_all(bytes).map_err(|_| Error::Write)?;
    file.sync_all().map_err(|_| Error::Write)
}
