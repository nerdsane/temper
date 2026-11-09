//! covers = ["S-POLICY-03"]
//! route = "dst"
//!
//! A grant is what Cedar reads as a principal's parent, on a real node: what an app's statements permit by a role is
//! decided from the role's grant on the app's control actor's log, whichever node holds the record. So a person with no
//! grant is refused, the same person is let through once a current owner's move has given the role and the change has
//! had time to reach them, and is refused again once it is taken, however many holders the record has had meanwhile
//! (v1: a revoked grant resolved again, L2-093, and removed permits came back on reload, L2-112). A role is no ownership,
//! and ownership is read from the same log. The barrier itself is not asserted here (S-POLICY-04): each change is given
//! time, and what a node decides after that is what is held.
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Grantable, Policy, RecordRef, RoleRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::schema::InputSchema;
use temper_ir::values::{OpaqueId, Type};
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor, Serving};
use temper_kernel::control::{CONTROL_ACTOR, ControlRequest, GrantAsked};
use temper_kernel::served::HeldBundle;
use temper_sim::{FaultKind, Options, Step};

use super::owners::{Control, Installed, Serves, install, scenario_serving};
use crate::Ending;
use crate::auth_caller_identity::{Stop, name};

const DESK: &str = "Desk";
const THE_DESK: &str = "d1";
const LIVE: &str = "Live";
const STATUS: &str = "status";
const OPEN: &str = "Open";
/// Only an editor may.
const EDIT: &str = "Edit";
/// Only an owner may.
const SETTLE: &str = "Settle";
const EDITOR: &str = "editor";
/// Time for a change on the control actor's log to reach the node that holds the record.
const SOON_MS: u64 = 5 * 60_000;
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

fn action(called: &str, sources: Sources) -> Action {
    Action {
        name: name(called),
        record: name(DESK),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: vec![Effect::Set {
            on: Target::This,
            field: name(STATUS),
            value: Expr::Variant {
                name: name(LIVE),
                payload: None,
            },
        }],
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn permit(who: Who, called: &str) -> Statement {
    Statement {
        decision: Decision::Permit,
        who,
        what: What::Moves {
            record: RecordRef(name(DESK)),
            actions: vec![ActionRef(name(called))],
        },
        condition: None,
    }
}

fn editor() -> Grantable {
    Grantable::Role(RoleRef(name(EDITOR)))
}

/// The app: anyone may open the desk, and each of its other moves names who may by what the log gives them.
fn app() -> App {
    let live = || Sources::Statuses(vec![name(LIVE)]);
    let record = Record {
        name: name(DESK),
        fields: vec![Field {
            name: name(STATUS),
            ty: Type::Sum([(name(LIVE), None)].into()),
            index: false,
            server_derived: false,
            personal_to: None,
            initial: None,
            elements_owned_by: None,
            third_party: None,
            short_lived: None,
            sentence: None,
        }],
        status: name(STATUS),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: None,
    };
    App {
        records: vec![record],
        policy: Policy {
            groups: vec![],
            roles: vec![name(EDITOR)],
            statements: vec![
                permit(Who::Caller(CallerKind::Person), OPEN),
                permit(Who::Role(RoleRef(name(EDITOR))), EDIT),
                permit(Who::Owners, SETTLE),
            ],
        },
        actions: vec![
            action(OPEN, Sources::Absent),
            action(EDIT, live()),
            action(SETTLE, live()),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What this person's move on the desk comes to, under a key of its own.
fn decided(run: &mut Control, desk: &str, called: &str, by: &Principal) -> Result<MoveReply, Stop> {
    let request = MoveRequest {
        action: name(called),
        record: OpaqueId::new(THE_DESK.to_owned()),
        input: vec![],
        principal: by.clone(),
        key: run.key(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    let Some(reply) = run.answer_of(None, desk, &request.to_bytes()?)? else {
        return Err(format!("{called} by {by:?} was never answered").into());
    };
    Ok(MoveReply::from_bytes(&reply)?)
}

fn let_through(run: &mut Control, desk: &str, called: &str, (by, why): (&Principal, &str)) -> Result<(), Stop> {
    match decided(run, desk, called, by)? {
        MoveReply::Applied { .. } => Ok(()),
        other => Err(format!("{why}: {by:?} asked for {called}, and it answered {other:?}").into()),
    }
}

fn refused(run: &mut Control, desk: &str, called: &str, (by, why): (&Principal, &str)) -> Result<(), Stop> {
    match decided(run, desk, called, by)? {
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        } => Ok(()),
        other => Err(format!("{why}: {by:?} asked for {called}, and it answered {other:?}").into()),
    }
}

/// Time for what the control actor's log now says to reach the node that holds the record.
fn it_reaches_them(run: &mut Control) -> Result<(), Stop> {
    let nodes = run.up();
    run.sim.pass(SOON_MS, &nodes, &mut run.watch)?;
    Ok(())
}

/// The record's holder dies, and a node that has never held it takes it over, or one that has, as the seed goes.
fn its_holder_dies(run: &mut Control, desk: &str) -> Result<(), Stop> {
    let Some(holder) = run.holder_of(desk)? else {
        return Ok(());
    };
    let others: Vec<u64> = run.up().into_iter().filter(|node| *node != holder).collect();
    run.sim.apply(Step::Crash(holder), &mut run.watch)?;
    run.sim.pass(LEASE_PASSED_MS, &others, &mut run.watch)?;
    run.sim.apply(Step::Boot(holder), &mut run.watch)?;
    run.sim.drive(&mut run.watch, |_| true, |_| false)?;
    Ok(())
}

fn decisions(run: &mut Control, installed: &Installed) -> Result<(), Stop> {
    let people = &installed.people;
    let (ann, bob) = (&people.ann.principal, &people.bob.principal);
    run.hears(&installed.app)?;
    run.owners_are(&[ann])?;
    let prefix = installed.app.control.strip_suffix(CONTROL_ACTOR);
    let prefix = prefix.ok_or("a control actor is called what the kernel calls it")?;
    let desk = format!("{prefix}{DESK}-{THE_DESK}");
    let_through(run, &desk, OPEN, (ann, "anyone may open the desk"))?;

    let no_grant = "the log holds no grant of the role";
    refused(run, &desk, EDIT, (bob, no_grant))?;
    let_through(run, &desk, SETTLE, (ann, "the log holds her ownership"))?;
    refused(run, &desk, SETTLE, (bob, "the log holds no ownership of his"))?;

    let give = run.give(bob, editor(), ann);
    run.committed(&give, "an owner giving the role")?;
    it_reaches_them(run)?;
    let holds = "the control actor's log holds the role's grant";
    let_through(run, &desk, EDIT, (bob, holds))?;
    refused(run, &desk, SETTLE, (bob, "a role is no ownership"))?;
    its_holder_dies(run, &desk)?;
    let_through(run, &desk, EDIT, (bob, "a new holder reads the same log"))?;

    let take = ControlRequest::Take {
        grant: GrantAsked::of(bob.id().clone(), editor()),
        principal: ann.clone(),
        key: run.key(),
    };
    run.committed(&take, "an owner taking the role")?;
    it_reaches_them(run)?;
    let taken = "the control actor's log took the role's grant away";
    refused(run, &desk, EDIT, (bob, taken))?;
    its_holder_dies(run, &desk)?;
    refused(
        run,
        &desk,
        EDIT,
        (bob, "a new holder reads the same log, with the grant taken"),
    )
}

pub fn run(seed: u64) -> Ending {
    let serving = Serving {
        bundle: "bundle-of-desks".to_owned(),
        control_position: 0,
    };
    let faults = Options::default().faults.into_iter();
    let serves = Serves {
        bundle: HeldBundle::of(app(), serving),
        faults: faults.filter(|kind| *kind != FaultKind::DiskFull).collect(),
    };
    scenario_serving(seed, serves, install, decisions)
}
