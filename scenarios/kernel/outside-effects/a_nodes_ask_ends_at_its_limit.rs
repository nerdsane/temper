//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! A node's outside work asks its actor through the transaction, as a real node asks through `Node::ask`: that waits
//! for an ask's end for as long as the ask's limit, and then says a handler may have run, and an answer that comes after
//! reaches no one. The one node that holds a record throughout asks the start of an effect's attempt while its disk
//! writes nothing for longer than that limit, so the start's commit, and its answer, come only after it. By the limit
//! the work has heard that the ask may have run, and the answer that came later never reaches it: the start's ask ends
//! once, and the work never asks the end of that attempt, as a step with its go-ahead would, unless it has asked to start
//! that attempt again first.
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use temper_kernel::effects::EffectAsk;
use temper_sim::outside::Turn;
use temper_sim::{ASK_HEARD_WITHIN_MS, Event, NodeView, Request, Scenario, Schedule, Step, World};

use super::world::{Going, Ledger, ONCE, REACHES_WITHIN_MS, Run, charge_target, done_answer, holds, pay};
use crate::Ending;

const RECORD: &str = "slow";
/// How long the holder's disk writes nothing once the start is asked: past the ask's limit, with room to spare.
const DISK_STALLS_MS: u64 = ASK_HEARD_WITHIN_MS + 5_000;
/// How long time passes once the disk writes again, for the start's late answer to come.
const AFTER_MS: u64 = 30_000;
const TICK_MS: u64 = 1_000;

/// How one ask of the outside work ended, as its asker heard it, and how long after it was asked.
#[derive(Clone)]
enum Ended {
    Answered(u64),
    NotAnswered { may_have_run: bool, after_ms: u64 },
}

/// How these ends went, in words.
fn said(ended: &[Ended]) -> String {
    if ended.is_empty() {
        return "with nothing heard".to_owned();
    }
    let each = ended.iter().map(|one| match one {
        Ended::Answered(after_ms) => format!("answered {after_ms} ms after it was asked"),
        Ended::NotAnswered { may_have_run, after_ms } => {
            format!("not answered {after_ms} ms after it was asked, may have run: {may_have_run}")
        }
    });
    each.collect::<Vec<_>>().join("; ")
}

/// What the outside work has asked of the record, on the run's clock.
#[derive(Default)]
struct Asks {
    /// The start's ask: its body, when it was asked, the node that held the record then, and its attempt.
    start: Option<(Vec<u8>, u64, Option<u64>, u32)>,
    /// How each ask of the start ended, each end heard, the first and any after it.
    start_ended: Vec<Ended>,
    /// How many asks the work made of the record once the start's ask had ended.
    asked_after: usize,
    /// The work asked to start that attempt again since, as a holder that never heard its start's answer may.
    begun_again: bool,
    /// The first end of that start's attempt the work asked with no start of it asked again since: only a step that had
    /// its go-ahead asks it, so the late answer reached it.
    leaked: Option<String>,
}

/// The world's ledger, which hears and judges everything as in every other script here, and beside it what the outside
/// work asked and heard.
struct Timing<'a> {
    ledger: &'a mut Ledger,
    asks: Arc<Mutex<Asks>>,
}

fn held(asks: &Mutex<Asks>) -> MutexGuard<'_, Asks> {
    asks.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Timing<'_> {
    fn note(&self, event: &Event, world: &World<'_>) {
        let mut asks = held(&self.asks);
        let now = world.elapsed_ms();
        match event {
            Event::Called { actor, body } if actor == RECORD => {
                let Ok(asked) = EffectAsk::from_bytes(body) else {
                    return;
                };
                if !asks.start_ended.is_empty() {
                    let begun = asks.start.as_ref().map(|(.., attempt)| *attempt);
                    asks.asked_after += 1;
                    match &asked {
                        EffectAsk::Begin { attempt, .. } if Some(*attempt) == begun => asks.begun_again = true,
                        EffectAsk::End { attempt, .. }
                            if Some(*attempt) == begun && !asks.begun_again && asks.leaked.is_none() =>
                        {
                            asks.leaked = Some(format!("{asked:?}"));
                        }
                        _ => {}
                    }
                }
                if let EffectAsk::Begin { attempt, .. } = asked
                    && asks.start.is_none()
                {
                    let nodes = world.nodes();
                    let holder = nodes.iter().find(|node| node.actors().iter().any(|one| one == RECORD));
                    asks.start = Some((body.clone(), now, holder.map(NodeView::id), attempt));
                }
            }
            Event::Answered { body, .. } | Event::NotAnswered { body, .. } => {
                let Some(at) = asks
                    .start
                    .as_ref()
                    .filter(|(start, ..)| start == body)
                    .map(|(_, at, ..)| *at)
                else {
                    return;
                };
                let after_ms = now.saturating_sub(at);
                let ended = match event {
                    Event::NotAnswered { may_have_run, .. } => Ended::NotAnswered {
                        may_have_run: *may_have_run,
                        after_ms,
                    },
                    _ => Ended::Answered(after_ms),
                };
                asks.start_ended.push(ended);
            }
            _ => {}
        }
    }
}

impl Scenario for Timing<'_> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.ledger.next_request(rng)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.note(event, world);
        self.ledger.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.ledger.in_node(node)
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.ledger.across_nodes(world)
    }
    fn done(&self, world: &World<'_>) -> bool {
        self.ledger.done(world)
    }
    fn begin_install(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.ledger.begin_install(rng)
    }
    fn installing(&self, world: &World<'_>) -> bool {
        self.ledger.installing(world)
    }
}

/// A step of this node's disk: a piece of disk work, or its result reaching the engine.
fn of_the_disk(step: &Step, of: Option<u64>) -> bool {
    match (step, of) {
        (Step::Work(node, _) | Step::Report(node, _), Some(of)) => *node == of,
        (Step::Work(..) | Step::Report(..), None) => true,
        _ => false,
    }
}

fn script(run: &mut Run) -> Going<()> {
    run.script(ONCE, &charge_target(), vec![Turn::Answer(done_answer())]);
    let asks = Arc::new(Mutex::new(Asks::default()));
    run.send_only(&pay(ONCE), RECORD, "slow-1")?;
    // Time passes a second at a time, every disk writing as it does, until the outside work asks the start. From that
    // step on, the disk of the node that holds the record writes nothing.
    let mut waited = 0;
    while held(&asks).start.is_none() {
        holds(waited < REACHES_WITHIN_MS, || {
            format!("after {waited} ms the outside work had not asked the start of the effect's attempt")
        })?;
        let up = run.up();
        let seen = Arc::clone(&asks);
        let stalled = move |step: &Step| {
            held(&seen)
                .start
                .as_ref()
                .is_some_and(|(_, _, on, _)| of_the_disk(step, *on))
        };
        let mut timing = Timing {
            ledger: &mut run.ledger,
            asks: Arc::clone(&asks),
        };
        run.sim.pass_where(TICK_MS, |step| !stalled(step), &up, &mut timing)?;
        waited += TICK_MS;
    }
    let (asked_at, holder) = held(&asks)
        .start
        .as_ref()
        .map_or((0, None), |(_, at, on, _)| (*at, *on));
    let deaths = run.sim.deaths();
    let mut left = asked_at
        .saturating_add(DISK_STALLS_MS)
        .saturating_sub(run.sim.world().elapsed_ms());
    while left > 0 {
        let by = left.min(TICK_MS);
        left -= by;
        let up = run.up();
        let mut timing = Timing {
            ledger: &mut run.ledger,
            asks: Arc::clone(&asks),
        };
        run.sim
            .pass_where(by, |step| !of_the_disk(step, holder), &up, &mut timing)?;
    }
    let ended = held(&asks).start_ended.clone();
    holds(
        matches!(ended.as_slice(), [Ended::NotAnswered { may_have_run: true, after_ms }] if *after_ms >= ASK_HEARD_WITHIN_MS),
        || {
            format!(
                "after {DISK_STALLS_MS} ms of its holder's disk writing nothing, the outside work's ask of the start had \
                 ended {}, where a real node's ask ends may-have-run at its limit of {ASK_HEARD_WITHIN_MS} ms",
                said(&ended)
            )
        },
    )?;
    let up = run.up();
    let mut timing = Timing {
        ledger: &mut run.ledger,
        asks: Arc::clone(&asks),
    };
    run.sim.pass_where(AFTER_MS, |_| true, &up, &mut timing)?;
    let ended = held(&asks).start_ended.clone();
    holds(ended.len() == 1, || {
        format!(
            "the outside work's ask of the start ended {}, so an answer reached it after its limit",
            said(&ended)
        )
    })?;
    let (asked_after, leaked) = {
        let asks = held(&asks);
        (asks.asked_after, asks.leaked.clone())
    };
    holds(asked_after > 0, || {
        format!("after its ask of the start ended may-have-run, the outside work asked nothing more of {RECORD}")
    })?;
    holds(leaked.is_none(), || {
        format!(
            "after its ask of the start ended may-have-run, the outside work asked {leaked:?} of {RECORD} with no start of \
             that attempt asked again: it went on as if the start's late answer had reached it"
        )
    })?;
    holds(run.sim.deaths() == deaths && holder.is_some(), || {
        format!(
            "{} nodes went down, or no node held {RECORD} when the start was asked ({holder:?}), so one node did not \
             hold the record throughout",
            run.sim.deaths().saturating_sub(deaths)
        )
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
