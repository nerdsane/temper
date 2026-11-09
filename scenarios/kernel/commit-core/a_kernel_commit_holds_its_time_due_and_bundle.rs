//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A commit the kernel makes on its own is one such append too, so it holds what any move's commit holds of the
//! actor and of what it ran under: its commit time, the later of its holder's clock and its actor's last commit
//! time; its actor's next due time; the hash of the bundle and the position of the control actor's log it ran
//! under. Here kernel moves mix with armed timers, their fires and clock steps. On every view of every log, no
//! commit has an earlier time than the one before it, every commit names the next due time its log's rows leave,
//! and each kernel commit holds the bundle and control position and leaves nothing a move would.
//!
//! The script makes kernel commits with timers armed, cancelled and fired, on a holder whose clock has stepped
//! back and on a node behind it, and has the next move read the time a kernel commit kept.
//!
//! That a kernel commit runs as the platform, under a key no caller can send, is
//! `kernel_commit_is_one_append_as_the_platform`'s to hold.
use super::fires::{
    ArmedInTheLog, Firing, Heard, Hearing, ask, commits, log_on, script_then_faults, stopped, until_fires,
};
use super::orders::{
    BUNDLE, CONTROL_POSITION, LogRule, LogView, STEPS_UNDER_FAULTS, Watching, Workload, millis, request_of,
};
use crate::Ending;
use temper_ir::values::Time;
use temper_kernel::commit::{CommitCause, CommitRecord, KernelCause, KernelMove, MoveReply};
use temper_sim::{Event, Failure, FaultKind, Options, Request, Schedule, Sim, Step};

const ORDER: &str = "ledgered";
/// An actor with no records of the app, such as a control actor between its deploys.
const BOOKKEEPER: &str = "bookkeeper";
const ORDERS: [&str; 3] = ["k0", "k1", "k2"];
const ACTIONS: [&str; 5] = ["Wait", "Hold", "Release", "Touch", "Reopen"];
/// So far a clock steps back, which stays inside the widest skew a seed can draw.
const STEP_BACK_MS: i64 = 2_000;
/// Time to pass before the script begins, so that a clock stepped back stays above zero.
const RUN_IN_MS: u64 = 5_000;
/// How far a clock goes on between two commits, which is less than a timer takes to come due.
const FURTHER_MS: u64 = 1_000;

#[derive(Debug, Default)]
struct KernelCommitHoldsItsPlace {
    work: Workload,
    heard: Heard,
    next_period: u64,
    /// How many kernel commits have been read, whole.
    read: u64,
}

impl Hearing for KernelCommitHoldsItsPlace {
    fn ears(&mut self) -> &mut Heard {
        &mut self.heard
    }
}

impl LogRule for KernelCommitHoldsItsPlace {
    fn heard(&mut self, event: &Event) {
        self.heard.event(event);
    }
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        self.heard.read(view);
        let mut armed = ArmedInTheLog::default();
        let mut last: Option<&Time> = None;
        for commit in &view.commits {
            let here = || {
                format!(
                    "{} on node {}, {} at position {}",
                    view.actor,
                    view.node,
                    commit.action.as_str(),
                    commit.position
                )
            };
            if let Some(before) = last
                && commit.commit_time < *before
            {
                return Err(format!(
                    "{}: its commit time {} is before the actor's last, {}",
                    here(),
                    millis(&commit.commit_time),
                    millis(before)
                ));
            }
            last = Some(&commit.commit_time);
            armed.follow(commit);
            if commit.next_due.as_ref() != armed.soonest() {
                return Err(format!(
                    "{}: its commit says the actor is next due at {:?}, and its log holds {:?} armed, the soonest at {:?}",
                    here(),
                    commit.next_due.as_ref().map(millis),
                    armed.names(),
                    armed.soonest().map(millis)
                ));
            }
            let CommitCause::Kernel(cause) = commit.cause else {
                continue;
            };
            if commit.bundle != BUNDLE {
                return Err(format!("{}: its commit says it ran under {:?}", here(), commit.bundle));
            }
            if commit.control_position != CONTROL_POSITION {
                return Err(format!(
                    "{}: its commit says it ran at position {} of the control actor's log",
                    here(),
                    commit.control_position
                ));
            }
            // A timer the host gave up on ends in a commit that consumes its arming, which is S-WORK-03's to hold.
            let consumes_an_arming = matches!(cause, KernelCause::GiveUp { .. });
            let leaves_nothing = commit.written.is_empty()
                && commit.follow_ons.is_empty()
                && commit.refused.is_none()
                && (consumes_an_arming || (commit.fired.is_none() && commit.caused_by.is_none()));
            if !leaves_nothing {
                return Err(format!("{}: a bookkeeping commit did something: {commit:?}", here()));
            }
            self.read += 1;
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        if rng.choose(3) == 0 {
            self.next_period += 1;
            let asked = KernelMove {
                cause: KernelCause::Period {
                    period: self.next_period,
                },
            };
            let actor = [BOOKKEEPER, ORDERS[0], ORDERS[1], ORDERS[2]][rng.choose(4)];
            return Some(Request {
                actor: actor.to_owned(),
                body: asked.to_bytes(),
            });
        }
        Some(request_of(&self.work.draw(rng, &ACTIONS, &ORDERS)))
    }
}

type Checks = Watching<KernelCommitHoldsItsPlace>;

/// A kernel commit lands on this actor, through this node, and comes back as the log holds it.
fn books(
    sim: &mut Sim<Firing>,
    checks: &mut Checks,
    seed: u64,
    (node, actor): (u64, &str),
    period: u64,
) -> Result<CommitRecord, Failure> {
    let read_before = checks.rule.read;
    let asked = KernelMove {
        cause: KernelCause::Period { period },
    };
    let reply = ask(sim, checks, seed, (node, actor), &asked.to_bytes())?;
    let position = match MoveReply::from_bytes(&reply) {
        Ok(MoveReply::Applied { position }) => position,
        other => {
            return Err(stopped(
                sim,
                seed,
                format!("a kernel commit on {actor} answered {other:?}"),
            ));
        }
    };
    if checks.rule.read == read_before {
        return Err(stopped(
            sim,
            seed,
            "no view of the log read the kernel's commit".to_owned(),
        ));
    }
    let log = log_on(sim, seed, node, actor)?;
    let found = log.into_iter().find(|commit| commit.position == position);
    found.ok_or_else(|| stopped(sim, seed, format!("{actor}'s log holds no commit at {position}")))
}

/// This kernel commit's time is the one the script knows, since its holder's clock is behind that.
fn kept_time(sim: &Sim<Firing>, seed: u64, commit: &CommitRecord, wanted: &Time) -> Result<(), Failure> {
    if commit.commit_time == *wanted {
        return Ok(());
    }
    Err(stopped(
        sim,
        seed,
        format!(
            "at position {}, under a clock behind the actor's last commit, {}, its time is {}",
            commit.position,
            millis(wanted),
            millis(&commit.commit_time)
        ),
    ))
}

fn script(sim: &mut Sim<Firing>, checks: &mut Checks, seed: u64) -> Result<(), Failure> {
    sim.pass(RUN_IN_MS, &[1, 2, 3], checks)?;

    // Two timers armed, and a kernel commit names the sooner.
    let waited = commits(sim, checks, seed, 1, ("Wait", ORDER, "ledgered-1"))?;
    let log = log_on(sim, seed, 1, ORDER)?;
    let Some(first) = log.iter().find(|commit| commit.position == waited) else {
        return Err(stopped(sim, seed, format!("{ORDER}'s log holds no commit at {waited}")));
    };
    let first = first.commit_time.clone();
    let booked = books(sim, checks, seed, (1, ORDER), 1)?;
    kept_time(sim, seed, &booked, &first)?;

    // The holder's clock steps back: a kernel commit keeps the time, and the next move reads that.
    sim.apply(Step::SkewWall(1, -STEP_BACK_MS), checks)?;
    let booked = books(sim, checks, seed, (1, ORDER), 2)?;
    kept_time(sim, seed, &booked, &first)?;
    commits(sim, checks, seed, 1, ("Touch", ORDER, "ledgered-2"))?;
    let booked = books(sim, checks, seed, (1, ORDER), 3)?;
    kept_time(sim, seed, &booked, &first)?;

    // On an actor with no records and no timers, a commit has its clock's time, and once that clock has gone
    // on, the next follows it.
    let alone = books(sim, checks, seed, (1, BOOKKEEPER), 4)?;
    sim.pass(FURTHER_MS, &[1, 2, 3], checks)?;
    let booked = books(sim, checks, seed, (1, BOOKKEEPER), 5)?;
    let clock = millis(&alone.commit_time) + i128::from(FURTHER_MS);
    if millis(&booked.commit_time) != clock {
        return Err(stopped(
            sim,
            seed,
            format!(
                "the holder's clock passed the actor's last commit and reads {clock}, and a kernel commit's time is {}",
                millis(&booked.commit_time)
            ),
        ));
    }

    // A fire arms one timer and cancels the other, a kernel commit follows what that left, and once the armed
    // timer has fired too, it names none.
    until_fires(sim, checks, seed, &[1, 2, 3], 1)?;
    books(sim, checks, seed, (1, ORDER), 6)?;
    until_fires(sim, checks, seed, &[1, 2, 3], 2)?;
    let booked = books(sim, checks, seed, (1, ORDER), 7)?;
    if booked.next_due.is_some() {
        return Err(stopped(
            sim,
            seed,
            format!(
                "every timer has fired, and a kernel commit says {:?} is next",
                booked.next_due
            ),
        ));
    }

    // Timers armed and cancelled by moves.
    commits(sim, checks, seed, 1, ("Hold", ORDER, "ledgered-3"))?;
    books(sim, checks, seed, (1, ORDER), 8)?;
    commits(sim, checks, seed, 1, ("Release", ORDER, "ledgered-4"))?;
    books(sim, checks, seed, (1, ORDER), 9)?;
    commits(sim, checks, seed, 1, ("Hold", ORDER, "ledgered-5"))?;

    // Node 1's clock is still a step back, so node 2's goes two, to be behind it and inside the skew. The next
    // holder's kernel commit keeps the time and names the timers it inherited.
    sim.apply(Step::SkewWall(2, -2 * STEP_BACK_MS), checks)?;
    let last = log_on(sim, seed, 1, ORDER)?;
    let Some(last) = last.last().map(|commit| commit.commit_time.clone()) else {
        return Err(stopped(sim, seed, format!("{ORDER}'s log is empty")));
    };
    sim.apply(Step::Shutdown(1), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let booked = books(sim, checks, seed, (2, ORDER), 10)?;
    kept_time(sim, seed, &booked, &last)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        rates: vec![
            (FaultKind::ClockSkew, 300),
            (FaultKind::Takeover, 60),
            (FaultKind::CrashRestart, 30),
        ],
        ..Options::default()
    };
    script_then_faults(seed, options, KernelCommitHoldsItsPlace::default(), script)
}
