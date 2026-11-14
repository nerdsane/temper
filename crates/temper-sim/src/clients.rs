//! A workload as production sends one: many clients over many records, each asking one thing at a time and
//! asking until it hears.
//!
//! A client lives outside every node. Each attempt goes in by whichever node the seed picks, down the production
//! path, and the node it went in by can die with it. Then, or when it is told its attempt failed, or when it
//! has waited as long as it will, the client asks again under the same key, with the attempt before perhaps
//! still out, until an answer comes back. Only then does it ask something new. So what a seed's faults take
//! is only time, and what a run asks of its nodes keeps coming through them.
//!
//! A move that gives a value of a declared unique key is told what it has to claim first, which is the node-local
//! task's to hear and no caller's (S-COMMIT-04). A client carries that task as a node's shell would, as the action
//! route does, and its checks hear of the task only what it asks: a client that loses an ask of its task begins the
//! ask again under its key, with a new task.
//!
//! [`Asks`] is all a client knows of an app, so scenarios for any app bring their own moves. [`Clients`] is a
//! [`Scenario`] around a scenario's own checks, which hear everything they always did. A workload that wants
//! more done between faults says so in [`crate::Options::work_between_faults`].
use std::collections::BTreeMap;
use std::fmt::Debug;

use crate::{Event, NodeView, Request, Scenario, Schedule, World};
use temper_kernel::claims::{ClaimedMove, TaskStep};
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor};
use temperd_messaging::SendError;

/// What an app's clients ask.
pub trait Asks {
    /// What this client asks next, under this key, which no ask has had. `None` if it has nothing to ask now.
    fn next(&mut self, client: usize, key: &str, rng: &mut Schedule) -> Option<Request>;
    /// This client's ask has its first answer. What comes after that is for the checks to hear.
    fn settled(&mut self, _client: usize, _asked: &Request, _reply: &[u8]) {}
}

/// How the clients behave.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub clients: usize,
    /// How many asks the clients make between them, and then they stop.
    pub asks: u64,
    /// How long a client waits to hear of an attempt before it sends another, with that one still out.
    pub patience_ms: u64,
    /// How long a client waits to ask again once its attempts have all failed. It doubles with each attempt.
    pub first_wait_ms: u64,
    pub most_wait_ms: u64,
}

/// What the clients did, as they saw it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Asks begun, each under a key of its own.
    pub asks: u64,
    /// Attempts sent, repeats included.
    pub attempts: u64,
    /// Asks answered.
    pub answered: u64,
    /// Asks answered on an attempt after the first, so something was lost on the way.
    pub answered_on_a_repeat: u64,
    /// Answers that came to an ask already answered.
    pub late_answers: u64,
    /// Attempts whose caller's node died, or that were told they may have run.
    pub lost: u64,
    /// Attempts told they never ran.
    pub never_ran: u64,
    /// Attempts whose handler failed.
    pub failed: u64,
    /// Attempts sent with another of the same ask still out.
    pub out_of_patience: u64,
}

#[derive(Debug)]
struct Asking {
    request: Request,
    attempts: u32,
    /// Attempts sent and not heard of.
    out: u32,
    /// When the last attempt was sent.
    sent_ms: u64,
    /// Not before this, once it has heard its attempts failed.
    again_ms: u64,
    /// What it was last told of an attempt.
    last_told: Option<String>,
    /// The task of a move that has to claim first, and what that task asks now.
    task: Option<(ClaimedMove, Request)>,
}

impl Asking {
    /// What an attempt asks now.
    fn now(&self) -> &Request {
        self.task.as_ref().map_or(&self.request, |(_, step)| step)
    }

    /// What comes of this reply: nothing if it answers the ask with no task in the way, or else the task's next step.
    fn step_on(&mut self, attempt: u64, reply: &[u8]) -> Option<TaskStep> {
        if let Some((task, _)) = &mut self.task {
            return Some(task_goes_on(task, reply));
        }
        if !names_claims(reply) {
            return None;
        }
        let asked = MoveRequest::from_bytes(&self.request.body).ok()?;
        let (mut task, _) = ClaimedMove::start(&self.request.actor, asked, attempt).ok()?;
        let went_on = task_goes_on(&mut task, reply);
        self.task = Some((task, self.request.clone()));
        Some(went_on)
    }
}

/// A task's next step on this reply. One it can't read leaves it no way on, so its caller hears nothing of it.
fn task_goes_on(task: &mut ClaimedMove, reply: &[u8]) -> TaskStep {
    task.heard(reply).unwrap_or(TaskStep::NoAnswer)
}

/// Is this reply an actor naming what a move has to claim, which no caller hears?
fn names_claims(reply: &[u8]) -> bool {
    matches!(
        MoveReply::reflecting(reply),
        Ok((
            MoveReply::Refused {
                reason: RefusedFor::NeedsClaims { .. }
            },
            _
        ))
    )
}

/// Many clients over an app's moves, around a scenario's checks.
#[derive(Debug)]
pub struct Clients<A, S> {
    shape: Shape,
    asks: A,
    /// The scenario's own checks.
    pub checks: S,
    /// What each client is asking, if anything.
    clients: Vec<Option<Asking>>,
    /// Which client is asking what, by its body.
    asked_by: BTreeMap<Vec<u8>, usize>,
    /// Every ask begun.
    asked: Vec<Request>,
    /// Asks to make again, whatever was heard of them, before anything new.
    again: Vec<Request>,
    /// The run is done once the clients have settled.
    finishing: bool,
    now_ms: u64,
    tally: Tally,
}

impl<A: Asks, S> Clients<A, S> {
    pub fn new(shape: Shape, asks: A, checks: S) -> Self {
        Self {
            shape,
            asks,
            checks,
            clients: (0..shape.clients).map(|_| None).collect(),
            asked_by: BTreeMap::new(),
            asked: vec![],
            again: vec![],
            finishing: false,
            now_ms: 0,
            tally: Tally::default(),
        }
    }

    #[must_use]
    pub const fn tally(&self) -> Tally {
        self.tally
    }

    #[must_use]
    pub const fn asks(&self) -> &A {
        &self.asks
    }

    /// Every ask begun so far, answered or not.
    #[must_use]
    pub fn asked(&self) -> &[Request] {
        &self.asked
    }

    /// The clients make these asks once more, each under the key it has, before anything new.
    pub fn ask_again(&mut self, asks: impl IntoIterator<Item = Request>) {
        self.again.extend(asks);
    }

    /// The clients ask nothing new, and the run is done once they have settled.
    pub fn finish(&mut self) {
        self.shape.asks = self.tally.asks;
        self.finishing = true;
    }

    /// The run is no longer done when the clients settle, so it can go on with them at rest.
    pub const fn go_on(&mut self) {
        self.finishing = false;
    }

    /// No client is waiting to hear, and nothing it was told to ask again is left.
    #[must_use]
    pub fn settled(&self) -> bool {
        self.again.is_empty() && self.clients.iter().all(Option::is_none)
    }

    /// What clients are waiting to hear of, to say in a failure: each ask's actor, how many attempts it has
    /// made and what it was last told.
    #[must_use]
    pub fn waiting(&self) -> Vec<String> {
        let asking = self.clients.iter().flatten();
        asking
            .map(|asking| {
                format!(
                    "{} after {} attempts, {} still out, last told {:?}",
                    asking.request.actor, asking.attempts, asking.out, asking.last_told
                )
            })
            .collect()
    }

    /// The next attempt of an ask already begun, if one is due. A client whose attempts have all ended waits out
    /// its backoff, and one with an attempt out waits out its patience.
    fn next_attempt(&mut self, rng: &mut Schedule) -> Option<Request> {
        let start = rng.choose(self.clients.len().max(1));
        for at in 0..self.clients.len() {
            let at = (start + at) % self.clients.len();
            let Some(asking) = &mut self.clients[at] else {
                continue;
            };
            let due_ms = if asking.out == 0 {
                asking.again_ms
            } else {
                asking.sent_ms + self.shape.patience_ms
            };
            if due_ms <= self.now_ms {
                self.tally.out_of_patience += u64::from(asking.out > 0);
                self.tally.attempts += 1;
                asking.attempts += 1;
                asking.out += 1;
                asking.sent_ms = self.now_ms;
                return Some(asking.now().clone());
            }
        }
        None
    }

    /// A client at rest takes up this ask.
    fn begin(&mut self, at: usize, request: Request) -> Request {
        self.tally.attempts += 1;
        self.asked_by.insert(request.body.clone(), at);
        self.clients[at] = Some(Asking {
            request: request.clone(),
            attempts: 1,
            out: 1,
            sent_ms: self.now_ms,
            again_ms: 0,
            last_told: None,
            task: None,
        });
        request
    }

    /// The first attempt of an ask no client is making, if a client is at rest to make it.
    fn next_ask(&mut self, rng: &mut Schedule) -> Option<Request> {
        let start = rng.choose(self.clients.len().max(1));
        let at = (0..self.clients.len())
            .map(|at| (start + at) % self.clients.len())
            .find(|at| self.clients[*at].is_none())?;
        // An ask a client is making now gets its repeat from that client.
        let asked_by = &self.asked_by;
        self.again.retain(|request| !asked_by.contains_key(&request.body));
        if !self.again.is_empty() {
            let request = self.again.remove(rng.choose(self.again.len()));
            return Some(self.begin(at, request));
        }
        if self.tally.asks >= self.shape.asks {
            return None;
        }
        let key = format!("c{at}-{}", self.tally.asks);
        let request = self.asks.next(at, &key, rng)?;
        self.tally.asks += 1;
        self.asked.push(request.clone());
        Some(self.begin(at, request))
    }

    /// A caller heard how an attempt ended: its reply, or nothing if it failed.
    fn heard_of(&mut self, actor: &str, body: &[u8], reply: Option<&[u8]>, told: Option<&str>) {
        let Some(at) = self.asked_by.get(body).copied() else {
            self.tally.late_answers += u64::from(reply.is_some());
            return;
        };
        let attempt = self.tally.attempts;
        let Some(asking) = &mut self.clients[at] else {
            return;
        };
        asking.out = asking.out.saturating_sub(1);
        asking.last_told = told.map(str::to_owned);
        match reply {
            // A takeover may have aimed it at another actor, which says nothing of the one it asked.
            Some(reply) if actor == asking.now().actor => match asking.step_on(attempt, reply) {
                None => self.answered(at, body, reply),
                Some(TaskStep::Answer(answer)) => match answer.to_bytes(None) {
                    Ok(reply) => self.answered(at, body, &reply),
                    Err(_) => self.lost_its_task(at, body),
                },
                Some(TaskStep::Ask {
                    actor,
                    body: next,
                    after_ms,
                }) => self.task_asks(at, body, Request { actor, body: next }, after_ms),
                Some(TaskStep::NoAnswer) => self.lost_its_task(at, body),
            },
            _ => self.lost_its_task(at, body),
        }
    }

    /// The ask has its answer, and its client is at rest.
    fn answered(&mut self, at: usize, body: &[u8], reply: &[u8]) {
        let Some(asking) = self.clients[at].take() else {
            return;
        };
        self.tally.answered += 1;
        self.tally.answered_on_a_repeat += u64::from(asking.attempts > 1);
        self.asked_by.remove(body);
        self.asks.settled(at, &asking.request, reply);
    }

    /// The client's task asks this next, once this long has passed.
    fn task_asks(&mut self, at: usize, body: &[u8], next: Request, after_ms: u64) {
        self.asked_by.remove(body);
        self.asked_by.insert(next.body.clone(), at);
        let now_ms = self.now_ms;
        let Some(asking) = &mut self.clients[at] else {
            return;
        };
        asking.out = 0;
        asking.again_ms = now_ms + after_ms;
        if let Some((_, step)) = &mut asking.task {
            *step = next;
        }
    }

    /// An attempt ended with nothing to go on, so the client waits, and asks again from the start: a task it had is
    /// lost with its ask, and the next attempt's is a new one.
    fn lost_its_task(&mut self, at: usize, body: &[u8]) {
        let (first_wait_ms, most_wait_ms) = (self.shape.first_wait_ms, self.shape.most_wait_ms);
        let now_ms = self.now_ms;
        let Some(asking) = &mut self.clients[at] else {
            return;
        };
        if asking.task.take().is_some() {
            let first = asking.request.body.clone();
            self.asked_by.remove(body);
            self.asked_by.insert(first, at);
            asking.out = 0;
        }
        let doublings = asking.attempts.saturating_sub(1).min(16);
        let wait_ms = first_wait_ms.saturating_mul(1 << doublings);
        asking.again_ms = now_ms + wait_ms.min(most_wait_ms);
    }
}

impl<A: Asks + Debug, S: Scenario> Scenario for Clients<A, S> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next_attempt(rng).or_else(|| self.next_ask(rng))
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.now_ms = world.elapsed_ms();
        match event {
            Event::Answered { actor, body, reply, .. } => self.heard_of(actor, body, Some(reply), None),
            Event::NotAnswered {
                actor,
                body,
                may_have_run,
                told,
                error,
                ..
            } => {
                let failed = matches!(told, SendError::Handler(_));
                self.tally.failed += u64::from(failed);
                self.tally.lost += u64::from(*may_have_run);
                self.tally.never_ran += u64::from(!failed && !*may_have_run);
                self.heard_of(actor, body, None, Some(error));
            }
            _ => {}
        }
        // What names a move's claims is its task's to hear, and tells a caller nothing of how it went.
        if let Event::Answered { reply, .. } = event
            && names_claims(reply)
        {
            return Ok(());
        }
        self.checks.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.checks.in_node(node)
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.now_ms = world.elapsed_ms();
        self.checks.across_nodes(world)
    }
    fn done(&self, world: &World<'_>) -> bool {
        self.checks.done(world) || (self.finishing && self.settled())
    }
    fn begin_install(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.checks.begin_install(rng)
    }
    fn installing(&self, world: &World<'_>) -> bool {
        self.checks.installing(world)
    }
}
