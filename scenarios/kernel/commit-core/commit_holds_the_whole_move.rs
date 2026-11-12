//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A move is one append, and that one row holds the whole of it. On every view of every log, each commit of
//! a request holds that request's key, the principal and the person it acted for, its cause, the hash of the
//! bundle and the position of the control actor's log it ran under, how far its decision read each platform
//! log, its trace context, every follow-on its action declares, its actor's next due time, and what it wrote
//! with its commit time. One key is in no more commits than runs of its request began, so nothing about a
//! move lands in a second append (L2-030). A commit writes records of its own actor only, and reaches
//! the other actor only by the message in it. A refused move leaves nothing. So no fact waits for later,
//! whatever the seed's faults do.
//!
//! The script and the workload ask each order as a node's door asks it, by its type and id, and each log is read under
//! the name the door gives its actor, so the shipment's actor is the one the door names for it.
//!
//! A commit's claims wait on the machine that makes them, and S-COMMIT-04's scenarios.
use super::orders::{
    BUNDLE, CONTROL_POSITION, EXPIRY_MS, LogRule, LogView, Orders, SHIPMENT, Watching, Workload, app, applied, ask,
    body_of, log_on, millis, move_of, name, script_then_faults, stopped, the_agent, time_of, under_faults,
    written_names,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::values::{OpaqueId, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitKey, CommitRecord, MoveReply, MoveRequest};
use temper_sim::{Event, Failure, Request, Schedule, Sim};
use temper_step::Planned;

const ORDERS: [&str; 3] = ["h0", "h1", "h2"];
const ACTIONS: [&str; 6] = ["Open", "Everything", "Touch", "Release", "Hold", "AddLines"];
const ORDER: &str = "whole";

/// The actor a node's door names for the record of this type and id, `<Set>-<id>`: the one it asks, and the one every
/// message to that record reaches.
fn at_the_door(record: &str, id: &str) -> String {
    name_at_the_door(&name(record), id)
}

/// An order's request as a node's door asks it, of the actor the door names for that order.
fn asked_at_the_door(request: &MoveRequest) -> Request {
    Request {
        actor: at_the_door("Order", request.record.as_str()),
        body: body_of(request),
    }
}

#[derive(Debug)]
struct WholeMove {
    app: App,
    work: Workload,
    /// Each request by its key.
    sent: BTreeMap<String, MoveRequest>,
    /// How many runs of each key's request have begun.
    runs: BTreeMap<String, u64>,
    /// `Everything`'s commit has been read whole.
    everything_seen: bool,
}

impl WholeMove {
    fn new() -> Self {
        Self {
            app: app(),
            work: Workload::default(),
            sent: BTreeMap::new(),
            runs: BTreeMap::new(),
            everything_seen: false,
        }
    }

    /// A request as it goes, with a W3C trace context of its own, which is the one form of one a commit holds.
    fn send(&mut self, request: MoveRequest) -> MoveRequest {
        let digest = temper_ir::hash::sha256(request.key.as_bytes()).hex();
        let traced = MoveRequest {
            trace_context: format!("00-{}-{}-01", &digest[..32], &digest[32..48]).into_bytes(),
            ..request
        };
        self.sent.insert(traced.key.clone(), traced.clone());
        traced
    }

    /// `Everything` armed its timer, told the shipment and left its intent, each in this commit.
    fn holds_everything(commit: &CommitRecord) -> Result<(), String> {
        let due = Value::Time(time_of(millis(&commit.commit_time) + EXPIRY_MS));
        let armed = commit
            .follow_ons
            .iter()
            .any(|one| matches!(one, Planned::ArmTimer { timer, at, .. } if *timer == name("expiry") && *at == due));
        let told = Value::Id {
            record: name("Shipment"),
            id: OpaqueId::new(SHIPMENT.to_owned()),
        };
        let sent = commit
            .follow_ons
            .iter()
            .any(|one| matches!(one, Planned::Message { action, to, .. } if *action == name("Told") && *to == told));
        let intended = commit
            .follow_ons
            .iter()
            .any(|one| matches!(one, Planned::Intent { action, on: None, .. } if *action == name("Settled")));
        if !armed || !sent || !intended {
            return Err(format!(
                "its move armed a timer, sent a message and left an intent, and its commit holds {:?}",
                commit.follow_ons
            ));
        }
        let Some(next) = commit.next_due.as_ref() else {
            return Err("its move armed a timer, and its commit names no next due time".to_owned());
        };
        if Value::Time(next.clone()) > due {
            return Err(format!(
                "its timer is due at {due:?}, and its commit says {next:?} is next"
            ));
        }
        let wrote_the_child = commit.written.iter().any(|one| one.record == name("Line"));
        if !wrote_the_child {
            return Err(format!(
                "its move spawned a child, and its commit wrote {:?}",
                written_names(commit)
            ));
        }
        Ok(())
    }

    fn holds_its_request(&mut self, commit: &CommitRecord, count: u64) -> Result<(), String> {
        let CommitKey::Caller(key) = &commit.key else {
            return Err(format!("its request's commit keeps the key {:?}", commit.key));
        };
        let Some(request) = self.sent.get(key) else {
            return Err(format!("its commit keeps the key {key:?}, which no request sent"));
        };
        let runs = self.runs.get(key).copied().unwrap_or(0);
        if count > runs {
            return Err(format!(
                "key {key:?} is in {count} commits, and {runs} runs of its request began"
            ));
        }
        let facts = [
            ("action", commit.action == request.action),
            ("principal and acting_for", commit.principal == request.principal),
            ("bundle hash", commit.bundle == BUNDLE),
            ("control log position", commit.control_position == CONTROL_POSITION),
            (
                "platform log positions",
                commit.platform_positions == request.platform_positions,
            ),
            ("trace context", commit.trace_context == request.trace_context),
        ];
        if let Some((fact, _)) = facts.iter().find(|(_, holds)| !holds) {
            return Err(format!("its commit does not hold its {fact}"));
        }
        let Some(declared) = self.app.action(&request.set, &commit.action) else {
            return Err("its action is not this app's".to_owned());
        };
        if commit.follow_ons.len() != declared.follow_ons.len() {
            return Err(format!(
                "its action declares {} follow-ons and its commit holds {:?}",
                declared.follow_ons.len(),
                commit.follow_ons
            ));
        }
        if !commit.written.iter().any(|one| one.id == request.record) {
            return Err(format!(
                "its request moved {:?} and its commit wrote {:?}",
                request.record,
                written_names(commit)
            ));
        }
        if commit.action == name("Everything") {
            Self::holds_everything(commit)?;
            self.everything_seen = true;
        }
        Ok(())
    }
}

impl LogRule for WholeMove {
    fn heard(&mut self, event: &Event) {
        if let Event::Started { body, .. } = event
            && let Ok(request) = MoveRequest::from_bytes(body)
        {
            *self.runs.entry(request.key).or_default() += 1;
        }
    }
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let shipment = at_the_door("Shipment", SHIPMENT);
        let mut per_key: BTreeMap<&CommitKey, u64> = BTreeMap::new();
        for commit in &view.commits {
            *per_key.entry(&commit.key).or_default() += 1;
        }
        for commit in &view.commits {
            let here = || {
                format!(
                    "{} on node {}, {} at position {}",
                    view.actor,
                    view.node,
                    commit.action.as_str(),
                    commit.position
                )
            };
            let another_actors = commit.written.iter().any(|one| one.record == name("Shipment"));
            if view.actor != shipment && another_actors {
                return Err(format!(
                    "{}: its commit wrote a record of another actor: {:?}",
                    here(),
                    written_names(commit)
                ));
            }
            if view.actor == shipment && commit.cause.of_move() == Some(Cause::Request) {
                return Err(format!("{}: only a message reaches this actor here", here()));
            }
            if commit.cause.of_move() == Some(Cause::Request) {
                let count = per_key.get(&commit.key).copied().unwrap_or(0);
                self.holds_its_request(commit, count)
                    .map_err(|why| format!("{}: {why}", here()))?;
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        let drawn = self.work.draw(rng, &ACTIONS, &ORDERS);
        Some(asked_at_the_door(&self.send(drawn)))
    }
}

fn script(sim: &mut Sim<Orders>, checks: &mut Watching<WholeMove>, seed: u64) -> Result<(), Failure> {
    let order = at_the_door("Order", ORDER);
    let open = checks.rule.send(move_of("Open", ORDER, "whole-1"));
    let reply = ask(sim, checks, seed, (1, &order), &body_of(&open))?;
    applied(sim, seed, "a first move", &reply)?;

    let everything = checks.rule.send(move_of("Everything", ORDER, "whole-2"));
    let reply = ask(sim, checks, seed, (1, &order), &body_of(&everything))?;
    let position = applied(sim, seed, "a move that does everything", &reply)?;
    if !checks.rule.everything_seen {
        return Err(stopped(sim, seed, "no view of the log held the move whole".to_owned()));
    }

    let before = log_on(sim, seed, 1, &order)?;
    if !before.iter().any(|commit| commit.position == position) {
        return Err(stopped(
            sim,
            seed,
            format!("the log holds no commit at position {position}, the one its reply named"),
        ));
    }
    let refused = checks.rule.send(move_of("Hold", ORDER, "whole-3"));
    let reply = ask(sim, checks, seed, (1, &order), &body_of(&refused))?;
    if matches!(MoveReply::from_bytes(&reply), Ok(MoveReply::Applied { .. })) {
        return Err(stopped(
            sim,
            seed,
            "a move from a status it does not start from committed".to_owned(),
        ));
    }
    let after = log_on(sim, seed, 1, &order)?;
    if after.len() != before.len() {
        return Err(stopped(
            sim,
            seed,
            format!(
                "a refused move took the log from {} to {} commits",
                before.len(),
                after.len()
            ),
        ));
    }

    let person = Principal::verified(CallerKind::Person, OpaqueId::new("person-2".to_owned()), None);
    let by_a_person = checks.rule.send(MoveRequest {
        principal: person,
        ..move_of("Touch", ORDER, "whole-4")
    });
    let reply = ask(sim, checks, seed, (1, &order), &body_of(&by_a_person))?;
    let at = applied(sim, seed, "a move by a person", &reply)?;
    let log = log_on(sim, seed, 1, &order)?;
    let commit = log.iter().find(|commit| commit.position == at);
    let acted_for = commit.map(|commit| commit.principal.acting_for().cloned());
    if acted_for != Some(None) || commit.is_some_and(|commit| commit.principal == the_agent()) {
        return Err(stopped(
            sim,
            seed,
            format!("a person's move committed as {:?}", commit.map(|one| &one.principal)),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, under_faults(), WholeMove::new(), script)
}
