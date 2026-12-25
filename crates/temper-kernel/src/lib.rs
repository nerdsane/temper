//! The seam between the actor machine and whatever hosts it.
//!
//! A machine runs one request or one due timer in one transaction. It sees only [`Txn`]. `Err` means
//! it could not run, and nothing commits. Writes and timers take effect together, only on `Ok`. A
//! reply leaves only once they are durable and the holder still owns the actor, and sends leave
//! after that same check and may be lost, so a message that must arrive needs a row of its own. A
//! machine keeps nothing that matters outside its rows, since a host may drop an instance and build
//! another at any time.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
/*@ use vstd::prelude::*; @*/

pub mod admitted;
pub mod asked;
pub mod asks;
pub mod caller;
pub mod chain;
pub mod claims;
pub mod commit;
pub mod control;
pub mod dedup;
pub mod deploy;
pub mod effects;
mod facts;
pub mod grants;
pub mod history;
pub mod journal;
pub mod keys;
pub mod log;
pub mod module_call;
pub mod moved;
pub mod outcome;
pub mod outside;
pub mod overdue;
pub mod platform;
pub mod policy;
mod presentation;
pub mod read;
pub mod read_models;
pub mod refusal;
pub mod scope;
pub mod seal;
pub mod served;
pub mod snapshot;
pub mod start;
pub mod status;

use alloc::{string::String, vec::Vec};

use crate::policy::AuthorizerFactory;
use crate::scope::{ActorId, ActorScope, AppId, InputError, RunningScope, ScopeHandle};
use crate::start::{NotRecovered, ReadAnswer, StartFailure, StartRead, StoreSaid};

/// Why a machine or its transaction could not go on. The run's changes roll back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineError(pub String);

/// One row: its key and its value.
pub type Row = (Vec<u8>, Vec<u8>);

/// How far an actor's database is in files its store keeps outside the node, as one transaction sees it, by the store's
/// own count of its commits (S-LOG-10; t-v2-delete-starts-a-file). A row that a commit through `stored` wrote is in one
/// of those files as it stood then, so a commit may take it out of the log; a row a later commit wrote may be in none
/// yet, since a file holds only the newest version of each page and the commits made while one uploads share the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InFiles {
    /// The store's last commit before this transaction's own.
    pub last: u64,
    /// The commit through which the files this holder stored hold the database: 0 until its first is stored.
    pub stored: u64,
}

impl InFiles {
    /// A store that has nothing outside the node to lose, as memory has: every commit counts as in a file once made, so
    /// a checkpoint takes the log before it out at once.
    pub const AT_ONCE: Self = Self { last: 0, stored: 0 };

    /// Whether every row a commit through `last` wrote is in a file.
    #[must_use]
    pub const fn holds(&self, last: u64) -> bool {
        last <= self.stored
    }
}

/// One transaction on one actor.
pub trait Txn {
    /// The wall clock in milliseconds, which may be skewed against other nodes'.
    fn now(&self) -> u64;
    /// The epoch this holder holds the actor under.
    fn epoch(&self) -> u64;
    /// What the runtime says the last failure of this transaction's store came to.
    fn store_said(&self) -> StoreSaid {
        StoreSaid::Other
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError>;
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError>;
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError>;
    /// At most `most` rows under `prefix`, from `start` on, in key order, so a page costs what it
    /// returns.
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError>;
    /// A message to another actor, leaving with this transaction's changes or not at all. `to` is a bare name,
    /// which the host sends under this machine's own scope. `Err` means it was not written, so the run fails as it
    /// would for a row (decision 164 (v)).
    fn send(&mut self, to: &str, id: u64, body: Vec<u8>) -> Result<(), MachineError>;
    /// A message to `to` of another app of this machine's tenant, leaving with this transaction's changes or not at
    /// all (S-LOG-06). The host names it under this machine's own tenant, so no message leaves the tenant. A
    /// transaction that sends to no other app keeps this refusal.
    fn send_to_app(&mut self, app: AppId, to: &ActorId, id: u64, body: Vec<u8>) -> Result<(), MachineError> {
        let _ = (app, to, id, body);
        Err(MachineError(String::from(
            "this transaction sends no message to another app",
        )))
    }
    /// Run `name` at `deadline_ms`, replacing any timer of that name. A failed run may retry
    /// `retries` times.
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], retries: u32) -> Result<(), MachineError>;
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError>;
    /// How far this actor's database is in files outside the node, so a checkpoint takes out only the commits one holds
    /// (S-LOG-10). Every transaction says, so none can leave it to a default that counts everything stored: a store
    /// with nothing outside the node to lose says [`InFiles::AT_ONCE`].
    fn in_files(&self) -> Result<InFiles, MachineError>;
}

/// A row of what one life of a node keeps for an app, by its kind alone. It names no app: the host writes the key from
/// the handle it minted for this very move (S-TENANT-01), so a machine has no way to say another app's row. Text would
/// hold no such thing, since a key is no scope type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeRow {
    /// What this node has adopted of the app's pointer, as the reply that named it.
    Pointer,
    /// The last deploy of the app the barrier has passed on this node, as eight bytes.
    Barrier,
    /// A position of the app's control log this node has to adopt, as eight bytes.
    Wants,
    /// Someone has asked for an answer the barrier has not given.
    Counts,
    /// The deploy of a bundle with converters, as eight bytes, which a background pass follows.
    Pass,
    /// A hold or serve of the app, as eight bytes, which a pass takes to every actor of it before it is answered
    /// (S-EVOLVE-15).
    Settle,
    /// The last hold or serve of the app whose pass has reached every actor of it from this node, as eight bytes.
    Settled,
    /// This actor's start hook waits for its app's pointer.
    Waiting,
    /// This actor's start hook waits for its app's grants: what names it to its node, whose program asks for them once.
    /// The start takes the row off itself once it goes on or ends.
    WaitsForGrants,
}

/// A run as a host gives it: its transaction, and the node part of the seam beside it, which is outside that
/// transaction, so it is not rolled back and does not last past the process.
pub trait OnNode: Txn {
    /// The scope the host minted for this run from the name the runtime holds this actor under, if that name has one.
    fn running(&self) -> Option<&RunningScope>;
    /// What this life of the node holds in this row of this run's own app.
    fn on_node(&self, row: NodeRow) -> Option<Vec<u8>>;
    /// Tells this life of the node something in this row of this run's own app.
    fn tell_node(&mut self, row: NodeRow, value: &[u8]);
}

/// A timer that has come due. It may come again after a crash, so a run must cope with a repeat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DueTimer {
    pub name: String,
    pub deadline_ms: u64,
    /// How many runs of this setting have failed so far.
    pub attempt: u32,
    pub payload: Vec<u8>,
}

/// How a host gets the machine of an actor it starts, with nothing to go on, since it may drop an instance and
/// build another at any time. A machine that needs nothing makes itself by `Default`.
pub trait MakesMachine: Send + 'static {
    type Machine: ActorMachine + Send + 'static;
    fn machine() -> Self::Machine;
}

impl<M: ActorMachine + Default + Send + 'static> MakesMachine for M {
    type Machine = M;
    fn machine() -> M {
        M::default()
    }
}

/// Decide and fold for one actor.
pub trait ActorMachine {
    /// Its start path runs only once its new holder's first snapshot is stored, and so does anything of a caller's
    /// (S-CLUSTER-03). A production node's machines all ask this. S-LOG-06's kit holds the host with a sample machine
    /// that doesn't, since a host may also run a handler with that snapshot still on its way.
    const STARTS_ON_ITS_FIRST_SNAPSHOT: bool = false;
    /// Told, before it starts, the scope the host minted from the name the runtime holds this actor under
    /// (S-TENANT-01), or why that name is in no scope. `Err` here means the actor serves nothing, so a machine
    /// runs in no scope only if it says so.
    fn runs_in(&mut self, running: Result<RunningScope, InputError>) -> Result<(), MachineError> {
        running.map(drop).map_err(MachineError::from)
    }
    /// Told, before it starts, what its node holds of this actor's app. Most machines were made knowing what they serve,
    /// and have no use for it.
    fn serves(&mut self, _given: &impl served::FindsTables, _actor: &ScopeHandle<ActorScope>) {}
    /// Whether this holder knows what it serves under. Until it does its start hook waits, and it serves nothing. A
    /// machine that says no has told its node what it waits for.
    fn can_serve(&mut self, _txn: &mut impl OnNode) -> bool {
        true
    }
    /// Whether this holder has what it decides under of its app's grants, once it follows the pointer, by what its node
    /// holds as `given` says now. Until it has, its start hook waits and it serves nothing (S-POLICY-04, S-CLUSTER-03): a
    /// machine that says no has told its node which actor waits, and its host wakes the start once its node adopts them.
    /// Most machines decide under no grants. One that wraps another hands this on.
    fn hears_its_grants(&mut self, _given: &impl served::FindsTables, _txn: &mut impl OnNode) -> bool {
        true
    }
    /// Whether this request, run now, would find what its node holds of its app's grants asked for more than their
    /// window ago, by what `given` says now, and be told so before its key (S-POLICY-04). A machine that says yes has
    /// told its node which actor waits and that it wants them, and its host waits for its node to hear them again before
    /// it runs the request, for one window at most (DST-FINDINGS 248). Most machines decide under no grants. One that
    /// wraps another hands this on.
    fn waits_for_its_grants(
        &mut self,
        _request: &[u8],
        _given: &impl served::FindsTables,
        _txn: &mut impl OnNode,
    ) -> bool {
        false
    }
    /// From here on this runs under what its node has adopted of its app's pointer, given as that row of the node's
    /// board, before it decides anything. Most machines serve one bundle for good. One that wraps another hands this on
    /// to it, or a deploy never reaches its moves.
    fn follow_the_pointer(
        &mut self,
        _row: Option<&[u8]>,
        _given: &impl served::FindsTables,
        _authorizers: &impl AuthorizerFactory,
        _running: Option<&RunningScope>,
    ) -> Result<(), MachineError> {
        Ok(())
    }
    /// Told, before it starts, how its node keeps this actor's overdue timers to a pace (B-10). A machine that says
    /// nothing of it in [`Self::overdue_pace`] runs each as soon as it can.
    fn keeps_overdue_to(&mut self, _pace: overdue::OverduePace) {}
    /// What it was told, which its host says to the runtime as it starts.
    fn overdue_pace(&self) -> Option<&overdue::OverduePace> {
        None
    }
    /// Told, before it starts, what makes the authorizer its moves pass through (S-AUTH-04). A machine that runs no app's
    /// moves has no use for one, and one that wraps another hands this on to it, or none of its moves commit.
    fn answers_through(&mut self, _authorizers: &impl AuthorizerFactory, _running: &RunningScope) {}
    /// Runs before this holder serves anything, with what a restore gave it.
    fn start(&mut self, _txn: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
    /// The rest of this holder's start path, once its first snapshot is stored and its ownership rechecked
    /// (S-CLUSTER-03): it loads what the actor serves under and reads through the read authorizer callers use, and keeps
    /// what that read came to for [`Self::read_at_start`]. `Err` means there is nothing to serve with, and that
    /// stays in this actor, typed (S-TENANT-05), with what stopped a read its store said nothing of by type. A machine
    /// that wraps another hands this, [`Self::read_at_start`] and [`Self::told_on_nothing`] on to it, or its actors
    /// never load a bundle and every node claims.
    fn recovered(&mut self, _running: Option<&RunningScope>, _txn: &mut impl Txn) -> Result<(), NotRecovered> {
        Ok(())
    }
    /// What the read of [`Self::recovered`] came to. A log with a row that does not read fails what needs it, here
    /// and on every request, and closing would only carry a damaged disk's page to the bucket.
    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        Ok(ReadAnswer::Absent)
    }
    /// Told what this holder's start read through its transaction (S-CLUSTER-06), for [`Self::read_by_start`]. Only a
    /// node's one machine keeps it, as what a machine reads it does not otherwise see.
    fn started_on(&mut self, _read: StartRead) {}
    /// What this holder's start read, which its node reports (B-06).
    fn read_by_start(&self) -> StartRead {
        StartRead::default()
    }
    /// What a request is told on an actor with no files, with no claim, activation or snapshot (S-CLUSTER-02), or
    /// `None` if it goes to the actor. A machine that says nothing has every request go there. `running` is the scope
    /// a scope parsed from that actor's name, as [`Self::recovered`] is given its own.
    fn told_on_nothing(
        &mut self,
        _running: Option<&RunningScope>,
        _request: &[u8],
        _now_ms: u64,
    ) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(None)
    }
    /// Run one request, and return the reply.
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError>;
    /// What this request comes to if this machine answers it from its node as well as its log, as an app's control actor
    /// does, deciding by the authorizer of the version its pointer names, made as any actor's is. Every other request of every
    /// other machine is [`Self::handle`]'s.
    fn handle_on_node(
        &mut self,
        _request: &[u8],
        _given: &impl served::FindsTables,
        _authorizers: &impl AuthorizerFactory,
        _txn: &mut impl OnNode,
    ) -> Option<Result<Vec<u8>, MachineError>> {
        None
    }
    /// Run one due timer.
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError>;
    /// Whether this due timer waits because its node holds its app held (S-EVOLVE-15), in which case it is set again
    /// for later and nothing fires. A machine no one holds runs each timer it is given.
    fn waits_while_held(&mut self, _timer: &DueTimer, _txn: &mut impl OnNode) -> Result<bool, MachineError> {
        Ok(false)
    }
    /// What each move its last run committed did to its record, taken by the host once that run returns: told with the
    /// run's commit once the runtime confirms it, and never if the run failed (S-OBSERVE-03). It is no part of the
    /// transaction, so a move can ask nothing of the outside by it. A machine that commits no move tells none.
    fn take_told(&mut self) -> Vec<moved::MoveTold> {
        Vec::new()
    }
    /// What each commit its last run appended was due to do and did not, taken and told as [`Self::take_told`]'s moves
    /// are, so its node reports it (S-CLUSTER-07). A machine whose commits keep no checkpoint misses none.
    fn take_missed(&mut self) -> Vec<status::Missed> {
        Vec::new()
    }
    /// What this machine's last control-actor run read and did, taken by the host right after `handle_on_node` so it
    /// can emit a `control.run` span for read-only control asks as well as writes (S-OBSERVE-04).
    fn take_control_told(&mut self) -> Option<control::ControlTold> {
        None
    }
    /// The host has given up on this timer, having spent its retries, and this is the machine reading its
    /// record of that (S-WORK-03). It may come again, so it must cope with a repeat. Says whether its commit
    /// holds the give-up now, in which case the host's record of it goes with this transaction.
    fn on_give_up(&mut self, _timer: &DueTimer, _txn: &mut impl Txn) -> Result<bool, MachineError> {
        Ok(false)
    }
}
