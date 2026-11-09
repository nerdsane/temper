//! covers = ["S-EVOLVE-03", "S-VERIFY-02"]
//! route = "dst"
//!
//! A node's turn off any handler moves the row its handlers read, and whatever drives the node writes that row after the
//! turn, on a thread of its own, so a handler can start between the two. It reads the old row. So what a deploy's answer
//! waits for has to be read once the row has moved, or that handler is in no drain, and the answer passes with its move
//! still to land under the old bundle (S-CLUSTER-01's default; the board model's `open_work_is_read_after_the_row_moves`,
//! its F-1). The move here reaches its node just there, after the turn that moves the row for a second deploy, when no
//! older life is left to wait for, so nothing but the drain holds the answer back. It runs under the old position, and the
//! barrier's row does not pass until it has been answered. The same holds under the seed's faults and moves, where the
//! simulator's driver runs what it draws between a turn and its work.
use super::deploying::{
    APP, Deploying, FIRST, NODE, PAST_ANY_LEASE_MS, SECOND, THIRD, a_person, actor_of, control_body, control_of,
    move_body, on_one_node, order, verdict,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_kernel::commit::CommitRecord;
use temper_kernel::control::{ControlReply, ControlRequest};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, Failure, NodeView, Request, Scenario, Schedule, Sim, World};

const THE_ORDER: &str = "in-the-gap";
/// A run under the seed's faults, after the script.
const STEPS_UNDER_FAULTS: usize = 800;
/// How long a script waits for a deploy's answer, a little at a time.
const MOST_SECONDS: u64 = 240;
const A_SECOND_MS: u64 = 1_000;

/// The rule of the run: once a move has begun in the gap, the barrier's row does not pass its deploy until that move's
/// caller has heard.
#[derive(Debug, Default)]
struct TheDrain {
    working: bool,
    keys: u64,
    /// The move sent in the gap, and the deploy whose row it comes before.
    in_the_gap: Option<(Vec<u8>, u64)>,
    began: bool,
    heard: bool,
    replies: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Scenario for TheDrain {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        self.keys += 1;
        let actor = order(["o0", "o1", THE_ORDER][rng.choose(3)]);
        let action = ["Open", "Touch"][rng.choose(2)];
        let key = format!("work-{}", self.keys);
        Some(Request {
            body: move_body(action, &actor, &key),
            actor,
        })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let gap = self.in_the_gap.as_ref().map(|(body, _)| body.clone());
        match event {
            Event::Started { body, .. } if gap.as_ref() == Some(body) => self.began = true,
            Event::Answered { body, reply, .. } => {
                self.heard |= gap.as_ref() == Some(body);
                self.replies.insert(body.clone(), reply.clone());
            }
            _ => {}
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        let Some((_, deploy)) = self.in_the_gap else {
            return Ok(());
        };
        let passed = node.barrier_passed(&actor_of(APP, ""));
        if self.began && !self.heard && passed.is_some_and(|last| last >= deploy) {
            return Err(format!(
                "the barrier passed the deploy at {deploy} with a move that read the old row still to be answered"
            ));
        }
        Ok(())
    }
}

type Machine = Sim<Deploying>;

fn failed(sim: &Machine, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// One request, with time passing only if the work needs it, and its reply.
fn asked(
    sim: &mut Machine,
    checks: &mut TheDrain,
    seed: u64,
    (actor, body): (&str, &[u8]),
) -> Result<Vec<u8>, Failure> {
    checks.replies.remove(body);
    sim.send(NODE, actor, body, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if !checks.replies.contains_key(body) {
        sim.pass(PAST_ANY_LEASE_MS, &[NODE], checks)?;
    }
    checks
        .replies
        .remove(body)
        .ok_or_else(|| failed(sim, seed, format!("{actor} was asked and never answered")))
}

fn of_control(
    sim: &mut Machine,
    checks: &mut TheDrain,
    seed: u64,
    request: &ControlRequest,
) -> Result<ControlReply, Failure> {
    let reply = asked(sim, checks, seed, (&control_of(APP), &control_body(request)))?;
    ControlReply::from_bytes(&reply).map_err(|why| failed(sim, seed, format!("a control reply does not read: {why:?}")))
}

fn key_of(checks: &mut TheDrain) -> String {
    checks.keys += 1;
    format!("key-{}", checks.keys)
}

/// This bundle proposed and admitted on this parent, and the proposal's position.
fn admitted(
    sim: &mut Machine,
    checks: &mut TheDrain,
    seed: u64,
    (bundle, parent): (&str, &str),
) -> Result<u64, Failure> {
    let propose = ControlRequest::Propose {
        bundle: bundle.to_owned(),
        parent: parent.to_owned(),
        principal: a_person(),
        key: key_of(checks),
    };
    let ControlReply::Proposed { position: proposal } = of_control(sim, checks, seed, &propose)? else {
        return Err(failed(sim, seed, format!("a proposal of {bundle} was not journaled")));
    };
    let end = ControlRequest::EndAdmission {
        proposal,
        verdict: verdict(bundle, true),
    };
    if !matches!(of_control(sim, checks, seed, &end)?, ControlReply::Admission { .. }) {
        return Err(failed(sim, seed, format!("the admission of {bundle} did not end")));
    }
    Ok(proposal)
}

fn answered(sim: &mut Machine, checks: &mut TheDrain, seed: u64, deploy: u64) -> Result<(), Failure> {
    for _ in 0..MOST_SECONDS {
        match of_control(sim, checks, seed, &ControlRequest::AnswerOf { deploy })? {
            ControlReply::Answered { .. } => return Ok(()),
            ControlReply::Waiting { .. } => sim.pass(A_SECOND_MS, &[NODE], checks)?,
            other => return Err(failed(sim, seed, format!("a deploy's answer was asked for: {other:?}"))),
        }
    }
    Err(failed(sim, seed, format!("the deploy at {deploy} was never answered")))
}

fn deploys(sim: &mut Machine, checks: &mut TheDrain, seed: u64, proposal: u64) -> Result<u64, Failure> {
    let deploy = ControlRequest::Deploy {
        proposal,
        principal: a_person(),
        key: key_of(checks),
    };
    match of_control(sim, checks, seed, &deploy)? {
        ControlReply::Committed { position } => Ok(position),
        other => Err(failed(sim, seed, format!("a deploy did not commit: {other:?}"))),
    }
}

fn the_log(sim: &Machine, seed: u64, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
    let world = sim.world();
    let nodes = world.nodes();
    let rows = nodes
        .iter()
        .find(|one| one.id() == NODE)
        .map(|one| one.rows(actor, LOG_PREFIX));
    let Some(Ok(Some(rows))) = rows else {
        return Err(failed(sim, seed, format!("the node has no log of {actor} to read")));
    };
    let read = |(_, row): &(Vec<u8>, Vec<u8>)| CommitRecord::from_row(row);
    rows.iter()
        .map(read)
        .collect::<Result<_, _>>()
        .map_err(|why| failed(sim, seed, format!("a row of {actor}'s log does not read: {why:?}")))
}

fn script(sim: &mut Machine, checks: &mut TheDrain, seed: u64) -> Result<(), Failure> {
    let the_order = order(THE_ORDER);
    let open = move_body("Open", &the_order, &key_of(checks));
    asked(sim, checks, seed, (&the_order, &open))?;

    // A first deploy, as far as its answer, so no older life is left to wait for.
    let proposal = admitted(sim, checks, seed, (SECOND, FIRST))?;
    let first = deploys(sim, checks, seed, proposal)?;
    answered(sim, checks, seed, first)?;
    let touch = move_body("Touch", &the_order, &key_of(checks));
    asked(sim, checks, seed, (&the_order, &touch))?;

    // The second: the move reaches its node after the turn that moves the row, and before that row moves.
    let proposal = admitted(sim, checks, seed, (THIRD, SECOND))?;
    let in_the_gap = move_body("Touch", &the_order, &key_of(checks));
    let deploy_at = proposal.saturating_add(2);
    checks.in_the_gap = Some((in_the_gap.clone(), deploy_at));
    sim.when_a_row_moves(NODE, &the_order, &in_the_gap);
    let second = deploys(sim, checks, seed, proposal)?;
    if second != deploy_at {
        return Err(failed(
            sim,
            seed,
            format!("this deploy is at {second}, and this looked for it at {deploy_at}"),
        ));
    }
    answered(sim, checks, seed, second)?;
    if !checks.began {
        return Err(failed(
            sim,
            seed,
            "no move came between a turn and its row, so this says nothing".to_owned(),
        ));
    }
    let log = the_log(sim, seed, &the_order)?;
    let ran_under = log.last().map(|commit| commit.control_position);
    if ran_under.is_none_or(|position| position >= second) {
        return Err(failed(
            sim,
            seed,
            format!(
                "the move between a turn and its row ran under position {ran_under:?}, and it read the row before position \
             {second}, so this says nothing"
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut checks = TheDrain::default();
    let mut sim = match Sim::<Deploying>::start(seed, on_one_node(STEPS_UNDER_FAULTS), &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed).and_then(|()| {
        checks.working = true;
        sim.run(&mut checks)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
