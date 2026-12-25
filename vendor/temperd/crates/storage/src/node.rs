//! One process's ownership core and storage core, working as one.
//!
//! The two cores never call each other. Each one's effects become the other's events
//! here, and anything needing the outside world leaves as an [`Output`]: bucket requests,
//! and disk work for [`crate::local::LocalActors`], whose results return as [`Input`]s.
//! The caller owns the clock and the network, and decides when disk work runs. `step`
//! does no I/O, so a large restore delays no lease renewal.
use crate::{
    Config,
    core::{Built, Effect as StorageEffect, Event as StorageEvent, Status, Storage},
    failure::Failure,
    names::{Name, Plan},
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use temperd_ownership::{
    Activation, Effect as OwnerEffect, Event as OwnerEvent, Now, Ownership, Process, Request,
    RequestId,
    store::{Operation, Response},
};

type Result<T = ()> = std::result::Result<T, String>;

/// Which core a request belongs to. Each core numbers its requests from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum IoId {
    Core(RequestId),
    Storage(RequestId),
    /// A lookup. The layer above this one reads its response, and it never reaches this node.
    Messaging(RequestId),
    /// Wake entries and the scan, which only an `Engine` sends and hears.
    Timers(RequestId),
    /// A read a node's request handler makes of the bucket, with no actor behind it. Whatever asked reads its response.
    Listing(RequestId),
}
impl IoId {
    #[must_use]
    pub const fn process(self) -> Process {
        match self {
            Self::Core(id)
            | Self::Storage(id)
            | Self::Timers(id)
            | Self::Messaging(id)
            | Self::Listing(id) => id.process,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Input {
    Owner(OwnerEvent),
    /// Goes to both cores.
    Timer,
    Completed(IoId, Response),
    /// An [`Output::Install`] or [`Output::Reuse`] finished, with TXID 1's file.
    Installed {
        activation: Activation,
        reused: bool,
        plan: Option<Plan>,
        file: Built,
    },
    /// An [`Output::Install`] or [`Output::Reuse`] failed.
    InstallFailed {
        activation: Activation,
        reason: Failure,
    },
    /// A pass of the capturer produced a file.
    Built {
        activation: Activation,
        file: Built,
    },
    /// A handler ended. Its reply waits until storage has saved commit `seq`.
    Handled {
        activation: Activation,
        reply: u64,
        seq: u64,
    },
}

/// What storage did, for observers. Only [`Notice::FinalStored`] needs a response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The local database is ready. `plan` is `None` for a new actor and for a reuse.
    Installed {
        activation: Activation,
        reused: bool,
        plan: Option<Plan>,
    },
    /// A pass of the capturer produced a file.
    Built {
        activation: Activation,
        name: Name,
        seq: u64,
    },
    Bound {
        activation: Activation,
        reply: u64,
        txid: u64,
    },
    Durable {
        activation: Activation,
        txid: u64,
        /// The commit the files through `txid` hold the database through ([`crate::core::Effect::Durable`]).
        seq: u64,
    },
    /// Finish with [`Node::evict`] or [`Node::hand_off`].
    FinalStored(Activation),
    Failed {
        activation: Activation,
        reason: Failure,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Send(IoId, Operation),
    /// Something ownership decided: a route, a release, an unload.
    Owner(OwnerEffect),
    Storage(Notice),
    /// Replace the local files with what a restore downloaded.
    Install {
        activation: Activation,
        plan: Option<Plan>,
        objects: Vec<Vec<u8>>,
    },
    /// Open the local files as they are.
    Reuse(Activation),
    /// The final snapshot, from [`Node::close`].
    Capture {
        activation: Activation,
        txid: u64,
        snapshot: bool,
    },
    /// Let one actor's database go.
    CloseDb(String),
    /// Let every database go.
    CloseAll,
}

enum Work {
    Owner(OwnerEvent),
    Storage(StorageEvent),
}

#[derive(Debug)]
pub struct Node {
    ownership: Ownership,
    storage: Storage,
}

impl Node {
    pub fn new(process: Process, address: impl Into<String>, config: Config) -> Self {
        Self {
            ownership: Ownership::with_timing(process, address, config.timing),
            storage: Storage::new(process, config),
        }
    }
    /// Turn on what the actor machine's seam asks of ownership.
    #[must_use]
    pub fn with_seam(mut self) -> Self {
        self.ownership = self.ownership.with_seam();
        self
    }
    #[must_use]
    pub const fn process(&self) -> Process {
        self.ownership.process()
    }
    /// The actor types this node's leases list from now on.
    pub fn set_actor_types(&mut self, types: Vec<String>) {
        self.ownership.set_actor_types(types);
    }
    #[must_use]
    pub const fn ownership(&self) -> &Ownership {
        &self.ownership
    }
    #[must_use]
    pub const fn storage(&self) -> &Storage {
        &self.storage
    }
    #[must_use]
    pub fn activation(&self, actor: &str) -> Option<&Activation> {
        self.storage.activation(actor)
    }
    #[must_use]
    pub fn status(&self, actor: &str) -> Status {
        self.storage.status(actor)
    }
    #[must_use]
    pub fn may_handle(&self, a: &Activation) -> bool {
        self.ownership.may_handle(a) && self.storage.may_handle(a)
    }
    /// Every reply has been released and every file stored, so the actor can close.
    #[must_use]
    pub fn may_close(&self, a: &Activation) -> bool {
        self.may_handle(a) && self.ownership.idle(a) && self.storage.may_close(a)
    }
    #[must_use]
    pub fn may_finish_closing(&self, a: &Activation) -> bool {
        self.storage.may_finish_closing(a) && self.ownership.idle(a)
    }
    /// The delay until the next timer in either core.
    #[must_use]
    pub fn next_wakeup_ms(&self, now: Now) -> Option<u64> {
        let core = self.ownership.next_wakeup_ms(now);
        let storage = self.storage.next_wakeup_ms(now);
        match (core, storage) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub fn step(&mut self, now: Now, input: Input) -> Vec<Output> {
        let work = match input {
            Input::Owner(event) => vec![Work::Owner(event)],
            // Ownership looks first, and what it decides (a stop, an actor lost) reaches storage before storage's own
            // look, so storage sends nothing for a node or actor ownership has just let go.
            Input::Timer => {
                let mut out = vec![];
                let mut work = VecDeque::new();
                for effect in self.ownership.step(now, OwnerEvent::Timer) {
                    self.owner_effect(effect, &mut work, &mut out);
                }
                work.push_back(Work::Storage(StorageEvent::Timer));
                out.extend(self.pump(now, work.into()));
                return out;
            }
            Input::Completed(IoId::Core(id), r) => {
                vec![Work::Owner(OwnerEvent::Completed(id, r))]
            }
            Input::Completed(IoId::Storage(id), r) => {
                vec![Work::Storage(StorageEvent::Completed(id, r))]
            }
            Input::Completed(IoId::Messaging(_) | IoId::Listing(_), _) => vec![],
            // An `Engine` hands these to its Timers core, so they never come this far.
            Input::Completed(IoId::Timers(_), _) => vec![],
            Input::Installed {
                activation,
                reused,
                plan,
                file,
            } => {
                let mut out = vec![
                    Output::Storage(Notice::Installed {
                        activation: activation.clone(),
                        reused,
                        plan,
                    }),
                    notice_built(&activation, &file),
                ];
                out.extend(self.pump(
                    now,
                    vec![Work::Storage(StorageEvent::Installed { activation, file })],
                ));
                return out;
            }
            Input::InstallFailed { activation, reason } => {
                let mut out = vec![];
                let mut work = VecDeque::new();
                fail(activation, reason, &mut work, &mut out);
                out.extend(self.pump(now, work.into()));
                return out;
            }
            Input::Built { activation, file } => {
                let mut out = vec![notice_built(&activation, &file)];
                out.extend(self.pump(
                    now,
                    vec![Work::Storage(StorageEvent::Built { activation, file })],
                ));
                return out;
            }
            Input::Handled {
                activation,
                reply,
                seq,
            } => vec![Work::Storage(StorageEvent::Handled {
                activation,
                reply,
                seq,
            })],
        };
        self.pump(now, work)
    }

    /// Storage wants a pass of the capturer on this actor.
    #[must_use]
    pub fn wants_capture(&self, actor: &str) -> bool {
        self.storage.wants_capture(actor)
    }
    /// The TXID for the next file, and whether it must be a snapshot. See
    /// [`Storage::next_file`].
    #[must_use]
    pub fn next_file(&self, a: &Activation, force_snapshot: bool) -> Option<(u64, bool)> {
        self.storage.next_file(a, force_snapshot)
    }

    // ---- Leaving ----

    /// Stop admitting handlers and build the final snapshot. Once
    /// [`Notice::FinalStored`] arrives, finish with [`Self::evict`] or [`Self::hand_off`].
    pub fn close(&mut self, now: Now, a: &Activation) -> Result<Vec<Output>> {
        if !self.may_close(a) {
            return Err("the actor has work outstanding".into());
        }
        let mut out = self.pump(now, vec![Work::Storage(StorageEvent::Closing(a.clone()))]);
        if self.storage.may_finish_closing(a) {
            return Ok(out);
        }
        let (txid, snapshot) = self
            .next_file(a, true)
            .ok_or("this activation is not loaded")?;
        out.push(Output::Capture {
            activation: a.clone(),
            txid,
            snapshot,
        });
        Ok(out)
    }
    /// Unload the actor but keep its owner record, and remember that the local file is whole.
    pub fn evict(&mut self, now: Now, a: &Activation) -> Result<Vec<Output>> {
        if !self.may_finish_closing(a) {
            return Err("the final snapshot is not stored".into());
        }
        Ok(self.step(now, Input::Owner(OwnerEvent::Evict(a.clone()))))
    }
    /// Give the owner record up, so that another node can claim with no lease wait.
    pub fn hand_off(&mut self, now: Now, a: &Activation) -> Result<Vec<Output>> {
        if !self.may_finish_closing(a) {
            return Err("the final snapshot is not stored".into());
        }
        Ok(self.step(now, Input::Owner(OwnerEvent::Handoff(a.clone()))))
    }

    // ---- Joining the cores ----

    fn pump(&mut self, now: Now, start: Vec<Work>) -> Vec<Output> {
        let mut out = vec![];
        let mut work: VecDeque<Work> = start.into();
        while let Some(item) = work.pop_front() {
            match item {
                Work::Owner(event) => {
                    for effect in self.ownership.step(now, event) {
                        self.owner_effect(effect, &mut work, &mut out);
                    }
                }
                Work::Storage(event) => {
                    for effect in self.storage.step(now, event) {
                        self.storage_effect(effect, &mut work, &mut out);
                    }
                }
            }
        }
        out
    }
    fn owner_effect(
        &mut self,
        effect: OwnerEffect,
        work: &mut VecDeque<Work>,
        out: &mut Vec<Output>,
    ) {
        match &effect {
            OwnerEffect::Send(Request { id, operation }) => {
                out.push(Output::Send(IoId::Core(*id), operation.clone()));
                return;
            }
            OwnerEffect::Restore(a) => {
                work.push_back(Work::Storage(StorageEvent::Activate(a.clone())));
            }
            OwnerEffect::Unload { actor, .. } => {
                out.push(Output::CloseDb(actor.clone()));
                work.push_back(Work::Storage(StorageEvent::Discard(actor.clone())));
            }
            OwnerEffect::HandedOff(a) => {
                out.push(Output::CloseDb(a.actor.clone()));
                work.push_back(Work::Storage(StorageEvent::Discard(a.actor.clone())));
            }
            OwnerEffect::Evicted(a) => {
                out.push(Output::CloseDb(a.actor.clone()));
                work.push_back(Work::Storage(StorageEvent::Evicted(a.clone())));
            }
            OwnerEffect::Stopped(_) => {
                out.push(Output::CloseAll);
                work.push_back(Work::Storage(StorageEvent::Stopped));
            }
            OwnerEffect::LeaseReady
            | OwnerEffect::Route { .. }
            | OwnerEffect::Release { .. }
            | OwnerEffect::GaveUp { .. }
            | OwnerEffect::Rechecked { .. }
            | OwnerEffect::CheckAskedAgain { .. }
            | OwnerEffect::Lost(_) => {}
        }
        out.push(Output::Owner(effect));
    }
    fn storage_effect(
        &mut self,
        effect: StorageEffect,
        work: &mut VecDeque<Work>,
        out: &mut Vec<Output>,
    ) {
        match effect {
            StorageEffect::Send(Request { id, operation }) => {
                out.push(Output::Send(IoId::Storage(id), operation));
            }
            StorageEffect::Reuse(a) => out.push(Output::Reuse(a)),
            StorageEffect::Install {
                activation,
                plan,
                objects,
            } => out.push(Output::Install {
                activation,
                plan,
                objects,
            }),
            StorageEffect::Restored { activation, txid } => {
                work.push_back(Work::Owner(OwnerEvent::Restored { activation, txid }));
            }
            StorageEffect::Bound {
                activation,
                reply,
                txid,
            } => {
                out.push(Output::Storage(Notice::Bound {
                    activation: activation.clone(),
                    reply,
                    txid,
                }));
                work.push_back(Work::Owner(OwnerEvent::Handled {
                    activation,
                    reply,
                    observed_txid: txid,
                }));
            }
            StorageEffect::Durable {
                activation,
                txid,
                seq,
            } => {
                out.push(Output::Storage(Notice::Durable {
                    activation: activation.clone(),
                    txid,
                    seq,
                }));
                work.push_back(Work::Owner(OwnerEvent::Durable { activation, txid }));
            }
            StorageEffect::FinalStored(a) => out.push(Output::Storage(Notice::FinalStored(a))),
            StorageEffect::Failed { activation, reason } => {
                fail(activation, reason.into(), work, out);
            }
        }
    }
}

fn fail(activation: Activation, reason: Failure, work: &mut VecDeque<Work>, out: &mut Vec<Output>) {
    out.push(Output::Storage(Notice::Failed {
        activation: activation.clone(),
        reason,
    }));
    work.push_back(Work::Owner(OwnerEvent::StorageFailed(activation)));
}
fn notice_built(a: &Activation, file: &Built) -> Output {
    Output::Storage(Notice::Built {
        activation: a.clone(),
        name: Name {
            epoch: a.epoch,
            txid: file.txid,
            snapshot: file.snapshot,
        },
        seq: file.seq,
    })
}
