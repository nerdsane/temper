//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A commit holds its move's follow-ons, each in the place its action declares it and each whole: what a message
//! goes on to on each of its four paths, what it and an intent and a timer take, which child an intent is on, and
//! when a timer is due. Order is meaning here: a move that cancels a timer and arms it leaves it armed, and one
//! that arms it and cancels it does not, in the commit's own next due time, in the fold of every later move, and in
//! the timers set beside the log. A log's rows read back as what was written.
//!
//! On every view of every log, under the seed's faults, each commit of these moves holds exactly the follow-ons
//! its request and its time make, and names the next due time its own rows leave.
use super::books::{
    AUDIT, Books, DUE_IN_MS, PAST_ANY_LEASE_MS, Script, int, millis, move_of, name, number, request_of,
    script_then_faults, under_faults,
};
use super::orders::{LogRule, LogView};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_kernel::commit::{CommitKey, CommitRecord, MoveRequest};
use temper_sim::{Failure, Request, Schedule};
use temper_step::Planned;

const ACCOUNTS: [&str; 2] = ["f0", "f1"];
const ACCOUNT: &str = "followed";
const ACTIONS: [&str; 5] = ["Open", "Tell", "Rearm", "ArmAndDrop", "Note"];
/// How long before a due timer's fire shows, at most, with its scan in the way.
const FIRES_WITHIN_MS: u64 = 2 * PAST_ANY_LEASE_MS;
const LOOK_EVERY_MS: u64 = 1_000;

/// The child id the id type's one constructor makes of this parent and part.
fn child_id(parent: &str, part: &str) -> OpaqueId {
    OpaqueId::new(format!("{}:{parent}{part}", parent.len()))
}

fn amount_field(request: &MoveRequest) -> Option<Value> {
    let found = request.input.iter().find(|(key, _)| key == "amount");
    found.map(|(_, value)| value.clone())
}

fn only_amount(value: Value) -> BTreeMap<Name, Value> {
    BTreeMap::from([(name("amount"), value)])
}

fn the_timer(commit: &CommitRecord, amount: Value) -> Planned<Value> {
    let due = millis(&commit.commit_time) + DUE_IN_MS;
    Planned::ArmTimer {
        timer: name("payday"),
        at: Value::Time(Time(Int::from_i128(due))),
        input: only_amount(amount),
    }
}

fn the_cancel() -> Planned<Value> {
    Planned::CancelTimer { timer: name("payday") }
}

/// The follow-ons this request's action declares, on this commit's time.
fn declared(request: &MoveRequest, commit: &CommitRecord) -> Result<Option<Vec<Planned<Value>>>, String> {
    let needs = || amount_field(request).ok_or_else(|| "its request took no amount".to_owned());
    Ok(Some(match request.action.as_str() {
        "Tell" => {
            let amount = needs()?;
            let (_, part) = request
                .input
                .iter()
                .find(|(key, _)| key == "part")
                .ok_or_else(|| "its request took no part".to_owned())?;
            let Value::Text(part) = part else {
                return Err("its part is no text".to_owned());
            };
            let message = Planned::Message {
                action: name("Told"),
                to: Value::Id {
                    record: name("Audit"),
                    id: OpaqueId::new(AUDIT.to_owned()),
                },
                input: BTreeMap::from([
                    (name("amount"), amount.clone()),
                    (name("by"), Value::User(OpaqueId::new("person-1".to_owned()))),
                ]),
                paths: OutcomePaths {
                    applied: Some(name("Heard")),
                    failed: Some(name("Unheard")),
                    unknown: Some(name("Unsure")),
                    refused: Some(name("Turned")),
                },
            };
            let intent = Planned::Intent {
                action: name("Settle"),
                on: Some((
                    name("Entry"),
                    Value::Id {
                        record: name("Entry"),
                        id: child_id(request.record.as_str(), part),
                    },
                )),
                input: only_amount(amount.clone()),
            };
            vec![message, intent, the_timer(commit, amount)]
        }
        "Rearm" => vec![the_cancel(), the_timer(commit, needs()?)],
        "ArmAndDrop" => vec![the_timer(commit, needs()?), the_cancel()],
        "Open" | "Note" => vec![],
        _ => return Ok(None),
    }))
}

/// What a log's own rows leave armed, by following its commits and nothing of the machine's fold.
#[derive(Debug, Default)]
struct Armed(BTreeMap<Name, Time>);
impl Armed {
    fn follow(&mut self, commit: &CommitRecord) {
        if let Some(fired) = &commit.fired {
            self.0.remove(fired);
        }
        for one in &commit.follow_ons {
            match one {
                Planned::ArmTimer {
                    timer,
                    at: Value::Time(due),
                    ..
                } => {
                    self.0.insert(timer.clone(), due.clone());
                }
                Planned::CancelTimer { timer } => {
                    self.0.remove(timer);
                }
                _ => {}
            }
        }
    }
    fn soonest(&self) -> Option<&Time> {
        self.0.values().min()
    }
}

#[derive(Debug, Default)]
struct AsDeclared {
    next_key: u64,
    sent: BTreeMap<String, MoveRequest>,
}

impl AsDeclared {
    fn send(&mut self, request: MoveRequest) -> MoveRequest {
        self.sent.insert(request.key.clone(), request.clone());
        request
    }
}

impl LogRule for AsDeclared {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut armed = Armed::default();
        for commit in &view.commits {
            let here = || {
                format!(
                    "{} on node {}, {} at position {}",
                    view.actor,
                    view.node,
                    commit.action.as_str(),
                    commit.position
                )
            };
            armed.follow(commit);
            if commit.next_due.as_ref() != armed.soonest() {
                return Err(format!(
                    "{}: its commit names {:?} next due, and its log's rows leave {:?} armed",
                    here(),
                    commit.next_due,
                    armed.0
                ));
            }
            if commit.cause.of_move() != Some(Cause::Request) {
                continue;
            }
            let CommitKey::Caller(key) = &commit.key else { continue };
            let Some(request) = self.sent.get(key) else {
                return Err(format!("{}: its key {key:?} is no request's", here()));
            };
            let Some(wanted) = declared(request, commit).map_err(|why| format!("{}: {why}", here()))? else {
                continue;
            };
            if commit.follow_ons != wanted {
                return Err(format!(
                    "{}: its commit holds {:?} and its action declares {wanted:?}",
                    here(),
                    commit.follow_ons
                ));
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let action = ACTIONS[rng.choose(ACTIONS.len())];
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let keys = match action {
            "Tell" => vec![("amount", int(7)), ("part", Value::Text("p".to_owned()))],
            "Rearm" | "ArmAndDrop" => vec![("amount", int(5))],
            _ => vec![],
        };
        let request = self.send(move_of(action, account, &key, keys));
        Some(request_of(&request))
    }
}

type Run = Script<Books, AsDeclared>;

fn commits(run: &mut Run, action: &str, keys: Vec<(&str, Value)>) -> Result<CommitRecord, Failure> {
    run.eyes.rule.next_key += 1;
    let key = format!("script-{}", run.eyes.rule.next_key);
    let request = run.eyes.rule.send(move_of(action, ACCOUNT, &key, keys));
    let position = run.moved(1, &request)?;
    run.commit_at(1, ACCOUNT, position)
}

fn timers_beside(run: &Run) -> Result<Vec<String>, Failure> {
    let world = run.sim.world();
    let nodes = world.nodes();
    let found = nodes
        .iter()
        .find(|view| view.id() == 1)
        .map(|view| view.timers(ACCOUNT));
    match found {
        Some(Ok(Some(timers))) => Ok(timers),
        other => run.fail(format!("node 1 has no timers of {ACCOUNT} to read: {other:?}")),
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    commits(run, "Open", vec![])?;
    // Order is meaning: this leaves nothing armed, on the commit, the next move's fold and the seam.
    let dropped = commits(run, "ArmAndDrop", vec![("amount", int(5))])?;
    let quiet = timers_beside(run)?;
    if dropped.next_due.is_some() || !quiet.is_empty() {
        return run.fail(format!(
            "a move armed a timer and cancelled it, and its commit names {:?} next due, with {quiet:?} set beside it",
            dropped.next_due
        ));
    }
    let later = commits(run, "Note", vec![])?;
    if later.next_due.is_some() {
        return run.fail(format!("the next move names {:?} next due", later.next_due));
    }
    // And this leaves one armed, for the amount it armed it with.
    let armed = commits(run, "Rearm", vec![("amount", int(9))])?;
    let set = timers_beside(run)?;
    if armed.next_due.is_none() || !set.iter().any(|timer| timer == "payday") {
        return run.fail(format!(
            "a move cancelled a timer and armed it, and its commit names {:?} next due, with {set:?} set beside it",
            armed.next_due
        ));
    }
    let mut waited = 0;
    let fire = loop {
        run.pass(LOOK_EVERY_MS)?;
        waited += LOOK_EVERY_MS;
        let log = run.log_on(1, ACCOUNT)?;
        if let Some(fire) = log
            .into_iter()
            .find(|commit| commit.caused_by() == Some(armed.position))
        {
            break fire;
        }
        if waited > FIRES_WITHIN_MS {
            return run.fail(format!(
                "the timer armed at {} had not fired after {waited} ms",
                armed.position
            ));
        }
    };
    let held = fire.written.iter().find(|one| one.record == name("Account"));
    let balance = held.and_then(|one| number(one.fields.get(&name("balance"))));
    if balance != Some(9) {
        return run.fail(format!(
            "the fire of a timer armed with 9 left a balance of {balance:?}"
        ));
    }
    // Everything a message and an intent can lose.
    commits(
        run,
        "Tell",
        vec![("amount", int(7)), ("part", Value::Text("p".to_owned()))],
    )?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Books, _>(seed, under_faults(), AsDeclared::default(), script)
}
