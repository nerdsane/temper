//! What this process wrote of one actor's database, kept in memory, and each read of it held to that (DST findings 6).
//!
//! SQLite reads an actor's files through a disk layer that checks nothing, and this crate forbids the unsafe code a
//! checking disk layer of its own would take. So a byte the disk changed where it lay would be read as written: a
//! row's value changed, a row read under another key, or a row not found at all. Instead the writer keeps what it last
//! wrote of each row of the tables this crate owns: a CRC-64 of each key-value row's value under its key, each timer's
//! row whole, and the wake row. Every read through [`crate::db::Txn`] is held to that record:
//!
//! - a row found holds what was written under its key;
//! - a row not found was never written, or was deleted;
//! - a list or a page holds exactly the rows written under its prefix.
//!
//! A read that differs marks the database damaged (`Damage`). Nothing of a damaged database is served or stored:
//! - every later read fails;
//! - its commit and rollback fail, so the engine fails the activation;
//! - its capturer refuses every pass.
//!
//! The next claim then restores the actor from the bucket, which holds what counts. The record is built from the
//! database in the same call that installed or opened it, so nothing changes the disk between that write and that
//! read. A transaction's writes are staged, then kept at its commit or dropped at its rollback. The record costs a key
//! and 8 bytes for each key-value row, and each timer row whole. The actor's own SQL (`Txn::sql`) reads tables this
//! record does not hold, and is not checked.
use crate::{
    db::TimerRow,
    failure::{Failure, FailureKind},
};
use crc::{CRC_64_GO_ISO, Crc};
use rusqlite::Connection;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

type Result<T = ()> = std::result::Result<T, Failure>;

const CRC: Crc<u64, crc::Table<16>> = Crc::<u64, crc::Table<16>>::new(&CRC_64_GO_ISO);

/// A CRC-64 of one value.
#[must_use]
pub fn sum(value: &[u8]) -> u64 {
    CRC.checksum(value)
}

/// Whether a database has read back what was never written to it, shared by its writer and its capturer.
#[derive(Clone, Debug, Default)]
pub struct Damage(Arc<AtomicBool>);

impl Damage {
    /// The database read back what this process never wrote: from here on it is refused.
    pub fn found(&self, what: String) -> Failure {
        self.0.store(true, Ordering::Relaxed);
        damaged(&what)
    }
    /// What a read that met what this process never wrote fails with, marking nothing: an observer's.
    #[must_use]
    pub fn seen(&self, what: &str) -> Failure {
        damaged(what)
    }
    /// Whether it has.
    #[must_use]
    pub fn is_found(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    /// Refused, if it has.
    pub fn refused(&self) -> Result {
        if self.0.load(Ordering::Relaxed) {
            return Err(damaged("an earlier read found it changed where it lay"));
        }
        Ok(())
    }
    /// A read SQLite answers by calling the database corrupt is damage too, which says nothing of what the actor
    /// holds: the local copy failed, not the bucket's.
    pub fn of(&self, failure: Failure, corrupt: bool) -> Failure {
        if corrupt {
            return self.found(failure.said);
        }
        failure
    }
    /// What a statement on this database failed with, whichever statement it was: SQLite calling the database corrupt,
    /// or not a database at all, is damage (`Self::of`). The one rule for every statement the database runs on its own
    /// files: its open, its handlers' transactions and reads, and its capturer's.
    pub fn of_sqlite(&self, error: rusqlite::Error) -> Failure {
        let corrupt = corrupt(&error);
        self.of(error.into(), corrupt)
    }
}

/// Whether SQLite answered by calling the database corrupt, or not a database at all.
#[must_use]
pub fn corrupt(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase)
    )
}

/// What a damaged database's reads fail with: the disk's, which says nothing of what the actor holds.
fn damaged(what: &str) -> Failure {
    Failure::new(
        FailureKind::DiskRefused,
        format!("this database read back what this process never wrote to it: {what}"),
    )
}

/// What this process wrote of the tables it owns, and the open transaction's writes, staged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    kv: BTreeMap<Vec<u8>, u64>,
    timers: BTreeMap<String, TimerRow>,
    current: Option<String>,
    next_generation: i64,
    staged: Staged,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Staged {
    kv: BTreeMap<Vec<u8>, Option<u64>>,
    timers: BTreeMap<String, Option<TimerRow>>,
    current: Option<Option<String>>,
    next_generation: Option<i64>,
}

impl Written {
    /// What a database holds now, read whole: for a database this process has just written, in the same call.
    pub fn read(c: &Connection, timers: Vec<TimerRow>, damage: &Damage) -> Result<Self> {
        let failed = |error| damage.of_sqlite(error);
        let mut kv = BTreeMap::new();
        let mut query = c
            .prepare("SELECT key, value FROM _temperd_kv ORDER BY key")
            .map_err(failed)?;
        let rows = query
            .query_map([], |r| {
                Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))
            })
            .map_err(failed)?;
        for row in rows {
            let (key, value) = row.map_err(failed)?;
            kv.insert(key, sum(&value));
        }
        let (current, next_generation) = c
            .query_row(
                "SELECT current, next_generation FROM _temperd_wake",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(failed)?;
        Ok(Self {
            kv,
            timers: timers
                .into_iter()
                .map(|row| (row.name.clone(), row))
                .collect(),
            current,
            next_generation,
            staged: Staged::default(),
        })
    }

    /// The open transaction's writes become what was written.
    pub fn keep(&mut self) {
        let staged = std::mem::take(&mut self.staged);
        for (key, value) in staged.kv {
            match value {
                Some(sum) => drop(self.kv.insert(key, sum)),
                None => drop(self.kv.remove(&key)),
            }
        }
        for (name, row) in staged.timers {
            match row {
                Some(row) => drop(self.timers.insert(name, row)),
                None => drop(self.timers.remove(&name)),
            }
        }
        if let Some(current) = staged.current {
            self.current = current;
        }
        if let Some(next) = staged.next_generation {
            self.next_generation = next;
        }
    }
    /// The open transaction's writes go.
    pub fn drop_staged(&mut self) {
        self.staged = Staged::default();
    }

    // ---- Key-value rows ----

    fn kv_sum(&self, key: &[u8]) -> Option<u64> {
        match self.staged.kv.get(key) {
            Some(staged) => *staged,
            None => self.kv.get(key).copied(),
        }
    }
    pub fn put(&mut self, key: &[u8], value: &[u8]) {
        self.staged.kv.insert(key.to_vec(), Some(sum(value)));
    }
    pub fn delete(&mut self, key: &[u8]) {
        self.staged.kv.insert(key.to_vec(), None);
    }
    /// A read of one key found this, or nothing.
    pub fn check_get(&self, key: &[u8], found: Option<&[u8]>) -> std::result::Result<(), String> {
        let written = self.kv_sum(key);
        if found.map(sum) == written {
            return Ok(());
        }
        Err(match (found, written) {
            (Some(_), Some(_)) => {
                format!("the row under key {key:?} holds a value this process never wrote there")
            }
            (Some(_), None) => format!(
                "a row under key {key:?} was found, which this process never wrote or deleted"
            ),
            (None, _) => {
                format!("the row under key {key:?} read as absent, and this process wrote it")
            }
        })
    }
    /// Every row written under a prefix, from `start` on, in key order, with its value's sum.
    fn under(&self, prefix: &[u8], start: &[u8]) -> Vec<(Vec<u8>, u64)> {
        let from = start.max(prefix).to_vec();
        let mut rows: BTreeMap<Vec<u8>, u64> = self
            .kv
            .range(from.clone()..)
            .take_while(|(key, _)| key.starts_with(prefix))
            .map(|(key, sum)| (key.clone(), *sum))
            .collect();
        for (key, staged) in self.staged.kv.range(from..) {
            if !key.starts_with(prefix) {
                break;
            }
            match staged {
                Some(sum) => drop(rows.insert(key.clone(), *sum)),
                None => drop(rows.remove(key)),
            }
        }
        rows.into_iter().collect()
    }
    /// A list from `start` under `prefix`, of at most `limit` rows when there is one, read these rows.
    pub fn check_list(
        &self,
        prefix: &[u8],
        start: &[u8],
        limit: Option<usize>,
        read: &[(Vec<u8>, Vec<u8>)],
    ) -> std::result::Result<(), String> {
        let written = self.under(prefix, start);
        let written = match limit {
            Some(limit) => &written[..written.len().min(limit)],
            None => &written[..],
        };
        let written: Vec<(&[u8], u64)> = written
            .iter()
            .map(|(key, sum)| (key.as_slice(), *sum))
            .collect();
        let read: Vec<(&[u8], u64)> = read
            .iter()
            .map(|(key, value)| (key.as_slice(), sum(value)))
            .collect();
        differs(|| format!("a list under {prefix:?}"), &written, &read).map_or(Ok(()), Err)
    }

    /// Rows an observer read from the database's committed files, outside every connection, under `prefix`, each by
    /// its key and its value's sum (`sum`), are those this process committed there: the open transaction's writes,
    /// which no committed file holds, are not among them.
    pub fn check_committed(
        &self,
        prefix: &[u8],
        read: &[(&[u8], u64)],
    ) -> std::result::Result<(), String> {
        let written: Vec<(&[u8], u64)> = self
            .kv
            .range(prefix.to_vec()..)
            .take_while(|(key, _)| key.starts_with(prefix))
            .map(|(key, sum)| (key.as_slice(), *sum))
            .collect();
        differs(
            || format!("the committed files under {prefix:?}"),
            &written,
            read,
        )
        .map_or(Ok(()), Err)
    }

    // ---- Timers and the wake row ----

    fn timer_now(&self, name: &str) -> Option<&TimerRow> {
        match self.staged.timers.get(name) {
            Some(staged) => staged.as_ref(),
            None => self.timers.get(name),
        }
    }
    /// Every timer written, in firing order.
    fn timers_now(&self) -> Vec<TimerRow> {
        let mut rows: BTreeMap<&str, &TimerRow> = self
            .timers
            .iter()
            .map(|(name, row)| (name.as_str(), row))
            .collect();
        for (name, staged) in &self.staged.timers {
            match staged {
                Some(row) => drop(rows.insert(name.as_str(), row)),
                None => drop(rows.remove(name.as_str())),
            }
        }
        let mut rows: Vec<TimerRow> = rows.into_values().cloned().collect();
        rows.sort_by(|a, b| (a.deadline_ms, &a.name).cmp(&(b.deadline_ms, &b.name)));
        rows
    }
    pub fn set_timer(&mut self, row: TimerRow) {
        self.staged.timers.insert(row.name.clone(), Some(row));
    }
    pub fn remove_timer(&mut self, name: &str) {
        self.staged.timers.insert(name.to_owned(), None);
    }
    /// This timer's row as written, if it is this setting of it.
    #[must_use]
    pub fn timer_of(&self, name: &str, generation: u64) -> Option<TimerRow> {
        self.timer_now(name)
            .filter(|row| row.generation == generation)
            .cloned()
    }
    pub fn check_timer(
        &self,
        name: &str,
        found: Option<&TimerRow>,
    ) -> std::result::Result<(), String> {
        if found == self.timer_now(name) {
            return Ok(());
        }
        Err(format!(
            "timer {name:?} read as {found:?}, and was written as {:?}",
            self.timer_now(name)
        ))
    }
    pub fn check_timers(&self, found: &[TimerRow]) -> std::result::Result<(), String> {
        let written = self.timers_now();
        if found == written.as_slice() {
            return Ok(());
        }
        Err(format!(
            "the timers read as {} rows, and {} were written",
            found.len(),
            written.len()
        ))
    }
    /// The first timer due by `now_ms`, in firing order, read as this.
    pub fn check_next_due(
        &self,
        now_ms: u64,
        found: Option<&TimerRow>,
    ) -> std::result::Result<(), String> {
        let written = self.timers_now();
        let due = written.iter().find(|row| row.deadline_ms <= now_ms);
        if found == due {
            return Ok(());
        }
        Err(format!(
            "the next timer due read as {found:?}, and the one written was {due:?}"
        ))
    }
    /// The earliest deadline and the current entry, read as these.
    pub fn check_summary(
        &self,
        earliest: Option<u64>,
        current: Option<&str>,
    ) -> std::result::Result<(), String> {
        let written = self.timers_now().iter().map(|row| row.deadline_ms).min();
        let current_written = self.current_now();
        if earliest == written && current == current_written.as_deref() {
            return Ok(());
        }
        Err(format!(
            "the timers' summary read as {earliest:?} and {current:?}, and was written as {written:?} and \
             {current_written:?}"
        ))
    }
    fn current_now(&self) -> Option<String> {
        match &self.staged.current {
            Some(current) => current.clone(),
            None => self.current.clone(),
        }
    }
    pub fn set_current(&mut self, current: Option<&str>) {
        self.staged.current = Some(current.map(str::to_owned));
    }
    fn next_generation_now(&self) -> i64 {
        self.staged.next_generation.unwrap_or(self.next_generation)
    }
    /// The next generation read as this, which a timer's setting takes and moves on.
    pub fn take_generation(&mut self, found: i64) -> std::result::Result<(), String> {
        let written = self.next_generation_now();
        if found != written {
            return Err(format!(
                "the next timer generation read as {found}, and was written as {written}"
            ));
        }
        self.staged.next_generation = Some(written.saturating_add(1));
        Ok(())
    }
}

/// Where rows read differ from rows written, each row its key and its value's sum, both in key order: the first row
/// that differs, by its place and its key, or the two counts where one list only holds more rows. What was read is
/// named (`what`) only where they differ.
fn differs(
    what: impl FnOnce() -> String,
    written: &[(&[u8], u64)],
    read: &[(&[u8], u64)],
) -> Option<String> {
    let at = written
        .iter()
        .zip(read)
        .position(|(written, read)| written != read);
    if at.is_none() && written.len() == read.len() {
        return None;
    }
    let what = what();
    match at {
        None => Some(format!(
            "{what} read {} rows, and {} were written there",
            read.len(),
            written.len()
        )),
        Some(at) if written[at].0 == read[at].0 => Some(format!(
            "{what} read its row {at} under key {:?} with a value this process never wrote there",
            read[at].0
        )),
        Some(at) => Some(format!(
            "{what} read its row {at} under key {:?}, where this process wrote key {:?}",
            read[at].0, written[at].0
        )),
    }
}
