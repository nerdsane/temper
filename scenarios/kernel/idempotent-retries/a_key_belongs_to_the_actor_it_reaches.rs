//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! Duplicates are decided from the dedup index of the log of the actor the write reaches. So a key reused on
//! another actor is a different write there, with its own receipt, whatever it asks and whoever asks it, and a
//! retried create reaches its first attempt through its id and gets its receipt, and never "it exists". Under the
//! seed's faults one key on several actors keeps one receipt on each.
use super::accounts::{
    FirstReceipts, LogView, Rule, Script, alice, bob, body_of, int, money, plain, request_of, script_then_faults,
};
use crate::Ending;
use temper_kernel::commit::{CommitKey, MoveReply, MoveRequest};
use temper_sim::{Event, Failure, Request, Schedule};

const HERE: &str = "here";
const THERE: &str = "there";
const ACCOUNTS: [&str; 3] = [HERE, THERE, "elsewhere"];
/// How many keys the seed's writes share among actors.
const KEYS: usize = 8;

#[derive(Debug, Default)]
struct OwnReceipts {
    receipts: FirstReceipts,
}
impl Rule for OwnReceipts {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        view.one_commit_per_key()
    }
    fn heard(&mut self, event: &Event) -> Result<(), String> {
        self.receipts.heard(event)
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let key = format!("shared-{}", rng.choose(KEYS));
        Some(request_of(&money("Deposit", account, &key, 1)))
    }
}

fn script(run: &mut Script<'_, OwnReceipts>) -> Result<(), Failure> {
    let opened = MoveReply::Applied { position: 0 };
    let open_here = body_of(&plain("Open", HERE, "open"));
    run.expect("a create", (1, HERE), &open_here, &opened)?;
    let open_there = body_of(&plain("Open", THERE, "open"));
    run.expect(
        "a create under a key another actor holds",
        (1, THERE),
        &open_there,
        &opened,
    )?;
    let open_elsewhere = body_of(&plain("Open", "elsewhere", "open"));
    run.expect(
        "a third create under that key",
        (1, "elsewhere"),
        &open_elsewhere,
        &opened,
    )?;
    run.expect(
        "a retried create",
        (2, HERE),
        &open_here,
        &MoveReply::Replayed { position: 0 },
    )?;

    let here = money("Deposit", HERE, "shared", 5);
    let there = MoveRequest {
        principal: bob(),
        ..money("Withdraw", THERE, "shared", 3)
    };
    let at_one = MoveReply::Applied { position: 1 };
    run.expect("a write", (1, HERE), &body_of(&here), &at_one)?;
    run.expect(
        "another write under its key, on another actor",
        (1, THERE),
        &body_of(&there),
        &at_one,
    )?;
    let again = MoveReply::Replayed { position: 1 };
    run.expect("a repeat here", (2, HERE), &body_of(&here), &again)?;
    run.expect("a repeat there", (2, THERE), &body_of(&there), &again)?;

    let (here_log, there_log) = (run.log(HERE)?, run.log(THERE)?);
    let key = CommitKey::Caller("shared".to_owned());
    let holds = |log: &LogView, balance: i128, principal| {
        log.field("balance") == Some(&int(balance))
            && log.entry(&key).is_some_and(|entry| entry.position == 1)
            && log.commit_at(1).is_some_and(|commit| commit.principal == principal)
    };
    run.require(holds(&here_log, 5, alice()) && holds(&there_log, -3, bob()), || {
        format!("each actor keeps its own write under one key: {here_log:?} {there_log:?}")
    })
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, OwnReceipts::default(), script)
}
