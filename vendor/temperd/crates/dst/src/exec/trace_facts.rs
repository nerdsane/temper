//! What the trace check reads of the executor, as a step runs. It changes nothing a run does: each of
//! these only looks.
use super::{Cluster, Job, TaskBody};
use std::fmt::Write;
use temperd_execution::Firing;
use temperd_execution::actor::Actor;
use temperd_execution::engine::Done;
use temperd_ownership::Activation;
use temperd_storage::db::TimerRow;

impl<A: Actor> Cluster<A> {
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
        slot.call(true, |txn| txn.timers()).ok()
    }
    /// The rows under a prefix that this node's database shows now, through its own connection, so an
    /// open run's writes count. `None` when the database is not here or has been closed.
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
        slot.call(true, |txn| txn.list(prefix)).ok()
    }
    /// Every row a commit that has not run yet will leave, read through its own slot, which is where it
    /// lands even after a fence has closed that slot to anything else.
    #[must_use]
    pub fn rows_of_commit_on_its_way(
        &self,
        node: u64,
        work: u64,
    ) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
        match self.nodes.get(&node)?.exec.jobs.get(&work)? {
            Job::Commit { slot, .. } => slot.writer().ok()?.reader().list(b"").ok(),
            _ => None,
        }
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
        slot.call(true, |txn| {
            let mut digest = ShownDigest(0xcbf2_9ce4_8422_2325);
            digest.rows(&txn.list(b"")?);
            digest.text(b" ");
            write!(digest, "{:?}", txn.timers()?).map_err(|e| e.to_string())?;
            Ok(digest.0)
        })
        .ok()
    }
}

/// FNV-1a over the text `{:?}` shows, folded as it goes. Rows are read on every commit, and printing
/// them into a string, a byte at a time, is most of what a sweep of crash points costs. The rows are
/// spelled out here for that, and they hash to what `format!("{rows:?}")` would.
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
    /// `[1, 22, 255]`
    fn bytes(&mut self, bytes: &[u8]) {
        self.byte(b'[');
        for (at, value) in bytes.iter().enumerate() {
            if at != 0 {
                self.text(b", ");
            }
            if *value >= 100 {
                self.byte(b'0' + value / 100);
            }
            if *value >= 10 {
                self.byte(b'0' + value / 10 % 10);
            }
            self.byte(b'0' + value % 10);
        }
        self.byte(b']');
    }
    /// `[([1], [2]), ([3], [4])]`
    fn rows(&mut self, rows: &[(Vec<u8>, Vec<u8>)]) {
        self.byte(b'[');
        for (at, (key, value)) in rows.iter().enumerate() {
            if at != 0 {
                self.text(b", ");
            }
            self.byte(b'(');
            self.bytes(key);
            self.text(b", ");
            self.bytes(value);
            self.byte(b')');
        }
        self.byte(b']');
    }
}

impl Write for ShownDigest {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.text(text.as_bytes());
        Ok(())
    }
}
