//! covers = ["S-POLICY-04"]
//! route = "dst"
//!
//! A node follows its app's grants by asking the app's control actor what its log holds, and asks again once
//! `GRANTS_ASK_AGAIN` has passed on its own clock, as a real node's following reads `Node::now_ms`. Here, after the seed's
//! faults and with them over, a node's clock goes back by half that wait just after it has asked. So on its own clock the
//! wait has not passed when the cluster's has, and it must not ask again until its own clock says so. And it must ask by
//! then, so the run is no test of a node that stopped asking. A node follows an app's grants once a machine there has
//! needed them, so a read of the app's order goes through that node's door first.
use super::orders_under_a_door::{
    ANN, Node, ORDER, THE_ORDER, actor_of, read, serving, the_order, the_owner_gives_its_grants,
};
use crate::Ending;
use crate::grants::CONTROL;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_sim::{Failure, NodeView, Options, Scenario, Sim, Step};

/// How long the seed's faults run before the look.
const STEPS_OF_FAULTS: usize = 600;
/// How far the node's clock goes back: half the wait, so the cluster's clock passes it well before the node's does.
const BACK_MS: u64 = GRANTS_ASK_AGAIN.value().0 / 2;
/// How long time is given to show an ask, in steps of a second.
const MOST_WAIT_MS: u64 = 4 * GRANTS_ASK_AGAIN.value().0;

/// Nothing is asked of the run but what its nodes ask themselves.
#[derive(Debug, Default)]
struct Quiet;
impl Scenario for Quiet {}

fn stopped(sim: &Sim<Node>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// How many times this node has asked the app's control actor, by the steps that sent it.
fn asks_from(sim: &Sim<Node>, node: u64) -> usize {
    let control = actor_of(CONTROL);
    sim.took(|step| matches!(step, Step::Send { node: from, actor, .. } if *from == node && *actor == control))
}

fn script(sim: &mut Sim<Node>, quiet: &mut Quiet, seed: u64) -> Result<(), Failure> {
    the_owner_gives_its_grants(sim, quiet, seed)?;
    sim.run_for(STEPS_OF_FAULTS, quiet)?;
    sim.quiet(quiet)?;
    sim.clocks_agree(quiet)?;
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    let Some(node) = up.first().copied() else {
        return Err(stopped(sim, seed, "no node is up once the faults are over".to_owned()));
    };
    sim.call(node, &the_order(), &read(ANN, ORDER, THE_ORDER), quiet)?;
    sim.drive(quiet, |_| true, |_| false)?;
    // Up to the moment this node has just asked.
    let before = asks_from(sim, node);
    let mut waited = 0;
    while asks_from(sim, node) == before {
        if waited >= MOST_WAIT_MS {
            return Err(stopped(sim, seed, format!("node {node} never asked its app's grants")));
        }
        sim.pass(1_000, &up, quiet)?;
        waited += 1_000;
    }
    let asked_at = sim.world().elapsed_ms();
    let asked = asks_from(sim, node);
    sim.apply(Step::SkewWall(node, -BACK_MS.cast_signed()), quiet)?;
    // Until the wait has passed on the node's own clock, which is behind the cluster's by `BACK_MS`.
    let mut waited = 0;
    while asks_from(sim, node) == asked {
        if waited >= MOST_WAIT_MS {
            return Err(stopped(
                sim,
                seed,
                format!("node {node} never asked its app's grants again"),
            ));
        }
        sim.pass(1_000, &up, quiet)?;
        waited += 1_000;
    }
    // Each look is a second apart, so an ask is seen up to a second after it went.
    let gap = sim.world().elapsed_ms() - asked_at;
    let least = GRANTS_ASK_AGAIN.value().0 + BACK_MS - 1_000;
    if gap < least {
        return Err(stopped(
            sim,
            seed,
            format!(
                "node {node} asked its app's grants again {gap} ms after it last did on the cluster's clock, which is \
                 {} ms on its own, short of the {} ms it waits",
                gap.saturating_sub(BACK_MS),
                GRANTS_ASK_AGAIN.value().0
            ),
        ));
    }
    sim.clocks_agree(quiet)
}

pub fn run(seed: u64) -> Ending {
    let mut quiet = Quiet;
    let mut sim = match Sim::<Node>::start(seed, serving(Options::default()), &mut quiet) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut sim, &mut quiet, seed) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
