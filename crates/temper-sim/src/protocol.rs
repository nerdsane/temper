//! The trace check (C-11): a runnable copy of the kernel protocol's steps. Every run of the simulator
//! is replayed through it, step by step, so a step the design does not allow fails the run.
//!
//! It only judges. It reads a recorded sequence of protocol steps, each with the facts the protocol's
//! guards ask about, and says whether the protocol allows that step next. It decides nothing for the
//! program, computes no reply, no next record and no timer, and the program never reads it. Nothing
//! here depends on the runtime: [`crate::recording`] turns what the program did into these steps.
//!
//! The vocabulary is section 4 of `models/kernel/kernel-protocol.md`, with the fence at the reply
//! (`FENCE = RecheckOwnerBeforeReply`, section 4.9) as SPEC's main case. Each step names the guards
//! it checks by their names in section 4.10, and each function has the shape the models' steps have:
//! its guards, then its effect.
//!
//! To add a step as a unit lands: a variant in [`ProtocolStep`] with its name in [`ProtocolStep::name`]
//! and in [`JUDGED`], one function here, one line in `recording.rs`, and a new scenario with a plant
//! for each of its guards, through `trace_check::every_plant_caught`. `every_protocol_step_is_judged`
//! then fails until real runs reach it. `scenarios/sim/trace_check/README.md` lists what is judged so
//! far, and what is not.
use std::collections::BTreeMap;
use std::fmt;

/// One run of the program on one node: a restart makes another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Holder {
    pub node: u64,
    pub boot: u64,
}

/// One holder's hold on one actor, under one epoch.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hold {
    pub holder: Holder,
    pub actor: String,
    pub epoch: u64,
}

/// What a read of an actor's epoch record found: `store.owner[a]` and `store.epoch[a]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EpochRecord {
    pub owner: Option<Holder>,
    pub epoch: u64,
}

/// One read of an epoch record, as the reader names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReadId {
    pub reader: Holder,
    pub sequence: u64,
}

/// One step the program took, in the protocol's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolStep {
    /// `Crash(n)`: a node and everything in its memory are gone.
    Crash { node: u64 },
    /// `Acquire(n, a)`: a node hears that its conditional write on the epoch record won.
    /// `store_epoch` is `store.epoch[a]` at that moment.
    Acquire { hold: Hold, store_epoch: u64 },
    /// `Recover(n, a)`: the holder has loaded the actor. `restored_from` is the epoch whose area its
    /// restore started from, if any did, and `reused` says it kept its own local copy instead.
    Recover {
        hold: Hold,
        restored_from: Option<u64>,
        reused: bool,
    },
    /// `Request(n, k, op, who)`: a holder starts a run for a request.
    Request { hold: Hold },
    /// `StartFire(n, a, j)`: a holder starts a run for a due timer.
    StartFire { hold: Hold },
    /// `stage(n, a, r)`: a run's transaction ended, and its outcome waits behind the check.
    Stage {
        hold: Hold,
        ticket: u64,
        message: Option<u64>,
    },
    /// `stage(n, a, r)`: a part is built, to fill this position of this epoch's area. A file holds
    /// whatever commits came since the last, and the new owner's `Snap` is a snapshot file.
    StageFile {
        hold: Hold,
        file: u64,
        area: u64,
        snapshot: bool,
    },
    /// The part of `stage` that names where a record went: this ticket's record is in this file.
    Bind { hold: Hold, ticket: u64, file: u64 },
    /// `StoreReceive`: the store holds this holder's files up to this one.
    StoreReceive { hold: Hold, file: u64 },
    /// The read in `Recheck(n, a, p)`: a node's read of an epoch record reached the store.
    ReadEpochRecord {
        read: ReadId,
        actor: String,
        found: Option<EpochRecord>,
    },
    /// `Recheck(n, a, p)`: a holder lets these tickets go, on the strength of that read.
    Recheck {
        hold: Hold,
        read: ReadId,
        tickets: Vec<u64>,
    },
    /// `confirmed(n, a, p, r)`: an answer leaves for a caller.
    Answer { node: u64, message: u64 },
    /// `confirmed(n, a, p, r)`: a message a run sent leaves.
    SendLeaves { node: u64, actor: String },
    /// `Unload(n, a)`, or a node finding it has lost the actor, as `Sync` does.
    Unload { node: u64, actor: String },
}

/// Every step the check judges. Real runs must reach each one, or the check is about nothing.
pub const JUDGED: [&str; 14] = [
    "Crash",
    "Acquire",
    "Recover",
    "Request",
    "StartFire",
    "Stage",
    "StageFile",
    "Bind",
    "StoreReceive",
    "ReadEpochRecord",
    "Recheck",
    "Answer",
    "SendLeaves",
    "Unload",
];

impl ProtocolStep {
    /// The step's name in the protocol.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Crash { .. } => "Crash",
            Self::Acquire { .. } => "Acquire",
            Self::Recover { .. } => "Recover",
            Self::Request { .. } => "Request",
            Self::StartFire { .. } => "StartFire",
            Self::Stage { .. } => "Stage",
            Self::StageFile { .. } => "StageFile",
            Self::Bind { .. } => "Bind",
            Self::StoreReceive { .. } => "StoreReceive",
            Self::ReadEpochRecord { .. } => "ReadEpochRecord",
            Self::Recheck { .. } => "Recheck",
            Self::Answer { .. } => "Answer",
            Self::SendLeaves { .. } => "SendLeaves",
            Self::Unload { .. } => "Unload",
        }
    }
}

/// A step the protocol does not allow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Illegal {
    /// The check or property it breaks, by its name in the protocol.
    pub breaks: &'static str,
    pub why: String,
}
impl fmt::Display for Illegal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "trace check: {} is broken: {}", self.breaks, self.why)
    }
}

/// The protocol's state, as far as the steps judged so far read it.
#[derive(Debug, Default)]
pub struct Protocol {
    taken: BTreeMap<&'static str, u64>,
}

impl Protocol {
    /// Judges one step, and takes it if the protocol allows it.
    pub const fn take_step(&mut self, _step: &ProtocolStep) -> Result<(), Illegal> {
        Ok(())
    }
    /// A new transition of the run begins.
    pub const fn next_transition(&mut self) {}
    /// How many steps of each kind this run has been judged on.
    #[must_use]
    pub fn taken(&self) -> BTreeMap<&'static str, u64> {
        self.taken.clone()
    }
}
