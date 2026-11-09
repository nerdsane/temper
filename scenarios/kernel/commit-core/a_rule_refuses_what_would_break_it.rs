//! covers = ["S-VERIFY-06"]
//! route = "dst"
//!
//! Every move checks each rule of its actor on the next records the one step computes, on the real machine and
//! the real host. A request that would break one is refused with a reason naming that rule, whichever rule of the
//! list it is and whatever form it takes: of a record it writes, of its group's next records, or of the records
//! before and after. A timer's fire that would break one commits a refusal that names the rule, writes no record
//! and spends its arming (S-WORK-09). The same move short of the edge commits.
//!
//! On every view of every log, under the seed's faults, no commit leaves a record a rule forbids, however it came
//! to be asked.
use super::books::{
    Books, DUE_IN_MS, MOST_DROPPED, MOST_ENTRIES, MOST_HELD, MOST_IN_ONE_MOVE, PAST_ANY_LEASE_MS, Script, int, move_of,
    name, number, request_of, script_then_faults, under_faults,
};
use super::orders::{LogRule, LogView};
use crate::Ending;
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::values::Value;
use temper_kernel::commit::{MoveRequest, RefusedFor};
use temper_sim::{Failure, Request, Schedule};

const ACCOUNTS: [&str; 2] = ["r0", "r1"];
const ACCOUNT: &str = "ruled";
const AMOUNTS: [i128; 5] = [1, 40, 320, MOST_DROPPED + 1, MOST_IN_ONE_MOVE - 1];
const PARTS: [&str; 6] = ["a", "b", "c", "d", "e", "f"];
/// How often a script looks again for a fire that is due.
const LOOK_EVERY_MS: u64 = 1_000;

#[derive(Debug, Default)]
struct NoRuleBroken {
    next_key: u64,
}

impl LogRule for NoRuleBroken {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut balances: BTreeMap<String, i128> = BTreeMap::new();
        let mut entries: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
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
            for written in &commit.written {
                if written.record == name("Entry") {
                    let of_it = entries.entry(view.actor.clone()).or_default();
                    of_it.insert(written.id.as_str().to_owned());
                    if i128::try_from(of_it.len()).unwrap_or(i128::MAX) >= MOST_ENTRIES {
                        return Err(format!(
                            "{}: it left {} entries, past the group's rule",
                            here(),
                            of_it.len()
                        ));
                    }
                }
                if written.record != name("Account") {
                    continue;
                }
                let Some(balance) = number(written.fields.get(&name("balance"))) else {
                    return Err(format!("{}: it left no balance", here()));
                };
                if balance < 0 {
                    return Err(format!(
                        "{}: it left a balance of {balance}, under the first rule",
                        here()
                    ));
                }
                if balance > MOST_HELD {
                    return Err(format!(
                        "{}: it left a balance of {balance}, over the second rule",
                        here()
                    ));
                }
                let was = balances.insert(written.id.as_str().to_owned(), balance).unwrap_or(0);
                if was - balance > MOST_DROPPED {
                    return Err(format!(
                        "{}: it took the balance from {was} to {balance}, past the step rule",
                        here()
                    ));
                }
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let amount = ("amount", int(AMOUNTS[rng.choose(AMOUNTS.len())]));
        let part = ("part", Value::Text(PARTS[rng.choose(PARTS.len())].to_owned()));
        let request = match rng.choose(6) {
            0 => move_of("Open", account, &key, vec![]),
            1 | 2 => move_of("Deposit", account, &key, vec![amount]),
            3 | 4 => move_of("Withdraw", account, &key, vec![amount]),
            _ => move_of("Post", account, &key, vec![amount, part]),
        };
        Some(request_of(&request))
    }
}

type Run = Script<Books, NoRuleBroken>;

fn asked(run: &mut Run, action: &str, keys: Vec<(&str, Value)>) -> MoveRequest {
    run.eyes.rule.next_key += 1;
    let key = format!("script-{}", run.eyes.rule.next_key);
    move_of(action, ACCOUNT, &key, keys)
}

fn broke(run: &mut Run, action: &str, keys: Vec<(&str, Value)>, rule: &str) -> Result<(), Failure> {
    let request = asked(run, action, keys);
    let reason = run.refused(1, &request)?;
    if !matches!(&reason, RefusedFor::RuleBroken { rule: broken, .. } if *broken == name(rule)) {
        return run.fail(format!(
            "{action} would break {rule}, and it was refused for {reason:?}"
        ));
    }
    Ok(())
}

fn commits(run: &mut Run, action: &str, keys: Vec<(&str, Value)>) -> Result<u64, Failure> {
    let request = asked(run, action, keys);
    run.moved(1, &request)
}

fn amount(value: i128) -> Vec<(&'static str, Value)> {
    vec![("amount", int(value))]
}

fn post(value: i128, part: &str) -> Vec<(&'static str, Value)> {
    vec![("amount", int(value)), ("part", Value::Text(part.to_owned()))]
}

fn script(run: &mut Run) -> Result<(), Failure> {
    commits(run, "Open", vec![])?;
    // The first rule of the list, then the second, each at its edge.
    broke(run, "Withdraw", amount(1), "never_overdrawn")?;
    commits(run, "Deposit", amount(MOST_IN_ONE_MOVE - 1))?;
    commits(run, "Withdraw", amount(MOST_DROPPED))?;
    commits(run, "Deposit", amount(MOST_IN_ONE_MOVE - 1))?;
    let to_the_most = MOST_HELD - 2 * (MOST_IN_ONE_MOVE - 1) + MOST_DROPPED;
    commits(run, "Deposit", amount(to_the_most))?;
    broke(run, "Deposit", amount(1), "never_over_the_most")?;
    // A rule of the records before and after.
    broke(run, "Withdraw", amount(MOST_DROPPED + 1), "no_big_drop")?;
    commits(run, "Withdraw", amount(MOST_DROPPED))?;
    // A rule of the group's next records, which a spawn breaks.
    for part in ["a", "b", "c"] {
        commits(run, "Post", post(1, part))?;
    }
    broke(run, "Post", post(1, "d"), "few_entries")?;

    // A fire that would break a rule commits its refusal, names the rule, writes nothing, and its arming is spent.
    let armed = commits(run, "Tell", post(MOST_IN_ONE_MOVE - 1, "a"))?;
    let due_in = u64::try_from(DUE_IN_MS).unwrap_or(u64::MAX);
    let mut waited = 0;
    let fire = loop {
        let log = run.log_on(1, ACCOUNT)?;
        if let Some(fire) = log
            .into_iter()
            .find(|commit| commit.fired.is_some() && commit.caused_by() == Some(armed))
        {
            break fire;
        }
        if waited > due_in + PAST_ANY_LEASE_MS {
            return run.fail(format!("the timer armed at {armed} never fired, in {waited} ms"));
        }
        run.pass(LOOK_EVERY_MS)?;
        waited += LOOK_EVERY_MS;
    };
    let names_the_rule =
        matches!(&fire.refused, Some(RefusedFor::RuleBroken { rule, .. }) if *rule == name("never_over_the_most"));
    if !names_the_rule || !fire.written.is_empty() || fire.fired != Some(name("payday")) || fire.next_due.is_some() {
        return run.fail(format!("a fire that would break a rule committed {fire:?}"));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Books, _>(seed, under_faults(), NoRuleBroken::default(), script)
}
