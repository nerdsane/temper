//! The verdict store (C-15): `<store>/<bundle hash>/<versions>.verdict`, one record per key, each written
//! whole. Only this file writes a record, and what serves links none of this crate.

use temper_io::{IoFailure, make_directories, write_durably};
use temper_ir::verdict_record::{NoText, VerdictRecord};

/// Why a verdict was not journaled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JournalFailure {
    Io(IoFailure),
    /// A value would break a record's one-line-per-value form.
    NotOneLine {
        value: String,
    },
    /// An actor's name would break a log position's `<actor> <position>` form.
    NotOneWord {
        value: String,
    },
}

impl From<IoFailure> for JournalFailure {
    fn from(failure: IoFailure) -> Self {
        JournalFailure::Io(failure)
    }
}

/// A record's text, which says the same to whoever reads it.
pub fn record_text(record: &VerdictRecord) -> Result<String, JournalFailure> {
    record.text().map_err(|failure| match failure {
        NoText::NotOneLine { value } => JournalFailure::NotOneLine { value },
        NoText::NotOneWord { value } => JournalFailure::NotOneWord { value },
    })
}

/// Journals a verdict under its key and says where. The same key again replaces what is there: admission
/// on the same inputs writes the same bytes.
pub fn journal(store: &str, record: &VerdictRecord) -> Result<String, JournalFailure> {
    let _span = temper_io::telemetry::begin("admission.journal");
    let text = record_text(record)?;
    let directory = format!("{store}/{}", record.key.bundle);
    make_directories(&directory)?;
    let path = format!("{directory}/{}", record.key.file_name());
    write_durably(&path, &text)?;
    Ok(path)
}
