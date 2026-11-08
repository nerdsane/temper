//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! A move whose step cannot apply one of its declared effects is refused with a reason naming that effect, and
//! nothing of it lands: not its other effects, and no success with the write left out (L2-091). `Tally` adds to
//! `count` and then divides into `ratio`, and a divisor of zero stops the second. The same move with a divisor
//! it can use applies both. The run then goes on under the seed's faults, with no log ever holding the move.
use super::truth::{Run, Truth, number_of, read, script_then_faults, the_agent, write, write_as};
use crate::Ending;
use super::shipping::{TOTAL, name_of};
use temper_ir::values::{Int, Value};
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::WriteOutcome;
use temper_sim::Failure;

const ORDER: &str = "tally";
const DIVISOR: i128 = 2;

fn tally(value: i128, divisor: i128) -> Vec<u8> {
    let divisor = ("divisor", Value::Int(Int::from_i128(divisor)));
    write_as(the_agent(), "Tally", ORDER, value, vec![divisor])
}

fn script(run: &mut Run<Truth>) -> Result<(), Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, 1))?;
    let applied = run.committed(1, ORDER, &tally(2, DIVISOR))?;

    match run.write(1, ORDER, &tally(3, 0))? {
        Some(WriteOutcome::Refused {
            reason: RefusedFor::EffectCannotApply { effect },
            reflects,
        }) if effect == name_of("ratio") && reflects.position == Some(applied.position) => {}
        other => {
            return run.fail(format!("a move whose effect on ratio cannot apply was told {other:?}"));
        }
    }

    let (fields, reflects) = run.found(1, ORDER, &read(ORDER))?;
    let held = (
        number_of(&fields, "last"),
        number_of(&fields, "count"),
        number_of(&fields, "ratio"),
    );
    if held != (Some(2), Some(1), Some(TOTAL / DIVISOR)) || reflects.position != Some(applied.position) {
        return run.fail(format!(
            "after a refused move the record holds last, count and ratio {held:?} at {reflects:?}"
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, script)
}
