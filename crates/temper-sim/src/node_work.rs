//! A node's outside work in a run (S-WORK-07): the real [`NodeWork`] over the real door, with only the I/O boundary
//! stood in for. An ask is a step the seed's schedule hears of, a wait reads the run's clock, and what a node hears of
//! a commit is the engine's own word that it is confirmed. Each takes a turn on every transition unless its node is
//! stalled, dies with its node, and starts again when the node boots.

use std::collections::BTreeMap;
use std::fmt::{self, Debug};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Waker};

use temper_egress::client::Client;
use temper_egress::door::EgressDoor;
use temper_egress::effects::{DoorCall, DoorCalling};
use temper_host::node_task::{AskFailed, Asking, NodeSeam, NodeWork, Waiting};
use temper_ir::limits::Milliseconds;
use temperd_dst::Schedule;

use crate::OutsideWork;

/// What a node's work has asked and been answered, and the clock it reads, in one place the run also reaches.
struct Desk {
    next_ticket: u64,
    asked: Vec<Ask>,
    /// What this node's work has said to keep loaded or not, in order.
    kept: Vec<(String, bool)>,
    answers: BTreeMap<u64, Result<Vec<u8>, AskFailed>>,
    now_ms: u64,
    random: Schedule,
}

/// An ask waiting to become its step.
pub(crate) struct Ask {
    pub(crate) ticket: u64,
    pub(crate) actor: String,
    pub(crate) body: Vec<u8>,
}

#[derive(Clone)]
struct Seam {
    desk: Arc<Mutex<Desk>>,
    door: Arc<EgressDoor>,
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
            desk.asked.push(Ask {
                ticket,
                actor: actor.to_owned(),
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

    fn keep_loaded(&self, actor: &str, keep: bool) {
        self.desk().kept.push((actor.to_owned(), keep));
    }

    fn random(&self) -> u64 {
        let mut desk = self.desk();
        desk.random.choose(usize::MAX) as u64
    }

    /// The run's network holds no thread, so a call goes on here, under the seed's schedule.
    fn send(&self, call: DoorCall) -> DoorCalling<'_> {
        Box::pin(async move { call.through(&self.door).await })
    }
}

/// One node's work, for as long as that node stays up.
struct OnNode {
    seam: Seam,
    work: NodeWork<Seam>,
}

/// Every node's outside work in a run.
#[derive(Default)]
pub(crate) struct NodesWork {
    on: BTreeMap<u64, OnNode>,
    /// Which node's ticket each ask's call answers.
    calls: BTreeMap<u64, (u64, u64)>,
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
        self.on.remove(&node);
        self.calls.retain(|_, (on, _)| *on != node);
    }

    fn on_node(&mut self, node: u64, seed: u64, outside: &OutsideWork) -> &mut OnNode {
        self.on.entry(node).or_insert_with(|| {
            let client = Client::over(Box::new(outside.world.clone()));
            let seam = Seam {
                desk: Arc::new(Mutex::new(Desk {
                    next_ticket: 0,
                    asked: vec![],
                    kept: vec![],
                    answers: BTreeMap::new(),
                    now_ms: 0,
                    random: Schedule::stream(seed.wrapping_add(node), "effects"),
                })),
                door: Arc::new(EgressDoor::new(client, &outside.doors, &[])),
            };
            OnNode {
                work: NodeWork::new(seam.clone()),
                seam,
            }
        })
    }

    /// This node holds this actor under this epoch, and a commit of it is confirmed.
    pub(crate) fn heard(&mut self, (node, seed): (u64, u64), outside: &OutsideWork, actor: &str, epoch: u64) {
        self.on_node(node, seed, outside).work.heard(actor, epoch);
    }

    /// This node's turn, at this time. Comes back with what it asked.
    pub(crate) fn turn(&mut self, node: u64, now_ms: u64) -> Vec<Ask> {
        let Some(on) = self.on.get_mut(&node) else {
            return vec![];
        };
        on.seam.desk().now_ms = now_ms;
        on.work.turn(&mut Context::from_waker(Waker::noop()));
        std::mem::take(&mut on.seam.desk().asked)
    }

    /// What this node's work has said to keep loaded or not, since it was last asked.
    pub(crate) fn kept(&mut self, node: u64) -> Vec<(String, bool)> {
        self.on
            .get_mut(&node)
            .map_or_else(Vec::new, |on| std::mem::take(&mut on.seam.desk().kept))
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
            on.seam.desk().answers.insert(ticket, result.map(<[u8]>::to_vec));
        }
    }
}
