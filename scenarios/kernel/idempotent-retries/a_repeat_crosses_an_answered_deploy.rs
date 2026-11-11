//! Known failing, DST finding 166, so it declares no covers line until the lead rules on it.
//! fact = "a deploy is answered once each node serving the app has adopted it or lost its lease (S-EVOLVE-03)"
//!
//! `a_repeat_comes_before_if_match_and_a_pin` as it was before dd406550b (history row 89), which waited for the deploy's
//! answer before every node starts again, and as before 52dfe235c (history row 63, in part), whose workload wrote all
//! three accounts. On a cluster of three the deploy commits and its answer stays Waiting for 240 s on some seeds once
//! the faults are over, so this is out of `--list`, in this folder's `KNOWN_FAILING`, until the barrier answers it.
//!
//! A repeat gets its first receipt before any check of a pinned bundle hash or If-Match (S-READ-03), so a retry
//! that finds its record moved on by its own first attempt, or that crosses a deploy, is answered and not refused.
//! That holds for an If-Match the first attempt itself made stale, for a move whose source status its first attempt
//! left, and for a version that removed one of the request's inputs. A write under a stale If-Match that repeats
//! nothing is a typed conflict, so the check it comes before is there to come before. Under the seed's faults every
//! answer to one key names one position, and once they end, a repeat of a write the log holds, answered before or
//! never, is answered with its first receipt by the version after the deploy. The seed's writes go to all three
//! accounts, the one the script moved on among them.
//!
//! The deploy comes last, since a node takes the version after it only by starting again.
use super::accounts::{
    BUNDLE_BEFORE, FirstReceipts, LogView, Rule, Script, Writes, asked_write, body_of, both_versions, conditional_body,
    holding_script_faults_last_look, int, money, plain,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_kernel::commit::{CommitKey, Conditional, MoveReply, MoveRequest, RefusedFor};
use temper_sim::{Event, Failure, Request, Schedule};

const ACCOUNT: &str = "moved-on";
const CROSSING: [&str; 2] = ["crossing-0", "crossing-1"];
const ACCOUNTS: [&str; 3] = [ACCOUNT, CROSSING[0], CROSSING[1]];
/// How many of the seed's writes the last look repeats.
const LOOKED_AT: usize = 40;

/// A write pinned to the bundle before the deploy, under this If-Match.
fn pinned(request: MoveRequest, if_match: Option<u64>) -> Conditional {
    Conditional {
        request,
        if_match,
        pinned: Some(BUNDLE_BEFORE.to_owned()),
    }
}

fn pay() -> MoveRequest {
    money("Deposit", ACCOUNT, "pay", 5)
}

#[derive(Debug, Default)]
struct AnsweredFirst {
    writes: Writes,
    receipts: FirstReceipts,
    /// Each actor's log as last read, so once an answer has come, the log it was answered from.
    last_read: BTreeMap<String, LogView>,
}
impl Rule for AnsweredFirst {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        self.last_read.insert(view.actor.clone(), view.clone());
        view.one_commit_per_key()
    }
    fn heard(&mut self, event: &Event) -> Result<(), String> {
        self.receipts.heard(event)
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.writes.next(rng, |rng, made| {
            let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
            let write = money("Deposit", account, &format!("seed-pinned-{made}"), 1);
            Request {
                actor: account.to_owned(),
                body: conditional_body(&pinned(write, None)),
            }
        }))
    }
}

fn script(run: &mut Script<'_, AnsweredFirst>) -> Result<(), Failure> {
    for account in ACCOUNTS {
        let open = body_of(&plain("Open", account, "open"));
        run.expect("a first move", (1, account), &open, &MoveReply::Applied { position: 0 })?;
    }
    let pay = conditional_body(&pinned(pay(), Some(0)));
    run.expect(
        "a first attempt",
        (1, ACCOUNT),
        &pay,
        &MoveReply::Applied { position: 1 },
    )?;
    run.expect(
        "a repeat under the If-Match its first attempt made stale",
        (2, ACCOUNT),
        &pay,
        &MoveReply::Replayed { position: 1 },
    )?;

    let stale = conditional_body(&pinned(money("Deposit", ACCOUNT, "stale", 7), Some(0)));
    let moved = MoveReply::Refused {
        reason: RefusedFor::RecordMoved,
    };
    run.expect("a new write under a stale If-Match", (1, ACCOUNT), &stale, &moved)?;
    let current = conditional_body(&pinned(money("Deposit", ACCOUNT, "current", 7), Some(1)));
    run.expect(
        "a new write under a current If-Match",
        (1, ACCOUNT),
        &current,
        &MoveReply::Applied { position: 2 },
    )?;

    let close = body_of(&plain("Close", ACCOUNT, "close"));
    run.expect(
        "a move out of the status it needs",
        (1, ACCOUNT),
        &close,
        &MoveReply::Applied { position: 3 },
    )?;
    run.expect(
        "a repeat that finds its record moved on by its first attempt",
        (2, ACCOUNT),
        &close,
        &MoveReply::Replayed { position: 3 },
    )
}

fn last_look(run: &mut Script<'_, AnsweredFirst>) -> Result<(), Failure> {
    run.deploy_answered()?;
    let pay_receipt = MoveReply::Replayed { position: 1 };
    // The version after the deploy takes no memo, so this request breaks it, and it repeats a committed move.
    run.expect(
        "a pinned repeat across a deploy that removed one of its inputs",
        (1, ACCOUNT),
        &conditional_body(&pinned(pay(), Some(0))),
        &pay_receipt,
    )?;
    run.expect(
        "a repeat with no pin across that deploy",
        (2, ACCOUNT),
        &body_of(&pay()),
        &pay_receipt,
    )?;
    let log = run.log(ACCOUNT)?;
    run.require(log.commits.len() == 4 && log.field("balance") == Some(&int(12)), || {
        format!(
            "{} commits and a balance of {:?}",
            log.commits.len(),
            log.field("balance")
        )
    })?;

    // What the seed's writes left: one the log holds gets its receipt, and one it does not meets the new version.
    // A longer view read earlier can hold commits nobody confirmed, gone since, so a key is held to the receipt it
    // got, and one that never got any to the log the answer comes from.
    let writes: Vec<Request> = run.checks.rule.writes.sent.iter().take(LOOKED_AT).cloned().collect();
    for write in writes {
        let Some(asked) = asked_write(&write.body) else {
            continue;
        };
        let at = (write.actor.clone(), asked.key.clone());
        let got = run.checks.rule.receipts.first.get(&at).copied();
        let reply = run.ask_if_it_answers(1, &write.actor, &write.body)?;
        let Some(reply) = reply else { continue };
        let answered_from = run.checks.rule.last_read.get(&write.actor);
        let entry = answered_from.and_then(|log| log.entry(&CommitKey::Caller(asked.key.clone())));
        let Some(position) = got.or(entry.map(|entry| entry.position)) else {
            continue;
        };
        let wanted = MoveReply::Replayed { position };
        run.require(reply == wanted, || {
            format!(
                "a repeat of {:?} across the deploy answered {reply:?}, and must answer {wanted:?}",
                asked.key
            )
        })?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    holding_script_faults_last_look(
        seed,
        Some(both_versions()),
        AnsweredFirst::default(),
        script,
        Some(last_look),
    )
}
