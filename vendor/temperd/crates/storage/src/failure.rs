//! Why storage failed: what it said, for a person, and what that comes to, for a program, which reads the type and
//! never the words.
use std::fmt;

/// What a failure of storage comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    /// A stored file does not read as one, so it says something of what the actor holds.
    FileUnreadable,
    /// The disk has no room, SQLite met an I/O error on it, or it gave back what this process never wrote there
    /// (`crate::written`). None says anything of what the actor holds: the bucket holds that.
    DiskRefused,
    /// A transaction would have grown the database past [`crate::Config::max_db_bytes`], so storage rolled it back.
    /// SQLite's own "database or disk is full" is never this: it can't say which of the two it met.
    AtItsCap,
    /// Anything else.
    Other,
}

/// What failed and what it comes to. Any text is [`FailureKind::Other`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub kind: FailureKind,
    pub said: String,
}

impl Failure {
    #[must_use]
    pub const fn new(kind: FailureKind, said: String) -> Self {
        Self { kind, said }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.said)
    }
}

impl From<String> for Failure {
    fn from(said: String) -> Self {
        Self::new(FailureKind::Other, said)
    }
}

impl From<&str> for Failure {
    fn from(said: &str) -> Self {
        said.to_owned().into()
    }
}

impl From<Failure> for String {
    fn from(failure: Failure) -> Self {
        failure.said
    }
}

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        let kind = match error.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DiskFull | rusqlite::ErrorCode::SystemIoFailure) => {
                FailureKind::DiskRefused
            }
            _ => FailureKind::Other,
        };
        Self::new(kind, error.to_string())
    }
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        let kind = match error.kind() {
            std::io::ErrorKind::StorageFull => FailureKind::DiskRefused,
            _ => FailureKind::Other,
        };
        Self::new(kind, error.to_string())
    }
}
