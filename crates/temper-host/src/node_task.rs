//! What a node runs off any handler to carry its actors' outside effects out (S-WORK-07, S-DOOR-12): for each actor it
//! holds, a look at what comes next, and one step at a time per record, each asking its actor through the seam and
//! doing what the answer says.
//!
//! Nothing is kept here that matters: what comes next is in the actor's log, and the machine reads it in the
//! transaction each ask runs in. The gated reply to a start is the go-ahead, so a step sends only what its own node
//! journaled, once. Work that loses its way, since its actor moved or an ask found no holder, ends, and the actor's
//! wake-up behind pending work starts another look on whichever node holds it by then (S-WORK-01).
//!
//! A slow destination delays only its own: a record's step waits on its own call, while the actor's other records
//! take theirs, and every actor of this node takes its turn.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use temper_egress::effects::{DoorCall, DoorCalling, attempt_heard, status_heard};
use temper_ir::kinds::door::Door;
use temper_ir::limits::{Count, EFFECT_JOURNAL_ASKS, Milliseconds};
use temper_ir::values::{Name, Value};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::effects::{AttemptHeard, EffectAsk, EffectWork, GoAhead, Working};
use temper_kernel::module_call::ModuleEnded;

/// An ask that found no answer. What it did is not known, so nothing reads it as having happened or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AskFailed;

/// An ask still under way.
pub type Asking<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, AskFailed>> + Send + 'a>>;
/// A wait still under way.
pub type Waiting<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
/// A module call still under way, which comes to how it ended and what it ran.
pub type Running<'a> = Pin<Box<dyn Future<Output = (ModuleEnded, Count)> + Send + 'a>>;

/// What a node's outside work needs of the node it runs on. Each is at the I/O boundary.
pub trait NodeSeam: Send + Sync {
    /// Asks any actor, held here or not, through the transaction, and gets its reply past the gate (section 0's way
    /// for a node-local task to ask).
    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Asking<'a>;
    /// Ends this long from now, on this node's clock.
    fn after(&self, wait: Milliseconds) -> Waiting<'_>;
    /// Randomness for a backoff's jitter, which the core takes as input (C-02).
    fn random(&self) -> u64;
    /// This node keeps this actor loaded, or stops doing so, however long it is idle. It unloads an actor only when nothing
    /// is pending but its armings (S-CLUSTER-06), which only this work knows of what it carries out.
    fn keep_loaded(&self, actor: &str, keep: bool);
    /// Runs a call through the door its node's calls go out by, where its destination's deadline can still end the wait
    /// for it, starting when first asked how it is going, so what has no time left never leaves. A network whose steps
    /// hold their thread needs a thread of its own for this.
    fn send(&self, call: DoorCall) -> DoorCalling<'_>;
    /// Runs one call of this actor's app's module on what its asking commit stored, in a fresh instance, inside its limits
    /// (S-MODULE-04, S-MODULE-05, S-MODULE-09). A call can take as long as its deadline, so a node whose handlers it would hold
    /// up runs it on a thread of its own.
    fn run_module<'a>(&'a self, actor: &'a str, module: &'a Name, input: &'a Value) -> Running<'a>;
}

/// One step of one record's effect under way. A step that loses its way ends, and the next look finds where that
/// effect stands.
type Step = Pin<Box<dyn Future<Output = Result<Vec<u8>, AskFailed>> + Send>>;
/// A look at what comes next, under way.
type Look = Pin<Box<dyn Future<Output = Option<Working>> + Send>>;

/// One actor's work on this node: the look under way, if one is, and the step under way of each record, by its id.
struct Going {
    /// The epoch this node holds the actor under, as last heard.
    epoch: u64,
    look: Option<Look>,
    /// A commit was heard, or a step ended, since the look under way began, so another follows it.
    again: bool,
    steps: BTreeMap<String, Step>,
}

/// A node's outside work. It dies with its node, and what its steps left in the logs is what the next look reads.
pub struct NodeWork<S> {
    seam: S,
    going: BTreeMap<String, Going>,
}

impl<S: NodeSeam + Clone + 'static> NodeWork<S> {
    pub fn new(seam: S) -> Self {
        Self {
            seam,
            going: BTreeMap::new(),
        }
    }

    fn look_of(&self, actor: &str) -> Look {
        let (seam, actor) = (self.seam.clone(), actor.to_owned());
        Box::pin(async move {
            let body = EffectAsk::Next.to_bytes().ok()?;
            let said = seam.ask(&actor, body).await.ok()?;
            Working::from_bytes(&said).ok()
        })
    }

    fn step_of(&self, actor: &str, work: EffectWork, epoch: u64) -> Step {
        let (seam, actor) = (self.seam.clone(), actor.to_owned());
        Box::pin(async move { one_step(&seam, &actor, work, epoch).await })
    }

    /// A commit of this actor, which this node holds under this epoch, is confirmed (section 0's way for a node-local
    /// task to hear each commit). A look at what that left starts when it next can.
    pub fn heard(&mut self, actor: &str, epoch: u64) {
        let going = self.going.entry(actor.to_owned()).or_insert_with(|| Going {
            epoch,
            look: None,
            again: false,
            steps: BTreeMap::new(),
        });
        going.epoch = epoch;
        going.again = true;
    }

    /// Moves every look and step as far as it goes. A record whose step ends, or an actor heard of since its look
    /// began, is looked at again, and an actor with nothing under way is done with here.
    pub fn turn(&mut self, cx: &mut Context<'_>) {
        let actors: Vec<String> = self.going.keys().cloned().collect();
        for actor in actors {
            let Some(mut going) = self.going.remove(&actor) else {
                continue;
            };
            loop {
                let before = going.steps.len();
                going.steps.retain(|_, step| step.as_mut().poll(cx).is_pending());
                going.again |= going.steps.len() != before;
                let mut moved = false;
                if let Some(look) = going.look.as_mut()
                    && let Poll::Ready(answer) = look.as_mut().poll(cx)
                {
                    going.look = None;
                    moved = true;
                    // Another holder answered, so what comes next is not this node's to do. A look that found no answer
                    // says nothing of what is pending, so nothing here keeps the actor loaded on its word: the wake-up
                    // behind what is pending brings it back, and the next commit heard looks again.
                    match answer.filter(|working| working.epoch == going.epoch) {
                        Some(working) => {
                            self.seam.keep_loaded(&actor, !working.slots.is_empty());
                            self.start_steps(&actor, &mut going, working);
                        }
                        None => self.seam.keep_loaded(&actor, false),
                    }
                }
                if going.look.is_none() && going.again {
                    going.again = false;
                    going.look = Some(self.look_of(&actor));
                    moved = true;
                }
                if !moved {
                    break;
                }
            }
            if going.look.is_some() || !going.steps.is_empty() {
                self.going.insert(actor, going);
            }
        }
    }

    /// Starts what each record of this answer needs, unless it waits for its time or a step of that record is under
    /// way here, whose start is this node's own and no other's to close.
    fn start_steps(&self, actor: &str, going: &mut Going, working: Working) {
        for (record, work) in working.slots {
            let record = String::from(record.as_str());
            if matches!(work, EffectWork::Later) || going.steps.contains_key(&record) {
                continue;
            }
            going.steps.insert(record, self.step_of(actor, work, working.epoch));
        }
    }
}

/// One app's outside work on a node: every name of it starts with its prefix.
struct AppsWork<S> {
    prefix: String,
    /// Its control actor, whose commits are its log's: no record's effect rides them.
    control: String,
    work: NodeWork<S>,
}

/// A node's outside work, app by app (S-WORK-07): what a node's program runs off its handlers, and the simulator runs on
/// each of its nodes. Only an app that declares a destination or a module can ask anything of the outside, so only such
/// an app has work here, each over a seam of its own, which reaches only that app's doors. Each commit this node confirms
/// goes to the work of the app its actor is of, unless it is that app's control actor's, and every app's work then takes
/// its turn.
pub struct OutsideWork<S> {
    apps: Vec<AppsWork<S>>,
}

/// Whether an app that declares these doors, and has modules or none, has outside work on a node: a destination to call
/// or a module to run. One that has neither can ask nothing, so its commits cost nothing there.
#[must_use]
pub fn asks_outside(doors: &[Door], has_modules: bool) -> bool {
    has_modules || doors.iter().any(|door| matches!(door, Door::Destination(..)))
}

impl<S: NodeSeam + Clone + 'static> OutsideWork<S> {
    /// The work of each of these apps, by its key prefix, each over its own seam. An app [`asks_outside`] says has nothing
    /// to ask should not be among them.
    pub fn new(apps: impl IntoIterator<Item = (String, S)>) -> Self {
        let apps = apps
            .into_iter()
            .map(|(prefix, seam)| AppsWork {
                control: format!("{prefix}{CONTROL_ACTOR}"),
                work: NodeWork::new(seam),
                prefix,
            })
            .collect();
        Self { apps }
    }

    /// This node holds this actor, by the name the runtime holds it under, under this epoch, and a commit of it is
    /// confirmed. Its app's work hears it, if its app has any and it is not that app's control actor.
    pub fn heard(&mut self, actor: &str, epoch: u64) {
        let its_app = self.apps.iter_mut().find(|app| actor.starts_with(&app.prefix));
        if let Some(app) = its_app.filter(|app| actor != app.control) {
            app.work.heard(actor, epoch);
        }
    }

    /// Every app's work moves as far as it goes.
    pub fn turn(&mut self, cx: &mut Context<'_>) {
        for app in &mut self.apps {
            app.work.turn(cx);
        }
    }
}

/// Asks, and tries again what must get through if it can. An attempt whose end never gets through ends unknown, by
/// whichever holder comes to look.
async fn ask_again(seam: &dyn NodeSeam, actor: &str, asked: &EffectAsk) -> Result<Vec<u8>, AskFailed> {
    let body = asked.to_bytes().map_err(|_| AskFailed)?;
    let mut tries = 1_u64;
    loop {
        let said = seam.ask(actor, body.clone()).await;
        tries = tries.saturating_add(1);
        if said.is_ok() || EFFECT_JOURNAL_ASKS.within(Count(tries)).is_err() {
            return said;
        }
    }
}

/// Takes one step of one record's work: closes a start no task here is running, begins an attempt, asks a status
/// query, or runs a module call.
async fn one_step(seam: &dyn NodeSeam, actor: &str, work: EffectWork, epoch: u64) -> Result<Vec<u8>, AskFailed> {
    match work {
        EffectWork::Later => Ok(Vec::new()),
        EffectWork::Close { key, attempt } => close(seam, actor, key, (attempt, epoch)).await,
        EffectWork::Begin { key, attempt } => attempt_once(seam, actor, key, (attempt, epoch)).await,
        EffectWork::Query {
            key,
            attempt,
            destination,
            path,
            deadline,
        } => {
            let call = DoorCall::of_status(&destination, (&path, &key));
            let done = status_heard(seam.send(call), seam.after(deadline)).await;
            let asked = EffectAsk::Queried {
                key,
                attempt,
                done,
                jitter: seam.random(),
            };
            ask_again(seam, actor, &asked).await
        }
        EffectWork::RunModule { key, module, input } => {
            let (ended, instructions) = seam.run_module(actor, &module, &input).await;
            let asked = EffectAsk::ModuleEnded {
                key,
                module,
                ended,
                instructions,
            };
            ask_again(seam, actor, &asked).await
        }
    }
}

/// A start no task here is running, which ends unknown.
async fn close(
    seam: &dyn NodeSeam,
    actor: &str,
    key: String,
    (attempt, epoch): (u32, u64),
) -> Result<Vec<u8>, AskFailed> {
    let asked = EffectAsk::Close {
        key,
        attempt,
        epoch,
        jitter: seam.random(),
    };
    ask_again(seam, actor, &asked).await
}

/// Journals a start, and on its go-ahead sends that attempt, once, and journals how it ended.
async fn attempt_once(
    seam: &dyn NodeSeam,
    actor: &str,
    key: String,
    (attempt, epoch): (u32, u64),
) -> Result<Vec<u8>, AskFailed> {
    let asked = EffectAsk::Begin {
        key: key.clone(),
        attempt,
        epoch,
    };
    let body = asked.to_bytes().map_err(|_| AskFailed)?;
    let said = seam.ask(actor, body).await?;
    let GoAhead::Send {
        destination,
        request,
        refused_path,
        deadline,
    } = GoAhead::from_bytes(&said).map_err(|_| AskFailed)?
    else {
        return Ok(Vec::new());
    };
    let heard = match DoorCall::of_attempt((&destination, &request), &key) {
        Some(call) => attempt_heard(seam.send(call), refused_path.as_ref(), seam.after(deadline)).await,
        None => AttemptHeard::Failed,
    };
    let ended = EffectAsk::End {
        key,
        attempt,
        heard,
        jitter: seam.random(),
    };
    ask_again(seam, actor, &ended).await
}
