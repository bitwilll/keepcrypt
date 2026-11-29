//! The offline signer (registry/README.md, "Daily export", "Key", "Rotation"). It checks an unsigned
//! export by itself, then signs it. The only registry code that holds the signing key.
//!
//! - `sign`: refuses an export whose order, counts, bucket root, header or checkpoint is wrong, whose
//!   counts do not sum to the log's size, or that does not come after the last one signed. The last one
//!   is proved by its own signed files, so there is no state file to lose or edit.
//! - `rotate`: the statement that hands over to a new key.
//! - Nothing is overwritten, no randomness is drawn (Ed25519 signing needs none), and the key is wiped.
#![forbid(unsafe_code)]

mod files;
mod key;

use std::path::Path;

use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use kcr_core::merkle::Tree;
use kcr_core::note::{self, Checkpoint, Origin};
use kcr_core::snapshot::{self, HEADER_BYTES, Snapshot};
use kcr_core::{Day, rotate};

pub use key::{parse as parse_key, read as read_key};

/// Why the signer refused. No variant holds input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("usage: kcr-signer public|sign|rotate (see registry/README.md)")]
    Usage,
    #[error("a file could not be read")]
    Read,
    #[error("a file could not be written, or is already there")]
    Write,
    #[error("not an unencrypted Ed25519 PKCS#8 PEM key")]
    BadKeyFile,
    #[error("the export: {0}")]
    Export(kcr_core::Error),
    #[error("the last signed files: {0}")]
    Last(kcr_core::Error),
    #[error("the snapshot number is not above the last one")]
    OldNumber,
    #[error("the day is not after the last one")]
    OldDay,
    #[error("the log is not an extension of the last one")]
    OldLog,
    #[error("the counts do not add up to the log's size")]
    CountsMismatch,
    #[error("the new key or the day: {0}")]
    Rotation(kcr_core::Error),
    #[error("the signature just made does not verify")]
    SelfCheck,
}

/// The last signed snapshot and checkpoint, and the key that signed them.
pub struct Last<'a> {
    pub snapshot: &'a Path,
    pub checkpoint: &'a Path,
    pub key: VerifyingKey,
}

/// Checks `input`/unsigned.kcr and unsigned.checkpoint, and writes the signed pair into `out`, a
/// directory made here. `last` is None only for a registry's first snapshot.
pub fn sign(
    key: &SigningKey,
    origin: &Origin,
    input: &Path,
    out: &Path,
    last: Option<Last<'_>>,
) -> Result<(), Error> {
    let export = files::read(&input.join("unsigned.kcr"), snapshot::MAX_FILE_BYTES)?;
    let text = files::read_text(&input.join("unsigned.checkpoint"), note::MAX_BYTES)?;
    let checked = Snapshot::check_unsigned(&export).map_err(Error::Export)?;
    // A bucket too large for a proof would leave its seals without an answer.
    Tree::build(checked.entries).map_err(Error::Export)?;
    let checkpoint = Checkpoint::parse(&text, origin).map_err(Error::Export)?;
    if snapshot::total(checked.entries) != checkpoint.size {
        return Err(Error::CountsMismatch);
    }
    if let Some(last) = last {
        check_after(&checked, &checkpoint, origin, &last)?;
    }

    let public = key.verifying_key();
    let mut file = Vec::with_capacity(export.len() + 64);
    let (header, body) = export.split_at(HEADER_BYTES);
    file.extend_from_slice(header);
    file.extend_from_slice(&key.sign(header).to_bytes());
    file.extend_from_slice(body);
    let signature = key.sign(text.as_bytes()).to_bytes();
    let signed_note =
        note::signed(&text, origin.as_str(), &public, &signature).map_err(Error::Export)?;
    if Snapshot::verify(&file, &public) != Ok(checked)
        || note::verify_checkpoint(&signed_note, origin, &public) != Ok(checkpoint)
    {
        return Err(Error::SelfCheck);
    }

    files::make_dir(out)?;
    files::write_new(&out.join(snapshot::file_name(checked.header.day)), &file)?;
    files::write_new(&out.join("checkpoint"), signed_note.as_bytes())
}

/// The number and the day are above the last ones, and the log has not shrunk or changed in place.
fn check_after(
    now: &Snapshot<'_>,
    checkpoint: &Checkpoint,
    origin: &Origin,
    last: &Last<'_>,
) -> Result<(), Error> {
    let file = files::read(last.snapshot, snapshot::MAX_FILE_BYTES)?;
    let before = Snapshot::verify(&file, &last.key).map_err(Error::Last)?;
    let text = files::read_text(last.checkpoint, note::MAX_BYTES)?;
    let head = note::verify_checkpoint(&text, origin, &last.key).map_err(Error::Last)?;
    if snapshot::total(before.entries) != head.size {
        return Err(Error::Last(kcr_core::Error::LogMismatch));
    }
    if now.header.number <= before.header.number {
        return Err(Error::OldNumber);
    }
    if now.header.day <= before.header.day {
        return Err(Error::OldDay);
    }
    if checkpoint.size < head.size || (checkpoint.size == head.size && checkpoint.root != head.root)
    {
        return Err(Error::OldLog);
    }
    Ok(())
}

/// Writes the rotation statement from `key` to `new` as the new file `out`.
pub fn rotate(key: &SigningKey, new: &VerifyingKey, day: Day, out: &Path) -> Result<(), Error> {
    let old = key.verifying_key();
    let message = rotate::message(&old, new, day).map_err(Error::Rotation)?;
    let mut statement = message.to_vec();
    statement.extend_from_slice(&key.sign(&message).to_bytes());
    if rotate::verify(&statement, &old) != Ok((*new, day)) {
        return Err(Error::SelfCheck);
    }
    files::write_new(out, &statement)
}
