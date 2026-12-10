//! A node's first start (S-CLUSTER-02) as a node's program runs it: what it asks the cluster's log when it boots, and how,
//! the one `temper-serve` runs before it answers a request and the simulator runs on each of its nodes. Every decision
//! is here: what to list, what to ask, what a listing comes to, when to wait and when the start has ended. Nothing here
//! does I/O. A node lists the log's files, asks the log and waits, each its own way, and tells this what came: each
//! side's driver only does what [`Starting::next`] says (serve's `ProgramSeam::first_start`, and the simulator's through
//! [`crate::program::asks_of_the_cluster_log`]).
//!
//! Each ask goes as the log's request handler would take it: the log's files are listed first, and on a log with none, the one read
//! a start asks is told what it finds on no rows, with no claim, as a caller's read is at the request handler
//! ([`a_start_told_on_nothing`]). Any other ask, and an ask of a log with files, goes to the log. A listing that failed is
//! no answer. Nothing to ask now, while the start still owes the log an ask, is a wait to ask again, which the node
//! waits on its own clock and no wall clock puts off; the start ends only once it owes the log no ask (DST-FINDINGS 207).

use temper_ir::limits::BOOT_ASK_AGAIN;
use temper_kernel::MachineError;
use temper_kernel::platform::a_start_told_on_nothing;
use temper_kernel::scope::{InputError, RunningScope};
use temper_kernel::start::{NodeStarts, OperatorConfig};

/// What a node's start does next. Each decision is the start's: a driver only does what this says and tells the start
/// what came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartWork {
    /// List the cluster's log's files, read-only, and tell [`Starting::listed`] what that found.
    List,
    /// Ask the cluster's log this, and tell [`Starting::heard`] what reply came.
    Ask(Vec<u8>),
    /// Wait this many milliseconds on the node's clock, then ask [`Starting::next`] again.
    Wait(u64),
    /// The start has asked everything it asks.
    Done,
}

/// One life of a node's first start.
#[derive(Clone, Debug)]
pub struct Starting {
    starts: NodeStarts,
    /// The ask out now, a listing's or the log's, and when on the node's clock it was to go.
    asking: Option<(Vec<u8>, u64)>,
    /// A listing found the log has files, so this ask goes to the log next.
    to_the_log: bool,
    /// The last look found nothing to ask yet, so it told its driver to wait to ask again, and the next look comes
    /// after that wait.
    waiting: bool,
    /// What the start has to say for whoever runs the node, since it last said it.
    said: Vec<StartSaid>,
}

/// What a start has to say for whoever runs the node: what happened, as a value, which the node's program words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartSaid {
    /// A listing of the cluster's log's files failed, so it was no answer.
    ListingFailed,
    /// The cluster's log could not read what the start asked, for this.
    AskUnread(MachineError),
}

impl Starting {
    /// A life of a node that booted on this configuration.
    #[must_use]
    pub fn booted_on(config: &OperatorConfig) -> Self {
        Self {
            starts: NodeStarts::booted_on(config),
            asking: None,
            to_the_log: false,
            waiting: false,
            said: Vec::new(),
        }
    }

    /// What this life keeps of its starts.
    #[must_use]
    pub const fn starts(&self) -> &NodeStarts {
        &self.starts
    }

    /// What to do next, at this time on the node's clock, which an ask of a log with no files is read at. Once a
    /// listing or an ask is out, nothing, until [`Self::listed`] or [`Self::heard`] is told what came of it. The start
    /// is done only once it owes the log no ask; nothing to ask before then is a wait to ask again.
    pub fn next(&mut self, now_ms: u64) -> Option<StartWork> {
        if let Some((ask, _)) = &self.asking {
            if !self.to_the_log {
                return None;
            }
            self.to_the_log = false;
            return Some(StartWork::Ask(ask.clone()));
        }
        if !self.starts.owes_an_ask() {
            return Some(StartWork::Done);
        }
        if core::mem::take(&mut self.waiting) {
            self.starts.waited();
        }
        if let Some(ask) = self.starts.next_ask() {
            self.asking = Some((ask, now_ms));
            return Some(StartWork::List);
        }
        self.waiting = true;
        Some(StartWork::Wait(BOOT_ASK_AGAIN.value().0))
    }

    /// What the listing of the cluster's log's files found, `None` if it failed, the log named as the one request handler reads
    /// its name (`mint_running(CLUSTER_LOG)`, which the node's program makes): on a log with no files the start is told
    /// what the log's request handler tells a read of nothing, with no claim, and it hears that; on one with files its ask goes to
    /// the log next; a listing that failed, or an ask that could not be read, is no answer, which it hears and says.
    /// Nothing if no listing was out.
    pub fn listed(&mut self, log: Result<RunningScope, InputError>, has_files: Option<bool>) {
        let Some((ask, asked_at_ms)) = self.asking.clone() else {
            return;
        };
        let told = match has_files {
            None => {
                self.said.push(StartSaid::ListingFailed);
                None
            }
            Some(true) => {
                self.to_the_log = true;
                return;
            }
            Some(false) => match a_start_told_on_nothing(log, &ask, asked_at_ms) {
                Ok(Some(reply)) => Some(reply),
                Ok(None) => {
                    self.to_the_log = true;
                    return;
                }
                Err(why) => {
                    self.said.push(StartSaid::AskUnread(why));
                    None
                }
            },
        };
        self.heard(told.as_deref());
    }

    /// What reply came of the start's ask, `None` when none did.
    pub fn heard(&mut self, reply: Option<&[u8]>) {
        self.asking = None;
        self.to_the_log = false;
        self.starts.heard(reply);
    }

    /// What the start has had to say since it was last asked, for whoever runs the node.
    pub fn said(&mut self) -> Vec<StartSaid> {
        core::mem::take(&mut self.said)
    }
}
