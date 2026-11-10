//! covers = ["S-COMMIT-05"]
//! route = "dst"
//!
//! Work a commit armed takes what that commit stored and nothing from anywhere else: a fire runs as the principal
//! its arming ran as, for the person it acted for, carries the trace context of the request behind it, takes the
//! arguments stored at arming, names the commit that armed it, and keeps the key of that one arming. The same goes
//! on the node that takes the actor over, and when the arming is replaced before it fires, where only the last
//! one's arguments count.
//!
//! On every view of every log, under the seed's faults, each fire is held to the commit it names.
use super::books::{
    Books, DUE_IN_MS, PAST_ANY_LEASE_MS, Script, int, move_of, name, number, request_of, script_then_faults, the_agent,
    under_faults,
};
use super::orders::{LogRule, LogView};
use crate::Ending;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::values::{OpaqueId, Value};
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, MoveRequest};
use temper_sim::{Failure, Request, Schedule};
use temper_step::Planned;

const ACCOUNTS: [&str; 2] = ["t0", "t1"];
const ACCOUNT: &str = "takes";
/// How long before a due timer's fire shows, at most, with leases and takeovers in the way.
const FIRES_WITHIN_MS: u64 = 2 * PAST_ANY_LEASE_MS;
const LOOK_EVERY_MS: u64 = 1_000;

#[derive(Debug, Default)]
struct WhatItsArmingStored {
    next_key: u64,
    /// How many fires a view has held.
    fires_seen: u64,
}

impl WhatItsArmingStored {
    /// This fire against the commit it names.
    fn hold(&mut self, fire: &CommitRecord, log: &[CommitRecord]) -> Result<(), String> {
        self.fires_seen += 1;
        let Some(armed_at) = fire.caused_by() else {
            return Err("its commit names no arming".to_owned());
        };
        let Some(arming) = log.iter().find(|commit| commit.position == armed_at) else {
            return Err(format!(
                "its commit names an arming at {armed_at}, and the log holds none there"
            ));
        };
        let armed = arming.follow_ons.iter().rev().find_map(|one| match one {
            Planned::ArmTimer { timer, input, .. } if *timer == name("payday") => Some(input),
            _ => None,
        });
        let Some(armed) = armed else {
            return Err(format!("the commit it names, at {armed_at}, armed no such timer"));
        };
        if fire.principal != arming.principal {
            return Err(format!(
                "it ran as {:?}, and its arming stored {:?}",
                fire.principal, arming.principal
            ));
        }
        if fire.trace_context != arming.trace_context {
            return Err(format!(
                "it holds the trace context {:?}, and its arming stored {:?}",
                fire.trace_context, arming.trace_context
            ));
        }
        if !matches!(fire.key, CommitKey::Kernel(_)) {
            return Err(format!("it keeps the key {:?}, which a caller could send", fire.key));
        }
        if fire.fired != Some(name("payday")) {
            return Err(format!("it says it spent {:?}", fire.fired));
        }
        if fire.refused.is_none() {
            let before = balance_before(log, fire.position);
            let after = fire.written.iter().find(|one| one.record == name("Account"));
            let after = after.and_then(|one| number(one.fields.get(&name("balance"))));
            let amount = number(armed.get(&name("amount")));
            if after != amount.map(|amount| before + amount) {
                return Err(format!(
                    "its arming stored {amount:?} for it to take, and it took the balance from {before} to {after:?}"
                ));
            }
        }
        Ok(())
    }
}

/// The balance a log's rows leave before this position.
fn balance_before(log: &[CommitRecord], position: u64) -> i128 {
    let earlier = log.iter().filter(|commit| commit.position < position);
    let written = earlier.flat_map(|commit| &commit.written);
    let mut of_it = written.filter(|one| one.record == name("Account"));
    of_it
        .next_back()
        .and_then(|one| number(one.fields.get(&name("balance"))))
        .unwrap_or(0)
}

impl LogRule for WhatItsArmingStored {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        for commit in &view.commits {
            if commit.cause == CommitCause::Move(Cause::TimerFire) {
                self.hold(commit, &view.commits).map_err(|why| {
                    format!(
                        "{} on node {}, the fire at position {}: {why}",
                        view.actor, view.node, commit.position
                    )
                })?;
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let amount = ("amount", int(1 + i128::try_from(rng.choose(9)).unwrap_or(0)));
        let request = match rng.choose(5) {
            0 => move_of("Open", account, &key, vec![]),
            1 | 2 => move_of("Rearm", account, &key, vec![amount]),
            3 => move_of("Deposit", account, &key, vec![amount]),
            _ => move_of("Note", account, &key, vec![]),
        };
        Some(request_of(&request))
    }
}

type Run = Script<Books, WhatItsArmingStored>;

/// A request of the script, with a W3C trace context of its own, which is the one form of one a commit holds and a fire
/// carries on.
fn asked(run: &mut Run, action: &str, keys: Vec<(&str, Value)>) -> MoveRequest {
    run.eyes.rule.next_key += 1;
    let key = format!("script-{}", run.eyes.rule.next_key);
    let digest = temper_ir::hash::sha256(key.as_bytes()).hex();
    MoveRequest {
        trace_context: format!("00-{}-{}-01", &digest[..32], &digest[32..48]).into_bytes(),
        ..move_of(action, ACCOUNT, &key, keys)
    }
}

/// Time passes until the timer armed at this position has fired, and that fire comes back.
fn its_fire(run: &mut Run, node: u64, armed_at: u64) -> Result<CommitRecord, Failure> {
    let mut waited = 0;
    loop {
        run.pass(LOOK_EVERY_MS)?;
        waited += LOOK_EVERY_MS;
        let log = run.log_on(node, ACCOUNT)?;
        if let Some(fire) = log.into_iter().find(|commit| commit.caused_by() == Some(armed_at)) {
            return Ok(fire);
        }
        if waited > FIRES_WITHIN_MS {
            return run.fail(format!("the timer armed at {armed_at} had not fired after {waited} ms"));
        }
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let open = asked(run, "Open", vec![]);
    run.moved(1, &open)?;
    // Under an agent, with a trace, and with arguments of its own.
    let rearm = asked(run, "Rearm", vec![("amount", int(7))]);
    let armed = run.moved(1, &rearm)?;
    let fire = its_fire(run, 1, armed)?;
    if fire.principal != the_agent() || fire.trace_context != rearm.trace_context {
        return run.fail(format!(
            "a fire ran as {:?} with the trace {:?}, armed by {:?} with {:?}",
            fire.principal,
            fire.trace_context,
            the_agent(),
            rearm.trace_context
        ));
    }
    // Armed by a person this time, replaced before it fires: the last arming's arguments, identity and trace.
    let person = Principal::verified(CallerKind::Person, OpaqueId::new("person-2".to_owned()), None);
    let first = asked(run, "Rearm", vec![("amount", int(100))]);
    run.moved(1, &first)?;
    let replaced = MoveRequest {
        principal: person.clone(),
        ..asked(run, "Rearm", vec![("amount", int(3))])
    };
    let armed = run.moved(1, &replaced)?;
    let fire = its_fire(run, 1, armed)?;
    if fire.principal != person || fire.trace_context != replaced.trace_context {
        return run.fail(format!(
            "a fire ran as {:?} with the trace {:?}, and its last arming was {person:?} with {:?}",
            fire.principal, fire.trace_context, replaced.trace_context
        ));
    }
    let due = u64::try_from(DUE_IN_MS).unwrap_or(u64::MAX);
    run.pass(due)?;
    let log = run.log_on(1, ACCOUNT)?;
    let fires = log
        .iter()
        .filter(|commit| commit.cause == CommitCause::Move(Cause::TimerFire))
        .count();
    if fires != 2 {
        return run.fail(format!(
            "two armings stood to fire here, and the log holds {fires} fires"
        ));
    }
    let before = balance_before(&log, u64::MAX);
    if before != 10 {
        return run.fail(format!("fires of 7 and of 3 left a balance of {before}"));
    }
    if run.eyes.rule.fires_seen == 0 {
        return run.fail("no view held a fire: nothing tested");
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Books, _>(seed, under_faults(), WhatItsArmingStored::default(), script)
}
