//! covers = ["S-CLUSTER-03"]
//! route = "dst"
//!
//! An actor whose store cannot write reports failed with a typed reason, and delays no other (L2-188). One node's disk
//! fills and it is asked for an actor it has to start there. Another node goes on making and serving its own actors
//! with no wait. The actor on the full disk ends with a typed status, failed for its store on that node or ready on
//! another that took it. When the disk has room again, the actor serves.
use super::starting::{Heard, IDLE_MS, Run, move_of, scripted, the_table};
use crate::Ending;
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::start::{StartFailure, StartStatus};
use temper_sim::{Failure, Options, Step};
use temper_step::TransitionTable;

#[derive(Debug)]
pub struct StartsApp;
impl MoveTable for StartsApp {
    fn table() -> TransitionTable {
        the_table()
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-orders".to_owned(),
            control_position: 1,
        }
    }
}
type Orders = MachineFrom<StartsApp>;
type Script = Run<Orders>;

const FULL_NODE: u64 = 1;
const OTHER_NODE: u64 = 2;
const ON_THE_FULL_DISK: &str = "on-the-full-disk";
const BESIDE: &str = "beside-it";
/// A disk with no room at all.
const NO_ROOM: u64 = 0;
/// As long as a healthy actor's first move may take beside a node in trouble: a start, with no time waited.
const MOST_LATE_MS: u64 = 30_000;

fn script(run: &mut Script) -> Result<(), Failure> {
    run.sim.apply(Step::FillDisk(FULL_NODE, Some(NO_ROOM)), &mut run.heard)?;
    let body = move_of("Open", ON_THE_FULL_DISK, "open-on-the-full-disk");
    run.ask_once(FULL_NODE, ON_THE_FULL_DISK, &body)?;

    let asked_ms = run.sim.world().elapsed_ms();
    run.committed(OTHER_NODE, BESIDE, "Open")?;
    let took_ms = run.sim.world().elapsed_ms() - asked_ms;
    if took_ms > MOST_LATE_MS {
        return run.fail(format!("{BESIDE} took {took_ms} ms to serve, beside a node whose disk is full"));
    }
    if !run.is_ready(BESIDE) {
        return run.fail(format!(
            "{BESIDE} committed a move beside a full disk and no node reports it ready: {:?}",
            run.statuses(BESIDE)
        ));
    }

    let statuses = run.statuses(ON_THE_FULL_DISK);
    let typed = statuses.iter().any(|(node, status)| match status {
        StartStatus::Failed {
            why: StartFailure::StoreCannotWrite,
        } => *node == FULL_NODE,
        StartStatus::Ready { .. } => *node != FULL_NODE,
        StartStatus::Starting | StartStatus::Failed { .. } => false,
    });
    if !typed {
        return run.fail(format!(
            "{ON_THE_FULL_DISK} was asked for on a node whose store cannot write, and the nodes say {statuses:?}"
        ));
    }

    run.sim.apply(Step::FillDisk(FULL_NODE, None), &mut run.heard)?;
    run.committed(FULL_NODE, ON_THE_FULL_DISK, "Note")?;
    if !run.is_ready(ON_THE_FULL_DISK) {
        return run.fail(format!(
            "{ON_THE_FULL_DISK} serves again with room on the disk and no node reports it ready: {:?}",
            run.statuses(ON_THE_FULL_DISK)
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        idle_ms: 60 * IDLE_MS,
        ..Options::default()
    };
    scripted::<Orders>(seed, options, Heard::default(), script)
}
