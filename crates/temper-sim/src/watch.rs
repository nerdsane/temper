//! What a run's faults really did, one record for each, read from the steps the run took.
//!
//! The scheduler decides what to hold back and when a fault ends. These records are what scenarios
//! check it against, so a look over a few seeds can ask of one partition, one boot or one roll, where
//! a sum over the seeds would let one held step anywhere stand for all of them.
use super::FaultKind;
use std::collections::{BTreeMap, BTreeSet};

/// The words a run fails with when a lasting fault stops before its time.
pub const ENDED_EARLY: &str = "ended before its time";

/// What a partition cuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CutShape {
    /// Two sides, each with the bucket.
    Peers,
    /// Two sides, and one has lost the bucket too.
    PeersAndBucket,
    /// One side has lost the bucket and can still reach the others.
    SideFromBucket,
    /// Every node has lost the bucket and can still reach the others.
    AllFromBucket,
}
impl CutShape {
    pub const ALL: [Self; 4] = [
        Self::Peers,
        Self::PeersAndBucket,
        Self::SideFromBucket,
        Self::AllFromBucket,
    ];
    #[must_use]
    pub const fn cuts_peers(self) -> bool {
        matches!(self, Self::Peers | Self::PeersAndBucket)
    }
    #[must_use]
    pub const fn cuts_bucket(self) -> bool {
        !matches!(self, Self::Peers)
    }
}

/// What a partition kept apart, each thing counted once however long it waited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldBack {
    /// Requests that stayed short of the bucket, and answers that stayed in it.
    pub requests: u64,
    pub frames: u64,
    pub answers: u64,
    /// Connections that stayed opening.
    pub opens: u64,
    /// Wakes on their way while the cut stood between their sender and a node that could take them.
    pub wakes: u64,
}

/// One process that booted behind a partition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootSeen {
    pub node: u64,
    pub boot_ms: u64,
    /// Things of this process's that the partition held back.
    pub held: u64,
    /// The last moment the partition was holding something of this process's.
    pub last_held_ms: Option<u64>,
}
impl BootSeen {
    /// How long after booting this process was still kept apart.
    #[must_use]
    pub fn held_for_ms(&self) -> u64 {
        self.last_held_ms.map_or(0, |at| at.saturating_sub(self.boot_ms))
    }
}

/// One partition, as it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutSeen {
    pub shape: CutShape,
    pub began_ms: u64,
    pub healed_ms: Option<u64>,
    pub lease_ms: u64,
    pub held: HeldBack,
    pub boots: Vec<BootSeen>,
    /// What the real code did on nodes this cut cuts off, while it stood: each newly taken code path
    /// of a process there, and a sender on one side hearing, at keepalive's end, that a connection broke.
    pub heard: BTreeSet<&'static str>,
    /// Callers on nodes this cut cuts off that heard, while it stood, that their send ended.
    pub callers_told: u64,
}
impl CutSeen {
    #[must_use]
    pub fn outlasted_a_lease(&self) -> bool {
        self.healed_ms
            .is_some_and(|healed| healed.saturating_sub(self.began_ms) > self.lease_ms)
    }
}

/// One process that booted on a full disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FullBootSeen {
    pub boot_ms: u64,
    pub refused: u64,
    /// The last moment this disk refused this process a write.
    pub last_refused_ms: Option<u64>,
}
impl FullBootSeen {
    /// How long after booting this process was still being refused.
    #[must_use]
    pub fn refused_for_ms(&self) -> u64 {
        self.last_refused_ms.map_or(0, |at| at.saturating_sub(self.boot_ms))
    }
}

/// One disk being full, as it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FullSeen {
    pub node: u64,
    pub filled_ms: u64,
    pub freed_ms: Option<u64>,
    pub lease_ms: u64,
    /// Every write it refused, those through SQLite and those to plain files.
    pub refused: u64,
    /// The plain file writes among them.
    pub refused_files: u64,
    pub boots: Vec<FullBootSeen>,
}

/// One node's turn in a roll, from the step that drained it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnSeen {
    pub node: u64,
    pub drained_ms: u64,
    pub left_ms: Option<u64>,
    /// How many actors it still had when it left.
    pub left_holding: Option<usize>,
    /// Actors it handed off between the drain and leaving.
    pub handed_off: u64,
    pub back_ms: Option<u64>,
    /// It took its lease again.
    pub live_ms: Option<u64>,
}

/// One roll, as it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RollSeen {
    pub version: u64,
    pub began_ms: u64,
    pub finished_ms: Option<u64>,
    pub nodes: Vec<u64>,
    pub turns: Vec<TurnSeen>,
    /// Nodes that died or booted during the roll with no drain asked of them.
    pub fell: BTreeSet<u64>,
}
impl RollSeen {
    /// Nodes this roll drained that came back and took their lease.
    #[must_use]
    pub fn moved(&self) -> usize {
        let moved = |turn: &&TurnSeen| turn.left_ms.is_some() && turn.back_ms.is_some() && turn.live_ms.is_some();
        self.turns.iter().filter(moved).count()
    }
}

/// One install, from its first request being sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallSeen {
    pub call: u64,
    pub body: Vec<u8>,
    pub began_ms: u64,
    /// When the scenario said it was over.
    pub ended_ms: Option<u64>,
    /// A handler got its body.
    pub ran: bool,
    /// Its caller heard: `Some(true)` for a reply, `Some(false)` for an error.
    pub answered: Option<bool>,
    pub faults: BTreeMap<FaultKind, u64>,
}

/// One machine lost with its disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LossSeen {
    pub node: u64,
    pub returns: bool,
    /// The actors it had a place for when it went.
    pub holding: Vec<String>,
}

/// Everything a run has on record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Watch {
    pub cuts: Vec<CutSeen>,
    pub fulls: Vec<FullSeen>,
    pub rolls: Vec<RollSeen>,
    pub installs: Vec<InstallSeen>,
    pub losses: Vec<LossSeen>,
    /// Connections that broke with their peer alive and keepalive still running: each told its sender
    /// at once. A fault of its own may do that. A partition may not.
    pub plain_breaks: u64,
}
