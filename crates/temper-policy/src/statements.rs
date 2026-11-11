//! The IR's typed statements as Cedar's own policies, built from Cedar's syntax tree (S-POLICY-02).
//!
//! No policy here passes through text. A statement's actions, groups and roles become typed entity ids. What its
//! condition means is `temper_step::interpret::cedar_form`'s, and this makes Cedar's node from each node of that, adding
//! nothing. What Cedar has no form for, a statement can still name: that part reads a key no request holds, so the
//! statement errors when it is reached, and an error ends the move as an engine error rather than skipping the
//! statement (S-AUTH-11).
use cedar_policy_core::ast as cedar;

use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{AppChange, AppPart, Decision, ReadFields, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::STAMP_NAMES;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Value};
use temper_step::interpret::cedar_form::{
    CedarForm, CedarTwo, PAYLOAD, PERSON, RESOURCE, VARIANT, forbidden_as_of_kind, form_of,
};

/// A key no context holds. Reading it is an evaluation error, which is what a part of a statement Cedar has no
/// form for must be.
const NO_FORM_IN_CEDAR: &str = "no_form_in_cedar";

/// The one id of the app's owners.
const OWNERS: &str = "owners";
/// The one id of what an agent of no known kind is in.
const NO_AGENT_KIND: &str = "unknown";
/// What a map's entry holds.
const KEY: &str = "key";
const VALUE: &str = "value";
/// What a blob's value holds.
const HASH: &str = "hash";
const SIZE: &str = "size";

/// The entity types of a request and a statement, none named by an app. A principal's type lives in the platform
/// namespace and a record's in the app's, so a principal and a record never have one id, whatever a type is called.
#[derive(Clone, Debug)]
pub struct Types {
    person: cedar::EntityType,
    agent_for_person: cedar::EntityType,
    app: cedar::EntityType,
    platform: cedar::EntityType,
    anonymous: cedar::EntityType,
    agent_kind: cedar::EntityType,
    no_agent_kind: cedar::EntityType,
    user: cedar::EntityType,
    no_person: cedar::EntityType,
    cause: cedar::EntityType,
    action: cedar::EntityType,
    read: cedar::EntityType,
    read_part: cedar::EntityType,
    change_of_app: cedar::EntityType,
    record: cedar::EntityType,
    part: cedar::EntityType,
    itself: cedar::EntityType,
    foreign: cedar::EntityType,
    group: cedar::EntityType,
    role: cedar::EntityType,
    owners: cedar::EntityType,
}

impl Types {
    /// These fixed names are all Cedar is ever asked to read, since it can make a type's name no other way.
    pub fn new() -> Option<Self> {
        let of = |name: &str| name.parse::<cedar::EntityType>().ok();
        Some(Self {
            person: of("Platform::Person")?,
            agent_for_person: of("Platform::AgentForPerson")?,
            app: of("Platform::App")?,
            platform: of("Platform::Platform")?,
            anonymous: of("Platform::Anonymous")?,
            agent_kind: of("Platform::AgentKind")?,
            no_agent_kind: of("Platform::NoAgentKind")?,
            user: of("Platform::User")?,
            no_person: of("Platform::NoPerson")?,
            cause: of("Platform::Cause")?,
            action: of("App::Action")?,
            read: of("App::Read")?,
            read_part: of("App::ReadPart")?,
            change_of_app: of("App::ChangeOfApp")?,
            record: of("App::Record")?,
            part: of("App::Part")?,
            itself: of("App::Itself")?,
            foreign: of("App::Foreign")?,
            group: of("App::Group")?,
            role: of("App::Role")?,
            owners: of("App::Owners")?,
        })
    }

    const fn of_kind(&self, kind: CallerKind) -> &cedar::EntityType {
        match kind {
            CallerKind::Person => &self.person,
            CallerKind::AgentForPerson => &self.agent_for_person,
            CallerKind::App => &self.app,
            CallerKind::Platform => &self.platform,
            CallerKind::Anonymous => &self.anonymous,
        }
    }

    pub fn principal(&self, kind: CallerKind, id: &OpaqueId) -> cedar::EntityUID {
        uid(self.of_kind(kind), id.as_str())
    }

    /// What an agent of this kind is in (S-AUTH-08). Only the principal's own entity says so.
    pub fn agent_kind(&self, kind: &Name) -> cedar::EntityUID {
        uid(&self.agent_kind, kind.as_str())
    }

    /// What an agent no list says the kind of is in.
    pub fn no_agent_kind(&self) -> cedar::EntityUID {
        uid(&self.no_agent_kind, NO_AGENT_KIND)
    }

    pub fn user(&self, id: &OpaqueId) -> cedar::EntityUID {
        uid(&self.user, id.as_str())
    }

    /// The one typed value that means no person is behind a move.
    pub fn no_person(&self) -> cedar::EntityUID {
        uid(&self.no_person, PERSON)
    }

    pub fn cause(&self, cause: Cause) -> cedar::EntityUID {
        let word = match cause {
            Cause::Request => "Request",
            Cause::TimerFire => "TimerFire",
            Cause::IntentDelivery => "IntentDelivery",
            Cause::Message => "Message",
            Cause::ModuleAnswer => "ModuleAnswer",
            Cause::EffectAnswer => "EffectAnswer",
        };
        uid(&self.cause, word)
    }

    /// An action's one id: the name the IR declares it by.
    pub fn action(&self, action: &Name) -> cedar::EntityUID {
        uid(&self.action, action.as_str())
    }

    /// The read of one field of one record type, as an action of its own.
    pub fn read_of(&self, record: &Name, field: &str) -> cedar::EntityUID {
        uid(&self.read, &in_two(record, field))
    }

    /// A record's id, its type's name part of it. A name holds no `/`, so no two records share one.
    pub fn record(&self, record: &Name, id: &OpaqueId) -> cedar::EntityUID {
        uid(&self.record, &in_two(record, id.as_str()))
    }

    /// The read of one part of the app, as an action of its own.
    pub fn read_of_part(&self, part: AppPart) -> cedar::EntityUID {
        uid(&self.read_part, part_id(part))
    }

    /// One part of the app, as what a read of it is about.
    pub fn part(&self, part: AppPart) -> cedar::EntityUID {
        uid(&self.part, part_id(part))
    }

    /// One change to the app, as an action of its own. Its type is its own, so no app's action, read or part has its
    /// id, whatever the app names them.
    pub fn change_of_app(&self, change: AppChange) -> cedar::EntityUID {
        uid(&self.change_of_app, change_id(change))
    }

    /// The app itself, as what a change of it is about.
    pub fn the_app(&self) -> cedar::EntityUID {
        uid(&self.itself, "app")
    }

    /// What a principal is in when a grant makes it one of the app's owners.
    pub fn owners(&self) -> cedar::EntityUID {
        uid(&self.owners, OWNERS)
    }

    pub fn group(&self, group: &Name) -> cedar::EntityUID {
        uid(&self.group, group.as_str())
    }

    pub fn role(&self, role: &Name) -> cedar::EntityUID {
        uid(&self.role, role.as_str())
    }
}

const fn part_id(part: AppPart) -> &'static str {
    match part {
        AppPart::Grants => "grants",
        AppPart::EventStream => "event_stream",
        AppPart::PendingWork => "pending_work",
        AppPart::VaultKeys => "vault_keys",
        AppPart::Status => "status",
        AppPart::Commits => "commits",
    }
}

const fn change_id(change: AppChange) -> &'static str {
    match change {
        AppChange::Propose => "propose",
        AppChange::Deploy => "deploy",
        AppChange::GiveGrant => "give_grant",
        AppChange::TakeGrant => "take_grant",
        AppChange::ReadProposals => "read_proposals",
        AppChange::SetApprover => "set_approver",
        AppChange::SetEnvelope => "set_envelope",
        AppChange::SetStandingPolicy => "set_standing_policy",
        AppChange::Hold => "hold",
        AppChange::Rename => "rename",
        AppChange::Delete => "delete",
        AppChange::WriteVaultKey => "write_vault_key",
    }
}

fn in_two(name: &Name, rest: &str) -> String {
    format!("{}/{rest}", name.as_str())
}

fn uid(of: &cedar::EntityType, id: &str) -> cedar::EntityUID {
    cedar::EntityUID::from_components(of.clone(), cedar::Eid::new(id), None)
}

/// Each key with its value, where Cedar can hold the value. One it can't stays out, so a statement that reads it
/// errors, and one that reads something else still decides.
pub fn attributes<'a>(
    types: &Types,
    values: impl Iterator<Item = (&'a Name, &'a Value)>,
    depth: &temper_ir::limits::Below,
) -> Vec<(&'a str, cedar::RestrictedExpr)> {
    let held = values.filter_map(|(key, value)| Some((key.as_str(), value_of(types, value, depth.child())?)));
    held.collect()
}

/// A restricted record of these pairs, or none if a key repeats, which no caller here allows.
pub fn record_of<K: AsRef<str>>(pairs: Vec<(K, cedar::RestrictedExpr)>) -> Option<cedar::RestrictedExpr> {
    let fields = pairs.into_iter().map(|(key, value)| (key.as_ref().into(), value));
    cedar::RestrictedExpr::record(fields).ok()
}

/// A value as Cedar holds it, or none when it can't: a number past its 64 bits, anywhere inside.
pub fn value_of(types: &Types, value: &Value, depth: DepthLeft) -> Option<cedar::RestrictedExpr> {
    let below = depth.deeper().ok()?;
    let each = |part: &Value| value_of(types, part, below.child());
    Some(match value {
        Value::Bool(truth) => cedar::RestrictedExpr::val(*truth),
        Value::Int(int) | Value::Milliseconds(int) | Value::Time(Time(int)) => {
            cedar::RestrictedExpr::val(long_of(int)?)
        }
        Value::Text(text) => cedar::RestrictedExpr::val(text.as_str()),
        Value::Blob(Blob { hash, size }) => {
            let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
            let size = i64::try_from(size.0).ok()?;
            record_of(vec![
                (HASH, cedar::RestrictedExpr::val(hex.as_str())),
                (SIZE, cedar::RestrictedExpr::val(size)),
            ])?
        }
        Value::Record(fields) => {
            let mut pairs = Vec::new();
            for (key, field) in fields {
                pairs.push((key.as_str(), each(field)?));
            }
            record_of(pairs)?
        }
        // Cedar's sets have no order and hold nothing twice, so a list is a record by position, and two lists
        // are equal just when they are item by item.
        Value::List(items) => {
            let mut pairs = Vec::new();
            for (at, item) in items.iter().enumerate() {
                pairs.push((at.to_string(), each(item)?));
            }
            record_of(pairs)?
        }
        Value::Set(items) => {
            let items: Option<Vec<_>> = items.iter().map(each).collect();
            cedar::RestrictedExpr::set(items?)
        }
        Value::Map(entries) => {
            let mut held = Vec::new();
            for (key, entry) in entries {
                held.push(record_of(vec![(KEY, each(key)?), (VALUE, each(entry)?)])?);
            }
            cedar::RestrictedExpr::set(held)
        }
        Value::Sum { variant, payload } => {
            let mut pairs = vec![(VARIANT, cedar::RestrictedExpr::val(variant.as_str()))];
            if let Some(payload) = payload {
                pairs.push((PAYLOAD, each(payload)?));
            }
            record_of(pairs)?
        }
        Value::Id { record, id } => cedar::RestrictedExpr::val(types.record(record, id)),
        Value::ForeignId { alias, id } => cedar::RestrictedExpr::val(uid(&types.foreign, &in_two(alias, id.as_str()))),
        Value::User(id) => cedar::RestrictedExpr::val(types.user(id)),
        Value::Principal(who) => cedar::RestrictedExpr::val(principal_uid(types, who)),
    })
}

fn principal_uid(types: &Types, who: &Principal) -> cedar::EntityUID {
    types.principal(who.kind(), who.id())
}

/// The number Cedar's integers hold, if they hold it. The IR's have no bound and theirs have 64 bits.
fn long_of(int: &Int) -> Option<i64> {
    let magnitude = int.magnitude().iter().try_fold(0_i128, |total, byte| {
        total.checked_mul(256)?.checked_add(i128::from(*byte))
    })?;
    let signed = if int.is_negative() {
        magnitude.checked_neg()?
    } else {
        magnitude
    };
    i64::try_from(signed).ok()
}

fn variable(which: cedar::Var) -> cedar::Expr {
    cedar::Expr::var(which)
}

fn in_context(key: &str) -> cedar::Expr {
    cedar::Expr::get_attr(variable(cedar::Var::Context), key.into())
}

fn no_form_in_cedar() -> cedar::Expr {
    in_context(NO_FORM_IN_CEDAR)
}

/// Cedar's node for each node of what a condition says, and nothing more. A record that repeats a key, or an empty
/// join, can't come from the step, and if one did it would end as what has no form, not as a value.
fn expr_of(types: &Types, form: CedarForm<'_>, depth: DepthLeft) -> cedar::Expr {
    let Ok(below) = depth.deeper() else {
        return no_form_in_cedar();
    };
    let node = |part: Box<CedarForm<'_>>| expr_of(types, *part, below.child());
    match form {
        CedarForm::NoForm => no_form_in_cedar(),
        CedarForm::Literal(value) => value_of(types, value, below.child()).map_or_else(no_form_in_cedar, Into::into),
        CedarForm::Text(text) => cedar::Expr::val(text),
        CedarForm::Truth(truth) => cedar::Expr::val(truth),
        CedarForm::Cause(cause) => cedar::Expr::val(types.cause(cause)),
        CedarForm::Principal => variable(cedar::Var::Principal),
        CedarForm::Resource => variable(cedar::Var::Resource),
        CedarForm::Context => variable(cedar::Var::Context),
        CedarForm::Attribute(of, key) => cedar::Expr::get_attr(node(of), key.into()),
        CedarForm::IsCaller(who, kind) => cedar::Expr::is_entity_type(node(who), types.of_kind(kind).clone()),
        CedarForm::AgentOfKind(kind) => cedar::Expr::is_in(
            variable(cedar::Var::Principal),
            cedar::Expr::val(types.agent_kind(kind)),
        ),
        CedarForm::AgentOfNoKnownKind => {
            cedar::Expr::is_in(variable(cedar::Var::Principal), cedar::Expr::val(types.no_agent_kind()))
        }
        CedarForm::Not(one) => cedar::Expr::not(node(one)),
        CedarForm::Negate(one) => cedar::Expr::neg(node(one)),
        CedarForm::Two(op, one, other) => two(op, node(one), node(other)),
        CedarForm::If(condition, then, otherwise) => cedar::Expr::ite(node(condition), node(then), node(otherwise)),
        CedarForm::And(items) => joined(types, items, below.child(), cedar::Expr::and),
        CedarForm::Or(items) => joined(types, items, below.child(), cedar::Expr::or),
        CedarForm::Set(items) => cedar::Expr::set(items.into_iter().map(|item| expr_of(types, item, below.child()))),
        CedarForm::Record(pairs) => cedar::Expr::record(
            pairs
                .into_iter()
                .map(|(key, part)| (key.into(), expr_of(types, part, below.child()))),
        )
        .unwrap_or_else(|_| no_form_in_cedar()),
    }
}

fn two(op: CedarTwo, one: cedar::Expr, other: cedar::Expr) -> cedar::Expr {
    match op {
        CedarTwo::Equal => cedar::Expr::is_eq(one, other),
        CedarTwo::NotEqual => cedar::Expr::noteq(one, other),
        CedarTwo::Add => cedar::Expr::add(one, other),
        CedarTwo::Subtract => cedar::Expr::sub(one, other),
        CedarTwo::Multiply => cedar::Expr::mul(one, other),
        CedarTwo::Less => cedar::Expr::less(one, other),
        CedarTwo::LessOrEqual => cedar::Expr::lesseq(one, other),
        CedarTwo::Greater => cedar::Expr::greater(one, other),
        CedarTwo::GreaterOrEqual => cedar::Expr::greatereq(one, other),
        CedarTwo::Contains => cedar::Expr::contains(one, other),
        CedarTwo::ContainsAll => cedar::Expr::contains_all(one, other),
    }
}

fn joined(
    types: &Types,
    items: Vec<CedarForm<'_>>,
    depth: DepthLeft,
    join: fn(cedar::Expr, cedar::Expr) -> cedar::Expr,
) -> cedar::Expr {
    let Ok(below) = depth.deeper() else {
        return no_form_in_cedar();
    };
    let mut each = items.into_iter().map(|item| expr_of(types, item, below.child()));
    each.next()
        .map_or_else(no_form_in_cedar, |first| each.fold(first, join))
}

/// What a condition says of the record a request is about, as its form has it: a condition's form names the request's
/// `resource` in the context only to read what a record holds, and an id is the request's own, so naming that says
/// nothing of the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfTheRecord {
    pub reads_it: bool,
    /// A part of it has no form, which is never dropped.
    pub has_no_form: bool,
}

pub fn of_the_record(condition: &Expr) -> OfTheRecord {
    let mut said = OfTheRecord {
        reads_it: false,
        has_no_form: false,
    };
    let form = form_of(condition, DepthLeft::of(RECURSION));
    let mut pending = vec![&form];
    while let Some(current) = pending.pop() {
        match current {
            CedarForm::NoForm => said.has_no_form = true,
            CedarForm::Attribute(of, key) => {
                said.reads_it |= *key == RESOURCE && matches!(**of, CedarForm::Context);
                pending.push(of);
            }
            CedarForm::IsCaller(one, ..) | CedarForm::Not(one) | CedarForm::Negate(one) => pending.push(one),
            CedarForm::Two(_op, one, other) => pending.extend([&**one, &**other]),
            CedarForm::If(condition, then, otherwise) => pending.extend([&**condition, &**then, &**otherwise]),
            CedarForm::And(each_part) | CedarForm::Or(each_part) | CedarForm::Set(each_part) => {
                pending.extend(each_part);
            }
            CedarForm::Record(keyed_parts) => pending.extend(keyed_parts.iter().map(|(_, part)| part)),
            CedarForm::Literal(..)
            | CedarForm::Text(..)
            | CedarForm::Truth(..)
            | CedarForm::Cause(..)
            | CedarForm::Principal
            | CedarForm::Resource
            | CedarForm::Context
            | CedarForm::AgentOfKind(..)
            | CedarForm::AgentOfNoKnownKind => {}
        }
    }
    said
}

/// How many actions of Cedar's a statement covers, and how many nodes its condition has.
#[derive(Clone, Debug)]
pub struct Weight {
    pub covers: Vec<cedar::EntityUID>,
    pub nodes: u64,
}

fn nodes_of(condition: Option<&Expr>) -> u64 {
    let mut nodes = 0_u64;
    let mut pending: Vec<&Expr> = condition.into_iter().collect();
    while let Some(current) = pending.pop() {
        nodes = nodes.saturating_add(1);
        pending.extend(current.parts());
    }
    nodes
}

/// The Cedar actions a statement covers. A read's cover is each field it lets through, so what it leaves out it
/// withholds, and reading every field is said by the statement and known from the record's own declaration.
fn covers(types: &Types, app: &App, statement: &Statement) -> Vec<cedar::EntityUID> {
    match &statement.what {
        What::Moves { actions, .. } => actions.iter().map(|action| types.action(&action.0)).collect(),
        What::Reads {
            record,
            fields: ReadFields::Only(fields),
        } => fields
            .iter()
            .map(|field| types.read_of(&record.0, field.as_str()))
            .collect(),
        What::Reads {
            record,
            fields: ReadFields::All,
        } => {
            let declared = app.record(&record.0).into_iter().flat_map(|one| &one.fields);
            let named = declared.map(|field| field.name.as_str()).chain(STAMP_NAMES);
            named.map(|field| types.read_of(&record.0, field)).collect()
        }
        What::ReadsOfApp(part) => vec![types.read_of_part(*part)],
        What::ChangesOfApp(change) => vec![types.change_of_app(*change)],
    }
}

/// What a forbid of an agent's kind says of its caller.
fn the_kind_forbidden(types: &Types, kind: &Name) -> cedar::Expr {
    expr_of(types, forbidden_as_of_kind(kind), DepthLeft::of(RECURSION))
}

/// The library's built-in statements, which sit under every app's own (S-POLICY-02, S-POLICY-09): they permit the
/// platform to delete the app, to hold it (S-EVOLVE-15), to read its status (S-CLUSTER-07) and to write its vault keys,
/// and no one anything else. They name no role an app declares, and a forbid among the app's own statements overrides
/// any of them, as any forbid overrides a permit.
pub fn built_in_statements() -> [Statement; 4] {
    let the_platform = |what| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Platform),
        what,
        condition: None,
    };
    [
        the_platform(What::ChangesOfApp(AppChange::Delete)),
        the_platform(What::ChangesOfApp(AppChange::Hold)),
        the_platform(What::ReadsOfApp(AppPart::Status)),
        the_platform(What::ChangesOfApp(AppChange::WriteVaultKey)),
    ]
}

/// One statement as Cedar's policy, under its name, and what it weighs.
pub fn policy_of(
    types: &Types,
    app: &App,
    name: &str,
    statement: &Statement,
) -> Result<(cedar::StaticPolicy, Weight), cedar::UnexpectedSlotError> {
    let effect = match statement.decision {
        Decision::Permit => cedar::Effect::Permit,
        Decision::Forbid => cedar::Effect::Forbid,
    };
    let mut says = statement
        .condition
        .as_ref()
        .map(|one| expr_of(types, form_of(one, DepthLeft::of(RECURSION)), DepthLeft::of(RECURSION)));
    let principal = match &statement.who {
        Who::Caller(kind) => cedar::PrincipalConstraint::is_entity_type(types.of_kind(*kind).clone().into()),
        Who::AgentOfKind(kind) => match statement.decision {
            Decision::Permit => cedar::PrincipalConstraint::is_in(types.agent_kind(kind).into()),
            Decision::Forbid => {
                says = Some(match says.take() {
                    Some(condition) => cedar::Expr::and(the_kind_forbidden(types, kind), condition),
                    None => the_kind_forbidden(types, kind),
                });
                let agent = types.of_kind(CallerKind::AgentForPerson).clone();
                cedar::PrincipalConstraint::is_entity_type(agent.into())
            }
        },
        Who::Group(group) => cedar::PrincipalConstraint::is_in(types.group(&group.0).into()),
        Who::Role(role) => cedar::PrincipalConstraint::is_in(types.role(&role.0).into()),
        Who::Owners => cedar::PrincipalConstraint::is_in(types.owners().into()),
        Who::ImportedApp(alias) => match app.import(alias) {
            Some(import) => cedar::PrincipalConstraint::is_eq(types.principal(CallerKind::App, &import.app_id).into()),
            // The loader refuses this, and a statement that can't say who it means is never skipped.
            None => {
                says = Some(no_form_in_cedar());
                cedar::PrincipalConstraint::any()
            }
        },
    };
    let covered = covers(types, app, statement);
    let policy = cedar::StaticPolicy::new(
        cedar::PolicyID::from_string(name),
        None,
        cedar::Annotations::new(),
        effect,
        principal,
        cedar::ActionConstraint::is_in(covered.clone()),
        cedar::ResourceConstraint::any(),
        says,
    )?;
    let weight = Weight {
        covers: covered,
        nodes: nodes_of(statement.condition.as_ref()),
    };
    Ok((policy, weight))
}

/// A statement's stable name, worked out from what it says and scoped by the tenant and app serving it, so moving it
/// keeps its name, changing what it says gives it a new one, and the same words in two apps are two statements
/// (S-POLICY-01). An engine error names only this.
pub fn statement_name(serving_in: &str, statement: &Statement) -> String {
    let says = format!("{serving_in}\n{statement:?}");
    format!("statement_{}", sha256(says.as_bytes()).hex())
}
