//! A node's store of verdicts across an IR bump (t-v2-ir-bump-keeps-stores-readable).
//!
//! A node reads a stored app only at the versions its release reads (`READS`: its own and the one before), so an app
//! stored two bumps back would serve no more. Nothing that serves hashes the stored bytes again: a verdict is found by
//! the bundle hash its pointer names, which is its directory, and its stored app is read as it is. So `restore` writes
//! each stored app this release reads again at this release's version, in the same file under the same key, with no
//! other line of it changed, and `unreadable` names each verdict whose stored app this release can't read.
//!
//! A put (deploy/node/put.sh) runs the `restore` of the release on the node, which writes a version both it and the
//! release coming in read, then the incoming release's `readable`, and refuses a release that can't read a store the
//! one before it could.

use temper_io::{IoFailure, directories_in, files_in, read_text, write_durably};
use temper_ir::encoding::{StoredUnread, read_stored, value_to_ir_bytes};
use temper_ir::hash::hex_of;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::verdict_record::VerdictRecord;

/// How many directories down a store holds its verdicts: a node's stores hold `<app's key prefix>/<bundle hash>/`, and
/// admission's own store `<bundle hash>/`. Nothing deeper is a verdict a node reads, and a link back up goes no further.
const LEVELS: usize = 2;
const VERDICT: &str = ".verdict";

/// A verdict's file, and what is wrong with it.
#[derive(Debug)]
pub struct Found {
    pub path: String,
    pub why: Why,
}

#[derive(Debug)]
pub enum Why {
    Io(IoFailure),
    /// No verdict a node reads: no record, or one under another name than its key's.
    NotARecord,
    /// Its stored app is not one this release reads.
    Unread(StoredUnread),
    /// Its stored app, written at this version, does not read back as the app it was, or its file would change in more
    /// than that app's line.
    NotKept,
}

impl Found {
    fn at(path: &str, why: Why) -> Self {
        Found {
            path: path.to_string(),
            why,
        }
    }

    /// Its path, then what is wrong with it.
    pub fn said(&self) -> String {
        let why = match &self.why {
            Why::Io(failure) => format!("could not be read or written: {} ({:?})", failure.doing, failure.kind),
            Why::NotARecord => "is no verdict a node reads".to_string(),
            Why::Unread(StoredUnread::Version(version)) => {
                format!("stores its app at IR {version}, which this release does not read")
            }
            Why::Unread(StoredUnread::Malformed(why)) => format!("stores no app's form: {why:?}"),
            Why::NotKept => "was not written again: its app at this version is not the app it was".to_string(),
        };
        format!("{} {why}", self.path)
    }
}

/// What a restore wrote, and the verdicts it left as they were, as this release can't read them.
pub struct Restored {
    pub written: Vec<String>,
    pub left: Vec<Found>,
}

/// Writes each stored app this release reads at this release's version, in place, and stops at the first it can't
/// write so that it reads back as the same app. One already at this version is left as it is, so a second run writes
/// nothing. Each write replaces the whole file at once (`write_durably`), so a node reading it meanwhile reads the
/// one or the other.
pub fn restore(stores: &str) -> Result<Restored, Found> {
    let mut restored = Restored {
        written: Vec::new(),
        left: Vec::new(),
    };
    for path in verdicts_in(stores)? {
        let text = text_at(&path)?;
        match restored_text(&text) {
            Ok(None) => {}
            Ok(Some(text)) => {
                write_durably(&path, &text).map_err(|failure| Found::at(&path, Why::Io(failure)))?;
                restored.written.push(path);
            }
            Err(Why::NotKept) => return Err(Found::at(&path, Why::NotKept)),
            Err(why) => restored.left.push(Found::at(&path, why)),
        }
    }
    Ok(restored)
}

/// Each verdict in these stores a node of this release would not read.
pub fn unreadable(stores: &str) -> Result<Vec<Found>, Found> {
    let mut found = Vec::new();
    for path in verdicts_in(stores)? {
        if let Some(why) = unread(&text_at(&path)?) {
            found.push(Found::at(&path, why));
        }
    }
    Ok(found)
}

/// A verdict file's text with its stored app written at this release's version and no other line changed, or nothing
/// to write: no stored app, or one already at this version. `NotKept` when the app so written would not read back as
/// the app it was; a verdict this release can't read is `NotARecord` or `Unread`, and left as it is.
pub fn restored_text(text: &str) -> Result<Option<String>, Why> {
    let record = VerdictRecord::read(text).ok_or(Why::NotARecord)?;
    let Some(stored) = &record.stored else {
        return Ok(None);
    };
    let app = read_stored(stored, depth()).map_err(Why::Unread)?;
    let now = value_to_ir_bytes(&app, depth(), depth()).map_err(|_| Why::NotKept)?;
    if now.as_slice() == stored.as_slice() {
        return Ok(None);
    }
    let mut written = record.clone();
    written.stored = Some(now.as_slice().to_vec());
    let line = |bytes: &[u8]| format!("\nstored {}\n", hex_of(bytes));
    let text = text.replacen(&line(stored), &line(now.as_slice()), 1);
    let kept = read_stored(now.as_slice(), depth()).is_ok_and(|read| read == app);
    if !kept || VerdictRecord::read(&text).as_ref() != Some(&written) {
        return Err(Why::NotKept);
    }
    Ok(Some(text))
}

/// Why a node of this release would not read this verdict file's text, if it would not.
pub fn unread(text: &str) -> Option<Why> {
    let Some(record) = VerdictRecord::read(text) else {
        return Some(Why::NotARecord);
    };
    read_stored(record.stored.as_ref()?, depth()).err().map(Why::Unread)
}

fn depth() -> DepthLeft {
    DepthLeft::of(RECURSION)
}

/// Every verdict's file in these stores, down to `LEVELS` directories. Stores that are not there hold none.
fn verdicts_in(stores: &str) -> Result<Vec<String>, Found> {
    let mut found = Vec::new();
    let mut level = vec![stores.to_string()];
    for _ in 0..=LEVELS {
        let mut below = Vec::new();
        for directory in &level {
            let files = listed(files_in(directory), directory)?;
            found.extend(files.into_iter().filter(|path| path.ends_with(VERDICT)));
            below.extend(listed(directories_in(directory), directory)?);
        }
        level = below;
    }
    Ok(found)
}

fn listed(listing: Result<Vec<String>, IoFailure>, directory: &str) -> Result<Vec<String>, Found> {
    match listing {
        Ok(paths) => Ok(paths),
        Err(failure) if failure.is_not_found() => Ok(Vec::new()),
        Err(failure) => Err(Found::at(directory, Why::Io(failure))),
    }
}

/// A verdict file's text, from a file a node reads: one whose directory and name are its key's, as a node finds it
/// (temper-serve's `verdicts_on`). Any other is no verdict, whatever it holds.
fn text_at(path: &str) -> Result<String, Found> {
    let text = read_text(path).map_err(|failure| Found::at(path, Why::Io(failure)))?;
    let named = VerdictRecord::read(&text).map(|record| format!("/{}/{}", record.key.bundle, record.key.file_name()));
    Ok(named
        .filter(|named| path.ends_with(named.as_str()))
        .map_or_else(String::new, |_| text))
}
