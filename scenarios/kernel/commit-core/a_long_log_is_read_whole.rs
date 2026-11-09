//! covers = ["S-LOG-01"]
//! route = "dst"
//!
//! A move is checked against its actor's whole log, however long it has grown, in the order of its positions: the
//! fold reads no page and stops at no number of rows, and a position's key sorts in the order of its position, past
//! ten rows, a hundred, and any number a run can reach. So a log long enough to go past any page still answers at
//! its next position, is decided on what its last move left, and a read says so. Its next holder inherits it whole.
//!
//! On every view of every log, under the seed's faults, each row's key has the one form that keeps that order, and
//! the balance each commit leaves is the one its rows' moves add up to.
use super::books::{Books, Script, int, move_of, name, number, script_then_faults, under_faults};
use super::orders::{LogRule, LogView};
use crate::Ending;
use temper_ir::values::OpaqueId;
use temper_kernel::commit::{CommitRecord, MoveRequest};
use temper_kernel::log::log_key;
use temper_kernel::outcome::ReadRequest;
use temper_sim::{Failure, Step};

const ACCOUNT: &str = "long";
/// Past any page a fold could take and past any two widths of a position.
const MOVES: i128 = 130;
/// The digits every position's key is written with, so that its keys sort as its positions do.
const KEY_WIDTH: usize = 20;
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

#[derive(Debug, Default)]
struct AddsUp {
    /// The longest log a view has held.
    longest: usize,
}

impl AddsUp {
    fn hold(commits: &[CommitRecord]) -> Result<(), String> {
        let mut balance = 0;
        for (commit, count) in commits.iter().zip(0_i128..) {
            let key = String::from_utf8_lossy(&log_key(commit.position)).into_owned();
            let digits = key.strip_prefix("commit/").map_or(0, |digits| digits.len());
            if digits != KEY_WIDTH {
                return Err(format!("position {} is kept under the key {key}", commit.position));
            }
            if commit.action == name("Deposit") {
                balance += 1;
                let held = commit.written.iter().find(|one| one.record == name("Account"));
                let left = held.and_then(|one| number(one.fields.get(&name("balance"))));
                if left != Some(balance) {
                    return Err(format!(
                        "the move at {} is deposit {count} of a log, and it left a balance of {left:?}, not {balance}",
                        commit.position
                    ));
                }
            }
        }
        Ok(())
    }
}

impl LogRule for AddsUp {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        self.longest = self.longest.max(view.commits.len());
        Self::hold(&view.commits).map_err(|why| format!("{} on node {}: {why}", view.actor, view.node))
    }
}

type Run = Script<Books, AddsUp>;

fn deposit(at: i128) -> MoveRequest {
    move_of("Deposit", ACCOUNT, &format!("deposit-{at}"), vec![("amount", int(1))])
}

fn read_it(run: &mut Run, node: u64) -> Result<(), Failure> {
    let read = ReadRequest {
        record: name("Account"),
        id: OpaqueId::new(ACCOUNT.to_owned()),
        principal: super::books::the_agent(),
    };
    let body = read.to_bytes().expect("a read of this app has a form");
    let told = run.ask(node, ACCOUNT, &body)?;
    let wanted = u64::try_from(MOVES).unwrap_or(u64::MAX);
    let ended = temper_kernel::outcome::CallEnded::Replied(&told);
    let heard = temper_kernel::outcome::read_outcome(ACCOUNT, ended);
    match heard {
        temper_kernel::outcome::ReadOutcome::Found { fields, reflects } => {
            let balance = number(fields.get(&name("balance")));
            if balance != Some(MOVES) || reflects.position != Some(wanted) {
                return run.fail(format!(
                    "{MOVES} deposits read as a balance of {balance:?} at {:?}",
                    reflects.position
                ));
            }
            Ok(())
        }
        other => run.fail(format!("a read of a long log answered {other:?}")),
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.moved(1, &move_of("Open", ACCOUNT, "open", vec![]))?;
    for at in 1..=MOVES {
        let position = run.moved(1, &deposit(at))?;
        let wanted = u64::try_from(at).unwrap_or(u64::MAX);
        if position != wanted {
            return run.fail(format!(
                "deposit {at} answered position {position}, the log's next being {wanted}"
            ));
        }
    }
    read_it(run, 1)?;
    // Its next holder inherits it whole, and goes on from there.
    run.sim.apply(Step::Crash(1), &mut run.eyes)?;
    run.sim.pass(LEASE_PASSED_MS, &[2, 3], &mut run.eyes)?;
    read_it(run, 2)?;
    run.sim.apply(Step::Boot(1), &mut run.eyes)?;
    run.settle()?;
    if run.eyes.rule.longest <= usize::try_from(MOVES).unwrap_or(usize::MAX) {
        return run.fail(format!(
            "no view held the whole log: the longest held {}",
            run.eyes.rule.longest
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Books, _>(seed, under_faults(), AddsUp::default(), script)
}
