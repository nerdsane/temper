//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! The one step is what decides a move, on the real machine and the real host, and it reads the whole of what the
//! app declares: every guard of a chain and not only its first, every status an action may start from and not only
//! one, and an opening action's statuses when its record is there. A move outside any of these is refused with
//! the reason that says so, and leaves its log as it was. Each refusal has its way through: a status that is
//! allowed takes the same move, and so does an amount both guards let by.
//!
//! On every view of every log, under the seed's faults, each commit of a request is one the app allows on the
//! record as the rows before it left it, whatever a caller sends. So no node's log holds a move a guard or a
//! source should have stopped, however it came to be asked.
use super::books::{
    Books, MOST_IN_ONE_MOVE, POSITIVE, SMALL, Script, int, move_of, name, number, request_of, script_then_faults,
    under_faults,
};
use super::orders::{LogRule, LogView};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::Value;
use temper_kernel::commit::{CommitKey, MoveRequest, RefusedFor};
use temper_sim::{Failure, Request, Schedule};

const ACCOUNTS: [&str; 2] = ["a0", "a1"];
const ACCOUNT: &str = "declared";
/// What a workload's amounts are drawn from: each side of each guard's edge, and what passes.
const AMOUNTS: [i128; 7] = [-5, 0, 1, 2, 50, MOST_IN_ONE_MOVE - 1, MOST_IN_ONE_MOVE];
const ACTIONS: [&str; 8] = [
    "Open", "Reopen", "Deposit", "Withdraw", "Freeze", "Close", "Note", "Post",
];
const PARTS: [&str; 2] = ["x", "y"];

/// An account as the rows of its log leave it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Held {
    status: String,
    balance: i128,
}

#[derive(Debug, Default)]
struct OnlyWhatItDeclares {
    next_key: u64,
    /// Each request by its key.
    sent: BTreeMap<String, MoveRequest>,
}

fn amount_of(request: &MoveRequest) -> Option<i128> {
    let (_, value) = request.input.iter().find(|(key, _)| key == "amount")?;
    number(Some(value))
}

impl OnlyWhatItDeclares {
    fn send(&mut self, request: MoveRequest) -> MoveRequest {
        self.sent.insert(request.key.clone(), request.clone());
        request
    }

    /// Whether the app lets this request move this record, as the rows before it left it.
    fn allowed(request: &MoveRequest, before: Option<&Held>) -> Result<(), String> {
        let status = before.map(|held| held.status.as_str());
        let action = request.action.as_str();
        match (action, status) {
            ("Open", None) | ("Reopen", None | Some("Frozen")) => {}
            ("Open" | "Reopen", Some(status)) => {
                return Err(format!("{action} committed on a record already {status}"));
            }
            ("Withdraw" | "Freeze" | "Post", Some("Active"))
            | ("Deposit" | "Close" | "Note" | "Void", Some("Active" | "Frozen")) => {}
            (_, status) => return Err(format!("{action} committed from {status:?}")),
        }
        if matches!(action, "Deposit" | "Withdraw" | "Post") {
            let Some(amount) = amount_of(request) else {
                return Err(format!("{action} committed with no amount"));
            };
            if amount <= 0 {
                return Err(format!(
                    "{action} of {amount} committed past the guard that says {POSITIVE:?}"
                ));
            }
            if amount >= MOST_IN_ONE_MOVE {
                return Err(format!(
                    "{action} of {amount} committed past the guard that says {SMALL:?}"
                ));
            }
        }
        Ok(())
    }
}

impl LogRule for OnlyWhatItDeclares {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut held: BTreeMap<String, Held> = BTreeMap::new();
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
            let CommitKey::Caller(key) = &commit.key else { continue };
            if commit.cause.of_move() != Some(Cause::Request) {
                continue;
            }
            let Some(request) = self.sent.get(key) else {
                return Err(format!(
                    "{}: its commit keeps the key {key:?}, which no request sent",
                    here()
                ));
            };
            Self::allowed(request, held.get(request.record.as_str())).map_err(|why| format!("{}: {why}", here()))?;
            for written in &commit.written {
                if written.record != name("Account") {
                    continue;
                }
                let status = match written.fields.get(&name("status")) {
                    Some(Value::Sum { variant, .. }) => variant.as_str().to_owned(),
                    other => return Err(format!("{}: it left the status {other:?}", here())),
                };
                let balance = number(written.fields.get(&name("balance")))
                    .ok_or_else(|| format!("{}: it left no balance", here()))?;
                held.insert(written.id.as_str().to_owned(), Held { status, balance });
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let action = ACTIONS[rng.choose(ACTIONS.len())];
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let amount = ("amount", int(AMOUNTS[rng.choose(AMOUNTS.len())]));
        let keys = match action {
            "Deposit" | "Withdraw" => vec![amount],
            "Post" => vec![amount, ("part", Value::Text(PARTS[rng.choose(PARTS.len())].to_owned()))],
            _ => vec![],
        };
        Some(request_of(&self.send(move_of(action, account, &key, keys))))
    }
}

type Run = Script<Books, OnlyWhatItDeclares>;

/// A move of this action, under a key of its own.
fn asked(run: &mut Run, action: &str, keys: Vec<(&str, Value)>) -> MoveRequest {
    run.eyes.rule.next_key += 1;
    let key = format!("script-{}", run.eyes.rule.next_key);
    let request = move_of(action, ACCOUNT, &key, keys);
    run.eyes.rule.send(request)
}

fn commits(run: &mut Run, action: &str, keys: Vec<(&str, Value)>) -> Result<u64, Failure> {
    let request = asked(run, action, keys);
    run.moved(1, &request)
}

fn refused_for(run: &mut Run, action: &str, keys: Vec<(&str, Value)>, wanted: &RefusedFor) -> Result<(), Failure> {
    let request = asked(run, action, keys);
    let reason = run.refused(1, &request)?;
    if reason != *wanted {
        return run.fail(format!(
            "{action} was refused for {reason:?}, and what stops it is {wanted:?}"
        ));
    }
    Ok(())
}

fn guard(sentence: &str) -> RefusedFor {
    RefusedFor::Guard {
        sentence: temper_ir::kinds::Sentence(sentence.to_owned()),
    }
}

fn amount(value: i128) -> Vec<(&'static str, Value)> {
    vec![("amount", int(value))]
}

fn script(run: &mut Run) -> Result<(), Failure> {
    // The record's own sources, before it is there.
    refused_for(run, "Deposit", amount(1), &RefusedFor::NoSuchRecord)?;
    commits(run, "Open", vec![])?;
    refused_for(run, "Open", vec![], &RefusedFor::RecordExists)?;

    // Each guard of the chain, on each side of its edge.
    refused_for(run, "Deposit", amount(0), &guard(POSITIVE))?;
    refused_for(run, "Deposit", amount(-1), &guard(POSITIVE))?;
    refused_for(run, "Deposit", amount(MOST_IN_ONE_MOVE), &guard(SMALL))?;
    commits(run, "Deposit", amount(1))?;
    commits(run, "Deposit", amount(MOST_IN_ONE_MOVE - 1))?;

    // An action with two sources starts from each, and from nothing else. Each action with one keeps to it.
    commits(run, "Note", vec![])?;
    refused_for(run, "Reopen", vec![], &RefusedFor::WrongStatus)?;
    commits(run, "Freeze", vec![])?;
    commits(run, "Deposit", amount(2))?;
    commits(run, "Note", vec![])?;
    refused_for(run, "Withdraw", amount(1), &RefusedFor::WrongStatus)?;
    refused_for(run, "Freeze", vec![], &RefusedFor::WrongStatus)?;
    commits(run, "Reopen", vec![])?;
    commits(run, "Freeze", vec![])?;
    commits(run, "Close", vec![])?;
    refused_for(run, "Deposit", amount(1), &RefusedFor::WrongStatus)?;
    refused_for(run, "Note", vec![], &RefusedFor::WrongStatus)?;
    refused_for(run, "Reopen", vec![], &RefusedFor::WrongStatus)?;

    // An opening action makes the record it does not find.
    let fresh = run.eyes.rule.send(move_of("Reopen", "fresh", "fresh-1", vec![]));
    run.moved(1, &fresh)?;

    // A child that is not there can't be set, and one that is can't be made again.
    let part = ("part", Value::Text("p".to_owned()));
    let void_it = |key: &str| {
        let part = part.clone();
        move_of("Void", "children", key, vec![part])
    };
    let open = run.eyes.rule.send(move_of("Open", "children", "children-1", vec![]));
    run.moved(1, &open)?;
    let void = run.eyes.rule.send(void_it("children-2"));
    let reason = run.refused(1, &void)?;
    if !matches!(&reason, RefusedFor::NoSuchChild { record } if *record == name("Entry")) {
        return run.fail(format!(
            "a child that is not there was set, and the move said {reason:?}"
        ));
    }
    let post = |key: &str| {
        let part = part.clone();
        move_of("Post", "children", key, vec![("amount", int(3)), part])
    };
    let first = run.eyes.rule.send(post("children-3"));
    run.moved(1, &first)?;
    let again = run.eyes.rule.send(post("children-4"));
    let reason = run.refused(1, &again)?;
    if !matches!(&reason, RefusedFor::ChildExists { record } if *record == name("Entry")) {
        return run.fail(format!(
            "a child that is there was made again, and the move said {reason:?}"
        ));
    }
    let void = run.eyes.rule.send(void_it("children-5"));
    run.moved(1, &void)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Books, _>(seed, under_faults(), OnlyWhatItDeclares::default(), script)
}
