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
use std::collections::{BTreeMap, BTreeSet};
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

/// `role[n][a]` (3.4), for a node that has taken an actor. A node with no entry is a follower.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Recovering,
    Holder,
}

/// An outcome waiting behind the check, and the file its record is in, once that is known.
#[derive(Debug)]
struct Waiting {
    message: Option<u64>,
    file: Option<u64>,
}

/// What one hold has done so far.
#[derive(Debug, Default)]
struct HoldLog {
    /// The newest epoch whose first snapshot was known stored when this hold was granted.
    must_restore_from: u64,
    runs: u64,
    /// The last file it built, which is the position it has filled.
    built: u64,
    /// The highest file the store is known to hold from it.
    stored: u64,
    waiting: BTreeMap<u64, Waiting>,
}

/// A read of an epoch record that reached the store, and what its reader's record then rested on.
#[derive(Debug)]
struct LandedRead {
    found: Option<EpochRecord>,
    stored: u64,
}

/// The protocol's state, as far as the steps judged so far read it.
#[derive(Debug, Default)]
pub struct Protocol {
    taken: BTreeMap<&'static str, u64>,
    /// `grantee[a][e]` (3.8).
    grantee: BTreeMap<(String, u64), Holder>,
    /// `store.epoch[a]`, as far as any step has shown it.
    store_epoch: BTreeMap<String, u64>,
    /// The newest epoch of each actor whose first snapshot is known stored: where `restore(a)` starts.
    newest_snapshot: BTreeMap<String, u64>,
    /// `role[n][a]` and `epoch[n][a]` (3.4).
    roles: BTreeMap<(u64, String), (Hold, Role)>,
    holds: BTreeMap<Hold, HoldLog>,
    reads: BTreeMap<ReadId, LandedRead>,
    /// Answers a `Recheck` let go that have yet to leave, by node and message.
    let_go: BTreeSet<(u64, u64)>,
    /// `Recheck` and its `confirmed` are one step of the protocol, and of the program: what passed a
    /// check on this transition.
    rechecked: BTreeSet<(u64, String)>,
}

fn illegal<T>(breaks: &'static str, why: String) -> Result<T, Illegal> {
    Err(Illegal { breaks, why })
}

/// The protocol's "when": a step whose guard is false is not one the protocol allows.
macro_rules! when {
    ($guard:expr, $breaks:literal, $($why:tt)+) => {
        if !($guard) {
            return illegal($breaks, format!($($why)+));
        }
    };
}

impl Protocol {
    /// Judges one step, and takes it if the protocol allows it.
    pub fn take_step(&mut self, step: &ProtocolStep) -> Result<(), Illegal> {
        match step {
            ProtocolStep::Crash { node } => self.crash(*node),
            ProtocolStep::Acquire { hold, store_epoch } => self.acquire(hold, *store_epoch)?,
            ProtocolStep::Recover {
                hold,
                restored_from,
                reused,
            } => self.recover(hold, *restored_from, *reused)?,
            ProtocolStep::Request { hold } | ProtocolStep::StartFire { hold } => self.start_run(hold)?,
            ProtocolStep::Stage { hold, ticket, message } => self.stage(hold, *ticket, *message)?,
            ProtocolStep::StageFile {
                hold,
                file,
                area,
                snapshot,
            } => self.stage_file(hold, *file, *area, *snapshot)?,
            ProtocolStep::Bind { hold, ticket, file } => self.bind(hold, *ticket, *file)?,
            ProtocolStep::StoreReceive { hold, file } => self.store_receive(hold, *file)?,
            ProtocolStep::ReadEpochRecord { read, actor, found } => self.read_epoch_record(*read, actor, *found),
            ProtocolStep::Recheck { hold, read, tickets } => self.recheck(hold, *read, tickets)?,
            ProtocolStep::Answer { node, message } => self.answer(*node, *message)?,
            ProtocolStep::SendLeaves { node, actor } => self.send_leaves(*node, actor)?,
            ProtocolStep::Unload { node, actor } => {
                self.roles.remove(&(*node, actor.clone()));
            }
        }
        *self.taken.entry(step.name()).or_default() += 1;
        Ok(())
    }

    /// A new transition of the run begins.
    pub fn next_transition(&mut self) {
        self.rechecked.clear();
    }

    /// How many steps of each kind this run has been judged on.
    #[must_use]
    pub fn taken(&self) -> BTreeMap<&'static str, u64> {
        self.taken.clone()
    }

    fn crash(&mut self, node: u64) {
        self.roles.retain(|(on, _), _| *on != node);
        self.let_go.retain(|(on, _)| *on != node);
        self.rechecked.retain(|(on, _)| *on != node);
    }

    /// `Acquire(n, a)`: G-BUMP, that a takeover moves the store's epoch on, and SC-1, that each epoch
    /// has one grantee. Nodes hear of their claims out of order, so this compares no two claims'
    /// epochs: only what the store shows, and who was granted what.
    fn acquire(&mut self, hold: &Hold, store_epoch: u64) -> Result<(), Illegal> {
        let seen = self.store_epoch.entry(hold.actor.clone()).or_default();
        when!(
            store_epoch >= *seen,
            "G-BUMP",
            "the store's epoch went from {seen} to {store_epoch}: {hold:?}"
        );
        *seen = store_epoch;
        when!(
            hold.epoch <= store_epoch,
            "G-BUMP",
            "the store, at epoch {store_epoch}, never held {hold:?}"
        );
        let epoch = (hold.actor.clone(), hold.epoch);
        if let Some(earlier) = self.grantee.get(&epoch) {
            return illegal("SC-1", format!("{hold:?} took an epoch already granted to {earlier:?}"));
        }
        self.grantee.insert(epoch, hold.holder);
        let on = (hold.holder.node, hold.actor.clone());
        self.roles.insert(on, (hold.clone(), Role::Recovering));
        let must_restore_from = self.newest_snapshot.get(&hold.actor).copied().unwrap_or(0);
        self.holds.entry(hold.clone()).or_default().must_restore_from = must_restore_from;
        Ok(())
    }

    /// `Recover(n, a)`: G-LOAD, that the view is `restore(a)`, whose start is the newest epoch with a
    /// stored first snapshot. It may be newer than the check has heard of, and never older. A load
    /// that ends after the node let the actor go changes nothing.
    fn recover(&mut self, hold: &Hold, restored_from: Option<u64>, reused: bool) -> Result<(), Illegal> {
        self.granted(hold)?;
        let from = restored_from.unwrap_or(0);
        let must = self.holds.get(hold).map_or(0, |log| log.must_restore_from);
        when!(
            reused || from >= must,
            "G-LOAD",
            "{hold:?} restored from epoch {from}, and epoch {must} has a snapshot"
        );
        if let Some((held, role)) = self.roles.get_mut(&(hold.holder.node, hold.actor.clone()))
            && held == hold
        {
            *role = Role::Holder;
        }
        Ok(())
    }

    /// SC-1(b): whatever a hold does, its epoch was granted to its holder.
    fn granted(&self, hold: &Hold) -> Result<(), Illegal> {
        let grantee = self.grantee.get(&(hold.actor.clone(), hold.epoch));
        when!(
            grantee == Some(&hold.holder),
            "SC-1",
            "{hold:?} was never granted: the grantee is {grantee:?}"
        );
        Ok(())
    }

    /// `Request` and `StartFire`: `Serving(n, a)`, as far as the node's role and load go, with G-LOAD.
    fn start_run(&mut self, hold: &Hold) -> Result<(), Illegal> {
        let role = self.roles.get(&(hold.holder.node, hold.actor.clone()));
        let serving = role.is_some_and(|(held, role)| held == hold && *role == Role::Holder);
        when!(
            serving,
            "Serving",
            "{hold:?} started a run, and the node stands at {role:?}"
        );
        self.holds.entry(hold.clone()).or_default().runs += 1;
        Ok(())
    }

    /// `stage(n, a, r)`: a record comes only out of a run. A fence is at the reply, so a replaced
    /// holder's run may still get this far.
    fn stage(&mut self, hold: &Hold, ticket: u64, message: Option<u64>) -> Result<(), Illegal> {
        let log = self.holds.entry(hold.clone()).or_default();
        when!(
            log.runs > 0,
            "Serving",
            "{hold:?} has an outcome waiting, and never started a run"
        );
        log.waiting.insert(ticket, Waiting { message, file: None });
        Ok(())
    }

    /// `stage(n, a, r)`, for the part it builds: into its own epoch's area (FENCE's second value), at
    /// the next position (G-POS), the first being the new owner's `Snap` (NEW_OWNER_SNAPSHOT's second
    /// value, which FENCE's needs).
    fn stage_file(&mut self, hold: &Hold, file: u64, area: u64, snapshot: bool) -> Result<(), Illegal> {
        when!(
            area == hold.epoch,
            "stage",
            "{hold:?} built a file in the area of epoch {area}"
        );
        let log = self.holds.entry(hold.clone()).or_default();
        when!(
            file == log.built + 1,
            "G-POS",
            "{hold:?} built file {file} after file {}",
            log.built
        );
        when!(
            log.built > 0 || snapshot,
            "SNAP-FIRST",
            "{hold:?} began its area with a file that is no snapshot"
        );
        log.built = file;
        Ok(())
    }

    fn bind(&mut self, hold: &Hold, ticket: u64, file: u64) -> Result<(), Illegal> {
        let waiting = self.holds.get_mut(hold).and_then(|log| log.waiting.get_mut(&ticket));
        let Some(waiting) = waiting else {
            return illegal(
                "G-ACK",
                format!("{hold:?} named file {file} for a ticket {ticket} that is not waiting"),
            );
        };
        waiting.file = Some(file);
        Ok(())
    }

    /// `StoreReceive`. The fence is not here: the store takes a replaced holder's file too.
    fn store_receive(&mut self, hold: &Hold, file: u64) -> Result<(), Illegal> {
        self.granted(hold)?;
        let log = self.holds.entry(hold.clone()).or_default();
        when!(
            file <= log.built,
            "G-ACK",
            "the store holds file {file} of {hold:?}, which built up to {}",
            log.built
        );
        log.stored = log.stored.max(file);
        let newest = self.newest_snapshot.entry(hold.actor.clone()).or_default();
        *newest = hold.epoch.max(*newest);
        Ok(())
    }

    /// The read in `Recheck`, at the moment it reaches the store.
    fn read_epoch_record(&mut self, read: ReadId, actor: &str, found: Option<EpochRecord>) {
        let role = self.roles.get(&(read.reader.node, actor.to_owned()));
        let hold = role
            .filter(|(held, _)| held.holder == read.reader)
            .map(|(held, _)| held);
        let stored = hold.and_then(|held| self.holds.get(held)).map_or(0, |log| log.stored);
        self.reads.insert(read, LandedRead { found, stored });
    }

    /// `Recheck(n, a, p)`: G-RECHECK. Its read found this holder's own epoch, and reached the store
    /// after the store held the record of every outcome it lets go.
    fn recheck(&mut self, hold: &Hold, read: ReadId, tickets: &[u64]) -> Result<(), Illegal> {
        let Some(landed) = self.reads.remove(&read) else {
            return illegal(
                "G-RECHECK",
                format!("{hold:?} let outcomes go, and no read of its epoch record landed"),
            );
        };
        let own = EpochRecord {
            owner: Some(hold.holder),
            epoch: hold.epoch,
        };
        when!(
            landed.found == Some(own),
            "G-RECHECK",
            "{hold:?} let outcomes go on a read that found {:?}",
            landed.found
        );
        let log = self.holds.entry(hold.clone()).or_default();
        for ticket in tickets {
            let Some(waiting) = log.waiting.remove(ticket) else {
                return illegal(
                    "G-ACK",
                    format!("{hold:?} let ticket {ticket} go, and it was not waiting"),
                );
            };
            when!(
                waiting.file.is_some_and(|file| file <= landed.stored),
                "G-RECHECK",
                "{hold:?} let ticket {ticket} go, in file {:?}, on a read made with the store at file {}",
                waiting.file,
                landed.stored
            );
            if let Some(message) = waiting.message {
                self.let_go.insert((hold.holder.node, message));
            }
        }
        self.rechecked.insert((hold.holder.node, hold.actor.clone()));
        Ok(())
    }

    /// `confirmed`: G-ACK, that a reply names a record that passed `Recheck`.
    fn answer(&mut self, node: u64, message: u64) -> Result<(), Illegal> {
        when!(
            self.let_go.remove(&(node, message)),
            "G-ACK",
            "node {node} answered message {message}, and no check let it go"
        );
        Ok(())
    }

    /// `confirmed`: G-CONFIRMED, that a message leaves only from a confirmed record.
    fn send_leaves(&self, node: u64, actor: &str) -> Result<(), Illegal> {
        let on = (node, actor.to_owned());
        when!(
            self.rechecked.contains(&on),
            "G-CONFIRMED",
            "node {node} sent a message for {actor}, with no check passed"
        );
        Ok(())
    }
}
