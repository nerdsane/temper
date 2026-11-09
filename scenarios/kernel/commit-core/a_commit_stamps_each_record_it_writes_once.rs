//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A commit writes each record once, however many effects touch it, as the move left it, stamped with the commit's
//! time: a move with no effect stamps its own record too, a child its parent's move sets is stamped, and its first
//! commit's time stays its created time for good. A record's fields other than those the move sets stay as they
//! were: the fold hands the next move what the last one left.
//!
//! On every view of every log, under the seed's faults, each commit keeps to that.
use super::books::{Books, Script, int, move_of, name, number, request_of, script_then_faults, under_faults};
use super::orders::{LogRule, LogView};
use crate::Ending;
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::values::{Name, Time, Value};
use temper_kernel::commit::CommitRecord;
use temper_sim::{Failure, Request, Schedule};

const ACCOUNTS: [&str; 2] = ["s0", "s1"];
const ACCOUNT: &str = "stamped";
const ACTIONS: [&str; 6] = ["Open", "Deposit", "Note", "Freeze", "Reopen", "Post"];

fn stamp<'a>(fields: &'a BTreeMap<Name, Value>, which: &str) -> Option<&'a Time> {
    match fields.get(&name(which)) {
        Some(Value::Time(time)) => Some(time),
        _ => None,
    }
}

#[derive(Debug, Default)]
struct StampedOnce {
    next_key: u64,
}

impl StampedOnce {
    fn hold(commit: &CommitRecord, created: &mut BTreeMap<(Name, String), Time>) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for one in &commit.written {
            let id = (one.record.clone(), one.id.as_str().to_owned());
            if !seen.insert(id.clone()) {
                return Err(format!("it wrote {} {} twice", one.record.as_str(), one.id.as_str()));
            }
            let updated = stamp(&one.fields, "updated");
            if updated != Some(&commit.commit_time) {
                return Err(format!(
                    "it wrote {} {} updated at {updated:?}, and its time is {:?}",
                    one.record.as_str(),
                    one.id.as_str(),
                    commit.commit_time
                ));
            }
            let Some(made) = stamp(&one.fields, "created") else {
                return Err(format!(
                    "it wrote {} {} with no created time",
                    one.record.as_str(),
                    one.id.as_str()
                ));
            };
            let first = created.entry(id).or_insert_with(|| made.clone());
            if first != made {
                return Err(format!(
                    "{} {} was created at {first:?}, and now says {made:?}",
                    one.record.as_str(),
                    one.id.as_str()
                ));
            }
        }
        Ok(())
    }
}

impl LogRule for StampedOnce {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut created = BTreeMap::new();
        for commit in &view.commits {
            Self::hold(commit, &mut created).map_err(|why| {
                format!(
                    "{} on node {}, {} at position {}: {why}",
                    view.actor,
                    view.node,
                    commit.action.as_str(),
                    commit.position
                )
            })?;
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let action = ACTIONS[rng.choose(ACTIONS.len())];
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let keys = match action {
            "Deposit" => vec![("amount", int(3))],
            "Post" => vec![
                ("amount", int(3)),
                ("part", Value::Text(format!("p{}", rng.choose(3)).into())),
            ],
            _ => vec![],
        };
        Some(request_of(&move_of(action, account, &key, keys)))
    }
}

type Run = Script<Books, StampedOnce>;

fn commits(run: &mut Run, action: &str, keys: Vec<(&str, Value)>) -> Result<CommitRecord, Failure> {
    run.eyes.rule.next_key += 1;
    let key = format!("script-{}", run.eyes.rule.next_key);
    let position = run.moved(1, &move_of(action, ACCOUNT, &key, keys))?;
    run.commit_at(1, ACCOUNT, position)
}

fn balance_after(run: &Run, commit: &CommitRecord) -> Result<i128, Failure> {
    let held = commit.written.iter().find(|one| one.record == name("Account"));
    match held.and_then(|one| number(one.fields.get(&name("balance")))) {
        Some(balance) => Ok(balance),
        None => run.fail(format!("{} left no balance: {commit:?}", commit.action.as_str())),
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let open = commits(run, "Open", vec![])?;
    run.pass(1_000)?;
    // A move with no effect still stamps what it moved, and leaves all else as it found it.
    let note = commits(run, "Note", vec![])?;
    if note.commit_time == open.commit_time {
        return run.fail("a move a second later has the time of the one before it");
    }
    let held = note.written.iter().find(|one| one.record == name("Account"));
    let seen = held.and_then(|one| one.fields.get(&name("seen")));
    if seen != Some(&Value::Time(open.commit_time.clone())) {
        return run.fail(format!(
            "a move with no effect changed what the first move set: {seen:?}"
        ));
    }
    // Two effects on one record are one write of it, and a parent's move stamps the child it sets.
    let part = ("part", Value::Text("p".into()));
    let post = commits(run, "Post", vec![("amount", int(4)), part.clone()])?;
    if balance_after(run, &post)? != 4 {
        return run.fail(format!("a spawn and a set on one move left {post:?}"));
    }
    run.pass(1_000)?;
    let void = commits(run, "Void", vec![part])?;
    if balance_after(run, &void)? != 4 || void.written.len() != 2 {
        return run.fail(format!("a parent's move that sets its child wrote {:?}", void.written));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Books, _>(seed, under_faults(), StampedOnce::default(), script)
}
