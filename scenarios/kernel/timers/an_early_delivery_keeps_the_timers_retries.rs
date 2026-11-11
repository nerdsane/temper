//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A delivery that comes before its time puts its timer back as it found it. It takes nothing from it: every retry its
//! arming was given is still there, so a timer that was delivered early and then fails for a passing reason still
//! gets all of them before the host gives up on it, and fires once what stopped it is gone.
use crate::Ending;
use crate::kernel_commit_core::books::{self, Script, action, arm, from, move_of, script_then_faults, timer};
use crate::kernel_commit_core::orders::{LogRule, LogView};
use std::collections::BTreeMap;
use temper_ir::kinds::App;
use temper_ir::limits::{TIMER_DELIVERY_RETRIES, WAKE_SCAN_EVERY};
use temper_kernel::commit::{CommitCause, KernelCause, MachineFrom, MoveTable, Serving};
use temper_sim::{Event, Failure, Options, Step};
use temper_step::TransitionTable;

const ACCOUNT: &str = "early";
const SOON_MS: i128 = 2_000;
const LATE_MS: i128 = 40_000;
/// Past the year 9999, where the host refuses to set a timer, so the move that arms this fails in its commit.
const PAST_ANY_DEADLINE_MS: i128 = 253_402_300_800_000;
/// How many of the elected scanner's periods the host may go on with its retries for, at a worst backoff of two minutes.
/// The wait looks once a period (`WAKE_SCAN_EVERY`, which a run's nodes scan by): the host's backoff paces the retries
/// themselves, inside it.
const MOST_MINUTES: u64 = 60;
const LOOK_EVERY_MS: u64 = 1_000;
const WAIT_FOR_THE_EARLY_ONE_MS: u64 = 30_000;
/// What the harness says once it has made a delivery of its own choosing.
const A_CHOSEN_DELIVERY: &str = "a host delivered a timer of its own choosing";

fn app() -> App {
    let mut app = books::app();
    let none = BTreeMap::new;
    app.actions.extend([
        action("Doom", "Account", from(&["Active"]), vec![], vec![arm("doom", none())]),
        action(
            "Fall",
            "Account",
            from(&["Active"]),
            vec![],
            vec![arm("beyond", none())],
        ),
        action("Passed", "Account", from(&["Active"]), vec![], vec![]),
        action("Soon", "Account", from(&["Active"]), vec![], vec![arm("soon", none())]),
        action("Soonest", "Account", from(&["Active"]), vec![], vec![]),
    ]);
    // Under a real default deny these moves need their permits. Who may move is not what this scenario asks.
    app.policy = books::everyone_moves(&app.actions);
    app.timers.extend([
        timer("doom", "Account", LATE_MS, "Fall"),
        timer("beyond", "Account", PAST_ANY_DEADLINE_MS, "Passed"),
        timer("soon", "Account", SOON_MS, "Soonest"),
    ]);
    app
}

#[derive(Debug)]
struct EarlyApp;
impl MoveTable for EarlyApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: books::BUNDLE.to_owned(),
            control_position: books::CONTROL_POSITION,
        }
    }
}

type Early = MachineFrom<EarlyApp>;

/// How many runs of its timer began, for what they spent.
#[derive(Debug, Default)]
struct Runs {
    of_doom: u64,
}

impl LogRule for Runs {
    fn view(&mut self, _: &LogView) -> Result<(), String> {
        Ok(())
    }
    fn heard(&mut self, event: &Event) {
        if let Event::TimerStarted { actor, timer, .. } = event
            && actor == ACCOUNT
            && timer == "doom"
        {
            self.of_doom += 1;
        }
    }
}

type Run = Script<Early, Runs>;

fn moved(run: &mut Run, action: &str, key: &str) -> Result<u64, Failure> {
    run.moved(1, &move_of(action, ACCOUNT, key, vec![]))
}

fn script(run: &mut Run) -> Result<(), Failure> {
    moved(run, "Open", "open")?;
    let armed = moved(run, "Doom", "doom")?;
    moved(run, "Soon", "soon")?;
    // The run of the timer due first delivers the one that is not, which may do nothing yet.
    run.sim.apply(
        Step::DeliverTimer {
            actor: ACCOUNT.to_owned(),
            timer: "doom".to_owned(),
            again: false,
        },
        &mut run.eyes,
    )?;
    let mut waited = 0;
    while !run.sim.reached(A_CHOSEN_DELIVERY) {
        run.pass(LOOK_EVERY_MS)?;
        waited += LOOK_EVERY_MS;
        if waited > WAIT_FOR_THE_EARLY_ONE_MS {
            return run.fail("a timer delivered early never ran: nothing tested");
        }
    }
    let log = run.log_on(1, ACCOUNT)?;
    if log.iter().any(|commit| commit.caused_by() == Some(armed)) {
        return run.fail("a timer delivered before its time left a commit");
    }
    let is_give_up = |commit: &temper_kernel::commit::CommitRecord| {
        commit.cause == CommitCause::Kernel(KernelCause::GiveUp { arming: armed })
    };
    for _ in 0..MOST_MINUTES {
        if run.log_on(1, ACCOUNT)?.iter().any(is_give_up) {
            break;
        }
        run.pass(WAKE_SCAN_EVERY.value().0)?;
    }
    if !run.log_on(1, ACCOUNT)?.iter().any(is_give_up) {
        return run.fail(format!(
            "a timer that fails for good, after {} runs, was not given up in {MOST_MINUTES} minutes",
            run.eyes.rule.of_doom
        ));
    }
    let retries = TIMER_DELIVERY_RETRIES.value().0;
    // Its first run past its time and each retry.
    if run.eyes.rule.of_doom < retries + 1 {
        return run.fail(format!(
            "a timer delivered early was given up after {} runs in all, with {retries} retries owed",
            run.eyes.rule.of_doom
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    script_then_faults::<Early, _>(seed, options, Runs::default(), script)
}
