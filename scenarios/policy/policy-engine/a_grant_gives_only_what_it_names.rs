//! covers = ["S-POLICY-03", "S-AUTH-05"]
//! route = "dst"
//!
//! Who a statement holds for comes from what a grant names and whose it is, and from nothing near it. A group and a
//! role of one name are two things. The app's owners are who hold ownership by a grant, and the approver's grant, a
//! consequence class and a key's use make no one an owner. A grant is its holder's, and an agent acting for a person
//! holds that person's grants and none by its own id (Sesh, decision 134: "I think it gets the person's roles."), so an
//! agent acting for an owner is an owner, and an agent a grant names by its own id holds nothing. A forbid by a group or
//! by the owners stops those it names, their agents too, and only them. An imported app is the app behind its alias, so another app is not it and
//! neither is a caller of another kind with its id, and a statement naming an alias the app does not import, which the
//! loader refuses, is never read as applying to anyone: it ends the move as an engine error.
use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::message::{Import, PinnedContract};
use temper_ir::kinds::policy::{Decision, Grantable, GroupRef, Policy, RoleRef, Statement, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::POLICY_WORK;
use temper_ir::values::{Name, OpaqueId, Type};
use temper_kernel::MakesMachine;
use temper_kernel::commit::MoveMachine;
use temper_kernel::policy::{Authority, HeldGrant};
use temper_policy::machine_for;
use temper_sim::{Options, Schedule};

use super::judge::{Asked, Ends, run_moves, shuffled};
use super::twins::{a_move, actor_of, name, opening, record_type, request_of, statement};
use crate::Ending;

const DESK: &str = "Desk";
const OPEN: &str = "DeskOpen";
const BY_OWNERS: &str = "ByOwners";
const BY_GROUP: &str = "ByGroup";
const BY_ROLE: &str = "ByRole";
const BY_IMPORT: &str = "ByImport";
const BY_NO_IMPORT: &str = "ByNoImport";
const NOT_OWNERS: &str = "NotOwners";
const NOT_GROUP: &str = "NotGroup";
const NOT_ROLE: &str = "NotRole";
/// A group and a role of one name.
const CLERKS: &str = "clerks";
const FRIEND: &str = "friend";
const STRANGER_ALIAS: &str = "stranger";
const FRIEND_APP: &str = "app-of-the-friend";
const OTHER_APP: &str = "app-of-no-friend";
const OPENER: &str = "pat";
/// Holds ownership.
const OLIVE: &str = "olive";
/// In the group of clerks.
const GRACE: &str = "grace";
/// Has the role of clerks.
const RITA: &str = "rita";
/// The approver: no owner.
const APRA: &str = "apra";
/// Holds a consequence class and a key's use: no owner, no clerk.
const KIRA: &str = "kira";
/// An agent a grant puts in the group by its own id, which an agent holds nothing by.
const AGENT_IN_GROUP: &str = "agent-in-the-group";
const RECORD: &str = "desk-0";

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn grant(holder: &str, gives: Grantable) -> HeldGrant {
    HeldGrant {
        holder: id(holder),
        gives,
    }
}

fn grants() -> Authority {
    Authority::of(vec![
        grant(OLIVE, Grantable::Ownership),
        grant(GRACE, Grantable::Group(GroupRef(name(CLERKS)))),
        grant(RITA, Grantable::Role(RoleRef(name(CLERKS)))),
        grant(APRA, Grantable::Approver),
        grant(KIRA, Grantable::ConsequenceClass(name("class"))),
        grant(
            KIRA,
            Grantable::KeyUse {
                module: name("module"),
                destination: name("destination"),
            },
        ),
        grant(AGENT_IN_GROUP, Grantable::Group(GroupRef(name(CLERKS)))),
    ])
}

fn statements() -> Vec<Statement> {
    use Decision::{Forbid, Permit};
    let group = || Who::Group(GroupRef(name(CLERKS)));
    let role = || Who::Role(RoleRef(name(CLERKS)));
    let person = || Who::Caller(CallerKind::Person);
    let on = |decision, who, action: &str| statement(decision, who, DESK, &[action], None);
    vec![
        on(Permit, person(), OPEN),
        on(Permit, Who::Owners, BY_OWNERS),
        on(Permit, group(), BY_GROUP),
        on(Permit, role(), BY_ROLE),
        on(Permit, Who::ImportedApp(name(FRIEND)), BY_IMPORT),
        on(Permit, person(), BY_NO_IMPORT),
        on(Permit, Who::ImportedApp(name(STRANGER_ALIAS)), BY_NO_IMPORT),
        on(Permit, person(), NOT_OWNERS),
        on(Forbid, Who::Owners, NOT_OWNERS),
        on(Permit, person(), NOT_GROUP),
        on(Forbid, group(), NOT_GROUP),
        on(Permit, person(), NOT_ROLE),
        on(Forbid, role(), NOT_ROLE),
    ]
}

fn app() -> App {
    let moves = [
        BY_OWNERS,
        BY_GROUP,
        BY_ROLE,
        BY_IMPORT,
        BY_NO_IMPORT,
        NOT_OWNERS,
        NOT_GROUP,
        NOT_ROLE,
    ];
    let fields: BTreeMap<Name, Type> = BTreeMap::new();
    let mut actions = vec![opening(OPEN, DESK, &fields)];
    actions.extend(moves.map(|action| a_move(action, DESK, vec![])));
    App {
        records: vec![record_type(DESK, [])],
        actions,
        rules: vec![],
        timers: vec![],
        imports: vec![Import {
            alias: name(FRIEND),
            app_id: id(FRIEND_APP),
            contract: PinnedContract { inputs: vec![] },
        }],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![name(CLERKS)],
            roles: vec![name(CLERKS)],
            statements: statements(),
        },
        limits: vec![],
    }
}

/// The machine of the app of desks, as a host makes one.
#[derive(Debug)]
struct DeskApp;
impl MakesMachine for DeskApp {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app(), grants(), POLICY_WORK.value())
    }
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), None)
}

fn agent(called: &str, of: &str) -> Principal {
    Principal::verified_agent(id(called), id(of), None)
}

fn asked(action: &str, who: &Principal, ends: Ends) -> Asked {
    Asked {
        actor: actor_of((DESK, RECORD)),
        request: request_of(RECORD, DESK, action, who, vec![]),
        ends,
    }
}

/// What a caller may do of the moves that name who: each it is not named for, it may not.
fn only(who: &Principal, named: &[&str]) -> Vec<Asked> {
    [BY_OWNERS, BY_GROUP, BY_ROLE, BY_IMPORT]
        .into_iter()
        .map(|action| {
            let ends = if named.contains(&action) {
                Ends::Applied
            } else {
                Ends::PolicyRefused
            };
            asked(action, who, ends)
        })
        .collect()
}

fn the_moves() -> Vec<Asked> {
    use Ends::{Applied, EngineError, PolicyRefused};
    let mut moves = Vec::new();
    let olive = person(OLIVE);
    let grace = person(GRACE);
    let rita = person(RITA);
    let plain = person(OPENER);
    for (who, named) in [(&olive, BY_OWNERS), (&grace, BY_GROUP), (&rita, BY_ROLE)] {
        moves.extend(only(who, &[named]));
    }
    for who in [person(APRA), person(KIRA), plain.clone(), person(FRIEND_APP)] {
        moves.extend(only(&who, &[]));
    }
    let (of_olive, of_grace, of_rita) = (
        agent("agent-of-olive", OLIVE),
        agent("agent-of-grace", GRACE),
        agent("agent-of-rita", RITA),
    );
    for (who, named) in [(&of_olive, BY_OWNERS), (&of_grace, BY_GROUP), (&of_rita, BY_ROLE)] {
        moves.extend(only(who, &[named]));
    }
    moves.extend(only(&agent(AGENT_IN_GROUP, OPENER), &[]));
    moves.extend(only(&agent(OLIVE, OPENER), &[]));
    let of_kind = |kind, called: &str| Principal::verified(kind, id(called), None);
    moves.extend(only(&of_kind(CallerKind::App, FRIEND_APP), &[BY_IMPORT]));
    moves.extend(only(&of_kind(CallerKind::App, OTHER_APP), &[]));
    moves.extend(only(&of_kind(CallerKind::Platform, FRIEND_APP), &[]));
    moves.extend(only(&of_kind(CallerKind::Anonymous, FRIEND_APP), &[]));
    // Each forbid stops those it names, and only them.
    for (action, stopped, its_agent) in [
        (NOT_OWNERS, &olive, &of_olive),
        (NOT_GROUP, &grace, &of_grace),
        (NOT_ROLE, &rita, &of_rita),
    ] {
        moves.push(asked(action, stopped, PolicyRefused));
        moves.push(asked(action, its_agent, PolicyRefused));
        moves.push(asked(action, &plain, Applied));
    }
    moves.push(asked(NOT_GROUP, &rita, Applied));
    moves.push(asked(NOT_ROLE, &grace, Applied));
    moves.push(asked(NOT_OWNERS, &person(APRA), Applied));
    // A statement that can't say who it means ends every move it covers, whoever asks.
    for who in [&plain, &olive] {
        moves.push(asked(BY_NO_IMPORT, who, EngineError));
    }
    moves
}

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "a_grant_gives_only_what_it_names");
    let opens = [asked(OPEN, &person(OPENER), Ends::Applied)];
    let moves = the_moves();
    let walk = shuffled(moves.clone(), &mut rng);
    run_moves::<DeskApp>(seed, Options::default(), &opens, moves, &walk)
}
