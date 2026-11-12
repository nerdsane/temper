//! covers = ["S-AUTH-05", "S-AUTH-11"]
//! route = "dst"
//!
//! A fire is decided as a request's move is, whatever the faults do to it: on three nodes, with crashes in a commit and
//! between its writes, a lost node, a partition, a takeover, torn writes, lost fsyncs, a disk that errors and a disk that
//! stays full, as well as what `cause_is_in_every_request` and `engine_error_on_a_fire_is_journaled` run under. A move
//! permitted only as a fire applies when it fires, one permitted only on a request is journaled as refused, and one that
//! policy can't decide is journaled as an engine error, in each case on whichever node holds its actor by then.
//!
//! A byte changed on a node's own disk is left out, as `Options::default` leaves it out. Under it a run can't end, for
//! no reason of a fire's: a holder's capture of a changed log file runs again and again with no time passing, so a
//! drive never ends (finding 6 of `docs/DST-FINDINGS.md`, and `corrupted_disk_keeps_answered_writes`).
use temper_kernel::MakesMachine;
use temper_kernel::commit::{CommitRecord, RefusedFor};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Failure, NodeView, Options, Schedule, Sim};

use super::judge::{Asked, Drawn, Ends, Judge, Work, arm_fire, ask, ask_once_settled, stopped};
use super::ledger::{
    LedgerApp, PAST_THE_LINE, PEEK, SPEND, UNDER_THE_LINE, look, open as open_account, past_the_evaluator, plain,
    with_number,
};
use super::twins::{ALICE, DAVE, NOTE, Named, TwinApp, action_name, actor_of, asked, caller, open, request_of};
use crate::Ending;
use crate::workload::{ending, folded};

/// Past a fire's due time.
const PAST_ITS_DUE_MS: u64 = 4_000;
const STEPS_UNDER_FAULTS: usize = 800;
/// How many fires a seed arms under faults. A move has as many armings as this and one for the script.
const MOST_DRAWN_FIRES: usize = 16;
/// How many times a script waits for what the faults left behind before a fire counts as lost.
const MOST_WAITS: usize = 8;
const A_WAIT_MS: u64 = 30_000;

const FIRED: Named<'static> = (NOTE, "fired");
const STAMPED: Named<'static> = (NOTE, "stamped");
const DIRECT: Named<'static> = (NOTE, "direct");
const CLEAN: &str = "fire-clean";
const FORBIDDEN: &str = "fire-forbidden";
const POISONED: &str = "fire-poisoned";

fn the_faults() -> Options {
    Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    }
}

/// Fires drawn under faults, each armed by a move of its own, and moves between them.
#[derive(Debug)]
struct Drawing {
    fires: Vec<Asked>,
    moves: Vec<Asked>,
    armed: usize,
}

impl Work for Drawing {
    fn draw(&mut self, rng: &mut Schedule) -> Option<Drawn> {
        if self.armed < MOST_DRAWN_FIRES && rng.choose(2) == 0 {
            let asked = self.fires.get(rng.choose(self.fires.len()))?.clone();
            self.armed += 1;
            return Some(Drawn::Fire { at: self.armed, asked });
        }
        self.moves.get(rng.choose(self.moves.len())).cloned().map(Drawn::Move)
    }
}

/// The longest log of this actor any node has now.
fn longest_log<M: MakesMachine>(sim: &Sim<M>, seed: u64, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
    let world = sim.world();
    let mut longest = Vec::new();
    for node in world.nodes() {
        let rows = match node.rows(actor, LOG_PREFIX) {
            Ok(Some(rows)) => rows,
            Ok(None) => continue,
            Err(why) => return Err(stopped(sim, seed, format!("{actor}'s log: {why}"))),
        };
        if rows.len() > longest.len() {
            longest = rows;
        }
    }
    let read = longest.iter().map(|(_, row)| {
        CommitRecord::from_row(row).map_err(|why| stopped(sim, seed, format!("{actor}'s log does not read: {why:?}")))
    });
    read.collect()
}

fn ended_as_it_must(commit: &CommitRecord, ends: Ends) -> bool {
    match (&commit.refused, ends) {
        (None, Ends::Applied) => !commit.written.is_empty(),
        (Some(RefusedFor::PolicyRefused), Ends::PolicyRefused)
        | (Some(RefusedFor::EngineError { .. }), Ends::EngineError) => commit.written.is_empty(),
        _ => false,
    }
}

/// What a seed runs on one app: each of these fires armed with no fault drawn, more under faults, and every row of
/// each, once the faults have ended, is what its fire must end as.
struct Plan {
    opens: Vec<Asked>,
    fires: Vec<Asked>,
    moves: Vec<Asked>,
    looks: Vec<Asked>,
}

fn run_plan<M: MakesMachine>(seed: u64, plan: &Plan) -> Ending {
    let work = Drawing {
        fires: plan.fires.clone(),
        moves: plan.moves.clone(),
        armed: 0,
    };
    let mut judge = Judge::new(work);
    let mut sim = match Sim::<M>::start(seed, the_faults(), &mut judge) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut judge, seed, plan);
    ending(&sim, went.err(), Ok(()))
}

fn script<M: MakesMachine>(
    sim: &mut Sim<M>,
    judge: &mut Judge<Drawing>,
    seed: u64,
    plan: &Plan,
) -> Result<(), Failure> {
    for one in plan.opens.iter().chain(&plan.moves) {
        ask(sim, judge, seed, one)?;
    }
    for fire in &plan.fires {
        arm_fire(sim, judge, seed, 0, fire)?;
    }
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    sim.pass(PAST_ITS_DUE_MS, &up, judge)?;
    sim.run(judge)?;
    sim.quiet(judge)?;
    for (fire, look) in plan.fires.iter().zip(&plan.looks) {
        let mut rows = Vec::new();
        for _ in 0..MOST_WAITS {
            ask_once_settled(sim, judge, seed, look)?;
            let log = longest_log(sim, seed, &fire.actor)?;
            rows = log
                .into_iter()
                .filter(|row| row.action == fire.request.action)
                .collect();
            if !rows.is_empty() {
                break;
            }
            let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
            sim.pass(A_WAIT_MS, &up, judge)?;
            sim.quiet(judge)?;
        }
        if rows.is_empty() {
            return Err(stopped(sim, seed, format!("the fire on {} never came", fire.actor)));
        }
        if let Some(row) = rows.iter().find(|row| !ended_as_it_must(row, fire.ends)) {
            let said = format!(
                "the fire on {} must end as {:?}, and its row at {} ended {:?}",
                fire.actor, fire.ends, row.position, row.refused
            );
            return Err(stopped(sim, seed, said));
        }
    }
    Ok(())
}

fn fire_of_a_note(at: Named<'_>, kind: &str, ends: Ends) -> Asked {
    Asked {
        actor: actor_of(at),
        request: request_of(at.1, NOTE, &action_name(NOTE, kind), &caller(ALICE), vec![]),
        ends,
    }
}

fn look_at_a_note(at: Named<'_>) -> Asked {
    Asked {
        actor: actor_of(at),
        request: request_of(at.1, NOTE, &action_name(NOTE, "Nobody"), &caller(DAVE), vec![]),
        ends: Ends::PolicyRefused,
    }
}

fn by_its_cause(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "a_fire_is_decided_under_every_fault_but_a_bad_disk");
    let plan = Plan {
        opens: [FIRED, STAMPED, DIRECT].map(|at| open(at, &mut rng)).to_vec(),
        fires: vec![
            fire_of_a_note(FIRED, "Settle", Ends::Applied),
            fire_of_a_note(STAMPED, "Stamp", Ends::PolicyRefused),
        ],
        moves: vec![
            asked(DIRECT, "Settle", ALICE, &mut rng),
            asked(DIRECT, "Stamp", ALICE, &mut rng),
        ],
        looks: [FIRED, STAMPED].map(look_at_a_note).to_vec(),
    };
    run_plan::<TwinApp>(seed, &plan)
}

fn when_it_cannot_decide(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "a_fire_is_decided_under_every_fault_but_a_bad_disk/engine");
    let plan = Plan {
        opens: [CLEAN, FORBIDDEN, POISONED]
            .map(|account| open_account(account, UNDER_THE_LINE))
            .to_vec(),
        fires: vec![
            with_number(SPEND, CLEAN, UNDER_THE_LINE, Ends::Applied),
            with_number(SPEND, FORBIDDEN, PAST_THE_LINE, Ends::PolicyRefused),
            with_number(SPEND, POISONED, past_the_evaluator(&mut rng), Ends::EngineError),
        ],
        moves: vec![plain(PEEK, CLEAN, Ends::Applied)],
        looks: [CLEAN, FORBIDDEN, POISONED].map(look).to_vec(),
    };
    run_plan::<LedgerApp>(seed, &plan)
}

pub fn run(seed: u64) -> Ending {
    let first = by_its_cause(seed);
    if first.failed.is_some() {
        return first;
    }
    let second = when_it_cannot_decide(seed);
    Ending {
        trace: folded(&[first.trace, second.trace.clone()]),
        failed: second.failed,
    }
}
