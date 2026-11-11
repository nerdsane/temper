//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! The index is kept for the one 30-day window dedup shares with history reads (S-LOG-10), after which a repeat is
//! treated as new and may apply again, as SPEC says plainly. So inside the window a repeat is replayed, and past it
//! the same key applies again at a new position, one with another action is no conflict, its entry names the new
//! commit, and its follow-ons get new keys, since a message's id must not name the first commit's. The new commit
//! has a window of its own. Under the seed's faults, and everywhere after them, a log holds one key twice only with
//! a window between the two.
//!
//! Faults go first, since no lease outlasts a jump over weeks: every node is brought back after each.
use super::accounts::{
    LogView, Rule, Script, Writes, body_of, int, millis, money, plain, request_of, script_faults_last_look,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::limits::HISTORY_WINDOW;
use temper_kernel::commit::{CommitKey, MoveReply, RefusedFor};
use temper_sim::{Failure, Request, Schedule, Step};

const ACCOUNT: &str = "windowed";
const BUSY: [&str; 2] = ["busy-0", "busy-1"];
/// Far longer than the seed's run, and far less than the window.
const DAY_MS: u64 = 86_400_000;

#[derive(Debug, Default)]
struct OneWindow {
    writes: Writes,
}
impl Rule for OneWindow {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let window = i128::from(HISTORY_WINDOW.value().0);
        let mut last = BTreeMap::new();
        for commit in &view.commits {
            let time = millis(&commit.commit_time);
            if let Some(earlier) = last.insert(&commit.key, time)
                && time - earlier < window
            {
                return Err(format!(
                    "{}: its key {:?} committed {} ms before, inside the window",
                    view.at(commit),
                    commit.key,
                    time - earlier
                ));
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.writes.next(rng, |rng, made| {
            let account = BUSY[rng.choose(BUSY.len())];
            request_of(&money("Deposit", account, &format!("seed-write-{made}"), 1))
        }))
    }
}

/// Time jumps forward, and every node is brought back up.
fn time_jumps(run: &mut Script<'_, OneWindow>, ms: u64) -> Result<(), Failure> {
    run.sim.apply(Step::Advance(ms), run.checks)?;
    run.sim.quiet(run.checks)
}

fn pay() -> Vec<u8> {
    body_of(&money("Deposit", ACCOUNT, "pay", 5))
}

fn tell() -> Vec<u8> {
    body_of(&plain("Tell", ACCOUNT, "tell"))
}

/// The key of the write whose key is reused later.
const REUSED: &str = "reused";

fn script(run: &mut Script<'_, OneWindow>) -> Result<(), Failure> {
    for account in BUSY {
        let open = body_of(&plain("Open", account, "open"));
        run.expect("a first move", (1, account), &open, &MoveReply::Applied { position: 0 })?;
    }
    let open = body_of(&plain("Open", ACCOUNT, "open"));
    run.expect("a first move", (1, ACCOUNT), &open, &MoveReply::Applied { position: 0 })?;
    run.expect(
        "a first attempt",
        (1, ACCOUNT),
        &pay(),
        &MoveReply::Applied { position: 1 },
    )?;
    run.expect(
        "a move with a follow-on",
        (1, ACCOUNT),
        &tell(),
        &MoveReply::Applied { position: 2 },
    )?;
    let lapsing = body_of(&money("Deposit", ACCOUNT, REUSED, 1));
    run.applies_next("a write whose key is reused later", (1, ACCOUNT), &lapsing, 2)
        .map(|_| ())
}

fn last_look(run: &mut Script<'_, OneWindow>) -> Result<(), Failure> {
    let before = run.log(ACCOUNT)?;
    let first_keys = before.commit_at(2).map(|commit| commit.follow_on_keys.clone());
    let lapsing = CommitKey::Caller(REUSED.to_owned());
    let lapsed = before.commits.iter().find(|commit| commit.key == lapsing);
    let Some(lapsed_at) = lapsed.map(|commit| commit.position) else {
        return Err(run.failed(format!("no commit of {ACCOUNT} holds the key {REUSED:?}")));
    };
    time_jumps(run, HISTORY_WINDOW.value().0 - DAY_MS)?;
    run.expect(
        "a repeat inside the window",
        (1, ACCOUNT),
        &pay(),
        &MoveReply::Replayed { position: 1 },
    )?;
    run.expect(
        "a repeat of a follow-on's parent inside the window",
        (1, ACCOUNT),
        &tell(),
        &MoveReply::Replayed { position: 2 },
    )?;

    time_jumps(run, 2 * DAY_MS)?;
    let again = run.applies_next("a repeat past the window", (1, ACCOUNT), &pay(), lapsed_at)?;
    let told_again = run.applies_next("a follow-on's parent past the window", (1, ACCOUNT), &tell(), again)?;
    let reused = body_of(&money("Withdraw", ACCOUNT, REUSED, 1));
    run.applies_next("another write under a lapsed key", (1, ACCOUNT), &reused, told_again)?;

    let log = run.log(ACCOUNT)?;
    run.require(log.field("balance") == Some(&int(10)), || {
        format!(
            "past the window, a repeat applied again and left a balance of {:?}",
            log.field("balance")
        )
    })?;
    let entry = log.entry(&CommitKey::Caller("pay".to_owned()));
    let first_time = log.commit_at(1).map(|commit| &commit.commit_time);
    let again_time = log.commit_at(again).map(|commit| &commit.commit_time);
    run.require(
        entry.map(|entry| entry.position) == Some(again) && first_time < again_time,
        || {
            format!(
                "past the window, its entry is {entry:?}, and its commit times are {first_time:?} and {again_time:?}"
            )
        },
    )?;
    let new_keys = log.commit_at(told_again).map(|commit| commit.follow_on_keys.clone());
    run.require(
        new_keys.as_ref().is_some_and(|keys| keys.len() == 1) && new_keys != first_keys,
        || format!("a key that commits again kept the follow-on keys {new_keys:?}"),
    )?;

    // Its new commit has a window of its own, so this conflicts as any other would.
    let conflict = MoveReply::Refused {
        reason: RefusedFor::KeyConflict,
    };
    let another = body_of(&money("Withdraw", ACCOUNT, "pay", 5));
    run.expect(
        "another write under a key that committed again",
        (1, ACCOUNT),
        &another,
        &conflict,
    )?;
    run.expect(
        "its repeat in its new window",
        (1, ACCOUNT),
        &pay(),
        &MoveReply::Replayed { position: again },
    )
}

pub fn run(seed: u64) -> Ending {
    script_faults_last_look(seed, OneWindow::default(), script, Some(last_look))
}
