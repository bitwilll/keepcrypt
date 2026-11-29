//! The registry server (registry/README.md; docs/seal-watchonly-braille.md, "Registry service spec").
//!
//! - `api`: the HTTP interface. `db`: SQLite, the one writer. `installed`: the signed snapshot and
//!   checkpoint being served. `pages`: registry/web's built files. `operate`: init, export, install.
//! - Nothing about a request is logged or stored: no address, user agent, cookie or code. Every refusal
//!   is a status with no body.
#![forbid(unsafe_code)]

pub mod api;
pub mod db;
pub mod installed;
pub mod operate;
pub mod pages;

use std::time::{SystemTime, UNIX_EPOCH};

use kcr_core::Day;

/// Why a command failed. No variant holds input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("usage: kcr-server init|serve|export|install (see src/main.rs)")]
    Usage,
    #[error("the database")]
    Database,
    #[error("a file could not be read")]
    Read,
    #[error("a file could not be written, or is already there")]
    Write,
    #[error("the pages do not match their manifest")]
    Pages,
    #[error("the clock")]
    Clock,
    #[error("the listening socket")]
    Listen,
    #[error("the registry holds more than a snapshot can")]
    Full,
    #[error("the counts do not add up to the log's size")]
    CountsMismatch,
    #[error("the snapshot is not newer than the installed one")]
    NotNewer,
    #[error("the snapshot and checkpoint do not belong together")]
    Unpaired,
    #[error("{0}")]
    Refused(#[from] kcr_core::Error),
}

impl From<rusqlite::Error> for Error {
    /// rusqlite's text is dropped: it can quote SQL and values.
    fn from(_: rusqlite::Error) -> Self {
        Self::Database
    }
}

/// Today's UTC date and the running minute, from the system clock.
pub fn now() -> Result<(Day, u64), Error> {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Clock)?
        .as_secs();
    Ok((Day::from_unix(since)?, since / 60))
}
