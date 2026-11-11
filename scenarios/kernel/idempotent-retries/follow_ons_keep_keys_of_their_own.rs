//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A follow-on's key is a fixed-size digest of the sending actor, the parent key, the commit's position and the
//! step, stored in the commit that creates its work, and a fire reads it from there. Inheriting the parent's key
//! skipped follow-ons (L2-058, L2-063), and derived keys grew each cycle (L2-062), so here a chain of fires runs
//! to its end with a key of one size at each link. A digest of the parent key and step alone gave two actors' messages one
//! id, and the second was never applied, so here two actors with one key at one position hold different ids. An
//! entry keeps what its record settled, so a refused fire is answered as refused. All of it holds on every view
//! of every log, whatever the seed's faults do.
use super::accounts::{
    LogView, Rule, Script, TICKS, Writes, body_of, int, kernel_key_bytes, plain, request_of, script_then_faults,
};
use crate::Ending;
use std::collections::BTreeSet;
use temper_ir::kinds::principal::Cause;
use temper_kernel::commit::{CommitCause, CommitKey, MoveReply};
use temper_kernel::dedup::{Settled, follow_on_key};
use temper_sim::{Failure, Request, Schedule};

const ONE: &str = "sender-one";
const TWO: &str = "sender-two";
const TICKING: &str = "ticking";
const ACCOUNTS: [&str; 3] = [ONE, TWO, TICKING];
const LEFT_BY_WORKLOAD: [&str; 3] = ["Tell", "Everything", "StartSettling"];

#[derive(Debug, Default)]
struct OwnKeys {
    writes: Writes,
}
impl Rule for OwnKeys {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut stored = BTreeSet::new();
        for commit in &view.commits {
            let here = view.at(commit);
            if commit.follow_on_keys.len() != commit.follow_ons.len() {
                return Err(format!(
                    "{here}: its commit holds {} follow-ons and {} keys for them",
                    commit.follow_ons.len(),
                    commit.follow_on_keys.len()
                ));
            }
            if commit.cause == CommitCause::Move(Cause::TimerFire) && !stored.contains(&commit.key) {
                return Err(format!(
                    "{here}: a fire under {:?}, which no commit before it stored",
                    commit.key
                ));
            }
            for (step, key) in (0_u64..).zip(&commit.follow_on_keys) {
                let CommitKey::Kernel(digest) = key else {
                    return Err(format!(
                        "{here}: follow-on {step} keeps a caller's kind of key: {key:?}"
                    ));
                };
                if digest.len() != kernel_key_bytes() {
                    return Err(format!("{here}: follow-on {step}'s key is {} bytes", digest.len()));
                }
                if *key == commit.key {
                    return Err(format!("{here}: follow-on {step} inherited its parent's key"));
                }
                let derived = follow_on_key(&view.actor, &commit.key, commit.position, step);
                if *key != derived {
                    return Err(format!(
                        "{here}: follow-on {step} keeps {key:?}, and its inputs give {derived:?}"
                    ));
                }
                if !stored.insert(key.clone()) {
                    return Err(format!(
                        "{here}: follow-on {step} shares its key {key:?} with an earlier one"
                    ));
                }
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.writes.next(rng, |rng, made| {
            let action = LEFT_BY_WORKLOAD[rng.choose(LEFT_BY_WORKLOAD.len())];
            let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
            request_of(&plain(action, account, &format!("seed-parent-{made}")))
        }))
    }
}

fn script(run: &mut Script<'_, OwnKeys>) -> Result<(), Failure> {
    for account in ACCOUNTS {
        let open = body_of(&plain("Open", account, "open"));
        run.expect("a first move", (1, account), &open, &MoveReply::Applied { position: 0 })?;
    }
    // One key, one step and one position, on two actors: only the sender tells these two messages apart.
    let at_one = MoveReply::Applied { position: 1 };
    run.expect(
        "a message",
        (1, ONE),
        &body_of(&plain("Tell", ONE, "shared-parent")),
        &at_one,
    )?;
    run.expect(
        "another actor's message",
        (1, TWO),
        &body_of(&plain("Tell", TWO, "shared-parent")),
        &at_one,
    )?;
    let (one, two) = (run.log(ONE)?, run.log(TWO)?);
    let id = |log: &LogView| log.commit_at(1).map(|commit| commit.follow_on_keys.clone());
    run.require(id(&one) != id(&two), || {
        format!("two actors' messages share the id {:?}", id(&one))
    })?;

    // One commit's follow-ons, and a repeat of it, which leaves nothing more behind.
    // The message above may have ended and taken a position by now, so this commit's is the one its reply names.
    let all = body_of(&plain("Everything", ONE, "all-of-it"));
    let position = match run.ask(1, ONE, &all)? {
        MoveReply::Applied { position } if position > 1 => position,
        other => {
            return Err(run.failed(format!(
                "a commit with three follow-ons, from node 1: {ONE} answered {other:?}, and must apply after 1"
            )));
        }
    };
    run.expect("a repeat of it", (2, ONE), &all, &MoveReply::Replayed { position })?;
    let log = run.log(ONE)?;
    let kept = log
        .commit_at(position)
        .map(|commit| commit.follow_on_keys.clone())
        .unwrap_or_default();
    let different: BTreeSet<_> = kept.iter().collect();
    run.require(kept.len() == 3 && different.len() == 3, || {
        format!("a commit with three follow-ons keeps {kept:?}")
    })?;

    // A chain of fires, each commit the parent of the next.
    let start = body_of(&plain("StartTicking", TICKING, "start-ticking"));
    run.expect(
        "the start of a chain",
        (1, TICKING),
        &start,
        &MoveReply::Applied { position: 1 },
    )?;
    let ended = |log: &LogView| log.commits.iter().any(|commit| commit.refused.is_some());
    let log = run.log_once(TICKING, "the end of a chain of fires", ended)?;
    run.require(log.field("ticks") == Some(&int(TICKS)), || {
        format!(
            "a chain of {TICKS} fires got to {:?}: {:?}",
            log.field("ticks"),
            log.commits
        )
    })?;
    let fires: Vec<_> = log
        .commits
        .iter()
        .filter(|commit| commit.cause == CommitCause::Move(Cause::TimerFire))
        .collect();
    let each_a_digest = fires
        .iter()
        .all(|fire| matches!(&fire.key, CommitKey::Kernel(digest) if digest.len() == kernel_key_bytes()));
    run.require(
        each_a_digest && fires.len() > usize::try_from(TICKS).unwrap_or(usize::MAX),
        || {
            format!(
                "a chain's fires keep these keys: {:?}",
                fires.iter().map(|fire| &fire.key).collect::<Vec<_>>()
            )
        },
    )?;
    for fire in fires {
        let entry = log.entry(&fire.key);
        let settled = entry.map(|entry| entry.settled.clone());
        let wanted = fire.refused.clone().map_or(Settled::Applied, Settled::Refused);
        run.require(settled.as_ref() == Some(&wanted), || {
            format!(
                "{}: its entry settled {settled:?}, and its commit {wanted:?}",
                log.at(fire)
            )
        })?;
    }
    let refused = log.commits.iter().filter(|commit| commit.refused.is_some()).count();
    run.require(refused == 1, || format!("the chain ended in {refused} refused fires"))
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, OwnKeys::default(), script)
}
