//! The IR's typed statements as Cedar's own policies, built from Cedar's syntax tree (S-POLICY-02).
//!
//! No policy here passes through text. A statement's actions, groups and roles become typed entity ids, and
//! its condition becomes Cedar's expression node by node. What Cedar has no form for, a statement can still
//! name: that part reads a key no request holds, so the statement errors when it is reached, and an error
//! ends the move as an engine error rather than skipping the statement (S-AUTH-11).
use cedar_policy_core::ast as cedar;

use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::policy::{AppPart, Decision, ReadFields, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{STAMP_NAMES, Stamp};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Value};

/// The request's context keys. Record data sits only under `RESOURCE` and input only under `INPUT`, so neither can
/// reach the others. They are here and not on the entities, which Cedar builds only from what decides in hash order.
pub const ACTING_FOR: &str = "acting_for";
pub const CAUSE: &str = "cause";
pub const NOW: &str = "now";
pub const INPUT: &str = "input";
pub const RESOURCE: &str = "resource";
/// The person the principal is, or acts for.
pub const PERSON: &str = "person";
/// A key no context holds. Reading it is an evaluation error, which is what a part of a statement Cedar has no
/// form for must be.
const NO_FORM_IN_CEDAR: &str = "no_form_in_cedar";

/// The one id of the app's owners.
const OWNERS: &str = "owners";
/// What a sum's value holds.
const VARIANT: &str = "variant";
const PAYLOAD: &str = "payload";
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
    user: cedar::EntityType,
    no_person: cedar::EntityType,
    cause: cedar::EntityType,
    action: cedar::EntityType,
    read: cedar::EntityType,
    read_part: cedar::EntityType,
    record: cedar::EntityType,
    part: cedar::EntityType,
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
            user: of("Platform::User")?,
            no_person: of("Platform::NoPerson")?,
            cause: of("Platform::Cause")?,
            action: of("App::Action")?,
            read: of("App::Read")?,
            read_part: of("App::ReadPart")?,
            record: of("App::Record")?,
            part: of("App::Part")?,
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

/// One condition's expression in Cedar.
fn condition(types: &Types, expr: &Expr, depth: DepthLeft) -> cedar::Expr {
    let Ok(below) = depth.deeper() else {
        return no_form_in_cedar();
    };
    let say = |part: &Expr| condition(types, part, below.child());
    match expr {
        Expr::Literal(value) => value_of(types, value, below.child()).map_or_else(no_form_in_cedar, Into::into),
        Expr::This => variable(cedar::Var::Resource),
        Expr::Input(key) => {
            let input = in_context(INPUT);
            cedar::Expr::get_attr(input, key.as_str().into())
        }
        Expr::Context(Context::Now) => in_context(NOW),
        Expr::Context(Context::Principal) => variable(cedar::Var::Principal),
        Expr::Context(Context::ActingFor) => in_context(ACTING_FOR),
        Expr::CausedBy(cause) => cedar::Expr::is_eq(in_context(CAUSE), cedar::Expr::val(types.cause(*cause))),
        Expr::CallerIs(kind) => {
            cedar::Expr::is_entity_type(variable(cedar::Var::Principal), types.of_kind(*kind).clone())
        }
        Expr::Field { of, field, .. } => {
            let holder = if matches!(**of, Expr::This) {
                in_context(RESOURCE)
            } else {
                say(of)
            };
            cedar::Expr::get_attr(holder, field.as_str().into())
        }
        Expr::Stamp { of, which } => {
            let [created, updated] = STAMP_NAMES;
            let name = match which {
                Stamp::Created => created,
                Stamp::Updated => updated,
            };
            let holder = if matches!(**of, Expr::This) {
                in_context(RESOURCE)
            } else {
                say(of)
            };
            cedar::Expr::get_attr(holder, name.into())
        }
        // Only the request's own principal has a person a request holds.
        Expr::Unary(UnaryOp::PersonOf, one) if matches!(**one, Expr::Context(Context::Principal)) => in_context(PERSON),
        Expr::Unary(op, one) => unary(*op, say(one)),
        Expr::Binary(op, one, two) => binary(*op, say(one), say(two)),
        Expr::Many(op, items) => many(*op, items.iter().map(say).collect()),
        Expr::If {
            condition,
            then,
            otherwise,
        } => cedar::Expr::ite(say(condition), say(then), say(otherwise)),
        Expr::MakeRecord(fields) => {
            let pairs = fields.iter().map(|(key, field)| (key.as_str().into(), say(field)));
            cedar::Expr::record(pairs).unwrap_or_else(|_| no_form_in_cedar())
        }
        Expr::Variant { name, payload } => {
            let mut pairs = vec![(VARIANT.into(), cedar::Expr::val(name.as_str()))];
            if let Some(payload) = payload {
                pairs.push((PAYLOAD.into(), say(payload)));
            }
            cedar::Expr::record(pairs).unwrap_or_else(|_| no_form_in_cedar())
        }
        // Cedar has no binder, no table, no way to build a changed value, no text from values, no digest and no
        // calendar.
        Expr::Bound(_)
        | Expr::Table(_)
        | Expr::NextTable(_)
        | Expr::With { .. }
        | Expr::MakeMap(_)
        | Expr::Put { .. }
        | Expr::Match { .. }
        | Expr::Bind { .. }
        | Expr::Fold { .. }
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(_)
        | Expr::Calendar { .. } => no_form_in_cedar(),
    }
}

fn unary(op: UnaryOp, one: cedar::Expr) -> cedar::Expr {
    match op {
        UnaryOp::Not => cedar::Expr::not(one),
        UnaryOp::Negate => cedar::Expr::neg(one),
        UnaryOp::PersonOf | UnaryOp::Size | UnaryOp::Length | UnaryOp::Head | UnaryOp::Tail | UnaryOp::Keys => {
            no_form_in_cedar()
        }
    }
}

fn binary(op: BinaryOp, one: cedar::Expr, two: cedar::Expr) -> cedar::Expr {
    match op {
        BinaryOp::Implies => cedar::Expr::or(cedar::Expr::not(one), two),
        BinaryOp::Iff | BinaryOp::Equal => cedar::Expr::is_eq(one, two),
        BinaryOp::NotEqual => cedar::Expr::noteq(one, two),
        BinaryOp::Add | BinaryOp::TimePlus => cedar::Expr::add(one, two),
        BinaryOp::Subtract | BinaryOp::TimeBetween => cedar::Expr::sub(one, two),
        BinaryOp::Multiply => cedar::Expr::mul(one, two),
        BinaryOp::Less => cedar::Expr::less(one, two),
        BinaryOp::LessOrEqual => cedar::Expr::lesseq(one, two),
        BinaryOp::Greater => cedar::Expr::greater(one, two),
        BinaryOp::GreaterOrEqual => cedar::Expr::greatereq(one, two),
        BinaryOp::Contains => cedar::Expr::contains(one, two),
        BinaryOp::IsSubset => cedar::Expr::contains_all(two, one),
        BinaryOp::Divide
        | BinaryOp::Remainder
        | BinaryOp::Union
        | BinaryOp::Intersection
        | BinaryOp::Difference
        | BinaryOp::Append
        | BinaryOp::Concat
        | BinaryOp::At
        | BinaryOp::Get
        | BinaryOp::ChildId => no_form_in_cedar(),
    }
}

fn many(op: ManyOp, items: Vec<cedar::Expr>) -> cedar::Expr {
    let folded = |start: bool, join: fn(cedar::Expr, cedar::Expr) -> cedar::Expr| {
        let mut items = items.clone().into_iter();
        let first = items.next().unwrap_or_else(|| cedar::Expr::val(start));
        items.fold(first, join)
    };
    match op {
        ManyOp::And => folded(true, cedar::Expr::and),
        ManyOp::Or => folded(false, cedar::Expr::or),
        ManyOp::MakeSet => cedar::Expr::set(items),
        ManyOp::MakeList => {
            let pairs = items
                .into_iter()
                .enumerate()
                .map(|(at, item)| (at.to_string().into(), item));
            cedar::Expr::record(pairs).unwrap_or_else(|_| no_form_in_cedar())
        }
    }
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
    }
}

/// One statement as Cedar's policy, under the name its place gives it, and what it weighs.
pub fn policy_of(
    types: &Types,
    app: &App,
    at: usize,
    statement: &Statement,
) -> Result<(cedar::StaticPolicy, Weight), cedar::UnexpectedSlotError> {
    let effect = match statement.decision {
        Decision::Permit => cedar::Effect::Permit,
        Decision::Forbid => cedar::Effect::Forbid,
    };
    let mut says = statement
        .condition
        .as_ref()
        .map(|one| condition(types, one, DepthLeft::of(RECURSION)));
    let principal = match &statement.who {
        Who::Caller(kind) => cedar::PrincipalConstraint::is_entity_type(types.of_kind(*kind).clone().into()),
        Who::Group(group) => cedar::PrincipalConstraint::is_in(types.group(&group.0).into()),
        Who::Role(role) => cedar::PrincipalConstraint::is_in(types.role(&role.0).into()),
        Who::Owners => cedar::PrincipalConstraint::is_in(types.owners().into()),
        Who::ImportedApp(alias) => match app.import(alias) {
            Some(import) => {
                cedar::PrincipalConstraint::is_eq(types.principal(CallerKind::App, &import.app_id).into())
            }
            // The loader refuses this, and a statement that can't say who it means is never skipped.
            None => {
                says = Some(no_form_in_cedar());
                cedar::PrincipalConstraint::any()
            }
        },
    };
    let covered = covers(types, app, statement);
    let policy = cedar::StaticPolicy::new(
        statement_id(at),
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

/// A statement's name, by its place in the policy. An engine error names only this.
fn statement_id(at: usize) -> cedar::PolicyID {
    cedar::PolicyID::from_string(format!("statement-{at}"))
}
