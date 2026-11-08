//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A repeat gets its first receipt before any check of a pinned bundle hash or If-Match (S-READ-03), so a retry
//! that finds its record moved on by its own first attempt, or that crosses a deploy, is answered and not refused.
//! That holds for an If-Match the first attempt itself made stale, for a move whose source status its first attempt
//! left, and for a version that removed one of the request's inputs. A write under a stale If-Match that repeats
//! nothing is a typed conflict, so the check it comes before is there to come before. Under the seed's faults every
//! answer to one key names one position, whichever version it meets.
use super::accounts::{
    BUNDLE_BEFORE, FirstReceipts, LogView, Rule, Script, Writes, after_the_deploy, body_of, conditional_body, int,
    money, plain, script_then_faults,
};
use crate::Ending;
use temper_kernel::commit::{Conditional, MoveReply, MoveRequest, RefusedFor};
use temper_sim::{Event, Failure, Request, Schedule};

const ACCOUNT: &str = "moved-on";
const ACCOUNTS: [&str; 3] = ["moved-on", "crossing-0", "crossing-1"];

/// A write pinned to the bundle before the deploy, under this If-Match.
fn pinned(request: MoveRequest, if_match: Option<u64>) -> Conditional {
    Conditional {
        request,
        if_match,
        pinned: Some(BUNDLE_BEFORE.to_owned()),
    }
}

#[derive(Debug, Default)]
struct AnsweredFirst {
    writes: Writes,
    receipts: FirstReceipts,
}
impl Rule for AnsweredFirst {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        view.one_commit_per_key()
    }
    fn heard(&mut self, event: &Event) -> Result<(), String> {
        self.receipts.heard(event)
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        let request = self.writes.next(rng, |rng, made| {
            let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
            let write = money("Deposit", account, &format!("seed-pinned-{made}"), 1);
            Request {
                actor: account.to_owned(),
                body: conditional_body(&pinned(write, None)),
            }
        });
        // Half of what is sent meets the version after the deploy, a first attempt or a repeat.
        Some(if rng.choose(2) == 0 {
            Request {
                body: after_the_deploy(&request.body),
                ..request
            }
        } else {
            request
        })
    }
}

fn script(run: &mut Script<'_, AnsweredFirst>) -> Result<(), Failure> {
    for account in ACCOUNTS {
        let open = body_of(&plain("Open", account, "open"));
        run.expect("a first move", (1, account), &open, &MoveReply::Applied { position: 0 })?;
    }
    let pay = conditional_body(&pinned(money("Deposit", ACCOUNT, "pay", 5), Some(0)));
    run.expect(
        "a first attempt",
        (1, ACCOUNT),
        &pay,
        &MoveReply::Applied { position: 1 },
    )?;
    let pay_receipt = MoveReply::Replayed { position: 1 };
    run.expect(
        "a repeat under the If-Match its first attempt made stale",
        (2, ACCOUNT),
        &pay,
        &pay_receipt,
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
    )?;

    // The version after the deploy takes no memo, so this request breaks it, and it repeats a committed move.
    run.expect(
        "a pinned repeat across a deploy that removed one of its inputs",
        (1, ACCOUNT),
        &after_the_deploy(&pay),
        &pay_receipt,
    )?;
    let unpinned = body_of(&money("Deposit", ACCOUNT, "pay", 5));
    run.expect(
        "a repeat with no pin across that deploy",
        (2, ACCOUNT),
        &after_the_deploy(&unpinned),
        &pay_receipt,
    )?;

    let log = run.log(ACCOUNT)?;
    run.require(log.commits.len() == 4 && log.field("balance") == Some(&int(12)), || {
        format!(
            "{} commits and a balance of {:?}",
            log.commits.len(),
            log.field("balance")
        )
    })
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, AnsweredFirst::default(), script)
}
