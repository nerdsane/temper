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
//! doesn't hold. `door_holds` says how many of each a look found; nothing yet asks a floor of them at a run's end, which
//! the storm's phases have no hook for, so a storm that judges no write is not yet caught (inventory row "inv_door
//! refusal side" names it).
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
use std::collections::BTreeMap;
use std::sync::Mutex;

use super::invariant::{Broken, Invariant, Observed, SpecId};

use temper_ir::kinds::App;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::commit::{CommitKey, CommitRecord, MoveRequest, move_of};
use temper_kernel::control::{CONTROL_ACTOR, grants_in};
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::policy::{MakesDoors, PolicyDoor, PolicyRequest};
use temper_kernel::scope::{ActorScope, RunningScope, ScopeHandle, mint_running};
use temper_policy::{CedarDoor, CedarDoors};
use temper_step::authorized::WriteAsked;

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
}

impl Invariant for DoorHolds {
    fn name(&self) -> &'static str {
        "door_holds"
    }
    fn covers(&self) -> &'static [SpecId] {
        covers()
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let broken = |what: String| Broken {
            invariant: self.name(),
            what,
        };
        let sent: Vec<MoveRequest> = seen
            .sent()
            .iter()
            .filter_map(|heard| MoveRequest::from_bytes(&heard.body).ok())
            .collect();
        let mut judged = self
            .judged
            .lock()
            .map_err(|_| broken("a check before this one panicked".to_owned()))?;
        for node in seen.nodes() {
            // A disk a fault changed where it lay shows nothing of what a commit left.
            if seen.disk_damaged(node) {
                continue;
            }
            for actor in seen.held(node) {
                let Ok(RunningScope::Actor(handle)) = mint_running(&actor) else {
                    continue;
                };
                let control_log = control_log_of(seen, &handle).map_err(broken)?;
                let Some(log) = seen.served_log(node, &actor).map_err(broken)? else {
                    continue;
                };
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
                door_holds(served, (app_of, sent_as), at).map_err(broken)?;
            }
        }
        Ok(())
    }
}

/// The longest log of this actor's app's control actor that any node serves: a node decides under grants it heard from
/// that log, as far as it had come.
fn control_log_of(seen: &Observed<'_>, actor: &ScopeHandle<ActorScope>) -> Result<Vec<CommitRecord>, String> {
    let app = actor.app().app_key_prefix();
    let is_its_control = |name: &String| {
        matches!(mint_running(name), Ok(RunningScope::Actor(other))
            if other.app().app_key_prefix() == app && other.scope().actor().as_str() == CONTROL_ACTOR)
    };
    let mut longest = Vec::new();
    for node in seen.nodes() {
        for control in seen.held(node).into_iter().filter(is_its_control) {
            if let Some(log) = seen.served_log(node, &control)?
                && log.len() > longest.len()
            {
                longest = log.into_iter().map(|(_, commit)| commit).collect();
            }
        }
    }
    Ok(longest)
}
