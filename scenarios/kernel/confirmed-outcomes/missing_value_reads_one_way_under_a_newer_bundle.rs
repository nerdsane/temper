//! covers = ["S-COMMIT-05"]
//! route = "dst"
//!
//! A stored record reaches a new version only through its checked default. The second bundle gives an order a
//! `priority` with a declared initial value, which no record stored under the first holds. A value missing that
//! way was once read three ways (L2-089), and here it reads one: a read finds the declared value, a guard
//! compares against it, an effect copies it, and an order made under the second bundle has the same. It reads so
//! on each new holder the second bundle reaches, and the stored rows have not been rewritten to say it.
use super::shipping::{PRIORITY, both_bundles, name_of};
use super::truth::{Caller, Run, number_of, read, scripted, write};
use crate::Ending;
use temper_sim::{Failure, Options, Step};

const STORED: &str = "stored";
const MADE_LATER: &str = "made-later";
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

fn priority_reads(run: &mut Run<Caller>, node: u64, order: &str) -> Result<(), Failure> {
    let (fields, _) = run.found(node, order, &read(order))?;
    if number_of(&fields, "priority") == Some(PRIORITY) {
        Ok(())
    } else {
        run.fail(format!(
            "on node {node} the priority of {order} reads as {:?}, and its declared initial value is {PRIORITY}",
            fields.get(&name_of("priority"))
        ))
    }
}

fn script(run: &mut Run<Caller>) -> Result<(), Failure> {
    let opened = run.committed(1, STORED, &write("Open", STORED, 1))?;
    let stored = run.log_on(1, STORED)?;
    run.deploys_the_second_bundle(1)?;

    run.sim.apply(Step::Crash(1), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[2, 3])?;
    priority_reads(run, 2, STORED)?;
    if run.log_on(2, STORED)? != stored {
        return run.fail("a read under the second bundle rewrote what the first bundle's move stored");
    }

    run.sim.apply(Step::Crash(2), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[3])?;
    priority_reads(run, 3, STORED)?;
    if run.log_on(3, STORED)? != stored {
        return run.fail("a read on another holder rewrote what the first bundle's move stored");
    }

    run.committed(3, STORED, &write("UsePriority", STORED, 2))?;
    let (fields, reflects) = run.found(3, STORED, &read(STORED))?;
    if number_of(&fields, "copied") != Some(PRIORITY) || reflects.position != Some(opened.position + 1) {
        return run.fail(format!(
            "a move's guard and effect read the priority of a stored record, and it copied {:?} at {reflects:?}",
            fields.get(&name_of("copied"))
        ));
    }

    run.committed(3, MADE_LATER, &write("Open", MADE_LATER, 3))?;
    priority_reads(run, 3, MADE_LATER)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        bundle: Some(both_bundles()),
        faults: vec![],
        ..Options::default()
    };
    scripted(seed, options, Caller::default(), script)
}
