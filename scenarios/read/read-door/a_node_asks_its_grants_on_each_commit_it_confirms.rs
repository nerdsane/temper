//! covers = ["S-POLICY-04"]
//! route = "dst"
//!
//! A node's program, once it runs off its handlers, hears each commit its node confirms (`Node::run_off_handlers`, over
//! the engine `temperd_execution::Config::of_a_node` configures, which tells confirmed commits with no seam), and on one
//! of its app's control actor it asks that actor again what its log holds, whatever its clock says
//! (`temper_host::program::asks_on_a_commit`, as serve's `hear_grants` asks). So the node that holds the control actor
//! decides under a grant from the commit that gave it, and not one `GRANTS_ASK_AGAIN` later.
//!
//! Here every node runs as a node's program is configured: no seam, and a node with no lease holds what comes in. The
//! owner gives grant after grant with the seed's faults going on between, and each give a node commits and confirms
//! while its program hears its commits is followed by that node's ask of the control actor in the steps its program
//! takes after that step: before the run's clock moves or any node's life starts or ends, and within a few steps. So an
//! ask on the node's own clock, or one a new life makes as it starts, never counts for one. A give is confirmed when its node's ownership check lets
//! its outcome go and its reply comes of it: the engine tells the commit and sends the reply together, and an outcome
//! its node let go of after that holder had gone is neither. A give confirmed before its node's program runs off its
//! handlers is heard by no one, as on a real node, and is not judged; at least one give must be judged, so the run is a
//! test.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use super::orders_under_a_door::{Node, actor_of, name, person, serving, the_owner_gives_its_grants};
use crate::Ending;
use crate::grants::{CONTROL, until_answered};
use temper_ir::kinds::policy::{Grantable, GroupRef};
use temper_ir::values::OpaqueId;
use temper_kernel::control::{ControlRequest, GrantAsked};
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, Step, World};

/// How many grants the owner gives once the app's own are given.
const GIVES: usize = 6;
/// How many steps of the seed's faults run between two gives.
const STEPS_OF_FAULTS: usize = 150;
/// How many steps after the one that confirmed a give its node's ask may come at most: the steps a node's program and
/// its following of grants take after a step, before the run draws its next, are a handful.
const AT_ONCE: usize = 64;

/// What the run heard of the gives the control actor committed, and of the grants asks it was sent.
#[derive(Debug, Default)]
struct Ear {
    /// The gives on their way to a commit, by the node committing each and its body.
    committing: BTreeSet<(u64, Vec<u8>)>,
    /// The gives whose node's ownership check let their outcome go, by body, with no reply heard yet: the node, the
    /// transition, and whether its program heard its commits then.
    released: BTreeMap<Vec<u8>, (u64, usize, bool)>,
    /// Each give a node confirmed while its program heard its commits: the node, and the transition that confirmed it.
    judged: Vec<(u64, usize)>,
    /// Gives confirmed on a node whose program did not hear its commits yet.
    unheard: usize,
    /// The transitions that sent the control actor a grants ask, each the step's own index plus one.
    grants_asked: BTreeSet<usize>,
}

impl Scenario for Ear {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        let control = actor_of(CONTROL);
        // A node that went down took what it was committing with it.
        let up: BTreeSet<u64> = world.nodes().iter().map(NodeView::id).collect();
        self.committing.retain(|(node, _)| up.contains(node));
        self.released.retain(|_, (node, ..)| up.contains(node));
        match event {
            Event::Called { actor, body } if *actor == control && is_a_grants_ask(body) => {
                self.grants_asked.insert(world.transition());
            }
            // A run that writes nothing, a give asked again and answered from the log among them, confirms no commit, so
            // what its node heard of an earlier run of that give is over.
            Event::Committing {
                node,
                actor,
                request: Some(body),
                made,
                ..
            } if *actor == control && is_a_give(body) => {
                // A give run again is one whose last run, if no reply came of it, confirmed nothing.
                self.released.remove(body);
                if made.is_empty() {
                    self.committing.remove(&(*node, body.clone()));
                } else {
                    self.committing.insert((*node, body.clone()));
                }
            }
            Event::Released {
                node, actor, requests, ..
            } if *actor == control => {
                for body in requests {
                    if !self.committing.remove(&(*node, body.clone())) {
                        continue;
                    }
                    let nodes = world.nodes();
                    let hears = nodes.iter().any(|view| view.id() == *node && view.hears_its_commits());
                    self.released.insert(body.clone(), (*node, world.transition(), hears));
                }
            }
            Event::Answered { actor, body, .. } if *actor == control => match self.released.remove(body) {
                Some((node, at, true)) => self.judged.push((node, at)),
                Some((_, _, false)) => self.unheard += 1,
                None => {}
            },
            _ => {}
        }
        Ok(())
    }
}

fn is_a_grants_ask(body: &[u8]) -> bool {
    matches!(ControlRequest::from_bytes(body), Ok(ControlRequest::Grants))
}

fn is_a_give(body: &[u8]) -> bool {
    matches!(ControlRequest::from_bytes(body), Ok(ControlRequest::Give { .. }))
}

fn stopped(sim: &Sim<Node>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// The steps that judge each give, by their index in the order taken: each send to the app's control actor, with the
/// node it went from, and each step that moves the run's clock or starts or ends a node's life, which an ask that answers
/// a commit at once never waits for.
fn sends_and_moves(sim: &Sim<Node>) -> (Vec<(usize, u64)>, Vec<usize>) {
    let control = actor_of(CONTROL);
    let index = Cell::new(0_usize);
    let (sends, moves) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
    let _ = sim.took(|step| {
        let at = index.get();
        index.set(at + 1);
        match step {
            Step::Send { node, actor, .. } if *actor == control => sends.borrow_mut().push((at, *node)),
            Step::Advance(_)
            | Step::SkewWall(..)
            | Step::ClockAhead(..)
            | Step::Boot(_)
            | Step::Crash(_)
            | Step::PowerLoss(..)
            | Step::LoseNode(_)
            | Step::Pause(_)
            | Step::Resume(_) => moves.borrow_mut().push(at),
            _ => {}
        }
        false
    });
    (sends.into_inner(), moves.into_inner())
}

/// The index of each step that sent this node's grants ask to the app's control actor, in the order taken.
fn grants_asks_from(sends: &[(usize, u64)], grants_asked: &BTreeSet<usize>, node: u64) -> Vec<usize> {
    let from_it = sends.iter().filter(|&&(_, from)| from == node);
    from_it
        .map(|&(at, _)| at)
        .filter(|at| grants_asked.contains(&(at + 1)))
        .collect()
}

fn script(sim: &mut Sim<Node>, ear: &mut Ear, seed: u64) -> Result<(), Failure> {
    the_owner_gives_its_grants(sim, ear, seed)?;
    for give in 0..GIVES {
        sim.run_for(STEPS_OF_FAULTS, ear)?;
        let asked = ControlRequest::Give {
            grant: GrantAsked::of(
                OpaqueId::new(format!("member-{give}")),
                Grantable::Group(GroupRef(name("clerks"))),
            ),
            principal: person("olga"),
            key: format!("give-a-member-{give}"),
        };
        let body = asked
            .to_bytes()
            .map_err(|why| stopped(sim, seed, format!("a give has no form: {why:?}")))?;
        // A give never answered is judged by what the run heard of it, if it committed.
        until_answered(sim, ear, &actor_of(CONTROL), &body)?;
    }
    if ear.judged.is_empty() {
        return Err(stopped(
            sim,
            seed,
            format!(
                "no give was confirmed on a node whose program heard its commits ({} were on one that didn't yet), so \
                 the run is no test",
                ear.unheard
            ),
        ));
    }
    let (sends, moves) = sends_and_moves(sim);
    for &(node, confirmed_at) in &ear.judged {
        let moved = moves.iter().copied().find(|&at| at >= confirmed_at);
        let until = moved.map_or(confirmed_at + AT_ONCE, |at| at.min(confirmed_at + AT_ONCE));
        let asks = grants_asks_from(&sends, &ear.grants_asked, node);
        let asked = asks.iter().any(|at| (confirmed_at..until).contains(at));
        if !asked {
            let next = asks.iter().find(|&&at| at >= confirmed_at);
            let next = next.map_or_else(
                || "and none after".to_owned(),
                |at| format!("its next came at step {at}"),
            );
            return Err(stopped(
                sim,
                seed,
                format!(
                    "node {node} confirmed a give of the app's control actor at transition {confirmed_at}, while its \
                     program heard its commits, and sent that actor no grants ask before step {until} (the clock moved \
                     or a life began or ended at {moved:?}, or {AT_ONCE} steps passed), {next}: a node's program asks \
                     it again on each commit of it that its node confirms"
                ),
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut ear = Ear::default();
    let mut sim = match Sim::<Node>::start(seed, serving(Options::as_a_node_runs()), &mut ear) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut sim, &mut ear, seed) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
