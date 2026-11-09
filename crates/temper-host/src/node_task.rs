//! What a node runs off any handler to carry its actors' outside effects out (S-WORK-07, S-DOOR-12): one pass at a
//! time per actor it holds, each asking its actor through the seam and doing what the answer says.
//!
//! Nothing is kept here that matters: what comes next is in the actor's log, and the machine reads it in the
//! transaction each ask runs in. The gated reply to a start is the go-ahead, so a pass sends only what its own node
//! journaled, once. A pass that loses its way, since its actor moved or an ask found no holder, ends, and the actor's
//! wake-up behind pending work starts another on whichever node holds it by then (S-WORK-01).
//!
//! A slow destination delays only its own: a pass waits on its own call, and every pass of this node takes its turn.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::task::Context;

use temper_egress::effects::{DoorCall, DoorCalling, attempt_heard, status_heard};
use temper_ir::limits::{Count, EFFECT_JOURNAL_ASKS, Milliseconds};
use temper_ir::values::{Name, Value};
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

/// One actor's work on this node: the pass going, and the epoch of what was heard since it began.
struct Going {
    pass: Pin<Box<dyn Future<Output = ()> + Send>>,
    heard_since: Option<u64>,
}

/// A node's outside work. It dies with its node, and what its passes left in the logs is what the next one reads.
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

    fn pass_of(&self, actor: &str, epoch: u64) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        let (seam, actor) = (self.seam.clone(), actor.to_owned());
        Box::pin(async move { one_pass(&seam, &actor, epoch).await })
    }

    /// A commit of this actor, which this node holds under this epoch, is confirmed (section 0's way for a node-local
    /// task to hear each commit). Its pass looks at what that left when it next can.
    pub fn heard(&mut self, actor: &str, epoch: u64) {
        if let Some(going) = self.going.get_mut(actor) {
            going.heard_since = Some(epoch);
            return;
        }
        let pass = self.pass_of(actor, epoch);
        self.going.insert(
            actor.to_owned(),
            Going {
                pass,
                heard_since: None,
            },
        );
    }

    /// Moves every pass as far as it goes. A pass that ends with more heard since it began goes again.
    pub fn turn(&mut self, cx: &mut Context<'_>) {
        let actors: Vec<String> = self.going.keys().cloned().collect();
        for actor in actors {
            let Some(going) = self.going.get_mut(&actor) else {
                continue;
            };
            if going.pass.as_mut().poll(cx).is_pending() {
                continue;
            }
            let heard = going.heard_since.take();
            self.going.remove(&actor);
            if let Some(epoch) = heard {
                self.heard(&actor, epoch);
            }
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

/// Takes this actor's effects as far as they go now: only ever one step of one effect at a time.
async fn one_pass(seam: &dyn NodeSeam, actor: &str, epoch: u64) {
    loop {
        let Ok(body) = EffectAsk::Next.to_bytes() else {
            return;
        };
        let Ok(said) = seam.ask(actor, body).await else {
            return;
        };
        let Ok(answer) = Working::from_bytes(&said) else {
            return;
        };
        // Another holder answered, so what comes next is not this node's to do.
        if answer.epoch != epoch {
            return;
        }
        seam.keep_loaded(actor, !matches!(answer.work, EffectWork::Idle));
        let went = match answer.work {
            EffectWork::Idle | EffectWork::Later => return,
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
        };
        if went.is_err() {
            return;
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
