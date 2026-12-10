//! Where each actor's take-up on this node spends its time, said on stderr one line per stage (v2's own patch,
//! decision 188): how long it waited in the load queue, claimed its owner record (waiting out an old holder's lease
//! among that), fetched its files, ran its start hook (its owner check and first snapshot among that) and its
//! activation hook, waited for its first run, ran it, and had that run's outcome let go past its ownership check.
//! The install and the first snapshot's capture say their own lines from the restore lane, with that lane's wait.
//!
//! The engine decides all of it. This reads, on the core thread, the stage the core holds each actor in after a step,
//! the core's load queue when it has moved, and the outputs the step made, timed by the clock that thread samples for
//! each step anyway. It follows an actor from the first of these that shows it on its way: a message or a load for it,
//! its place in the load queue, or a wake's claim of it (a wake Messaging hands the engine inside its own step, which
//! shows here only once its claim is won). It follows only actors on their way to their first run. A node with nothing
//! loading pays a stage lookup or two for each message it receives; while it loads, one lookup at each step for each
//! actor past the queue (the loads at once, and the actors whose activation hook runs, which hold no load place), and
//! one for each queued actor only when the queue moved.
use std::collections::BTreeMap;
use temperd_execution::core::{Execution, Stage};
use temperd_execution::engine::{Done, Input, Output, Work};
use temperd_messaging::router::Input as Routed;
use temperd_ownership::{Effect, Now};

use crate::said;

/// What this node follows of each actor's take-up.
#[derive(Debug, Default)]
pub(crate) struct TakeUp {
    /// When the step being taken began (monotonic ms).
    now_ms: u64,
    /// Actors on their way to `Ready`, by name.
    loading: BTreeMap<String, Loading>,
    /// Actors `Ready`, whose first run has not had its outcome let go.
    first_run: BTreeMap<String, FirstRun>,
    /// Actors this step had a message, a load or a wake for, to look at once it ends.
    heard: Vec<String>,
    /// How long each of the core's two load lines was at the end of the last step that moved it, and who was at each
    /// end.
    queued: [(usize, Option<String>, Option<String>); 2],
}

/// One actor on its way to `Ready`.
#[derive(Debug)]
struct Loading {
    stage: Stage,
    /// When it came to that stage, and when this node first saw it on its way.
    since_ms: u64,
    first_ms: u64,
    /// When its install or reuse went to the restore lane, once its files are fetched.
    install_ms: Option<u64>,
    /// While its start hook runs: when the owner check answered and what it found, when the hook asked for the app's
    /// pointer, and whether it stored the first snapshot.
    rechecked: Option<(u64, bool)>,
    pointer_ms: Option<u64>,
    snapshot_stored: Option<bool>,
    /// Its first run, if that started in the step that made it ready.
    started: Option<u64>,
}

/// One actor `Ready`, until its first run's outcome is let go.
#[derive(Debug)]
struct FirstRun {
    first_ms: u64,
    since_ms: u64,
    part: Part,
}

#[derive(Debug, PartialEq, Eq)]
enum Part {
    Waiting,
    Running(u64),
    /// The run returned, and its outcome waits for its ownership check: under this ticket once its commit holds it.
    Held(Option<u64>),
}

const fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Waiting => "waiting",
        Stage::Claiming => "claiming",
        Stage::Restoring => "restoring",
        Stage::Starting => "starting",
        Stage::Building => "building",
        Stage::Ready => "ready",
        Stage::Rebuilding => "rebuilding",
        Stage::Closing => "closing",
    }
}

/// Says one take-up line.
fn say(actor: &str, words: std::fmt::Arguments<'_>) {
    said::line(format_args!("take-up {actor} {words}"));
}

impl TakeUp {
    /// A step begins, at this time, on this input.
    pub(crate) fn begin(&mut self, now: Now, input: &Routed, execution: &Execution) {
        self.now_ms = now.mono_ms;
        let Routed::Engine(input) = input else {
            return;
        };
        match input {
            Input::Receive(message) => self.heard_of(&message.actor, execution),
            Input::Load { actor } | Input::LoadToRead { actor } | Input::Wake { actor, .. } => {
                self.heard_of(actor, execution)
            }
            Input::Done(Done::Returned { work, .. }) => {
                let Some(actor) = execution.work_owner(*work) else {
                    return;
                };
                if let Some(run) = self.first_run.get_mut(actor)
                    && run.part == Part::Running(*work)
                {
                    say(
                        actor,
                        format_args!("first-run {}ms", self.now_ms.saturating_sub(run.since_ms)),
                    );
                    run.part = Part::Held(None);
                    run.since_ms = self.now_ms;
                }
            }
            _ => {}
        }
    }

    /// Messaging handed this actor a message in this step.
    pub(crate) fn received(&mut self, actor: &str, execution: &Execution) {
        self.heard_of(actor, execution);
    }

    /// Something for this actor came: look at it once the step ends, unless it is ready, as most are, or followed.
    fn heard_of(&mut self, actor: &str, execution: &Execution) {
        if execution.stage(actor) != Some(Stage::Ready)
            && !self.loading.contains_key(actor)
            && !self.first_run.contains_key(actor)
        {
            self.heard.push(actor.to_owned());
        }
    }

    /// Whether this actor is on its way to `Ready` here.
    pub(crate) fn loading(&self, actor: &str) -> bool {
        self.loading.contains_key(actor)
    }

    /// The step made this output.
    pub(crate) fn saw(&mut self, output: &Output) {
        let now = self.now_ms;
        match output {
            Output::Work(Work::Install { activation, .. } | Work::Reuse { activation, .. }) => {
                if let Some(loading) = self.loading.get_mut(&activation.actor) {
                    say(
                        &activation.actor,
                        format_args!("fetch {}ms", now.saturating_sub(loading.since_ms)),
                    );
                    loading.install_ms = Some(now);
                }
            }
            Output::Work(
                Work::Start {
                    work, activation, ..
                }
                | Work::StartTimer {
                    work, activation, ..
                }
                | Work::StartLibrary {
                    work, activation, ..
                },
            ) => {
                if let Some(loading) = self.loading.get_mut(&activation.actor) {
                    loading.started = loading.started.or(Some(*work));
                } else if let Some(run) = self.first_run.get_mut(&activation.actor) {
                    match run.part {
                        Part::Waiting => {
                            say(
                                &activation.actor,
                                format_args!(
                                    "first-run-wait {}ms",
                                    now.saturating_sub(run.since_ms)
                                ),
                            );
                            run.part = Part::Running(*work);
                            run.since_ms = now;
                        }
                        // Its commit held no ticket (nothing was due, or it rolled back), so no release follows it.
                        // One that holds a ticket waits for that ticket's release, as the next run may start first.
                        Part::Held(None) => {
                            say(
                                &activation.actor,
                                format_args!(
                                    "first-release none before its next run {}ms later, taken up in {}ms",
                                    now.saturating_sub(run.since_ms),
                                    now.saturating_sub(run.first_ms)
                                ),
                            );
                            self.first_run.remove(&activation.actor);
                        }
                        Part::Held(Some(_)) | Part::Running(_) => {}
                    }
                }
            }
            Output::PointerWanted { activation, .. } => {
                if let Some(loading) = self.loading.get_mut(&activation.actor) {
                    loading.pointer_ms = loading.pointer_ms.or(Some(now));
                }
            }
            Output::StartHook {
                activation,
                snapshot_stored,
                ..
            } => {
                if let Some(loading) = self.loading.get_mut(&activation.actor) {
                    loading.snapshot_stored = Some(*snapshot_stored);
                }
            }
            Output::WakeTaken { actor } => self.heard.push(actor.clone()),
            Output::Owner(Effect::LeaseReady) => {
                said::line(format_args!(
                    "take-up: this node's lease is ready, so loads start"
                ));
            }
            Output::Owner(Effect::Rechecked {
                activation,
                still_owner,
                ..
            }) => {
                if let Some(loading) = self.loading.get_mut(&activation.actor) {
                    loading.rechecked = loading.rechecked.or(Some((now, *still_owner)));
                }
            }
            Output::Held {
                activation, ticket, ..
            } => {
                if let Some(run) = self.first_run.get_mut(&activation.actor)
                    && run.part == Part::Held(None)
                {
                    run.part = Part::Held(Some(*ticket));
                }
            }
            Output::Owner(Effect::Release {
                activation,
                replies,
                ..
            }) => {
                if let Some(run) = self.first_run.get(&activation.actor)
                    && let Part::Held(Some(ticket)) = run.part
                    && replies.contains(&ticket)
                {
                    say(
                        &activation.actor,
                        format_args!(
                            "first-release {}ms, taken up in {}ms",
                            now.saturating_sub(run.since_ms),
                            now.saturating_sub(run.first_ms)
                        ),
                    );
                    self.first_run.remove(&activation.actor);
                }
            }
            Output::Owner(
                Effect::Evicted(activation)
                | Effect::HandedOff(activation)
                | Effect::Lost(activation),
            ) => self.let_go(&activation.actor),
            Output::Owner(Effect::Unload { actor, .. }) => self.let_go(actor),
            _ => {}
        }
    }

    fn let_go(&mut self, actor: &str) {
        if let Some(run) = self.first_run.remove(actor) {
            say(
                actor,
                format_args!(
                    "let go {}ms after it was first seen, before its first run's outcome",
                    self.now_ms.saturating_sub(run.first_ms)
                ),
            );
        }
    }

    /// The step has ended: says each stage an actor it follows has left, and follows each actor it heard of that is on
    /// its way to `Ready`.
    pub(crate) fn end(&mut self, execution: &Execution) {
        let now = self.now_ms;
        // Each load line takes from its front and adds at its back, so a step that moved one changed its length or an
        // end.
        let mut queue_moved = false;
        for (seen, line) in self.queued.iter_mut().zip(execution.queued()) {
            let ends = (line.clone().next(), line.clone().next_back());
            if line.len() == seen.0 && ends.0 == seen.1.as_deref() && ends.1 == seen.2.as_deref() {
                continue;
            }
            queue_moved = true;
            *seen = (
                line.len(),
                ends.0.map(str::to_owned),
                ends.1.map(str::to_owned),
            );
            // A line adds only at its back, so what it holds that is not followed yet is its tail.
            let tail = line.rev().take_while(|a| !self.loading.contains_key(*a));
            self.heard.extend(tail.map(str::to_owned));
        }
        let mut heard = std::mem::take(&mut self.heard);
        for actor in heard.drain(..) {
            if self.loading.contains_key(&actor) || self.first_run.contains_key(&actor) {
                continue;
            }
            if let Some(
                stage @ (Stage::Waiting
                | Stage::Claiming
                | Stage::Restoring
                | Stage::Starting
                | Stage::Building),
            ) = execution.stage(&actor)
            {
                self.loading.insert(
                    actor,
                    Loading {
                        stage,
                        since_ms: now,
                        first_ms: now,
                        install_ms: None,
                        rechecked: None,
                        pointer_ms: None,
                        snapshot_stored: None,
                        started: None,
                    },
                );
            }
        }
        self.heard = heard;
        if self.loading.is_empty() {
            return;
        }
        let mut ready = Vec::new();
        self.loading.retain(|actor, loading| {
            // A queued actor leaves the queue only in a step that moves it.
            if loading.stage == Stage::Waiting && !queue_moved {
                return true;
            }
            let stage = execution.stage(actor);
            if stage == Some(loading.stage) {
                return true;
            }
            loading.say_left(actor, now);
            match stage {
                Some(Stage::Ready) => {
                    ready.push((actor.clone(), loading.first_ms, loading.started));
                    false
                }
                Some(next) if next > loading.stage && next < Stage::Ready => {
                    loading.stage = next;
                    loading.since_ms = now;
                    true
                }
                _ => {
                    say(
                        actor,
                        format_args!(
                            "stopped, {} now, {}ms after it was first seen",
                            stage.map_or("gone", stage_name),
                            now.saturating_sub(loading.first_ms)
                        ),
                    );
                    false
                }
            }
        });
        for (actor, first_ms, started) in ready {
            let part = started.map_or(Part::Waiting, |work| {
                say(&actor, format_args!("first-run-wait 0ms"));
                Part::Running(work)
            });
            self.first_run.insert(
                actor,
                FirstRun {
                    first_ms,
                    since_ms: now,
                    part,
                },
            );
        }
    }
}

impl Loading {
    /// Says how long it spent in the stage it has left.
    fn say_left(&self, actor: &str, now: u64) {
        let took = now.saturating_sub(self.since_ms);
        match self.stage {
            Stage::Waiting => say(actor, format_args!("queued {took}ms")),
            Stage::Claiming => say(actor, format_args!("claim {took}ms")),
            // Its fetch was said as its install left for the restore lane, which says the install.
            Stage::Restoring => {
                if self.install_ms.is_none() {
                    say(actor, format_args!("restore {took}ms, no install"));
                }
            }
            Stage::Starting => {
                let (check, still_owner) =
                    self.rechecked
                        .map_or(("none".to_owned(), None), |(at, still)| {
                            (
                                format!("{}ms", at.saturating_sub(self.since_ms)),
                                Some(still),
                            )
                        });
                let pointer = self.pointer_ms.map_or_else(
                    || "not asked".to_owned(),
                    |at| format!("asked at {}ms", at.saturating_sub(self.since_ms)),
                );
                say(
                    actor,
                    format_args!(
                        "start-hook {took}ms, owner-check answered at {check} (still owner {still_owner:?}), pointer \
                         {pointer}, first snapshot stored {:?}",
                        self.snapshot_stored
                    ),
                );
            }
            Stage::Building => say(actor, format_args!("build {took}ms")),
            Stage::Ready | Stage::Rebuilding | Stage::Closing => {}
        }
    }
}
