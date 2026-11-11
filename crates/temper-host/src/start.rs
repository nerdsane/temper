//! A node's first start (S-CLUSTER-02) as a node's program runs it: what it asks the cluster's log when it boots, and how,
//! the one `temper-serve` runs before it takes a request and the simulator runs on each of its nodes. Nothing here does
//! I/O. A node lists the log's files, asks the log and waits, each its own way, and tells this what came.
//!
//! Each ask goes as the log's door would take it: the log's files are listed first, and on a log with none, the one read
//! a start asks is told what it finds on no rows, with no claim, as a caller's read is at the door
//! ([`a_start_told_on_nothing`]). Any other ask, and an ask of a log with files, goes to the log. A listing that failed is
//! no answer. Nothing to ask now may be an ask's wait to go again, and nothing to ask past that wait is the start's end.

use temper_ir::limits::BOOT_ASK_AGAIN;
use temper_kernel::MachineError;
use temper_kernel::platform::a_start_told_on_nothing;
use temper_kernel::scope::{InputError, RunningScope};
use temper_kernel::start::{NodeStarts, OperatorConfig};

/// What a node's start does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartWork {
    /// List the cluster's log's files, read-only, and tell [`Starting::listed`] what that found.
    List,
    /// Wait this many milliseconds on the node's clock, then ask [`Starting::next`] again.
    Wait(u64),
    /// The start has asked everything it asks.
    Done,
}

/// What came of a listing of the cluster's log's files, for the ask it was made for. Whatever it is, [`Starting::heard`]
/// is told next what reply came of it: the log's, the one told here, or none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtTheLog {
    /// Ask the log this.
    Ask(Vec<u8>),
    /// On a log with no files, this is what the start is told, with no claim.
    Told(Vec<u8>),
    /// The listing failed, which is no answer.
    ListingFailed,
    /// What the start asked could not be read, which is no answer.
    Unreadable(MachineError),
}

/// One life of a node's first start.
#[derive(Clone, Debug)]
pub struct Starting {
    starts: NodeStarts,
    /// The ask a listing is out for.
    asking: Option<Vec<u8>>,
    /// The last look found nothing to ask, and waited.
    waited: bool,
    done: bool,
}

impl Starting {
    /// A life of a node that booted on this configuration.
    #[must_use]
    pub fn booted_on(config: &OperatorConfig) -> Self {
        Self {
            starts: NodeStarts::booted_on(config),
            asking: None,
            waited: false,
            done: false,
        }
    }

    /// What this life keeps of its starts.
    #[must_use]
    pub const fn starts(&self) -> &NodeStarts {
        &self.starts
    }

    /// What this life keeps of its starts, for its actors' hooks to say how theirs ended.
    pub const fn starts_mut(&mut self) -> &mut NodeStarts {
        &mut self.starts
    }

    /// What to do next, at this time on the node's clock. Once an ask is out, nothing, until [`Self::heard`] is told what
    /// came of it.
    pub fn next(&mut self, now_ms: u64) -> Option<StartWork> {
        if self.done {
            return Some(StartWork::Done);
        }
        if self.asking.is_some() {
            return None;
        }
        if let Some(ask) = self.starts.next_ask(now_ms) {
            self.waited = false;
            self.asking = Some(ask);
            return Some(StartWork::List);
        }
        if self.waited {
            self.done = true;
            return Some(StartWork::Done);
        }
        self.waited = true;
        Some(StartWork::Wait(BOOT_ASK_AGAIN.value().0))
    }

    /// What the listing of the cluster's log's files found, `None` if it failed, for the ask it was made for, which was
    /// to go at this time on the node's clock: what that ask comes to at the log's door, the log named as the one door
    /// reads its name (`mint_running(CLUSTER_LOG)`, which the node's program makes). `None` if no listing was out.
    pub fn listed(
        &self,
        log: Result<RunningScope, InputError>,
        has_files: Option<bool>,
        asked_at_ms: u64,
    ) -> Option<AtTheLog> {
        let ask = self.asking.clone()?;
        Some(match has_files {
            None => AtTheLog::ListingFailed,
            Some(true) => AtTheLog::Ask(ask),
            Some(false) => match a_start_told_on_nothing(log, &ask, asked_at_ms) {
                Ok(Some(reply)) => AtTheLog::Told(reply),
                Ok(None) => AtTheLog::Ask(ask),
                Err(why) => AtTheLog::Unreadable(why),
            },
        })
    }

    /// What reply came of the start's ask, `None` when none did, at this time on the node's clock.
    pub fn heard(&mut self, reply: Option<&[u8]>, now_ms: u64) {
        self.asking = None;
        self.starts.heard(reply, now_ms);
    }
}
