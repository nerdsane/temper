//! covers = ["S-TENANT-05", "S-CLUSTER-03"]
//! route = "dst"
//!
//! An install panicked holding the global lock (L2-187), and one failing app held the rest down. Here one app's start
//! panics in the middle of its node's boot, with the seed's faults running through it. That app has failed, typed,
//! and its calls fail. The apps beside it, in its tenant and another, serve with no wait beyond their own starts, and
//! each is ready on its own.
use super::starting::{
    BUNDLE, CONTROL_POSITION, Heard, NODES, PAST_ANY_LEASE_MS, Run, actor_of, app_prefix, move_of, on_the_seam,
    read_of, scripted, the_table,
};
use crate::Ending;
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_kernel::scope::AppId;
use temper_kernel::start::{AppStatus, BundleUnreadable, StartFailure, StartStatus};
use temper_sim::{Failure, Request, Step};
use temper_step::TransitionTable;

const TENANT: u128 = 3;
const OTHER_TENANT: u128 = 4;
const PANICKING_APP: u128 = 13;
const BESIDE_APP: u128 = 14;
const ELSEWHERE_APP: u128 = 15;
/// What an app's control actor is called, under its prefix.
const CONTROL: &str = "control";
/// As long as a healthy actor's read may take with its node's lease to wait out.
const MOST_LATE_MS: u64 = 2 * PAST_ANY_LEASE_MS;
/// How many moves the seed's workload asks for under its faults.
const WORKLOAD: usize = 20;

#[derive(Debug)]
pub struct WithAPanic;
impl MoveTable for WithAPanic {
    fn table() -> TransitionTable {
        the_table()
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: CONTROL_POSITION,
        }
    }
    fn bundle_of(app: AppId) -> Result<TransitionTable, BundleUnreadable> {
        assert!(app != AppId::new(PANICKING_APP), "this app's start panics");
        Ok(the_table())
    }
}
type Script = Run<MachineFrom<WithAPanic>>;

fn serves(run: &mut Script, order: &str) -> Result<(), Failure> {
    let asked_ms = run.sim.world().elapsed_ms();
    let told = run.read(NODES[0], order)?;
    let took_ms = run.sim.world().elapsed_ms() - asked_ms;
    if !matches!(told, ReadOutcome::Found { .. }) {
        return run.fail(format!("{order} stands beside a panic, and a read was told {told:?}"));
    }
    if took_ms > MOST_LATE_MS {
        return run.fail(format!("{order} stands beside a panic, and took {took_ms} ms to read"));
    }
    if !run.is_ready(order) {
        return run.fail(format!(
            "{order} answered beside a panic and no node reports it ready: {:?}",
            run.statuses(order)
        ));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let panicking = actor_of(TENANT, PANICKING_APP, "order");
    let beside = actor_of(TENANT, BESIDE_APP, "order");
    let elsewhere = actor_of(OTHER_TENANT, ELSEWHERE_APP, "order");
    let panicking_app = app_prefix(TENANT, PANICKING_APP);
    let its_control = format!("{panicking_app}{CONTROL}");
    run.committed(NODES[1], &beside, "Open")?;
    run.committed(NODES[2], &elsewhere, "Open")?;

    run.every_node_dies()?;
    run.heard.damaged(&panicking, StartFailure::Panicked);
    run.heard.damaged(&its_control, StartFailure::Panicked);
    run.every_node_boots_after(PAST_ANY_LEASE_MS)?;
    for actor in [&panicking, &beside, &elsewhere] {
        run.send_now(NODES[0], actor, &read_of(actor))?;
    }
    for at in 0..WORKLOAD {
        let actor = [&beside, &elsewhere][at % 2];
        run.heard.sends(Request {
            actor: actor.clone(),
            body: move_of("Note", actor, &format!("work-{at}")),
        });
    }
    run.under_the_seeds_faults()?;

    run.ask_once(NODES[0], &panicking, &read_of(&panicking))?;
    serves(run, &beside)?;
    serves(run, &elsewhere)?;
    let outcome = run.ask(NODES[0], &panicking, &read_of(&panicking))?.read_outcome();
    if !matches!(outcome, Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!(
            "{panicking} can't start, and a read of it was told {outcome:?}"
        ));
    }
    let key = run.next_key();
    let moved = run.ask(NODES[0], &panicking, &move_of("Note", &panicking, &key))?;
    if !matches!(moved.write_outcome(), Some(WriteOutcome::Failed { .. })) {
        return run.fail(format!(
            "{panicking} can't start, and a move on it was told {:?}",
            moved.write_outcome()
        ));
    }
    let statuses = run.statuses(&panicking);
    let panicked = StartStatus::Failed {
        why: StartFailure::Panicked,
    };
    if !statuses.iter().any(|(_, status)| *status == panicked) {
        return run.fail(format!("{panicking}'s start panicked, and the nodes say {statuses:?}"));
    }

    let on = run.a_node_up();
    run.sim.apply(Step::Load(on, its_control), &mut run.heard)?;
    run.sim.drive(&mut run.heard, |_| true, |_| false)?;
    let stands = run.sim.world().app_status(&panicking_app);
    let failed = AppStatus::Failed {
        why: StartFailure::Panicked,
    };
    if stands != failed {
        return run.fail(format!(
            "app {panicking_app}'s control actor panicked at its start, and the app stands as {stands:?}"
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted::<MachineFrom<WithAPanic>>(seed, on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
