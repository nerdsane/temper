//! covers = ["S-WORK-02"]
//! route = "dst"
//!
//! A fire consumes its arming before anything its own move arms, which may be the same timer again. So a timer whose
//! fire arms it keeps firing, each arming once and each under a key of its own, and each commit names the next due
//! time of the arming it left. Read by the next move's fold as well: a log whose fold spends the new arming in
//! place of the old has nothing left to fire. A move that cancels it stops it, and nothing fires after.
//!
//! On every view of every log, under the seed's faults, each fire of this timer names the arming the last commit of
//! it left, and every commit names the next due time its rows leave.
use super::books::{self, Eyes, Script, action, arm, binary, cancel, from, name, own, set, timer};
use super::orders::{LogRule, LogView};
use crate::Ending;
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Name, Time, Value};
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, MachineFrom, MoveRequest, MoveTable, Serving};
use temper_sim::{Failure, Options, Request, Schedule, Sim};
use temper_step::{Planned, TransitionTable};

const ACCOUNTS: [&str; 2] = ["k0", "k1"];
const ACCOUNT: &str = "keeps";
/// How long after the move that arms it each tick comes due.
const TICK_MS: i128 = 2_000;
/// How long a script lets it tick.
const TICKING_MS: u64 = 60_000;
/// The fewest ticks that long leaves, at a tick every two seconds with up to a lease of takeover in the way.
const FEWEST_TICKS: usize = 4;
/// Long past when one more tick would have fired.
const STILL_MS: u64 = 8_000;

/// The books' app, with a timer that arms itself.
fn app() -> App {
    let mut app = books::app();
    let plus_one = binary(BinaryOp::Add, own("Account", "balance"), Expr::Literal(books::int(1)));
    let ticking = |called: &str, effects, follow_ons| action(called, "Account", from(&["Active"]), effects, follow_ons);
    app.actions.extend([
        ticking("Start", vec![], vec![arm("tick", BTreeMap::new())]),
        ticking("Stop", vec![], vec![cancel("tick")]),
        ticking(
            "Tick",
            vec![set("balance", plus_one)],
            vec![arm("tick", BTreeMap::new())],
        ),
    ]);
    // Under a real default deny these moves need their permits. Who may move is not what this scenario asks.
    app.policy = books::everyone_moves(&app.actions);
    app.timers.push(timer("tick", "Account", TICK_MS, "Tick"));
    app
}

#[derive(Debug)]
struct TickingApp;
impl MoveTable for TickingApp {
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

type Ticking = MachineFrom<TickingApp>;

fn is_fire(commit: &CommitRecord) -> bool {
    commit.cause == CommitCause::Move(Cause::TimerFire)
}

#[derive(Debug, Default)]
struct EachArmingFires {
    next_key: u64,
}

impl EachArmingFires {
    /// One log's rows, on their own terms: who armed the tick last, and when it is next due.
    fn hold(commits: &[CommitRecord]) -> Result<(), String> {
        let mut armed: BTreeMap<Name, (u64, Time)> = BTreeMap::new();
        let mut keys = BTreeSet::new();
        for commit in commits {
            if is_fire(commit) {
                let Some(fired) = &commit.fired else {
                    return Err(format!("the fire at {} spent nothing", commit.position));
                };
                let Some((armed_at, _)) = armed.remove(fired) else {
                    return Err(format!(
                        "the fire at {} spent {fired:?}, which nothing left armed",
                        commit.position
                    ));
                };
                if commit.caused_by() != Some(armed_at) {
                    return Err(format!(
                        "the fire at {} names the arming at {:?}, and the last one was at {armed_at}",
                        commit.position,
                        commit.caused_by()
                    ));
                }
                if !matches!(&commit.key, CommitKey::Kernel(_)) || !keys.insert(commit.key.clone()) {
                    return Err(format!(
                        "the fire at {} keeps the key {:?}",
                        commit.position, commit.key
                    ));
                }
            }
            for one in &commit.follow_ons {
                match one {
                    Planned::ArmTimer {
                        timer,
                        at: Value::Time(due),
                        ..
                    } => {
                        armed.insert(timer.clone(), (commit.position, due.clone()));
                    }
                    Planned::CancelTimer { timer } => {
                        armed.remove(timer);
                    }
                    _ => {}
                }
            }
            let soonest = armed.values().map(|(_, due)| due).min();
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

impl LogRule for EachArmingFires {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        Self::hold(&view.commits).map_err(|why| format!("{} on node {}: {why}", view.actor, view.node))
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let action = ["Open", "Start", "Start", "Stop", "Note"][rng.choose(5)];
        Some(books::request_of(&books::move_of(action, account, &key, vec![])))
    }
}

type Run = Script<Ticking, EachArmingFires>;

fn asked(run: &mut Run, action: &str) -> MoveRequest {
    run.eyes.rule.next_key += 1;
    let key = format!("script-{}", run.eyes.rule.next_key);
    books::move_of(action, ACCOUNT, &key, vec![])
}

fn ticks(log: &[CommitRecord]) -> usize {
    log.iter().filter(|commit| commit.action == name("Tick")).count()
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let open = asked(run, "Open");
    run.moved(1, &open)?;
    let start = asked(run, "Start");
    run.moved(1, &start)?;
    run.pass(TICKING_MS)?;
    let log = run.log_on(1, ACCOUNT)?;
    if ticks(&log) < FEWEST_TICKS {
        return run.fail(format!(
            "a timer whose fire arms it, armed {TICKING_MS} ms ago and due every {TICK_MS} ms, has fired {} times",
            ticks(&log)
        ));
    }
    let stop = asked(run, "Stop");
    run.moved(1, &stop)?;
    let stopped_at = ticks(&run.log_on(1, ACCOUNT)?);
    run.pass(STILL_MS)?;
    let after = ticks(&run.log_on(1, ACCOUNT)?);
    if after != stopped_at {
        return run.fail(format!(
            "a timer was cancelled at {stopped_at} fires, and has fired {after} times"
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut eyes = Eyes::with(EachArmingFires::default());
    let options: Options = books::under_faults();
    let sim = match Sim::<Ticking>::start(seed, options, &mut eyes) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let mut run = Script { sim, eyes, seed };
    let went = script(&mut run).and_then(|()| run.sim.run(&mut run.eyes));
    match went {
        Ok(()) => Ending::passed(run.sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
