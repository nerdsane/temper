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
//! its guards, then its effect. `checks/72-trace-check-against-the-model` walks the log model and
//! holds this copy to it both ways: what the model allows this allows, and what the model forbids on
//! the steps they share this refuses. So a change to one that the other does not make fails the checks.
//!
//! A guard rests on what the store did, not on what the program says about it. The store's steps
//! (`EpochWritten`, `StoreReceive`) come from the store. `Durable` and `Bind` are the program's words,
//! and each is judged against those.
//!
//! To add a step as a unit lands: a variant in [`ProtocolStep`] with its name in [`ProtocolStep::fact`]
//! and in [`FACTS_OF_THE_LOAD`] or [`FACTS_OF_THE_SCRIPT`], one function here with its guards, each
//! through `when!` or `refuse!`, an arm each way in `protocol_log.rs`, and one line in `recording.rs`.
//! Decision 204 (a) retired the scenarios that planted a step for each guard and held each fact to
//! arriving (`planted_step_fails_the_run`, `every_protocol_step_is_judged`, `rare_steps_are_judged`),
//! and with them `checks/71`'s guard and fact sweeps, so nothing shows yet that a new guard can fail or
//! that a new fact arrives. What was judged and what was not is in their README, retired with them:
//! `git show 12d937200:scenarios/sim/trace_check/README.md`.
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

/// What a caller is told: a reply or a handler's error, as a digest. The same words give the same value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Says {
    pub error: bool,
    pub digest: u64,
}

/// A message a run sent, as its sender names it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Sent {
    pub to: String,
    pub id: u64,
}

/// How a node went down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Down {
    /// The process is gone, by whichever step took it.
    Died,
    /// The process stands, holding nothing and answering nothing.
    Stopped,
}

/// How a node let an actor go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetGo {
    /// It found it had lost the actor, as `Sync` does.
    Lost,
    /// `Unload(n, a)`: it stored everything and closed the actor, and keeps its own copy.
    Evicted,
    /// The record no longer names it, by its own write.
    HandedOff,
}

/// What a load read, for G-LOAD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    /// Nothing: the actor is new.
    New,
    /// The runtime's reopening of its own local copy.
    Reused,
    /// `restore(a)`: that epoch's area, through that file.
    Restored { from: u64, through: u64 },
}

/// Where a caller heard its answer from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// The node it called answered it there and then.
    Here,
    /// This stream's answer reached it over the network.
    Wire(u64),
}

/// One step the program took, in the protocol's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolStep {
    /// The run moves on to its next transition. What leaves after a check leaves in its transition.
    Transition,
    /// `Crash(n)`: a node and everything in its memory are gone.
    Crash { node: u64, how: Down },
    /// What the store held before any node booted, in a run that starts on a stored bucket: this
    /// actor's epoch record, and each epoch's area as `(epoch, files)`. It comes before the actor's
    /// first step, as the state the protocol starts from in place of an empty store.
    Preloaded {
        actor: String,
        record: EpochRecord,
        areas: Vec<(u64, u64)>,
    },
    /// The store's half of `Acquire(n, a)`: a conditional write on the epoch record landed.
    EpochWritten { actor: String, record: EpochRecord },
    /// The node's half of `Acquire(n, a)`: it hears that its write won.
    Acquire { hold: Hold },
    /// `Recover(n, a)`: the holder has loaded the actor.
    Recover { hold: Hold, load: Load },
    /// `Request(n, k, op, who)`: a holder starts a run for a request. `rows` is a digest of what the
    /// database shows as the run begins.
    Request {
        hold: Hold,
        message: u64,
        rows: Option<u64>,
    },
    /// `StartFire(n, a, j)`: a holder starts a run for a due timer.
    StartFire { hold: Hold, rows: Option<u64> },
    /// `StartFire`'s guards: the run fired this timer, whose row showed this deadline as the run began,
    /// or no row at all, on a clock that read `now`.
    Fires {
        hold: Hold,
        timer: String,
        deadline: Option<u64>,
        now: u64,
    },
    /// A run ended and left nothing waiting: it found nothing to do, or it failed with no caller.
    RunEnds { hold: Hold },
    /// A run's transaction committed. `in_run` is a digest of what it showed just before the commit,
    /// and `after` of what the database shows now.
    Commit { hold: Hold, in_run: u64, after: u64 },
    /// `stage(n, a, r)`: a run's transaction ended, and its outcome waits behind the check, with the
    /// commit it rests on and the messages it sends if it passes. `database` is the commit the node's
    /// database stands at, read from it.
    Stage {
        hold: Hold,
        ticket: u64,
        message: Option<u64>,
        commit: u64,
        database: Option<u64>,
        sends: Vec<Sent>,
    },
    /// `stage(n, a, r)`: a part is built, to fill this position of this epoch's area, holding commits
    /// up to this one. A file holds whatever commits came since the last, and the new owner's `Snap`
    /// is a snapshot file.
    StageFile {
        hold: Hold,
        file: u64,
        snapshot: bool,
        commit: u64,
    },
    /// The part of `stage` that names where a record went: this ticket's record is in this file.
    Bind { hold: Hold, ticket: u64, file: u64 },
    /// `StoreReceive`: the store took this file into this hold's area. `commit` is what its pages say
    /// they hold, read from the bucket, if they can be read at all.
    StoreReceive {
        hold: Hold,
        file: u64,
        snapshot: bool,
        commit: Option<u64>,
    },
    /// The program says the store holds this hold's files up to this one.
    Durable { hold: Hold, file: u64 },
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
    /// `confirmed(n, a, p, r)`: a node hands over an answer that passed its check.
    Answer { node: u64, message: u64, says: Says },
    /// `confirmed(n, a, p, r)`: a message a run sent leaves, with the record that sent it passed.
    SendLeaves { node: u64, actor: String, sent: Sent },
    /// An answer goes onto the wire, which is what the caller on another node will hear.
    WireAnswer { node: u64, stream: u64, says: Says },
    /// A caller hears how its message ended, with a reply or a handler's error.
    CallerHears { node: u64, says: Says, from: Heard },
    /// `Unload(n, a)`, or a node finding it has lost the actor, as `Sync` does.
    Unload { node: u64, actor: String, how: LetGo },
}

/// Everything the check hears, each way it hears it, that a load brings on any few seeds. Runs must
/// reach each one, or a rule rests on a fact that never arrives: `every_protocol_step_is_judged` held
/// that until decision 204 (a) retired it, and nothing holds it now.
pub const FACTS_OF_THE_LOAD: [&str; 30] = [
    "Transition",
    "Crash/died",
    "Crash/stopped",
    "EpochWritten/claim",
    "Acquire",
    "Recover/new",
    "Recover/restored",
    "Request",
    "StartFire",
    "Fires",
    "RunEnds",
    "Commit",
    "Stage/with a caller",
    "Stage/no caller",
    "Stage/with sends",
    "StageFile/snapshot",
    "StageFile/change",
    "Bind",
    "StoreReceive/snapshot",
    "StoreReceive/change",
    "Durable",
    "ReadEpochRecord/its own",
    "ReadEpochRecord/another's",
    "ReadEpochRecord/none",
    "Recheck",
    "Answer/reply",
    "Answer/handler's error",
    "SendLeaves",
    "WireAnswer",
    "CallerHears/here",
];
/// The ones a load brings too rarely to count on in a few seeds. `rare_steps_are_judged` took the
/// program through each of them on purpose, until decision 204 (a) retired it.
pub const FACTS_OF_THE_SCRIPT: [&str; 7] = [
    "EpochWritten/no owner",
    "Recover/reused",
    "StoreReceive/after its epoch moved on",
    "CallerHears/wire",
    "Unload/lost",
    "Unload/evicted",
    "Unload/handed off",
];

impl ProtocolStep {
    /// The step's name in the protocol, with what it brought.
    #[must_use]
    pub fn fact(&self) -> &'static str {
        match self {
            Self::Transition => "Transition",
            Self::Crash { how: Down::Died, .. } => "Crash/died",
            Self::Crash { how: Down::Stopped, .. } => "Crash/stopped",
            Self::EpochWritten { record, .. } if record.owner.is_some() => "EpochWritten/claim",
            Self::EpochWritten { .. } => "EpochWritten/no owner",
            Self::Preloaded { .. } => "Preloaded",
            Self::Acquire { .. } => "Acquire",
            Self::Recover { load: Load::New, .. } => "Recover/new",
            Self::Recover { load: Load::Reused, .. } => "Recover/reused",
            Self::Recover { .. } => "Recover/restored",
            Self::Request { .. } => "Request",
            Self::StartFire { .. } => "StartFire",
            Self::Fires { .. } => "Fires",
            Self::RunEnds { .. } => "RunEnds",
            Self::Commit { .. } => "Commit",
            Self::Stage { message: Some(_), .. } => "Stage/with a caller",
            Self::Stage { .. } => "Stage/no caller",
            Self::StageFile { snapshot: true, .. } => "StageFile/snapshot",
            Self::StageFile { .. } => "StageFile/change",
            Self::Bind { .. } => "Bind",
            Self::StoreReceive { snapshot: true, .. } => "StoreReceive/snapshot",
            Self::StoreReceive { .. } => "StoreReceive/change",
            Self::Durable { .. } => "Durable",
            Self::ReadEpochRecord { found: None, .. } => "ReadEpochRecord/none",
            Self::ReadEpochRecord { read, found, .. } if found.is_some_and(|f| f.owner == Some(read.reader)) => {
                "ReadEpochRecord/its own"
            }
            Self::ReadEpochRecord { .. } => "ReadEpochRecord/another's",
            Self::Recheck { .. } => "Recheck",
            Self::Answer { says, .. } if says.error => "Answer/handler's error",
            Self::Answer { .. } => "Answer/reply",
            Self::SendLeaves { .. } => "SendLeaves",
            Self::WireAnswer { .. } => "WireAnswer",
            Self::CallerHears { from: Heard::Here, .. } => "CallerHears/here",
            Self::CallerHears { .. } => "CallerHears/wire",
            Self::Unload { how: LetGo::Lost, .. } => "Unload/lost",
            Self::Unload {
                how: LetGo::Evicted, ..
            } => "Unload/evicted",
            Self::Unload { .. } => "Unload/handed off",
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

/// An outcome waiting behind the check: the commit it rests on, the messages it sends if it passes,
/// and the file its record is in, once that is known.
#[derive(Clone, Debug)]
struct Waiting {
    message: Option<u64>,
    commit: u64,
    sends: Vec<Sent>,
    file: Option<u64>,
}

/// A file a hold has built.
#[derive(Clone, Copy, Debug)]
struct Built {
    snapshot: bool,
    commit: u64,
}

/// What one hold has done so far.
#[derive(Clone, Debug, Default)]
struct HoldLog {
    /// The newest epoch whose first file was stored when this hold heard its claim won.
    must_restore_from: u64,
    /// The step at which it heard that.
    claimed_at: u64,
    run_open: bool,
    /// What its database last showed.
    rows: Option<u64>,
    /// Every file it built, in order: the first is position 1.
    built: Vec<Built>,
    tickets: BTreeSet<u64>,
    waiting: BTreeMap<u64, Waiting>,
    /// It stored everything and closed the actor, keeping its own copy.
    evicted: bool,
}

/// A read of an epoch record that reached the store, and when.
#[derive(Clone, Debug)]
struct LandedRead {
    actor: String,
    found: Option<EpochRecord>,
    at: u64,
}

/// What passed a check on this transition, on its way out: `Recheck` and its `confirmed` are one step
/// of the protocol, and of the program.
#[derive(Clone, Debug, Default)]
struct Leaving {
    answers: Vec<(u64, String, u64)>,
    sends: Vec<(u64, String, Sent)>,
    /// Answers handed over, which the node now tells whoever is waiting.
    told: Vec<(u64, String, Says)>,
}

/// The protocol's state, as far as the steps judged so far read it.
#[derive(Clone, Debug, Default)]
pub struct Protocol {
    /// `seq` (3.8): every step raises it, so steps still have an order.
    seq: u64,
    taken: BTreeMap<&'static str, u64>,
    /// `store.epoch[a]` and `store.owner[a]`.
    epoch_record: BTreeMap<String, EpochRecord>,
    /// `grantee[a][e]` (3.8).
    grantee: BTreeMap<(String, u64), Holder>,
    /// `store.area[a][e]`: for each position, starting at file 1, the step that filled it (`putSeq`).
    area: BTreeMap<(String, u64), Vec<u64>>,
    /// `role[n][a]` and `epoch[n][a]` (3.4).
    roles: BTreeMap<(u64, String), (Hold, Role)>,
    holds: BTreeMap<Hold, HoldLog>,
    reads: BTreeMap<ReadId, LandedRead>,
    leaving: Leaving,
    /// Answers on the wire, by stream.
    on_the_wire: BTreeMap<u64, Says>,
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

/// A guard whose failing leaves nothing to go on with.
macro_rules! refuse {
    ($breaks:literal, $($why:tt)+) => {
        return illegal($breaks, format!($($why)+))
    };
}

impl Protocol {
    /// Judges one step, and takes it if the protocol allows it.
    pub fn take_step(&mut self, step: &ProtocolStep) -> Result<(), Illegal> {
        self.seq += 1;
        match step {
            ProtocolStep::Transition => self.leaving = Leaving::default(),
            ProtocolStep::Crash { node, .. } => self.crash(*node),
            ProtocolStep::EpochWritten { actor, record } => self.epoch_written(actor, *record)?,
            ProtocolStep::Preloaded { actor, record, areas } => self.preloaded(actor, *record, areas)?,
            ProtocolStep::Acquire { hold } => self.acquire(hold)?,
            ProtocolStep::Recover { hold, load } => self.recover(hold, *load)?,
            ProtocolStep::Request { hold, rows, .. } | ProtocolStep::StartFire { hold, rows } => {
                self.start_run(hold, *rows)?;
            }
            ProtocolStep::Fires {
                hold,
                timer,
                deadline,
                now,
            } => Self::fires(hold, timer, *deadline, *now)?,
            ProtocolStep::RunEnds { hold } => self.holds.entry(hold.clone()).or_default().run_open = false,
            ProtocolStep::Commit { hold, in_run, after } => self.commit(hold, *in_run, *after)?,
            ProtocolStep::Stage {
                hold,
                ticket,
                message,
                commit,
                database,
                sends,
            } => {
                self.stage(hold, *ticket, *message, (*commit, *database), sends)?;
                if !sends.is_empty() {
                    self.heard("Stage/with sends");
                }
            }
            ProtocolStep::StageFile {
                hold,
                file,
                snapshot,
                commit,
            } => self.stage_file(hold, *file, *snapshot, *commit)?,
            ProtocolStep::Bind { hold, ticket, file } => self.bind(hold, *ticket, *file)?,
            ProtocolStep::StoreReceive {
                hold,
                file,
                snapshot,
                commit,
            } => self.store_receive(hold, *file, *snapshot, *commit)?,
            ProtocolStep::Durable { hold, file } => self.durable(hold, *file)?,
            ProtocolStep::ReadEpochRecord { read, actor, found } => self.read_epoch_record(*read, actor, *found)?,
            ProtocolStep::Recheck { hold, read, tickets } => self.recheck(hold, *read, tickets)?,
            ProtocolStep::Answer { node, message, says } => self.answer(*node, *message, *says)?,
            ProtocolStep::SendLeaves { node, actor, sent } => self.send_leaves(*node, actor, sent)?,
            ProtocolStep::WireAnswer { node, stream, says } => self.wire_answer(*node, *stream, *says)?,
            ProtocolStep::CallerHears { node, says, from } => self.caller_hears(*node, *says, *from)?,
            ProtocolStep::Unload { node, actor, how } => self.unload(*node, actor, *how),
        }
        self.heard(step.fact());
        Ok(())
    }

    fn heard(&mut self, fact: &'static str) {
        *self.taken.entry(fact).or_default() += 1;
    }

    /// How many steps of each kind this run has been judged on.
    #[must_use]
    pub fn taken(&self) -> BTreeMap<&'static str, u64> {
        self.taken.clone()
    }

    fn crash(&mut self, node: u64) {
        self.roles.retain(|(on, _), _| *on != node);
        let leaving = &mut self.leaving;
        leaving.answers.retain(|(on, _, _)| *on != node);
        leaving.sends.retain(|(on, _, _)| *on != node);
        leaving.told.retain(|(on, _, _)| *on != node);
    }

    /// `Unload(n, a)`, or a node finding it has lost the actor: nothing of the actor is on its way
    /// out from here any more.
    fn unload(&mut self, node: u64, actor: &str, how: LetGo) {
        if let Some((held, _)) = self.roles.remove(&(node, actor.to_owned()))
            && how == LetGo::Evicted
        {
            self.holds.entry(held).or_default().evicted = true;
        }
        let leaving = &mut self.leaving;
        leaving
            .answers
            .retain(|(on, of, _)| (*on, of.as_str()) != (node, actor));
        leaving.sends.retain(|(on, of, _)| (*on, of.as_str()) != (node, actor));
        leaving.told.retain(|(on, of, _)| (*on, of.as_str()) != (node, actor));
    }

    /// The store's half of `Acquire`: G-BUMP, that a takeover moves the store's epoch on by one, and a
    /// write that names no owner leaves it where it is. Moving it on gives that epoch one grantee.
    fn epoch_written(&mut self, actor: &str, record: EpochRecord) -> Result<(), Illegal> {
        let before = self.epoch_record.get(actor).map_or(0, |held| held.epoch);
        if let Some(holder) = record.owner {
            when!(
                record.epoch == before + 1,
                "G-BUMP",
                "{holder:?} took {actor} at epoch {}, with the store at epoch {before}",
                record.epoch
            );
            self.grantee.insert((actor.to_owned(), record.epoch), holder);
        } else {
            when!(
                record.epoch == before,
                "G-BUMP",
                "the store's record of {actor} went from epoch {before} to {}, naming no owner",
                record.epoch
            );
        }
        self.epoch_record.insert(actor.to_owned(), record);
        Ok(())
    }

    /// A stored bucket's state, taken as the start: its record's epoch has the owner it names as its
    /// grantee, and each area holds its files from before any claim in this run.
    fn preloaded(&mut self, actor: &str, record: EpochRecord, areas: &[(u64, u64)]) -> Result<(), Illegal> {
        let seen = self.epoch_record.contains_key(actor) || self.area.keys().any(|(of, _)| of == actor);
        when!(!seen, "INIT", "{actor} was preloaded after the store already held it");
        if let Some(holder) = record.owner {
            self.grantee.insert((actor.to_owned(), record.epoch), holder);
        }
        self.epoch_record.insert(actor.to_owned(), record);
        for &(epoch, files) in areas {
            self.area.insert((actor.to_owned(), epoch), vec![0; files as usize]);
        }
        Ok(())
    }

    /// The node's half of `Acquire`: SC-1, that each epoch has one grantee, and it is this holder. The
    /// node may hear long after the store moved on, so this compares no two claims' epochs.
    fn acquire(&mut self, hold: &Hold) -> Result<(), Illegal> {
        self.granted(hold)?;
        let on = (hold.holder.node, hold.actor.clone());
        self.roles.insert(on, (hold.clone(), Role::Recovering));
        let must_restore_from = self.newest_area(&hold.actor, hold.epoch);
        let claimed_at = self.seq;
        let log = self.holds.entry(hold.clone()).or_default();
        log.must_restore_from = must_restore_from;
        log.claimed_at = claimed_at;
        Ok(())
    }

    /// The newest epoch below `epoch` of this actor whose area has a first file: where `restore(a)`
    /// starts for a claim of `epoch`. An area at or above it is a later owner's, there only when this
    /// claim was heard after it was replaced, and nothing such a holder serves gets past the ownership
    /// check at its reply.
    fn newest_area(&self, actor: &str, epoch: u64) -> u64 {
        let areas = self
            .area
            .iter()
            .filter(|((of, at), files)| of == actor && *at < epoch && !files.is_empty());
        areas.map(|((_, epoch), _)| *epoch).max().unwrap_or(0)
    }

    /// `Recover(n, a)`: G-LOAD, that the view is `restore(a)`: from the newest area below the hold's
    /// epoch with a stored first file at the claim, or a later one and never older, and every file that area held when
    /// the claim was won. A replaced holder's listing may find a later owner's area, and that is the
    /// protocol's `Load`, which has no epoch check. The runtime may instead reopen its own copy, if the
    /// hold just before this one was its own and it stored everything then, so nobody has claimed since.
    /// A load that ends after the node let the actor go changes nothing.
    fn recover(&mut self, hold: &Hold, load: Load) -> Result<(), Illegal> {
        self.granted(hold)?;
        let Some(log) = self.holds.get(hold).filter(|log| log.claimed_at > 0) else {
            refuse!("SC-1", "{hold:?} loaded the actor and never heard its claim won");
        };
        let must = log.must_restore_from;
        match load {
            Load::New => when!(
                must == 0,
                "G-LOAD",
                "{hold:?} began as a new actor, and epoch {must} has a stored first file"
            ),
            Load::Reused => {
                let before = hold.epoch.checked_sub(1).map(|epoch| Hold { epoch, ..hold.clone() });
                let closed_it = before
                    .and_then(|before| self.holds.get(&before))
                    .is_some_and(|l| l.evicted);
                when!(
                    closed_it,
                    "G-LOAD",
                    "{hold:?} reopened its own copy, and the hold before it was not its own, closed and stored"
                );
            }
            Load::Restored { from, through } => {
                let area = self.area.get(&(hold.actor.clone(), from));
                let stored = area.map_or(0, Vec::len) as u64;
                when!(
                    stored > 0,
                    "G-LOAD",
                    "{hold:?} restored from epoch {from}, whose area has no first file"
                );
                when!(
                    from >= must,
                    "G-LOAD",
                    "{hold:?} restored from epoch {from}, and epoch {must} has a stored first file"
                );
                let had = area.map_or(0, |files| files.iter().filter(|at| **at < log.claimed_at).count()) as u64;
                when!(
                    (had..=stored).contains(&through),
                    "G-LOAD",
                    "{hold:?} restored epoch {from} through file {through}: it held {had} at the claim, {stored} now"
                );
            }
        }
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

    /// This node's role is still this hold.
    fn holds_it(&self, hold: &Hold) -> bool {
        let role = self.roles.get(&(hold.holder.node, hold.actor.clone()));
        role.is_some_and(|(held, _)| held == hold)
    }

    /// `Request` and `StartFire`: `Serving(n, a)`, as far as the node's role and load go, with G-LOAD,
    /// and one handler at a time. What the database shows as a run begins is what the last commit left
    /// (S-COMMIT-01).
    fn start_run(&mut self, hold: &Hold, rows: Option<u64>) -> Result<(), Illegal> {
        let role = self.roles.get(&(hold.holder.node, hold.actor.clone()));
        let serving = role.is_some_and(|(held, role)| held == hold && *role == Role::Holder);
        when!(
            serving,
            "Serving",
            "{hold:?} started a run, and the node stands at {role:?}"
        );
        let log = self.holds.entry(hold.clone()).or_default();
        when!(!log.run_open, "Serving", "{hold:?} started a run with another one open");
        log.run_open = true;
        Self::rows_stand(hold, log, rows)
    }

    fn rows_stand(hold: &Hold, log: &mut HoldLog, rows: Option<u64>) -> Result<(), Illegal> {
        if let (Some(known), Some(now)) = (log.rows, rows) {
            when!(
                known == now,
                "S-COMMIT-01",
                "{hold:?}: the database changed with no commit since the last"
            );
        }
        log.rows = rows.or(log.rows);
        Ok(())
    }

    /// `StartFire`'s guards: G-LIVE, that the arming is live as the run begins, and G-DUE, that the
    /// holder's clock has reached its due time.
    fn fires(hold: &Hold, timer: &str, deadline: Option<u64>, now: u64) -> Result<(), Illegal> {
        let Some(deadline) = deadline else {
            refuse!("G-LIVE", "{hold:?} fired {timer}, which no row held as the run began");
        };
        when!(
            now >= deadline,
            "G-DUE",
            "{hold:?} fired {timer}, due at {deadline}, on a clock that read {now}"
        );
        Ok(())
    }

    /// S-COMMIT-01: a move is one commit. The commit leaves what the run wrote, and nothing else: no
    /// timer row, or any other, after it.
    fn commit(&mut self, hold: &Hold, in_run: u64, after: u64) -> Result<(), Illegal> {
        when!(
            in_run == after,
            "S-COMMIT-01",
            "{hold:?}: the database changed as its commit ended, past what the run wrote"
        );
        self.holds.entry(hold.clone()).or_default().rows = Some(after);
        Ok(())
    }

    /// `stage(n, a, r)`: a record comes only out of a run, one record to a run. A fence is at the
    /// reply, so a replaced holder's run may still get this far, as long as the node has not let go.
    fn stage(
        &mut self,
        hold: &Hold,
        ticket: u64,
        message: Option<u64>,
        (commit, database): (u64, Option<u64>),
        sends: &[Sent],
    ) -> Result<(), Illegal> {
        when!(
            database.is_none_or(|database| database == commit),
            "stage",
            "{hold:?} has an outcome resting on commit {commit}, with its database at {database:?}"
        );
        when!(
            self.holds_it(hold),
            "Serving",
            "{hold:?} has an outcome waiting, and the node does not hold the actor under it"
        );
        let log = self.holds.entry(hold.clone()).or_default();
        when!(
            log.run_open,
            "Serving",
            "{hold:?} has an outcome waiting, and no run of it is open"
        );
        when!(
            log.tickets.insert(ticket),
            "G-ACK",
            "{hold:?} used ticket {ticket} twice"
        );
        log.run_open = false;
        let waiting = Waiting {
            message,
            commit,
            sends: sends.to_vec(),
            file: None,
        };
        log.waiting.insert(ticket, waiting);
        Ok(())
    }

    /// `stage(n, a, r)`, for the part it builds: by a holder that was granted the epoch, at the next
    /// position (G-POS), the first being the new owner's `Snap` (NEW_OWNER_SNAPSHOT's second value,
    /// which FENCE's needs). Which area it went to shows when the store takes it.
    fn stage_file(&mut self, hold: &Hold, file: u64, snapshot: bool, commit: u64) -> Result<(), Illegal> {
        self.granted(hold)?;
        let log = self.holds.entry(hold.clone()).or_default();
        let built = log.built.len() as u64;
        when!(
            file == built + 1,
            "G-POS",
            "{hold:?} built file {file} after file {built}"
        );
        when!(
            built > 0 || snapshot,
            "SNAP-FIRST",
            "{hold:?} began its area with a file that is no snapshot"
        );
        log.built.push(Built { snapshot, commit });
        Ok(())
    }

    /// The part of `stage` that names where a record went: G-ACK, that a reply names a record in a file
    /// its holder built, and that file holds the commit it rests on.
    fn bind(&mut self, hold: &Hold, ticket: u64, file: u64) -> Result<(), Illegal> {
        let log = self.holds.entry(hold.clone()).or_default();
        let built = file.checked_sub(1).and_then(|at| log.built.get(at as usize)).copied();
        let Some(waiting) = log.waiting.get_mut(&ticket) else {
            refuse!(
                "G-ACK",
                "{hold:?} named file {file} for a ticket {ticket} that is not waiting"
            );
        };
        when!(
            waiting.file.is_none(),
            "G-ACK",
            "{hold:?} named a second file for ticket {ticket}"
        );
        when!(
            built.is_some_and(|built| built.commit >= waiting.commit),
            "G-ACK",
            "{hold:?} tied ticket {ticket}, resting on commit {}, to file {file}, which holds {built:?}",
            waiting.commit
        );
        waiting.file = Some(file);
        Ok(())
    }

    /// `StoreReceive`: into its own area, at the next position (G-POS), from the holder that area
    /// belongs to (SC-1(b)), as it was built. The fence is not here: the store takes a replaced
    /// holder's file too, and what it sent may still arrive once it has died. What the file's own pages
    /// say judges what the program said of it, so an outcome tied to a file is tied to what is in it.
    fn store_receive(&mut self, hold: &Hold, file: u64, snapshot: bool, commit: Option<u64>) -> Result<(), Illegal> {
        self.granted(hold)?;
        let built = file
            .checked_sub(1)
            .and_then(|at| self.holds.get(hold)?.built.get(at as usize))
            .copied();
        let Some(built) = built else {
            refuse!("G-ACK", "the store holds file {file} of {hold:?}, which never built it");
        };
        when!(
            built.snapshot == snapshot,
            "stage",
            "the store holds file {file} of {hold:?}, with snapshot {snapshot}, and it was built with {}",
            built.snapshot
        );
        if self.epoch_record.get(&hold.actor).map(|record| record.epoch) != Some(hold.epoch) {
            self.heard("StoreReceive/after its epoch moved on");
        }
        let seq = self.seq;
        let area = self.area.entry((hold.actor.clone(), hold.epoch)).or_default();
        when!(
            file == area.len() as u64 + 1,
            "G-POS",
            "the store took file {file} of {hold:?}, with {} there",
            area.len()
        );
        when!(
            commit == Some(built.commit),
            "stage",
            "file {file} of {hold:?} was built holding commit {}, and its pages hold {commit:?}",
            built.commit
        );
        area.push(seq);
        Ok(())
    }

    /// `confirmed`'s precondition, in the program's words: it says the store holds these, and it does.
    fn durable(&self, hold: &Hold, file: u64) -> Result<(), Illegal> {
        let stored = self.area.get(&(hold.actor.clone(), hold.epoch)).map_or(0, Vec::len) as u64;
        when!(
            file <= stored,
            "G-ACK",
            "{hold:?} said the store holds its files through {file}, and it holds {stored}"
        );
        Ok(())
    }

    /// The read in `Recheck`, at the moment it reaches the store. It can only find what the store
    /// holds, so a recording that forged this would fail here.
    fn read_epoch_record(&mut self, read: ReadId, actor: &str, found: Option<EpochRecord>) -> Result<(), Illegal> {
        let holds = self.epoch_record.get(actor).copied();
        when!(
            found == holds,
            "G-RECHECK",
            "a read of {actor} found {found:?}, and the store holds {holds:?}"
        );
        let landed = LandedRead {
            actor: actor.to_owned(),
            found,
            at: self.seq,
        };
        self.reads.insert(read, landed);
        Ok(())
    }

    /// `Recheck(n, a, p)`: G-RECHECK. This holder's own read, of this actor's record, found its own
    /// epoch, and reached the store after the store held the record of every outcome it lets go. Then
    /// each outcome's answer and messages may leave, in this transition.
    fn recheck(&mut self, hold: &Hold, read: ReadId, tickets: &[u64]) -> Result<(), Illegal> {
        let Some(landed) = self.reads.remove(&read) else {
            refuse!(
                "G-RECHECK",
                "{hold:?} let outcomes go, and no read of its epoch record landed"
            );
        };
        when!(
            read.reader == hold.holder,
            "G-RECHECK",
            "{hold:?} let outcomes go on a read by {:?}",
            read.reader
        );
        when!(
            landed.actor == hold.actor,
            "G-RECHECK",
            "{hold:?} let outcomes go on a read of {}'s record",
            landed.actor
        );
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
        when!(
            self.holds_it(hold),
            "G-RECHECK",
            "{hold:?} let outcomes go, and the node no longer holds the actor under it"
        );
        when!(!tickets.is_empty(), "G-RECHECK", "{hold:?} let nothing go");
        let area = self.area.get(&(hold.actor.clone(), hold.epoch));
        let log = self.holds.entry(hold.clone()).or_default();
        for ticket in tickets {
            let Some(waiting) = log.waiting.remove(ticket) else {
                refuse!("G-ACK", "{hold:?} let ticket {ticket} go, and it was not waiting");
            };
            let put = waiting
                .file
                .and_then(|file| area?.get(usize::try_from(file).ok()?.checked_sub(1)?));
            when!(
                put.is_some_and(|put| *put < landed.at),
                "G-RECHECK",
                "{hold:?} let ticket {ticket} go, in file {:?}, on a read that reached the store before it",
                waiting.file
            );
            let node = hold.holder.node;
            if let Some(message) = waiting.message {
                self.leaving.answers.push((node, hold.actor.clone(), message));
            }
            for sent in waiting.sends {
                self.leaving.sends.push((node, hold.actor.clone(), sent));
            }
        }
        Ok(())
    }

    /// `confirmed`: G-ACK, that a reply names a record that passed `Recheck`, on this transition.
    fn answer(&mut self, node: u64, message: u64, says: Says) -> Result<(), Illegal> {
        let at = self
            .leaving
            .answers
            .iter()
            .position(|(on, _, of)| (*on, *of) == (node, message));
        let Some(at) = at else {
            refuse!(
                "G-ACK",
                "node {node} answered message {message}, and no check let it go"
            );
        };
        let (_, actor, _) = self.leaving.answers.remove(at);
        self.leaving.told.push((node, actor, says));
        Ok(())
    }

    /// `confirmed`: G-CONFIRMED, that a message leaves only from a confirmed record: its own, which
    /// passed `Recheck` on this transition.
    fn send_leaves(&mut self, node: u64, actor: &str, sent: &Sent) -> Result<(), Illegal> {
        let sends = &mut self.leaving.sends;
        let at = sends
            .iter()
            .position(|(on, of, that)| *on == node && of == actor && that == sent);
        let Some(at) = at else {
            refuse!(
                "G-CONFIRMED",
                "node {node} sent {sent:?} for {actor}, and the record that sent it passed no check"
            );
        };
        sends.remove(at);
        Ok(())
    }

    /// One answer that passed its check, told once.
    fn tell(&mut self, node: u64, says: Says) -> Result<(), Illegal> {
        let told = &mut self.leaving.told;
        let at = told.iter().position(|(on, _, that)| (*on, *that) == (node, says));
        let Some(at) = at else {
            refuse!(
                "G-ACK",
                "node {node} told a caller {says:?}, and no answer that passed a check says so"
            );
        };
        told.remove(at);
        Ok(())
    }

    /// G-ACK, for what a caller on another node will hear: an answer that passed its check.
    fn wire_answer(&mut self, node: u64, stream: u64, says: Says) -> Result<(), Illegal> {
        self.tell(node, says)?;
        self.on_the_wire.insert(stream, says);
        Ok(())
    }

    /// G-ACK, for what a caller hears: an answer that passed its check, here or on the node it reached.
    fn caller_hears(&mut self, node: u64, says: Says, from: Heard) -> Result<(), Illegal> {
        match from {
            Heard::Here => self.tell(node, says),
            Heard::Wire(stream) => {
                let carried = self.on_the_wire.remove(&stream);
                when!(
                    carried == Some(says),
                    "G-ACK",
                    "a caller on node {node} heard {says:?} from stream {stream}, which carried {carried:?}"
                );
                Ok(())
            }
        }
    }
}
