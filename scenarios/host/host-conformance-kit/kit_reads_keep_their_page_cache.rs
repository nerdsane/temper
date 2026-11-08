//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a read costs the disk nothing once its pages are cached (L2-026: a page cache cleared on every read)"
//!
//! An actor holds enough rows to fill several pages, and is read once to warm its cache. Reads of it
//! with nothing written between must then not each go back to the disk.
use super::kit::{Asks, KitActor, ask_once, start};
use crate::Ending;
use crate::sample::request;
use crate::workload::ending;
use temper_sim::{Failure, Options, Sim};

const ACTOR: &str = "cached";
const ROWS: u64 = 5_000;
const READS: u64 = 64;
const FILL: u64 = ROWS + 1;
const FIRST_READ: u64 = ROWS + 2;

fn disk_reads(sim: &Sim<KitActor>) -> u64 {
    sim.world().nodes().iter().map(|node| node.disk_reads()).sum()
}

fn script(sim: &mut Sim<KitActor>, checks: &mut Asks) -> Result<Result<(), String>, Failure> {
    let filled = ask_once(sim, checks, 1, ACTOR, format!("fill 0 {ROWS}").as_bytes())?;
    checks.answered.insert(FILL, filled.unwrap_or_default());
    if ask_once(sim, checks, 1, ACTOR, &request("read", FIRST_READ))?.is_none() {
        return Ok(Err("the warming read was never answered: nothing tested".to_owned()));
    }
    let warm = disk_reads(sim);
    if warm == 0 {
        return Ok(Err("the disks served no reads at all: nothing tested".to_owned()));
    }
    for id in 1..=READS {
        if ask_once(sim, checks, 1, ACTOR, &request("read", FIRST_READ + id))?.is_none() {
            return Ok(Err(format!("read {id} was never answered: nothing tested")));
        }
    }
    let cost = disk_reads(sim) - warm;
    if cost >= READS {
        return Ok(Err(format!("{READS} reads of a warm actor cost its disk {cost} reads")));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        steps: 8_000,
        ..Options::default()
    };
    let mut checks = Asks::default();
    let mut sim = start::<KitActor>(seed, options);
    let (failure, fact) = match script(&mut sim, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    ending(&sim, failure, fact)
}
