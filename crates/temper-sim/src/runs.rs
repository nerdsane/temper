//! What each run's transaction does, read from its database beside it (C-10): what a caller sent, what
//! a commit will leave, what a run sends, and what a failed run's rollback did not undo. It reads, and it
//! changes nothing.
//!
//! A timer's firing is taken from the very table its row is in, so the row can't say a commit set it. So
//! a firing is held against what was seen here: the settings that showed after a rollback, and did not
//! show when that run began.
use crate::{Event, Plant, scenario_name};
use std::collections::{BTreeMap, BTreeSet};
use temper_kernel::Row;
use temperd_dst::exec::Op;
use temperd_dst::exec::SimActor;
use temperd_dst::{Cluster, Step};
use temperd_execution::Firing;
use temperd_execution::engine::{Done, Output as EngineOutput, Work};
use temperd_messaging::router::Output;

/// A run whose transaction is open, by what it began with.
#[derive(Debug)]
struct Open {
    actor: String,
    /// A message's body, if a message started it.
    request: Option<Vec<u8>>,
    /// The client's call that message was sent for, if a client's send made it (`Cluster::call_of_arrival`).
    call: Option<u64>,
    /// What the database showed then, if it could be read: all a rollback can be held against.
    began: Option<Began>,
    sends: Vec<(String, Vec<u8>)>,
}

#[derive(Debug)]
struct Began {
    rows: BTreeSet<Row>,
    timers: BTreeSet<(String, u64)>,
}

#[derive(Debug, Default)]
pub struct Runs {
    /// By node and work.
    open: BTreeMap<(u64, u64), Open>,
    /// By actor, name and generation.
    left_by_failed_runs: BTreeSet<(String, String, u64)>,
    /// Each commit on its way, by node and work: its actor, and the keys its `Committing` read that it writes, until its
    /// report says whether it committed.
    on_its_way: BTreeMap<(u64, u64), OnItsWay>,
}

/// A commit on its way, as its `Committing` read it: its actor, the rows it writes that did not show when its run began,
/// and the client's call its run served, if one did.
type OnItsWay = (String, Vec<Row>, Option<u64>);

fn timers_now<A: SimActor>(cluster: &Cluster<A>, node: u64, actor: &str) -> Option<BTreeSet<(String, u64)>> {
    let rows = cluster.timers_now(node, actor)?;
    Some(rows.into_iter().map(|row| (row.name, row.generation)).collect())
}

impl Runs {
    /// What a failed run left of this firing's setting.
    pub fn a_failed_run_left(&self, actor: &str, firing: &Firing) -> bool {
        let setting = (actor.to_owned(), firing.name.clone(), firing.generation);
        self.left_by_failed_runs.contains(&setting)
    }
    /// What shows before a step runs and not after it: a commit on its way, and what a rollback left
    /// before the next run can begin.
    pub fn before_step<A: SimActor>(&mut self, step: &Step, cluster: &Cluster<A>, plant: Option<Plant>) -> Vec<Event> {
        let event = match *step {
            Step::Send {
                ref actor, ref program, ..
            } => Self::called(actor, program),
            // A commit under a torn read is still a commit: a commit writes, and only reads fail.
            Step::Work(node, work) | Step::TearDiskWork(node, work) => self.committing(node, work, cluster),
            Step::Report(node, work) => match cluster.report_on_its_way(node, work) {
                Some(Done::Returned { sends, .. }) => {
                    if let Some(open) = self.open.get_mut(&(node, work)) {
                        let sent = sends
                            .iter()
                            .map(|message| (scenario_name(&message.to), message.body.clone()));
                        open.sends = sent.collect();
                    }
                    None
                }
                Some(Done::Committed { .. }) if !self.taken_as_failed(node, work, plant) => {
                    self.open.remove(&(node, work));
                    self.committed(node, work)
                }
                Some(Done::Committed { .. } | Done::RolledBack { .. }) => {
                    self.on_its_way.remove(&(node, work));
                    self.rolled_back(node, work, cluster)
                }
                _ => None,
            },
            _ => None,
        };
        event.into_iter().collect()
    }
    /// Whether a plant reads this run's commit as a rollback.
    fn taken_as_failed(&self, node: u64, work: u64, plant: Option<Plant>) -> bool {
        match plant {
            Some(Plant::RunsTakenAsFailed) => true,
            Some(Plant::TimerRunsTakenAsFailed) => {
                self.open.get(&(node, work)).is_some_and(|open| open.request.is_none())
            }
            _ => false,
        }
    }
    /// A run has begun when its node says so, with nothing written yet.
    pub fn after_step<A: SimActor>(&mut self, said: &[(u64, Output)], cluster: &Cluster<A>) {
        for (node, output) in said {
            let Output::Engine(EngineOutput::Work(work)) = output else {
                continue;
            };
            let (work, activation, request, call) = match work {
                Work::Start {
                    work,
                    activation,
                    message,
                } => (
                    work,
                    activation,
                    Some(message.body.clone()),
                    cluster.call_of_arrival(*node, message.id),
                ),
                Work::StartTimer { work, activation, .. } | Work::StartLibrary { work, activation, .. } => {
                    (work, activation, None, None)
                }
                _ => continue,
            };
            let actor = &activation.actor;
            let (rows, timers) = (cluster.rows_now(*node, actor, b""), timers_now(cluster, *node, actor));
            let began = rows.zip(timers).map(|(rows, timers)| Began {
                rows: rows.into_iter().collect(),
                timers,
            });
            self.open.insert(
                (*node, *work),
                Open {
                    actor: actor.clone(),
                    request,
                    call,
                    began,
                    sends: vec![],
                },
            );
        }
    }
    /// A caller's message, which any handler that starts on its body may be running.
    fn called(actor: &str, program: &[Op]) -> Option<Event> {
        program.iter().find_map(|op| match op {
            Op::Raw(body) => Some(Event::Called {
                actor: scenario_name(actor),
                body: body.clone(),
            }),
            _ => None,
        })
    }
    fn committing<A: SimActor>(&mut self, node: u64, work: u64, cluster: &Cluster<A>) -> Option<Event> {
        // What an earlier life of this node left under this work's number is no commit of this one.
        self.on_its_way.remove(&(node, work));
        let actor = scenario_name(&cluster.commit_on_its_way(node, work)?.actor);
        let rows = cluster.rows_of_commit_on_its_way(node, work);
        let open = self.open.get(&(node, work));
        let began = open.and_then(|open| open.began.as_ref());
        let made: Vec<Row> = rows
            .iter()
            .flatten()
            .filter(|row| began.is_none_or(|began| !began.rows.contains(*row)))
            .cloned()
            .collect();
        let event = Event::Committing {
            node,
            made: made.iter().map(|(key, _)| key.clone()).collect(),
            rows,
            request: open.and_then(|open| open.request.clone()),
            sends: open.map_or_else(Vec::new, |open| open.sends.clone()),
            actor: actor.clone(),
        };
        self.on_its_way
            .insert((node, work), (actor, made, open.and_then(|open| open.call)));
        Some(event)
    }
    /// A commit its report says committed, as its `Committing` read it (decision 208: an observer hears each commit once,
    /// as it commits, as temperd's audit hears each store operation once, as it is applied). It reads nothing more.
    fn committed(&mut self, node: u64, work: u64) -> Option<Event> {
        let (actor, made, call) = self.on_its_way.remove(&(node, work))?;
        Some(Event::Committed {
            node,
            actor,
            made,
            call,
        })
    }
    /// A run's rollback, as its report says: what it left, if its database read at the run's start and reads now.
    fn rolled_back<A: SimActor>(&mut self, node: u64, work: u64, cluster: &Cluster<A>) -> Option<Event> {
        let open = self.open.remove(&(node, work))?;
        let left = open
            .began
            .as_ref()
            .and_then(|began| self.left_by(&open.actor, began, (node, cluster)));
        Some(Event::RolledBack {
            node,
            left,
            actor: scenario_name(&open.actor),
        })
    }
    /// The keys a failed run's rollback left that did not show, or held something else, when the run began, and each
    /// timer setting it left, if the database reads now.
    fn left_by<A: SimActor>(
        &mut self,
        actor: &str,
        began: &Began,
        (node, cluster): (u64, &Cluster<A>),
    ) -> Option<Vec<String>> {
        let rows = cluster.rows_now(node, actor, b"")?;
        let timers = timers_now(cluster, node, actor)?;
        for (name, generation) in timers.difference(&began.timers) {
            let setting = (actor.to_owned(), name.clone(), *generation);
            self.left_by_failed_runs.insert(setting);
        }
        let left = rows.into_iter().filter(|row| !began.rows.contains(row));
        Some(
            left.map(|(key, _)| String::from_utf8_lossy(&key).into_owned())
                .collect(),
        )
    }
}
