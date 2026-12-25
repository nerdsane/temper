//! `checks/49-policy-typed`, second half (S-POLICY-02): the one loader and the one authorizer, on fixture apps, with
//! no mock.
//!
//! One app with statements of every kind loads, and each way of naming what it does not declare is refused for its
//! own reason, so a check switched off shows up here even when another would have caught the same bundle. The authorizer
//! is the one a host makes, handed requests of the form the kernel builds.
//!
//! The script builds this file against v2's crates and runs it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::{Ceilings, Problem, check_app};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, CalendarPart, Context, Expr, ManyOp, MatchArm, UnaryOp};
use temper_ir::kinds::message::{Import, PinnedContract};
use temper_ir::kinds::policy::{
    ActionRef, AppChange, AppPart, Decision, GroupRef, Policy, ReadFields, RecordRef, RoleRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record, Stamp};
use temper_ir::limits::{Bytes, Count, Milliseconds, POLICY_WORK};
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerSource};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::policy::{
    ActingFor, Authority, ChangeRequest, HeldGrant, PartRequest, PolicyAnswer, Authorizer, PolicyRequest, ReadAnswer,
    ReadRequest, RequestPrincipal, RequestResource,
};
use temper_policy::CedarAuthorizer;

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};

const NOTE: &str = "Note";
const OTHER: &str = "Other";
const LIVE: &str = "Live";
const OPEN: &str = "NoteOpen";
const STAMP: &str = "NoteStamp";
const LABEL: &str = "NoteLabel";
const BANNED: &str = "NoteBanned";
const OTHER_OPEN: &str = "OtherOpen";
const KEY: &str = "label";
const TITLE: &str = "title";
const SECRET: &str = "secret";
const STAFF: &str = "staff";
const REVIEWER: &str = "reviewer";
/// A role the app declares that reads its grants and its vault's keys, where its owners once did (decision 191 (l)).
const KEEPER: &str = "keeper";
const PARTNER: &str = "partner";
const PARTNER_ID: &str = "partner-app";
const OWNED: &str = "NoteOwned";
/// What the library names of what the kernel keeps for an app.
const PARTS: [AppPart; 6] = [
    AppPart::Grants,
    AppPart::EventStream,
    AppPart::PendingWork,
    AppPart::VaultKeys,
    AppPart::Status,
    AppPart::Commits,
];
/// What the library names of what the kernel keeps for an app that the whole-form fixture names no statement on, each by
/// the word a spec writes it with: a statement on each is written into its policy, as on each change.
const WRITTEN_PARTS: [(&str, AppPart); 2] = [("AppStatus", AppPart::Status), ("AppCommits", AppPart::Commits)];
/// What the library names of the changes to an app, each by the word a spec writes it with.
const CHANGES: [(&str, AppChange); 12] = [
    ("AppPropose", AppChange::Propose),
    ("AppDeploy", AppChange::Deploy),
    ("AppGiveGrant", AppChange::GiveGrant),
    ("AppTakeGrant", AppChange::TakeGrant),
    ("AppReadProposals", AppChange::ReadProposals),
    ("AppSetApprover", AppChange::SetApprover),
    ("AppSetEnvelope", AppChange::SetEnvelope),
    ("AppSetStandingPolicy", AppChange::SetStandingPolicy),
    ("AppHold", AppChange::Hold),
    ("AppRename", AppChange::Rename),
    ("AppDelete", AppChange::Delete),
    ("AppWriteVaultKey", AppChange::WriteVaultKey),
];

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this fixture is a name")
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

fn literal(value: Value) -> Expr {
    Expr::Literal(value)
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

fn record_type(called: &str, more: Vec<Field>) -> Record {
    let live: BTreeMap<Name, Option<Type>> = [(name(LIVE), None)].into();
    let mut fields = vec![field("status", Type::Sum(live.into())), field("owner", Type::User)];
    fields.extend(more);
    Record {
        name: name(called),
        fields,
        status: name("status"),
        status_sentences: BTreeMap::new().into(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: None,
    }
}

fn a_move(called: &str, of: &str, keys: Vec<InputKey>) -> Action {
    Action {
        name: name(called),
        record: name(of),
        sources: Sources::Statuses(vec![name(LIVE)]),
        input: InputSchema { keys },
        guard: vec![],
        effects: vec![],
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn opening(called: &str, of: &str, more: Vec<Effect>) -> Action {
    let opener = InputKey {
        name: name("opener"),
        ty: Type::User,
        source: InputSource::Server(ServerSource::ActingFor),
    };
    let status = Expr::Variant {
        name: name(LIVE),
        payload: None,
    };
    let mut effects = vec![set("status", status), set("owner", Expr::Input(name("opener")))];
    effects.extend(more);
    Action {
        sources: Sources::Absent,
        effects,
        ..a_move(called, of, vec![opener])
    }
}

fn moves(decision: Decision, who: Who, of: &str, actions: &[&str], condition: Option<Expr>) -> Statement {
    Statement {
        decision,
        who,
        what: What::Moves {
            record: RecordRef(name(of)),
            actions: actions.iter().map(|action| ActionRef(name(action))).collect(),
        },
        condition,
    }
}

fn reads(decision: Decision, who: Who, of: &str, fields: ReadFields, condition: Option<Expr>) -> Statement {
    Statement {
        decision,
        who,
        what: What::Reads {
            record: RecordRef(name(of)),
            fields,
        },
        condition,
    }
}

fn part(decision: Decision, who: Who, of: AppPart) -> Statement {
    Statement {
        decision,
        who,
        what: What::ReadsOfApp(of),
        condition: None,
    }
}

fn change(decision: Decision, who: Who, of: AppChange) -> Statement {
    Statement {
        decision,
        who,
        what: What::ChangesOfApp(of),
        condition: None,
    }
}

fn only(fields: &[&str]) -> ReadFields {
    ReadFields::Only(fields.iter().map(|field| name(field)).collect())
}

fn equal(one: Expr, two: Expr) -> Expr {
    Expr::Binary(BinaryOp::Equal, Box::new(one), Box::new(two))
}

fn person_kind() -> Who {
    Who::Caller(CallerKind::Person)
}

fn staff() -> Who {
    Who::Group(GroupRef(name(STAFF)))
}

fn reviewer() -> Who {
    Who::Role(RoleRef(name(REVIEWER)))
}

fn keeper() -> Who {
    Who::Role(RoleRef(name(KEEPER)))
}

fn partner() -> Who {
    Who::ImportedApp(name(PARTNER))
}

/// A permit whose condition reads its move's input, which the loader refuses. The authorizer still reads the input under its
/// own key.
fn reads_the_input() -> Statement {
    let label_is_ok = equal(Expr::Input(name(KEY)), literal(text("ok")));
    moves(Decision::Permit, person_kind(), NOTE, &[LABEL], Some(label_is_ok))
}

fn statements() -> Vec<Statement> {
    use Decision::{Forbid, Permit};
    let every_change = CHANGES.map(|(_, of)| change(Permit, person_kind(), of));
    let mut all = vec![
        moves(Permit, person_kind(), NOTE, &[OPEN], None),
        moves(Permit, person_kind(), NOTE, &[STAMP], Some(Expr::CausedBy(Cause::Request))),
        moves(Permit, partner(), NOTE, &[STAMP], None),
        moves(Permit, staff(), NOTE, &[BANNED], None),
        moves(Forbid, reviewer(), NOTE, &[BANNED], None),
        moves(Permit, reviewer(), NOTE, &[BANNED], None),
        reads(Permit, person_kind(), NOTE, only(&[TITLE]), None),
        reads(Permit, staff(), NOTE, ReadFields::All, None),
        reads(Permit, reviewer(), NOTE, ReadFields::All, None),
        reads(Forbid, reviewer(), NOTE, only(&[SECRET]), None),
        moves(Permit, Who::Owners, NOTE, &[OWNED], None),
        part(Permit, Who::Owners, AppPart::Grants),
        part(Permit, staff(), AppPart::EventStream),
        part(Permit, reviewer(), AppPart::PendingWork),
        part(Permit, reviewer(), AppPart::VaultKeys),
        part(Forbid, reviewer(), AppPart::VaultKeys),
        part(Permit, Who::Owners, AppPart::VaultKeys),
        part(Permit, keeper(), AppPart::Grants),
        part(Permit, keeper(), AppPart::VaultKeys),
    ];
    all.extend(every_change);
    all
}

/// The app the loader admits, and the authorizer decides under.
fn app() -> App {
    let note_fields = vec![field(TITLE, Type::Text), field(SECRET, Type::Text)];
    let label_key = InputKey {
        name: name(KEY),
        ty: Type::Text,
        source: InputSource::Caller,
    };
    App {
        records: vec![record_type(NOTE, note_fields), record_type(OTHER, vec![])],
        actions: vec![
            opening(
                OPEN,
                NOTE,
                vec![
                    set(TITLE, literal(text("a title"))),
                    set(SECRET, literal(text("a secret"))),
                ],
            ),
            a_move(STAMP, NOTE, vec![]),
            a_move(OWNED, NOTE, vec![]),
            a_move(BANNED, NOTE, vec![]),
            a_move(LABEL, NOTE, vec![label_key]),
            opening(OTHER_OPEN, OTHER, vec![]),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![Import {
            alias: name(PARTNER),
            app_id: id(PARTNER_ID),
            contract: PinnedContract { inputs: vec![] },
        }],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![name(STAFF)],
            roles: vec![name(REVIEWER), name(KEEPER)],
            statements: statements(),
        },
        limits: vec![],
    }
}

// ---- the loader ----

fn with(statement: Statement) -> App {
    let mut broken = app();
    broken.policy.statements.push(statement);
    broken
}

/// A statement naming what is not declared must be refused, naming that.
fn must_refuse(said: &str, statement: Statement, names: &str, broken: &mut Vec<String>) {
    match check_app(&with(statement), &CEILINGS) {
        Ok(()) => broken.push(format!("the loader admits {said}")),
        Err(refusal) if refusal.problem == Problem::Undeclared(name(names)) => {}
        Err(refusal) => broken.push(format!("the loader refuses {said} for {:?}", refusal.problem)),
    }
}

fn the_loader(broken: &mut Vec<String>) {
    use Decision::Permit;
    if let Err(refusal) = check_app(&app(), &CEILINGS) {
        broken.push(format!("the whole app does not load: {refusal:?}"));
    }
    let on_stamp = |who, condition| moves(Permit, who, NOTE, &[STAMP], condition);
    let list = [
        ("an action no one declared", moves(Permit, person_kind(), NOTE, &["NoteGone"], None), "NoteGone"),
        ("a record no one declared", moves(Permit, person_kind(), "Gone", &[STAMP], None), "Gone"),
        ("a read of a record no one declared", reads(Permit, person_kind(), "Gone", ReadFields::All, None), "Gone"),
        ("a read of a field no one declared", reads(Permit, person_kind(), NOTE, only(&["gone"]), None), "gone"),
        ("a group no one declared", on_stamp(Who::Group(GroupRef(name("gone"))), None), "gone"),
        ("a role no one declared", on_stamp(Who::Role(RoleRef(name("gone"))), None), "gone"),
        ("an import no one declared", on_stamp(Who::ImportedApp(name("gone")), None), "gone"),
        (
            "an input key the action does not declare",
            on_stamp(person_kind(), Some(equal(Expr::Input(name(KEY)), literal(text("ok"))))),
            KEY,
        ),
    ];
    for (said, statement, names) in list {
        must_refuse(said, statement, names, broken);
    }
    let of_another = moves(Permit, person_kind(), NOTE, &[OTHER_OPEN], None);
    match check_app(&with(of_another), &CEILINGS) {
        Err(refusal) if refusal.problem == Problem::ActionOfAnotherRecord(name(OTHER_OPEN)) => {}
        other => broken.push(format!("a statement on another record's action: {other:?}")),
    }
    match check_app(&with(reads_the_input()), &CEILINGS) {
        Err(refusal) if refusal.problem == Problem::PolicyReadsInput(name(KEY)) && refusal.within == name(NOTE) => {}
        other => broken.push(format!("a condition on its move's own input: {other:?}")),
    }
    let field_gone = Expr::Field {
        of: Box::new(Expr::This),
        record: name(NOTE),
        field: name("gone"),
    };
    let reads_a_field = on_stamp(person_kind(), Some(equal(field_gone, literal(text("ok")))));
    if check_app(&with(reads_a_field), &CEILINGS).is_ok() {
        broken.push("the loader admits a condition reading a field no one declared".to_owned());
    }
    // A statement about a part of the app is about no record, so it has none to read a condition against.
    for of in PARTS {
        let with_a_condition = Statement {
            condition: Some(Expr::CausedBy(Cause::Request)),
            ..part(Permit, person_kind(), of)
        };
        match check_app(&with(with_a_condition), &CEILINGS) {
            Err(refusal) if refusal.problem == Problem::ConditionOnAppPart && refusal.within == of.name() => {}
            other => broken.push(format!("a condition on the app's {of:?}: {other:?}")),
        }
    }
    // Nor has a statement about a change to the app.
    for (_, of) in CHANGES {
        let with_a_condition = Statement {
            condition: Some(Expr::CausedBy(Cause::Request)),
            ..change(Permit, person_kind(), of)
        };
        match check_app(&with(with_a_condition), &CEILINGS) {
            Err(refusal) if refusal.problem == Problem::ConditionOnAppPart && refusal.within == of.name() => {}
            other => broken.push(format!("a condition on the change {of:?}: {other:?}")),
        }
    }
    // The one spelling: nothing but a plain name can be an action's name at all.
    for spelled in ["Note.NoteStamp", "Action::\"NoteStamp\"", "App::Action::NoteStamp", "Note Stamp", ""] {
        if Name::parse(spelled).is_ok() {
            broken.push(format!("{spelled:?} can be an action's name"));
        }
    }
}

/// The library names what a statement may name, and a spec that names each comes through the one loader.
fn the_library(broken: &mut Vec<String>) {
    let read = |called: &str| fs::read_to_string(format!("checks/quint-skin/shop/{called}"));
    let file = |path: &str, text: &str| BundleFile {
        path: path.to_owned(),
        text: text.to_owned(),
    };
    let (Ok(spec), Ok(score), Ok(charge), Ok(paid_verify)) =
        (read("shop.qnt"), read("score.rs"), read("charge.rs"), read("paid_verify.rs"))
    else {
        broken.push("the whole-form fixture does not read".to_owned());
        return;
    };
    let bundle = [
        file("shop.qnt", &spec),
        file("score.rs", &score),
        file("charge.rs", &charge),
        file("paid_verify.rs", &paid_verify),
    ];
    let policy = match load(&bundle, &CEILINGS) {
        Ok(admitted) => admitted.ir.policy,
        Err(refusal) => {
            broken.push(format!("the whole-form fixture does not load: {refusal:?}"));
            return;
        }
    };
    let in_the_fixture = PARTS.into_iter().filter(|of| !WRITTEN_PARTS.iter().any(|(_, written)| written == of));
    for of in in_the_fixture {
        if !policy.statements.iter().any(|one| one.what == What::ReadsOfApp(of)) {
            broken.push(format!("a spec's statement on the app's {of:?} does not reach the IR"));
        }
    }
    if !policy.statements.iter().any(|one| one.who == Who::Owners) {
        broken.push("a spec's statement for the app's owners does not reach the IR".to_owned());
    }
    // The whole-form fixture names no change to the app, nor some parts of it, so a statement on each is written into its
    // policy here.
    let last = "    { decide: Permit, who: AppOwners, what: ReadsOfApp(AppVaultKeys), when: Always },\n";
    let statement = |word: &str| {
        format!("    {{ decide: Permit, who: HasRole(\"manager\"), what: ChangesOfApp({word}), when: Always }},\n")
    };
    let part_statement =
        |word: &str| format!("    {{ decide: Permit, who: HasRole(\"manager\"), what: ReadsOfApp({word}), when: Always }},\n");
    let mut written: String = CHANGES.iter().map(|(word, _)| statement(word)).collect();
    written.extend(WRITTEN_PARTS.iter().map(|(word, _)| part_statement(word)));
    if spec.matches(last).count() != 1 {
        broken.push("the whole-form fixture's last statement is not where this writes the changes".to_owned());
        return;
    }
    let with_changes = spec.replace(last, &format!("{last}{written}"));
    let bundle = [
        file("shop.qnt", &with_changes),
        file("score.rs", &score),
        file("charge.rs", &charge),
        file("paid_verify.rs", &paid_verify),
    ];
    let policy = match load(&bundle, &CEILINGS) {
        Ok(admitted) => admitted.ir.policy,
        Err(refusal) => {
            broken.push(format!("the whole-form fixture with a statement on each change does not load: {refusal:?}"));
            return;
        }
    };
    let manager = Who::Role(RoleRef(name("manager")));
    for (word, of) in CHANGES {
        let reached = policy
            .statements
            .iter()
            .any(|one| one.what == What::ChangesOfApp(of) && one.who == manager && one.condition.is_none());
        if !reached {
            broken.push(format!("a spec's statement on the change {word} does not reach the IR as {of:?}"));
        }
    }
    for (word, of) in WRITTEN_PARTS {
        let reached = policy
            .statements
            .iter()
            .any(|one| one.what == What::ReadsOfApp(of) && one.who == manager && one.condition.is_none());
        if !reached {
            broken.push(format!("a spec's statement on the app's {word} does not reach the IR as {of:?}"));
        }
    }
}

// ---- the authorizer ----

fn the_grants() -> Authority {
    Authority::of(vec![
        HeldGrant {
            holder: id("dave"),
            gives: temper_ir::kinds::policy::Grantable::Ownership,
        },
        HeldGrant {
            holder: id("bob"),
            gives: temper_ir::kinds::policy::Grantable::Group(GroupRef(name(STAFF))),
        },
        HeldGrant {
            holder: id("carol"),
            gives: temper_ir::kinds::policy::Grantable::Role(RoleRef(name(REVIEWER))),
        },
        HeldGrant {
            holder: id("ivy"),
            gives: temper_ir::kinds::policy::Grantable::Role(RoleRef(name(KEEPER))),
        },
    ])
}

fn at_noon() -> Time {
    Time(Int::from_i128(1_000))
}

fn note() -> RequestResource {
    let fields = [
        ("status", Value::Sum { variant: name(LIVE), payload: None }),
        ("owner", Value::User(id("alice"))),
        (TITLE, text("the title")),
        (SECRET, text("the secret")),
        ("created", Value::Time(at_noon())),
        ("updated", Value::Time(at_noon())),
    ];
    RequestResource {
        record: name(NOTE),
        id: id("n0"),
        fields: fields.into_iter().map(|(key, value)| (name(key), value)).collect(),
    }
}

fn principal_of(who: &Principal, groups: &[&str], roles: &[&str]) -> RequestPrincipal {
    RequestPrincipal {
        kind: who.kind(),
        id: who.id().clone(),
        agent_kind: who.agent_kind().cloned(),
        groups: groups.iter().map(|group| name(group)).collect(),
        roles: roles.iter().map(|role| name(role)).collect(),
        owner: false,
        only_roles: None,
    }
}

fn request(who: &Principal, groups: &[&str], roles: &[&str], action: &str, input: Vec<(&str, Value)>) -> PolicyRequest {
    PolicyRequest {
        principal: principal_of(who, groups, roles),
        acting_for: who.acting_for().map_or(ActingFor::NoPerson, |one| ActingFor::Person(one.clone())),
        cause: Cause::Request,
        now: at_noon(),
        set: name(NOTE),
        action: ActionRef(name(action)),
        resource: note(),
        input: input.into_iter().map(|(key, value)| (name(key), value)).collect(),
    }
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

fn moves_decide(broken: &mut Vec<String>) {
    let authorizer = CedarAuthorizer::new(&with(reads_the_input()), POLICY_WORK.value());
    let alice = person("alice");
    let ok = || vec![(KEY, text("ok"))];
    let partner_app = Principal::verified(CallerKind::App, id(PARTNER_ID), None);
    let stranger_app = Principal::verified(CallerKind::App, id("stranger-app"), None);
    let list = [
        ("a permit lets its action through", request(&alice, &[], &[], STAMP, vec![]), PolicyAnswer::Permit),
        ("a statement of one action says nothing of another", request(&alice, &[], &[], OPEN, vec![]), PolicyAnswer::Permit),
        ("no statement refuses", request(&alice, &[], &[], BANNED, vec![]), PolicyAnswer::Refuse),
        ("a condition reads the input under its key", request(&alice, &[], &[], LABEL, ok()), PolicyAnswer::Permit),
        (
            "a condition that does not hold refuses",
            request(&alice, &[], &[], LABEL, vec![(KEY, text("no"))]),
            PolicyAnswer::Refuse,
        ),
        ("a group from a grant permits", request(&alice, &[STAFF], &[], BANNED, vec![]), PolicyAnswer::Permit),
        ("a forbid wins over a permit", request(&alice, &[], &[REVIEWER], BANNED, vec![]), PolicyAnswer::Refuse),
        ("the sender an import names permits", request(&partner_app, &[], &[], STAMP, vec![]), PolicyAnswer::Permit),
        ("another app does not", request(&stranger_app, &[], &[], STAMP, vec![]), PolicyAnswer::Refuse),
    ];
    for (said, asked, must) in list {
        let answered = authorizer.decide(&asked);
        if answered != must {
            broken.push(format!("{said}: it answered {answered:?}"));
        }
    }
    let mut an_owner = request(&alice, &[], &[], OWNED, vec![]);
    if authorizer.decide(&an_owner) != PolicyAnswer::Refuse {
        broken.push("a move for the app's owners was let through for someone else".to_owned());
    }
    an_owner.principal.owner = true;
    if authorizer.decide(&an_owner) != PolicyAnswer::Permit {
        broken.push("a move for the app's owners was refused to an owner".to_owned());
    }
    // A permit on every change to the app lets no move through, an action named as a change is named included.
    for (_, of) in CHANGES {
        let named = of.name();
        let answered = authorizer.decide(&request(&alice, &[], &[], named.as_str(), vec![]));
        if answered != PolicyAnswer::Refuse {
            broken.push(format!("a move of an action named {} answered {answered:?}", named.as_str()));
        }
    }
    // A spelling of the action that names no statement's action decides nothing: Name is all an action's id is.
    for spelled in ["Stamp", "Note_NoteStamp", "notestamp", "NOTESTAMP", "NoteStamp_"] {
        let answered = authorizer.decide(&request(&alice, &[], &[], spelled, vec![]));
        if answered != PolicyAnswer::Refuse {
            broken.push(format!("the spelling {spelled} answered {answered:?}"));
        }
    }
}

fn readable_by(authorizer: &CedarAuthorizer, who: &Principal, authority: &Authority) -> ReadAnswer {
    authorizer.readable(&ReadRequest::for_record(who, Cause::Request, at_noon(), note(), authority))
}

fn field_set(fields: &[&str]) -> BTreeSet<Name> {
    fields.iter().map(|field| name(field)).collect()
}

fn reads_decide(broken: &mut Vec<String>) {
    let authority = the_grants();
    let authorizer = CedarAuthorizer::new(&app(), POLICY_WORK.value());
    let every = ["status", "owner", TITLE, SECRET, "created", "updated"];
    let but_secret = ["status", "owner", TITLE, "created", "updated"];
    let bob = person("bob");
    let carol = person("carol");
    let alice = person("alice");
    let nobody = Principal::verified(CallerKind::Anonymous, id("nobody"), None);
    let list: [(&str, &Principal, &[&str]); 4] = [
        ("a statement's fields and no others", &alice, &[TITLE]),
        ("reading every field, as a statement says", &bob, &every),
        ("a forbid withholds its field from every field", &carol, &but_secret),
        ("no statement gives nothing", &nobody, &[]),
    ];
    for (said, who, must) in list {
        match readable_by(&authorizer, who, &authority) {
            ReadAnswer::Fields(fields) => {
                let fields: BTreeSet<Name> = fields.into_iter().collect();
                if fields != field_set(must) {
                    broken.push(format!("{said}: it gave {fields:?}"));
                }
            }
            other @ ReadAnswer::EngineError { .. } => broken.push(format!("{said}: it answered {other:?}")),
        }
    }
    let mut erring = app();
    let reads_no_input = equal(Expr::Input(name(KEY)), literal(text("ok")));
    erring.policy.statements.push(reads(
        Decision::Forbid,
        person_kind(),
        NOTE,
        only(&[TITLE]),
        Some(reads_no_input),
    ));
    let authorizer = CedarAuthorizer::new(&erring, POLICY_WORK.value());
    if !matches!(readable_by(&authorizer, &alice, &authority), ReadAnswer::EngineError { .. }) {
        broken.push("a read statement that errors was skipped".to_owned());
    }
    let tight = CedarAuthorizer::new(&app(), Count(1));
    if !matches!(readable_by(&tight, &alice, &authority), ReadAnswer::EngineError { .. }) {
        broken.push("a read past its budget was decided".to_owned());
    }
}

/// A read statement says what it says of a move by an agent's kind (S-AUTH-08): a permit naming a kind gives its fields
/// to an agent of that kind and to no other, and a forbid naming one withholds them from that kind, from an agent of no
/// known kind, which could be it, and from no one who is no agent.
fn reads_by_an_agents_kind(broken: &mut Vec<String>) {
    let mut by_kind = app();
    by_kind.policy.statements = vec![
        reads(Decision::Permit, Who::AgentOfKind(name("helper")), NOTE, only(&[TITLE]), None),
        reads(Decision::Permit, Who::Caller(CallerKind::AgentForPerson), NOTE, only(&[SECRET]), None),
        reads(Decision::Permit, person_kind(), NOTE, only(&[SECRET]), None),
        reads(Decision::Forbid, Who::AgentOfKind(name("platform_token")), NOTE, only(&[SECRET]), None),
    ];
    let authorizer = CedarAuthorizer::new(&by_kind, POLICY_WORK.value());
    let authority = Authority::default();
    let agent = |kind: Option<&str>| Principal::verified_agent(id("an-agent"), id("alice"), kind.map(name));
    let list: [(&str, Principal, &[&str]); 5] = [
        ("the kind a permit names", agent(Some("helper")), &[TITLE, SECRET]),
        ("another kind", agent(Some("reviewer")), &[SECRET]),
        ("the kind a forbid names", agent(Some("platform_token")), &[]),
        ("an agent of no known kind", agent(None), &[]),
        ("a person", person("alice"), &[SECRET]),
    ];
    for (said, who, must) in list {
        match readable_by(&authorizer, &who, &authority) {
            ReadAnswer::Fields(fields) => {
                let fields: BTreeSet<Name> = fields.into_iter().collect();
                if fields != field_set(must) {
                    broken.push(format!("reading by an agent's kind, {said}: it gave {fields:?}"));
                }
            }
            other @ ReadAnswer::EngineError { .. } => {
                broken.push(format!("reading by an agent's kind, {said}: it answered {other:?}"));
            }
        }
    }
}

/// What the library names of the app is read as a statement says, by whom the grants say, and an exhausted budget
/// is never a permit.
fn parts_decide(broken: &mut Vec<String>) {
    use PolicyAnswer::{Permit, Refuse};
    let authority = the_grants();
    let authorizer = CedarAuthorizer::new(&app(), POLICY_WORK.value());
    let asked = |who: &str, of: AppPart| PartRequest::for_part(&person(who), Cause::Request, at_noon(), of, &authority);
    let list = [
        // No kernel rule makes anyone an owner (decision 191 (l)): an ownership grant gives nothing, and a statement for
        // the app's owners matches no one.
        ("an ownership grant reads no grants", "dave", AppPart::Grants, Refuse),
        ("someone else does not", "alice", AppPart::Grants, Refuse),
        ("a group from a grant reads the event stream", "bob", AppPart::EventStream, Permit),
        ("an ownership grant gives no group", "dave", AppPart::EventStream, Refuse),
        ("a role from a grant reads the pending work", "carol", AppPart::PendingWork, Permit),
        ("an ownership grant reads no vault keys", "dave", AppPart::VaultKeys, Refuse),
        ("a forbid wins for a role", "carol", AppPart::VaultKeys, Refuse),
        ("a role from a grant reads the grants", "ivy", AppPart::Grants, Permit),
        ("a role from a grant reads the vault's keys", "ivy", AppPart::VaultKeys, Permit),
        ("a role reads only the parts it is given", "ivy", AppPart::EventStream, Refuse),
    ];
    for (said, who, of, must) in list {
        let answered = authorizer.part_readable(&asked(who, of));
        if answered != must {
            broken.push(format!("{said}: it answered {answered:?}"));
        }
    }
    let tight = CedarAuthorizer::new(&app(), Count(1));
    if !matches!(tight.part_readable(&asked("dave", AppPart::Grants)), PolicyAnswer::EngineError { .. }) {
        broken.push("a read of a part past its budget was decided".to_owned());
    }
}

/// The library's built-in statements sit under every app's own (S-POLICY-09): on an app of no statement the platform
/// gives and takes grants, deletes it, holds it, reads its status and writes its vault keys, a person writes a per-user
/// key whose user is themselves, and no one makes any other change; a forbid of the app's overrides a built-in; a change
/// the app's own statement permits goes through; and past its budget nothing is decided.
fn changes_decide(broken: &mut Vec<String>) {
    use PolicyAnswer::{Permit, Refuse};
    let authority = Authority::default();
    let platform = Principal::verified(CallerKind::Platform, id("platform"), None);
    let alice = person("alice");
    let asked = |who: &Principal, of: AppChange| ChangeRequest::for_change(who, Cause::Request, at_noon(), of, &authority);
    let mut bare = app();
    bare.policy.statements = Vec::new();
    let authorizer = CedarAuthorizer::new(&bare, POLICY_WORK.value());
    // In CHANGES' order: the platform gives and takes grants, holds, deletes and writes a vault key, and makes no other
    // change.
    let by_the_platform = [Refuse, Refuse, Permit, Permit, Refuse, Refuse, Refuse, Refuse, Permit, Refuse, Permit, Permit];
    for ((_, of), must) in CHANGES.into_iter().zip(by_the_platform) {
        let answered = authorizer.change_permitted(&asked(&platform, of));
        if answered != must {
            broken.push(format!("on an app of no statement, the platform's {of:?}: it answered {answered:?}"));
        }
        let answered = authorizer.change_permitted(&asked(&alice, of));
        if answered != Refuse {
            broken.push(format!("on an app of no statement, a person's {of:?}: it answered {answered:?}"));
        }
    }
    let status = |who: &Principal| PartRequest::for_part(who, Cause::Request, at_noon(), AppPart::Status, &authority);
    for (said, who, must) in [("the platform", &platform, Permit), ("a person", &alice, Refuse)] {
        let answered = authorizer.part_readable(&status(who));
        if answered != must {
            broken.push(format!("on an app of no statement, {said} reads its status: it answered {answered:?}"));
        }
    }
    // A person's own per-user key: the built-in lets it through where no statement decides it, for a person alone, and a
    // forbid of the app's stops it.
    let own = |who: &Principal| asked(who, AppChange::WriteVaultKey).of_own_key();
    let agent = Principal::verified_agent(id("an-agent"), id("alice"), None);
    for (said, request, must) in [
        ("a person's own per-user key", own(&alice), Permit),
        ("an agent's own per-user key", own(&agent), Refuse),
        ("the platform's, as its own key", own(&platform), Permit),
    ] {
        let answered = authorizer.change_permitted(&request);
        if answered != must {
            broken.push(format!("on an app of no statement, {said}: it answered {answered:?}"));
        }
    }
    let mut no_keys = app();
    no_keys.policy.statements = vec![change(Decision::Forbid, person_kind(), AppChange::WriteVaultKey)];
    let answered = CedarAuthorizer::new(&no_keys, POLICY_WORK.value()).change_permitted(&own(&alice));
    if answered != Refuse {
        broken.push(format!("an app's forbid of a person's key writes, on their own per-user key: it answered {answered:?}"));
    }
    let mut forbids = app();
    forbids.policy.statements = vec![change(Decision::Forbid, Who::Caller(CallerKind::Platform), AppChange::Delete)];
    let answered = CedarAuthorizer::new(&forbids, POLICY_WORK.value()).change_permitted(&asked(&platform, AppChange::Delete));
    if answered != Refuse {
        broken.push(format!("an app's forbid of the platform's delete: it answered {answered:?}"));
    }
    let every = CedarAuthorizer::new(&app(), POLICY_WORK.value());
    for (word, of) in CHANGES {
        let answered = every.change_permitted(&asked(&alice, of));
        if answered != Permit {
            broken.push(format!("a person, under the app's own permit of {word}: it answered {answered:?}"));
        }
    }
    let tight = CedarAuthorizer::new(&bare, Count(1));
    let answered = tight.change_permitted(&asked(&platform, AppChange::Delete));
    if !matches!(answered, PolicyAnswer::EngineError { .. }) {
        broken.push(format!("a change past its budget was decided: {answered:?}"));
    }
}

/// Permits this condition alone, on an app of no other statement.
fn holds(condition: Expr, input: Vec<(&str, Value)>) -> PolicyAnswer {
    let mut only_this = app();
    only_this.policy.statements = vec![moves(Decision::Permit, person_kind(), NOTE, &[STAMP], Some(condition))];
    let authorizer = CedarAuthorizer::new(&only_this, POLICY_WORK.value());
    authorizer.decide(&request(&person("alice"), &[], &[], STAMP, input))
}

fn binary(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

fn int(value: i128) -> Expr {
    literal(number(value))
}

fn time_at(moment: i128) -> Expr {
    literal(Value::Time(Time(Int::from_i128(moment))))
}

fn set_of(items: Vec<Expr>) -> Expr {
    Expr::Many(ManyOp::MakeSet, items)
}

/// Each form a condition can take in Cedar, by a condition that holds only if the form means what the IR says, and by
/// one that must not hold, so a form read as something near it does not pass by holding where its neighbour does.
fn conditions(broken: &mut Vec<String>) {
    let this_field = |called: &str| Expr::Field {
        of: Box::new(Expr::This),
        record: name(NOTE),
        field: name(called),
    };
    let not = |one: Expr| Expr::Unary(UnaryOp::Not, Box::new(one));
    let truth = || literal(Value::Bool(true));
    let falsity = || literal(Value::Bool(false));
    let live = Expr::Variant {
        name: name(LIVE),
        payload: None,
    };
    let carrying = |value: Expr| Expr::Variant {
        name: name(LIVE),
        payload: Some(Box::new(value)),
    };
    let record_of = |value: Expr| Expr::MakeRecord([(name("one"), value)].into());
    let list = Expr::Many(ManyOp::MakeList, vec![int(1), int(2)]);
    let backwards = Expr::Many(ManyOp::MakeList, vec![int(2), int(1)]);
    let stamp = |which| Expr::Stamp {
        of: Box::new(Expr::This),
        which,
    };
    let if_then = Expr::If {
        condition: Box::new(falsity()),
        then: Box::new(falsity()),
        otherwise: Box::new(truth()),
    };
    let all = [
        ("not", not(falsity())),
        ("negate", equal(Expr::Unary(UnaryOp::Negate, Box::new(int(2))), int(-2))),
        ("person of", equal(Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal))), this_field("owner"))),
        ("acting for", equal(Expr::Context(Context::ActingFor), this_field("owner"))),
        ("now", equal(Expr::Context(Context::Now), literal(Value::Time(at_noon())))),
        ("caller is", Expr::CallerIs(CallerKind::Person)),
        ("caused by", Expr::CausedBy(Cause::Request)),
        ("a status", equal(this_field("status"), live.clone())),
        ("a payload", not(equal(carrying(int(1)), live.clone()))),
        ("if", if_then),
        ("and", Expr::Many(ManyOp::And, vec![truth(), truth()])),
        ("no and", Expr::Many(ManyOp::And, vec![])),
        ("or", Expr::Many(ManyOp::Or, vec![falsity(), truth()])),
        ("no or", not(Expr::Many(ManyOp::Or, vec![]))),
        ("implies", binary(BinaryOp::Implies, falsity(), falsity())),
        ("iff", binary(BinaryOp::Iff, falsity(), falsity())),
        ("not equal", binary(BinaryOp::NotEqual, int(1), int(2))),
        ("not equal, the larger first", binary(BinaryOp::NotEqual, int(2), int(1))),
        ("add", equal(binary(BinaryOp::Add, int(1), int(2)), int(3))),
        ("subtract", equal(binary(BinaryOp::Subtract, int(1), int(2)), int(-1))),
        ("multiply", equal(binary(BinaryOp::Multiply, int(2), int(3)), int(6))),
        ("less", binary(BinaryOp::Less, int(1), int(2))),
        ("at most", binary(BinaryOp::LessOrEqual, int(2), int(2))),
        ("at most, under it", binary(BinaryOp::LessOrEqual, int(1), int(2))),
        ("more", binary(BinaryOp::Greater, int(2), int(1))),
        ("at least", binary(BinaryOp::GreaterOrEqual, int(2), int(2))),
        ("at least, past it", binary(BinaryOp::GreaterOrEqual, int(3), int(2))),
        ("a time plus", equal(binary(BinaryOp::TimePlus, stamp(Stamp::Created), int(1)), int(1_001))),
        ("a time between", equal(binary(BinaryOp::TimeBetween, stamp(Stamp::Updated), stamp(Stamp::Created)), int(0))),
        ("a time between, the later first", equal(binary(BinaryOp::TimeBetween, time_at(10), time_at(3)), int(7))),
        ("a time between, the earlier first", equal(binary(BinaryOp::TimeBetween, time_at(3), time_at(10)), int(7))),
        ("holds", binary(BinaryOp::Contains, set_of(vec![int(1)]), int(1))),
        ("a subset", binary(BinaryOp::IsSubset, set_of(vec![int(1)]), set_of(vec![int(1), int(2)]))),
        ("a record", equal(record_of(int(1)), record_of(int(1)))),
        ("a list's order", not(equal(list.clone(), backwards.clone()))),
    ];
    for (said, condition) in all {
        let answered = holds(condition, vec![]);
        if answered != PolicyAnswer::Permit {
            broken.push(format!("the form {said} does not hold: {answered:?}"));
        }
    }
    let someone_else = || literal(Value::User(id("someone-else")));
    let person_of_caller = || Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    let if_otherwise = Expr::If {
        condition: Box::new(truth()),
        then: Box::new(falsity()),
        otherwise: Box::new(truth()),
    };
    let must_not_hold = [
        ("not", not(truth())),
        ("negate", equal(Expr::Unary(UnaryOp::Negate, Box::new(int(2))), int(2))),
        ("person of", equal(person_of_caller(), someone_else())),
        ("acting for", equal(Expr::Context(Context::ActingFor), someone_else())),
        ("now", equal(Expr::Context(Context::Now), time_at(1))),
        ("caller is an agent", Expr::CallerIs(CallerKind::AgentForPerson)),
        ("caller is an app", Expr::CallerIs(CallerKind::App)),
        ("caller is the platform", Expr::CallerIs(CallerKind::Platform)),
        ("caller is no one", Expr::CallerIs(CallerKind::Anonymous)),
        ("caused by", Expr::CausedBy(Cause::TimerFire)),
        ("a status", not(equal(this_field("status"), live.clone()))),
        ("a payload", equal(carrying(int(1)), live)),
        ("if", if_otherwise),
        ("and, its last false", Expr::Many(ManyOp::And, vec![truth(), falsity()])),
        ("and, its first false", Expr::Many(ManyOp::And, vec![falsity(), truth()])),
        ("no and", not(Expr::Many(ManyOp::And, vec![]))),
        ("or", Expr::Many(ManyOp::Or, vec![falsity(), falsity()])),
        ("no or", Expr::Many(ManyOp::Or, vec![])),
        ("implies", binary(BinaryOp::Implies, truth(), falsity())),
        ("iff", binary(BinaryOp::Iff, truth(), falsity())),
        ("not equal", binary(BinaryOp::NotEqual, int(1), int(1))),
        ("add", equal(binary(BinaryOp::Add, int(1), int(2)), int(-1))),
        ("subtract", equal(binary(BinaryOp::Subtract, int(1), int(2)), int(3))),
        ("multiply", equal(binary(BinaryOp::Multiply, int(2), int(3)), int(5))),
        ("less, at its edge", binary(BinaryOp::Less, int(2), int(2))),
        ("less, past it", binary(BinaryOp::Less, int(2), int(1))),
        ("at most", binary(BinaryOp::LessOrEqual, int(3), int(2))),
        ("more, at its edge", binary(BinaryOp::Greater, int(2), int(2))),
        ("more, past it", binary(BinaryOp::Greater, int(1), int(2))),
        ("at least", binary(BinaryOp::GreaterOrEqual, int(1), int(2))),
        ("a time plus", equal(binary(BinaryOp::TimePlus, time_at(3), int(1)), int(2))),
        ("a time between", equal(binary(BinaryOp::TimeBetween, time_at(3), time_at(10)), int(-7))),
        ("holds", binary(BinaryOp::Contains, set_of(vec![int(1)]), int(2))),
        ("a subset", binary(BinaryOp::IsSubset, set_of(vec![int(1), int(2)]), set_of(vec![int(1)]))),
        ("a record", equal(record_of(int(1)), record_of(int(2)))),
        ("a list's order", equal(list, backwards)),
    ];
    for (said, condition) in must_not_hold {
        let answered = holds(condition, vec![]);
        if answered != PolicyAnswer::Refuse {
            broken.push(format!("the form {said} must not hold, and answers {answered:?}"));
        }
    }
    values_as_read(broken);
    no_form_is_never_skipped(broken);
}

/// A value the kernel hands in reads as the same value a condition writes, whatever its type, and a value Cedar
/// can't hold errors the statement that reads it.
fn values_as_read(broken: &mut Vec<String>) {
    let blob = Value::Blob(Blob {
        hash: vec![1, 2],
        size: Bytes(3),
    });
    let sum = Value::Sum {
        variant: name(LIVE),
        payload: Some(Box::new(number(1))),
    };
    let values = [
        number(1),
        Value::Bool(true),
        text("text"),
        Value::Milliseconds(Int::from_i128(2)),
        blob,
        Value::Record([(name("one"), number(1))].into()),
        Value::List(vec![number(1), number(2)]),
        Value::Set([number(1)].into()),
        Value::Map([(text("key"), number(1))].into()),
        sum,
        Value::Id {
            record: name(NOTE),
            id: id("n0"),
        },
        Value::ForeignId {
            alias: name(PARTNER),
            id: id("f0"),
        },
        Value::User(id("alice")),
        Value::Principal(person("alice")),
    ];
    for value in values {
        let same = equal(Expr::Input(name(KEY)), literal(value.clone()));
        let answered = holds(same, vec![(KEY, value.clone())]);
        if answered != PolicyAnswer::Permit {
            broken.push(format!("{value:?} does not read as itself: {answered:?}"));
        }
    }
    let past = number(1 << 70);
    let reads_it = equal(Expr::Input(name(KEY)), int(1));
    if !matches!(holds(reads_it, vec![(KEY, past.clone())]), PolicyAnswer::EngineError { .. }) {
        broken.push("a statement reading a number Cedar can't hold did not error".to_owned());
    }
    let nested = Value::List(vec![past.clone()]);
    let reads_it = equal(Expr::Input(name(KEY)), int(1));
    if !matches!(holds(reads_it, vec![(KEY, nested)]), PolicyAnswer::EngineError { .. }) {
        broken.push("a statement reading a list holding a number Cedar can't hold did not error".to_owned());
    }
    let reads_other = Expr::CausedBy(Cause::Request);
    if holds(reads_other, vec![(KEY, past)]) != PolicyAnswer::Permit {
        broken.push("a number Cedar can't hold stopped a statement that does not read it".to_owned());
    }
}

/// Each part Cedar has no form for that a statement's condition may hold once the loader's other rules are met, as the
/// whole condition or within one, each named as the loader names it.
fn no_form_parts() -> Vec<(&'static str, Expr)> {
    let one = || Box::new(int(1));
    let the_person = || Box::new(Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal))));
    // A list of people made in the condition, since a spec may write no user as a literal.
    let people = || Box::new(Expr::Many(ManyOp::MakeList, vec![*the_person()]));
    let is_the_person = || Box::new(Expr::Binary(BinaryOp::Equal, Box::new(Expr::Bound(name("p"))), the_person()));
    let bind = |op| Expr::Bind {
        op,
        over: people(),
        bound: name("p"),
        body: is_the_person(),
    };
    let unary = |op| Expr::Unary(op, one());
    let binary = |op| Expr::Binary(op, one(), one());
    let counted = Expr::Binary(
        BinaryOp::Greater,
        Box::new(Expr::Unary(UnaryOp::Length, Box::new(bind(BindOp::Filter)))),
        Box::new(int(0)),
    );
    vec![
        ("a filter", bind(BindOp::Filter)),
        ("a transform", bind(BindOp::Transform)),
        ("a quantifier", bind(BindOp::Exists)),
        ("a quantifier", bind(BindOp::ForAll)),
        (
            "a fold",
            Expr::Fold {
                over: people(),
                start: Box::new(int(0)),
                total: name("n"),
                bound: name("p"),
                body: Box::new(Expr::Bound(name("n"))),
            },
        ),
        (
            "a match",
            Expr::Match {
                on: Box::new(Expr::Field {
                    of: Box::new(Expr::This),
                    record: name(NOTE),
                    field: name("status"),
                }),
                arms: vec![MatchArm {
                    variant: name(LIVE),
                    bound: None,
                    body: literal(Value::Bool(true)),
                }],
            },
        ),
        (
            "a record with a field changed",
            Expr::With {
                of: Box::new(Expr::MakeRecord([(name("a"), int(1))].into())),
                field: name("a"),
                value: one(),
            },
        ),
        ("a map", Expr::MakeMap(vec![(int(1), int(1))])),
        (
            "a map with a key put",
            Expr::Put {
                map: Box::new(Expr::MakeMap(vec![])),
                key: one(),
                value: one(),
            },
        ),
        (
            "a format",
            Expr::Format {
                template: "{}".to_owned().into(),
                values: vec![int(1)],
            },
        ),
        ("a digest", Expr::Digest(one())),
        (
            "a calendar part",
            Expr::Calendar {
                part: CalendarPart::Year,
                of: Box::new(Expr::Context(Context::Now)),
            },
        ),
        (
            "the person of anyone but the caller",
            Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::ActingFor))),
        ),
        ("a size", unary(UnaryOp::Size)),
        ("a length", unary(UnaryOp::Length)),
        ("a head", unary(UnaryOp::Head)),
        ("a tail", unary(UnaryOp::Tail)),
        ("a map's keys", unary(UnaryOp::Keys)),
        ("division", binary(BinaryOp::Divide)),
        ("remainder", binary(BinaryOp::Remainder)),
        ("a union", binary(BinaryOp::Union)),
        ("an intersection", binary(BinaryOp::Intersection)),
        ("a difference", binary(BinaryOp::Difference)),
        ("an append", binary(BinaryOp::Append)),
        ("a concat", binary(BinaryOp::Concat)),
        ("a position", binary(BinaryOp::At)),
        ("a map's value", binary(BinaryOp::Get)),
        ("a child's id", binary(BinaryOp::ChildId)),
        ("a number Cedar can't hold", equal(literal(number(1 << 70)), int(1))),
        ("a number Cedar can't hold", literal(Value::List(vec![number(1 << 70)]))),
        ("a length", Expr::Many(ManyOp::And, vec![Expr::CausedBy(Cause::Request), counted])),
    ]
}

/// A statement whose condition holds a part Cedar has no form for is refused when its app is admitted, naming the record
/// and the part, whatever it decides and whatever it is about: the authorizer would answer every request that reaches it with
/// an engine error, those another permit lets through among them, the owners' own.
fn no_form_is_refused_at_admission(broken: &mut Vec<String>) {
    use Decision::{Forbid, Permit};
    for (said, part) in no_form_parts() {
        let statements = [
            ("a permit on a move", moves(Permit, person_kind(), NOTE, &[STAMP], Some(part.clone()))),
            ("a forbid on a move", moves(Forbid, person_kind(), NOTE, &[STAMP], Some(part.clone()))),
            ("a permit on a read", reads(Permit, person_kind(), NOTE, only(&[SECRET]), Some(part.clone()))),
            ("a forbid on a read", reads(Forbid, person_kind(), NOTE, ReadFields::All, Some(part))),
        ];
        let mut admitted = Vec::new();
        for (of, statement) in statements {
            let named = Problem::NoCedarForm {
                decision: statement.decision,
                who: statement.who.clone(),
                what: statement.what.clone(),
                part: said,
            };
            match check_app(&with(statement), &CEILINGS) {
                Ok(()) => admitted.push(of),
                Err(refusal) if refusal.within == name(NOTE) && refusal.problem == named => {}
                Err(refusal) => broken.push(format!("{of} whose condition holds {said} is refused for {refusal:?}")),
            }
        }
        if !admitted.is_empty() {
            broken.push(format!("the loader admits {} whose condition holds {said}", admitted.join(", ")));
        }
    }
    // Through the one loader, a spec whose condition counts who is in a list of people, as the evidence's did.
    let read = |called: &str| fs::read_to_string(format!("checks/quint-skin/shop/{called}"));
    let file = |path: &str, text: &str| BundleFile {
        path: path.to_owned(),
        text: text.to_owned(),
    };
    let (Ok(spec), Ok(score), Ok(charge), Ok(paid_verify)) =
        (read("shop.qnt"), read("score.rs"), read("charge.rs"), read("paid_verify.rs"))
    else {
        broken.push("the whole-form fixture does not read".to_owned());
        return;
    };
    let after = "  pure def owner_only(t: Row, c: Ctx): bool = person_of(c.principal) == t.owner\n";
    let condition = "  pure def among_note_owners(t: Row, c: Ctx): bool = \
                     t.note_owners.select(p => p == person_of(c.principal)).length() > 0\n";
    let first = "  pure val statements: List[Statement] = [\n";
    let statement = "    { decide: Permit, who: CallerPerson, what: MovesOf({ record: \"Order\", moves: [\"pay\"] }), \
                     when: WhenHolds(\"among_note_owners\") },\n";
    if spec.matches(after).count() != 1 || spec.matches(first).count() != 1 {
        broken.push("the whole-form fixture's conditions or statements are not where this writes one".to_owned());
        return;
    }
    // The same statement on a condition Cedar has a form for loads where this writes it, and a spec may declare no
    // condition that no statement names.
    let formed = statement.replace("among_note_owners", "owner_only");
    let with_formed = spec.replace(first, &format!("{first}{formed}"));
    let with_condition = spec.replace(after, &format!("{after}{condition}"));
    let with_statement = with_condition.replace(first, &format!("{first}{statement}"));
    let bundle_of = |spec: &str| {
        [
            file("shop.qnt", spec),
            file("score.rs", &score),
            file("charge.rs", &charge),
            file("paid_verify.rs", &paid_verify),
        ]
    };
    if let Err(refusal) = load(&bundle_of(&with_formed), &CEILINGS) {
        broken.push(format!("the whole-form fixture with one more statement on a formed condition does not load: {refusal:?}"));
    }
    match load(&bundle_of(&with_statement), &CEILINGS) {
        Ok(_) => broken.push("the loader admits a spec whose condition counts the people in a list".to_owned()),
        Err(LoadRefusal::Checks(refusal))
            if refusal.within.as_str() == "Order" && refusal.problem == the_pay_statement_counts() => {}
        Err(refusal) => {
            broken.push(format!("a spec whose condition counts the people in a list is refused for {refusal:?}"));
        }
    }
}

/// The loader's refusal of the spec's permit on `pay` for the length its condition counts.
fn the_pay_statement_counts() -> Problem {
    Problem::NoCedarForm {
        decision: Decision::Permit,
        who: person_kind(),
        what: What::Moves {
            record: RecordRef(name("Order")),
            actions: vec![ActionRef(name("pay"))],
        },
        part: "a length",
    }
}

/// The loader admits a condition exactly when the authorizer has its form, however deep it nests, in its joins and in the
/// values it writes: one it admits is decided, one it refuses as too deep would end in an engine error, and each kind
/// of nesting reaches the limit.
fn admission_and_the_authorizer_agree_on_depth(broken: &mut Vec<String>) {
    let by_request = || Expr::CausedBy(Cause::Request);
    let joins = |levels: usize| (0..levels).fold(by_request(), |inner, _| Expr::Many(ManyOp::And, vec![by_request(), inner]));
    let written = |levels: usize| {
        let value = (0..levels).fold(Value::Bool(true), |inner, _| Value::List(vec![inner]));
        equal(literal(value.clone()), literal(value))
    };
    let kinds: [(&str, &dyn Fn(usize) -> Expr, usize); 2] = [("joins", &joins, 100), ("a written value", &written, 160)];
    for (said, nested, most) in kinds {
        let (mut admitted, mut refused) = (0, 0);
        for levels in 1..=most {
            let statement = moves(Decision::Permit, person_kind(), NOTE, &[STAMP], Some(nested(levels)));
            let admits = match check_app(&with(statement.clone()), &CEILINGS) {
                Ok(()) => true,
                Err(refusal) if matches!(refusal.problem, Problem::NoCedarForm { part: "a condition nested too deep", .. }) => {
                    false
                }
                Err(refusal) => {
                    broken.push(format!("{said} {levels} deep are refused for {refusal:?}"));
                    continue;
                }
            };
            let authorizer = CedarAuthorizer::new(&with(statement), POLICY_WORK.value());
            let answered = authorizer.decide(&request(&person("alice"), &[], &[], STAMP, vec![]));
            if admits != (answered == PolicyAnswer::Permit) {
                broken.push(format!("{said} {levels} deep: the loader admits it: {admits}; the authorizer answers {answered:?}"));
            }
            if admits {
                admitted += 1;
            } else {
                refused += 1;
            }
        }
        if admitted == 0 || refused == 0 {
            broken.push(format!("{said}: {admitted} depths admitted and {refused} refused, so no limit was reached"));
        }
    }
}

/// Each part of a statement Cedar has no form for errors the statement when it is reached, under a permit that
/// matches, so it can never be skipped as if it did not apply. A part the loader refuses for another reason is among
/// them, should an app reach the authorizer some other way.
fn no_form_is_never_skipped(broken: &mut Vec<String>) {
    let mut forms = vec![
        ("a binder", Expr::Bound(name("item"))),
        ("a table", Expr::Table(name(NOTE))),
        ("a next table", Expr::NextTable(name(NOTE))),
    ];
    forms.extend(no_form_parts());
    for (said, form) in forms {
        let mut app_with = app();
        app_with.policy.statements = vec![
            moves(Decision::Permit, person_kind(), NOTE, &[STAMP], None),
            moves(Decision::Forbid, person_kind(), NOTE, &[STAMP], Some(form)),
        ];
        let authorizer = CedarAuthorizer::new(&app_with, POLICY_WORK.value());
        let answered = authorizer.decide(&request(&person("alice"), &[], &[], STAMP, vec![]));
        if !matches!(answered, PolicyAnswer::EngineError { .. }) {
            broken.push(format!("a forbid holding {said} answered {answered:?}"));
        }
    }
    // A statement whose sender can't be resolved says nothing of anyone, and is never skipped.
    let mut no_sender = app();
    no_sender.policy.statements = vec![moves(Decision::Forbid, Who::ImportedApp(name("gone")), NOTE, &[STAMP], None)];
    let authorizer = CedarAuthorizer::new(&no_sender, POLICY_WORK.value());
    let answered = authorizer.decide(&request(&person("alice"), &[], &[], STAMP, vec![]));
    if !matches!(answered, PolicyAnswer::EngineError { .. }) {
        broken.push(format!("a forbid naming no sender answered {answered:?}"));
    }
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    the_loader(&mut broken);
    the_library(&mut broken);
    no_form_is_refused_at_admission(&mut broken);
    admission_and_the_authorizer_agree_on_depth(&mut broken);
    moves_decide(&mut broken);
    reads_decide(&mut broken);
    reads_by_an_agents_kind(&mut broken);
    parts_decide(&mut broken);
    changes_decide(&mut broken);
    conditions(&mut broken);
    if broken.is_empty() {
        println!("policy-typed fixtures: ok");
        return ExitCode::SUCCESS;
    }
    for line in broken {
        println!("policy-typed fixtures: {line}");
    }
    ExitCode::FAILURE
}
