//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! Every answer names the actor and the log position it reflects, each actor having positions of its own: a
//! receipt the position its move filled, a refusal and a read the last position they were decided on, and an
//! answer about an actor with no commit no position at all. A child's answer names its group's actor. Absent is
//! said only of what the log does not hold. The run then goes on under the seed's faults, under the same rules.
use super::shipping::name_of;
use super::truth::{Run, Truth, note, read, read_of, said_of_read, script_then_faults, write};
use crate::Ending;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::{ReadOutcome, Receipt, Reflects, WriteOutcome};
use temper_sim::Failure;

const ONE: &str = "one";
const OTHER: &str = "other";
const NEVER: &str = "never";

fn reflecting(actor: &str, position: Option<u64>) -> Reflects {
    Reflects {
        actor: actor.to_owned(),
        position,
    }
}

fn receipt(run: &mut Run<Truth>, actor: &str, position: u64, body: &[u8]) -> Result<(), Failure> {
    let got = run.committed(1, actor, body)?;
    let wanted = Receipt {
        actor: actor.to_owned(),
        position,
    };
    if got == wanted {
        Ok(())
    } else {
        run.fail(format!("a receipt said {got:?}, and the log filled {wanted:?}"))
    }
}

fn refused(run: &mut Run<Truth>, why: &RefusedFor, on: &Reflects, body: &[u8]) -> Result<(), Failure> {
    let outcome = run.write(1, &on.actor, body)?;
    match &outcome {
        Some(WriteOutcome::Refused { reason, reflects }) if reason == why && reflects == on => Ok(()),
        _ => run.fail(format!("a move refused for {why:?} on {on:?} was told {outcome:?}")),
    }
}

fn found(run: &mut Run<Truth>, on: &Reflects, body: &[u8]) -> Result<(), Failure> {
    let (_, reflects) = run.found(1, &on.actor, body)?;
    if reflects == *on {
        Ok(())
    } else {
        run.fail(format!("a read reflected {reflects:?}, and the log is at {on:?}"))
    }
}

fn absent(run: &mut Run<Truth>, on: &Reflects, body: &[u8]) -> Result<(), Failure> {
    let outcome = run.read(1, &on.actor, body)?;
    match &outcome {
        Some(ReadOutcome::Absent { reflects }) if reflects == on => Ok(()),
        _ => run.fail(format!(
            "a read of what {on:?} does not hold was told {}",
            said_of_read(&outcome)
        )),
    }
}

fn script(run: &mut Run<Truth>) -> Result<(), Failure> {
    absent(run, &reflecting(NEVER, None), &read(NEVER))?;
    refused(
        run,
        &RefusedFor::NoSuchRecord,
        &reflecting(NEVER, None),
        &write("Close", NEVER, 1),
    )?;

    receipt(run, ONE, 0, &write("Open", ONE, 2))?;
    receipt(run, ONE, 1, &note(ONE, 3, "a note"))?;
    refused(
        run,
        &RefusedFor::RecordExists,
        &reflecting(ONE, Some(1)),
        &write("Open", ONE, 4),
    )?;
    found(run, &reflecting(ONE, Some(1)), &read(ONE))?;

    receipt(run, OTHER, 0, &write("Open", OTHER, 5))?;
    found(run, &reflecting(OTHER, Some(0)), &read(OTHER))?;
    found(run, &reflecting(ONE, Some(1)), &read(ONE))?;

    receipt(run, ONE, 2, &write("Ship", ONE, 6))?;
    let log = run.log_on(1, ONE)?;
    let of_a_label = log.iter().flat_map(|commit| &commit.written);
    let label = of_a_label
        .into_iter()
        .find(|written| written.record == name_of("Label"));
    let Some(label) = label else {
        return run.fail("Ship spawned a label, and no commit of the log holds it");
    };
    found(run, &reflecting(ONE, Some(2)), &read_of("Label", label.id.as_str()))?;
    absent(
        run,
        &reflecting(ONE, Some(2)),
        &read_of("Label", "a label no move made"),
    )
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, script)
}
