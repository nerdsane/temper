//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! No caller can send a follow-on's key, though its inputs are ones a caller can learn: a caller's key and a
//! kernel's are different typed values, kept apart in the dedup index. So a request whose key is the text of the digest of
//! a follow-on still to come stands as its own write, and that follow-on still applies, where a caller could
//! otherwise pre-claim a reaction's key so that it was never applied (upstream lead 18). A key a fire has used
//! is no receipt a caller can read either. Under the seed's faults a fire always commits under a kernel key, and a
//! request under a caller's.
use super::accounts::{LogView, Rule, Script, Writes, as_text, body_of, int, plain, request_of, script_then_faults};
use crate::Ending;
use temper_ir::kinds::principal::Cause;
use temper_kernel::commit::{CommitCause, CommitKey, MoveReply};
use temper_kernel::dedup::follow_on_key;
use temper_sim::{Failure, Request, Schedule};

const ACCOUNT: &str = "reached";
const ACCOUNTS: [&str; 2] = ["reached", "reached-too"];

#[derive(Debug, Default)]
struct KeptApart {
    writes: Writes,
}
impl Rule for KeptApart {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        for commit in &view.commits {
            let fired = commit.cause == CommitCause::Move(Cause::TimerFire);
            let by_request = commit.cause == CommitCause::Move(Cause::Request);
            let kernels = matches!(commit.key, CommitKey::Kernel(_));
            if (fired && !kernels) || (by_request && kernels) {
                return Err(format!(
                    "{}: {:?} commits under {:?}",
                    view.at(commit),
                    commit.cause,
                    commit.key
                ));
            }
        }
        view.one_commit_per_key()
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.writes.next(rng, |rng, made| {
            let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
            let action = if rng.choose(2) == 0 { "StartSettling" } else { "Touch" };
            request_of(&plain(action, account, &format!("seed-arm-{made}")))
        }))
    }
}

/// The fire of the settling armed at `position` must be the commit after it, under its stored key.
fn fire_applied(run: &mut Script<'_, KeptApart>, position: u64, key: &CommitKey, balance: i128) -> Result<(), Failure> {
    let log = run.log_once(ACCOUNT, "a fire", |log| log.commit_at(position + 1).is_some())?;
    let fire = log.commit_at(position + 1);
    let fired_under = fire.map(|fire| &fire.key);
    run.require(fired_under == Some(key), || {
        format!("the fire after position {position} commits under {fired_under:?}, and {key:?} is its stored key")
    })?;
    let refused = fire.and_then(|fire| fire.refused.clone());
    run.require(refused.is_none() && log.field("balance") == Some(&int(balance)), || {
        format!(
            "a follow-on whose key a caller sent was refused {refused:?}, with a balance of {:?}",
            log.field("balance")
        )
    })
}

fn script(run: &mut Script<'_, KeptApart>) -> Result<(), Failure> {
    for account in ACCOUNTS {
        let open = body_of(&plain("Open", account, "open"));
        run.expect("a first move", (1, account), &open, &MoveReply::Applied { position: 0 })?;
    }
    // Everything a caller needs to work out the key of a follow-on still to come, at step 0 of position 2.
    let coming = follow_on_key(ACCOUNT, &CommitKey::Caller("arm-1".to_owned()), 2, 0);
    let sent = as_text(&coming);
    let taken = body_of(&plain("Touch", ACCOUNT, &sent));
    run.expect(
        "a request under the text of a coming key",
        (1, ACCOUNT),
        &taken,
        &MoveReply::Applied { position: 1 },
    )?;
    let arm = body_of(&plain("StartSettling", ACCOUNT, "arm-1"));
    run.expect(
        "the move that leaves that follow-on",
        (1, ACCOUNT),
        &arm,
        &MoveReply::Applied { position: 2 },
    )?;
    let log = run.log(ACCOUNT)?;
    let stored = log
        .commit_at(2)
        .map(|commit| commit.follow_on_keys.clone())
        .unwrap_or_default();
    run.require(stored == [coming.clone()], || {
        format!("the commit that arms it keeps {stored:?}, and a caller worked out {coming:?}")
    })?;
    fire_applied(run, 2, &coming, 1)?;

    run.expect(
        "that request again",
        (2, ACCOUNT),
        &taken,
        &MoveReply::Replayed { position: 1 },
    )?;
    let log = run.log(ACCOUNT)?;
    let at = |key: &CommitKey| log.entry(key).map(|entry| entry.position);
    let by_caller = CommitKey::Caller(sent.clone());
    run.require(at(&by_caller) == Some(1) && at(&coming) == Some(3), || {
        format!("one text in the index under both kinds: {:?}", log.index)
    })?;

    // The other way about: the fire has used a key, and a caller who sends its text starts a write of its own.
    let used = follow_on_key(ACCOUNT, &CommitKey::Caller("arm-2".to_owned()), 4, 0);
    let arm = body_of(&plain("StartSettling", ACCOUNT, "arm-2"));
    run.expect(
        "a second such move",
        (1, ACCOUNT),
        &arm,
        &MoveReply::Applied { position: 4 },
    )?;
    fire_applied(run, 4, &used, 2)?;
    let late = body_of(&plain("Touch", ACCOUNT, &as_text(&used)));
    run.expect(
        "a request under the text of a used key",
        (1, ACCOUNT),
        &late,
        &MoveReply::Applied { position: 6 },
    )
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, KeptApart::default(), script)
}
