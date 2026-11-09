//! covers = ["S-POLICY-01"]
//! route = "dst"
//!
//! A new version of an app replaces its policy whole (v1 merged a tenant's bundles into one text, so a forbid a new
//! version dropped kept winning: L2-112). A first bundle forbids a person's `NotePin` and permits `NoteTouch`. A second
//! forbids `NoteTouch` and permits `NotePin`. Before a deploy the first is refused and the other applies. Once the deploy
//! is answered the reverse holds, on an actor loaded under the first bundle and on one that started under the second, and
//! it still does after the node restarts. On every view of every log, a commit that wrote was permitted by the bundle it
//! names. A second app of the tenant holds both bundles too and deploys neither, so its moves don't change.
//!
//! "A node serving another of the app's actors decides that request under the old version after the deploy is answered"
//! needs a second node's barrier, so its variant waits on `cluster-and-barrier` (`RED.md`).
use std::collections::BTreeSet;

use super::notes::{PAST_ANY_LEASE_MS, app, move_body, name, stopped, under_faults};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind::{self, Person};
use temper_ir::kinds::principal::Principal;
use temper_ir::values::OpaqueId;
use temper_ir::verdict_record::THIS_RELEASE;
use temper_kernel::commit::{CommitRecord, MoveReply, RefusedFor, Serving};
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};

const TENANT: u128 = 11;
const APP: u128 = 1;
const OTHER_APP: u128 = 2;
const FIRST: &str = "1f0e1d2c3b4a59687786950a4b3c2d1e1f0e1d2c3b4a59687786950a4b3c2d1e";
const SECOND: &str = "2e1d0c3b4a5968778695a4b3c2d1e0f12e1d0c3b4a5968778695a4b3c2d1e0f1";
/// The one node here, and all a script asks from.
const NODE: u64 = 1;
const ACTIONS: [&str; 4] = ["NoteOpen", "NoteTouch", "NotePin", "NoteSeal"];
const NOTES: [&str; 3] = ["note-0", "note-1", "note-2"];
/// How long a deploy's answer may take, in steps of a second.
const MOST_SECONDS: u64 = 240;
const A_SECOND_MS: u64 = 1_000;

fn actor_of(app: u128, actor: &str) -> String {
    format!("t{TENANT:032x}-a{app:032x}-{actor}")
}

fn statement(decision: Decision, actions: &[&str]) -> Statement {
    Statement {
        decision,
        who: Who::Caller(Person),
        what: What::Moves {
            record: RecordRef(name("Note")),
            actions: actions.iter().map(|one| ActionRef(name(one))).collect(),
        },
        condition: None,
    }
}

/// A person may open a note and do one of two things to it.
fn bundle(forbids: &str) -> App {
    App {
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![
                statement(Decision::Permit, &["NoteOpen", "NoteTouch", "NotePin"]),
                statement(Decision::Forbid, &[forbids]),
            ],
        },
        ..app()
    }
}

/// What a node holds of each app here, serving `FIRST` until a deploy says otherwise.
fn held() -> HeldBundle {
    let serving = Serving {
        bundle: FIRST.to_owned(),
        control_position: 0,
    };
    HeldBundle::of(bundle("NotePin"), serving).also_holds(SECOND, bundle("NoteTouch"))
}

/// What this bundle's statements let a caller of this kind do, and nothing else's.
fn its_bundle_says(bundle: &str, action: &str, kind: CallerKind) -> bool {
    kind == Person
        && match (bundle, action) {
            (FIRST | SECOND, "NoteOpen") | (FIRST, "NoteTouch") | (SECOND, "NotePin") => true,
            _ => false,
        }
}

/// The rule of the run, on every view of every log: what wrote is what the bundle it names permits.
#[derive(Debug, Default)]
struct UnderItsOwnBundle {
    working: bool,
    keys: u64,
    unread: BTreeSet<(u64, String)>,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
}

impl UnderItsOwnBundle {
    fn key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    fn hold_log(node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        if actor.ends_with(CONTROL_ACTOR) {
            return Ok(true);
        }
        for (_, row) in &rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row of its log does not read: {why:?}", node.id()))?;
            let kind = commit.principal.kind();
            if !commit.written.is_empty() && !its_bundle_says(&commit.bundle, commit.action.as_str(), kind) {
                return Err(format!(
                    "{actor} on node {} at position {}: {kind:?} moving {} wrote a record under {}, which does not permit it",
                    node.id(),
                    commit.position,
                    commit.action.as_str(),
                    commit.bundle
                ));
            }
        }
        Ok(true)
    }
}

impl Scenario for UnderItsOwnBundle {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        let of = if rng.choose(2) == 0 { APP } else { OTHER_APP };
        let actor = actor_of(of, NOTES[rng.choose(NOTES.len())]);
        let called = ACTIONS[rng.choose(ACTIONS.len())];
        let key = self.key();
        let body = move_body(called, &actor, Person, &key);
        Some(Request { actor, body })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { reply, .. } => self.reply = Some(reply.clone()),
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if self.unread.contains(&(node.id(), actor.clone())) && Self::hold_log(node, &actor)? {
                self.unread.remove(&(node.id(), actor));
            }
        }
        Ok(())
    }
}

type Machine = Sim<ServedMachine>;

/// One request, with time passing only if the work needs it, and the reply it got.
fn asked(
    sim: &mut Machine,
    checks: &mut UnderItsOwnBundle,
    seed: u64,
    (actor, body): (&str, &[u8]),
) -> Result<Vec<u8>, Failure> {
    checks.reply = None;
    checks.not_answered = None;
    sim.send(NODE, actor, body, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if checks.reply.is_none() && checks.not_answered.is_none() {
        sim.pass(PAST_ANY_LEASE_MS, &[NODE], checks)?;
    }
    match checks.reply.take() {
        Some(reply) => Ok(reply),
        None => {
            let said = checks.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
            Err(stopped(sim, seed, format!("{actor} was asked and said {said}")))
        }
    }
}

fn a_move(
    sim: &mut Machine,
    checks: &mut UnderItsOwnBundle,
    seed: u64,
    (called, actor): (&str, &str),
) -> Result<MoveReply, Failure> {
    let key = checks.key();
    let body = move_body(called, actor, Person, &key);
    let reply = asked(sim, checks, seed, (actor, &body))?;
    MoveReply::from_bytes(&reply).map_err(|why| {
        stopped(
            sim,
            seed,
            format!("{called} on {actor} got a reply that does not read: {why:?}"),
        )
    })
}

fn applies(sim: &mut Machine, checks: &mut UnderItsOwnBundle, seed: u64, one: (&str, &str)) -> Result<(), Failure> {
    match a_move(sim, checks, seed, one)? {
        MoveReply::Applied { .. } => Ok(()),
        refused => Err(stopped(
            sim,
            seed,
            format!(
                "{} on {} is what its bundle permits, and it answered {refused:?}",
                one.0, one.1
            ),
        )),
    }
}

fn refused(sim: &mut Machine, checks: &mut UnderItsOwnBundle, seed: u64, one: (&str, &str)) -> Result<(), Failure> {
    match a_move(sim, checks, seed, one)? {
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        } => Ok(()),
        answered => Err(stopped(
            sim,
            seed,
            format!(
                "{} on {} is what its bundle forbids, and it answered {answered:?}",
                one.0, one.1
            ),
        )),
    }
}

/// One request of the app's control actor, and its reply.
fn of_control(
    sim: &mut Machine,
    checks: &mut UnderItsOwnBundle,
    seed: u64,
    request: &ControlRequest,
) -> Result<ControlReply, Failure> {
    let control = actor_of(APP, CONTROL_ACTOR);
    let body = request
        .to_bytes()
        .map_err(|why| stopped(sim, seed, format!("a control request has no form: {why:?}")))?;
    let reply = asked(sim, checks, seed, (&control, &body))?;
    ControlReply::from_bytes(&reply)
        .map_err(|why| stopped(sim, seed, format!("a control reply does not read: {why:?}")))
}

fn a_person() -> Principal {
    Principal::verified(
        Person,
        OpaqueId::new("person-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

/// What admission's tools wrote of this bundle, made beforehand and read here as the store holds it.
fn verdict(bundle: &str) -> String {
    let versions = THIS_RELEASE;
    format!(
        "temper-verdict\nbundle {bundle}\nkernel {}\nverifier {}\nproof-checker {}\nreviewer {}\nbudget {}\n\
         tool z3 4.13.0 0000000000000000000000000000000000000000000000000000000000000000\ntrusted-base rustc\nnot-yet-proven the-step\nend\n",
        versions.kernel, versions.verifier, versions.proof_checker, versions.reviewer, versions.calibration
    )
}

/// `SECOND`, deployed on the first app, as far as its answer.
fn deploys(sim: &mut Machine, checks: &mut UnderItsOwnBundle, seed: u64) -> Result<(), Failure> {
    let propose = ControlRequest::Propose {
        bundle: SECOND.to_owned(),
        parent: FIRST.to_owned(),
        principal: a_person(),
        key: checks.key(),
    };
    let ControlReply::Proposed { position: proposal } = of_control(sim, checks, seed, &propose)? else {
        return Err(stopped(sim, seed, "a proposal was not journaled".to_owned()));
    };
    let end = ControlRequest::EndAdmission {
        proposal,
        verdict: verdict(SECOND),
    };
    let ended = of_control(sim, checks, seed, &end)?;
    if !matches!(
        ended,
        ControlReply::Admission {
            outcome: AdmissionOutcome::Admitted
        }
    ) {
        return Err(stopped(
            sim,
            seed,
            format!("the verdict admits it, and it ended {ended:?}"),
        ));
    }
    let deploy = ControlRequest::Deploy {
        proposal,
        principal: a_person(),
        key: checks.key(),
    };
    let ControlReply::Committed { position } = of_control(sim, checks, seed, &deploy)? else {
        return Err(stopped(
            sim,
            seed,
            "a deploy of an admitted bundle did not commit".to_owned(),
        ));
    };
    for _ in 0..MOST_SECONDS {
        match of_control(sim, checks, seed, &ControlRequest::AnswerOf { deploy: position })? {
            ControlReply::Answered { .. } => return Ok(()),
            ControlReply::Waiting { .. } => sim.pass(A_SECOND_MS, &[NODE], checks)?,
            other => {
                return Err(stopped(
                    sim,
                    seed,
                    format!("a deploy's answer was asked for: {other:?}"),
                ));
            }
        }
    }
    Err(stopped(sim, seed, "a deploy was never answered".to_owned()))
}

fn script(sim: &mut Machine, checks: &mut UnderItsOwnBundle, seed: u64) -> Result<(), Failure> {
    let (loaded, started_after, moved_after_restart, beside) = (
        actor_of(APP, "note-loaded"),
        actor_of(APP, "note-started-after"),
        actor_of(APP, "note-after-restart"),
        actor_of(OTHER_APP, "note-beside"),
    );
    applies(sim, checks, seed, ("NoteOpen", &loaded))?;
    applies(sim, checks, seed, ("NoteTouch", &loaded))?;
    refused(sim, checks, seed, ("NotePin", &loaded))?;
    applies(sim, checks, seed, ("NoteOpen", &beside))?;
    applies(sim, checks, seed, ("NoteTouch", &beside))?;
    refused(sim, checks, seed, ("NotePin", &beside))?;

    deploys(sim, checks, seed)?;

    // An actor loaded under the first bundle: the old forbid is gone, and the new one holds.
    refused(sim, checks, seed, ("NoteTouch", &loaded))?;
    applies(sim, checks, seed, ("NoteOpen", &started_after))?;
    refused(sim, checks, seed, ("NoteTouch", &started_after))?;
    applies(sim, checks, seed, ("NotePin", &started_after))?;
    // Another app deployed nothing.
    applies(sim, checks, seed, ("NoteTouch", &beside))?;
    refused(sim, checks, seed, ("NotePin", &beside))?;

    sim.apply(Step::Crash(NODE), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[NODE], checks)?;
    sim.apply(Step::Boot(NODE), checks)?;
    sim.drive(checks, |_| true, |_| false)?;

    refused(sim, checks, seed, ("NoteTouch", &loaded))?;
    applies(sim, checks, seed, ("NoteOpen", &moved_after_restart))?;
    refused(sim, checks, seed, ("NoteTouch", &moved_after_restart))?;
    applies(sim, checks, seed, ("NotePin", &moved_after_restart))?;
    applies(sim, checks, seed, ("NotePin", &loaded))?;
    applies(sim, checks, seed, ("NoteTouch", &beside))?;
    refused(sim, checks, seed, ("NotePin", &beside))
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        nodes: vec![NODE],
        apps: vec![
            (actor_of(APP, CONTROL_ACTOR), held()),
            (actor_of(OTHER_APP, CONTROL_ACTOR), held()),
        ],
        ..under_faults()
    };
    let mut checks = UnderItsOwnBundle::default();
    let mut sim = match Sim::<ServedMachine>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed).and_then(|()| {
        checks.working = true;
        sim.run(&mut checks)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
