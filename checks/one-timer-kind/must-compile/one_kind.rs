//! `checks/49-one-timer-kind` (S-WORK-01): the IR's one timer and the step's one plan of arming, with no wildcard,
//! so that another form of either stops this build.
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::values::{Name, Value};
use temper_step::Planned;

/// A timer is a declared name on a record type, when, and the action its fire runs: no more.
pub fn of_a_timer(timer: Timer) -> (Name, Name, Name) {
    let Timer {
        name,
        record,
        when,
        fires,
    } = timer;
    match when {
        TimerWhen::Wait { after } => drop(after),
        TimerWhen::Cron { schedule, zone } => drop((schedule, zone)),
    }
    (name, record, fires)
}

/// What the step plans for a timer: its declared name, its absolute time and what its fire takes.
pub fn of_a_plan(planned: Planned<Value>) -> Option<Name> {
    match planned {
        Planned::ArmTimer { timer, at, input } => {
            drop((at, input));
            Some(timer)
        }
        Planned::CancelTimer { timer } => Some(timer),
        _ => None,
    }
}
