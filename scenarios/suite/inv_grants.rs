//! A grant's change reaches each move in its window, and no move before it (S-POLICY-04, decision 178). SPEC's words: a
//! node that doesn't hold an app's control actor decides a caller's request under grants at most 10 s behind that log,
//! since it asks again before deciding once 10 s have passed on its own clock since it last asked, and the control
//! actor's holder decides under its own latest commit (DST-FINDINGS 179). A node's clock is off true time by up to the
//! stated skew either way (S-WORK-02), so an observer on the clock with no skew holds a node off the holder to
//! [`WINDOW_MS`]: `GRANTS_ASK_AGAIN` and twice `ALLOWED_CLOCK_SKEW`, inv_door's window, pinned in
//! checks/dst-guards/numbers.txt. So here: a change the client heard committed reaches every move sent more than
//! `WINDOW_MS` after that, on any node, and every move sent after it on the holder; and no move answered before a
//! change was asked for is decided under it.
//!
//! What an observer sees of it: each move the one client heard decided by the policy (`Applied`, its first receipt
//! `Replayed`, or `Refused` with `PolicyRefused`) and each app's control log as nodes serve it. A move is judged at the
//! first look that sees it answered, against the states of its app's control log its deciding node may have decided it
//! under:
//! - from the shortest prefix holding every change of that log the client heard committed before the move was sent, by
//!   more than [`WINDOW_MS`] off the holder: a change answered then was committed no later, and the move was decided no
//!   earlier. Decided on the holder means: the answering node held both the move's actor and the app's control actor at
//!   every look from the first that saw the ask to the one that saw it answered, so it decided the move and held the
//!   control log all the while. Anything else, a repeat's receipt among them, is judged as decided off the holder;
//! - to the log's end as served at that look, by the holder then on the holder, or else by the node holding the control
//!   actor now. The one client asks one thing at a time, so a move answered before a change was asked for was decided
//!   before it was committed, and that change is not in the log yet when the move's answer is first seen.
//!
//! The move holds if the real door, asked as its machine asks it, says what the client heard under some state in that
//! range: lets it through for an applied move or its receipt, refuses it for a refused one. It is asked by production's
//! own code through inv_door's `Asked`: `move_of` of the request the client sent, `asked_first` before its step on the
//! record as its actor's log stood at the position the reply names, and where that lets it through, the step and each
//! write's `PolicyRequest::for_write` through `through_the_door`, under `grants_in` of the prefix. A repeat's receipt
//! (`Replayed`) is judged as its first commit is: that commit came of some ask under the same key, sent no earlier than
//! the client's first ask under it (quiet.rs asks the storm's unanswered asks again under their own keys), and decided
//! before this answer, on a node no observer can name, so off the holder. The refused half judges again what inv_door's
//! refusal side judges; the applied half is this file's own, a grant taken away that stops letting moves through within
//! the window, and one given that lets nothing through before it was committed.
//!
//! What it takes up and can't judge, it counts (`Reached::unjudged`) rather than passes over: a move whose app or reply
//! doesn't read, one whose actor's log holds a record other than the move's own (a guard's read of it is the kernel's
//! own, as for inv_door), one whose logs as served lack what its reply names, one whose control log as served is
//! shorter than the changes the client heard committed before it was sent (that log is behind, and a state the move was
//! decided under may be missing from it), and one whose log the node that should serve it doesn't, or serves through a
//! read that failed for the storm's own disk fault there (`Observed::log`). A log no node holds at the look is read
//! from no node's copy: unjudged if the bucket holds any of its changes, since the copies up may be short of what the
//! holder that went had, and empty if it holds none, as an app's whose control actor never committed. It takes up no
//! ask whose body is no move (a read), no other refusal, and no ask with no answer: none of them is a decision of the
//! policy's that an observer sees. Nothing yet asks a floor of what it judged at a run's end, which the storm's phases
//! have no hook for.
//!
//! It names no SPEC promise in `covers` yet: the storm's apps read no grant and give or take none, so every state of a
//! control log answers alike and nothing here can fail on the window (run/unit-notes/dst-pathologies.md, rows FR-1 and
//! FR-2 for the storm). Its plant, a grants change not followed (`FollowedGrants::heard` adopting only a life's first
//! answer, run/logs/feat-rework/a-grants-change-not-followed.patch), waits outside plants/ until the storm gives and
//! takes grants. Once it does, expect reds from open cases of DST-FINDINGS 181 and 179 too, true ones against SPEC's
//! words: a move decided by its actor's holder, whose grants only requests that come in at its own door refresh; an ask
//! with no answer, which leaves a node on its older grants for another `GRANTS_ASK_AGAIN`; on the control actor's
//! holder, an ask before a request that finds no answer (179's case 2), and a node that took the control actor over and
//! has confirmed no commit of it in this life, which asks only on 181's 10 s (179's case 6).
//!
//! Known gaps, beside inv_door's own (its fold of a log, `now` taken at the look): a change whose ask was never
//! answered, committed and adopted by the deciding node, and not yet in the log its holder at the look serves (a holder
//! that took it over and has not restored it yet, or lost it with its disk), is judged as if it never was; and a log a
//! node serves is read as it stands at the look, so a change written again otherwise after such a loss is judged by
//! what was written later.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use super::inv_door::{Asked, WINDOW_MS, heard_committed};
use super::invariant::{Broken, Heard, Invariant, Observed, SpecId};

use temper_kernel::commit::{CommitRecord, MoveReply, MoveRequest, RefusedFor};
use temper_kernel::control::{CONTROL_ACTOR, grants_in};
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Event;

/// The SPEC IDs this invariant covers: none until its plant is caught within the gate's seeds (the doc above).
pub const fn covers() -> &'static [SpecId] {
    &[]
}

/// The actors each node held at one look, by their runtime names.
type HeldAt = BTreeMap<u64, BTreeSet<String>>;

/// How many moves a look judged, by what the client heard of each, and how many it took up and could not judge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reached {
    pub applied: u64,
    pub refused: u64,
    pub unjudged: u64,
}

/// What this keeps between looks, each by the clock with no skew.
#[derive(Debug, Default)]
struct Watched {
    /// How many of the client's finished asks have been looked at.
    looked: usize,
    /// For each ask, by its place among the client's: the time of the last look before any look saw it, which it was
    /// sent no earlier than.
    sent_after: Vec<u64>,
    /// For each finished ask looked at: the time of the look that first saw it end, which it ended no later than.
    ended_by: Vec<u64>,
    /// For each ask: the nodes that held its actor, and those that held both it and its app's control actor, at every
    /// look from the first that saw it going on; `None` before any look did.
    steady: Vec<Option<Steady>>,
    /// The time of the last look.
    last: Option<u64>,
    judged: Reached,
}

/// The nodes that held an ask's actor at every look so far, and those that held its app's control actor too.
#[derive(Clone, Debug, Default)]
struct Steady {
    actor: BTreeSet<u64>,
    both: BTreeSet<u64>,
}

impl Steady {
    /// What each node holds now, kept to the nodes that held it at every look before.
    fn now(held: &HeldAt, actor: &str, before: Option<&Self>) -> Self {
        let actor_now = holders(held, actor);
        let both_now: BTreeSet<u64> = control_of(actor)
            .map(|control| holders(held, &control).intersection(&actor_now).copied().collect())
            .unwrap_or_default();
        match before {
            None => Self {
                actor: actor_now,
                both: both_now,
            },
            Some(before) => Self {
                actor: before.actor.intersection(&actor_now).copied().collect(),
                both: before.both.intersection(&both_now).copied().collect(),
            },
        }
    }
}

/// The nodes that hold this actor.
fn holders(held: &HeldAt, actor: &str) -> BTreeSet<u64> {
    let holding = held.iter().filter(|(_, actors)| actors.contains(actor));
    holding.map(|(node, _)| *node).collect()
}

/// The runtime name of this actor's app's control actor, if the actor is of an app.
fn control_of(actor: &str) -> Option<String> {
    let Ok(RunningScope::Actor(actor)) = mint_running(actor) else {
        return None;
    };
    Some(format!("{}{CONTROL_ACTOR}", actor.app().app_key_prefix()))
}

/// Each change of an app's grants reaches every move of it in its window, and none before it (the doc above).
#[derive(Debug, Default)]
pub struct GrantsReachInTime {
    watched: Mutex<Watched>,
}

impl Invariant for GrantsReachInTime {
    fn name(&self) -> &'static str {
        "grants_reach_in_time"
    }
    fn covers(&self) -> &'static [SpecId] {
        covers()
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let broken = |what: String| Broken {
            invariant: self.name(),
            what,
        };
        let now = seen.wall_ms();
        let holding: HeldAt = seen
            .nodes()
            .into_iter()
            .map(|node| (node, seen.holding(node).into_iter().collect()))
            .collect();
        let mut watched = self
            .watched
            .lock()
            .map_err(|_| broken("a check before this one panicked".to_owned()))?;
        // Before the first look nothing is known of when anything was sent.
        let before = watched.last.unwrap_or_default();
        let heard = seen.heard();
        while watched.sent_after.len() < heard.len() {
            watched.sent_after.push(before);
        }
        while watched.steady.len() < heard.len() {
            watched.steady.push(None);
        }
        for at in watched.looked..heard.len() {
            watched.ended_by.push(now);
            // It was answered before this look, and decided before that.
            if let (Some(one), Some(Some(so_far))) = (heard.get(at), watched.steady.get(at)) {
                let steady = Steady::now(&holding, &one.actor, Some(so_far));
                watched.steady[at] = Some(steady);
            }
            let judged = match heard.get(at).map(|one| taken_up(at, one)) {
                None | Some(TakenUp::No) => continue,
                Some(TakenUp::Unread) => None,
                Some(TakenUp::Yes(decided)) => judge(seen, &decided, &holding, &watched)
                    .map_err(broken)?
                    .then_some(decided.applied),
            };
            let count = match judged {
                Some(true) => &mut watched.judged.applied,
                Some(false) => &mut watched.judged.refused,
                None => &mut watched.judged.unjudged,
            };
            *count = count.saturating_add(1);
        }
        watched.looked = heard.len();
        // The ask going on now, if one is, was sent after the last look, and who holds what is kept for it.
        if let Some(going) = seen.sent().get(heard.len()) {
            if watched.sent_after.len() == heard.len() {
                watched.sent_after.push(before);
            }
            if watched.steady.len() == heard.len() {
                watched.steady.push(None);
            }
            let so_far = watched.steady.get(heard.len()).and_then(Option::as_ref);
            let steady = Steady::now(&holding, &going.actor, so_far);
            watched.steady[heard.len()] = Some(steady);
        }
        watched.last = Some(now);
        Ok(())
    }
}

/// A move its client heard decided by the policy, as it heard it.
struct Decided<'a> {
    /// Its place among the client's asks.
    at: usize,
    /// The node that answered it.
    node: u64,
    actor: &'a str,
    request: MoveRequest,
    /// The last position of the actor's log it was decided on, if the log held any.
    decided_on: Option<u64>,
    /// Let through and committed (applied, or a repeat's first receipt), or refused by the policy.
    applied: bool,
    /// A repeat's first receipt, whose commit came of some ask under the same key.
    replayed: bool,
}

/// What this file makes of one finished ask.
enum TakenUp<'a> {
    /// A move the policy decided, to judge.
    Yes(Box<Decided<'a>>),
    /// Answered as a move, but its reply doesn't read.
    Unread,
    /// No decision of the policy's an observer sees: an ask with no answer, a read, or a refusal for another cause.
    No,
}

/// This ask, if it is a move its client heard committed, or refused by the policy.
fn taken_up(at: usize, heard: &Heard) -> TakenUp<'_> {
    let Some(Event::Answered { node, reply, .. }) = &heard.ended else {
        return TakenUp::No;
    };
    let Ok(request) = MoveRequest::from_bytes(&heard.body) else {
        return TakenUp::No;
    };
    let Ok(said) = MoveReply::reflecting(reply) else {
        return TakenUp::Unread;
    };
    let (applied, replayed, decided_on) = match said {
        (MoveReply::Applied { position }, _) => (true, false, position.checked_sub(1)),
        (MoveReply::Replayed { position }, _) => (true, true, position.checked_sub(1)),
        (
            MoveReply::Refused {
                reason: RefusedFor::PolicyRefused,
            },
            decided_on,
        ) => (false, false, decided_on),
        // A move that stopped before its key was looked up decided nothing.
        (MoveReply::Refused { .. } | MoveReply::BeforeItsKey { .. }, _) => return TakenUp::No,
    };
    TakenUp::Yes(Box::new(Decided {
        at,
        node: *node,
        actor: &heard.actor,
        request,
        decided_on,
        applied,
        replayed,
    }))
}

/// This node's log of this actor as it serves it, its commits only: `None` if it holds none, or its read failed for the
/// storm's own disk fault there (`Observed::log`).
fn served(seen: &Observed<'_>, node: u64, actor: &str) -> Result<Option<Vec<CommitRecord>>, String> {
    let log = seen.log(node, actor)?;
    Ok(log.map(|log| log.into_iter().map(|(_, commit)| commit).collect()))
}

/// This actor's log as the node holding it now serves it, or with none holding it, empty if the bucket holds none of its
/// changes: `None` if the holder's read gives none, or no node holds a log the bucket does, since a copy another node
/// serves may be short of it.
fn held_log(seen: &Observed<'_>, held_now: &HeldAt, actor: &str) -> Result<Option<Vec<CommitRecord>>, String> {
    if let Some((&node, _)) = held_now.iter().find(|(_, actors)| actors.contains(actor)) {
        return served(seen, node, actor);
    }
    Ok(seen.bucket_files(actor).is_empty().then(Vec::new))
}

/// Whether the move was judged, `false` if it couldn't be; `Err` says what broke.
fn judge(seen: &Observed<'_>, decided: &Decided<'_>, held_now: &HeldAt, watched: &Watched) -> Result<bool, String> {
    let Ok(RunningScope::Actor(actor)) = mint_running(decided.actor) else {
        return Ok(false);
    };
    let (Some(app), Some(control)) = (seen.app_served(decided.actor), control_of(decided.actor)) else {
        return Ok(false);
    };
    // A receipt's commit came of some ask under its key, sent no earlier than the client's first under it.
    let first = if decided.replayed {
        let key = decided.request.key.as_str();
        let under_it = |one: &Heard| {
            one.actor == decided.actor && MoveRequest::from_bytes(&one.body).is_ok_and(|asked| asked.key == key)
        };
        let earliest = seen.heard().iter().position(under_it);
        earliest.unwrap_or(decided.at).min(decided.at)
    } else {
        decided.at
    };
    let Some(&sent_after) = watched.sent_after.get(first) else {
        return Ok(false);
    };
    let steady = watched.steady.get(decided.at).cloned().flatten().unwrap_or_default();
    let decided_here = !decided.replayed && steady.actor.contains(&decided.node);
    let on_the_holder = decided_here && steady.both.contains(&decided.node);
    let (control_log, window) = if on_the_holder {
        (served(seen, decided.node, &control)?, None)
    } else {
        (held_log(seen, held_now, &control)?, Some(WINDOW_MS))
    };
    let Some(control_log) = control_log else {
        return Ok(false);
    };
    let heard = seen.heard();
    let least = heard_committed(heard, &control, (first, sent_after, window), &watched.ended_by);
    // Every change the client heard committed before the move was sent, whatever the window: a log shorter than that is
    // behind, so a state the move was decided under may be missing from it.
    let committed = heard_committed(heard, &control, (first, sent_after, None), &watched.ended_by);
    if control_log.len() < committed {
        return Ok(false);
    }
    let record_log = match decided.decided_on {
        None => vec![],
        Some(last) => {
            let log = if decided_here {
                served(seen, decided.node, decided.actor)?
            } else {
                held_log(seen, held_now, decided.actor)?
            };
            match log {
                Some(log) if log.iter().any(|commit| commit.position == last) => {
                    log.into_iter().filter(|commit| commit.position <= last).collect()
                }
                _ => return Ok(false),
            }
        }
    };
    let asked = (&decided.request, decided.decided_on);
    let Some(asked) = Asked::of(app, &actor, asked, &record_log, seen.wall_ms()) else {
        return Ok(false);
    };
    let as_heard = (least..=control_log.len()).any(|end| {
        let grants = AdoptedGrants {
            position: u64::try_from(end).unwrap_or(u64::MAX),
            grants: grants_in(control_log.get(..end).unwrap_or_default()),
        };
        asked.refused_under(grants.authority_at(&asked.one.now)) != decided.applied
    });
    if as_heard {
        return Ok(true);
    }
    let what = if decided.applied {
        "committed, and the real door refuses it"
    } else {
        "refused by the policy, and the real door lets it through"
    };
    let from = match window {
        None => "decided on the control actor's holder, so under every change the client heard committed before it \
                 was sent"
            .to_owned(),
        Some(window) => format!(
            "decided off the control actor's holder, so under every change the client heard committed more than \
             {window} ms before it was sent"
        ),
    };
    Err(format!(
        "{} answered by node {} was {what} ({} by {:?}) under each of the {} states of {control}'s log it may have \
         been decided under: {from}, from position {least} to the end of the {} as served when its answer was first seen",
        decided.actor,
        decided.node,
        decided.request.action.as_str(),
        decided.request.principal,
        control_log.len().saturating_sub(least).saturating_add(1),
        control_log.len(),
    ))
}
