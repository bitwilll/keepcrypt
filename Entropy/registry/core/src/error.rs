//! Every refusal. The snapshot and proof names are keepcrypt-core's `SnapshotError` names, so
//! vectors/kcr.json's expected errors read the same here. No variant holds input.

/// Why something was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("not a canonical seal code")]
    BadCode,
    #[error("not a usable registry key")]
    BadKey,
    #[error("too short")]
    TooShort,
    #[error("wrong magic")]
    BadMagic,
    #[error("unknown format version")]
    BadVersion,
    #[error("wrong signature")]
    BadSignature,
    #[error("not a real date")]
    BadDate,
    #[error("too many entries")]
    TooManyEntries,
    #[error("wrong length")]
    BadLength,
    #[error("entries out of order")]
    Unsorted,
    #[error("duplicate entry")]
    Duplicate,
    #[error("entry with a zero count")]
    ZeroCount,
    #[error("the bucket root does not match")]
    RootMismatch,
    #[error("no such bucket")]
    BucketOutOfRange,
    #[error("entry outside its bucket")]
    EntryOutsideBucket,
    #[error("more entries than the snapshot holds")]
    ProofCount,
    #[error("a bucket holds too many entries")]
    BucketTooLarge,
    #[error("not a log origin")]
    BadOrigin,
    #[error("not a checkpoint of this log")]
    BadCheckpoint,
    #[error("the log does not match its checkpoint")]
    LogMismatch,
    #[error("not a rotation statement")]
    BadRotation,
}
