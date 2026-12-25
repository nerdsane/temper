use std::collections::BTreeSet;

use cedar_policy_core::ast as cedar;

use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{AppChange, AppPart, Decision, ReadFields, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{STAMP_NAMES, Stamp};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Blob, Name, OpaqueId, Time, Value};
use temper_step::interpret::cedar_form::{
    CedarForm, CedarTwo, PAYLOAD, PERSON, RESOURCE, VARIANT, forbidden_as_of_kind, form_of, long_of,
};

const NO_FORM_IN_CEDAR: &str = "no_form_in_cedar";

const OWNERS: &str = "owners";
const NO_AGENT_KIND: &str = "unknown";
const KEY: &str = "key";
const VALUE: &str = "value";
const HASH: &str = "hash";
const SIZE: &str = "size";

#[derive(Clone, Debug)]
pub struct Types {
    person: cedar::EntityType,
    agent_for_person: cedar::EntityType,
    app: cedar::EntityType,
    platform: cedar::EntityType,
    anonymous: cedar::EntityType,
    hook: cedar::EntityType,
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
    pub fn new() -> Option<Self> {
        let of = |name: &str| name.parse::<cedar::EntityType>().ok();
        Some(Self {
            person: of("Platform::Person")?,
            agent_for_person: of("Platform::AgentForPerson")?,
            app: of("Platform::App")?,
            platform: of("Platform::Platform")?,
            anonymous: of("Platform::Anonymous")?,
            hook: of("Platform::Hook")?,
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
            CallerKind::Hook => &self.hook,
        }
    }

    pub fn principal(&self, kind: CallerKind, id: &OpaqueId) -> cedar::EntityUID {
        uid(self.of_kind(kind), id.as_str())
    }

    pub fn agent_kind(&self, kind: &Name) -> cedar::EntityUID {
        uid(&self.agent_kind, kind.as_str())
    }

    pub fn no_agent_kind(&self) -> cedar::EntityUID {
        uid(&self.no_agent_kind, NO_AGENT_KIND)
    }

    pub fn user(&self, id: &OpaqueId) -> cedar::EntityUID {
        uid(&self.user, id.as_str())
    }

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

    pub fn action(&self, record: &Name, action: &Name) -> cedar::EntityUID {
        uid(&self.action, &in_two(record, action.as_str()))
    }

    pub fn read_of(&self, record: &Name, field: &str) -> cedar::EntityUID {
        uid(&self.read, &in_two(record, field))
    }

    pub fn record(&self, record: &Name, id: &OpaqueId) -> cedar::EntityUID {
        uid(&self.record, &in_two(record, id.as_str()))
    }

    pub fn read_of_part(&self, part: AppPart) -> cedar::EntityUID {
        uid(&self.read_part, part.name().as_str())
    }

    pub fn part(&self, part: AppPart) -> cedar::EntityUID {
        uid(&self.part, part.name().as_str())
    }

    pub fn change_of_app(&self, change: AppChange) -> cedar::EntityUID {
        uid(&self.change_of_app, change.name().as_str())
    }

    pub fn the_app(&self) -> cedar::EntityUID {
        uid(&self.itself, "app")
    }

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

fn in_two(name: &Name, rest: &str) -> String {
    format!("{}/{rest}", name.as_str())
}

fn uid(of: &cedar::EntityType, id: &str) -> cedar::EntityUID {
    cedar::EntityUID::from_components(of.clone(), cedar::Eid::new(id), None)
}

pub fn attributes<'a>(
    types: &Types,
    values: impl Iterator<Item = (&'a Name, &'a Value)>,
    depth: &temper_ir::limits::Below,
) -> Vec<(&'a str, cedar::RestrictedExpr)> {
    let held = values.filter_map(|(key, value)| Some((key.as_str(), value_of(types, value, depth.child())?)));
    held.collect()
}

pub fn record_of<K: AsRef<str>>(pairs: Vec<(K, cedar::RestrictedExpr)>) -> Option<cedar::RestrictedExpr> {
    let fields = pairs.into_iter().map(|(key, value)| (key.as_ref().into(), value));
    cedar::RestrictedExpr::record(fields).ok()
}

pub fn value_of(types: &Types, value: &Value, depth: DepthLeft) -> Option<cedar::RestrictedExpr> {
    let below = depth.deeper().ok()?;
    let each = |part: &Value| value_of(types, part, below.child());
    Some(match value {
        Value::Bool(truth) => cedar::RestrictedExpr::val(*truth),
        Value::Int(int) | Value::Milliseconds(int) | Value::Time(Time(int)) => {
            cedar::RestrictedExpr::val(long_of(int)?)
        }
        Value::Text(text) => cedar::RestrictedExpr::val(text.as_str()),
        Value::Bytes(bytes) => cedar::RestrictedExpr::val(temper_ir::json::base64_of(bytes).as_str()),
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

fn variable(which: cedar::Var) -> cedar::Expr {
    cedar::Expr::var(which)
}

fn in_context(key: &str) -> cedar::Expr {
    cedar::Expr::get_attr(variable(cedar::Var::Context), key.into())
}

fn no_form_in_cedar() -> cedar::Expr {
    in_context(NO_FORM_IN_CEDAR)
}

fn expr_of(types: &Types, form: CedarForm<'_>, depth: DepthLeft) -> cedar::Expr {
    let Ok(below) = depth.deeper() else {
        return no_form_in_cedar();
    };
    let node = |part: Box<CedarForm<'_>>| expr_of(types, *part, below.child());
    match form {
        CedarForm::NoForm(_) => no_form_in_cedar(),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfTheRecord {
    pub reads_it: bool,
    pub reads_id: bool,
    pub has_no_form: bool,
}

pub fn of_the_record(condition: &Expr) -> OfTheRecord {
    let mut said = OfTheRecord {
        reads_it: false,
        reads_id: false,
        has_no_form: false,
    };
    let form = form_of(condition, DepthLeft::of(RECURSION));
    let mut pending = vec![&form];
    while let Some(current) = pending.pop() {
        match current {
            CedarForm::NoForm(_) => said.has_no_form = true,
            CedarForm::Resource => said.reads_id = true,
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
            | CedarForm::Context
            | CedarForm::AgentOfKind(..)
            | CedarForm::AgentOfNoKnownKind => {}
        }
    }
    said
}

/// The record's fields a condition reads, each by its name (`context.resource.<field>`), or None when it reads the
/// record's id or the record whole. A decision that reads no more than these fields is the same for every row whose
/// values of them are the same, which is what a list keys one Cedar decision by across its rows (`ListAuthorizer`).
pub fn fields_read(condition: &Expr) -> Option<BTreeSet<String>> {
    let form = form_of(condition, DepthLeft::of(RECURSION));
    let mut fields = BTreeSet::new();
    let mut pending = vec![&form];
    while let Some(current) = pending.pop() {
        match current {
            CedarForm::Resource => return None,
            CedarForm::Attribute(of, key) => match &**of {
                CedarForm::Attribute(inner, at) if *at == RESOURCE && matches!(**inner, CedarForm::Context) => {
                    fields.insert((*key).to_owned());
                }
                CedarForm::Context if *key == RESOURCE => return None,
                CedarForm::NoForm(..)
                | CedarForm::Literal(..)
                | CedarForm::Text(..)
                | CedarForm::Truth(..)
                | CedarForm::Cause(..)
                | CedarForm::Principal
                | CedarForm::Resource
                | CedarForm::Context
                | CedarForm::Attribute(..)
                | CedarForm::IsCaller(..)
                | CedarForm::AgentOfKind(..)
                | CedarForm::AgentOfNoKnownKind
                | CedarForm::Not(..)
                | CedarForm::Negate(..)
                | CedarForm::Two(..)
                | CedarForm::If(..)
                | CedarForm::And(..)
                | CedarForm::Or(..)
                | CedarForm::Set(..)
                | CedarForm::Record(..) => pending.push(of),
            },
            CedarForm::IsCaller(one, ..) | CedarForm::Not(one) | CedarForm::Negate(one) => pending.push(one),
            CedarForm::Two(_op, one, other) => pending.extend([&**one, &**other]),
            CedarForm::If(condition, then, otherwise) => pending.extend([&**condition, &**then, &**otherwise]),
            CedarForm::And(each_part) | CedarForm::Or(each_part) | CedarForm::Set(each_part) => {
                pending.extend(each_part);
            }
            CedarForm::Record(keyed_parts) => pending.extend(keyed_parts.iter().map(|(_, part)| part)),
            CedarForm::NoForm(..)
            | CedarForm::Literal(..)
            | CedarForm::Text(..)
            | CedarForm::Truth(..)
            | CedarForm::Cause(..)
            | CedarForm::Principal
            | CedarForm::Context
            | CedarForm::AgentOfKind(..)
            | CedarForm::AgentOfNoKnownKind => {}
        }
    }
    Some(fields)
}

pub fn covered_read_fields(app: &App, statement: &Statement) -> Option<(Name, Vec<Name>)> {
    let What::Reads { record, fields } = &statement.what else {
        return None;
    };
    let names = match fields {
        ReadFields::Only(fields) => fields.clone(),
        ReadFields::All => {
            let declared = app
                .record(&record.0)
                .into_iter()
                .flat_map(|one| one.fields.iter().map(|field| field.name.clone()));
            let stamps = Stamp::BOTH.iter().map(|stamp| stamp.name());
            declared.chain(stamps).collect()
        }
    };
    Some((record.0.clone(), names))
}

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

fn covers(types: &Types, app: &App, statement: &Statement) -> Vec<cedar::EntityUID> {
    match &statement.what {
        What::Moves { record, actions } => actions
            .iter()
            .map(|action| types.action(&record.0, &action.0))
            .collect(),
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

fn the_kind_forbidden(types: &Types, kind: &Name) -> cedar::Expr {
    expr_of(types, forbidden_as_of_kind(kind), DepthLeft::of(RECURSION))
}

pub use temper_ir::kinds::policy::built_in_statements;

pub fn policy_of(
    types: &Types,
    (app, itself): (&App, Option<&OpaqueId>),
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
        // The app itself, and no other app of its tenant or another (S-AUTH-07): another app is named by its import.
        // An authorizer that serves no app's scope knows no app as itself, so its permit lets no one in and its forbid holds
        // for every app.
        Who::Caller(CallerKind::App) => match (itself, statement.decision) {
            (Some(itself), _) => cedar::PrincipalConstraint::is_eq(types.principal(CallerKind::App, itself).into()),
            (None, Decision::Permit) => {
                says = Some(cedar::Expr::val(false));
                cedar::PrincipalConstraint::is_entity_type(types.of_kind(CallerKind::App).clone().into())
            }
            (None, Decision::Forbid) => {
                cedar::PrincipalConstraint::is_entity_type(types.of_kind(CallerKind::App).clone().into())
            }
        },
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

pub fn statement_name(serving_in: &str, statement: &Statement) -> String {
    let says = format!("{serving_in}\n{statement:?}");
    format!("statement_{}", sha256(says.as_bytes()).hex())
}
