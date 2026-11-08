//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a write it cannot make ends as a typed refused, failed or unknown outcome, never as a lost confirmed move"
//!
//! Every disk fills, so nowhere can a write land. A write must end typed: a runtime that releases its
//! reply fails here (L2-016's planted defect), and so does one that never answers. A read, if answered,
//! still shows what was answered before. Room comes back, and with nothing repaired the store must take
//! writes again, so a full disk has poisoned nothing. At the end every node dies, and a restore must
//! hold every answered write, and the refused one only if its caller heard it may have run.
use super::kit::{ATTEMPTS, is_up, run_until, send_from, start};
use crate::Ending;
use crate::sample::{Sample, ids, request, request_id};
use crate::workload::ending;
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, FaultKind, Options, Scenario, Sim, Step, World};

const ACTOR: &str = "full-disk";
const NODES: [u64; 3] = [1, 2, 3];
const BEFORE: u64 = 1;
const WHILE_FULL: u64 = 2;
const READ_WHILE_FULL: u64 = 3;
const AFTER: u64 = 4;
const READ_AT_THE_END: u64 = 5;

#[derive(Default)]
struct Watch {
    disks_full: bool,
    answered: BTreeSet<u64>,
    ended: BTreeSet<u64>,
    in_doubt: BTreeSet<u64>,
    /// What the node that restored the actor last held.
    held_after_restore: Option<Vec<u64>>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, reply, .. } if actor == ACTOR => {
                let Some(id) = request_id(body) else {
                    return Ok(());
                };
                if self.disks_full && body.starts_with(b"add") {
                    return Err(format!(
                        "write {id} was answered with every disk full, so it never landed"
                    ));
                }
                if body.starts_with(b"read") {
                    let shown = String::from_utf8_lossy(reply).into_owned();
                    if self.answered.contains(&BEFORE) && !shown.split(' ').any(|id| id == BEFORE.to_string()) {
                        return Err(format!("a read shows {shown:?}, without a write answered before"));
                    }
                }
                self.answered.insert(id);
                self.ended.insert(id);
            }
            Event::NotAnswered {
                actor,
                body,
                may_have_run,
                ..
            } if actor == ACTOR => {
                let id = request_id(body);
                self.ended.extend(id);
                if *may_have_run {
                    self.in_doubt.extend(id);
                }
            }
            Event::Restored { node, actor, .. } if actor == ACTOR => {
                let view = world.nodes().into_iter().find(|n| n.id() == *node);
                if let Some(rows) = view.map(|view| view.rows(actor, b"row/")).transpose()?.flatten() {
                    self.held_after_restore = Some(ids(&rows));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn ask(sim: &mut Sim<Sample>, kind: &str, id: u64, checks: &mut Watch) -> Result<(), Failure> {
    checks.ended.remove(&id);
    if send_from(sim, 1, ACTOR, &request(kind, id), checks)? {
        run_until(sim, checks, |checks, _: &World<'_>| checks.ended.contains(&id))?;
    }
    Ok(())
}

fn script(sim: &mut Sim<Sample>, checks: &mut Watch) -> Result<Result<(), String>, Failure> {
    for _ in 0..ATTEMPTS {
        ask(sim, "add", BEFORE, checks)?;
        if checks.answered.contains(&BEFORE) {
            break;
        }
    }
    if !checks.answered.contains(&BEFORE) {
        return Ok(Err("the first write was never answered: nothing tested".to_owned()));
    }
    for node in NODES {
        sim.fill_disk(node, checks)?;
    }
    checks.disks_full = true;
    ask(sim, "add", WHILE_FULL, checks)?;
    if !checks.ended.contains(&WHILE_FULL) {
        return Ok(Err("a write with every disk full never ended, in any type".to_owned()));
    }
    ask(sim, "read", READ_WHILE_FULL, checks)?;
    checks.disks_full = false;
    for node in NODES {
        sim.free_disk(node, checks)?;
    }
    for _ in 0..ATTEMPTS {
        ask(sim, "add", AFTER, checks)?;
        if checks.answered.contains(&AFTER) {
            break;
        }
    }
    if !checks.answered.contains(&AFTER) {
        return Ok(Err(
            "room came back and the store never took a write again: it is poisoned".to_owned(),
        ));
    }
    for node in NODES {
        if is_up(&sim.world(), node) {
            sim.apply(Step::Crash(node), checks)?;
        }
    }
    checks.held_after_restore = None;
    ask(sim, "read", READ_AT_THE_END, checks)?;
    let Some(held) = checks.held_after_restore.clone() else {
        return Ok(Err("no restore came after every node died: nothing tested".to_owned()));
    };
    if !held.contains(&BEFORE) || !held.contains(&AFTER) {
        return Ok(Err(format!(
            "answered writes are missing from a restore that holds {held:?}"
        )));
    }
    if held.contains(&WHILE_FULL) && !checks.in_doubt.contains(&WHILE_FULL) {
        return Ok(Err("a write its caller heard never ran is in a restore".to_owned()));
    }
    if sim.world().fired(FaultKind::FullDisk) == 0 {
        return Ok(Err("no write met a full disk: nothing tested".to_owned()));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![FaultKind::StoreReplyLost],
        steps: 8_000,
        ..Options::default()
    };
    let mut checks = Watch::default();
    let mut sim = start::<Sample>(seed, options);
    let (failure, fact) = match script(&mut sim, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    ending(&sim, failure, fact)
}
