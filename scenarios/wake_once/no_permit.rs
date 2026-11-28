//! A refusal before any wake never meets a request the step would let through (S-CLUSTER-02, S-AUTH-04): the door's
//! check that no record of a type could let its caller do this is conservative, over generated policies.
//!
//! Each seed draws apps of one record type, a document with an owner, a status and two plain fields, and three moves (a
//! first move and two of an open document). Each app's policy is a few statements, each a permit or a forbid, of a caller
//! kind, a group, a role or the app's owners, of some of its moves or of all or some of its fields (a statement's reads
//! withhold the rest), each with no condition or one on the record: its owner is the caller's person or is not, its
//! status is one or the other, a withheld field holds a value. Each app is asked, by a person or an agent acting for one,
//! under grants drawn for that person, as its node holds them: none heard yet, heard within their window, or heard longer
//! ago than that, the states a node passes through as it adopts its app's grants.
//!
//! Each request is asked of the production machine a node's door makes, `PlatformMachine` as serve's door builds one,
//! under the bundle and grants its node holds, through `ActorMachine::refused_before_it_wakes`, which the door asks before
//! any listing. Then the step's own asks of the app's door, as production makes it (`temper_policy::CedarDoors`) and
//! through the kernel's own requests, are asked of every state the document can be in, and of no document at all: a read's
//! (`ReadRequest::for_record`, the door's `readable`) and a move's (`PolicyRequest::before_its_step`, the door's `decide`),
//! which every permit a step mints passes first (S-AUTH-04), under the same grants.
//!
//! What it holds the run to:
//! - a node that has heard none of its app's grants, or heard them past their window, refuses nothing before a wake;
//! - whatever is refused before a wake, no state of the document, and no document, lets through the step's ask;
//! - a move is refused before a wake in every form a front sends it, a kernel caller's, one built under the deploy its
//!   node serves (`Conditional`), and a route's of each, or in none;
//! - some requests are refused before a wake and some go on, so neither side of the check goes untested.
//!
//! check = "a_pre_wake_refusal_meets_no_permit"
//! covers = ["S-CLUSTER-02"]
//! route = "dst"
use std::collections::BTreeMap;

use crate::{Ending, Entry, trace_of};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{
    ActionRef, Decision, GroupRef, Policy, ReadFields, RecordRef, RoleRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Text, Time, Type, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{AskedOfASet, Conditional, MoveRequest, Serving, move_of};
use temper_kernel::control::Grant;
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::outcome::ReadRequest;
use temper_kernel::platform::PlatformMachine;
use temper_kernel::policy::{
    MakesDoors, PolicyAnswer, PolicyDoor, PolicyRequest, ReadAnswer, ReadRequest as PolicyRead, RequestResource,
};
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_kernel::served::{FindsTables, HeldBundle};
use temper_kernel::{ActorMachine, MakesMachine};
use temper_policy::CedarDoors;
use temper_sim::Schedule;
use temper_step::TransitionTable;

pub const SCENARIO: Entry = Entry {
    name: "a_pre_wake_refusal_meets_no_permit",
    run: a_pre_wake_refusal_meets_no_permit,
};

/// How many apps a seed draws.
const APPS: usize = 40;
/// The record type, its fields and its moves.
const DOC: &str = "Doc";
const FIELDS: [&str; 4] = ["owner", "status", "secret", "note"];
const MOVES: [&str; 3] = ["make", "edit", "shut"];
/// The people, each by the id their grants are held under.
const PEOPLE: [&str; 2] = ["p1", "p2"];
/// The wall clock the door asks at.
const NOW_MS: u64 = 1_000_000;
/// The position of the app's control log the node serves its deploy at, which a front builds a write under.
const SERVING_AT: u64 = 1;

/// How a node holds its app's grants as its door asks.
#[derive(Clone, Copy, Debug)]
enum Held {
    /// It has adopted none yet.
    Unheard,
    /// It adopted these, and their window has not passed.
    InWindow,
    /// It adopted these longer ago than their window.
    PastWindow,
}

pub fn a_pre_wake_refusal_meets_no_permit(seed: u64) -> Ending {
    let mut draws = Schedule::stream(seed, "pre-wake policies");
    let mut said = Vec::new();
    let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
    for at in 0..APPS {
        let app = drawn_app(&mut draws);
        if let Err(why) = judged(&app, &mut draws, &mut counts) {
            return Ending::failed(trace_of(&said.join("\n")), format!("app {at} of seed {seed}: {why}"));
        }
        said.push(format!("{:?}", app.policy.statements));
    }
    let (refused, went_on) = (counts.get("refused").copied(), counts.get("went on").copied());
    if refused.unwrap_or(0) == 0 || went_on.unwrap_or(0) == 0 {
        return Ending::failed(
            trace_of(&said.join("\n")),
            format!("one side of the check went untested on seed {seed}: {counts:?}"),
        );
    }
    said.push(format!("{counts:?}"));
    eprintln!("note: pre-wake: seed {seed}: {counts:?}");
    Ending::passed(trace_of(&said.join("\n")))
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name of this scenario's app is a name")
}

/// One app of a document, with a few statements drawn.
fn drawn_app(draws: &mut Schedule) -> App {
    let field = |field: &str, ty: Type| Field {
        name: name(field),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    };
    let status = Type::Sum([(name("Open"), None), (name("Shut"), None)].into_iter().collect());
    let action = |action: &str, sources: Sources| Action {
        name: name(action),
        record: name(DOC),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: vec![],
        follow_ons: vec![],
        published: false,
        sentence: None,
    };
    let statements = (0..=draws.choose(4)).map(|_| drawn_statement(draws)).collect();
    App {
        records: vec![Record {
            name: name(DOC),
            fields: vec![
                field("owner", Type::User),
                field("status", status),
                field("secret", Type::Text),
                field("note", Type::Text),
            ],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        actions: vec![
            action("make", Sources::Absent),
            action("edit", Sources::Statuses(vec![name("Open")])),
            action("shut", Sources::Statuses(vec![name("Open")])),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![name("staff")],
            roles: vec![name("admin")],
            statements,
        },
        limits: vec![],
    }
}

fn drawn_statement(draws: &mut Schedule) -> Statement {
    let decision = if draws.choose(3) == 0 {
        Decision::Forbid
    } else {
        Decision::Permit
    };
    let who = match draws.choose(5) {
        0 => Who::Caller(CallerKind::Person),
        1 => Who::Caller(CallerKind::AgentForPerson),
        2 => Who::Group(GroupRef(name("staff"))),
        3 => Who::Role(RoleRef(name("admin"))),
        _ => Who::Owners,
    };
    let some = |draws: &mut Schedule, of: &[&str]| -> Vec<Name> {
        let picked: Vec<Name> = of
            .iter()
            .filter(|_| draws.choose(2) == 0)
            .map(|one| name(one))
            .collect();
        if picked.is_empty() {
            of.first().map(|one| name(one)).into_iter().collect()
        } else {
            picked
        }
    };
    let what = if draws.choose(2) == 0 {
        What::Moves {
            record: RecordRef(name(DOC)),
            actions: some(draws, &MOVES).into_iter().map(ActionRef).collect(),
        }
    } else {
        let fields = if draws.choose(2) == 0 {
            ReadFields::All
        } else {
            ReadFields::Only(some(draws, &FIELDS))
        };
        What::Reads {
            record: RecordRef(name(DOC)),
            fields,
        }
    };
    let of_it = |field: &str| Expr::Field {
        of: Box::new(Expr::This),
        record: name(DOC),
        field: name(field),
    };
    let equal = |one: Expr, other: Expr| Expr::Binary(BinaryOp::Equal, Box::new(one), Box::new(other));
    let person = Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    let variant = |which: &str| Expr::Variant {
        name: name(which),
        payload: None,
    };
    let text = |value: &str| Expr::Literal(Value::Text(Text::from(value)));
    let condition = match draws.choose(7) {
        0 | 1 => None,
        2 => Some(equal(of_it("owner"), person)),
        3 => Some(Expr::Unary(UnaryOp::Not, Box::new(equal(of_it("owner"), person)))),
        4 => Some(equal(of_it("status"), variant("Open"))),
        5 => Some(equal(of_it("status"), variant("Shut"))),
        _ => Some(equal(of_it("secret"), text("s1"))),
    };
    Statement {
        decision,
        who,
        what,
        condition,
    }
}

/// Each state the document can be in: its owner, status, secret and note.
fn every_document() -> Vec<BTreeMap<Name, Value>> {
    let mut each = Vec::new();
    for owner in PEOPLE {
        for status in ["Open", "Shut"] {
            for secret in ["s1", "s2"] {
                for note in ["n1", "n2"] {
                    let fields = [
                        ("owner", Value::User(OpaqueId::new(owner.to_owned()))),
                        (
                            "status",
                            Value::Sum {
                                variant: name(status),
                                payload: None,
                            },
                        ),
                        ("secret", Value::Text(Text::from(secret))),
                        ("note", Value::Text(Text::from(note))),
                    ];
                    each.push(fields.into_iter().map(|(field, value)| (name(field), value)).collect());
                }
            }
        }
    }
    each
}

/// What a node holds of one app, as its door's machine asks.
struct NodeHolds {
    bundle: HeldBundle,
    grants: Option<AdoptedGrants>,
    held: Held,
}

impl FindsTables for NodeHolds {
    fn held(&self, _app: &ScopeHandle<AppScope>) -> Option<&HeldBundle> {
        Some(&self.bundle)
    }
    fn follows(&self, _app: &ScopeHandle<AppScope>) -> bool {
        false
    }
    fn table_of(
        &self,
        _app: &ScopeHandle<AppScope>,
        _bundle: &str,
    ) -> Option<Result<TransitionTable, temper_kernel::start::BundleUnreadable>> {
        None
    }
    fn grants_of(&self, _app: &ScopeHandle<AppScope>, _wants: bool) -> Option<Option<AdoptedGrants>> {
        Some(match self.held {
            Held::Unheard => None,
            Held::InWindow | Held::PastWindow => self.grants.clone(),
        })
    }
    fn grants_in_their_window(&self, _app: &ScopeHandle<AppScope>) -> bool {
        !matches!(self.held, Held::PastWindow)
    }
}

/// Every caller, request and grants state of this app, judged.
fn judged(app: &App, draws: &mut Schedule, counts: &mut BTreeMap<&'static str, u64>) -> Result<(), String> {
    let id = "d1";
    let actor = format!("t{:032x}-a{:032x}-{}", 1, 2, name_at_the_door(&name(DOC), id));
    let Ok(RunningScope::Actor(scope)) = mint_running(&actor) else {
        return Err(format!("{actor} is no actor's name"));
    };
    let running = RunningScope::Actor(scope.clone());
    let door = CedarDoors.door_of(app, &scope.app());
    let serving = Serving {
        bundle: "bundle-pre-wake".to_owned(),
        control_position: SERVING_AT,
    };
    let now = Time(Int::from_i128(i128::from(NOW_MS)));
    let documents = every_document();
    let mut by_form: BTreeMap<String, Vec<bool>> = BTreeMap::new();
    for person in PEOPLE {
        let grants = drawn_grants(draws, person);
        let authority = grants.authority_at(&now);
        for kind in [CallerKind::Person, CallerKind::AgentForPerson] {
            let principal = match kind {
                CallerKind::AgentForPerson => Principal::verified(
                    kind,
                    OpaqueId::new(format!("agent-of-{person}")),
                    Some(OpaqueId::new(person.to_owned())),
                ),
                _ => Principal::verified(
                    kind,
                    OpaqueId::new(person.to_owned()),
                    Some(OpaqueId::new(person.to_owned())),
                ),
            };
            for (asked, body) in requests(&principal, id)? {
                for held in [Held::Unheard, Held::InWindow, Held::PastWindow] {
                    let holds = NodeHolds {
                        bundle: HeldBundle::of(app.clone(), serving.clone()).deciding_by_its_grants(),
                        grants: Some(grants.clone()),
                        held,
                    };
                    let refused = before_a_wake(&holds, &running, &body)?;
                    by_form
                        .entry(format!("{asked} by {principal:?} with grants {held:?}"))
                        .or_default()
                        .push(refused);
                    if !matches!(held, Held::InWindow) {
                        if refused {
                            return Err(format!(
                                "a node whose grants are {held:?} refused {asked} before a wake"
                            ));
                        }
                        continue;
                    }
                    *counts.entry(if refused { "refused" } else { "went on" }).or_default() += 1;
                    if !refused {
                        continue;
                    }
                    let let_through = |fields: Option<&BTreeMap<Name, Value>>| -> bool {
                        let resource = RequestResource {
                            record: name(DOC),
                            id: OpaqueId::new(id.to_owned()),
                            fields: fields.cloned().unwrap_or_default(),
                        };
                        let of = |door: &dyn PolicyDoor| match &asked {
                            Asked::Read => {
                                let read = PolicyRead::for_record(
                                    &principal,
                                    Cause::Request,
                                    now.clone(),
                                    resource.clone(),
                                    &authority,
                                );
                                matches!(door.readable(&read), ReadAnswer::Fields(fields) if !fields.is_empty())
                            }
                            Asked::Move(request) => {
                                let Some(declared) = app.action(&request.set, &request.action) else {
                                    return false;
                                };
                                let Ok(one) = move_of(app, request, declared, Cause::Request, &now) else {
                                    return false;
                                };
                                let asked = PolicyRequest::before_its_step(&one, declared, fields, &authority);
                                door.decide(&asked) == PolicyAnswer::Permit
                            }
                        };
                        match fields {
                            Some(_) => of(&door),
                            None => of(door.of_nothing().door()),
                        }
                    };
                    let through: Vec<String> = documents
                        .iter()
                        .map(Some)
                        .chain([None])
                        .filter(|fields| let_through(*fields))
                        .map(|fields| format!("{fields:?}"))
                        .collect();
                    if !through.is_empty() {
                        return Err(format!(
                            "{asked} by {principal:?} under {authority:?} was refused before a wake, and the step's ask \
                             lets it through on {through:?}, under {:?}",
                            app.policy.statements
                        ));
                    }
                }
            }
        }
    }
    let apart: Vec<&String> = by_form
        .iter()
        .filter(|(_, refused)| refused.iter().any(|one| *one != refused[0]))
        .map(|(asked, _)| asked)
        .collect();
    if !apart.is_empty() {
        return Err(format!(
            "a move was refused before a wake in one of its forms and not the other: {apart:?}, under {:?}",
            app.policy.statements
        ));
    }
    Ok(())
}

/// A request of the document, as the step asks of it.
enum Asked {
    Read,
    Move(Box<MoveRequest>),
}

impl std::fmt::Display for Asked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read => write!(f, "a read"),
            Self::Move(request) => write!(f, "a move {}", request.action.as_str()),
        }
    }
}

/// A read and each move of this document by this caller, each as the bytes its door hands its actor: a move as a
/// kernel's caller asks it, and as a route of the API asks it of the document's set.
fn requests(principal: &Principal, id: &str) -> Result<Vec<(Asked, Vec<u8>)>, String> {
    let read = ReadRequest {
        record: name(DOC),
        id: OpaqueId::new(id.to_owned()),
        principal: principal.clone(),
    };
    let mut each = vec![(Asked::Read, read.to_bytes().map_err(|why| format!("{why:?}"))?)];
    for action in MOVES {
        let request = MoveRequest {
            set: name(DOC),
            action: name(action),
            record: OpaqueId::new(id.to_owned()),
            input: vec![],
            principal: principal.clone(),
            key: format!("{id}-{action}"),
            trace_context: vec![],
            platform_positions: vec![],
            stored_bytes: None,
        };
        let body = request.to_bytes().map_err(|why| format!("{why:?}"))?;
        // As a front builds it once it has read its app's pointer: under the deploy the node serves.
        let built = Conditional {
            request: request.clone(),
            if_match: None,
            pinned: None,
            under: SERVING_AT,
        }
        .to_bytes()
        .map_err(|why| format!("{why:?}"))?;
        for asked in [body, built] {
            let routed = AskedOfASet {
                set: name(DOC),
                asked: asked.clone(),
            }
            .to_bytes()
            .map_err(|why| format!("{why:?}"))?;
            each.push((Asked::Move(Box::new(request.clone())), asked));
            each.push((Asked::Move(Box::new(request.clone())), routed));
        }
    }
    Ok(each)
}

/// Grants drawn for this person: of the group, the role and the app's ownership, each or not.
fn drawn_grants(draws: &mut Schedule, person: &str) -> AdoptedGrants {
    let holder = OpaqueId::new(person.to_owned());
    let given_by = Principal::verified(
        CallerKind::Person,
        OpaqueId::new("maker".to_owned()),
        Some(OpaqueId::new("maker".to_owned())),
    );
    let gives = [
        temper_ir::kinds::policy::Grantable::Group(GroupRef(name("staff"))),
        temper_ir::kinds::policy::Grantable::Role(RoleRef(name("admin"))),
        temper_ir::kinds::policy::Grantable::Ownership,
    ];
    let grants = gives
        .into_iter()
        .filter(|_| draws.choose(2) == 0)
        .map(|gives| Grant {
            holder: holder.clone(),
            gives,
            scope: None,
            expiry: None,
            budget: None,
            given_by: given_by.clone(),
            given_at: 0,
        })
        .collect();
    AdoptedGrants { position: 1, grants }
}

/// Whether the machine a node's door makes, under what this node holds, refuses this request before any wake.
fn before_a_wake(holds: &NodeHolds, running: &RunningScope, body: &[u8]) -> Result<bool, String> {
    let RunningScope::Actor(actor) = running else {
        return Err("no actor".to_owned());
    };
    let mut machine = PlatformMachine::machine();
    machine.runs_in(Ok(running.clone())).map_err(|why| format!("{why:?}"))?;
    machine.serves(holds, actor);
    machine
        .follow_the_pointer(None, holds, &CedarDoors, Some(running))
        .map_err(|why| format!("{why:?}"))?;
    machine.answers_through(&CedarDoors, running);
    let refused = machine
        .refused_before_it_wakes(Some(running), body, NOW_MS)
        .map_err(|why| format!("{why:?}"))?;
    Ok(refused.is_some())
}
