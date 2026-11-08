//! covers = ["S-COMMIT-05"]
//! route = "dst"
//!
//! Work a commit armed takes its principal, the person it acts for and its arguments as that commit stored them,
//! and a new cause linked to that commit, never anything from current fields. An agent acting for a person arms
//! a timer whose argument is the order's number at that moment. A person then moves the order on, so its fields
//! say otherwise, and the holder crashes before the timer is due. On the new holder the fire commits as the
//! agent, for the person, with the stored argument, under a cause of its own that names the commit that armed
//! it. `Expired` is guarded so that only a timer's fire can run it, so a cause copied from its parent is refused.
use super::truth::{Caller, Run, a_person, number_of, read, scripted, the_agent, until_it_fires, write, write_as};
use crate::Ending;
use super::shipping::name_of;
use temper_sim::{Failure, Options, Step};

const ORDER: &str = "armed";
const OPENED: i128 = 1;
const ARMED: i128 = 2;
const MOVED_ON: i128 = 3;
/// Past the longest lease a seed can draw, and so past the timer's due time.
const LEASE_PASSED_MS: u64 = 25_000;

fn script(run: &mut Run<Caller>) -> Result<(), Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, OPENED))?;
    let armed = run.committed(1, ORDER, &write("Arm", ORDER, ARMED))?;
    let moved_on = write_as(
        a_person(),
        "Note",
        ORDER,
        MOVED_ON,
        vec![("text", temper_ir::values::Value::Text("moved on".to_owned()))],
    );
    run.committed(1, ORDER, &moved_on)?;

    run.sim.apply(Step::Crash(1), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[2, 3])?;
    run.found(2, ORDER, &read(ORDER))?;

    let log = until_it_fires(run, 2, ORDER)?;
    let Some(fire) = log.iter().find(|commit| commit.action == name_of("Expired")) else {
        return run.fail("the log that holds a fire holds no fire");
    };
    if fire.refused.is_some() {
        return run.fail(format!(
            "the fire was refused, so it did not run under a cause of its own: {:?}",
            fire.refused
        ));
    }
    if fire.principal != the_agent() {
        return run.fail(format!(
            "the fire ran as {:?}, and the commit that armed it stored {:?}",
            fire.principal,
            the_agent()
        ));
    }
    if fire.caused_by() != Some(armed.position) {
        return run.fail(format!(
            "the fire's cause links to {:?}, and the commit that armed it is at {}",
            fire.caused_by(),
            armed.position
        ));
    }
    let (fields, reflects) = run.found(2, ORDER, &read(ORDER))?;
    if number_of(&fields, "mark") != Some(OPENED) || number_of(&fields, "last") != Some(MOVED_ON) {
        return run.fail(format!(
            "the fire stored the argument its commit held, {OPENED}, and the record holds mark {:?}, last {:?}, at {reflects:?}",
            number_of(&fields, "mark"),
            number_of(&fields, "last")
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    scripted(seed, options, Caller::default(), script)
}
