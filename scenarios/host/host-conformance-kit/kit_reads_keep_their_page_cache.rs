//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a read costs the disk nothing once its pages are cached (L2-026: a page cache cleared on every read)"
//!
//! An actor holds enough rows to fill many pages. Its holder dies, so the first read on the next holder
//! finds its pages on the disk: that is what a read costs with no cache. Reads of it with nothing written
//! between must not each go back to the disk, and together must cost a fraction of that one read, or the
//! cache is being cleared for each one.
use super::kit::{Asks, KitActor, ask_once, ask_until_answered, boot, is_up};
use crate::Ending;
use crate::sample::request;
use crate::workload::ending;
use temper_sim::{Failure, Options, Sim, Step};

const ACTOR: &str = "cached";
const ROWS: u64 = 5_000;
const WARM_READS: u64 = 64;
const COLD_READ: u64 = ROWS + 1;
/// A warm read must cost less than this share of a cold one, and less than one read of the disk.
const WARM_SHARE: u64 = 4;

fn disk_reads(sim: &Sim<KitActor>) -> u64 {
    sim.world().nodes().iter().map(|node| node.disk_reads()).sum()
}

fn script(sim: &mut Sim<KitActor>, checks: &mut Asks) -> Result<Result<(), String>, Failure> {
    let fill = format!("fill 0 {ROWS}");
    if ask_once(sim, checks, 1, ACTOR, fill.as_bytes())?.is_none() {
        return Ok(Err("the rows were never written: nothing tested".to_owned()));
    }
    let Some(holder) = checks
        .holders
        .get(ACTOR)
        .copied()
        .filter(|node| is_up(&sim.world(), *node))
    else {
        return Ok(Err("no node held the actor: nothing tested".to_owned()));
    };
    sim.apply(Step::Crash(holder), checks)?;
    let before = disk_reads(sim);
    if ask_until_answered(sim, checks, ACTOR, &request("read", COLD_READ))?.is_none() {
        return Ok(Err("the first read was never answered: nothing tested".to_owned()));
    }
    let cold = disk_reads(sim).saturating_sub(before);
    if cold == 0 {
        return Ok(Err("the disks served no reads at all: nothing tested".to_owned()));
    }
    let Some(reader) = checks
        .holders
        .get(ACTOR)
        .copied()
        .filter(|node| is_up(&sim.world(), *node))
    else {
        return Ok(Err("no node held the actor after the read: nothing tested".to_owned()));
    };
    let warm = disk_reads(sim);
    for id in 1..=WARM_READS {
        if ask_once(sim, checks, reader, ACTOR, &request("read", COLD_READ + id))?.is_none() {
            return Ok(Err(format!("read {id} was never answered: nothing tested")));
        }
    }
    let cost = disk_reads(sim).saturating_sub(warm);
    if cost >= WARM_READS {
        return Ok(Err(format!(
            "{WARM_READS} reads of a warm actor cost its disk {cost} reads"
        )));
    }
    if cost.saturating_mul(WARM_SHARE) >= cold.saturating_mul(WARM_READS) {
        return Ok(Err(format!(
            "{WARM_READS} reads of a warm actor cost its disk {cost} reads, and one cold read cost {cold}"
        )));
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
    let mut sim = boot::<KitActor>(seed, options);
    let (failure, fact) = match script(&mut sim, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    ending(&sim, failure, fact)
}
