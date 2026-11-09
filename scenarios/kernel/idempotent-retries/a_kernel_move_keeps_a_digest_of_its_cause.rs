//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A move the kernel makes on its own carries a key of the same kind as a follow-on's, a fixed-size digest of its
//! cause, so asked for the same cause again it answers its first receipt and commits nothing, and another cause is
//! another key. Under the seed's faults no log holds one cause twice.
use super::accounts::{LogView, Rule, Script, Writes, body_of, kernel_key_bytes, plain, script_then_faults};
use crate::Ending;
use temper_kernel::commit::{CommitCause, CommitKey, KernelCause, KernelMove, MoveReply};
use temper_sim::{Failure, Request, Schedule};

const ACCOUNT: &str = "booked";
const ACCOUNTS: [&str; 2] = ["booked", "booked-too"];

fn book(cause: KernelCause) -> Vec<u8> {
    KernelMove { cause }.to_bytes()
}

#[derive(Debug, Default)]
struct OneCommitPerCause {
    writes: Writes,
}
impl Rule for OneCommitPerCause {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        for commit in &view.commits {
            if !matches!(commit.cause, CommitCause::Kernel(_)) {
                continue;
            }
            let CommitKey::Kernel(digest) = &commit.key else {
                return Err(format!("{}: a kernel's commit keeps {:?}", view.at(commit), commit.key));
            };
            if digest.len() != kernel_key_bytes() {
                return Err(format!(
                    "{}: a kernel's commit keeps a key of {} bytes",
                    view.at(commit),
                    digest.len()
                ));
            }
        }
        view.one_commit_per_key()
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.writes.next(rng, |rng, made| Request {
            actor: ACCOUNTS[rng.choose(ACCOUNTS.len())].to_owned(),
            body: book(KernelCause::Period { period: made }),
        }))
    }
}

fn script(run: &mut Script<'_, OneCommitPerCause>) -> Result<(), Failure> {
    for account in ACCOUNTS {
        let open = body_of(&plain("Open", account, "open"));
        run.expect("a first move", (1, account), &open, &MoveReply::Applied { position: 0 })?;
    }
    let booked = book(KernelCause::Move { position: 0 });
    run.expect(
        "a kernel's commit",
        (1, ACCOUNT),
        &booked,
        &MoveReply::Applied { position: 1 },
    )?;
    let another = book(KernelCause::Period { period: 7 });
    run.expect(
        "a kernel's commit for another cause",
        (1, ACCOUNT),
        &another,
        &MoveReply::Applied { position: 2 },
    )?;
    run.expect(
        "the first cause again",
        (2, ACCOUNT),
        &booked,
        &MoveReply::Replayed { position: 1 },
    )?;
    run.expect(
        "the second cause again",
        (3, ACCOUNT),
        &another,
        &MoveReply::Replayed { position: 2 },
    )?;
    let log = run.log(ACCOUNT)?;
    let key = |position| log.commit_at(position).map(|commit| &commit.key);
    run.require(log.commits.len() == 3 && key(1) != key(2), || {
        format!("two causes, each asked twice, left {:?}", log.commits)
    })
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, OneCommitPerCause::default(), script)
}
