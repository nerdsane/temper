//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A key is kept in its commit, with its action, a digest of its resolved params and its principal, and never in
//! record state: 1,000 keys inside every row is what v1 had (L2-034). So a record is the same size however many
//! keys wrote it, and a commit's row holds no key but its own. Duplicates are decided from the actor's dedup
//! index: each commit under a key has one entry, naming its position, a fingerprint of the three and its time and
//! what it settled, on every view of every log, whatever the seed's faults do.
use super::accounts::{
    LogView, Rule, Script, Writes, alice, bob, body_of, money, plain, request_of, script_then_faults,
};
use crate::Ending;
use temper_kernel::commit::{CommitKey, CommitRecord, MoveReply, MoveRequest};
use temper_kernel::dedup::Settled;
use temper_sim::{Failure, Request, Schedule};

const ACCOUNT: &str = "kept";
const OTHER: &str = "kept-too";
/// How many keys write one record here.
const KEYS: u64 = 40;
/// How far a commit's row may grow as a balance grows, in bytes: the balance's own, and no key.
const ROW_GROWS_BY: usize = 16;

fn text_of(key: &CommitKey) -> Option<&str> {
    match key {
        CommitKey::Caller(key) => Some(key),
        CommitKey::Kernel(_) => None,
    }
}

/// Every commit holds what it is compared by, and its entry says the same.
fn holds_what_a_repeat_is_compared_by(view: &LogView, commit: &CommitRecord) -> Result<(), String> {
    let here = view.at(commit);
    if commit.params_digest.is_empty() {
        return Err(format!("{here}: its commit keeps no digest of its params"));
    }
    let Some(entry) = view.entry(&commit.key) else {
        return Err(format!(
            "{here}: the dedup index has no entry for its key {:?}",
            commit.key
        ));
    };
    if entry.position != commit.position || entry.time != commit.commit_time || entry.fingerprint.is_empty() {
        return Err(format!("{here}: its index entry says {entry:?}"));
    }
    let settled = match &commit.refused {
        Some(reason) => Settled::Refused(reason.clone()),
        None => Settled::Applied,
    };
    if entry.settled != settled {
        return Err(format!(
            "{here}: it settled {settled:?}, and its index entry says {:?}",
            entry.settled
        ));
    }
    Ok(())
}

#[derive(Debug, Default)]
struct KeptInTheCommit {
    writes: Writes,
}
impl Rule for KeptInTheCommit {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        for (commit, row) in view.commits.iter().zip(&view.rows) {
            holds_what_a_repeat_is_compared_by(view, commit)?;
            let earlier = view
                .commits
                .iter()
                .take_while(|earlier| earlier.position < commit.position);
            for other in earlier.filter_map(|earlier| text_of(&earlier.key)) {
                if row.windows(other.len()).any(|window| window == other.as_bytes()) {
                    return Err(format!(
                        "{}: its row holds the key {other:?} of an earlier commit",
                        view.at(commit)
                    ));
                }
            }
            let Some(key) = text_of(&commit.key) else {
                continue;
            };
            for record in &commit.written {
                if format!("{:?}", record.fields).contains(key) {
                    return Err(format!(
                        "{}: {} holds its key {key:?}",
                        view.at(commit),
                        record.record.as_str()
                    ));
                }
            }
        }
        if view.index.len() != view.commits.len() {
            return Err(format!(
                "{} on node {} has {} commits and {} index entries",
                view.actor,
                view.node,
                view.commits.len(),
                view.index.len()
            ));
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.writes.next(rng, |_, made| {
            request_of(&money("Deposit", ACCOUNT, &format!("seed-key-{made:05}"), 1))
        }))
    }
}

fn key_of(number: u64) -> String {
    format!("kept-key-{number:05}")
}

fn script(run: &mut Script<'_, KeptInTheCommit>) -> Result<(), Failure> {
    for account in [ACCOUNT, OTHER] {
        let open = body_of(&plain("Open", account, "kept-key-open"));
        run.expect("a first move", (1, account), &open, &MoveReply::Applied { position: 0 })?;
    }
    for number in 1..=KEYS {
        let body = body_of(&money("Deposit", ACCOUNT, &key_of(number), 1));
        run.expect(
            "a deposit",
            (1, ACCOUNT),
            &body,
            &MoveReply::Applied { position: number },
        )?;
    }
    let log = run.log(ACCOUNT)?;
    let (first, last) = (log.commits.get(1), log.commits.last());
    let (Some(first), Some(last)) = (first, last) else {
        return Err(run.failed(format!("{KEYS} deposits left {} commits", log.commits.len())));
    };
    let fields = |commit: &CommitRecord| commit.written.iter().map(|record| record.fields.len()).sum::<usize>();
    run.require(fields(first) == fields(last), || {
        format!(
            "a record went from {} fields to {} over {KEYS} keys",
            fields(first),
            fields(last)
        )
    })?;
    let (first_row, last_row) = (&log.rows[1], &log.rows[log.rows.len() - 1]);
    run.require(last_row.len() <= first_row.len() + ROW_GROWS_BY, || {
        format!(
            "a commit's row grew from {} bytes to {} over {KEYS} keys",
            first_row.len(),
            last_row.len()
        )
    })?;

    // What a digest and a fingerprint read: the same params, another action, another principal.
    let with_bob = |request: MoveRequest| MoveRequest {
        principal: bob(),
        ..request
    };
    let bodies = [
        money("Deposit", OTHER, "same-1", 5),
        money("Deposit", OTHER, "same-2", 5),
        money("Deposit", OTHER, "other-params", 6),
        money("Withdraw", OTHER, "other-action", 5),
        with_bob(money("Deposit", OTHER, "other-principal", 5)),
    ];
    for (request, position) in bodies.iter().zip(1..) {
        let applied = MoveReply::Applied { position };
        run.expect("a write of its own", (1, OTHER), &body_of(request), &applied)?;
    }
    let log = run.log(OTHER)?;
    let digest = |position| log.commit_at(position).map(|commit| &commit.params_digest);
    let print = |key: &str| {
        log.entry(&CommitKey::Caller(key.to_owned()))
            .map(|entry| &entry.fingerprint)
    };
    run.require(digest(1) == digest(2) && digest(1) == digest(5), || {
        "the same params left another digest".to_owned()
    })?;
    run.require(digest(1) != digest(3), || {
        "other params left the same digest".to_owned()
    })?;
    let same = print("same-1") == print("same-2");
    let other_action = print("same-1") != print("other-action");
    let other_principal = print("same-1") != print("other-principal");
    let other_params = print("same-1") != print("other-params");
    run.require(same && other_action && other_principal && other_params, || {
        format!(
            "a fingerprint reads action, params and principal, and these hold: \
             the same write {same}, another action {other_action}, another principal {other_principal}, \
             other params {other_params}"
        )
    })?;
    let runs_as = log.commit_at(1).map(|commit| commit.principal.clone());
    run.require(runs_as == Some(alice()), || {
        format!("the commit keeps the principal {runs_as:?}")
    })
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, KeptInTheCommit::default(), script)
}
