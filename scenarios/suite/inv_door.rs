//! The door holds: nothing commits that the real door would refuse.
//!
//! After every step, each write of each commit in every node's log of an actor, as that node serves it, is asked again of
//! the app's real door, made as a host makes it (`temper_policy::CedarDoors`), about that write at the commit's position.
//! The request asked is production's own, `PolicyRequest::for_write`, over:
//! - the move the machine builds from the request the client sent, by production's own `move_of`, found by the commit's
//!   caller key among what the client sent, with the principal the commit's row names;
//! - the record as the move found it: its fields as the log last wrote them, or, for a record the move made, as it wrote
//!   them;
//! - the grants of the app's control actor's log. A node decides under the grants it has adopted, which S-POLICY-04 lets
//!   lag that log, and a commit does not say which it had, so a write holds if the door authorizes it under the grants of
//!   some prefix of the log as served, from none of it to all of it, and is broken if it authorizes it under none.
//!
//! What it can't judge, it counts rather than passes over: a write of a commit no request of the client's caused (a
//! timer's fire, a delivery, a message, a module's answer, the kernel's own), or whose request the client's record
//! doesn't hold. `door_holds` says how many of each a look found; nothing yet asks a floor of them at a run's end
//! (`at_the_end` could), so a storm that judges no write is not yet caught (inventory row "inv_door write side's gaps"
//! names it). A log read that fails, whatever failed, is no look at that log, and neither is a log on
//! a disk a fault changed where it lay, nor a node's serving none of it: it is kept, and read again at every later look
//! until it reads, and what it holds is judged then, since what a log was judged at keeps only the commits judged. One still unread at the run's end,
//! after the quiet phase, breaks it (`at_the_end`).
//!
//! It names no SPEC promise in `covers` yet. Its plant (run/logs/triage-t3/the-door-asked-as-a-person.patch: the kernel
//! asks its door of an App's or a stranger's move as a person's) shows it failing on S-POLICY-01's default deny for a
//! request's writes, and on nothing else: not on a commit under an old bundle's door after a deploy (it asks the door of
//! the bundle the commit names), not on S-AUTH-04's other causes, and not on S-POLICY-04, since the storm's apps read
//! no grant and the any-prefix rule above passes a revoked grant. What it covers is named once each is shown.
//!
//! Known gaps: the record as the move found it is this file's fold of the log's written rows, where production's fold
//! also fills a declared field a row lacks with its initial value, so the two differ after a deploy that adds a field
//! (the storm makes none); and grants are taken by `grants_in` at the commit's time, where a node adopts its control
//! actor's answer and filters at its own clock, which differ only for a grant that expires.
//!
//! This asks the door itself again, so it catches a machine, a host or a kernel path that writes what its door would
//! refuse, and not a door that answers wrongly: that is the policy scenarios' to catch.
//!
//! Its refusal side, `RefusalsHold`, asks the same door of each move the client heard refused by the policy, under the
//! states of the app's control log the node that decided it may have decided under (S-POLICY-04): on the control
//! actor's holder every grant change answered before the move was sent, elsewhere every one answered longer ago than
//! that node's window. It catches a node that decides a caller's request under grants older than S-POLICY-04 lets it
//! (DST-FINDINGS 179), which writes nothing for the write side to see.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use super::invariant::{Broken, Heard, Invariant, Observed, Sees, Snapshot, SpecId};

use temper_ir::kinds::App;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::principal::Cause;
use temper_ir::limits::{ALLOWED_CLOCK_SKEW, GRANTS_ASK_AGAIN};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_kernel::commit::{CommitKey, CommitRecord, MoveReply, MoveRequest, RefusedFor, asked_first, move_of};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, grants_in};
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::policy::{Authority, MakesDoors, PolicyAnswer, PolicyDoor, PolicyRequest};
use temper_kernel::read::UnderPolicy;
use temper_kernel::scope::{ActorScope, AppScope, RunningScope, ScopeHandle, mint_running};
use temper_policy::{CedarDoor, CedarDoors};
use temper_sim::Event;
use temper_step::authorized::{NotAuthorized, WriteAsked, through_the_door};
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable, step};

/// The SPEC IDs this invariant covers: none until a plant shows each (the doc above).
pub const fn covers() -> &'static [SpecId] {
    &[]
}

/// One actor's log as one node serves it, by the actor's runtime name.
#[derive(Clone, Copy, Debug)]
pub struct Served<'a> {
    pub node: u64,
    pub actor: &'a str,
    pub log: &'a [CommitRecord],
}

/// The app an actor's commits name, as the storm loaded it, and its control actor's log, as some node serves it.
#[derive(Clone, Copy, Debug)]
pub struct Its<'a> {
    pub app: &'a App,
    pub control_log: &'a [CommitRecord],
}

/// How many writes a look judged, and how many it could not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    pub writes: u64,
    pub unjudged: u64,
}

/// Every write of this log holds at the door, or the first that does not, said. `app_of` gives the app a commit's bundle
/// names, with its control log; `sent` gives the request the client sent under this caller's key. A commit `judged_at`
/// holds at its position, the same row whole, was judged on this node before, so it is only read for what it wrote; a
/// position a node filled again with another commit is judged again. Each commit judged now is kept there.
pub fn door_holds<'a>(
    served: Served<'_>,
    (app_of, sent): (impl Fn(&str) -> Option<Its<'a>>, impl Fn(&str) -> Option<MoveRequest>),
    judged_at: &mut BTreeMap<u64, CommitRecord>,
) -> Result<Judged, String> {
    let RunningScope::Actor(actor) = mint_running(served.actor).map_err(|why| format!("{}: {why:?}", served.actor))?
    else {
        // A tenant's platform log runs no app's door.
        return Ok(Judged::default());
    };
    let serving_in = actor.app();
    // Each record of the actor as the log has written it so far: what a later move of it finds.
    let mut stood: BTreeMap<(Name, OpaqueId), BTreeMap<Name, Value>> = BTreeMap::new();
    // The door of each bundle the log's commits ran under, made once.
    let mut doors: BTreeMap<String, CedarDoor> = BTreeMap::new();
    let mut judged = Judged::default();
    for commit in served.log {
        let mut judge = None;
        let seen_before = judged_at.get(&commit.position) == Some(commit);
        if !seen_before
            && let (Some(Cause::Request), CommitKey::Caller(key), Some(its)) =
                (commit.cause.of_move(), &commit.key, app_of(&commit.bundle))
            && let Some(request) = sent(key).filter(|request| request.action == commit.action)
            && let Some(declared) = its.app.action(&commit.action)
            && let Ok(mut one) = move_of(its.app, &request, declared, Cause::Request, &commit.commit_time)
        {
            // The door is asked of what committed: its principal, as its row has it, beside the request's input.
            one.principal = commit.principal.clone();
            judge = Some((one, its));
        }
        for written in &commit.written {
            let place = (written.record.clone(), written.id.clone());
            let Some((one, its)) = &judge else {
                if !seen_before {
                    judged.unjudged = judged.unjudged.saturating_add(1);
                }
                stood.insert(place, written.fields.clone());
                continue;
            };
            let door = doors
                .entry(commit.bundle.clone())
                .or_insert_with(|| CedarDoors.door_of(its.app, &serving_in));
            let found = stood.get(&place).unwrap_or(&written.fields);
            let asked = WriteAsked {
                one,
                record: &written.record,
                id: &written.id,
                fields: found,
                position: commit.position,
            };
            // The whole log first, which is what a node that has heard it all decides under.
            let mut prefixes = (0..=its.control_log.len()).rev().map(|end| AdoptedGrants {
                position: u64::try_from(end).unwrap_or(u64::MAX),
                grants: grants_in(its.control_log.get(..end).unwrap_or_default()),
            });
            let holds = prefixes.any(|held| {
                let request = PolicyRequest::for_write(&asked, &held.authority_at(&commit.commit_time));
                door.authorize(&request, commit.position).is_ok()
            });
            if !holds {
                return Err(format!(
                    "{} on node {} at position {}: {} by {:?} wrote {} {}, and the real door authorizes that write \
                     there under none of its control log's {} grant states",
                    served.actor,
                    served.node,
                    commit.position,
                    commit.action.as_str(),
                    commit.principal,
                    written.record.as_str(),
                    written.id.as_str(),
                    its.control_log.len().saturating_add(1),
                ));
            }
            judged.writes = judged.writes.saturating_add(1);
            stood.insert(place, written.fields.clone());
        }
        judged_at.insert(commit.position, commit.clone());
    }
    Ok(judged)
}

/// The suite's invariant (run/unit-notes/new-dst-design.md): after every step, every write of every commit on every node's
/// log as it serves it holds at the door. What each node's log has been judged at is kept, so each commit is asked of the
/// door once on each node that serves it.
#[derive(Debug, Default)]
pub struct DoorHolds {
    judged: Mutex<BTreeMap<(u64, String), BTreeMap<u64, CommitRecord>>>,
    /// Each node's log of an actor that a look could not read, with why: read again at every later look until it reads,
    /// and at the run's end it must have.
    unread: Mutex<BTreeMap<(u64, String), String>>,
}

impl Invariant for DoorHolds {
    fn name(&self) -> &'static str {
        "door_holds"
    }
    fn covers(&self) -> &'static [SpecId] {
        covers()
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen).map_err(|what| self.broken(what))
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen).map_err(|what| self.broken(what))?;
        let unread = self
            .unread
            .lock()
            .map_err(|_| self.broken("a check before this one panicked".to_owned()))?;
        match unread.iter().next() {
            Some(((node, actor), why)) => Err(self.broken(format!(
                "{actor} on node {node}: its log never read again before the run's end, so the writes it holds were \
                 never asked of the door: {why} ({} log(s) unread in all)",
                unread.len()
            ))),
            None => Ok(()),
        }
    }
}

impl DoorHolds {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: each log each node holds, and each one a look could not read before, read now and judged where it reads.
    fn look(&self, seen: &dyn Sees) -> Result<(), String> {
        let sent: Vec<MoveRequest> = seen
            .sent()
            .iter()
            .filter_map(|heard| MoveRequest::from_bytes(&heard.body).ok())
            .collect();
        let poisoned = || "a check before this one panicked".to_owned();
        let mut judged = self.judged.lock().map_err(|_| poisoned())?;
        let mut unread = self.unread.lock().map_err(|_| poisoned())?;
        let mut to_read: BTreeSet<(u64, String)> = unread.keys().cloned().collect();
        for node in seen.nodes() {
            to_read.extend(seen.held(node).into_iter().map(|actor| (node, actor)));
        }
        for (node, actor) in to_read {
            if seen.disk_damaged(node) {
                unread.insert((node, actor), damaged(node));
                continue;
            }
            let Ok(RunningScope::Actor(handle)) = mint_running(&actor) else {
                unread.remove(&(node, actor));
                continue;
            };
            // A read that fails, whatever failed, is no look at that log: it waits for a look that reads it.
            let control_log = match control_log_of(seen, &handle) {
                Ok(log) => log,
                Err(why) => {
                    unread.insert((node, actor), why);
                    continue;
                }
            };
            let log = match seen.served_log(node, &actor) {
                Ok(Some(log)) => log,
                // A node serving no log of it now has shown none of what it held: an unread log stays unread.
                Ok(None) => continue,
                Err(why) => {
                    unread.insert((node, actor), why);
                    continue;
                }
            };
            unread.remove(&(node, actor.clone()));
            let log: Vec<CommitRecord> = log.into_iter().map(|(_, commit)| commit).collect();
            let served = Served {
                node,
                actor: &actor,
                log: &log,
            };
            let app_of = |bundle: &str| {
                seen.app_of(bundle).map(|app| Its {
                    app,
                    control_log: &control_log,
                })
            };
            let sent_as = |key: &str| sent.iter().find(|request| request.key == key).cloned();
            let at = judged.entry((node, actor.clone())).or_default();
            door_holds(served, (app_of, sent_as), at)?;
        }
        Ok(())
    }
}

/// Why a node's log is no look at what its commits left: a fault changed its disk where it lay.
fn damaged(node: u64) -> String {
    format!("node {node}'s disk was changed by a fault where it lay, so its rows show nothing of what a commit left")
}

/// The longest log of this actor's app's control actor that any node serves: a node decides under grants it heard from
/// that log, as far as it had come. `Err` if one of them doesn't read now, or lies on a disk a fault damaged, so the
/// longest isn't known.
fn control_log_of(seen: &dyn Sees, actor: &ScopeHandle<ActorScope>) -> Result<Vec<CommitRecord>, String> {
    let app = actor.app().app_key_prefix();
    let is_its_control = |name: &String| {
        matches!(mint_running(name), Ok(RunningScope::Actor(other))
            if other.app().app_key_prefix() == app && other.scope().actor().as_str() == CONTROL_ACTOR)
    };
    let mut longest = Vec::new();
    for node in seen.nodes() {
        for control in seen.held(node).into_iter().filter(is_its_control) {
            if seen.disk_damaged(node) {
                return Err(damaged(node));
            }
            if let Some(log) = seen.served_log(node, &control)?
                && log.len() > longest.len()
            {
                longest = log.into_iter().map(|(_, commit)| commit).collect();
            }
        }
    }
    Ok(longest)
}

/// How long after a grant's change was answered a node that doesn't hold its app's control actor may still decide a
/// caller's request without it, on a clock with no skew (S-POLICY-04, decision 178). That node asks again before it
/// decides once `GRANTS_ASK_AGAIN` has passed on its own clock since it last asked, and a node's clock may run up to the
/// stated skew either side of true time (S-WORK-02), so its own clock can be read back by twice that over the window.
pub(super) const WINDOW_MS: u64 = GRANTS_ASK_AGAIN
    .value()
    .0
    .saturating_add(ALLOWED_CLOCK_SKEW.value().0.saturating_mul(2));

/// The actors each node held at one look, by their runtime names.
type HeldAt = BTreeMap<u64, BTreeSet<String>>;

/// How many refusals a look judged, by which rule, and how many it could not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refusals {
    /// Decided by the node that held the app's control actor, under every grant change answered before it was sent.
    pub on_the_holder: u64,
    /// Decided elsewhere, under every grant change answered longer than [`WINDOW_MS`] before it was sent.
    pub elsewhere: u64,
    pub unjudged: u64,
}

/// What the refusal side keeps between looks, each by the clock with no skew.
#[derive(Debug, Default)]
struct Watched {
    /// How many of the client's finished asks have been looked at.
    looked: usize,
    /// For each ask, by its place among the client's: the time of the last look before any look saw it, which it was
    /// sent no earlier than.
    sent_after: Vec<u64>,
    /// For each finished ask looked at: the time of the look that first saw it end, which it ended no later than.
    ended_by: Vec<u64>,
    /// The time of the last look, and what each node held then.
    last: Option<(u64, HeldAt)>,
    judged: Refusals,
}

/// A refused move, as its client heard it.
struct Refused<'a> {
    /// Its place among the client's asks.
    at: usize,
    /// The node that answered it.
    node: u64,
    actor: &'a str,
    request: MoveRequest,
    /// The last position of the actor's log it was decided on, if the log held any.
    decided_on: Option<u64>,
}

/// The refusal side of the door (S-POLICY-04): each move the one client heard refused by the policy (`PolicyRefused`)
/// is one the real door refuses under some state of its app's control log the deciding node may have decided under.
///
/// Which states those are, from what an observer sees:
/// - Answered by the node that held the app's control actor, and held the move's actor too, so decided there: every
///   grant change whose request the client heard committed before the move was sent, and no state older, since that
///   node gets no window. Held means held at the look before the answer and at the look after, so no takeover between
///   moves the decision to another node.
/// - Decided anywhere else: every change answered more than [`WINDOW_MS`] before the move was sent.
///
/// Each runs to the end of the control log as it is served now, the answering node's own on the holder, and the move
/// holds if the door refuses it under any of them. The move is asked of the door as its machine asks it, by production's
/// own code: `move_of` of the request the client sent, `asked_first` deciding it before its step on the record as its
/// actor's log stood at the position the refusal names, and, where that lets it through, the step and each write's
/// `PolicyRequest::for_write` through `through_the_door`. A refusal of an actor whose log holds another record than the
/// move's own is counted unjudged, since a guard's read of another record can refuse it too and that read is the
/// kernel's own (`guard_may_read`); so is one whose request or app can't be found, or whose logs as served lack what
/// the refusal names.
///
/// Known gaps: the move's `now` is the clock with no skew at the look after its answer, where the deciding node's is
/// its own, which differ only for a grant that expires or a statement that reads the time; the record is this file's
/// fold of its log, as for the write side; and nothing yet asks a floor of what it judged at a run's end.
#[derive(Debug, Default)]
pub struct RefusalsHold {
    watched: Mutex<Watched>,
}

impl Invariant for RefusalsHold {
    fn name(&self) -> &'static str {
        "refusals_hold"
    }
    fn covers(&self) -> &'static [SpecId] {
        refusals_cover()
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
        // Before the first look nothing is known of what anyone held, nor when anything was sent.
        let (before, held_before) = watched.last.clone().unwrap_or_default();
        let heard = seen.heard();
        while watched.sent_after.len() < heard.len() {
            watched.sent_after.push(before);
        }
        for at in watched.looked..heard.len() {
            watched.ended_by.push(now);
            let Some(refused) = heard.get(at).and_then(|one| refused_at(at, one)) else {
                continue;
            };
            let held = (&held_before, &holding);
            match judge(seen, &refused, held, &watched).map_err(broken)? {
                Some(Rule::OnTheHolder) => {
                    watched.judged.on_the_holder = watched.judged.on_the_holder.saturating_add(1)
                }
                Some(Rule::Elsewhere) => watched.judged.elsewhere = watched.judged.elsewhere.saturating_add(1),
                None => watched.judged.unjudged = watched.judged.unjudged.saturating_add(1),
            }
        }
        watched.looked = heard.len();
        // The ask going on now, if one is, was sent after the last look.
        if seen.sent().len() > heard.len() && watched.sent_after.len() == heard.len() {
            watched.sent_after.push(before);
        }
        watched.last = Some((now, holding));
        Ok(())
    }
}

/// The SPEC IDs the refusal side covers: none until its plant is caught within the gate's seeds.
pub const fn refusals_cover() -> &'static [SpecId] {
    &[]
}

/// Which states of the control log a refusal was judged under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    OnTheHolder,
    Elsewhere,
}

/// This ask, if it is a move its client heard refused by the policy.
fn refused_at(at: usize, heard: &Heard) -> Option<Refused<'_>> {
    let Some(Event::Answered { node, reply, .. }) = &heard.ended else {
        return None;
    };
    let (
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        },
        decided_on,
    ) = MoveReply::reflecting(reply).ok()?
    else {
        return None;
    };
    Some(Refused {
        at,
        node: *node,
        actor: &heard.actor,
        request: MoveRequest::from_bytes(&heard.body).ok()?,
        decided_on,
    })
}

/// The refusal judged, by the rule it was judged under, or `None` if it couldn't be; `Err` says what broke.
fn judge(
    seen: &Observed<'_>,
    refused: &Refused<'_>,
    (held_before, held_now): (&HeldAt, &HeldAt),
    watched: &Watched,
) -> Result<Option<Rule>, String> {
    let Ok(RunningScope::Actor(actor)) = mint_running(refused.actor) else {
        return Ok(None);
    };
    let (Some(app), Some(&sent_after)) = (seen.app_served(refused.actor), watched.sent_after.get(refused.at)) else {
        return Ok(None);
    };
    let control = format!("{}{CONTROL_ACTOR}", actor.app().app_key_prefix());
    let holds = |held: &HeldAt, node: u64, what: &str| held.get(&node).is_some_and(|actors| actors.contains(what));
    // The move's actor held by the answering node now, and by no other node at the look before.
    let decided_here = holds(held_now, refused.node, refused.actor)
        && !held_before
            .iter()
            .any(|(other, actors)| *other != refused.node && actors.contains(refused.actor));
    let rule = if decided_here && holds(held_before, refused.node, &control) && holds(held_now, refused.node, &control)
    {
        Rule::OnTheHolder
    } else {
        Rule::Elsewhere
    };
    let control_log = match rule {
        Rule::OnTheHolder => served(seen, refused.node, &control)?.unwrap_or_default(),
        Rule::Elsewhere => longest_held(seen, held_now, &control)?,
    };
    // The one client asks one thing at a time, so each ask before this one ended before it was sent.
    let window = match rule {
        Rule::OnTheHolder => None,
        Rule::Elsewhere => Some(WINDOW_MS),
    };
    let least = heard_committed(
        seen.heard(),
        &control,
        (refused.at, sent_after, window),
        &watched.ended_by,
    );
    let Some(states) = control_log.len().checked_sub(least) else {
        // The log as served lacks a change its client heard committed: it is on its way back, and judges nothing yet.
        return Ok(None);
    };
    let record_node = if decided_here { Some(refused.node) } else { None };
    let Some(record_log) = record_log(seen, refused, record_node, held_now)? else {
        return Ok(None);
    };
    let asked = (&refused.request, refused.decided_on);
    let Some(asked) = Asked::of(app, &actor, asked, &record_log, seen.wall_ms()) else {
        return Ok(None);
    };
    let refuses = (least..=control_log.len()).any(|end| {
        let grants = AdoptedGrants {
            position: u64::try_from(end).unwrap_or(u64::MAX),
            grants: grants_in(control_log.get(..end).unwrap_or_default()),
        };
        asked.refused_under(grants.authority_at(&asked.one.now))
    });
    if refuses {
        return Ok(Some(rule));
    }
    Err(format!(
        "{} answered by node {} was refused by the policy ({} by {:?}), and the real door lets it through under each of \
         the {} states of {control}'s log it may have been decided under ({}, from position {least} of {} as served)",
        refused.actor,
        refused.node,
        refused.request.action.as_str(),
        refused.request.principal,
        states.saturating_add(1),
        match rule {
            Rule::OnTheHolder => "decided on the control actor's holder, which has no window",
            Rule::Elsewhere => "decided off the control actor's holder, so under any change answered within its window",
        },
        control_log.len(),
    ))
}

/// The length of the shortest prefix of the control log that holds every change of it the client heard committed
/// before this ask was sent, or with a window, by more than it before.
pub(super) fn heard_committed(
    heard: &[Heard],
    control: &str,
    (at, sent_after, window): (usize, u64, Option<u64>),
    ended_by: &[u64],
) -> usize {
    let before = heard.get(..at).unwrap_or_default();
    let committed = before.iter().zip(ended_by).filter_map(|(one, &ended)| {
        let Some(Event::Answered { reply, .. }) = &one.ended else {
            return None;
        };
        let ControlReply::Committed { position } = ControlReply::from_bytes(reply).ok()? else {
            return None;
        };
        let long_before = window.is_none_or(|window| sent_after.saturating_sub(ended) > window);
        (one.actor == control && long_before).then_some(position)
    });
    committed.max().map_or(0, |position| {
        usize::try_from(position).unwrap_or(usize::MAX).saturating_add(1)
    })
}

/// This node's log of this actor as it serves it, its commits only.
fn served(seen: &Observed<'_>, node: u64, actor: &str) -> Result<Option<Vec<CommitRecord>>, String> {
    let log = seen.served_log(node, actor)?;
    Ok(log.map(|log| log.into_iter().map(|(_, commit)| commit).collect()))
}

/// The log of this actor as the node holding it now serves it, or with none holding it, the longest any node serves.
fn longest_held(seen: &Observed<'_>, held_now: &HeldAt, actor: &str) -> Result<Vec<CommitRecord>, String> {
    if let Some((&node, _)) = held_now.iter().find(|(_, actors)| actors.contains(actor)) {
        return Ok(served(seen, node, actor)?.unwrap_or_default());
    }
    let mut longest = Vec::new();
    for node in seen.nodes() {
        if let Some(log) = served(seen, node, actor)?
            && log.len() > longest.len()
        {
            longest = log;
        }
    }
    Ok(longest)
}

/// The refused move's actor's log through the position its refusal names, as the deciding node serves it, or the node
/// holding it now, or the longest; `None` if no node serves it that far.
fn record_log(
    seen: &Observed<'_>,
    refused: &Refused<'_>,
    decided_by: Option<u64>,
    held_now: &HeldAt,
) -> Result<Option<Vec<CommitRecord>>, String> {
    let log = match decided_by {
        Some(node) => served(seen, node, refused.actor)?.unwrap_or_default(),
        None => longest_held(seen, held_now, refused.actor)?,
    };
    let Some(last) = refused.decided_on else {
        return Ok(Some(vec![]));
    };
    if !log.iter().any(|commit| commit.position == last) {
        return Ok(None);
    }
    Ok(Some(log.into_iter().filter(|commit| commit.position <= last).collect()))
}

/// A decided move, as its machine asks the door of it: its app's table, the app and scope a host makes its door of, the
/// move production builds of its request, and the records its actor's log held at the position it was decided on.
pub(super) struct Asked<'a> {
    table: TransitionTable,
    app: &'a App,
    serving_in: ScopeHandle<AppScope>,
    declared: &'a Action,
    pub(super) one: Move,
    records: ActorRecords,
    stands: Option<BTreeMap<Name, Value>>,
    /// The position its commit would have filled.
    position: u64,
}

impl<'a> Asked<'a> {
    /// What the machine asks the door of this move, decided on this last position of its actor's log, or `None` where
    /// that log holds a record other than its own, whose guard read the door is asked of too, or production makes no
    /// move of its request.
    pub(super) fn of(
        app: &'a App,
        actor: &ScopeHandle<ActorScope>,
        (request, decided_on): (&MoveRequest, Option<u64>),
        log: &[CommitRecord],
        now_ms: u64,
    ) -> Option<Self> {
        let declared = app.action(&request.action)?;
        let now = Time(Int::from_i128(i128::from(now_ms)));
        let one = move_of(app, request, declared, Cause::Request, &now).ok()?;
        let mut stood: BTreeMap<(Name, OpaqueId), BTreeMap<Name, Value>> = BTreeMap::new();
        for commit in log {
            for written in &commit.written {
                stood.insert((written.record.clone(), written.id.clone()), written.fields.clone());
            }
        }
        let own = (declared.record.clone(), request.record.clone());
        if stood.keys().any(|place| *place != own) {
            return None;
        }
        let stands = stood.get(&own).cloned();
        let records = stood
            .into_iter()
            .fold(ActorRecords::new(), |records, ((record, id), fields)| {
                records.with_stored(&record, &id, fields)
            });
        Some(Self {
            table: TransitionTable::new(app.clone()),
            app,
            serving_in: actor.app(),
            declared,
            one,
            records,
            stands,
            position: decided_on.map_or(0, |last| last.saturating_add(1)),
        })
    }

    /// Whether the machine, deciding this move under these grants, would refuse it by the policy: before its step, or
    /// where that lets it through and its step applies, at one of its writes. Both go through production's own
    /// `UnderPolicy`, made as a host makes a machine's, under these grants.
    pub(super) fn refused_under(&self, authority: Authority) -> bool {
        let under = UnderPolicy::of_the_host(&CedarDoors, self.app, &self.serving_in).under(authority);
        let said = asked_first(
            &self.table,
            (under.door(), under.authority()),
            (self.declared, &self.one, &self.records, self.stands.as_ref()),
            |door, asked| door.decide(asked),
            |said| *said == PolicyAnswer::Permit,
        );
        match said {
            PolicyAnswer::Refuse => true,
            PolicyAnswer::EngineError { .. } => false,
            PolicyAnswer::Permit => match step(&self.table, &self.records, &self.one) {
                StepOutcome::Refused(_) => false,
                StepOutcome::Applied(moved) => matches!(
                    through_the_door(moved, &self.records, &self.one, self.position, &under),
                    Err(NotAuthorized::Refused)
                ),
            },
        }
    }
}
