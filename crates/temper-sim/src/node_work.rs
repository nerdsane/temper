//! A node's outside work in a run (S-WORK-07): what a node's program runs off its handlers, [`OutsideWork`], app by app
//! over each app's own door, as `temper-serve` runs it, with only the I/O boundary stood in for. An ask is a step the
//! seed's schedule hears of, a wait reads the run's clock, and what a node hears of a commit is the engine's own word
//! that it is confirmed. Each takes a turn on every transition unless its node is stalled, dies with its node, and starts
//! again when the node boots.

use std::collections::BTreeMap;
use std::fmt::{self, Debug};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Waker};

use temper_egress::client::Client;
use temper_egress::door::EgressDoor;
use temper_egress::effects::{DoorCall, DoorCalling};
use temper_host::node_task::{AskFailed, Asking, NodeSeam, OutsideWork, Running, Waiting};
use temper_ir::kinds::door::Door;
use temper_ir::limits::{Count, Milliseconds};
use temper_ir::values::{Name, Value};
use temper_kernel::module_call::{FailedCall, ModuleEnded};
use temper_kernel::scope::{RunningScope, ScopedMap, mint_running};
use temper_wasm::AppModules;
use temperd_dst::Schedule;

use crate::{ModuleRun, scenario_name};

/// What each node holds of each app's modules, as a verdict named them, reached only through an app's handle.
#[derive(Default)]
pub(crate) struct HeldModules(pub(crate) ScopedMap<AppModules>);

impl Debug for HeldModules {
    /// That there are some, as what it holds is engines.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HeldModules")
    }
}

/// What a node's work has asked and been answered, and the clock it reads, in one place the run also reaches.
struct Desk {
    next_ticket: u64,
    asked: Vec<Ask>,
    answers: BTreeMap<u64, Result<Vec<u8>, AskFailed>>,
    now_ms: u64,
    random: Schedule,
    /// Which module calls this node has run, since it was last asked.
    runs: Vec<ModuleRun>,
}

/// An ask waiting to become its step.
pub(crate) struct Ask {
    pub(crate) ticket: u64,
    pub(crate) actor: String,
    pub(crate) body: Vec<u8>,
}

#[derive(Clone)]
struct Seam {
    node: u64,
    desk: Arc<Mutex<Desk>>,
    door: Arc<EgressDoor>,
    modules: Arc<HeldModules>,
}

impl Seam {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl NodeSeam for Seam {
    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Asking<'a> {
        let ticket = {
            let mut desk = self.desk();
            let ticket = desk.next_ticket;
            desk.next_ticket = ticket.saturating_add(1);
            // The work asks by the name the runtime holds an actor under, and a scenario hears of its asks by its own.
            desk.asked.push(Ask {
                ticket,
                actor: scenario_name(actor),
                body,
            });
            ticket
        };
        Box::pin(std::future::poll_fn(move |_| {
            self.desk()
                .answers
                .remove(&ticket)
                .map_or(std::task::Poll::Pending, std::task::Poll::Ready)
        }))
    }

    fn after(&self, wait: Milliseconds) -> Waiting<'_> {
        let until = self.desk().now_ms.saturating_add(wait.0);
        Box::pin(std::future::poll_fn(move |_| {
            if self.desk().now_ms >= until {
                std::task::Poll::Ready(())
            } else {
                std::task::Poll::Pending
            }
        }))
    }

    /// As `temper-serve`'s seam: a real node has no way yet to keep an actor loaded, so neither has a node here, and the
    /// wake-up behind what is pending brings an unloaded actor back (docs/NOT-WIRED.md, `NodeSeam::keep_loaded`).
    fn keep_loaded(&self, _actor: &str, _keep: bool) {}

    fn random(&self) -> u64 {
        let mut desk = self.desk();
        desk.random.choose(usize::MAX) as u64
    }

    /// The run's network holds no thread, so a call goes on here, under the seed's schedule.
    fn send(&self, call: DoorCall) -> DoorCalling<'_> {
        Box::pin(async move { call.through(&self.door).await })
    }

    /// The real host on the real engine, here and now: its units are the engine's and no clock reads them, so a seed runs the
    /// same call the same. A simulated node ticks no deadline, and stops a call by its instructions alone.
    fn run_module<'a>(&'a self, actor: &'a str, module: &'a Name, input: &'a Value) -> Running<'a> {
        Box::pin(async move {
            let held = match mint_running(actor) {
                Ok(RunningScope::Actor(scope)) => self.modules.0.get(&scope.app()),
                _ => None,
            };
            let (ended, instructions) = held
                .map_or((ModuleEnded::Failed(FailedCall::CouldNotCall), Count(0)), |modules| {
                    modules.run(module, input)
                });
            self.desk().runs.push(ModuleRun {
                node: self.node,
                actor: scenario_name(actor),
                module: module.clone(),
                ran: !matches!(ended, ModuleEnded::Refused(_)),
            });
            (ended, instructions)
        })
    }
}

/// One node's work, for as long as that node stays up: the desk its apps' seams share, and the work itself.
struct OnNode {
    desk: Arc<Mutex<Desk>>,
    work: OutsideWork<Seam>,
}

impl OnNode {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a run's nodes hold of the outside: the world they reach, and each app with outside work, by its key prefix, with
/// the doors it declares (`temper_host::node_task::asks_outside` has said it has some).
pub(crate) struct Reach<'a> {
    pub(crate) world: &'a crate::outside::Outside,
    pub(crate) apps: &'a [(String, Vec<Door>)],
    pub(crate) modules: &'a Arc<HeldModules>,
}

/// Every node's outside work in a run.
#[derive(Default)]
pub(crate) struct NodesWork {
    on: BTreeMap<u64, OnNode>,
    /// Which node's ticket each ask's call answers.
    calls: BTreeMap<u64, (u64, u64)>,
    /// Which module calls have run on any node, in order, a node that is gone's among them.
    runs: Vec<ModuleRun>,
}

impl Debug for NodesWork {
    /// Which nodes have work, as what it holds is futures.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.on.keys()).finish()
    }
}

impl NodesWork {
    /// A node is gone, and its work with it.
    pub(crate) fn node_down(&mut self, node: u64) {
        if let Some(on) = self.on.get(&node) {
            let ran = std::mem::take(&mut on.desk().runs);
            self.runs.extend(ran);
        }
        self.on.remove(&node);
        self.calls.retain(|_, (on, _)| *on != node);
    }

    /// Which module calls have run on any node, in order.
    pub(crate) fn runs(&self) -> Vec<ModuleRun> {
        let still_up = self.on.values().flat_map(|on| on.desk().runs.clone());
        self.runs.iter().cloned().chain(still_up).collect()
    }

    fn on_node(&mut self, node: u64, seed: u64, reach: &Reach<'_>) -> &mut OnNode {
        self.on.entry(node).or_insert_with(|| {
            let desk = Arc::new(Mutex::new(Desk {
                next_ticket: 0,
                asked: vec![],
                answers: BTreeMap::new(),
                now_ms: 0,
                random: Schedule::stream(seed.wrapping_add(node), "effects"),
                runs: vec![],
            }));
            // Each app's seam reaches that app's doors alone, as a real node's does. Its calls share one door, where serve
            // builds one for each call.
            let seams = reach.apps.iter().map(|(prefix, doors)| {
                let client = Client::over(Box::new(reach.world.clone()));
                let seam = Seam {
                    node,
                    modules: Arc::clone(reach.modules),
                    desk: Arc::clone(&desk),
                    door: Arc::new(EgressDoor::new(client, doors, &[])),
                };
                (prefix.clone(), seam)
            });
            OnNode {
                work: OutsideWork::new(seams.collect::<Vec<_>>()),
                desk,
            }
        })
    }

    /// This node holds this actor, by the name the runtime holds it under, under this epoch, and a commit of it is
    /// confirmed.
    pub(crate) fn heard(&mut self, (node, seed): (u64, u64), reach: &Reach<'_>, actor: &str, epoch: u64) {
        self.on_node(node, seed, reach).work.heard(actor, epoch);
    }

    /// This node's turn, at this time. Comes back with what it asked.
    pub(crate) fn turn(&mut self, node: u64, now_ms: u64) -> Vec<Ask> {
        let Some(on) = self.on.get_mut(&node) else {
            return vec![];
        };
        on.desk().now_ms = now_ms;
        on.work.turn(&mut Context::from_waker(Waker::noop()));
        std::mem::take(&mut on.desk().asked)
    }

    /// This ask has become this call.
    pub(crate) fn asked(&mut self, call: u64, node: u64, ticket: u64) {
        self.calls.insert(call, (node, ticket));
    }

    /// How a call ended, if it was an ask. Says whether it was.
    pub(crate) fn answered(&mut self, call: u64, result: Result<&[u8], AskFailed>) {
        let Some((node, ticket)) = self.calls.remove(&call) else {
            return;
        };
        if let Some(on) = self.on.get_mut(&node) {
            on.desk().answers.insert(ticket, result.map(<[u8]>::to_vec));
        }
    }
}
