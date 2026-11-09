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
pub mod caller;
pub mod commit;
pub mod control;
pub mod dedup;
pub mod deploy;
pub mod journal;
pub mod keys;
pub mod log;
pub mod outcome;
pub mod outside;
pub mod platform;
pub mod policy;
mod presented;
pub mod read;
pub mod read_models;
pub mod scope;
pub mod seal;
pub mod start;

use alloc::{string::String, vec::Vec};

use crate::scope::{InputError, RunningScope};
use crate::start::{ReadAnswer, StartFailure};

/// Why a machine or its transaction could not go on. The run's changes roll back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineError(pub String);

/// One row: its key and its value.
pub type Row = (Vec<u8>, Vec<u8>);

/// One transaction on one actor.
pub trait Txn {
    /// The wall clock in milliseconds, which may be skewed against other nodes'.
    fn now(&self) -> u64;
    /// The epoch this holder holds the actor under.
    fn epoch(&self) -> u64;
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError>;
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError>;
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError>;
    /// At most `most` rows under `prefix`, from `start` on, in key order, so a page costs what it
    /// returns.
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError>;
    /// A message to another actor, leaving with this transaction's changes or not at all. `to` is a bare name,
    /// which the host sends under this machine's own scope.
    fn send(&mut self, to: &str, id: u64, body: Vec<u8>);
    /// Run `name` at `deadline_ms`, replacing any timer of that name. A failed run may retry
    /// `retries` times.
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], retries: u32) -> Result<(), MachineError>;
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError>;
}

/// A run as a host gives it: its transaction, and the node part of the seam beside it, which is outside that
/// transaction, so it is not rolled back and does not last past the process.
pub trait OnNode: Txn {
    /// The scope the host minted for this run from the name the runtime holds this actor under, if that name has one.
    fn running(&self) -> Option<&RunningScope>;
    /// What this life of the node holds under this key.
    fn on_node(&self, key: &[u8]) -> Option<Vec<u8>>;
    /// Tells this life of the node something under this key.
    fn tell_node(&mut self, key: &[u8], value: &[u8]);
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
    /// Told, before it starts, the scope the host minted from the name the runtime holds this actor under
    /// (S-TENANT-01), or why that name is in no scope. `Err` here means the actor serves nothing, so a machine
    /// runs in no scope only if it says so.
    fn runs_in(&mut self, running: Result<RunningScope, InputError>) -> Result<(), MachineError> {
        running.map(drop).map_err(MachineError::from)
    }
    /// Whether this holder knows what it serves under. Until it does its start hook waits, and it serves nothing.
    /// A machine that says no has told the node what it waits for.
    fn can_serve(&mut self, _txn: &mut impl OnNode) -> bool {
        true
    }
    /// Runs before this holder serves anything, with what a restore gave it.
    fn start(&mut self, _txn: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
    /// The rest of this holder's start path, once its first snapshot is stored and its ownership rechecked
    /// (S-CLUSTER-03): it loads what the actor serves under and reads through the read door callers use, and keeps
    /// what that read came to for [`Self::read_at_start`]. `Err` means there is nothing to serve with, and that
    /// stays in this actor, typed (S-TENANT-05). A machine that wraps another hands this, [`Self::read_at_start`] and
    /// [`Self::told_on_nothing`] on to it, or its actors never load a bundle and every door claims.
    fn recovered(&mut self, _running: Option<&RunningScope>, _txn: &mut impl Txn) -> Result<(), StartFailure> {
        Ok(())
    }
    /// What the read of [`Self::recovered`] came to. A log with a row that does not read fails what needs it, here
    /// and on every request, and closing would only carry a damaged disk's page to the bucket.
    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        Ok(ReadAnswer::Absent)
    }
    /// What a request is told on an actor with no files, with no claim, activation or snapshot (S-CLUSTER-02), or
    /// `None` if it goes to the actor. A machine that says nothing has every request go there.
    fn told_on_nothing(&mut self, _request: &[u8], _now_ms: u64) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(None)
    }
    /// Run one request, and return the reply.
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError>;
    /// Run one due timer.
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError>;
    /// One request as a host runs it. A machine that needs nothing of its node just handles it.
    fn handle_on_node(&mut self, request: &[u8], txn: &mut impl OnNode) -> Result<Vec<u8>, MachineError> {
        self.handle(request, txn)
    }
    /// One due timer as a host runs it.
    fn on_timer_on_node(&mut self, timer: &DueTimer, txn: &mut impl OnNode) -> Result<(), MachineError> {
        self.on_timer(timer, txn)
    }
    /// One give-up as a host runs it.
    fn on_give_up_on_node(&mut self, timer: &DueTimer, txn: &mut impl OnNode) -> Result<bool, MachineError> {
        self.on_give_up(timer, txn)
    }
    /// The host has given up on this timer, having spent its retries, and this is the machine reading its
    /// record of that (S-WORK-03). It may come again, so it must cope with a repeat. Says whether its commit
    /// holds the give-up now, in which case the host's record of it goes with this transaction.
    fn on_give_up(&mut self, _timer: &DueTimer, _txn: &mut impl Txn) -> Result<bool, MachineError> {
        Ok(false)
    }
}
