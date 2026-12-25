//! The verdict store (C-15): `<store>/<bundle hash>/<versions>.verdict`, one record per key, each written
//! whole. Only this file writes a record, and what serves links none of this crate.

use temper_io::{IoFailure, make_directories, read_bytes, write_durably};
use temper_ir::bundle::{SOURCE_BUNDLE_FILE, split};
use temper_ir::hash::{bundle_hash, bytes_of_hex, sha256};
use temper_ir::verdict_record::{NoText, VerdictKey, VerdictRecord};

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

/// The verdict journaled under this key, and where, if one is there and reads whole.
pub fn journaled(store: &str, key: &VerdictKey) -> Option<(VerdictRecord, String)> {
    let path = format!("{store}/{}/{}", key.bundle, key.file_name());
    let text = String::from_utf8(read_bytes(&path).ok()?).ok()?;
    let record = VerdictRecord::read(&text)?;
    (record.key == *key).then_some((record, path))
}

/// The file a proof kept in `directory` is in: named by its key's hash, so any checker's name makes a file name, and
/// holding its key, so a file is only ever taken for the question it answers.
fn kept_proof_file(directory: &str, key: &str) -> String {
    format!("{directory}/{}", sha256(key.as_bytes()).hex())
}

/// The proof kept in `directory` under `key`, if its file is there and is text.
pub fn read_kept_proof(directory: &str, key: &str) -> Option<String> {
    read_bytes(&kept_proof_file(directory, key))
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
}

/// Keeps a proof's text in `directory` under `key`, whole or not at all.
pub fn write_kept_proof(directory: &str, key: &str, text: &str) -> Result<(), IoFailure> {
    make_directories(directory)?;
    write_durably(&kept_proof_file(directory, key), text)
}

/// Whether `<store>/<bundle>/<hash>.artefact` is present and holds hex whose decoded bytes hash to `hash`.
pub fn artefact_whole(store: &str, bundle: &str, hash: &str) -> bool {
    let path = format!("{store}/{bundle}/{hash}.artefact");
    read_bytes(&path)
        .ok()
        .and_then(|raw| String::from_utf8(raw).ok())
        .and_then(|text| bytes_of_hex(text.trim()))
        .is_some_and(|bytes| sha256(&bytes).hex() == hash)
}

/// Whether `<store>/<bundle>/source.bundle` is present and hashes under `bundle_hash` to `bundle`.
pub fn source_whole(store: &str, bundle: &str) -> bool {
    let path = format!("{store}/{bundle}/{SOURCE_BUNDLE_FILE}");
    read_bytes(&path)
        .ok()
        .is_some_and(|bytes| bundle_hash(&bytes) == bundle)
}

/// Writes the bundle's own source bytes (stripped of `parent/` evidence, matching `bundle_hash`) to
/// `<store>/<bundle>/source.bundle` durably so serving nodes load through `temper-load` without stored IR.
pub fn store_source(store: &str, bundle: &str, raw_bundle: &[u8]) -> Result<String, JournalFailure> {
    let directory = format!("{store}/{bundle}");
    make_directories(&directory)?;
    let path = format!("{directory}/{SOURCE_BUNDLE_FILE}");
    let stripped = split(raw_bundle).bundle;
    write_durably(&path, &stripped)?;
    Ok(path)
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
