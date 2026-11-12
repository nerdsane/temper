//! covers = ["S-AUTH-05"]
//! route = "dst"
//!
//! A person calling for themselves is who they act for: the library says `acting_for` is `person_of` its caller, and a
//! guard reads it so. A statement's condition must read the same person, for a caller as the real door finds one, whose
//! credential says nothing of acting for anyone. So a permit for the record's owner lets its owner through and a forbid
//! of the record's banned person stops that person, in person or by an agent, and the typed value that means no person
//! is for a move with no person behind it. Each caller comes from a real credential, through the real door, and moves
//! on the real machine under its real door, in calm and under the seed's faults.
use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::expr::{Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{Decision, Policy, Statement, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::POLICY_WORK;
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::caller::{AskedMove, CallerDoor, VerifiedCaller};
use temper_kernel::commit::{MoveMachine, MoveRequest};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::policy::Authority;
use temper_policy::machine_for;
use temper_sim::{Options, Schedule};

use super::judge::{Asked, Ends, run_moves, shuffled};
use super::twins::{a_move, actor_of, equal, field, name, opening, record_type, request_of, statement};
use crate::Ending;
use crate::auth_caller_identity::{Claims, Issuer, Marks, Stop, World, door_of, in_a_world, presenting, with_faults};
use crate::workload::folded;

const CASE: &str = "Case";
const OPEN: &str = "CaseOpen";
/// A person it is theirs alone to make.
const MINE: &str = "Mine";
/// The same, for an agent acting for its person.
const MINE_BY_AGENT: &str = "MineByAgent";
/// Anyone but the person the record bans.
const NOT_BANNED: &str = "NotBanned";
/// The same, for an agent acting for its person.
const NOT_BANNED_BY_AGENT: &str = "NotBannedByAgent";
/// For a caller with no person behind it, while the record's owner is no one it acts for.
const STRANGER: &str = "Stranger";
const NOBODY_LIKE_THE_OWNER: &str = "NobodyLikeTheOwner";
/// As `MINE`, reading the caller's person rather than who it acts for.
const PERSON_IS_OWNER: &str = "PersonIsOwner";
const AGENTS_PERSON_IS_OWNER: &str = "AgentsPersonIsOwner";
const OWNER: &str = "owner";
const BANNED: &str = "banned";
const RECORD: &str = "c0";
const SITE: &str = "https://acme.example/site";
const AUDIENCE: &str = "records";

fn its_field(called: &str) -> Expr {
    Expr::Field {
        of: Box::new(Expr::This),
        record: name(CASE),
        field: name(called),
    }
}

fn acting_for() -> Expr {
    Expr::Context(Context::ActingFor)
}

fn statements() -> Vec<Statement> {
    use Decision::{Forbid, Permit};
    let person = || Who::Caller(CallerKind::Person);
    let agent = || Who::Caller(CallerKind::AgentForPerson);
    let is_owner = || Some(equal(acting_for(), its_field(OWNER)));
    let is_banned = || Some(equal(acting_for(), its_field(BANNED)));
    let person_of_caller = || Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    let person_is_owner = || Some(equal(person_of_caller(), its_field(OWNER)));
    let on = |decision, who, action: &str, condition| statement(decision, who, CASE, &[action], condition);
    vec![
        on(Permit, person(), OPEN, None),
        on(Permit, person(), MINE, is_owner()),
        on(Permit, agent(), MINE_BY_AGENT, is_owner()),
        on(Permit, person(), NOT_BANNED, None),
        on(Forbid, person(), NOT_BANNED, is_banned()),
        on(Permit, agent(), NOT_BANNED_BY_AGENT, None),
        on(Forbid, agent(), NOT_BANNED_BY_AGENT, is_banned()),
        on(Permit, Who::Caller(CallerKind::App), STRANGER, None),
        on(Forbid, Who::Caller(CallerKind::App), STRANGER, is_owner()),
        on(Permit, Who::Caller(CallerKind::App), NOBODY_LIKE_THE_OWNER, is_owner()),
        on(Permit, person(), PERSON_IS_OWNER, person_is_owner()),
        on(Permit, agent(), AGENTS_PERSON_IS_OWNER, person_is_owner()),
    ]
}

fn app() -> App {
    let fields: BTreeMap<Name, Type> = [(name(BANNED), Type::User)].into();
    let moves = [
        MINE,
        MINE_BY_AGENT,
        NOT_BANNED,
        NOT_BANNED_BY_AGENT,
        STRANGER,
        NOBODY_LIKE_THE_OWNER,
        PERSON_IS_OWNER,
        AGENTS_PERSON_IS_OWNER,
    ];
    let mut actions = vec![opening(OPEN, CASE, &fields)];
    actions.extend(moves.map(|action| a_move(action, CASE, vec![])));
    App {
        records: vec![record_type(CASE, [field(BANNED, Type::User)])],
        actions,
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: statements(),
        },
        limits: vec![],
    }
}

/// The machine of the app of cases, as a host makes one.
#[derive(Debug)]
struct CaseApp;
impl MakesMachine for CaseApp {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app(), Authority::default(), POLICY_WORK.value())
    }
}

/// Who calls, each as the door found it.
struct Callers {
    ann: VerifiedCaller,
    bob: VerifiedCaller,
    agent_of_ann: VerifiedCaller,
    agent_of_bob: VerifiedCaller,
}

fn verified(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<Callers, Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, SITE, 1);
    world.bind(&tenant, &site, AUDIENCE, Marks::PEOPLE)?;
    let now = world.now_ms();
    let found = |world: &mut World<PlatformMachine>, claims: Claims, who: &str| {
        world.verified(door, &presenting(&site.signed(&claims)), who)
    };
    let ann = Claims::of(AUDIENCE, "subject-ann", now);
    let bob = Claims::of(AUDIENCE, "subject-bob", now);
    Ok(Callers {
        ann: found(world, ann.clone(), "ann")?,
        bob: found(world, bob.clone(), "bob")?,
        agent_of_ann: found(world, ann.by_program("a-program"), "ann's agent")?,
        agent_of_bob: found(world, bob.by_program("a-program"), "bob's agent")?,
    })
}

/// A move of this caller, by the door's own making when the door lets it through.
fn asked(door: &CallerDoor, who: &VerifiedCaller, action: &str, input: Vec<(String, Value)>, ends: Ends) -> Asked {
    let arrival = temper_kernel::caller::Arrival::default();
    let move_asked = AskedMove {
        set: name(CASE),
        action: name(action),
        record: OpaqueId::new(RECORD.to_owned()),
        input: input.clone(),
        key: String::new(),
        trace_context: vec![],
    };
    let request: MoveRequest = door
        .move_from(who, &arrival, move_asked, &app().policy)
        .unwrap_or_else(|_| request_of(RECORD, CASE, action, &who.principal, input));
    Asked {
        actor: actor_of((CASE, RECORD)),
        request,
        ends,
    }
}

fn no_person_behind_it() -> Principal {
    Principal::verified(CallerKind::App, OpaqueId::new("service".to_owned()), None)
}

fn moves_of(door: &CallerDoor, callers: &Callers) -> Vec<Asked> {
    use Ends::{Applied, PolicyRefused};
    let from_a_service = |action: &str, ends| Asked {
        actor: actor_of((CASE, RECORD)),
        request: request_of(RECORD, CASE, action, &no_person_behind_it(), vec![]),
        ends,
    };
    vec![
        asked(door, &callers.ann, MINE, vec![], Applied),
        asked(door, &callers.bob, MINE, vec![], PolicyRefused),
        asked(door, &callers.agent_of_ann, MINE_BY_AGENT, vec![], Applied),
        asked(door, &callers.agent_of_bob, MINE_BY_AGENT, vec![], PolicyRefused),
        asked(door, &callers.ann, NOT_BANNED, vec![], Applied),
        asked(door, &callers.bob, NOT_BANNED, vec![], PolicyRefused),
        asked(door, &callers.agent_of_ann, NOT_BANNED_BY_AGENT, vec![], Applied),
        asked(door, &callers.agent_of_bob, NOT_BANNED_BY_AGENT, vec![], PolicyRefused),
        asked(door, &callers.ann, PERSON_IS_OWNER, vec![], Applied),
        asked(door, &callers.bob, PERSON_IS_OWNER, vec![], PolicyRefused),
        asked(door, &callers.agent_of_ann, AGENTS_PERSON_IS_OWNER, vec![], Applied),
        asked(
            door,
            &callers.agent_of_bob,
            AGENTS_PERSON_IS_OWNER,
            vec![],
            PolicyRefused,
        ),
        from_a_service(STRANGER, Applied),
        from_a_service(NOBODY_LIKE_THE_OWNER, PolicyRefused),
    ]
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let callers = match in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| {
        verified(world, &door, seed)
    }) {
        Ok(callers) => callers,
        Err(ending) => return ending,
    };
    let Some(bob) = callers.bob.principal.person().cloned() else {
        return Ending::failed(folded(&traces), "the door found bob with no person");
    };
    let open = asked(
        &door,
        &callers.ann,
        OPEN,
        vec![(BANNED.to_owned(), Value::User(bob))],
        Ends::Applied,
    );
    let moves = moves_of(&door, &callers);
    let walk = shuffled(
        moves.clone(),
        &mut Schedule::stream(seed, "acting_for_is_the_person_behind_the_move"),
    );
    let ending = run_moves::<CaseApp>(seed, Options::default(), &[open], moves, &walk);
    traces.push(ending.trace.clone());
    match ending.failed {
        Some(failed) => Ending::failed(folded(&traces), failed),
        None => Ending::passed(folded(&traces)),
    }
}
