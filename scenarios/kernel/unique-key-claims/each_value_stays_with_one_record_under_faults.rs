//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! Creates and renames from many callers, over few values, under the seed's faults but for a full disk, each through
//! its task, whose asks a node's death can cut off and whose caller may retry under the same key or be gone. On every
//! view of every log: a slot has one claim at a time, one bound stays held, a commit that gives a value carries a
//! claim its actor has not abandoned, a registry actor's rows and every actor's name hold no personal value. After the
//! faults end, at most one record holds each value, every record's claim is in its holder's log, every release has its
//! abandon and no record carrying it, and two creates of a new value still make one record (U-1, U-3, U-4).
use super::accounts::{Accounts, Checks, Going, Run, ended, name, register, rename};
use crate::Ending;
use temper_kernel::claims::{ClaimedMove, TaskStep};
use temper_kernel::commit::MoveReply;
use temper_kernel::outcome::ReadRequest;
use temper_sim::{Event, Failure, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, World};

const ACCOUNTS: [&str; 4] = ["acct0", "acct1", "acct2", "acct3"];
const EMAILS: [&str; 3] = ["u0@f", "u1@f", "u2@f"];
const STEPS: usize = 3_000;
/// How many tasks go at once.
const AT_ONCE: usize = 3;
/// How long a caller waits for a task before it is gone, and the task with it.
const CALLER_WAITS_MS: u64 = 60_000;
/// How many times a look at the logs tries for an answer from every actor at once.
const READ_ROUNDS: usize = 8;

/// A task of the workload, and its ask.
#[derive(Debug)]
struct Asking {
    task: ClaimedMove,
    actor: String,
    body: Vec<u8>,
    /// When it may go, and whether it went.
    not_before_ms: u64,
    sent: bool,
    began_ms: u64,
}

#[derive(Debug, Default)]
struct UnderFaults {
    checks: Checks,
    tasks: Vec<Asking>,
    next_key: u64,
    now_ms: u64,
}

impl UnderFaults {
    fn draw(&mut self, rng: &mut Schedule) -> Result<Asking, String> {
        self.next_key += 1;
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let email = EMAILS[rng.choose(EMAILS.len())];
        self.checks.emails.insert(email.to_owned());
        let key = format!("work-{}", self.next_key);
        let request = if rng.choose(2) == 0 {
            register(account, &key, email)
        } else {
            rename(account, &key, email)
        };
        let (task, step) = ClaimedMove::start(account, request, self.next_key)
            .map_err(|why| format!("a task did not start: {why:?}"))?;
        let TaskStep::Ask { actor, body, after_ms } = step else {
            return Err(format!("a task's first step was {step:?}"));
        };
        Ok(Asking {
            task,
            actor,
            body,
            not_before_ms: self.now_ms + after_ms,
            sent: false,
            began_ms: self.now_ms,
        })
    }

    /// The tasks hear how what they asked ended, and each goes on or is done.
    fn deliver(&mut self) -> Result<(), String> {
        for (actor, body, reply) in self.checks.take_all_ended() {
            let at = self
                .tasks
                .iter()
                .position(|one| one.sent && one.actor == actor && one.body == body);
            let Some(at) = at else {
                continue;
            };
            let asking = &mut self.tasks[at];
            let next = match reply {
                Some(reply) => asking
                    .task
                    .heard(&reply)
                    .map_err(|why| format!("a task could not read a reply: {why:?}"))?,
                None => asking.task.not_heard(),
            };
            match next {
                TaskStep::Ask { actor, body, after_ms } => {
                    asking.actor = actor;
                    asking.body = body;
                    asking.not_before_ms = self.now_ms + after_ms;
                    asking.sent = false;
                }
                TaskStep::Answer(_) | TaskStep::NoAnswer => {
                    self.tasks.remove(at);
                }
            }
        }
        let now_ms = self.now_ms;
        self.tasks
            .retain(|one| now_ms.saturating_sub(one.began_ms) < CALLER_WAITS_MS);
        Ok(())
    }
}

impl Scenario for UnderFaults {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.tasks.len() < AT_ONCE {
            // A draw that can't start is said by the task's own first ask, which never leaves.
            if let Ok(asking) = self.draw(rng) {
                self.tasks.push(asking);
            }
        }
        let now_ms = self.now_ms;
        let ready = self
            .tasks
            .iter_mut()
            .find(|one| !one.sent && one.not_before_ms <= now_ms)?;
        ready.sent = true;
        Some(Request {
            actor: ready.actor.clone(),
            body: ready.body.clone(),
        })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.now_ms = world.elapsed_ms();
        self.checks.heard(event, world)?;
        self.deliver()
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.checks.in_node(node)
    }
}

pub fn run(seed: u64) -> Ending {
    // The seed's faults, but for a full disk, as the timers' scenarios run. A claim's wake-up is a due timer, and a
    // due timer on a full disk spends no retry and runs again with no time passing, so a drive through it never ends.
    let on = Options::default().faults.into_iter();
    let options = Options {
        steps: STEPS,
        faults: on.filter(|kind| *kind != FaultKind::DiskFull).collect(),
        ..Options::default()
    };
    let mut under = UnderFaults {
        checks: Checks::watching(),
        ..UnderFaults::default()
    };
    let mut sim = match Sim::<Accounts>::start(seed, options, &mut under) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    if let Err(failure) = sim.run(&mut under).and_then(|()| sim.quiet(&mut under)) {
        return ended(&sim, Some(failure));
    }
    let mut run = Run::over(sim, under.checks, seed);
    let went = after_the_faults(&mut run);
    ended(&run.sim, went.err())
}

/// A read of this id, as its bytes.
fn read_of(run: &Run, id: &str) -> Result<Vec<u8>, Failure> {
    let read = ReadRequest {
        record: name("Account"),
        id: temper_ir::values::OpaqueId::new(id.to_owned()),
        principal: super::accounts::person("a-person"),
    };
    read.to_bytes()
        .or_else(|why| run.stop(format!("a read's form: {why:?}")))
}

/// A read brings an actor back to its holder, past the fence, so the logs read after it are the real ones, and an
/// actor no node has loaded has no log to read. A node may stop, and stays stopped through a mere passing of time, so
/// each round asks from one node and the next from another, with what stopped replaced between them, until every actor
/// and the registry have answered in one round.
fn all_read(run: &mut Run, actors: &[String]) -> Result<bool, Failure> {
    let mut asks = vec![(super::accounts::the_registry(), read_of(run, "nobody")?)];
    for actor in actors {
        asks.push((actor.clone(), read_of(run, actor)?));
    }
    for round in 0..READ_ROUNDS {
        let up = run.up();
        let mut answered = true;
        for (actor, bytes) in &asks {
            answered &= run.call(up[round % up.len()], actor, bytes)?.is_some();
        }
        if answered {
            return Ok(true);
        }
        run.sim.quiet(&mut run.checks)?;
    }
    Ok(false)
}

fn after_the_faults(run: &mut Run) -> Result<(), Failure> {
    let (left, right) = ("left", "right");
    let mut actors: Vec<String> = ACCOUNTS.iter().map(|one| (*one).to_owned()).collect();
    actors.extend([left.to_owned(), right.to_owned()]);
    if all_read(run, &actors)? {
        run.logs_hold(&actors)?;
    }

    let (task, step) = run.start(left, register(left, "left-key", "fresh@f"))?;
    let one = Going { from: 1, task, step };
    let (task, step) = run.start(right, register(right, "right-key", "fresh@f"))?;
    let other = Going { from: 2, task, step };
    let replies = run.race(vec![one, other])?;
    let commits = replies
        .iter()
        .filter(|reply| matches!(reply, Some(MoveReply::Applied { .. })))
        .count();
    if commits > 1 {
        return run.stop(format!("two creates of one value both committed: {replies:?}"));
    }
    if all_read(run, &actors)? {
        run.logs_hold(&actors)?;
    }
    Ok(())
}
