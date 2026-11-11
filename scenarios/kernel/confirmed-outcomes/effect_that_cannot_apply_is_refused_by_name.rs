//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A move whose step cannot apply one of its declared effects is refused with a reason naming that effect, and
//! nothing of it lands: not its other effects, and no success with the write left out (L2-091). Each kind of effect a
//! move can declare stops the same way, on a divisor or a pause of zero: `Tally` sets a field, `SpawnScaled` spawns a
//! label, `ArmScaled` gives a timer an argument, and `Postpone` gives one a wait, which a pause of one also puts past
//! what the seam can hold. The same moves with what they can use apply whole. The next holder reads the record as it
//! was and restores no refused move, and the run goes on on that record under the seed's faults, where no log ever
//! holds one and a workload makes `Tally` and `SpawnScaled`'s moves again.
use super::shipping::{TOTAL, name_of};
use super::truth::{
    PAST_ANY_LEASE_MS, PAUSE_THAT_FITS_MS, Run, Truth, arm_scaled, number_of, postpone, read, read_of,
    script_then_faults, spawn_scaled, tally, write,
};
use crate::Ending;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::WriteOutcome;
use temper_sim::{Failure, Step};

const ORDER: &str = "tally";
const DIVISOR: i128 = 2;

/// This move is refused, naming this effect, at the position the log has reached.
fn refused_naming(run: &mut Run<Truth>, effect: &str, at: u64, body: &[u8]) -> Result<(), Failure> {
    match run.write(1, ORDER, body)? {
        Some(WriteOutcome::Refused {
            reason: RefusedFor::EffectCannotApply { effect: named },
            reflects,
        }) if named == name_of(effect) && reflects.position == Some(at) => Ok(()),
        other => run.fail(format!(
            "a move whose effect on {effect} cannot apply was told {other:?}"
        )),
    }
}

/// The record holds what the moves that applied left, as this node reads it, and what position that is.
fn holds(run: &mut Run<Truth>, node: u64, last: i128) -> Result<Option<u64>, Failure> {
    let (fields, reflects) = run.found(node, ORDER, &read(ORDER))?;
    let held = (
        number_of(&fields, "last"),
        number_of(&fields, "count"),
        number_of(&fields, "ratio"),
    );
    if held != (Some(last), Some(1), Some(TOTAL / DIVISOR)) {
        return run.fail(format!(
            "on node {node} after refused moves the record holds last, count and ratio {held:?} at {reflects:?}"
        ));
    }
    Ok(reflects.position)
}

fn script(run: &mut Run<Truth>) -> Result<(), Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, 1))?;
    let applied = run.committed(1, ORDER, &tally(ORDER, 2, DIVISOR))?;

    refused_naming(run, "ratio", applied.position, &tally(ORDER, 3, 0))?;
    refused_naming(run, "Label", applied.position, &spawn_scaled(ORDER, 4, 0))?;
    refused_naming(run, "soon", applied.position, &arm_scaled(ORDER, 5, 0))?;
    refused_naming(run, "far", applied.position, &postpone(ORDER, 6, 0))?;
    refused_naming(run, "far", applied.position, &postpone(ORDER, 7, 1))?;
    let at = holds(run, 1, 2)?;
    if at != Some(applied.position) {
        return run.fail(format!(
            "five moves were refused after position {}, and a read reflects {at:?}",
            applied.position
        ));
    }
    if run.log_on(1, ORDER)?.len() != 2 {
        return run.fail("five refused moves, and the log holds more than the two that applied");
    }

    let spawned = run.committed(1, ORDER, &spawn_scaled(ORDER, 8, DIVISOR))?;
    run.committed(1, ORDER, &arm_scaled(ORDER, 9, DIVISOR))?;
    let last = run.committed(1, ORDER, &postpone(ORDER, 10, PAUSE_THAT_FITS_MS))?;
    let log = run.log_on(1, ORDER)?;
    let written = log.iter().flat_map(|commit| &commit.written);
    let mut labels = written.filter(|one| one.record == name_of("Label"));
    let Some(label) = labels.next() else {
        return run.fail(format!("the spawn at {} left no label in its commit", spawned.position));
    };
    let (fields, _) = run.found(1, ORDER, &read_of("Label", label.id.as_str()))?;
    if number_of(&fields, "scale") != Some(TOTAL / DIVISOR) {
        return run.fail(format!(
            "a label spawned scaled reads {:?}",
            fields.get(&name_of("scale"))
        ));
    }

    run.sim.apply(Step::Crash(1), &mut run.checks)?;
    run.pass(PAST_ANY_LEASE_MS, &[2, 3])?;
    // The timers those moves armed may have fired by now, which adds to the log and changes neither.
    let at = holds(run, 2, 10)?;
    if at < Some(last.position) {
        return run.fail(format!(
            "the next holder reads the record at {at:?}, and its last receipt is at {}",
            last.position
        ));
    }
    // Those timers all come due within this, so that the seed's faults find none left to fire.
    run.pass(PAST_ANY_LEASE_MS, &[2, 3])?;
    // The faults phase moves the orders a workload moved before these scenarios went on from a script, as well as
    // the ones the script asked of.
    run.checks.draws_on_the_orders_too();
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, script)
}
