//! What the program did, in the protocol's words: each thing the production nodes said on a step of
//! the run becomes the protocol step it is. This is the only place that reads the runtime for the
//! trace check (C-11). It reads what the nodes said and what the store holds, and it changes neither.
use crate::protocol::{EpochRecord, Hold, Holder, ProtocolStep, ReadId};
use std::collections::{BTreeMap, BTreeSet};
use temperd_dst::{IoId, Notice, Step};
use temperd_execution::Outcome;
use temperd_execution::engine::{Output as EngineOutput, Work};
use temperd_messaging::router::Output;
use temperd_ownership::store::Operation;
use temperd_ownership::{Activation, Effect, Owner, Process, RequestId, owner_key};

/// What it takes to name a step: the actors held so far, the reads of their epoch records still on
/// their way to the store, and the nodes that were up.
#[derive(Debug, Default)]
pub struct Recording {
    actor_of_epoch_record: BTreeMap<String, String>,
    reads_on_their_way: BTreeMap<RequestId, String>,
    nodes_up: BTreeSet<u64>,
}

const fn holder(process: Process) -> Holder {
    Holder {
        node: process.node,
        boot: process.boot,
    }
}
fn hold(activation: &Activation) -> Hold {
    Hold {
        holder: holder(activation.holder),
        actor: activation.actor.clone(),
        epoch: activation.epoch,
    }
}
const fn read_id(request: RequestId) -> ReadId {
    ReadId {
        reader: holder(request.process),
        sequence: request.sequence,
    }
}

impl Recording {
    /// The protocol steps of one step of the run. A read reached the store before anything it led to
    /// was said, and a node that dies does so after whatever it said on the way. A node that is no
    /// longer up has died, by whichever step took it.
    pub fn steps_of(
        &mut self,
        taken: &Step,
        said: &[(u64, Output)],
        nodes_up: BTreeSet<u64>,
        owner_of: impl Fn(&str) -> Option<Owner>,
    ) -> Vec<ProtocolStep> {
        let mut steps = vec![];
        if let Step::Apply(IoId::Core(request)) = taken
            && let Some(actor) = self.reads_on_their_way.remove(request)
        {
            let found = owner_of(&actor).map(|owner| EpochRecord {
                owner: owner.holder.map(holder),
                epoch: owner.epoch,
            });
            steps.push(ProtocolStep::ReadEpochRecord {
                read: read_id(*request),
                actor,
                found,
            });
        }
        for (node, output) in said {
            if let Output::Engine(output) = output {
                self.note(*node, output, &owner_of, &mut steps);
            }
        }
        for node in self.nodes_up.difference(&nodes_up) {
            steps.push(ProtocolStep::Crash { node: *node });
        }
        self.nodes_up = nodes_up;
        steps
    }

    fn note(
        &mut self,
        node: u64,
        output: &EngineOutput,
        owner_of: &impl Fn(&str) -> Option<Owner>,
        steps: &mut Vec<ProtocolStep>,
    ) {
        let step = match output {
            EngineOutput::Send(IoId::Core(request), Operation::Get { key }) => {
                if let Some(actor) = self.actor_of_epoch_record.get(key) {
                    self.reads_on_their_way.insert(*request, actor.clone());
                }
                return;
            }
            EngineOutput::Owner(Effect::Restore(activation)) => {
                let (actor, key) = (activation.actor.clone(), owner_key(&activation.actor));
                self.actor_of_epoch_record.insert(key, actor);
                ProtocolStep::Acquire {
                    hold: hold(activation),
                    store_epoch: owner_of(&activation.actor).map_or(0, |owner| owner.epoch),
                }
            }
            EngineOutput::Notice(Notice::Installed {
                activation,
                reused,
                plan,
            }) => ProtocolStep::Recover {
                hold: hold(activation),
                restored_from: plan.as_ref().map(|plan| plan.epoch),
                reused: *reused,
            },
            EngineOutput::Notice(Notice::Built { activation, name, .. }) => ProtocolStep::StageFile {
                hold: hold(activation),
                file: name.txid,
                area: name.epoch,
                snapshot: name.snapshot,
            },
            EngineOutput::Work(Work::Start { activation, .. }) => ProtocolStep::Request { hold: hold(activation) },
            // A library run has no author code: it spends a timer's retry or tidies a timer's entry.
            EngineOutput::Work(Work::StartTimer { activation, .. } | Work::StartLibrary { activation, .. }) => {
                ProtocolStep::StartFire { hold: hold(activation) }
            }
            EngineOutput::Held {
                activation,
                ticket,
                message,
                ..
            } => ProtocolStep::Stage {
                hold: hold(activation),
                ticket: *ticket,
                message: *message,
            },
            EngineOutput::Notice(Notice::Bound {
                activation,
                reply,
                txid,
            }) => ProtocolStep::Bind {
                hold: hold(activation),
                ticket: *reply,
                file: *txid,
            },
            EngineOutput::Notice(Notice::Durable { activation, txid }) => ProtocolStep::StoreReceive {
                hold: hold(activation),
                file: *txid,
            },
            EngineOutput::Owner(Effect::Release {
                check,
                activation,
                replies,
            }) => ProtocolStep::Recheck {
                hold: hold(activation),
                read: read_id(*check),
                tickets: replies.clone(),
            },
            // A typed unknown says nothing took effect for certain, so it needs no check to leave.
            EngineOutput::Reply {
                outcome: Outcome::Unknown(_),
                ..
            } => return,
            EngineOutput::Reply { message, .. } => ProtocolStep::Answer {
                node,
                message: *message,
            },
            EngineOutput::Deliver { from, .. } => ProtocolStep::SendLeaves {
                node,
                actor: from.clone(),
            },
            EngineOutput::Owner(Effect::Unload { actor, .. }) => ProtocolStep::Unload {
                node,
                actor: actor.clone(),
            },
            EngineOutput::Owner(Effect::Evicted(activation) | Effect::HandedOff(activation)) => ProtocolStep::Unload {
                node,
                actor: activation.actor.clone(),
            },
            // A process that stopped holds nothing and answers nothing, as after a crash.
            EngineOutput::Owner(Effect::Stopped(_)) => ProtocolStep::Crash { node },
            _ => return,
        };
        steps.push(step);
    }
}
