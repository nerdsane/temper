//! covers = ["S-POLICY-04"]
//! route = "dst"
//!
//! A real node serves an app under what its control actor's log holds of its grants, and a node's door asks the policy
//! first (Sesh, decision 99) under those same grants. Here only a filer may make a case's first move. Before any grant
//! Zoe's first move is refused by the policy. Once the app's owner gives her the role through its control actor, the same
//! first move, on a case with no files, which the node's door answers or sends on, commits; so do later moves on it; and
//! a person the grant names nothing of is still refused. It holds with the seed's faults going on around it, and every
//! answer here is held on every transition to what the policy says of a stranger.
use super::world::{
    Ear, NODE, Script, amount, anonymous, app_of_persons, carols_agent, could_not_start, id, n, name, person, reply_of,
    served, under_faults, with_faults,
};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Grantable, ReadFields, RecordRef, RoleRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_kernel::control::{ControlReply, ControlRequest, GrantAsked};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, World};

const TENANT: u128 = 9;
const APP: u128 = 91;
const FILER: &str = "filer";
const OWNER: &str = "olga";
const ZOE: &str = "zoe";
/// Past the longest wait a node takes to ask its app's control actor again what its log holds of its grants.
const PAST_A_GRANTS_ASK_MS: u64 = 25_000;
/// How many times a move is asked again while the node has not yet heard what the log holds of its grants.
const TRIES: usize = 8;

type Node = Script<ServedMachine>;

/// The world's ear, holding every answer to what the policy says of a stranger, and how this one call ended.
struct Watch<'a> {
    ear: &'a mut Ear,
    awaited: Vec<u8>,
    ended: Option<Event>,
}

impl Scenario for Watch<'_> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.ear.next_request(rng)
    }

    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.ear.heard(event, world)?;
        if let Event::Answered { body, .. } | Event::NotAnswered { body, .. } = event
            && *body == self.awaited
        {
            self.ended = Some(event.clone());
        }
        Ok(())
    }
}

fn actor_of(called: &str) -> String {
    format!("t{TENANT:032x}-a{APP:032x}-{called}")
}

fn moves(who: Who, actions: &[&str]) -> Statement {
    Statement {
        decision: Decision::Permit,
        who,
        what: What::Moves {
            record: RecordRef(name(super::world::CASE)),
            actions: actions.iter().map(|one| ActionRef(name(one))).collect(),
        },
        condition: None,
    }
}

/// The world's case app, where a filer makes every move, and any person reads.
fn filers_app() -> App {
    let mut app = app_of_persons();
    let filer = || Who::Role(RoleRef(name(FILER)));
    app.policy.roles = vec![name(FILER)];
    app.policy.statements = vec![
        moves(filer(), &["File", "Log", "Hold", "Release"]),
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(super::world::CASE)),
                fields: ReadFields::All,
            },
            condition: None,
        },
    ];
    app
}

/// What the app's control actor answered.
fn control_said(run: &Node, answered: &Event) -> Result<ControlReply, Failure> {
    match answered {
        Event::Answered { reply, .. } => {
            ControlReply::from_bytes(reply).or_else(|why| run.fail(format!("a control reply did not read: {why:?}")))
        }
        other => run.fail(format!("the control actor was asked and ended in {other:?}")),
    }
}

fn owner_gives_the_role(run: &mut Node) -> Result<(), Failure> {
    let control = actor_of("control");
    let first = ControlRequest::first_owner(0, id(OWNER)).or_else(|why| run.fail(format!("{why:?}")))?;
    let body = first.to_bytes().or_else(|why| run.fail(format!("{why:?}")))?;
    let answered = run.call(&control, &body)?;
    if !matches!(control_said(run, &answered)?, ControlReply::Committed { .. }) {
        return run.fail(format!("the app's first owner was not recorded: {answered:?}"));
    }
    let give = ControlRequest::Give {
        grant: GrantAsked::of(id(ZOE), Grantable::Role(RoleRef(name(FILER)))),
        principal: person(OWNER),
        key: "give-zoe-the-filer-role".to_owned(),
    };
    let body = give.to_bytes().or_else(|why| run.fail(format!("{why:?}")))?;
    let answered = run.call(&control, &body)?;
    match control_said(run, &answered)? {
        ControlReply::Committed { .. } => Ok(()),
        other => run.fail(format!(
            "the owner gave Zoe the role, and the control actor said {other:?}"
        )),
    }
}

/// What this move ends as at the node's door, asked again while the node has not yet heard its app's grants, which is no
/// refusal: a caller asks again. A refusal or a receipt ends it.
fn at_the_door_until_decided(
    run: &mut Node,
    who: &temper_ir::kinds::principal::Principal,
    (action, case, given): (&str, &str, &[(&str, temper_ir::values::Value)]),
) -> Result<MoveReply, Failure> {
    let actor = actor_of(case);
    for _ in 0..TRIES {
        let request = run.move_request(who, action, case, given);
        let body = request
            .to_bytes()
            .or_else(|why| run.fail(format!("no form: {why:?}")))?;
        let mut watch = Watch {
            ear: &mut run.ear,
            awaited: body.clone(),
            ended: None,
        };
        run.sim.call(NODE, &actor, &body, &mut watch)?;
        run.sim.drive(&mut watch, |_| true, |_| false)?;
        if let Some(reply) = watch.ended.as_ref().and_then(reply_of) {
            return Ok(reply);
        }
        run.sim.pass(PAST_A_GRANTS_ASK_MS, &[NODE], &mut watch)?;
        if let Some(reply) = watch.ended.as_ref().and_then(reply_of) {
            return Ok(reply);
        }
    }
    run.fail(format!(
        "{} moving {action} on {case} was never decided in {TRIES} tries",
        who.id().as_str()
    ))
}

fn applies(
    run: &mut Node,
    (action, case, given): (&str, &str, &[(&str, temper_ir::values::Value)]),
) -> Result<(), Failure> {
    match at_the_door_until_decided(run, &person(ZOE), (action, case, given))? {
        MoveReply::Applied { .. } => Ok(()),
        other => run.fail(format!(
            "Zoe holds the filer role, and her {action} on {case} at the door was told {other:?}"
        )),
    }
}

fn refused_by_policy(run: &mut Node, who: &temper_ir::kinds::principal::Principal, case: &str) -> Result<(), Failure> {
    match at_the_door_until_decided(run, who, ("File", case, &amount(1)))? {
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        } => Ok(()),
        other => run.fail(format!(
            "{} holds no role, and filing {case} was told {other:?}",
            who.id().as_str()
        )),
    }
}

fn script(run: &mut Node) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "a_role_given_lets_its_first_move_through");
    let number = rng.choose(1_000);
    refused_by_policy(run, &person(ZOE), &format!("before-{number}"))?;
    owner_gives_the_role(run)?;
    let case = format!("filed-{number}");
    applies(run, ("File", &case, &amount(1)))?;
    applies(run, ("Log", &case, &n(1)))?;
    applies(run, ("File", &format!("filed-{number}-too"), &amount(2)))?;
    for who in [person("carl"), carols_agent(), anonymous()] {
        refused_by_policy(run, &who, &format!("not-theirs-{number}"))?;
    }
    let cases = [
        (actor_of("load-0"), "load-0".to_owned()),
        (actor_of("load-1"), "load-1".to_owned()),
    ];
    under_faults(run, &cases, &[carols_agent(), anonymous()])?;
    // The same after the seed's faults, on a case no one has asked of yet.
    applies(run, ("File", &format!("after-{number}"), &amount(3)))
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        apps: vec![(actor_of("any"), HeldBundle::of(filers_app(), served()))],
        seam: true,
        ..with_faults()
    };
    let mut run = match Node::start(seed, options) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
