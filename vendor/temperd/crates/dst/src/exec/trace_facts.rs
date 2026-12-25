//! What the trace check reads of the executor, as a step runs. It changes nothing a run does: each of
//! these only looks.
use super::{Cluster, Job, TaskBody};
use crate::exec::SimActor;
use std::fmt::Write;
use temperd_execution::Firing;
use temperd_execution::engine::Done;
use temperd_ownership::Activation;
use temperd_storage::db::{TimerRow, Writer};

/// Reads the rows under `prefix` from an actor's writer. On a node whose disk a landed fault changed, each row is held
/// to what this process wrote, leaving out any row whose bytes the node's own reads would refuse as disk damage while
/// keeping every row the process actually wrote (including any uncommitted or rolled-back write that stayed behind).
fn rows_from_writer(
    disk_changed: bool,
    writer: &mut Writer,
    prefix: &[u8],
) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
    if !disk_changed {
        return writer.unheld_observer().list(prefix).ok();
    }
    writer.take_seen();
    let listed = writer.unheld_observer().list(prefix).ok();
    let rows = listed.map(|listed| {
        listed
            .into_iter()
            .filter(|(key, value)| {
                writer
                    .observer()
                    .get(key)
                    .is_ok_and(|held| held.as_ref() == Some(value))
            })
            .collect()
    });
    writer.take_seen();
    rows
}

impl<A: SimActor> Cluster<A> {
    /// What this work reports when `Step::Report` next runs it. `Execution` keeps no record of a
    /// run's sends or commit that anyone outside can read, and this is the moment they are known.
    #[must_use]
    pub fn report_on_its_way(&self, node: u64, work: u64) -> Option<&Done> {
        self.next_report(node, work)
    }
    /// This work's commit has just gone through. A disk that refused it leaves what the last commit left.
    #[must_use]
    pub fn commit_went_through(&self, node: u64, work: u64) -> bool {
        let reports = self
            .nodes
            .get(&node)
            .and_then(|h| h.exec.reports.get(&work));
        reports.is_some_and(|reports| {
            reports
                .iter()
                .any(|done| matches!(done, Done::Committed { .. }))
        })
    }
    /// The timer a run has just taken, in its own transaction.
    #[must_use]
    pub fn firing_of(&self, node: u64, work: u64) -> Option<&Firing> {
        match &self.nodes.get(&node)?.exec.tasks.get(&work)?.body {
            TaskBody::Handler { firing, .. } => firing.as_ref(),
            TaskBody::Hook { .. } => None,
        }
    }
    /// The activation a commit that has not run yet belongs to.
    #[must_use]
    pub fn commit_on_its_way(&self, node: u64, work: u64) -> Option<&Activation> {
        match self.nodes.get(&node)?.exec.jobs.get(&work)? {
            Job::Commit { activation, .. } => Some(activation),
            _ => None,
        }
    }
    /// The commit this node's database stands at, read from its writer.
    #[must_use]
    pub fn commit_now(&self, node: u64, actor: &str) -> Option<u64> {
        let h = self.nodes.get(&node)?;
        if !h.local.has(actor) {
            return None;
        }
        Some(h.local.slot(actor).ok()?.writer().ok()?.seq())
    }
    /// The timers this node's database shows now, through its own connection.
    #[must_use]
    pub fn timers_now(&self, node: u64, actor: &str) -> Option<Vec<TimerRow>> {
        let h = self.nodes.get(&node)?;
        if !h.local.has(actor) {
            return None;
        }
        let slot = h.local.slot(actor).ok()?;
        slot.observe_unheld(|txn| txn.timers()).ok()
    }
    /// The rows under a prefix that this node's database shows now, through its own connection, so an
    /// open run's writes count. On a node whose disk a fault changed (`Self::disk_changed`) each row
    /// is held to what the process wrote, as [`Self::rows_of_commit_on_its_way`] does, so a byte a
    /// disk fault flipped in an already-committed row is not reported as a write left behind by a
    /// rolled-back run while any genuine leftover write the process made still reads. `None` when the
    /// database is not here or has been closed.
    #[must_use]
    pub fn rows_now(
        &self,
        node: u64,
        actor: &str,
        prefix: &[u8],
    ) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
        let h = self.nodes.get(&node)?;
        if !h.local.has(actor) {
            return None;
        }
        let slot = h.local.slot(actor).ok()?;
        if slot.is_closed() {
            return None;
        }
        let mut writer = slot.writer().ok()?;
        rows_from_writer(self.disk_changed(node), &mut writer, prefix)
    }
    /// Every row a commit that has not run yet will leave, read through its own slot, which is where it
    /// lands even after a fence has closed that slot to anything else. On a node whose disk a fault changed
    /// (`Self::disk_changed`) each row is held to what the process wrote, as the harness's other reads of
    /// rows there are (`Self::rows_read_back`), and a row whose held read gives back anything else is left out:
    /// bytes the node's own reads would restore from the bucket are no commit's rows. The rows the process wrote,
    /// this commit's among them, are still its rows: a fault that changed one older row does not hide what the
    /// commit made (one app seed 2, trace e4dff852a54699ee: a timer's commit of `commit/4` read as
    /// none because the fault had changed `commit/0`, so a later restore holding it was called a stray).
    #[must_use]
    pub fn rows_of_commit_on_its_way(
        &self,
        node: u64,
        work: u64,
    ) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
        let Job::Commit { slot, .. } = self.nodes.get(&node)?.exec.jobs.get(&work)? else {
            return None;
        };
        let mut writer = slot.writer().ok()?;
        rows_from_writer(self.disk_changed(node), &mut writer, b"")
    }
    /// A digest of every row and timer this node's database shows now, through its own connection,
    /// so an open run's writes count. `None` when the database is not here or has been closed.
    #[must_use]
    pub fn rows_digest(&self, node: u64, actor: &str) -> Option<u64> {
        let h = self.nodes.get(&node)?;
        if !h.local.has(actor) {
            return None;
        }
        let slot = h.local.slot(actor).ok()?;
        slot.observe_unheld(digest_of).ok()
    }
    /// As [`Self::rows_digest`], but read held to what the node's process wrote, so `None` where the read met anything
    /// else: for the recording's read at a run's start on a node whose disk a fault changed, which read nothing at all
    /// there before reads were held. It marks nothing.
    #[must_use]
    pub fn rows_digest_held(&self, node: u64, actor: &str) -> Option<u64> {
        let h = self.nodes.get(&node)?;
        if !h.local.has(actor) {
            return None;
        }
        h.local.slot(actor).ok()?.observe(digest_of).ok()
    }
}

/// FNV-1a, folded as it goes. Rows are read on every commit, and printing them into a string, a byte
/// at a time, is most of what a sweep of crash points costs. Each list and each value says its length
/// first, so two different lists of rows are two different inputs, as their printed text would be.
struct ShownDigest(u64);

impl ShownDigest {
    fn byte(&mut self, byte: u8) {
        self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    fn text(&mut self, text: &[u8]) {
        for byte in text {
            self.byte(*byte);
        }
    }
    fn length(&mut self, length: usize) {
        self.text(&(length as u64).to_le_bytes());
    }
    fn bytes(&mut self, bytes: &[u8]) {
        self.length(bytes.len());
        self.text(bytes);
    }
    fn rows(&mut self, rows: &[(Vec<u8>, Vec<u8>)]) {
        self.length(rows.len());
        for (key, value) in rows {
            self.bytes(key);
            self.bytes(value);
        }
    }
}

impl Write for ShownDigest {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.text(text.as_bytes());
        Ok(())
    }
}

/// A digest of every row and timer a read of a database shows.
fn digest_of(
    txn: &mut temperd_storage::db::Txn<'_>,
) -> Result<u64, temperd_storage::failure::Failure> {
    let mut digest = ShownDigest(0xcbf2_9ce4_8422_2325);
    digest.rows(&txn.list(b"")?);
    digest.text(b" ");
    write!(digest, "{:?}", txn.timers()?).map_err(|e| e.to_string())?;
    Ok(digest.0)
}
