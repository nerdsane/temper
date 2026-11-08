//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A repeat that matches its key, action, params and principal gets the first receipt, marked replayed, and
//! runs nothing again: a same-key retry never re-runs its effects (L2-060, audit finding 22). It does so from
//! any node and after the holder that answered first has died. Under the seed's faults, every answer to one key on
//! one actor names one position, whichever attempt it came from and whatever became of the others, and no log holds
//! one key twice. With the faults ended, a repeat of each write sent, answered or never answered, settles it, and
//! agrees with anything its key was told.
use super::accounts::{
    FirstReceipts, LogView, Rule, Script, Writes, body_of, int, money, plain, request_of, script_faults_last_look,
};
use crate::Ending;
use temper_kernel::commit::MoveReply;
use temper_sim::{Event, Failure, Request, Schedule, Step};

const ACCOUNT: &str = "repeated";
const ACCOUNTS: [&str; 3] = ["repeated", "others-0", "others-1"];
/// How many of the seed's writes the last look repeats.
const LOOKED_AT: usize = 40;

#[derive(Debug, Default)]
struct OneReceipt {
    writes: Writes,
    receipts: FirstReceipts,
}
impl Rule for OneReceipt {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        view.one_commit_per_key()
    }
    fn heard(&mut self, event: &Event) -> Result<(), String> {
        self.receipts.heard(event)
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.writes.next(rng, |rng, made| {
            let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
            request_of(&money("Deposit", account, &format!("seed-write-{made}"), 1))
        }))
    }
}

fn script(run: &mut Script<'_, OneReceipt>) -> Result<(), Failure> {
    for (account, node) in ACCOUNTS.iter().zip([1, 2, 3]) {
        let open = body_of(&plain("Open", account, "open"));
        run.expect(
            "a first move",
            (node, account),
            &open,
            &MoveReply::Applied { position: 0 },
        )?;
    }
    let pay = body_of(&money("Deposit", ACCOUNT, "pay", 5));
    run.expect(
        "a first attempt",
        (1, ACCOUNT),
        &pay,
        &MoveReply::Applied { position: 1 },
    )?;
    let replayed = MoveReply::Replayed { position: 1 };
    for node in [1, 2, 3] {
        run.expect("a repeat", (node, ACCOUNT), &pay, &replayed)?;
    }
    let log = run.log(ACCOUNT)?;
    run.require(log.commits.len() == 2, || {
        format!(
            "after a first attempt and three repeats, the log holds {:?}",
            log.commits
        )
    })?;
    run.require(log.field("balance") == Some(&int(5)), || {
        format!("a deposit of 5 repeated left a balance of {:?}", log.field("balance"))
    })?;

    let holder = log.node;
    run.sim.apply(Step::Crash(holder), run.checks)?;
    run.lease_runs_out()?;
    let other = [1, 2, 3].into_iter().find(|node| *node != holder).unwrap_or(1);
    run.expect("a repeat after its holder died", (other, ACCOUNT), &pay, &replayed)?;
    let log = run.log(ACCOUNT)?;
    run.require(log.field("balance") == Some(&int(5)), || {
        format!(
            "a repeat after its holder died left a balance of {:?}",
            log.field("balance")
        )
    })?;
    run.sim.apply(Step::Boot(holder), run.checks)
}

/// A repeat of a write sent agrees with anything its key was ever told, as the rule holds of every answer, and it
/// is never refused, since each write here is a deposit under its own key.
fn last_look(run: &mut Script<'_, OneReceipt>) -> Result<(), Failure> {
    let writes: Vec<Request> = run.checks.rule.writes.sent.iter().take(LOOKED_AT).cloned().collect();
    for write in writes {
        let reply = run.ask_if_it_answers(1, &write.actor, &write.body)?;
        run.require(!matches!(reply, Some(MoveReply::Refused { .. })), || {
            format!(
                "a repeat with the faults ended on {} was refused: {reply:?}",
                write.actor
            )
        })?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_faults_last_look(seed, OneReceipt::default(), script, Some(last_look))
}
