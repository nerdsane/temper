//! covers = ["C-09"]
//! route = "dst"
//!
//! A checkpoint meets a full disk, and the holder's database closes there. Its last close can't checkpoint
//! either, so its write-ahead log and its shared memory stay behind. The disk gets its room back, and the next
//! call restores the actor on that node, where its directory is removed and its snapshot laid down. On a real
//! disk the shared memory is a file in that directory and goes with it, so the simulated disk must drop it too.
//! If it does not, the new database reads the old one's index, looks for frames in a log that no longer has
//! them, and fails each restore with an I/O error for as long as the process lives, which a machine would then
//! be blamed for. Seed 90 of `answers_name_their_actor_and_position` met this at dc266effb81e.
use crate::Ending;
use crate::sample::{Sample, ids_in_reply, request};
use crate::workload::ending;
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, JobKind, Options, Scenario, Sim, Step, World, node_of};

const ACTOR: &str = "a";
const HOLDER: u64 = 1;
const NODES: [u64; 3] = [1, 2, 3];
/// Enough pairs to bring on a checkpoint.
const PAIRS: u64 = 40;
/// A disk that fills may not get its room back before this many leases have passed.
const LEASES_A_DISK_STAYS_FULL: u64 = 4;
const READS: usize = 4;

#[derive(Default)]
struct Watch {
    answered: BTreeSet<u64>,
    freed: bool,
    restored_after: bool,
    read: Option<Vec<u64>>,
    told: Option<String>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Restored { node: HOLDER, .. } => self.restored_after |= self.freed,
            Event::Answered { body, reply, .. } => {
                let ids = ids_in_reply(reply);
                self.answered.extend(ids.iter().copied());
                if body == b"read" {
                    self.read = Some(ids);
                }
            }
            Event::NotAnswered { body, error, .. } if body == b"read" => self.told = Some(error.clone()),
            _ => {}
        }
        Ok(())
    }
}

fn all_done(sim: &mut Sim<Sample>, checks: &mut Watch) -> Result<(), Failure> {
    sim.drive(checks, |_| true, |_| false).map(|_| ())
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options, checks)?;
    sim.send(HOLDER, ACTOR, &request("add", 1), checks)?;
    all_done(&mut sim, checks)?;
    sim.send(HOLDER, ACTOR, format!("bulk 100 {PAIRS}").as_bytes(), checks)?;
    let on_the_holder = |step: &Step| node_of(step).is_none_or(|node| node == HOLDER);
    sim.drive(checks, on_the_holder, |world| {
        world.job_waiting(HOLDER, JobKind::Checkpoint).is_some()
    })?;
    sim.apply(Step::FillDisk(HOLDER, Some(0)), checks)?;
    all_done(&mut sim, checks)?;
    sim.pass(LEASES_A_DISK_STAYS_FULL * sim.lease_ms() + 2, &NODES, checks)?;
    sim.apply(Step::FillDisk(HOLDER, None), checks)?;
    checks.freed = true;
    for _ in 0..READS {
        sim.send(HOLDER, ACTOR, b"read", checks)?;
        all_done(&mut sim, checks)?;
        if checks.read.is_some() {
            break;
        }
    }
    Ok(sim)
}

fn judged(sim: &Sim<Sample>, checks: &Watch) -> Result<(), String> {
    if sim.sustained().refused_writes == 0 {
        return Err("no write met the full disk: nothing tested".to_owned());
    }
    let Some(read) = &checks.read else {
        return Err(format!(
            "the disk has room again and {ACTOR} can't be restored on it: {:?}",
            checks.told
        ));
    };
    if !checks.restored_after {
        return Err("the holder never restored the actor once its disk had room: nothing tested".to_owned());
    }
    match checks.answered.iter().find(|id| !read.contains(id)) {
        Some(id) => Err(format!("write {id} was answered, and a read holds {read:?}")),
        None => Ok(()),
    }
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    match scripted(seed, &mut checks) {
        Ok(sim) => ending(&sim, None, judged(&sim, &checks)),
        Err(failure) => Ending::failed(failure.trace.clone(), failure.message),
    }
}
