//! An app as the explorer drives it: [`ExploreStep`] over the one step (S-VERIFY-04, S-WORK-12).
//!
//! Every move here goes through [`one_move::step`](crate::one_move::step), the rule checks it generates
//! included, and every rule is read by [`evaluate`], so the search has no second reading of what an app means.
//! A state is every actor's records and what their commits left pending. Each pending row is a move of its own,
//! which any other allowed move may precede, and [`may_go_next`](crate::explore::may_go_next) says which of them
//! may go. Nothing runs a chain: what a delivery leaves behind is a row of the next state.
//!
//! What the kernel does and the search needs to see:
//!
//! - A move a generated rule check refuses never lands, and the state after it holds what the state before it
//!   held, marked with that rule, so the rule's search has its run and every other search goes on as the runtime
//!   would. Its action counts as enabled, since its guard let it through.
//! - A refused request changes nothing. A refused follow-on still commits, as the machine's does: its row goes
//!   and nothing else changes. Its action does not count as enabled by that, and if the send named no path for a
//!   refusal, it claimed none would come, so a refusal is a false send.
//! - A timer is one arming per actor and timer: arming it again replaces it, and a cancel takes it away. Its fire
//!   runs on the record that armed it.
//! - An outside call, a module call, a message to another app and a grant each wait for an answer, which comes
//!   when it comes: the search tries each path the call names, with each value the instance gives what that path
//!   takes, and the outcome that names no path.
//!
//! A row that delivers a copy of itself is named by which of two armings it is, so a loop of one move is a cycle
//! of two states, and fairness can tell the row that went from the row it left behind (`run_is_fair`).
//!
//! The bounds it holds to, each printed: one commit time and one principal for every move, one id per slot of the
//! instance as a move's own record (a slot no first move has used is a fresh id, and one no move can reach a
//! missing one), and for each input what [`InputKind`] says of its type, whether a caller or an answer gives it.
//! What this does not model yet:
//! the kernel-run actors behind unique keys and grants, policy, a Quarantine's hold, and the moves that retry,
//! cancel or fail pending work.

use std::collections::BTreeMap;
use std::fmt::{self, Debug, Formatter};
use std::hash::{Hash, Hasher};

use temper_ir::errors::LimitReached;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, OutcomePaths, Sources};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::limits::{Bytes, DepthLeft, RECURSION};
use temper_ir::schema::{InputSchema, InputSource, ServerValues};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};

use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, InputFacts, InputKind, InputValue, Instance, PendingRow, Renaming, RuleAt,
    RuleFacts, RuleKind, Taken,
};
use temper_step::integers;
use temper_step::interpret::{
    Planned, Refusal, Tables, actions_it_sends_to, actions_it_sends_to_input, compared_literals, reads_commit_time,
    tables_gone_through,
};
use temper_step::one_move::{ActorRecords, Move, Moved, StepOutcome, TransitionTable, rule_reads_true, step};
use temper_step::rule_checks::Reads;

/// Who every move a search tries runs as.
const SEARCH_PRINCIPAL: &str = "the_explorer";
/// What a text input tries besides the texts that guards and rules compare it with.
const FRESH_TEXT: &str = "fresh";

// ---- ids ----

/// The id of the record in one slot of an instance.
pub fn slot_id(slot: usize) -> OpaqueId {
    OpaqueId::new(format!("s{slot}"))
}

fn slot_of(id: &str) -> Option<usize> {
    id.strip_prefix('s')?.parse().ok()
}

/// A child's id is its parent's, with its length, and a part of its own (`child_id`). This is the parent's id and
/// the part, if it is one.
fn child_parts(id: &str) -> Option<(&str, &str)> {
    let (length, rest) = id.split_once(':')?;
    rest.split_at_checked(length.parse().ok()?)
}

/// The id at the top of an entity group, which names its actor.
fn group_id(id: &OpaqueId) -> OpaqueId {
    let mut top = id.as_str();
    while let Some((parent, _)) = child_parts(top) {
        top = parent;
    }
    OpaqueId::new(top.to_string())
}

fn renamed_id(id: &OpaqueId, renaming: &Renaming) -> OpaqueId {
    let mut parts = Vec::new();
    let mut top = id.as_str();
    while let Some((parent, part)) = child_parts(top) {
        parts.push(part);
        top = parent;
    }
    let mut renamed = match slot_of(top) {
        Some(slot) => slot_id(renaming.to(slot)).as_str().to_string(),
        None => top.to_string(),
    };
    for part in parts.iter().rev() {
        renamed = format!("{}:{renamed}{part}", renamed.len());
    }
    OpaqueId::new(renamed)
}

fn renamed_value(value: &Value, renaming: &Renaming, depth: DepthLeft) -> Result<Value, LimitReached> {
    let below = depth.deeper()?;
    Ok(match value {
        Value::Id { record, id } => Value::Id {
            record: record.clone(),
            id: renamed_id(id, renaming),
        },
        Value::Record(fields) => {
            let mut renamed = BTreeMap::new();
            for (name, field) in fields {
                renamed.insert(name.clone(), renamed_value(field, renaming, below.child())?);
            }
            Value::Record(renamed.into())
        }
        Value::List(items) => {
            let mut renamed = Vec::new();
            for item in items {
                renamed.push(renamed_value(item, renaming, below.child())?);
            }
            Value::List(renamed)
        }
        Value::Set(items) => {
            let mut renamed = std::collections::BTreeSet::new();
            for item in items {
                renamed.insert(renamed_value(item, renaming, below.child())?);
            }
            Value::Set(renamed.into())
        }
        Value::Map(entries) => {
            let mut renamed = BTreeMap::new();
            for (key, item) in entries {
                renamed.insert(
                    renamed_value(key, renaming, below.child())?,
                    renamed_value(item, renaming, below.child())?,
                );
            }
            Value::Map(renamed.into())
        }
        Value::Sum { variant, payload } => Value::Sum {
            variant: variant.clone(),
            payload: match payload {
                Some(payload) => Some(Box::new(renamed_value(payload, renaming, below.child())?)),
                None => None,
            },
        },
        Value::Bool(_)
        | Value::Int(_)
        | Value::Text(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => value.clone(),
    })
}

/// A value too deep to rename stays as it is, and is too deep for `encode` as well, which refuses it.
fn renamed_or_same(value: &Value, renaming: &Renaming) -> Value {
    renamed_value(value, renaming, DepthLeft::of(RECURSION)).unwrap_or_else(|_| value.clone())
}

fn renamed_input(input: &BTreeMap<Name, Value>, renaming: &Renaming) -> BTreeMap<Name, Value> {
    let renamed = input
        .iter()
        .map(|(key, value)| (key.clone(), renamed_or_same(value, renaming)));
    renamed.collect()
}

// ---- what a search picks ----

/// One value an input tries: a slot of the instance, which names a record once the input's type says which
/// type, or a value.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pick {
    Slot(usize),
    Value(Value),
}

impl Pick {
    fn moved_by(&self, by: i128) -> Option<Self> {
        let Pick::Value(value) = self else {
            return None;
        };
        let moved = |number: &Int| integers::add(number, &Int::from_i128(by)).ok();
        let moved = match value {
            Value::Int(number) => moved(number).map(Value::Int),
            Value::Milliseconds(number) => moved(number)
                .filter(|number| !number.is_negative())
                .map(Value::Milliseconds),
            Value::Time(Time(number)) => moved(number).map(|number| Value::Time(Time(number))),
            Value::Bool(_)
            | Value::Text(_)
            | Value::Blob(_)
            | Value::Record(_)
            | Value::List(_)
            | Value::Set(_)
            | Value::Map(_)
            | Value::Sum { .. }
            | Value::Id { .. }
            | Value::ForeignId { .. }
            | Value::User(_)
            | Value::Principal(_) => None,
        };
        moved.map(Pick::Value)
    }

    /// The value it stands for, in an input of this type.
    fn value(&self, ty: &Type) -> Option<Value> {
        match self {
            Pick::Value(value) => Some(value.clone()),
            Pick::Slot(slot) => match ty {
                Type::Id(record) => Some(Value::Id {
                    record: record.clone(),
                    id: slot_id(*slot),
                }),
                Type::Bool
                | Type::Int
                | Type::Text
                | Type::Time
                | Type::Milliseconds
                | Type::Blob
                | Type::Record(_)
                | Type::List(_)
                | Type::Set(_)
                | Type::Map(..)
                | Type::Sum(_)
                | Type::ForeignId(_)
                | Type::User
                | Type::Principal => None,
            },
        }
    }
}

impl InputValue for Pick {
    fn first() -> Self {
        Pick::Value(Value::Int(Int::from_i128(0)))
    }

    fn minus_one(&self) -> Option<Self> {
        self.moved_by(-1)
    }

    fn plus_one(&self) -> Option<Self> {
        self.moved_by(1)
    }

    fn id(slot: usize) -> Self {
        Pick::Slot(slot)
    }
}

/// As the report prints a bound: a number as a number, and a slot as the id it names.
impl Debug for Pick {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Pick::Slot(slot) => f.write_str(slot_id(*slot).as_str()),
            Pick::Value(value) => {
                if let Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) = value {
                    f.write_str(&integers::decimal(number))
                } else {
                    write!(f, "{value:?}")
                }
            }
        }
    }
}

// ---- a state ----

/// One actor: the type at the top of its entity group, and the id at the top.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Actor {
    pub record: Name,
    pub id: OpaqueId,
}

/// One sender's rows to one receiver, which go in the sender's log order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Lane {
    pub from: Actor,
    pub to: Actor,
}

/// An intent or a message, delivered as a later move.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct QueuedRow {
    pub action: Name,
    pub record: OpaqueId,
    pub input: BTreeMap<Name, Value>,
    pub cause: Cause,
    /// Where its outcome goes back to: the sender's record, with the action for each outcome the send names.
    pub sender: OpaqueId,
    pub on_applied: Option<Name>,
    pub on_refused: Option<Name>,
    /// Which of two armings it is, when a delivery leaves a copy of what it delivered.
    pub arming: bool,
}

/// A timer's one live arming on its actor.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimerRow {
    pub timer: Name,
    pub record: OpaqueId,
    pub input: BTreeMap<Name, Value>,
    pub arming: bool,
}

/// A call that waits for its answer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AnswerRow {
    /// The action that made the call.
    pub maker: Name,
    pub record: OpaqueId,
    pub cause: Cause,
    /// The actions its outcomes go on to, each once.
    pub paths: Vec<Name>,
    /// Whether some outcome names no path, so that a call can also end with nothing more to do.
    pub may_end_here: bool,
}

/// Every actor's records and all that their commits left pending.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppState {
    records: BTreeMap<Name, BTreeMap<OpaqueId, BTreeMap<Name, Value>>>,
    lanes: BTreeMap<Lane, Vec<QueuedRow>>,
    timers: BTreeMap<(Actor, Name), TimerRow>,
    /// In their order, since nothing orders one against another.
    answers: Vec<AnswerRow>,
    /// The rule a generated check refused the last move for.
    broke: Option<u64>,
}

impl AppState {
    /// One record's fields, its stamps among them, if it is there.
    pub fn record(&self, record: &Name, id: &OpaqueId) -> Option<&BTreeMap<Name, Value>> {
        self.records.get(record)?.get(id)
    }

    /// The rows waiting on each lane, oldest first.
    pub fn lanes(&self) -> &BTreeMap<Lane, Vec<QueuedRow>> {
        &self.lanes
    }

    /// Each timer's one live arming.
    pub fn timers(&self) -> impl Iterator<Item = &TimerRow> {
        self.timers.values()
    }

    fn renamed(&self, renaming: &Renaming) -> Self {
        let renamed_actor = |actor: &Actor| Actor {
            record: actor.record.clone(),
            id: renamed_id(&actor.id, renaming),
        };
        let records = self.records.iter().map(|(record, rows)| {
            let rows = rows
                .iter()
                .map(|(id, fields)| (renamed_id(id, renaming), renamed_input(fields, renaming)));
            (record.clone(), rows.collect())
        });
        let lanes = self.lanes.iter().map(|(lane, rows)| {
            let lane = Lane {
                from: renamed_actor(&lane.from),
                to: renamed_actor(&lane.to),
            };
            (lane, rows.iter().map(|row| renamed_queued(row, renaming)).collect())
        });
        let timers = self
            .timers
            .iter()
            .map(|((actor, timer), row)| ((renamed_actor(actor), timer.clone()), renamed_timer(row, renaming)));
        let mut answers: Vec<AnswerRow> = self.answers.iter().map(|row| renamed_answer(row, renaming)).collect();
        answers.sort();
        Self {
            records: records.collect(),
            lanes: lanes.collect(),
            timers: timers.collect(),
            answers,
            broke: self.broke,
        }
    }
}

fn renamed_queued(row: &QueuedRow, renaming: &Renaming) -> QueuedRow {
    QueuedRow {
        record: renamed_id(&row.record, renaming),
        input: renamed_input(&row.input, renaming),
        sender: renamed_id(&row.sender, renaming),
        ..row.clone()
    }
}

fn renamed_timer(row: &TimerRow, renaming: &Renaming) -> TimerRow {
    TimerRow {
        record: renamed_id(&row.record, renaming),
        input: renamed_input(&row.input, renaming),
        ..row.clone()
    }
}

fn renamed_answer(row: &AnswerRow, renaming: &Renaming) -> AnswerRow {
    AnswerRow {
        record: renamed_id(&row.record, renaming),
        ..row.clone()
    }
}

/// By its full canonical bytes, as the search tells states apart.
impl Hash for AppState {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        let mut bytes = Vec::new();
        put_state(self, &mut bytes);
        bytes.hash(hasher);
    }
}

// ---- a move ----

/// One move, an app's or a follow-on's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppMove {
    /// What a caller may try: one action on one record, with one assignment of its inputs.
    Request {
        action: Name,
        record: OpaqueId,
        input: BTreeMap<Name, Value>,
    },
    /// The oldest row of this lane like this one.
    Deliver { lane: Lane, row: QueuedRow },
    /// This arming of a timer.
    Fire { actor: Actor, row: TimerRow },
    /// One outcome of a call: a path it names with one assignment of that action's inputs, or none.
    Answer {
        row: AnswerRow,
        path: Option<Name>,
        input: BTreeMap<Name, Value>,
    },
}

/// By what it prints, for what must tell moves apart outside the search.
impl Hash for AppMove {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        format!("{self:?}").hash(hasher);
    }
}

// ---- reading an app ----

/// The literals that guards and rules compare something with, by kind.
#[derive(Default)]
struct Compared {
    numbers: Vec<Pick>,
    milliseconds: Vec<Pick>,
    times: Vec<Pick>,
    texts: Vec<Pick>,
}

impl Compared {
    fn note(&mut self, value: &Value) {
        let list = match value {
            Value::Int(_) => &mut self.numbers,
            Value::Milliseconds(_) => &mut self.milliseconds,
            Value::Time(_) => &mut self.times,
            Value::Text(_) => &mut self.texts,
            Value::Bool(_)
            | Value::Blob(_)
            | Value::Record(_)
            | Value::List(_)
            | Value::Set(_)
            | Value::Map(_)
            | Value::Sum { .. }
            | Value::Id { .. }
            | Value::ForeignId { .. }
            | Value::User(_)
            | Value::Principal(_) => return,
        };
        list.push(Pick::Value(value.clone()));
    }

    fn read(&mut self, expr: &Expr) {
        for value in compared_literals(expr) {
            self.note(value);
        }
        // Every move here runs at one moment, so what reads `now` compares with that constant.
        if reads_commit_time(expr) {
            self.note(&Value::Time(search_time()));
        }
    }

    fn of(app: &App) -> Self {
        let mut compared = Self::default();
        for require in app.actions.iter().flat_map(|action| &action.guard) {
            compared.read(&require.condition);
        }
        for rule in &app.rules {
            for expr in rule_exprs(rule) {
                compared.read(expr);
            }
        }
        for list in [
            &mut compared.numbers,
            &mut compared.milliseconds,
            &mut compared.times,
            &mut compared.texts,
        ] {
            list.sort();
            list.dedup();
        }
        compared
    }
}

/// What a rule reads.
fn rule_exprs(rule: &Rule) -> Vec<&Expr> {
    match &rule.form {
        RuleForm::SingleRecord { holds, .. } | RuleForm::CrossRecord { holds } | RuleForm::Step { holds, .. } => {
            vec![holds]
        }
        RuleForm::Liveness { when, leads_to } => vec![when, leads_to],
        // It says who may do what in the policy's own terms, and reads no record.
        RuleForm::Policy { .. } => Vec::new(),
    }
}

fn type_index(app: &App, record: &Name) -> Option<usize> {
    app.records.iter().position(|declared| declared.name == *record)
}

/// The types a rule names and those it compares: a type one of its expressions goes through twice, or one it goes
/// through while it reads one record of that type.
fn rule_facts(app: &App, rule: &Rule) -> RuleFacts {
    let kind = match &rule.form {
        RuleForm::SingleRecord { .. }
        | RuleForm::CrossRecord { .. }
        | RuleForm::Step { .. }
        | RuleForm::Policy { .. } => RuleKind::Safety,
        RuleForm::Liveness { .. } => RuleKind::Liveness,
    };
    let mut named = Vec::new();
    let mut about_one = None;
    match &rule.form {
        RuleForm::SingleRecord { record, .. } => {
            named.push(record.clone());
            about_one = Some(record.clone());
        }
        RuleForm::Step { record, .. } => named.push(record.clone()),
        RuleForm::CrossRecord { .. } | RuleForm::Liveness { .. } | RuleForm::Policy { .. } => {}
    }
    let mut compared = Vec::new();
    for expr in rule_exprs(rule) {
        named.extend(Reads::of(expr).record_types().cloned());
        let mut gone_through: Vec<&Name> = about_one.iter().collect();
        for record in tables_gone_through(expr) {
            if gone_through.contains(&record) {
                compared.push(record.clone());
            }
            gone_through.push(record);
        }
    }
    let places = |records: &[Name]| {
        let mut places: Vec<usize> = records.iter().filter_map(|record| type_index(app, record)).collect();
        places.sort_unstable();
        places.dedup();
        places
    };
    RuleFacts {
        name: rule.name.as_str().to_string(),
        kind,
        mentions: places(&named),
        compares: places(&compared),
    }
}

/// Which types reach which by what they send, and a child with the parent whose group holds it: a child comes
/// only of its parent's moves, so a rule on it needs the parent.
fn messages_of(app: &App) -> Vec<(usize, usize)> {
    let mut messages = Vec::new();
    let receiver = |name: &Name| app.action(name).and_then(|action| type_index(app, &action.record));
    for action in &app.actions {
        let Some(from) = type_index(app, &action.record) else {
            continue;
        };
        let sent_to = actions_it_sends_to(action).into_iter().filter_map(&receiver);
        messages.extend(sent_to.map(|to| (from, to)));
    }
    for (child, record) in app.records.iter().enumerate() {
        let parent = record.parent.as_ref().and_then(|parent| type_index(app, parent));
        messages.extend(parent.map(|parent| (child, parent)));
    }
    messages.sort_unstable();
    messages.dedup();
    messages
}

/// One value of a type, for an input the search does not try more of.
fn some_value(ty: &Type, principal: &Principal, depth: DepthLeft) -> Result<Option<Value>, LimitReached> {
    let below = depth.deeper()?;
    Ok(Some(match ty {
        Type::Bool => Value::Bool(false),
        Type::Int => Value::Int(Int::from_i128(0)),
        Type::Milliseconds => Value::Milliseconds(Int::from_i128(0)),
        Type::Text => Value::Text(FRESH_TEXT.to_string().into()),
        Type::Time => Value::Time(search_time()),
        Type::Blob => Value::Blob(Blob {
            hash: Vec::new(),
            size: Bytes(0),
        }),
        Type::Record(fields) => {
            let mut values = BTreeMap::new();
            for (name, field) in fields {
                let Some(value) = some_value(field, principal, below.child())? else {
                    return Ok(None);
                };
                values.insert(name.clone(), value);
            }
            Value::Record(values.into())
        }
        Type::List(_) => Value::List(Vec::new()),
        Type::Set(_) => Value::Set(std::collections::BTreeSet::new().into()),
        Type::Map(..) => Value::Map(BTreeMap::new().into()),
        Type::Sum(variants) => {
            let Some((variant, payload)) = variants.iter().next() else {
                return Ok(None);
            };
            return variant_value(variant, payload.as_ref(), principal, below.child());
        }
        Type::Id(record) => Value::Id {
            record: record.clone(),
            id: slot_id(0),
        },
        Type::ForeignId(alias) => Value::ForeignId {
            alias: alias.clone(),
            id: OpaqueId::new(FRESH_TEXT.to_string()),
        },
        Type::User => Value::User(OpaqueId::new(FRESH_TEXT.to_string())),
        Type::Principal => Value::Principal(principal.clone()),
    }))
}

fn variant_value(
    variant: &Name,
    payload: Option<&Type>,
    principal: &Principal,
    depth: DepthLeft,
) -> Result<Option<Value>, LimitReached> {
    let below = depth.deeper()?;
    let payload = match payload {
        Some(payload) => {
            let Some(value) = some_value(payload, principal, below.child())? else {
                return Ok(None);
            };
            Some(Box::new(value))
        }
        None => None,
    };
    Ok(Some(Value::Sum {
        variant: variant.clone(),
        payload,
    }))
}

/// Does this action send this key's value to a first move, so that a fresh id is one to try?
fn names_a_first_move(app: &App, action: &Action, key: &Name) -> bool {
    let is_first_move = |target: &&Name| {
        app.action(target)
            .is_some_and(|target| matches!(target.sources, Sources::Absent | Sources::Opening(_)))
    };
    actions_it_sends_to_input(action, key).iter().any(is_first_move)
}

/// What one input key of an action tries (S-VERIFY-04): a whole number, a count of milliseconds or a time, the
/// constants that guards and rules compare it with, each plus and minus one, and one fresh value; a boolean, a sum and
/// a text, each picked whole from a small set; an id, each id of the instance; and anything else, one value.
fn kind_of_key(
    app: &App,
    compared: &Compared,
    action: &Action,
    key: &Name,
    ty: &Type,
    principal: &Principal,
) -> InputKind<Pick> {
    let one_of = |ty: &Type| {
        let value = some_value(ty, principal, DepthLeft::of(RECURSION));
        value.ok().flatten().map(Pick::Value).into_iter().collect::<Vec<Pick>>()
    };
    match ty {
        Type::Int => InputKind::Unbounded {
            constants: compared.numbers.clone(),
        },
        Type::Milliseconds if compared.milliseconds.is_empty() => InputKind::Unbounded { constants: one_of(ty) },
        Type::Milliseconds => InputKind::Unbounded {
            constants: compared.milliseconds.clone(),
        },
        // With nothing to compare it with, one value is the one fresh value.
        Type::Time if compared.times.is_empty() => InputKind::Wide { small_set: one_of(ty) },
        Type::Time => InputKind::Unbounded {
            constants: compared.times.clone(),
        },
        Type::Bool => InputKind::Wide {
            small_set: vec![Pick::Value(Value::Bool(false)), Pick::Value(Value::Bool(true))],
        },
        Type::Text => {
            let mut small_set = compared.texts.clone();
            small_set.extend(one_of(ty));
            small_set.sort();
            small_set.dedup();
            InputKind::Wide { small_set }
        }
        Type::Sum(variants) => {
            let picked = variants.iter().filter_map(|(variant, payload)| {
                let value = variant_value(variant, payload.as_ref(), principal, DepthLeft::of(RECURSION));
                value.ok().flatten().map(Pick::Value)
            });
            InputKind::Wide {
                small_set: picked.collect(),
            }
        }
        Type::Id(record) => match type_index(app, record) {
            Some(record_type) => InputKind::Id {
                record_type,
                first_move: names_a_first_move(app, action, key),
            },
            None => InputKind::Wide { small_set: Vec::new() },
        },
        Type::Blob
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => InputKind::Wide { small_set: one_of(ty) },
    }
}

fn caller_keys(input: &InputSchema) -> impl Iterator<Item = (&Name, &Type)> {
    let from_caller = input
        .keys
        .iter()
        .filter(|key| matches!(key.source, InputSource::Caller));
    from_caller.map(|key| (&key.name, &key.ty))
}

/// The search's reading of the app, worked out once.
fn facts_of(app: &App, principal: &Principal) -> AppFacts<Pick> {
    let compared = Compared::of(app);
    let mut inputs = Vec::new();
    let mut action_inputs = Vec::new();
    let mut branches = Vec::new();
    for (index, action) in app.actions.iter().enumerate() {
        for (key, ty) in caller_keys(&action.input) {
            action_inputs.push((index, inputs.len()));
            inputs.push(InputFacts {
                // Words for a report's reader: no code reads this back, so it is no identifier.
                name: format!("{} of {}", key.as_str(), action.name.as_str()),
                kind: kind_of_key(app, &compared, action, key, ty, principal),
            });
        }
        branches.push(action.name.as_str().to_string());
        branches.push(format!("{}_refused", action.name.as_str()));
    }
    // Inputs of no action, so they multiply nothing, and they print as bounds with the rest.
    let one = |name: &str, value: Value| InputFacts {
        name: name.to_string(),
        kind: InputKind::Wide {
            small_set: vec![Pick::Value(value)],
        },
    };
    inputs.push(one("every commit's time", Value::Time(search_time())));
    inputs.push(one("every move's principal", Value::Principal(principal.clone())));
    AppFacts {
        record_types: app
            .records
            .iter()
            .map(|record| record.name.as_str().to_string())
            .collect(),
        messages: messages_of(app),
        actions: app
            .actions
            .iter()
            .map(|action| action.name.as_str().to_string())
            .collect(),
        action_inputs,
        branches,
        inputs,
        rules: app.rules.iter().map(|rule| rule_facts(app, rule)).collect(),
    }
}

/// The commit's time of every move a search tries: one moment, printed as a bound.
fn search_time() -> Time {
    Time(Int::from_i128(0))
}

// ---- the app ----

/// An app's transition table, as the search and the reference checkers drive it.
pub struct AppOnTheStep {
    table: TransitionTable,
    facts: AppFacts<Pick>,
    principal: Principal,
    now: Time,
}

/// What one try of the one step came to.
enum Ran {
    Applied(Moved),
    Refused,
    /// A generated rule check refused it, for this rule, by its place among the app's.
    BrokeRule(u64),
}

/// What a move came from, so that what it leaves behind can be told from what it delivered.
#[derive(Clone, Copy)]
enum Delivered<'a> {
    Nothing,
    Queued(&'a QueuedRow),
    Fire(&'a TimerRow),
}

impl AppOnTheStep {
    pub fn new(app: App) -> Self {
        let principal = Principal::verified(CallerKind::Person, OpaqueId::new(SEARCH_PRINCIPAL.to_string()), None);
        let facts = facts_of(&app, &principal);
        Self {
            table: TransitionTable::new(app),
            facts,
            principal,
            now: search_time(),
        }
    }

    fn app(&self) -> &App {
        self.table.app()
    }

    fn actor_of(&self, record: &Name, id: &OpaqueId) -> Actor {
        Actor {
            record: self.app().group_root(record).clone(),
            id: group_id(id),
        }
    }

    /// The type an action runs on. An action the app does not declare runs on no type, and the step refuses it.
    fn record_of(&self, action: &Name) -> Option<&Name> {
        Some(&self.app().action(action)?.record)
    }

    fn server_values(&self) -> ServerValues {
        ServerValues {
            principal: self.principal.clone(),
            commit_time: self.now.clone(),
            stored_bytes: None,
        }
    }

    /// One actor's records, as the store would give them to its move.
    fn records_of(&self, state: &AppState, actor: &Actor) -> ActorRecords {
        let mut records = ActorRecords::new();
        for (record, rows) in &state.records {
            if !self.app().same_group(record, &actor.record) {
                continue;
            }
            for (id, fields) in rows {
                if group_id(id) == actor.id {
                    records = records.with_stored(record, id, fields.clone());
                }
            }
        }
        records
    }

    /// The one step, on the records of the move's actor.
    fn run(
        &self,
        state: &AppState,
        action: &Name,
        record: &OpaqueId,
        input: &BTreeMap<Name, Value>,
        cause: Cause,
    ) -> Ran {
        let Some(declared) = self.app().action(action) else {
            return Ran::Refused;
        };
        let request: Vec<(String, Value)> = input
            .iter()
            .map(|(key, value)| (key.as_str().to_string(), value.clone()))
            .collect();
        let Ok(input) = declared.input.check_request(&request, &self.server_values()) else {
            return Ran::Refused;
        };
        let actor = self.actor_of(&declared.record, record);
        let one = Move {
            action: action.clone(),
            record: record.clone(),
            input,
            now: self.now.clone(),
            principal: self.principal.clone(),
            cause,
        };
        match step(&self.table, &self.records_of(state, &actor), &one) {
            StepOutcome::Applied(moved) => Ran::Applied(moved),
            StepOutcome::Refused(refused) => match refused.refusal {
                Refusal::RuleBroken { rule, .. } | Refusal::RuleUnreadable { rule, .. } => {
                    let place = self.app().rules.iter().position(|declared| declared.name == rule);
                    Ran::BrokeRule(place.map_or(u64::MAX, place_number))
                }
                Refusal::UndeclaredAction
                | Refusal::RecordExists
                | Refusal::NoSuchRecord
                | Refusal::WrongStatus
                | Refusal::Guard { .. }
                | Refusal::NoSuchChild { .. }
                | Refusal::ChildExists { .. }
                | Refusal::EffectCannotApply { .. }
                | Refusal::CouldNotRun(_) => Ran::Refused,
            },
        }
    }

    /// What a move leaves: its records, and each follow-on as a row of its own.
    fn apply(&self, state: &mut AppState, moved: &Moved, action: &Name, record: &OpaqueId, delivered: Delivered<'_>) {
        state.broke = None;
        for (of_type, id) in moved.written() {
            let Value::Id { id, .. } = id else {
                continue;
            };
            if let Some(fields) = moved.next_records().record(of_type, id) {
                let rows = state.records.entry(of_type.clone()).or_default();
                rows.insert(id.clone(), fields.clone());
            }
        }
        let Some(of_type) = self.record_of(action) else {
            return;
        };
        let actor = self.actor_of(of_type, record);
        for follow_on in moved.follow_ons() {
            self.add_row(state, follow_on, action, record, &actor, delivered);
        }
    }

    fn add_row(
        &self,
        state: &mut AppState,
        follow_on: &Planned<Value>,
        action: &Name,
        record: &OpaqueId,
        actor: &Actor,
        delivered: Delivered<'_>,
    ) {
        match follow_on {
            Planned::Intent {
                action: target,
                on,
                input,
            } => {
                let on_id = match on {
                    Some((_, Value::Id { id, .. })) => id.clone(),
                    Some(_) | None => record.clone(),
                };
                let row = QueuedRow {
                    action: target.clone(),
                    record: on_id,
                    input: input.clone(),
                    cause: Cause::IntentDelivery,
                    sender: record.clone(),
                    on_applied: None,
                    on_refused: None,
                    arming: false,
                };
                let lane = Lane {
                    from: actor.clone(),
                    to: actor.clone(),
                };
                push_queued(state, lane, row, delivered);
            }
            Planned::Message {
                action: target,
                to,
                input,
                paths,
            } => {
                // What is no id reaches no record, and the receiver refuses it.
                let to_id = if let Value::Id { id, .. } = to {
                    id.clone()
                } else {
                    OpaqueId::new(format!("{to:?}"))
                };
                let receiver = self.record_of(target).unwrap_or(&actor.record);
                let lane = Lane {
                    from: actor.clone(),
                    to: self.actor_of(receiver, &to_id),
                };
                let row = QueuedRow {
                    action: target.clone(),
                    record: to_id,
                    input: input.clone(),
                    cause: Cause::Message,
                    sender: record.clone(),
                    on_applied: paths.applied.clone(),
                    on_refused: paths.refused.clone(),
                    arming: false,
                };
                push_queued(state, lane, row, delivered);
            }
            Planned::ArmTimer { timer, input, .. } => {
                let mut row = TimerRow {
                    timer: timer.clone(),
                    record: record.clone(),
                    input: input.clone(),
                    arming: false,
                };
                if let Delivered::Fire(fired) = delivered {
                    row.arming = fired.same_timer(&row) && !fired.arming;
                }
                state.timers.insert((actor.clone(), timer.clone()), row);
            }
            Planned::CancelTimer { timer } => {
                state.timers.remove(&(actor.clone(), timer.clone()));
            }
            Planned::OutsideCall { paths, .. } => {
                state
                    .answers
                    .push(answer_row(action, record, Cause::EffectAnswer, paths));
                state.answers.sort();
            }
            Planned::ModuleCall { paths, .. } => {
                state
                    .answers
                    .push(answer_row(action, record, Cause::ModuleAnswer, paths));
                state.answers.sort();
            }
            Planned::ToOtherApp { paths, .. } | Planned::Grant { paths, .. } => {
                state.answers.push(answer_row(action, record, Cause::Message, paths));
                state.answers.sort();
            }
            // The kernel makes this beside what a step leaves, and no step this walks plans one.
            Planned::GiveUp { .. } => {}
        }
    }

    /// The outcome of a delivered row: the state with its row gone, and whatever the row's move leaves.
    fn delivered(&self, mut next: AppState, lane: &Lane, row: &QueuedRow, taken: &mut Taken) -> AppState {
        next.broke = None;
        match self.run(&next, &row.action, &row.record, &row.input, row.cause) {
            Ran::Applied(moved) => {
                self.mark(taken, &row.action, true);
                self.apply(&mut next, &moved, &row.action, &row.record, Delivered::Queued(row));
                self.go_back(&mut next, lane, row, row.on_applied.as_ref());
            }
            Ran::Refused => {
                self.mark(taken, &row.action, false);
                taken.refuse_action();
                // A send with no path for a refusal claims there will be none (S-WORK-12).
                if row.on_refused.is_none() {
                    taken.refuse_send();
                }
                self.go_back(&mut next, lane, row, row.on_refused.as_ref());
            }
            Ran::BrokeRule(rule) => {
                self.mark(taken, &row.action, false);
                next.broke = Some(rule);
            }
        }
        next
    }

    /// An outcome's own move, on the sender's record and behind whatever else the receiver sent it.
    fn go_back(&self, next: &mut AppState, lane: &Lane, row: &QueuedRow, path: Option<&Name>) {
        let Some(path) = path else {
            return;
        };
        let back = QueuedRow {
            action: path.clone(),
            record: row.sender.clone(),
            input: BTreeMap::new(),
            cause: Cause::Message,
            sender: row.record.clone(),
            on_applied: None,
            on_refused: None,
            arming: false,
        };
        let lane = Lane {
            from: lane.to.clone(),
            to: lane.from.clone(),
        };
        push_queued(next, lane, back, Delivered::Nothing);
    }

    fn mark(&self, taken: &mut Taken, action: &Name, applied: bool) {
        if let Some(place) = self.app().actions.iter().position(|declared| declared.name == *action) {
            let branch = place.saturating_mul(2).saturating_add(usize::from(!applied));
            taken.mark(branch);
        }
    }

    fn action_place(&self, action: &Name) -> usize {
        let place = self.app().actions.iter().position(|declared| declared.name == *action);
        place.unwrap_or(usize::MAX)
    }

    /// An action's assignments of the inputs an instance gives it.
    fn assignments(&self, instance: &Instance<Pick>, action: &Action, place: usize) -> Vec<BTreeMap<Name, Value>> {
        let mut assignments = vec![BTreeMap::new()];
        let inputs = self.facts.action_inputs.iter().filter(|(of, _)| *of == place);
        for ((key, ty), (_, input)) in caller_keys(&action.input).zip(inputs) {
            let values: Vec<Value> = instance
                .values_of(*input)
                .iter()
                .filter_map(|pick| pick.value(ty))
                .collect();
            assignments = extended(&assignments, key, &values);
        }
        assignments
    }

    /// What an answer may carry on its path: the values this instance gives that action's inputs, as a request's
    /// are, so that what the report prints is what runs (S-VERIFY-04). An input with no value to try still has its
    /// outcome come, and the path refuses it.
    fn answer_inputs(&self, instance: &Instance<Pick>, path: &Name) -> Vec<BTreeMap<Name, Value>> {
        let Some(action) = self.app().action(path) else {
            return vec![BTreeMap::new()];
        };
        let assignments = self.assignments(instance, action, self.action_place(path));
        if assignments.is_empty() {
            return vec![BTreeMap::new()];
        }
        assignments
    }
}

/// These assignments with this key at each of these values.
fn extended(assignments: &[BTreeMap<Name, Value>], key: &Name, values: &[Value]) -> Vec<BTreeMap<Name, Value>> {
    let mut longer = Vec::new();
    for assignment in assignments {
        for value in values {
            let mut next = assignment.clone();
            next.insert(key.clone(), value.clone());
            longer.push(next);
        }
    }
    longer
}

fn place_number(place: usize) -> u64 {
    u64::try_from(place).unwrap_or(u64::MAX)
}

fn answer_row(action: &Name, record: &OpaqueId, cause: Cause, paths: &OutcomePaths) -> AnswerRow {
    let mut named: Vec<Name> = paths.named().cloned().collect();
    let may_end_here = [&paths.applied, &paths.failed, &paths.unknown, &paths.refused]
        .iter()
        .any(|path| path.is_none());
    named.sort();
    named.dedup();
    AnswerRow {
        maker: action.clone(),
        record: record.clone(),
        cause,
        paths: named,
        may_end_here,
    }
}

impl TimerRow {
    fn same_timer(&self, other: &TimerRow) -> bool {
        self.timer == other.timer && self.record == other.record && self.input == other.input
    }
}

/// Behind the rest of its lane. A row just like the one being delivered is the next of the two armings.
fn push_queued(state: &mut AppState, lane: Lane, mut row: QueuedRow, delivered: Delivered<'_>) {
    if let Delivered::Queued(from) = delivered {
        let is_next = QueuedRow {
            arming: row.arming,
            ..from.clone()
        } == row;
        row.arming = is_next && !from.arming;
    }
    state.lanes.entry(lane).or_default().push(row);
}

impl ExploreStep for AppOnTheStep {
    type State = AppState;
    type Move = AppMove;
    type Value = Pick;

    fn facts(&self) -> AppFacts<Pick> {
        self.facts.clone()
    }

    fn start(&self, _: &Instance<Pick>) -> Vec<AppState> {
        vec![AppState::default()]
    }

    fn app_moves(&self, instance: &Instance<Pick>, state: &AppState, moves: &mut Vec<AppMove>) {
        for (place, action) in self.app().actions.iter().enumerate() {
            let Some(record_type) = type_index(self.app(), &action.record) else {
                continue;
            };
            let slots = instance.slots_of(record_type);
            if slots.is_empty() {
                continue;
            }
            let mut records: Vec<OpaqueId> = slots.map(slot_id).collect();
            // A child's id is made of its parent's, so its records are those its parent's moves made.
            let stored = state.records.get(&action.record).into_iter().flat_map(BTreeMap::keys);
            let made: Vec<OpaqueId> = stored.filter(|id| !records.contains(id)).cloned().collect();
            records.extend(made);
            let assignments = self.assignments(instance, action, place);
            for record in &records {
                for input in &assignments {
                    moves.push(AppMove::Request {
                        action: action.name.clone(),
                        record: record.clone(),
                        input: input.clone(),
                    });
                }
            }
        }
    }

    fn pending(&self, instance: &Instance<Pick>, state: &AppState, rows: &mut Vec<PendingRow<AppMove>>) {
        let row_of = |follow_on, position, delivers| PendingRow {
            follow_on,
            position,
            held: false,
            journal_only: None,
            delivers,
        };
        for (lane_number, (lane, queued)) in state.lanes.iter().enumerate() {
            let lane_number = place_number(lane_number);
            let follow_on = FollowOn::Queued {
                from: lane_number,
                to: lane_number,
            };
            for (position, row) in queued.iter().enumerate() {
                let delivers = AppMove::Deliver {
                    lane: lane.clone(),
                    row: row.clone(),
                };
                rows.push(row_of(follow_on, place_number(position), delivers));
            }
        }
        for ((actor, _), row) in &state.timers {
            let delivers = AppMove::Fire {
                actor: actor.clone(),
                row: row.clone(),
            };
            rows.push(row_of(FollowOn::Timer, 0, delivers));
        }
        for row in &state.answers {
            for path in &row.paths {
                for input in self.answer_inputs(instance, path) {
                    let delivers = AppMove::Answer {
                        row: row.clone(),
                        path: Some(path.clone()),
                        input,
                    };
                    rows.push(row_of(FollowOn::Answer, 0, delivers));
                }
            }
            if row.may_end_here {
                let delivers = AppMove::Answer {
                    row: row.clone(),
                    path: None,
                    input: BTreeMap::new(),
                };
                rows.push(row_of(FollowOn::Answer, 0, delivers));
            }
        }
    }

    fn action_runs_in(&self, action: usize, instance: &Instance<Pick>) -> bool {
        let record = self.app().actions.get(action).map(|action| &action.record);
        let record_type = record.and_then(|record| type_index(self.app(), record));
        record_type.is_some_and(|record_type| !instance.slots_of(record_type).is_empty())
    }

    fn step(&self, state: &AppState, one_move: &AppMove, taken: &mut Taken) -> Option<AppState> {
        // Most moves a search tries are refused, and those need no copy of the state to be.
        let ran = match one_move {
            AppMove::Request { action, record, input } => Some(self.run(state, action, record, input, Cause::Request)),
            AppMove::Deliver { .. } | AppMove::Fire { .. } | AppMove::Answer { .. } => None,
        };
        if let (Some(Ran::Refused), AppMove::Request { action, .. }) = (&ran, one_move) {
            self.mark(taken, action, false);
            return None;
        }
        let mut next = state.clone();
        next.broke = None;
        match one_move {
            AppMove::Request { action, record, .. } => match ran {
                Some(Ran::Applied(moved)) => {
                    self.mark(taken, action, true);
                    self.apply(&mut next, &moved, action, record, Delivered::Nothing);
                }
                Some(Ran::BrokeRule(rule)) => {
                    self.mark(taken, action, false);
                    next.broke = Some(rule);
                }
                Some(Ran::Refused) | None => return None,
            },
            AppMove::Deliver { lane, row } => {
                let rows = next.lanes.get_mut(lane)?;
                let oldest = rows.iter().position(|pending| pending == row)?;
                rows.remove(oldest);
                if rows.is_empty() {
                    next.lanes.remove(lane);
                }
                return Some(self.delivered(next, lane, row, taken));
            }
            AppMove::Fire { actor, row } => {
                let key = (actor.clone(), row.timer.clone());
                if next.timers.remove(&key).as_ref() != Some(row) {
                    return None;
                }
                let fires = self.app().timer(&row.timer)?.fires.clone();
                match self.run(&next, &fires, &row.record, &row.input, Cause::TimerFire) {
                    Ran::Applied(moved) => {
                        self.mark(taken, &fires, true);
                        self.apply(&mut next, &moved, &fires, &row.record, Delivered::Fire(row));
                    }
                    Ran::Refused => {
                        self.mark(taken, &fires, false);
                        taken.refuse_action();
                    }
                    Ran::BrokeRule(rule) => {
                        self.mark(taken, &fires, false);
                        next.broke = Some(rule);
                    }
                }
            }
            AppMove::Answer { row, path, input } => {
                let waiting = next.answers.iter().position(|pending| pending == row)?;
                next.answers.remove(waiting);
                let Some(path) = path else {
                    return Some(next);
                };
                match self.run(&next, path, &row.record, input, row.cause) {
                    Ran::Applied(moved) => {
                        self.mark(taken, path, true);
                        self.apply(&mut next, &moved, path, &row.record, Delivered::Nothing);
                    }
                    Ran::Refused => {
                        self.mark(taken, path, false);
                        taken.refuse_action();
                    }
                    Ran::BrokeRule(rule) => {
                        self.mark(taken, path, false);
                        next.broke = Some(rule);
                    }
                }
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &AppMove) -> usize {
        match one_move {
            AppMove::Request { action, .. }
            | AppMove::Deliver {
                row: QueuedRow { action, .. },
                ..
            } => self.action_place(action),
            AppMove::Fire { row, .. } => {
                let fires = self
                    .app()
                    .timer(&row.timer)
                    .map(|timer| self.action_place(&timer.fires));
                fires.unwrap_or(usize::MAX)
            }
            AppMove::Answer { row, path, .. } => self.action_place(path.as_ref().unwrap_or(&row.maker)),
        }
    }

    fn rule_at(&self, rule: usize, state: &AppState) -> RuleAt {
        if state.broke == Some(place_number(rule)) {
            return RuleAt::Broken;
        }
        let Some(declared) = self.app().rules.get(rule) else {
            return RuleAt::Holds;
        };
        let tables = self.tables_of(state);
        let reads = |expr: &Expr| self.reads_true(expr, &tables, None);
        let safe = |holds: bool| if holds { RuleAt::Holds } else { RuleAt::Broken };
        match &declared.form {
            RuleForm::SingleRecord { record, holds } => {
                let rows = state.records.get(record).into_iter().flatten();
                let mut all_hold = true;
                for (id, fields) in rows {
                    let this = Value::Record(fields.clone().into());
                    let id = Value::Id {
                        record: record.clone(),
                        id: id.clone(),
                    };
                    all_hold = all_hold && self.reads_true(holds, &tables, Some((&this, &id)));
                }
                safe(all_hold)
            }
            RuleForm::CrossRecord { holds } => safe(reads(holds)),
            // It speaks of one move, so all that a state can say is whether its check refused the last one.
            RuleForm::Step { .. } => RuleAt::Holds,
            // It reads no record, so no state of them can change whether it holds.
            RuleForm::Policy { .. } => RuleAt::Holds,
            RuleForm::Liveness { when, leads_to } => {
                if reads(leads_to) {
                    RuleAt::Answered
                } else if reads(when) {
                    RuleAt::Waiting
                } else {
                    RuleAt::Holds
                }
            }
        }
    }

    fn encode(&self, state: &AppState, renaming: &Renaming, bytes: &mut Vec<u8>) {
        put_state(&state.renamed(renaming), bytes);
    }

    fn decode(&self, bytes: &[u8]) -> Option<AppState> {
        let mut reader = Reader { bytes };
        let state = read_state(&mut reader)?;
        reader.bytes.is_empty().then_some(state)
    }

    fn rename_move(&self, one_move: &AppMove, renaming: &Renaming) -> AppMove {
        match one_move {
            AppMove::Request { action, record, input } => AppMove::Request {
                action: action.clone(),
                record: renamed_id(record, renaming),
                input: renamed_input(input, renaming),
            },
            AppMove::Deliver { lane, row } => AppMove::Deliver {
                lane: Lane {
                    from: Actor {
                        record: lane.from.record.clone(),
                        id: renamed_id(&lane.from.id, renaming),
                    },
                    to: Actor {
                        record: lane.to.record.clone(),
                        id: renamed_id(&lane.to.id, renaming),
                    },
                },
                row: renamed_queued(row, renaming),
            },
            AppMove::Fire { actor, row } => AppMove::Fire {
                actor: Actor {
                    record: actor.record.clone(),
                    id: renamed_id(&actor.id, renaming),
                },
                row: renamed_timer(row, renaming),
            },
            AppMove::Answer { row, path, input } => AppMove::Answer {
                row: renamed_answer(row, renaming),
                path: path.clone(),
                input: renamed_input(input, renaming),
            },
        }
    }
}

impl AppOnTheStep {
    /// Every actor's records as one set of tables, for what reads across them, with a table for each type.
    fn tables_of(&self, state: &AppState) -> Tables<Value> {
        let mut tables = Tables::new();
        for declared in &self.app().records {
            let mut rows = BTreeMap::new();
            for (id, fields) in state.records.get(&declared.name).into_iter().flatten() {
                let id = Value::Id {
                    record: declared.name.clone(),
                    id: id.clone(),
                };
                rows.insert(id, Value::Record(fields.clone().into()));
            }
            tables.insert(declared.name.clone(), Value::Map(rows.into()));
        }
        tables
    }

    /// A rule's expression on these tables. What can't be read is not true.
    fn reads_true(&self, expr: &Expr, tables: &Tables<Value>, this: Option<(&Value, &Value)>) -> bool {
        rule_reads_true(&self.table, expr, tables, this, &self.now, &self.principal)
    }
}

// ---- a state's bytes ----

fn put_count(count: usize, out: &mut Vec<u8>) {
    out.extend(place_number(count).to_be_bytes());
}

fn put_piece(piece: &[u8], out: &mut Vec<u8>) {
    put_count(piece.len(), out);
    out.extend_from_slice(piece);
}

fn put_name(name: &Name, out: &mut Vec<u8>) {
    put_piece(name.as_str().as_bytes(), out);
}

fn put_id(id: &OpaqueId, out: &mut Vec<u8>) {
    put_piece(id.as_str().as_bytes(), out);
}

fn put_optional_name(name: Option<&Name>, out: &mut Vec<u8>) {
    out.push(u8::from(name.is_some()));
    if let Some(name) = name {
        put_name(name, out);
    }
}

fn cause_tag(cause: Cause) -> u8 {
    match cause {
        Cause::Request => b'a',
        Cause::TimerFire => b'b',
        Cause::IntentDelivery => b'c',
        Cause::Message => b'd',
        Cause::ModuleAnswer => b'e',
        Cause::EffectAnswer => b'f',
    }
}

fn caller_tag(kind: CallerKind) -> u8 {
    match kind {
        CallerKind::Person => b'a',
        CallerKind::AgentForPerson => b'b',
        CallerKind::App => b'c',
        CallerKind::Platform => b'd',
        CallerKind::Anonymous => b'e',
    }
}

fn put_value(value: &Value, depth: DepthLeft, out: &mut Vec<u8>) {
    let Ok(below) = depth.deeper() else {
        // No value's tag, so that a value too deep to write can't pass for a state.
        out.push(b'!');
        return;
    };
    let tag_and_piece = |tag: u8, piece: &[u8], out: &mut Vec<u8>| {
        out.push(tag);
        put_piece(piece, out);
    };
    match value {
        Value::Bool(held) => tag_and_piece(b'a', &[u8::from(*held)], out),
        Value::Int(number) => tag_and_piece(b'b', &number.to_store_bytes(), out),
        Value::Text(text) => tag_and_piece(b'c', text.as_bytes(), out),
        Value::Time(Time(number)) => tag_and_piece(b'd', &number.to_store_bytes(), out),
        Value::Milliseconds(number) => tag_and_piece(b'e', &number.to_store_bytes(), out),
        Value::Blob(blob) => {
            tag_and_piece(b'f', &blob.hash, out);
            out.extend(blob.size.0.to_be_bytes());
        }
        Value::Record(fields) => {
            out.push(b'g');
            put_count(fields.len(), out);
            for (name, field) in fields {
                put_name(name, out);
                put_value(field, below.child(), out);
            }
        }
        Value::List(items) => {
            out.push(b'h');
            put_count(items.len(), out);
            for item in items {
                put_value(item, below.child(), out);
            }
        }
        Value::Set(items) => {
            out.push(b'i');
            put_count(items.len(), out);
            for item in items {
                put_value(item, below.child(), out);
            }
        }
        Value::Map(entries) => {
            out.push(b'j');
            put_count(entries.len(), out);
            for (key, item) in entries {
                put_value(key, below.child(), out);
                put_value(item, below.child(), out);
            }
        }
        Value::Sum { variant, payload } => {
            out.push(b'k');
            put_name(variant, out);
            out.push(u8::from(payload.is_some()));
            if let Some(payload) = payload {
                put_value(payload, below.child(), out);
            }
        }
        Value::Id { record, id } => {
            out.push(b'l');
            put_name(record, out);
            put_id(id, out);
        }
        Value::ForeignId { alias, id } => {
            out.push(b'm');
            put_name(alias, out);
            put_id(id, out);
        }
        Value::User(id) => tag_and_piece(b'n', id.as_str().as_bytes(), out),
        Value::Principal(principal) => {
            out.extend([b'o', caller_tag(principal.kind())]);
            put_id(principal.id(), out);
            out.push(u8::from(principal.acting_for().is_some()));
            if let Some(person) = principal.acting_for() {
                put_id(person, out);
            }
            out.push(u8::from(principal.agent_kind().is_some()));
            if let Some(kind) = principal.agent_kind() {
                put_name(kind, out);
            }
        }
    }
}

fn put_fields(fields: &BTreeMap<Name, Value>, out: &mut Vec<u8>) {
    put_count(fields.len(), out);
    for (name, field) in fields {
        put_name(name, out);
        put_value(field, DepthLeft::of(RECURSION), out);
    }
}

fn put_actor(actor: &Actor, out: &mut Vec<u8>) {
    put_name(&actor.record, out);
    put_id(&actor.id, out);
}

fn put_queued(row: &QueuedRow, out: &mut Vec<u8>) {
    put_name(&row.action, out);
    put_id(&row.record, out);
    put_fields(&row.input, out);
    out.push(cause_tag(row.cause));
    put_id(&row.sender, out);
    put_optional_name(row.on_applied.as_ref(), out);
    put_optional_name(row.on_refused.as_ref(), out);
    out.push(u8::from(row.arming));
}

fn put_answer(row: &AnswerRow, out: &mut Vec<u8>) {
    put_name(&row.maker, out);
    put_id(&row.record, out);
    out.push(cause_tag(row.cause));
    put_count(row.paths.len(), out);
    for path in &row.paths {
        put_name(path, out);
    }
    out.push(u8::from(row.may_end_here));
}

fn put_state(state: &AppState, out: &mut Vec<u8>) {
    put_count(state.records.len(), out);
    for (record, rows) in &state.records {
        put_name(record, out);
        put_count(rows.len(), out);
        for (id, fields) in rows {
            put_id(id, out);
            put_fields(fields, out);
        }
    }
    put_count(state.lanes.len(), out);
    for (lane, rows) in &state.lanes {
        put_actor(&lane.from, out);
        put_actor(&lane.to, out);
        put_count(rows.len(), out);
        for row in rows {
            put_queued(row, out);
        }
    }
    put_count(state.timers.len(), out);
    for ((actor, timer), row) in &state.timers {
        put_actor(actor, out);
        put_name(timer, out);
        put_id(&row.record, out);
        put_fields(&row.input, out);
        out.push(u8::from(row.arming));
    }
    put_count(state.answers.len(), out);
    for row in &state.answers {
        put_answer(row, out);
    }
    out.push(u8::from(state.broke.is_some()));
    if let Some(rule) = state.broke {
        out.extend(rule.to_be_bytes());
    }
}

/// Reads what `put_state` wrote. Anything else is no state.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        Some(*first)
    }

    fn flag(&mut self) -> Option<bool> {
        match self.byte()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn number(&mut self) -> Option<u64> {
        let (word, rest) = self.bytes.split_first_chunk::<{ size_of::<u64>() }>()?;
        self.bytes = rest;
        Some(u64::from_be_bytes(*word))
    }

    fn next_count(&mut self) -> Option<usize> {
        usize::try_from(self.number()?).ok()
    }

    fn piece(&mut self) -> Option<&'a [u8]> {
        let count = self.next_count()?;
        let (piece, rest) = self.bytes.split_at_checked(count)?;
        self.bytes = rest;
        Some(piece)
    }

    fn text(&mut self) -> Option<&'a str> {
        core::str::from_utf8(self.piece()?).ok()
    }

    fn name(&mut self) -> Option<Name> {
        Name::parse(self.text()?).ok()
    }

    fn id(&mut self) -> Option<OpaqueId> {
        Some(OpaqueId::new(self.text()?.to_string()))
    }

    fn optional_name(&mut self) -> Option<Option<Name>> {
        Some(if self.flag()? { Some(self.name()?) } else { None })
    }

    fn int(&mut self) -> Option<Int> {
        Int::from_store_bytes(self.piece()?).ok()
    }

    fn cause(&mut self) -> Option<Cause> {
        Some(match self.byte()? {
            b'a' => Cause::Request,
            b'b' => Cause::TimerFire,
            b'c' => Cause::IntentDelivery,
            b'd' => Cause::Message,
            b'e' => Cause::ModuleAnswer,
            b'f' => Cause::EffectAnswer,
            _ => return None,
        })
    }

    fn caller(&mut self) -> Option<CallerKind> {
        Some(match self.byte()? {
            b'a' => CallerKind::Person,
            b'b' => CallerKind::AgentForPerson,
            b'c' => CallerKind::App,
            b'd' => CallerKind::Platform,
            b'e' => CallerKind::Anonymous,
            _ => return None,
        })
    }

    fn value(&mut self, depth: DepthLeft) -> Option<Value> {
        let below = depth.deeper().ok()?;
        Some(match self.byte()? {
            b'a' => Value::Bool(*self.piece()?.first()? != 0),
            b'b' => Value::Int(self.int()?),
            b'c' => Value::Text((self.text()?.to_string()).into()),
            b'd' => Value::Time(Time(self.int()?)),
            b'e' => Value::Milliseconds(self.int()?),
            b'f' => Value::Blob(Blob {
                hash: self.piece()?.to_vec(),
                size: Bytes(self.number()?),
            }),
            b'g' => {
                let mut fields = BTreeMap::new();
                for _ in 0..self.next_count()? {
                    let name = self.name()?;
                    fields.insert(name, self.value(below.child())?);
                }
                Value::Record(fields.into())
            }
            b'h' => {
                let mut items = Vec::new();
                for _ in 0..self.next_count()? {
                    items.push(self.value(below.child())?);
                }
                Value::List(items)
            }
            b'i' => {
                let mut items = std::collections::BTreeSet::new();
                for _ in 0..self.next_count()? {
                    items.insert(self.value(below.child())?);
                }
                Value::Set(items.into())
            }
            b'j' => {
                let mut entries = BTreeMap::new();
                for _ in 0..self.next_count()? {
                    let key = self.value(below.child())?;
                    entries.insert(key, self.value(below.child())?);
                }
                Value::Map(entries.into())
            }
            b'k' => {
                let variant = self.name()?;
                let payload = if self.flag()? {
                    Some(Box::new(self.value(below.child())?))
                } else {
                    None
                };
                Value::Sum { variant, payload }
            }
            b'l' => Value::Id {
                record: self.name()?,
                id: self.id()?,
            },
            b'm' => Value::ForeignId {
                alias: self.name()?,
                id: self.id()?,
            },
            b'n' => Value::User(self.id()?),
            b'o' => {
                let kind = self.caller()?;
                let id = self.id()?;
                let acting_for = if self.flag()? { Some(self.id()?) } else { None };
                let agent_kind = if self.flag()? { Some(self.name()?) } else { None };
                Value::Principal(match (agent_kind, acting_for) {
                    (Some(agent_kind), Some(person)) => Principal::verified_agent(id, person, Some(agent_kind)),
                    (_, acting_for) => Principal::verified(kind, id, acting_for),
                })
            }
            _ => return None,
        })
    }

    fn fields(&mut self) -> Option<BTreeMap<Name, Value>> {
        let mut fields = BTreeMap::new();
        for _ in 0..self.next_count()? {
            let name = self.name()?;
            fields.insert(name, self.value(DepthLeft::of(RECURSION))?);
        }
        Some(fields)
    }

    fn actor(&mut self) -> Option<Actor> {
        Some(Actor {
            record: self.name()?,
            id: self.id()?,
        })
    }

    fn queued(&mut self) -> Option<QueuedRow> {
        Some(QueuedRow {
            action: self.name()?,
            record: self.id()?,
            input: self.fields()?,
            cause: self.cause()?,
            sender: self.id()?,
            on_applied: self.optional_name()?,
            on_refused: self.optional_name()?,
            arming: self.flag()?,
        })
    }

    fn answer(&mut self) -> Option<AnswerRow> {
        let maker = self.name()?;
        let record = self.id()?;
        let cause = self.cause()?;
        let mut paths = Vec::new();
        for _ in 0..self.next_count()? {
            paths.push(self.name()?);
        }
        Some(AnswerRow {
            maker,
            record,
            cause,
            paths,
            may_end_here: self.flag()?,
        })
    }
}

fn read_state(reader: &mut Reader<'_>) -> Option<AppState> {
    let mut state = AppState::default();
    for _ in 0..reader.next_count()? {
        let record = reader.name()?;
        let mut rows = BTreeMap::new();
        for _ in 0..reader.next_count()? {
            let id = reader.id()?;
            rows.insert(id, reader.fields()?);
        }
        state.records.insert(record, rows);
    }
    for _ in 0..reader.next_count()? {
        let lane = Lane {
            from: reader.actor()?,
            to: reader.actor()?,
        };
        let mut rows = Vec::new();
        for _ in 0..reader.next_count()? {
            rows.push(reader.queued()?);
        }
        state.lanes.insert(lane, rows);
    }
    for _ in 0..reader.next_count()? {
        let actor = reader.actor()?;
        let timer = reader.name()?;
        let row = TimerRow {
            timer: timer.clone(),
            record: reader.id()?,
            input: reader.fields()?,
            arming: reader.flag()?,
        };
        state.timers.insert((actor, timer), row);
    }
    for _ in 0..reader.next_count()? {
        state.answers.push(reader.answer()?);
    }
    if reader.flag()? {
        state.broke = Some(reader.number()?);
    }
    Some(state)
}
