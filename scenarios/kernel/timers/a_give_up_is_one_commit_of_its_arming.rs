//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A timer the host gave up on ends in one `GiveUp` commit of its own arming: it says which timer and which commit
//! armed it, under a key no other give-up shares, as two timers armed by one move show, and it writes nothing. Its
//! commit holds the give-up, so the host's own record of it goes with that transaction, and a repeat of the delivery
//! finds the arming spent and commits nothing. The log's next due time moves off it.
//!
//! On every view of every log, under the seed's faults, each give-up keeps to that, against what the rows before it
//! armed.
use crate::Ending;
use crate::kernel_commit_core::books::{
    self, Script, action, arm, from, move_of, name, request_of, script_then_faults, timer,
};
use crate::kernel_commit_core::orders::{LogRule, LogView};
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::kinds::App;
use temper_ir::limits::WAKE_SCAN_EVERY;
use temper_ir::values::{Name, Time, Value};
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, KernelCause, MachineFrom, MoveTable, Serving};
use temper_sim::{Failure, FaultKind, Options, Request, Schedule, Step};
use temper_step::{Planned, TransitionTable};

const ACCOUNT: &str = "doomed";
const ACCOUNTS: [&str; 2] = ["g0", "g1"];
/// From any time a run reaches, past the year 9999, where the host refuses to set a timer: so a move that arms this
/// fails in its commit, each time, and its delivery spends its retries.
const PAST_ANY_DEADLINE_MS: i128 = 253_402_300_800_000;
const DUE_IN_MS: i128 = 2_000;
/// How many of the elected scanner's periods the host may go on with its retries for, at a worst backoff of two minutes.
/// The wait looks once a period (`WAKE_SCAN_EVERY`, which a run's nodes scan by): the host's backoff paces the retries
/// themselves, inside it.
const MOST_MINUTES: u64 = 60;
/// The host's own record of a give-up, which names the timer until the actor's commit holds it.
const GAVE_UP: &[u8] = b"gave-up/";

fn app() -> App {
    let mut app = books::app();
    let none = BTreeMap::new;
    app.actions.extend([
        action(
            "Doom",
            "Account",
            from(&["Active"]),
            vec![],
            vec![arm("doom", none()), arm("doom_too", none())],
        ),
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
        timer("doom", "Account", DUE_IN_MS, "Fall"),
        timer("doom_too", "Account", DUE_IN_MS, "Fall"),
        timer("beyond", "Account", PAST_ANY_DEADLINE_MS, "Passed"),
        timer("soon", "Account", DUE_IN_MS, "Soonest"),
    ]);
    app
}

#[derive(Debug)]
struct DoomedApp;
impl MoveTable for DoomedApp {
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

type Doomed = MachineFrom<DoomedApp>;

fn is_give_up(commit: &CommitRecord) -> bool {
    matches!(commit.cause, CommitCause::Kernel(KernelCause::GiveUp { .. }))
}

#[derive(Debug, Default)]
struct OneCommitOfItsArming {
    next_key: u64,
}

impl OneCommitOfItsArming {
    fn hold(commits: &[CommitRecord]) -> Result<(), String> {
        let mut armed: BTreeMap<Name, (u64, Time, Vec<u8>)> = BTreeMap::new();
        let mut keys = BTreeSet::new();
        for commit in commits {
            if let Some(fired) = &commit.fired {
                let Some((armed_at, _, trace)) = armed.remove(fired) else {
                    if is_give_up(commit) {
                        return Err(format!(
                            "the give-up at {} spent {fired:?}, which nothing left armed",
                            commit.position
                        ));
                    }
                    continue;
                };
                if is_give_up(commit) {
                    if commit.cause != CommitCause::Kernel(KernelCause::GiveUp { arming: armed_at })
                        || commit.caused_by() != Some(armed_at)
                    {
                        return Err(format!(
                            "the give-up at {} of {fired:?} says {:?}, caused by {:?}, and the commit that armed it is at {armed_at}",
                            commit.position,
                            commit.cause,
                            commit.caused_by()
                        ));
                    }
                    if !commit.written.is_empty() || !commit.follow_ons.is_empty() || commit.refused.is_some() {
                        return Err(format!(
                            "the give-up at {} did more than give up: {commit:?}",
                            commit.position
                        ));
                    }
                    if commit.trace_context != trace {
                        return Err(format!("the give-up at {} lost its arming's trace", commit.position));
                    }
                    if !matches!(&commit.key, CommitKey::Kernel(_)) || !keys.insert(commit.key.clone()) {
                        return Err(format!(
                            "the give-up at {} keeps the key {:?}, which is no key of its own",
                            commit.position, commit.key
                        ));
                    }
                }
            } else if is_give_up(commit) {
                return Err(format!("the give-up at {} spent nothing", commit.position));
            }
            for one in &commit.follow_ons {
                match one {
                    Planned::ArmTimer {
                        timer,
                        at: Value::Time(due),
                        ..
                    } => {
                        armed.insert(
                            timer.clone(),
                            (commit.position, due.clone(), commit.trace_context.clone()),
                        );
                    }
                    Planned::CancelTimer { timer } => {
                        armed.remove(timer);
                    }
                    _ => {}
                }
            }
            let soonest = armed.values().map(|(_, due, _)| due).min();
            if commit.next_due.as_ref() != soonest {
                return Err(format!(
                    "the commit at {} names {:?} next due, and its log's rows leave {soonest:?}",
                    commit.position, commit.next_due
                ));
            }
        }
        Ok(())
    }
}

impl LogRule for OneCommitOfItsArming {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        Self::hold(&view.commits).map_err(|why| format!("{} on node {}: {why}", view.actor, view.node))
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let action = ["Open", "Doom", "Note"][rng.choose(3)];
        Some(request_of(&move_of(action, account, &key, vec![])))
    }
}

type Run = Script<Doomed, OneCommitOfItsArming>;

fn give_ups(log: &[CommitRecord]) -> Vec<&CommitRecord> {
    log.iter().filter(|commit| is_give_up(commit)).collect()
}

fn moved(run: &mut Run, action: &str) -> Result<u64, Failure> {
    run.eyes.rule.next_key += 1;
    let key = format!("script-{}", run.eyes.rule.next_key);
    run.moved(1, &move_of(action, ACCOUNT, &key, vec![]))
}

/// What the host keeps of a give-up on this node, by the timers it names.
fn hosts_record(run: &Run) -> Result<Vec<String>, Failure> {
    let world = run.sim.world();
    let nodes = world.nodes();
    let found = nodes
        .iter()
        .find(|view| view.id() == 1)
        .map(|view| view.rows(ACCOUNT, GAVE_UP));
    match found {
        Some(Ok(Some(rows))) => Ok(rows
            .iter()
            .map(|(key, _)| String::from_utf8_lossy(key).into_owned())
            .collect()),
        other => run.fail(format!("node 1 has no rows of {ACCOUNT} to read: {other:?}")),
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    moved(run, "Open")?;
    let armed = moved(run, "Doom")?;
    for _ in 0..MOST_MINUTES {
        if give_ups(&run.log_on(1, ACCOUNT)?).len() >= 2 {
            break;
        }
        run.pass(WAKE_SCAN_EVERY.value().0)?;
    }
    let log = run.log_on(1, ACCOUNT)?;
    let of_it = give_ups(&log);
    if of_it.len() != 2 {
        return run.fail(format!(
            "two timers armed at {armed} failed for good, and their log holds {} give-ups",
            of_it.len()
        ));
    }
    let timers: BTreeSet<_> = of_it.iter().filter_map(|commit| commit.fired.clone()).collect();
    if timers != BTreeSet::from([name("doom"), name("doom_too")]) {
        return run.fail(format!("two timers gave up, and their commits say {timers:?}"));
    }
    let held = hosts_record(run)?;
    if !held.is_empty() {
        return run.fail(format!(
            "the actor's commits hold the give-ups, and the host still keeps {held:?}"
        ));
    }
    // The host delivers what its last run of it was once more, as it may. Nothing commits.
    moved(run, "Soon")?;
    run.sim.apply(
        Step::DeliverTimer {
            actor: ACCOUNT.to_owned(),
            timer: "doom".to_owned(),
            again: true,
        },
        &mut run.eyes,
    )?;
    run.pass(WAKE_SCAN_EVERY.value().0)?;
    let log = run.log_on(1, ACCOUNT)?;
    let after = give_ups(&log).len();
    if after != 2 {
        return run.fail(format!("a give-up delivered again took its log to {after} give-ups"));
    }
    if !run.sim.reached("a host delivered a timer of its own choosing") {
        return run.fail("the host delivered nothing of its own choosing: nothing tested");
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let on = Options::default().faults.into_iter();
    let options = Options {
        faults: on.filter(|kind| *kind != FaultKind::DiskFull).collect(),
        steps: books::STEPS_UNDER_FAULTS,
        ..Options::default()
    };
    script_then_faults::<Doomed, _>(seed, options, OneCommitOfItsArming::default(), script)
}
