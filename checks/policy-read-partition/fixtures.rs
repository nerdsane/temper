//! `checks/49-policy-read-partition` (S-POLICY-02, S-READ-01): Cedar read checks evaluate only the statements
//! that apply to the record's reads, once per distinct field policy group, while staying equivalent to a direct
//! full-policy-set Cedar evaluation on every fixture (including conditional forbids and evaluation errors).
//!
//! The script builds this file against v2's production crates and `cedar_policy_core`, and runs it.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

use cedar_policy_core::ast as cedar;
use cedar_policy_core::authorizer::{Authorizer as CedarEngine, Decision as CedarDecision};
use cedar_policy_core::entities::{Entities, NoEntitiesSchema, TCComputation};
use cedar_policy_core::extensions::Extensions;
use cedar_policy_core::parser::parse_policyset;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{
    ActionRef, AppChange, AppPart, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, RoleRef, Statement,
    What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record, STAMP_NAMES};
use temper_ir::limits::{Count, POLICY_WORK};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::policy::{
    ActingFor, Authority, DecidedBy, HeldGrant, PolicyAnswer, Authorizer, PolicyRequest, ReadAnswer, ReadRequest,
    RequestPrincipal, RequestResource,
};
use temper_policy::CedarAuthorizer;

const LIVE: &str = "Live";
const POST: &str = "Post";
const NOTE: &str = "Note";
const SILENT: &str = "Silent";
const CLERKS: &str = "clerks";
const AUDITORS: &str = "auditors";

fn name(text: &str) -> Name {
    Name::parse(text).expect("fixture name is valid")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned().into())
}

fn number(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn at_noon() -> Time {
    Time(Int::from_i128(1_000))
}

fn live() -> Value {
    Value::Sum {
        variant: name(LIVE),
        payload: None,
    }
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

fn field(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn record_def(called: &str, fields: &[(&str, Type)]) -> Record {
    let live_sum: BTreeMap<Name, Option<Type>> = [(name(LIVE), None)].into();
    let mut all = vec![field("status", Type::Sum(live_sum.into()))];
    for (k, ty) in fields {
        all.push(field(k, ty.clone()));
    }
    Record {
        name: name(called),
        fields: all,
        status: name("status"),
        status_sentences: BTreeMap::new().into(),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: None,
    }
}

fn dummy_action(record: &str, act: &str) -> Action {
    Action {
        name: name(act),
        record: name(record),
        sources: Sources::Absent,
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects: Vec::new(),
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    }
}

fn owner_is_person(record: &str) -> Expr {
    let owner = Expr::Field {
        of: Box::new(Expr::This),
        record: name(record),
        field: name("owner"),
    };
    let who = Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    Expr::Binary(BinaryOp::Equal, Box::new(owner), Box::new(who))
}

fn field_equals_text(record: &str, field_name: &str, expected: &str) -> Expr {
    let lhs = Expr::Field {
        of: Box::new(Expr::This),
        record: name(record),
        field: name(field_name),
    };
    Expr::Binary(BinaryOp::Equal, Box::new(lhs), Box::new(Expr::Literal(text(expected))))
}

fn field_set(fields: &[&str]) -> BTreeSet<Name> {
    fields.iter().map(|one| name(one)).collect()
}

// ---- Independent direct-Cedar full-policy-set reference evaluator ----

#[derive(Debug, PartialEq, Eq)]
enum RefAnswer {
    Fields(BTreeSet<Name>),
    Error,
}

fn expr_reads_record(expr: &Expr) -> bool {
    match expr {
        Expr::This => true,
        Expr::Field { of, .. } => expr_reads_record(of),
        Expr::Unary(_, inner) => expr_reads_record(inner),
        Expr::Binary(_, left, right) => expr_reads_record(left) || expr_reads_record(right),
        _ => false,
    }
}

fn escape_cedar_str(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn expr_to_cedar(expr: &Expr) -> String {
    match expr {
        Expr::Field { of, field, .. } if matches!(of.as_ref(), Expr::This) => {
            format!("context.resource.{}", field.as_str())
        }
        Expr::Unary(UnaryOp::PersonOf, inner) if matches!(inner.as_ref(), Expr::Context(Context::Principal)) => {
            "context.person".to_owned()
        }
        Expr::Input(key) => format!("context.input.{}", key.as_str()),
        Expr::Literal(Value::Text(s)) => format!("\"{}\"", escape_cedar_str(s.as_str())),
        Expr::Literal(Value::Int(n)) => n.to_decimal(),
        Expr::Binary(BinaryOp::Equal, l, r) => format!("({} == {})", expr_to_cedar(l), expr_to_cedar(r)),
        Expr::Binary(BinaryOp::NotEqual, l, r) => format!("({} != {})", expr_to_cedar(l), expr_to_cedar(r)),
        other => panic!("direct Cedar reference: unsupported fixture expr {other:?}"),
    }
}

fn declared_field_names(app: &App, record: &Name) -> Vec<String> {
    let mut out: Vec<String> = app
        .records
        .iter()
        .find(|r| &r.name == record)
        .map(|r| r.fields.iter().map(|f| f.name.as_str().to_owned()).collect())
        .unwrap_or_default();
    for stamp in STAMP_NAMES {
        out.push(stamp.to_owned());
    }
    out
}

fn build_full_cedar_set(app: &App, of_nothing: bool) -> cedar::PolicySet {
    let mut source = String::new();
    for (idx, stmt) in app.policy.statements.iter().enumerate() {
        if of_nothing && stmt.condition.as_ref().is_some_and(expr_reads_record) {
            continue;
        }
        let effect = match stmt.decision {
            Decision::Permit => "permit",
            Decision::Forbid => "forbid",
        };
        let principal = match &stmt.who {
            Who::Caller(CallerKind::Person) => "principal is Platform::Person".to_owned(),
            Who::Caller(CallerKind::AgentForPerson) => "principal is Platform::AgentForPerson".to_owned(),
            Who::Caller(CallerKind::App) => "principal is Platform::App".to_owned(),
            Who::Caller(CallerKind::Platform) => "principal is Platform::Platform".to_owned(),
            Who::Caller(CallerKind::Anonymous) => "principal is Platform::Anonymous".to_owned(),
            Who::Caller(CallerKind::Hook) => "principal is Platform::Hook".to_owned(),
            Who::Group(GroupRef(g)) => format!("principal in App::Group::\"{}\"", escape_cedar_str(g.as_str())),
            Who::Role(RoleRef(r)) => format!("principal in App::Role::\"{}\"", escape_cedar_str(r.as_str())),
            Who::Owners => "principal in App::Owners::\"owners\"".to_owned(),
            Who::AgentOfKind(k) => format!("principal in Platform::AgentKind::\"{}\"", escape_cedar_str(k.as_str())),
            Who::ImportedApp(a) => format!("principal == Platform::App::\"{}\"", escape_cedar_str(a.as_str())),
        };
        let actions: Vec<String> = match &stmt.what {
            What::Moves { record, actions } => actions
                .iter()
                .map(|a| format!("App::Action::\"Move:{}.{}\"", record.0.as_str(), a.0.as_str()))
                .collect(),
            What::Reads { record, fields } => match fields {
                ReadFields::All => declared_field_names(app, &record.0)
                    .into_iter()
                    .map(|f| format!("App::Action::\"Read:{}.{}\"", record.0.as_str(), f))
                    .collect(),
                ReadFields::Only(fs) => fs
                    .iter()
                    .map(|f| format!("App::Action::\"Read:{}.{}\"", record.0.as_str(), f.as_str()))
                    .collect(),
            },
            What::ReadsOfApp(part) => vec![format!("App::Action::\"ReadPart:{}\"", part.name().as_str())],
            What::ChangesOfApp(change) => vec![format!("App::Action::\"ChangeOfApp:{}\"", change.name().as_str())],
        };
        let action_clause = format!("action in [{}]", actions.join(", "));
        // An authorizer with no scope knows no app as itself, so a permit to the app itself lets no app in there.
        let knows_no_app_as_itself = stmt.who == Who::Caller(CallerKind::App) && stmt.decision == Decision::Permit;
        let when_clause = match (&stmt.condition, knows_no_app_as_itself) {
            (_, true) => " when { false }".to_owned(),
            (Some(cond), false) => format!(" when {{ {} }}", expr_to_cedar(cond)),
            (None, false) => String::new(),
        };
        source.push_str(&format!(
            "@id(\"ref-{idx}\")\n{effect}({principal}, {action_clause}, resource){when_clause};\n"
        ));
    }
    parse_policyset(&source).expect("direct Cedar reference policyset parses")
}

fn cedar_uid(ty: &str, eid: &str) -> cedar::EntityUID {
    let entity_type: cedar::EntityType = ty.parse().expect("valid cedar EntityType");
    cedar::EntityUID::from_components(entity_type, cedar::Eid::new(eid), None)
}

fn value_to_cedar_expr(val: &Value) -> cedar::RestrictedExpr {
    match val {
        Value::Text(s) => cedar::RestrictedExpr::val(s.as_str()),
        Value::Int(n) => {
            let v = i64::try_from(n.small().expect("fixture int fits i128")).expect("fixture int fits i64");
            cedar::RestrictedExpr::val(v)
        }
        Value::User(u) => cedar::RestrictedExpr::val(cedar_uid("Platform::User", u.as_str())),
        Value::Time(t) => {
            let v = i64::try_from(t.0.small().expect("fixture time fits i128")).expect("fixture time fits i64");
            cedar::RestrictedExpr::val(v)
        }
        Value::Sum { variant, .. } => {
            cedar::RestrictedExpr::record([("variant".into(), cedar::RestrictedExpr::val(variant.as_str()))])
                .expect("valid sum record")
        }
        other => panic!("direct Cedar reference: unsupported fixture value {other:?}"),
    }
}

/// Evaluates EVERY field of `request` independently against the full, unpartitioned Cedar policy set.
fn direct_cedar_readable(app: &App, request: &ReadRequest, of_nothing: bool) -> RefAnswer {
    let full_set = build_full_cedar_set(app, of_nothing);
    let p_type = match request.principal.kind {
        CallerKind::Person => "Platform::Person",
        CallerKind::AgentForPerson => "Platform::AgentForPerson",
        CallerKind::App => "Platform::App",
        CallerKind::Platform => "Platform::Platform",
        CallerKind::Anonymous => "Platform::Anonymous",
        CallerKind::Hook => "Platform::Hook",
    };
    let principal_uid = cedar_uid(p_type, request.principal.id.as_str());
    let mut principal_entity = cedar::Entity::with_uid(principal_uid.clone());
    for g in &request.principal.groups {
        principal_entity.add_parent(cedar_uid("App::Group", g.as_str()));
    }
    for r in &request.principal.roles {
        principal_entity.add_parent(cedar_uid("App::Role", r.as_str()));
    }
    if request.principal.owner {
        principal_entity.add_parent(cedar_uid("App::Owners", "owners"));
    }
    if let Some(kind) = &request.principal.agent_kind {
        principal_entity.add_parent(cedar_uid("Platform::AgentKind", kind.as_str()));
    } else if request.principal.kind == CallerKind::AgentForPerson {
        principal_entity.add_parent(cedar_uid("Platform::NoAgentKind", "unknown"));
    }
    let entities = Entities::from_entities(
        [principal_entity],
        None::<&NoEntitiesSchema>,
        TCComputation::AssumeAlreadyComputed,
        Extensions::none(),
    )
    .expect("valid reference entities");

    let person_uid = match (request.principal.kind, &request.acting_for) {
        (CallerKind::Person, _) => cedar_uid("Platform::User", request.principal.id.as_str()),
        (_, ActingFor::Person(p)) => cedar_uid("Platform::User", p.as_str()),
        (_, ActingFor::NoPerson) => cedar_uid("Platform::NoPerson", "person"),
    };
    let res_pairs: Vec<(_, cedar::RestrictedExpr)> = request
        .resource
        .fields
        .iter()
        .map(|(k, v)| (k.as_str().into(), value_to_cedar_expr(v)))
        .collect();
    let res_record = cedar::RestrictedExpr::record(res_pairs).expect("valid resource record");
    let empty_input = cedar::RestrictedExpr::record([]).expect("empty input record");
    let ctx_expr = cedar::RestrictedExpr::record([
        ("person".into(), cedar::RestrictedExpr::val(person_uid)),
        ("resource".into(), res_record),
        ("input".into(), empty_input),
    ])
    .expect("valid context record");
    let context = cedar::Context::from_expr(ctx_expr.as_borrowed(), Extensions::none()).expect("valid context");
    let resource_uid = cedar_uid(
        "App::Record",
        &format!("{}.{}", request.resource.record.as_str(), request.resource.id.as_str()),
    );

    let candidate_fields: Vec<Name> = if of_nothing {
        declared_field_names(app, &request.resource.record)
            .into_iter()
            .map(|f| name(&f))
            .collect()
    } else {
        request.resource.fields.keys().cloned().collect()
    };

    let authorizer = CedarEngine::new();
    let known = |uid| cedar::EntityUIDEntry::known(uid, None);
    let mut allowed = BTreeSet::new();
    for field_name in candidate_fields {
        let action_uid = cedar_uid(
            "App::Action",
            &format!("Read:{}.{}", request.resource.record.as_str(), field_name.as_str()),
        );
        let cedar_req = cedar::Request::new_unchecked(
            known(principal_uid.clone()),
            known(action_uid),
            known(resource_uid.clone()),
            Some(context.clone()),
        );
        let response = authorizer.is_authorized(cedar_req, &full_set, &entities);
        if !response.diagnostics.errors.is_empty() {
            return RefAnswer::Error;
        }
        if response.decision == CedarDecision::Allow {
            allowed.insert(field_name);
        }
    }
    RefAnswer::Fields(allowed)
}

fn assert_matches_reference(
    label: &str,
    app: &App,
    req: &ReadRequest,
    of_nothing: bool,
    answer: &ReadAnswer,
    broken: &mut Vec<String>,
) {
    let expected = direct_cedar_readable(app, req, of_nothing);
    let actual = match answer {
        ReadAnswer::Fields(fs) => RefAnswer::Fields(fs.iter().cloned().collect()),
        ReadAnswer::EngineError { .. } => RefAnswer::Error,
    };
    if actual != expected {
        broken.push(format!(
            "{label}: diverged from direct full-set Cedar reference: authorizer={actual:?}, reference={expected:?}"
        ));
    }
}

// ---- Fixture app & records ----

/// A multi-record app shaped like Arni Ops: 20 unrelated records with 200+ move/read/part/change statements,
/// plus:
/// - `Post` (11 fields): 2 `ReadFields::All` statements (no `Only` statements -> 1 equivalence class).
/// - `Note` (10 fields): `All` permit for persons, `Only([secret])` unconditional forbid for auditors,
///   `Only([body])` conditional forbid for auditors when `tag == "embargoed"`, `Only([title])` permit for
///   clerks, `Only([internal])` permit for owner -> 5 equivalence classes.
/// - `Silent` (8 fields): 0 read statements -> 0 equivalence classes.
fn large_app() -> App {
    let mut records = Vec::new();
    let mut actions = Vec::new();
    let mut statements = Vec::new();

    // Post: status + 8 declared fields + created + updated = 11 fields when populated
    records.push(record_def(
        POST,
        &[
            ("owner", Type::User),
            ("title", Type::Text),
            ("body", Type::Text),
            ("thread", Type::Text),
            ("author", Type::Text),
            ("to", Type::Text),
            ("about", Type::Text),
            ("place", Type::Text),
        ],
    ));
    actions.push(dummy_action(POST, "PostAdd"));
    statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Moves {
            record: RecordRef(name(POST)),
            actions: vec![ActionRef(name("PostAdd"))],
        },
        condition: None,
    });
    statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Reads {
            record: RecordRef(name(POST)),
            fields: ReadFields::All,
        },
        condition: None,
    });
    statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::AgentForPerson),
        what: What::Reads {
            record: RecordRef(name(POST)),
            fields: ReadFields::All,
        },
        condition: Some(owner_is_person(POST)),
    });

    // Note: status + 7 declared fields + created + updated = 10 fields when populated
    records.push(record_def(
        NOTE,
        &[
            ("owner", Type::User),
            ("title", Type::Text),
            ("body", Type::Text),
            ("tag", Type::Text),
            ("note_a", Type::Text),
            ("internal", Type::Text),
            ("secret", Type::Text),
        ],
    ));
    statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Reads {
            record: RecordRef(name(NOTE)),
            fields: ReadFields::All,
        },
        condition: None,
    });
    statements.push(Statement {
        decision: Decision::Forbid,
        who: Who::Role(RoleRef(name(AUDITORS))),
        what: What::Reads {
            record: RecordRef(name(NOTE)),
            fields: ReadFields::Only(vec![name("secret")]),
        },
        condition: None,
    });
    // Conditional forbid: auditors cannot read Note.body when tag == "embargoed"
    statements.push(Statement {
        decision: Decision::Forbid,
        who: Who::Role(RoleRef(name(AUDITORS))),
        what: What::Reads {
            record: RecordRef(name(NOTE)),
            fields: ReadFields::Only(vec![name("body")]),
        },
        condition: Some(field_equals_text(NOTE, "tag", "embargoed")),
    });
    statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Group(GroupRef(name(CLERKS))),
        what: What::Reads {
            record: RecordRef(name(NOTE)),
            fields: ReadFields::Only(vec![name("title")]),
        },
        condition: None,
    });
    statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::AgentForPerson),
        what: What::Reads {
            record: RecordRef(name(NOTE)),
            fields: ReadFields::Only(vec![name("internal")]),
        },
        condition: Some(owner_is_person(NOTE)),
    });

    // Silent: status + 5 declared fields + created + updated = 8 fields, 0 read statements
    records.push(record_def(
        SILENT,
        &[
            ("a", Type::Text),
            ("b", Type::Text),
            ("c", Type::Text),
            ("d", Type::Text),
            ("e", Type::Text),
        ],
    ));

    // 20 unrelated records, each with 10 statements (200 unrelated statements)
    for i in 0..20 {
        let rec_name = format!("Other{i}");
        records.push(record_def(
            &rec_name,
            &[("owner", Type::User), ("x", Type::Text), ("y", Type::Text)],
        ));
        for j in 0..8 {
            let act_name = format!("Other{i}Act{j}");
            actions.push(dummy_action(&rec_name, &act_name));
            statements.push(Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::Person),
                what: What::Moves {
                    record: RecordRef(name(&rec_name)),
                    actions: vec![ActionRef(name(&act_name))],
                },
                condition: None,
            });
        }
        statements.push(Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(&rec_name)),
                fields: ReadFields::All,
            },
            condition: None,
        });
        statements.push(Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::AgentForPerson),
            what: What::Reads {
                record: RecordRef(name(&rec_name)),
                fields: ReadFields::Only(vec![name("x")]),
            },
            condition: Some(owner_is_person(&rec_name)),
        });
    }
    statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::ReadsOfApp(AppPart::Status),
        condition: None,
    });
    statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::ChangesOfApp(AppChange::Propose),
        condition: None,
    });

    App {
        records,
        actions,
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy {
            groups: vec![name(CLERKS)],
            roles: vec![name(AUDITORS)],
            statements,
        },
        limits: Vec::new(),
    }
}

fn post_resource(owner: &str) -> RequestResource {
    let mut fields = BTreeMap::new();
    fields.insert(name("status"), live());
    fields.insert(name("owner"), Value::User(id(owner)));
    fields.insert(name("title"), text("hello"));
    fields.insert(name("body"), text("world"));
    fields.insert(name("thread"), text("t1"));
    fields.insert(name("author"), text(owner));
    fields.insert(name("to"), text("all"));
    fields.insert(name("about"), text("topic"));
    fields.insert(name("place"), text("open"));
    fields.insert(name("created"), Value::Time(at_noon()));
    fields.insert(name("updated"), Value::Time(at_noon()));
    RequestResource {
        record: name(POST),
        id: id("post-1"),
        fields,
    }
}

fn note_resource(owner: &str, tag: &str) -> RequestResource {
    let mut fields = BTreeMap::new();
    fields.insert(name("status"), live());
    fields.insert(name("owner"), Value::User(id(owner)));
    fields.insert(name("title"), text("t"));
    fields.insert(name("body"), text("b"));
    fields.insert(name("tag"), text(tag));
    fields.insert(name("note_a"), text("a"));
    fields.insert(name("internal"), text("in"));
    fields.insert(name("secret"), text("shh"));
    fields.insert(name("created"), Value::Time(at_noon()));
    fields.insert(name("updated"), Value::Time(at_noon()));
    RequestResource {
        record: name(NOTE),
        id: id("note-1"),
        fields,
    }
}

fn silent_resource() -> RequestResource {
    let mut fields = BTreeMap::new();
    fields.insert(name("status"), live());
    for k in ["a", "b", "c", "d", "e"] {
        fields.insert(name(k), text(k));
    }
    fields.insert(name("created"), Value::Time(at_noon()));
    fields.insert(name("updated"), Value::Time(at_noon()));
    RequestResource {
        record: name(SILENT),
        id: id("silent-1"),
        fields,
    }
}

fn grants() -> Authority {
    Authority::of(vec![
        HeldGrant {
            holder: id("carol"),
            gives: Grantable::Role(RoleRef(name(AUDITORS))),
        },
        HeldGrant {
            holder: id("bob"),
            gives: Grantable::Group(GroupRef(name(CLERKS))),
        },
    ])
}

fn check_uniform_post(app: &App, authorizer: &CedarAuthorizer, auth: &Authority, broken: &mut Vec<String>) {
    let all_post = [
        "status", "owner", "title", "body", "thread", "author", "to", "about", "place", "created", "updated",
    ];
    let alice = person("alice");
    let agent_alice = Principal::verified_agent(id("agent-1"), id("alice"), None);
    let agent_bob = Principal::verified_agent(id("agent-2"), id("bob"), None);
    let platform = Principal::verified(CallerKind::Platform, id("platform"), None);

    let cases: [(&str, Principal, &[&str]); 4] = [
        ("person reads all 11 Post fields", alice, &all_post),
        ("owner agent reads all 11 Post fields", agent_alice, &all_post),
        ("non-owner agent reads 0 Post fields", agent_bob, &[]),
        ("platform reads 0 Post fields (StartHook::recovered)", platform, &[]),
    ];

    for (label, who, expected) in cases {
        let req = ReadRequest::for_record(&who, Cause::Request, at_noon(), post_resource("alice"), auth);
        let (answer, counts) = authorizer.readable_counted(&req);
        assert_matches_reference(label, app, &req, false, &answer, broken);
        match answer {
            ReadAnswer::Fields(got) => {
                let got_set: BTreeSet<Name> = got.into_iter().collect();
                if got_set != field_set(expected) {
                    broken.push(format!("{label}: wrong fields {got_set:?}"));
                }
            }
            other => broken.push(format!("{label}: unexpected {other:?}")),
        }
        if counts.authorizer_calls > 1 {
            broken.push(format!(
                "{label}: expected <= 1 authorizer call for 11-field uniform Post, got {}",
                counts.authorizer_calls
            ));
        }
        if counts.statement_evaluations > 2 {
            broken.push(format!(
                "{label}: expected <= 2 statement evaluations for Post (2 read statements), got {}",
                counts.statement_evaluations
            ));
        }
    }
}

fn check_mixed_note(app: &App, authorizer: &CedarAuthorizer, auth: &Authority, broken: &mut Vec<String>) {
    let all_note = [
        "status", "owner", "title", "body", "tag", "note_a", "internal", "secret", "created", "updated",
    ];
    let but_secret = [
        "status", "owner", "title", "body", "tag", "note_a", "internal", "created", "updated",
    ];
    let but_secret_and_body = [
        "status", "owner", "title", "tag", "note_a", "internal", "created", "updated",
    ];
    let alice = person("alice");
    let carol = person("carol");
    let clerk_agent = Principal::verified_agent(id("clerk-agent"), id("bob"), None);
    let owner_agent = Principal::verified_agent(id("owner-agent"), id("alice"), None);
    let stranger = Principal::verified(CallerKind::Anonymous, id("stranger"), None);

    let cases: [(&str, Principal, &str, &[&str]); 7] = [
        ("person reads all 10 Note fields", alice.clone(), "g", &all_note),
        ("person ignores auditor conditional forbid on embargoed Note", alice, "embargoed", &all_note),
        ("auditor carol has secret forbidden (tag=g, body readable)", carol.clone(), "g", &but_secret),
        (
            "auditor carol has secret and conditional body forbidden (tag=embargoed)",
            carol,
            "embargoed",
            &but_secret_and_body,
        ),
        ("clerk agent reads only title", clerk_agent, "g", &["title"]),
        ("owner agent reads only internal", owner_agent, "g", &["internal"]),
        ("stranger reads nothing", stranger, "g", &[]),
    ];

    for (label, who, tag, expected) in cases {
        let req = ReadRequest::for_record(&who, Cause::Request, at_noon(), note_resource("alice", tag), auth);
        let (answer, counts) = authorizer.readable_counted(&req);
        assert_matches_reference(label, app, &req, false, &answer, broken);
        match answer {
            ReadAnswer::Fields(got) => {
                let got_set: BTreeSet<Name> = got.into_iter().collect();
                if got_set != field_set(expected) {
                    broken.push(format!("{label}: wrong fields {got_set:?}"));
                }
            }
            other => broken.push(format!("{label}: unexpected {other:?}")),
        }
        // 5 distinct equivalence classes: {secret} (2), {body} (2), {title} (2), {internal} (2), {other 6} (1) => <= 5 calls, <= 9 evals.
        if counts.authorizer_calls > 5 {
            broken.push(format!(
                "{label}: expected <= 5 authorizer calls for 5 Note field classes, got {}",
                counts.authorizer_calls
            ));
        }
        if counts.statement_evaluations > 9 {
            broken.push(format!(
                "{label}: expected <= 9 statement evaluations across 5 Note field classes, got {}",
                counts.statement_evaluations
            ));
        }
    }
}

fn check_silent_and_edges(app: &App, authorizer: &CedarAuthorizer, auth: &Authority, broken: &mut Vec<String>) {
    let alice = person("alice");
    // 1. Silent record with 0 read statements: 0 authorizer calls, 0 evaluations
    let req = ReadRequest::for_record(&alice, Cause::Request, at_noon(), silent_resource(), auth);
    let (answer, counts) = authorizer.readable_counted(&req);
    assert_matches_reference("Silent record", app, &req, false, &answer, broken);
    if answer != ReadAnswer::Fields(Vec::new()) {
        broken.push(format!("Silent record with no read statements answered {answer:?}"));
    }
    if counts.authorizer_calls != 0 || counts.statement_evaluations != 0 {
        broken.push(format!(
            "Silent record with 0 read statements ran {} calls / {} statement evals",
            counts.authorizer_calls, counts.statement_evaluations
        ));
    }

    // 2. Extra undeclared field is NOT covered by ReadFields::All and stays withheld
    let mut extra = post_resource("alice");
    extra.fields.insert(name("undeclared_field"), text("hidden"));
    let req = ReadRequest::for_record(&alice, Cause::Request, at_noon(), extra, auth);
    let extra_answer = authorizer.readable(&req);
    assert_matches_reference("undeclared field on Post", app, &req, false, &extra_answer, broken);
    match extra_answer {
        ReadAnswer::Fields(got) => {
            if got.contains(&name("undeclared_field")) {
                broken.push("undeclared field was permitted by ReadFields::All".to_owned());
            }
        }
        other => broken.push(format!("undeclared field read answered {other:?}")),
    }

    // 3. read_decided_by returns Permit, NoStatement, and Forbid accurately
    let mut forbid_all_app = app.clone();
    forbid_all_app.policy.statements.push(Statement {
        decision: Decision::Forbid,
        who: Who::Role(RoleRef(name(AUDITORS))),
        what: What::Reads {
            record: RecordRef(name(POST)),
            fields: ReadFields::All,
        },
        condition: None,
    });
    let forbid_authorizer = CedarAuthorizer::new(&forbid_all_app, POLICY_WORK.value());
    let carol = person("carol");
    let post_carol = ReadRequest::for_record(&carol, Cause::Request, at_noon(), post_resource("alice"), auth);
    let (forbid_carol_ans, _) = forbid_authorizer.readable_counted(&post_carol);
    assert_matches_reference("forbid all Post fields (carol)", &forbid_all_app, &post_carol, false, &forbid_carol_ans, broken);
    if !matches!(
        forbid_authorizer.read_decided_by(&post_carol),
        DecidedBy::Forbid {
            on_condition: false,
            ..
        }
    ) {
        broken.push(format!(
            "forbid on all Post fields gave {:?}",
            forbid_authorizer.read_decided_by(&post_carol)
        ));
    }
    let post_alice = ReadRequest::for_record(&alice, Cause::Request, at_noon(), post_resource("alice"), auth);
    let (forbid_alice_ans, _) = forbid_authorizer.readable_counted(&post_alice);
    assert_matches_reference("forbid all Post fields (alice)", &forbid_all_app, &post_alice, false, &forbid_alice_ans, broken);
    if forbid_authorizer.read_decided_by(&post_alice) != DecidedBy::Permit {
        broken.push("permit on Post did not report DecidedBy::Permit".to_owned());
    }
    let silent_alice = ReadRequest::for_record(&alice, Cause::Request, at_noon(), silent_resource(), auth);
    if forbid_authorizer.read_decided_by(&silent_alice) != DecidedBy::NoStatement {
        broken.push("Silent read did not report DecidedBy::NoStatement".to_owned());
    }

    // 4. Erroring statement on Note/secret fails Note read with EngineError, does NOT break Post read
    let mut err_app = app.clone();
    let reads_missing_input = Expr::Binary(
        BinaryOp::Equal,
        Box::new(Expr::Input(name("missing"))),
        Box::new(Expr::Literal(number(1))),
    );
    err_app.policy.statements.push(Statement {
        decision: Decision::Forbid,
        who: Who::Caller(CallerKind::Person),
        what: What::Reads {
            record: RecordRef(name(NOTE)),
            fields: ReadFields::Only(vec![name("secret")]),
        },
        condition: Some(reads_missing_input),
    });
    let err_authorizer = CedarAuthorizer::new(&err_app, POLICY_WORK.value());
    let note_alice = ReadRequest::for_record(&alice, Cause::Request, at_noon(), note_resource("alice", "g"), auth);
    let err_note_ans = err_authorizer.readable(&note_alice);
    assert_matches_reference("erroring Note/secret", &err_app, &note_alice, false, &err_note_ans, broken);
    if !matches!(err_note_ans, ReadAnswer::EngineError { .. }) {
        broken.push("erroring field statement on Note/secret was skipped".to_owned());
    }
    let err_post_ans = err_authorizer.readable(&post_alice);
    assert_matches_reference("Post unaffected by Note error", &err_app, &post_alice, false, &err_post_ans, broken);
    if !matches!(err_post_ans, ReadAnswer::Fields(ref f) if f.len() == 11) {
        broken.push("unrelated erroring statement on Note broke Post read".to_owned());
    }

    // 5. Tight budget still fails with EngineError
    let tight = CedarAuthorizer::new(app, Count(1));
    if !matches!(tight.readable(&post_alice), ReadAnswer::EngineError { .. }) {
        broken.push("tight budget did not fail with EngineError".to_owned());
    }

    // 6. of_nothing() skips record-reading statements and still decides non-record-reading ones
    let empty_post = RequestResource {
        record: name(POST),
        id: id("post-missing"),
        fields: BTreeMap::new(),
    };
    let agent_alice = Principal::verified_agent(id("agent-1"), id("alice"), None);
    let nothing_person = ReadRequest::for_record(&alice, Cause::Request, at_noon(), empty_post.clone(), auth);
    let nothing_agent = ReadRequest::for_record(&agent_alice, Cause::Request, at_noon(), empty_post, auth);
    let nothing_person_ans = authorizer.of_nothing().authorizer().readable(&nothing_person);
    assert_matches_reference("of_nothing person on Post", app, &nothing_person, true, &nothing_person_ans, broken);
    if !matches!(nothing_person_ans, ReadAnswer::Fields(ref f) if f.len() == 11) {
        broken.push("of_nothing did not permit person on Post".to_owned());
    }
    let nothing_agent_ans = authorizer.of_nothing().authorizer().readable(&nothing_agent);
    assert_matches_reference("of_nothing agent on Post", app, &nothing_agent, true, &nothing_agent_ans, broken);
    if nothing_agent_ans != ReadAnswer::Fields(Vec::new()) {
        broken.push("of_nothing did not withhold record-reading agent permit on Post".to_owned());
    }

    // 7. Move decision still works on partitioned sets
    let move_req = PolicyRequest {
        principal: RequestPrincipal {
            kind: alice.kind(),
            id: alice.id().clone(),
            agent_kind: alice.agent_kind().cloned(),
            groups: Vec::new(),
            roles: Vec::new(),
            owner: false,
            only_roles: None,
        },
        acting_for: ActingFor::Person(alice.id().clone()),
        cause: Cause::Request,
        now: at_noon(),
        set: name(POST),
        action: ActionRef(name("PostAdd")),
        resource: post_resource("alice"),
        input: BTreeMap::new(),
    };
    if authorizer.decide(&move_req) != PolicyAnswer::Permit {
        broken.push("move PostAdd was not permitted".to_owned());
    }
}

fn main() -> ExitCode {
    let app = large_app();
    let auth = grants();
    let authorizer = CedarAuthorizer::new(&app, POLICY_WORK.value());
    let mut broken = Vec::new();
    check_uniform_post(&app, &authorizer, &auth, &mut broken);
    check_mixed_note(&app, &authorizer, &auth, &mut broken);
    check_silent_and_edges(&app, &authorizer, &auth, &mut broken);
    if broken.is_empty() {
        println!("policy-read-partition fixtures: ok");
        return ExitCode::SUCCESS;
    }
    for line in broken {
        println!("policy-read-partition fixtures: {line}");
    }
    ExitCode::FAILURE
}
