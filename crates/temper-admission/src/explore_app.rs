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

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::Arc;

use temper_check::explorer::search::action_assignments;
use temper_check::vacuity::inputs_nothing_reads;
use temper_io::shared::{Once, Shared};
use temper_ir::errors::LimitReached;
use temper_ir::hash::{bytes_of_hex, hex_of, sha256};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, FollowOn as Sent, ModulePaths, OutcomePaths, Sources};
use temper_ir::kinds::expr::{Expr, ManyOp, UnaryOp};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::limits::{
    Bytes, DepthLeft, MOVE_KEY_ROOM, PART_BYTES_ROOM, RECURSION, WORKING_A_SEARCH_KEEPS, WORKING_SHARDS,
};
use temper_ir::schema::{InputSchema, InputSource, ServerValues};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};

use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, InputFacts, InputKind, InputValue, Instance, PendingRow, Renaming, RuleAt,
    RuleFacts, RuleKind, Taken, offered_moves,
};
use temper_step::integers;
use temper_step::interpret::{
    Planned, Refusal, Tables, actions_it_sends_to, actions_it_sends_to_input, compared_literals, reads_commit_time,
    records_it_takes, set_members, tables_gone_through,
};
use temper_step::one_move::{
    ActorRecords, Move, Moved, StepOutcome, TransitionTable, rule_reads_true, step, step_on_message,
};
use temper_step::rule_checks::Reads;

use crate::value_classes::{ValueClasses, moved};

/// Who every move a search tries runs as.
const SEARCH_PRINCIPAL: &str = "the_explorer";
/// What a text input tries besides the texts that guards and rules compare it with.
pub(crate) const FRESH_TEXT: &str = "fresh";

// ---- ids ----

/// The id of a record of this type, as a value.
fn id_value(record: &Name, id: OpaqueId) -> Value {
    Value::Id {
        record: record.clone(),
        id,
    }
}

/// The id of the record in one slot of an instance.
pub fn slot_id(slot: usize) -> OpaqueId {
    OpaqueId::new(format!("s{slot}"))
}

fn slot_of(id: &str) -> Option<usize> {
    id.strip_prefix('s')?.parse().ok()
}

/// The id at the top of an entity group, which names its actor: a child's id says its parent's, read from the right.
fn group_id(id: &OpaqueId) -> OpaqueId {
    let mut top = id.clone();
    while let Some(parent) = top.parent_of_child() {
        top = parent;
    }
    top
}

fn renamed_id(id: &OpaqueId, renaming: &Renaming) -> OpaqueId {
    let children =
        |id: OpaqueId, parts: &[String]| parts.iter().rev().fold(id, |id, part| OpaqueId::of_child(&id, part));
    let mut minted = Vec::new();
    let mut top = id.clone();
    let mut renamed = loop {
        let mut parts = Vec::new();
        while let (Some(part), Some(parent)) = (top.own_part().map(str::to_string), top.parent_of_child()) {
            parts.push(part);
            top = parent;
        }
        let stand_in_of =
            stand_in_parts(top.as_str()).map(|(count, of_type, sender)| (count, of_type.to_string(), sender));
        match (slot_of(top.as_str()), stand_in_of) {
            (Some(slot), _) => break children(slot_id(renaming.to(slot)), &parts),
            // A stand-in for a minted id is its sender's, so it goes where its sender goes.
            (None, Some((count, sender_type, sender))) => {
                minted.push((parts, count, sender_type));
                top = sender;
            }
            (None, None) => break children(top, &parts),
        }
    };
    for (parts, count, sender_type) in minted.into_iter().rev() {
        renamed = children(stand_in(count, &sender_type, &renamed), &parts);
    }
    renamed
}

fn renamed_value(value: &Value, renaming: &Renaming, depth: DepthLeft) -> Result<Value, LimitReached> {
    let below = depth.deeper()?;
    Ok(match value {
        Value::Id { record, id } => id_value(record, renamed_id(id, renaming)),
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
            payload: payload
                .as_deref()
                .map(|payload| renamed_value(payload, renaming, below.child()).map(Box::new))
                .transpose()?,
        },
        Value::Bool(_)
        | Value::Int(_)
        | Value::Text(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::Bytes(_)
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
            | Value::Bytes(_)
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
                Type::Id(record) => Some(id_value(record, slot_id(*slot))),
                Type::Bool
                | Type::Int
                | Type::Text
                | Type::Time
                | Type::Milliseconds
                | Type::Blob
                | Type::Bytes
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
    /// The record type whose action it runs: an action is named by its record type and its name (S-IR-05).
    pub set: Name,
    pub record: OpaqueId,
    pub input: BTreeMap<Name, Value>,
    pub cause: Cause,
    /// Where its outcome goes back to: the sender's record, with the action for each outcome the send names.
    pub sender: OpaqueId,
    /// For a message or a make, the type of the record that sent it, whose id is `sender`: the receiver's move reads
    /// that record as its sender, as the kernel hands it one (decision 191 (j)). An intent and how a message ended
    /// were sent by no record's message, and have none.
    pub sent_by: Option<Name>,
    pub on_applied: Option<Name>,
    pub on_refused: Option<Name>,
    /// Is it a make if missing? One that finds its record there is told it is there, not refused, and goes back by its
    /// applied path, if it names one (decision 146): its own mark, since whether it names any path says nothing of it.
    pub if_missing: bool,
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
    /// The record type of the record it moved, whose actions its paths are (S-IR-05).
    pub set: Name,
    pub record: OpaqueId,
    pub cause: Cause,
    /// The actions its outcomes go on to, each once.
    pub paths: Vec<Name>,
    /// Whether some outcome names no path, so that a call can also end with nothing more to do.
    pub may_end_here: bool,
}

/// A record's row and its id as values, for what reads it as `Expr::This` and what reads its table.
fn this_and_id(record: &Name, id: &OpaqueId, row: &Row) -> (Value, Value) {
    (Value::Record(row.fields.clone().into()), id_value(record, id.clone()))
}

/// What a state says of a liveness rule: answered where its target holds, waiting where only its condition does, and
/// the condition read only where the target is not.
fn asks(answered: impl FnOnce() -> bool, waiting: impl FnOnce() -> bool) -> RuleAt {
    if answered() {
        RuleAt::Answered
    } else if waiting() {
        RuleAt::Waiting
    } else {
        RuleAt::Holds
    }
}

/// One record's fields with the bytes they write as, worked out once, for the many states that hold one row. A search
/// sees few rows in very many states, so a state is little more than which rows it holds.
#[derive(PartialEq, Eq)]
struct Row {
    fields: BTreeMap<Name, Value>,
    bytes: Vec<u8>,
    /// Whether a renaming can change what it says, by its holding an id.
    names_a_record: bool,
}

impl Row {
    fn of(fields: BTreeMap<Name, Value>) -> Arc<Self> {
        let mut bytes = Vec::new();
        put_fields(&fields, &mut bytes);
        let names_a_record = fields
            .values()
            .any(|value| names_a_record(value, DepthLeft::of(RECURSION)));
        Arc::new(Self {
            fields,
            bytes,
            names_a_record,
        })
    }
}

/// Whether this holds an id a renaming would send elsewhere. A value too deep to read is treated as if it did, so that
/// it takes the way that looks at it. `Value::Id` is the one case that holds a record's id, as `Value`'s definition
/// says, so a new case that holds one must be named here.
fn names_a_record(value: &Value, depth: DepthLeft) -> bool {
    let Ok(below) = depth.deeper() else {
        return true;
    };
    let is_an_id = matches!(value, Value::Id { .. });
    is_an_id
        || value
            .parts()
            .into_iter()
            .any(|part| names_a_record(part, below.child()))
}

/// One type's records, each row shared with every other state that holds it.
type Rows = BTreeMap<OpaqueId, Arc<Row>>;

/// What a part of a state writes as, with no renaming and under one.
trait Writes: Clone + Sized + 'static {
    fn put(&self, out: &mut Vec<u8>);
    fn put_renamed(&self, met: &Met, renaming: &Renaming, out: &mut Vec<u8>);
    /// The parts of this kind a search has met, by the bytes they write as.
    fn met(met: &Met) -> &Shared<ByBytes<Part<Self>>>;
}

/// A table by a key's bytes, in no order anything reads, as many parts of a search ask it far more often than they add
/// to it. Its hash is the same on every run, so nothing here depends on where a run's memory is.
struct ByBytes<V> {
    buckets: Vec<Vec<(Box<[u8]>, V)>>,
    held: usize,
}

impl<V> Default for ByBytes<V> {
    fn default() -> Self {
        Self {
            buckets: Vec::new(),
            held: 0,
        }
    }
}

/// How many of a thing a table of a search's working keeps.
fn working_kept() -> usize {
    usize::try_from(WORKING_A_SEARCH_KEEPS.value().0).unwrap_or(usize::MAX)
}

fn working_shards() -> usize {
    usize::try_from(WORKING_SHARDS.value().0).unwrap_or(1)
}

fn hash_of(bytes: &[u8]) -> usize {
    let mut hash: u64 = u64::try_from(bytes.len()).unwrap_or(0);
    let (words, rest) = bytes.as_chunks::<{ size_of::<u64>() }>();
    for word in words {
        hash = (hash.rotate_left(5) ^ u64::from_le_bytes(*word)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    for byte in rest {
        hash = (hash.rotate_left(5) ^ u64::from(*byte)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    usize::try_from(hash ^ (hash >> 29)).unwrap_or(0)
}

impl<V> ByBytes<V> {
    fn get(&self, key: &[u8]) -> Option<&V> {
        self.get_hashed(hash_of(key), key)
    }

    /// What is under a key whose hash is this.
    fn get_hashed(&self, hash: usize, key: &[u8]) -> Option<&V> {
        let bucket = self.buckets.get(hash.checked_rem(self.buckets.len())?)?;
        bucket
            .iter()
            .find(|(held, _)| held.as_ref() == key)
            .map(|(_, value)| value)
    }

    /// Puts this in under a key not in it yet, forgetting all it held once it holds `most`: what is here is only ever
    /// what can be worked out again.
    fn insert(&mut self, key: &[u8], value: V, most: usize) {
        self.insert_hashed(hash_of(key), key, value, most);
    }

    /// Puts this in under a key whose hash is this, as `insert` does.
    fn insert_hashed(&mut self, hash: usize, key: &[u8], value: V, most: usize) {
        if self.held >= most {
            *self = Self::default();
        }
        if self.held >= self.buckets.len().saturating_mul(2) {
            let wider = self.buckets.len().saturating_mul(4).max(1);
            let mut buckets: Vec<Vec<(Box<[u8]>, V)>> = Vec::new();
            buckets.resize_with(wider, Vec::new);
            for (held, value) in core::mem::take(&mut self.buckets).into_iter().flatten() {
                if let Some(bucket) = hash_of(&held).checked_rem(wider).and_then(|at| buckets.get_mut(at)) {
                    bucket.push((held, value));
                }
            }
            self.buckets = buckets;
        }
        let at = hash.checked_rem(self.buckets.len());
        if let Some(bucket) = at.and_then(|at| self.buckets.get_mut(at)) {
            bucket.push((key.into(), value));
            self.held = self.held.saturating_add(1);
        }
    }
}

/// All one search of an app has read and worked out, by bytes, since states have few rows and fewer parts for how many
/// of them there are. Everything here can be worked out again from what it is under, so forgetting any of it costs only
/// time, and nothing in it changes what a state is.
#[derive(Default)]
struct Met {
    names: Shared<ByBytes<Name>>,
    ids: Shared<ByBytes<OpaqueId>>,
    rows: Shared<ByBytes<Arc<Row>>>,
    records: Shared<ByBytes<Part<Records>>>,
    lanes: Shared<ByBytes<Part<Lanes>>>,
    timers: Shared<ByBytes<Part<Timers>>>,
    answers: Shared<ByBytes<Part<Vec<AnswerRow>>>>,
    /// Each slot's id, once made, as a search renames few of them very often.
    slots: Shared<BTreeMap<usize, OpaqueId>>,
    /// Every renaming asked of a state, so that a part can keep what it writes as under each by its number, and the last
    /// one asked, since a search asks them in one order.
    renamings: Shared<Vec<Renaming>>,
    last_renaming: AtomicUsize,
    numbers: AtomicU64,
}

impl Met {
    /// A number nothing else here has, or ever will, to tell a part or a move's outcome by.
    fn next_number(&self) -> u64 {
        self.numbers.fetch_add(1, Ordering::Relaxed)
    }

    /// An id as a renaming sends it, as `renamed_id` has it, with a slot's id made once.
    fn renamed(&self, id: &OpaqueId, renaming: &Renaming) -> OpaqueId {
        match slot_of(id.as_str()) {
            Some(slot) if self.slot_id(slot) == *id => self.slot_id(renaming.to(slot)),
            _ => renamed_id(id, renaming),
        }
    }

    fn slot_id(&self, slot: usize) -> OpaqueId {
        self.slots
            .with(|slots| slots.entry(slot).or_insert_with(|| slot_id(slot)).clone())
    }

    fn renaming_number(&self, renaming: &Renaming) -> usize {
        let next = self.last_renaming.load(Ordering::Relaxed).saturating_add(1);
        let number = self.renamings.with(|known| {
            if known.get(next).is_some_and(|same| same == renaming) {
                return next;
            }
            known.iter().position(|same| same == renaming).unwrap_or_else(|| {
                known.push(renaming.clone());
                known.len().saturating_sub(1)
            })
        });
        self.last_renaming.store(number, Ordering::Relaxed);
        number
    }
}

/// What is kept under this key in the shard it falls in, if any is.
fn kept_under<V: Clone>(shards: &[Shared<ByBytes<V>>], key: &[u8]) -> Option<V> {
    let hash = hash_of(key);
    let shard = shards.get(shard_of(hash, shards.len())?)?;
    shard.with(|kept| kept.get_hashed(hash, key).cloned())
}

/// Which shard a key with this hash falls in, by the hash's high byte. A shard's table picks a bucket by the hash's low
/// bits, so a shard picked by those too would hold keys in one bucket of every so many, and read long buckets.
fn shard_of(hash: usize, shards: usize) -> Option<usize> {
    hash.swap_bytes().checked_rem(shards)
}

/// Keeps this under this key, in the shard it falls in.
fn keep_under<V>(shards: &[Shared<ByBytes<V>>], key: &[u8], value: V, most: usize) {
    let hash = hash_of(key);
    let shard = shard_of(hash, shards.len()).and_then(|at| shards.get(at));
    if let Some(shard) = shard {
        shard.with(|kept| kept.insert_hashed(hash, key, value, most));
    }
}

/// One part of a state, shared with every state that holds the same one, with the bytes it writes as, worked out once
/// and kept under each renaming they are asked for. A search makes far more states than it makes parts: most moves
/// change one part of a state, and most parts come back. A part says nothing of its own, so none of this
/// is any of what a state is.
#[derive(Clone, Default)]
struct Part<T> {
    held: Arc<Held<T>>,
}

#[derive(Clone, Default)]
struct Held<T> {
    value: T,
    plain: Once<Vec<u8>>,
    /// The part met first with these bytes, if this is not it: it says what they are under each renaming.
    first_met: Once<Option<Part<T>>>,
    /// The number this first-met part goes by.
    number: Once<u64>,
    /// What it writes as under each renaming asked for, by that renaming's number (`renaming_number`).
    renamed: Shared<Vec<(usize, Vec<u8>)>>,
}

impl<T> Held<T> {
    fn around(value: T) -> Self {
        Self {
            value,
            plain: Once::default(),
            first_met: Once::default(),
            number: Once::default(),
            renamed: Shared::default(),
        }
    }
}

impl<T> Deref for Part<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.held.as_ref().value
    }
}

impl<T> Part<T> {
    fn of(value: T) -> Self {
        Self {
            held: Arc::new(Held::around(value)),
        }
    }
}

impl<T: Clone> Part<T> {
    /// What a move changes, on a copy if another state holds this.
    fn write(&mut self) -> &mut T {
        let held = Arc::make_mut(&mut self.held);
        held.plain = Once::default();
        held.first_met = Once::default();
        held.number = Once::default();
        held.renamed = Shared::default();
        &mut held.value
    }
}

impl<T: Writes> Part<T> {
    fn plain_bytes(&self) -> &[u8] {
        self.held.plain.get_or_init(|| {
            let mut bytes = Vec::new();
            with_room(&mut bytes, part_bytes_room());
            self.held.value.put(&mut bytes);
            bytes.shrink_to_fit();
            bytes
        })
    }

    /// Writes this as a piece of its own, so that what reads it can find its end and has only to look it up.
    fn put_piece(&self, out: &mut Vec<u8>) {
        put_piece(self.plain_bytes(), out);
    }

    /// The one part with these bytes that holds what they are under a renaming, so that it is worked out once, however
    /// many moves come to the same part.
    fn first_met(&self, met: &Met) -> &Self {
        let first = self.held.first_met.get_or_init(|| {
            T::met(met).with(|parts| {
                let plain = self.plain_bytes();
                if let Some(found) = parts.get(plain) {
                    return (!Arc::ptr_eq(&found.held, &self.held)).then(|| found.clone());
                }
                parts.insert(plain, self.clone(), working_kept());
                None
            })
        });
        first.as_ref().unwrap_or(self)
    }

    /// The number this part goes by among those met, the same for every part with its bytes.
    fn number(&self, met: &Met) -> u64 {
        *self.first_met(met).held.number.get_or_init(|| met.next_number())
    }

    fn put_piece_renamed(&self, met: &Met, number: usize, renaming: &Renaming, out: &mut Vec<u8>) {
        // Nothing here to rename, which is most timers and answers.
        if matches!(self.plain_bytes(), [0]) {
            put_piece(&[0], out);
            return;
        }
        let first = self.first_met(met);
        first.held.renamed.with(|kept| {
            if let Some((_, bytes)) = kept.iter().find(|(asked, _)| *asked == number) {
                put_piece(bytes, out);
                return;
            }
            let mut bytes = Vec::new();
            first.held.value.put_renamed(met, renaming, &mut bytes);
            put_piece(&bytes, out);
            kept.push((number, bytes));
        });
    }
}

type Records = BTreeMap<Name, Rows>;
type Lanes = BTreeMap<Lane, Vec<QueuedRow>>;
type Timers = BTreeMap<(Actor, Name), TimerRow>;

/// Every actor's records and all that their commits left pending.
#[derive(Clone, Default)]
pub struct AppState {
    records: Part<Records>,
    lanes: Part<Lanes>,
    timers: Part<Timers>,
    /// In their order, since nothing orders one against another.
    answers: Part<Vec<AnswerRow>>,
    /// The rule a generated check refused the last move for.
    broke: Option<u64>,
}

/// Two states are one if they write the same bytes, which is how the search tells them apart too.
impl PartialEq for AppState {
    fn eq(&self, other: &Self) -> bool {
        let mut bytes = Vec::new();
        put_state(self, &mut bytes);
        let mut other_bytes = Vec::new();
        put_state(other, &mut other_bytes);
        bytes == other_bytes
    }
}

impl Eq for AppState {}

/// What a state prints is what it writes, as only a reference tool that must have some way to print it ever asks.
impl Debug for AppState {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mut bytes = Vec::new();
        put_state(self, &mut bytes);
        f.debug_tuple("AppState").field(&bytes).finish()
    }
}

impl AppState {
    /// One record's fields, its stamps among them, if it is there.
    pub fn record(&self, record: &Name, id: &OpaqueId) -> Option<&BTreeMap<Name, Value>> {
        self.records.get(record)?.get(id).map(|row| &row.fields)
    }

    /// The rows waiting on each lane, oldest first.
    pub fn lanes(&self) -> &BTreeMap<Lane, Vec<QueuedRow>> {
        &self.lanes.held.value
    }

    /// Each timer's one live arming.
    pub fn timers(&self) -> impl Iterator<Item = &TimerRow> {
        self.timers.values()
    }

    /// The calls waiting for their answers, in their order.
    pub fn answers(&self) -> &[AnswerRow] {
        self.answers.as_slice()
    }
}

/// The record that sent a delivered message, by its type and id.
type Sender<'a> = (&'a Name, &'a OpaqueId);

impl QueuedRow {
    /// The record whose message this is, if a record's message it is: what its move reads as its sender.
    fn sent_by(&self) -> Option<Sender<'_>> {
        self.sent_by.as_ref().map(|of_type| (of_type, &self.sender))
    }
}

/// What a kept try is kept under of the record that sent its move, if a record did.
fn put_sender(sent_by: Option<Sender<'_>>, out: &mut Vec<u8>) {
    put_optional_name(sent_by.map(|(of_type, _)| of_type), out);
    if let Some((_, id)) = sent_by {
        put_id(id, out);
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

/// What starts the explorer's stand-in for an id the kernel mints. The explorer's other ids are slots and their children.
const STAND_IN_MARK: char = '~';

/// The explorer's stand-in for the id the kernel mints for a make. The kernel's is a digest of the sending actor by its
/// type and id, the commit's key, its position and the make's step, so it names no record but that make's (decisions 174
/// and 191 (p)). This one is the sender's type and id, and the first count of that sender's stand-ins that nothing in the
/// state names: no record of any type, no lane's end, and no row's record or sender, so a refused make's reply keeps its
/// count from a later make. It is the sender's own, as the kernel's is: no other sender's make can take it, and a
/// renaming that renames the sender renames it too (`renamed_id`). It reads the state's records, so what a move that makes
/// one leaves pending is kept under them (`pending_after`).
fn minted_stand_in(state: &AppState, sender_type: &Name, sender: &OpaqueId) -> OpaqueId {
    let mut named: BTreeSet<&OpaqueId> = state.records.values().flat_map(BTreeMap::keys).collect();
    for (lane, rows) in state.lanes() {
        named.extend([&lane.from.id, &lane.to.id]);
        named.extend(rows.iter().flat_map(|row| [&row.record, &row.sender]));
    }
    // Each named id is at most one count's stand-in, so of one count more than there are named ids, one is free.
    (0..=named.len())
        .map(|count| stand_in(count, sender_type.as_str(), sender))
        .find(|id| !named.contains(id))
        .unwrap_or_else(|| stand_in(named.len(), sender_type.as_str(), sender))
}

/// A stand-in's text: its mark, its count, its sender's type, and its sender's id in hex, since an id's text may hold what
/// stands between a child's parts and a stand-in, which names its own actor, may not.
fn stand_in(count: usize, sender_type: &str, sender: &OpaqueId) -> OpaqueId {
    let mut text = String::from(STAND_IN_MARK);
    text.push_str(&count.to_string());
    text.push('-');
    text.push_str(sender_type);
    text.push('-');
    text.push_str(&hex_of(sender.as_bytes()));
    OpaqueId::new(text)
}

/// A stand-in's count, its sender's type and its sender's id, as `stand_in` wrote them, or nothing for any other id.
fn stand_in_parts(id: &str) -> Option<(usize, &str, OpaqueId)> {
    let (count, rest) = id.strip_prefix(STAND_IN_MARK)?.split_once('-')?;
    let (sender_type, hex) = rest.split_once('-')?;
    let sender = String::from_utf8(bytes_of_hex(hex)?).ok()?;
    Some((count.parse().ok()?, sender_type, OpaqueId::new(sender)))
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
        /// The record type whose action it is (S-IR-05).
        set: Name,
        action: Name,
        record: OpaqueId,
        input: Input,
    },
    /// The oldest row of this lane like this one.
    Deliver { lane: Lane, row: QueuedRow },
    /// This arming of a timer.
    Fire { actor: Actor, row: TimerRow },
    /// One outcome of a call: a path it names with one assignment of that action's inputs, or none.
    Answer {
        row: AnswerRow,
        path: Option<Name>,
        input: Input,
    },
}

/// One assignment of an action's inputs, shared by every move that carries it: a search offers each state the same
/// moves, and copies them for each.
pub type Input = Arc<BTreeMap<Name, Value>>;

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
            | Value::Bytes(_)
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

    /// What the vacuity search compares an input with: what [`Self::of`] does, and each member of a set or list a guard
    /// or a rule asks whether something is in, so an input from a named set takes its members.
    fn widened(app: &App) -> Self {
        let mut compared = Self::of(app);
        let guards = app
            .actions
            .iter()
            .flat_map(|action| &action.guard)
            .map(|require| &require.condition);
        for expr in guards.chain(app.rules.iter().flat_map(rule_exprs)) {
            for member in set_members(expr) {
                compared.note(member);
            }
        }
        compared.settle();
        compared
    }

    fn settle(&mut self) {
        for list in [
            &mut self.numbers,
            &mut self.milliseconds,
            &mut self.times,
            &mut self.texts,
        ] {
            list.sort();
            list.dedup();
        }
    }

    /// The values the vacuity search tries of an option's or a sum's payload of this type: what is compared with that
    /// type, each with one below and one above it where it has them, and one value of it.
    fn payloads(&self, ty: &Type, principal: &Principal) -> Vec<Value> {
        let around = |list: &Vec<Pick>| -> Vec<Pick> {
            let mut all = list.clone();
            all.extend(list.iter().filter_map(InputValue::minus_one));
            all.extend(list.iter().filter_map(InputValue::plus_one));
            all
        };
        let picked = match ty {
            Type::Int => around(&self.numbers),
            Type::Milliseconds => around(&self.milliseconds),
            Type::Time => around(&self.times),
            Type::Text => self.texts.clone(),
            Type::Bool
            | Type::Blob
            | Type::Bytes
            | Type::Record(_)
            | Type::List(_)
            | Type::Set(_)
            | Type::Map(..)
            | Type::Sum(_)
            | Type::Id(_)
            | Type::ForeignId(_)
            | Type::User
            | Type::Principal => Vec::new(),
        };
        let mut values: Vec<Value> = picked
            .into_iter()
            .filter_map(|pick| match pick {
                Pick::Value(value) => Some(value),
                Pick::Slot(_) => None,
            })
            .collect();
        values.extend(some_value(ty, principal, DepthLeft::of(RECURSION)).ok().flatten());
        values.sort();
        values.dedup();
        values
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
pub(crate) fn rule_exprs(rule: &Rule) -> Vec<&Expr> {
    match &rule.form {
        RuleForm::SingleRecord { holds, .. } | RuleForm::CrossRecord { holds } | RuleForm::Step { holds, .. } => {
            vec![holds]
        }
        RuleForm::Liveness { when, leads_to } | RuleForm::RecordLiveness { when, leads_to, .. } => vec![when, leads_to],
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
        RuleForm::Liveness { .. } | RuleForm::RecordLiveness { .. } => RuleKind::Liveness,
    };
    let mut named = Vec::new();
    let mut about_one = None;
    match &rule.form {
        RuleForm::SingleRecord { record, .. } => {
            named.push(record.clone());
            about_one = Some(record.clone());
        }
        RuleForm::Step { record, .. } => named.push(record.clone()),
        RuleForm::RecordLiveness { record, .. } => {
            named.push(record.clone());
            about_one = Some(record.clone());
        }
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
    let mut at_least = 0;
    for expr in rule_exprs(rule) {
        for (table, records) in records_it_takes(expr) {
            if type_index(app, table).is_some() {
                at_least = records.max(at_least);
            }
        }
    }
    RuleFacts {
        name: rule.name.as_str().to_string(),
        kind,
        mentions: places(&named),
        compares: places(&compared),
        at_least,
    }
}

/// Which types reach which by what they send, and a child with the parent whose group holds it: a child comes
/// only of its parent's moves, so a rule on it needs the parent.
fn messages_of(app: &App) -> Vec<(usize, usize)> {
    let mut messages = Vec::new();
    let receiver = |(record, _): (&Name, &Name)| type_index(app, record);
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
/// One value of an input's type, as the vacuity search tries an input nothing reads: what an input a solver's proposal
/// leaves out is pinned to, since the action's guard holds whatever it is.
pub fn one_value_of(ty: &Type) -> Option<Value> {
    some_value(ty, &Outside::of_a_search().person, DepthLeft::of(RECURSION))
        .ok()
        .flatten()
}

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
        Type::Bytes => Value::Bytes(Vec::new()),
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
        Type::Id(record) => id_value(record, slot_id(0)),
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

/// Each value of a sum the vacuity search tries: each variant, with each payload [`Compared::payloads`] gives its type.
fn sum_values<'v>(
    compared: &Compared,
    variants: impl IntoIterator<Item = (&'v Name, &'v Option<Type>)>,
    principal: &Principal,
) -> Vec<Pick> {
    let mut values = Vec::new();
    for (variant, payload) in variants {
        match payload {
            None => values.push(Value::Sum {
                variant: variant.clone(),
                payload: None,
            }),
            Some(payload) => {
                for value in compared.payloads(payload, principal) {
                    values.push(Value::Sum {
                        variant: variant.clone(),
                        payload: Some(Box::new(value)),
                    });
                }
            }
        }
    }
    values.into_iter().map(Pick::Value).collect()
}

/// Does this action send this key's value to a first move, so that a fresh id is one to try?
fn names_a_first_move(app: &App, action: &Action, key: &Name) -> bool {
    let is_first_move = |(record, target): &(&Name, &Name)| {
        app.action(record, target).is_some_and(|target| {
            matches!(
                target.sources,
                Sources::Absent | Sources::Imported | Sources::Opening(_)
            )
        })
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
    widened: bool,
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
        // The vacuity search tries each variant of a sum with each payload compared with its type.
        Type::Sum(variants) if widened => InputKind::Wide {
            small_set: sum_values(compared, variants.iter(), principal),
        },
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
            // A child's id is made of its parent's: such an input takes the parent's slots, and the search names
            // children under them (`children_named`).
            Some(record_type) => InputKind::Id {
                record_type: child_type(app, ty)
                    .and_then(|(_, parent)| type_index(app, parent))
                    .unwrap_or(record_type),
                first_move: names_a_first_move(app, action, key),
            },
            None => InputKind::Wide { small_set: Vec::new() },
        },
        Type::Blob
        | Type::Bytes
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => InputKind::Wide { small_set: one_of(ty) },
    }
}

/// What one input key of an action tries in a rule's search: what its value class can tell apart ([`ValueClasses`]).
/// Where the class is compared with itself, a number, a count of milliseconds or a time takes each literal of its
/// class, plus and minus one, or three values where it has none, and a text takes each text of its class and three
/// fresh texts. Where it is not, its members are told apart only by the literals they are compared with, so a value
/// of each stretch those literals cut takes them all: one below the least, each literal, one above each where that is
/// short of the next, and one value where there is no literal; a text takes each text it is compared with and one
/// fresh text. An unsure class, and every other type, takes what [`kind_of_key`] gives.
fn kind_in_class(
    app: &App,
    compared: &Compared,
    classes: &ValueClasses,
    (action, key, ty): (&Action, &Name, &Type),
    principal: &Principal,
) -> InputKind<Pick> {
    let class = classes.of_input(&action.record, &action.name, key);
    if class.unsure {
        return kind_of_key(app, compared, action, key, ty, principal, false);
    }
    // Literals a member is only given tell no member apart from another unless members are compared with each other.
    let telling = if class.equated {
        &class.literals
    } else {
        &class.compared
    };
    let of_kind = |kept: fn(&Value) -> bool| -> Vec<Pick> {
        let literals = telling.iter().filter(|literal| kept(literal));
        literals.cloned().map(Pick::Value).collect()
    };
    let ordered = |constants: Vec<Pick>, centre: Value| {
        if class.equated {
            let constants = if constants.is_empty() {
                vec![Pick::Value(centre)]
            } else {
                constants
            };
            InputKind::Unbounded {
                constants: apart(constants, &class.offsets),
            }
        } else if constants.is_empty() {
            let value = some_value(ty, principal, DepthLeft::of(RECURSION)).ok().flatten();
            InputKind::Wide {
                small_set: value.map(Pick::Value).into_iter().collect(),
            }
        } else {
            InputKind::Wide {
                small_set: one_of_each_stretch(&constants),
            }
        }
    };
    match ty {
        Type::Int => ordered(
            of_kind(|value| matches!(value, Value::Int(_))),
            Value::Int(Int::from_i128(0)),
        ),
        // One, so that one below it is no negative count.
        Type::Milliseconds => ordered(
            of_kind(|value| matches!(value, Value::Milliseconds(_))),
            Value::Milliseconds(Int::from_i128(1)),
        ),
        Type::Time => ordered(
            of_kind(|value| matches!(value, Value::Time(_))),
            Value::Time(search_time()),
        ),
        Type::Text => {
            let mut small_set = of_kind(|value| matches!(value, Value::Text(_)));
            let fresh = if class.equated { 3 } else { 1 };
            let named = |at: usize| match at {
                1 => FRESH_TEXT.to_string(),
                at => format!("{FRESH_TEXT}-{at}"),
            };
            let texts = (1..=class.literals.len().saturating_add(fresh)).map(|at| Value::Text(named(at).into()));
            let unliteral: Vec<Value> = texts
                .filter(|text| !class.literals.contains(text))
                .take(fresh)
                .collect();
            small_set.extend(unliteral.into_iter().map(Pick::Value));
            small_set.sort();
            small_set.dedup();
            InputKind::Wide { small_set }
        }
        Type::Bool
        | Type::Blob
        | Type::Bytes
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::Sum(_)
        | Type::Id(_)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => kind_of_key(app, compared, action, key, ty, principal, false),
    }
}

/// Each constant, and each value one or two of these offsets from it either way: of the at most three values a search
/// tells apart in a class, two differ by at most two steps from a constant, so these keep each run whose members'
/// differences the app compares with an offset.
fn apart(constants: Vec<Pick>, offsets: &BTreeSet<Value>) -> Vec<Pick> {
    let mut values: BTreeSet<Pick> = constants.into_iter().collect();
    for _ in 0..2 {
        let mut reached = Vec::new();
        for value in &values {
            let Pick::Value(value) = value else {
                continue;
            };
            for by in offsets {
                let either = [moved(value, by, true), moved(value, by, false)];
                reached.extend(either.into_iter().flatten().map(Pick::Value));
            }
        }
        values.extend(reached);
    }
    values.into_iter().collect()
}

/// One value of each stretch these ordered literals cut a number line into: one below the least, each literal, and one
/// above each where that is short of the next.
fn one_of_each_stretch(literals: &[Pick]) -> Vec<Pick> {
    let mut values: Vec<Pick> = literals.first().and_then(InputValue::minus_one).into_iter().collect();
    for (at, literal) in literals.iter().enumerate() {
        values.push(literal.clone());
        let next = literals.get(at.saturating_add(1));
        if let Some(above) = literal.plus_one()
            && next.is_none_or(|next| above < *next)
        {
            values.push(above);
        }
    }
    values
}

/// The type an id input names, where it is a child's, with its parent's: a child's id is made of its parent's, so no
/// slot names one (S-IR-05).
fn child_type<'a>(app: &'a App, ty: &Type) -> Option<(&'a Name, &'a Name)> {
    // Only an id type names a record, so the input's type is compared with each record type's id type: a new kind of
    // type that names a record must be added here, as `kind_of_key` names each case.
    let child = app.records.iter().find(|one| *ty == Type::Id(one.name.clone()))?;
    child.parent.as_ref().map(|parent| (&child.name, parent))
}

fn caller_keys(input: &InputSchema) -> impl Iterator<Item = (&Name, &Type)> {
    let from_caller = input
        .keys
        .iter()
        .filter(|key| matches!(key.source, InputSource::Caller));
    from_caller.map(|key| (&key.name, &key.ty))
}

/// Whether the step refuses every move of this action this cause runs, whatever the state and its inputs: a condition
/// of its guard that the cause alone decides is false for it. A request the step refuses changes nothing, so the search
/// offers none of these, and spends nothing of its budget on them.
fn refuses_every(action: &Action, cause: Cause) -> bool {
    action
        .guard
        .iter()
        .any(|link| decided_by(&link.condition, cause) == Some(false))
}

/// What a condition is for a move this cause runs, where the cause alone decides it.
fn decided_by(condition: &Expr, cause: Cause) -> Option<bool> {
    if let Expr::CausedBy(named) = condition {
        return Some(*named == cause);
    }
    if let Expr::Unary(UnaryOp::Not, inner) = condition {
        return decided_by(inner, cause).map(|holds| !holds);
    }
    let Expr::Many(op @ (ManyOp::And | ManyOp::Or), all) = condition else {
        return None;
    };
    // The value that decides an and or an or by itself, and what it is where every part is the other.
    let decides = matches!(op, ManyOp::Or);
    let mut all_decided = true;
    for one in all {
        match decided_by(one, cause) {
            Some(holds) if holds == decides => return Some(decides),
            Some(_) => {}
            None => all_decided = false,
        }
    }
    all_decided.then_some(!decides)
}

/// Whether the search chooses this action's inputs: a request may run it, or it is a path an answer goes on to, which
/// takes what the instance gives (`answer_inputs`). Otherwise only a send runs it, a message, a make, an intent or a
/// timer's fire, which carries what its sender wrote, so no value the instance gives its inputs is ever tried.
fn inputs_chosen(app: &App, action: &Action) -> bool {
    let an_answers_path = app
        .actions
        .iter()
        .filter(|sender| sender.record == action.record)
        .flat_map(|sender| &sender.follow_ons)
        .any(|sent| answer_paths(sent).contains(&action.name));
    an_answers_path || !refuses_every(action, Cause::Request)
}

/// The moves of its sender's record that a send's answer goes on to (`plan_rows` queues an answer row for each).
fn answer_paths(sent: &Sent) -> Vec<Name> {
    match sent {
        Sent::Message { paths, .. } | Sent::OutsideCall { paths, .. } | Sent::Make { paths, .. } => {
            paths.named().cloned().collect()
        }
        Sent::ToOtherApp(message) => message.paths.named().cloned().collect(),
        Sent::Grant(grant) => grant.paths.named().cloned().collect(),
        Sent::ModuleCall { paths, .. } => paths.named().cloned().collect(),
        Sent::Intent { .. }
        | Sent::ArmTimer { .. }
        | Sent::CancelTimer { .. }
        | Sent::WhenLeft { .. }
        | Sent::WhenHolds { .. } => Vec::new(),
    }
}

/// The actions, by place, of each record in the group of one of these records.
fn of_groups(app: &App, records: &BTreeSet<Name>) -> BTreeSet<usize> {
    let in_one = |action: &Action| records.iter().any(|record| app.same_group(&action.record, record));
    (0..app.actions.len())
        .filter(|&at| app.actions.get(at).is_some_and(in_one))
        .collect()
}

/// The actions, by place, that could lead to a move of one of these actions ([`AppOnTheStep::toward_rule`]): those, then
/// each that sends to one of them, as a message, a make, an intent, a path its outcome goes on to or a timer it arms,
/// and the first moves of each record type one of them moves, until no more join.
fn leading_to(app: &App, mut leads: BTreeSet<usize>) -> BTreeSet<usize> {
    let place = |set: &Name, name: &Name| {
        app.actions
            .iter()
            .position(|action| action.record == *set && action.name == *name)
    };
    // What each action sends to, by place: a move it asks of a record, and each path an outcome of its sends goes on to.
    let sends: Vec<Vec<usize>> = app
        .actions
        .iter()
        .map(|sender| {
            let mut to = Vec::new();
            for sent in &sender.follow_ons {
                let asked: Option<(&Name, &Name)> = match sent {
                    Sent::Message { record, action, .. } | Sent::Make { record, action, .. } => Some((record, action)),
                    Sent::Intent { action, .. } => Some((&sender.record, action)),
                    Sent::ArmTimer { timer, .. } => app.timer(timer).map(|timer| (&timer.record, &timer.fires)),
                    Sent::OutsideCall { .. }
                    | Sent::ToOtherApp(_)
                    | Sent::ModuleCall { .. }
                    | Sent::Grant(_)
                    | Sent::CancelTimer { .. }
                    | Sent::WhenLeft { .. }
                    | Sent::WhenHolds { .. } => None,
                };
                to.extend(asked.and_then(|(set, name)| place(set, name)));
                to.extend(answer_paths(sent).iter().filter_map(|path| place(&sender.record, path)));
            }
            to
        })
        .collect();
    loop {
        let before = leads.len();
        for (at, to) in sends.iter().enumerate() {
            if to.iter().any(|one| leads.contains(one)) {
                leads.insert(at);
            }
        }
        let moved: BTreeSet<&Name> = leads
            .iter()
            .filter_map(|&at| app.actions.get(at))
            .map(|action| &action.record)
            .collect();
        for (at, action) in app.actions.iter().enumerate() {
            if first_move(action) && moved.contains(&action.record) {
                leads.insert(at);
            }
        }
        if leads.len() == before {
            return leads;
        }
    }
}

/// A first move: one that makes its record.
pub(crate) fn first_move(action: &Action) -> bool {
    matches!(
        action.sources,
        Sources::Absent | Sources::Opening(_) | Sources::Imported
    )
}

/// What the search names an action by, in its facts and so in every report and in what vacuity matches: its name, or
/// where another record type declares a move of that name too, its name and its type, so that each names one action
/// (decision 191 (o), S-IR-05; DST findings 197). An action is never matched by its name alone.
pub fn action_label(app: &App, action: &Action) -> String {
    if app.shares_move_name(action) {
        format!("{} of {}", action.name.as_str(), action.record.as_str())
    } else {
        action.name.as_str().to_string()
    }
}

/// The search's reading of the app, worked out once.
fn facts_of(
    app: &App,
    principal: &Principal,
    one_value: &BTreeSet<(Name, Name, Name)>,
    pinned: &Pinned,
    widened: bool,
) -> AppFacts<Pick> {
    let compared = if widened {
        Compared::widened(app)
    } else {
        Compared::of(app)
    };
    // The vacuity search tries what it tried before; the rules' searches try what each input's class tells apart.
    let classes = (!widened).then(|| ValueClasses::of(app, &Value::Time(search_time())));
    let mut inputs = Vec::new();
    let mut action_inputs = Vec::new();
    let mut branches = Vec::new();
    for (index, action) in app.actions.iter().enumerate() {
        for (key, ty) in caller_keys(&action.input) {
            action_inputs.push((index, inputs.len()));
            let stored = child_type(app, ty).map(|(child, parent)| {
                let (child, parent) = (child.as_str(), parent.as_str());
                format!(
                    " (each {child} under these {parent} slots at each text the search tries, and each a state names)"
                )
            });
            let stored = stored.unwrap_or_default();
            let kind = match (
                pinned.get(&(action.record.clone(), action.name.clone(), key.clone())),
                &classes,
            ) {
                (Some(value), _) => InputKind::Wide {
                    small_set: value.iter().cloned().map(Pick::Value).collect(),
                },
                (None, Some(classes)) => kind_in_class(app, &compared, classes, (action, key, ty), principal),
                (None, None) => kind_of_key(app, &compared, action, key, ty, principal, widened),
            };
            inputs.push(InputFacts {
                // Words for a report's reader: no code reads this back, so it is no identifier.
                name: format!("{} of {}{stored}", key.as_str(), action_label(app, action)),
                kind: match kind {
                    // An id picks a record, so it keeps every value an id may take.
                    kind @ InputKind::Id { .. } => kind,
                    kind @ (InputKind::Unbounded { .. } | InputKind::Wide { .. }) => {
                        let one_key = (action.record.clone(), action.name.clone(), key.clone());
                        if one_value.contains(&one_key) || !inputs_chosen(app, action) {
                            let value = some_value(ty, principal, DepthLeft::of(RECURSION)).ok().flatten();
                            InputKind::Wide {
                                small_set: value.map(Pick::Value).into_iter().collect(),
                            }
                        } else {
                            kind
                        }
                    }
                },
            });
        }
        let label = action_label(app, action);
        branches.push(label.clone());
        branches.push(match label.split_once(" of ") {
            Some((name, record)) => format!("{name}_refused of {record}"),
            None => format!("{label}_refused"),
        });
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
        actions: app.actions.iter().map(|action| action_label(app, action)).collect(),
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

/// A row of a record type a run reaches, with that run: its start's place among the starts, and its moves.
#[derive(Clone, Debug)]
pub struct Reached {
    pub row: BTreeMap<Name, Value>,
    /// The record whose row it is, where a run reached one.
    pub id: Option<OpaqueId>,
    pub start: usize,
    pub moves: Vec<AppMove>,
}

/// The moves from a start to the state met at `at`, by each state's link to the one before it.
fn run_to(met: &[(usize, Option<(usize, AppMove)>)], at: usize) -> Vec<AppMove> {
    let mut moves = Vec::new();
    let mut here = at;
    while let Some((_, Some((before, one_move)))) = met.get(here) {
        moves.push(one_move.clone());
        here = *before;
    }
    moves.reverse();
    moves
}

/// Inputs a search tries only these values of, by their action's record type and name and their own: none leaves the
/// action untried.
pub type Pinned = BTreeMap<(Name, Name, Name), Vec<Value>>;

/// The world outside the app that a search stands in for: who calls its moves, and what only the kernel hands a move
/// in. Two admission findings were this world drawn too small (docs/DST-FINDINGS.md): 284, where no move was handed
/// stored bytes, so none that takes them was ever enabled; and 287, where no move was made by an importer's message.
struct Outside {
    /// Who every move a search tries runs as: a person. Finding 287 makes it each caller from outside the app, the
    /// importers of a published move among them, once the search tries a move for each.
    person: Principal,
    /// What the kernel hands a move that takes stored bytes, as an upload route's kernel hands what it stored: an empty
    /// file's. A move that takes none never reads them.
    stored_bytes: Blob,
}

impl Outside {
    fn of_a_search() -> Self {
        Self {
            person: Principal::verified(CallerKind::Person, OpaqueId::new(SEARCH_PRINCIPAL.to_string()), None),
            stored_bytes: Blob {
                hash: sha256(&[]).0.to_vec(),
                size: Bytes(0),
            },
        }
    }

    /// What the kernel hands a move in, at this commit time, for what caused it: stored bytes only to a caller's request,
    /// the one move an upload route makes; a timer, a message or an answer is handed none at runtime, so none here.
    fn server_values(&self, now: &Time, cause: Cause) -> ServerValues {
        ServerValues {
            principal: self.person.clone(),
            commit_time: now.clone(),
            stored_bytes: (cause == Cause::Request).then(|| self.stored_bytes.clone()),
        }
    }
}

// ---- the app ----

/// An app's transition table, as the search and the reference checkers drive it.
pub struct AppOnTheStep {
    /// What each rule said of each set of records seen, by rule and those records' bytes (`rule_at`).
    read_rules: Vec<Shared<ByBytes<RuleAt>>>,
    /// What the instance a search is on offers of each action.
    offered: Shared<Option<Arc<Offered>>>,
    /// What a move leaves of records and of what is pending (`records_after`, `pending_after`).
    after_records: Vec<Shared<ByBytes<Part<Records>>>>,
    after_pending: Vec<Shared<ByBytes<Option<Pending>>>>,
    met: Met,
    /// What each move came to, by what the step reads of it (`run_step`), in shards so that workers rarely wait.
    runs: Vec<Shared<ByBytes<Ran>>>,
    /// What each try of a move came to, its source's refusal included, by the records' number and the move (`run`): a
    /// search tries the same moves on the same records far more often than it meets new ones.
    tries: Vec<Shared<ByBytes<Ran>>>,
    table: TransitionTable,
    facts: AppFacts<Pick>,
    outside: Outside,
    now: Time,
    /// The actions, by place, that a search toward one rule leaves untried ([`AppOnTheStep::toward_rule`]): none is
    /// requested, no timer fires one and no answer goes on to one. A pending row may wait as long as a run goes, so a run
    /// without them is a run of the app.
    untried: BTreeSet<usize>,
    /// The state a search starts from where not the empty app's: one a run reached ([`AppOnTheStep::after_run`]).
    from: Option<AppState>,
}

/// What one try of the one step came to.
#[derive(Clone)]
enum Ran {
    Applied(Arc<Applied>),
    Refused,
    /// A generated rule check refused it, for this rule, by its place among the app's.
    BrokeRule(u64),
}

/// What a move the step applied leaves: each row it wrote, and its follow-ons.
struct Applied {
    /// A number no other of these has, to tell it by.
    number: u64,
    written: Vec<(Name, OpaqueId, Arc<Row>)>,
    follow_ons: Vec<Planned<Value>>,
}

impl Applied {
    fn of(moved: &Moved, number: u64) -> Self {
        let mut written = Vec::new();
        for (of_type, id) in moved.written() {
            let Value::Id { id, .. } = id else {
                continue;
            };
            if let Some(fields) = moved.next_records().record(of_type, id) {
                written.push((of_type.clone(), id.clone(), Row::of(fields)));
            }
        }
        Self {
            number,
            written,
            follow_ons: moved.follow_ons().to_vec(),
        }
    }
}

/// What a state holds pending.
type Pending = (Part<Lanes>, Part<Timers>, Part<Vec<AnswerRow>>);
/// A move, as bytes that say all of it.
fn put_move(one_move: &AppMove, out: &mut Vec<u8>) {
    match one_move {
        AppMove::Request {
            set,
            action,
            record,
            input,
        } => {
            out.push(b'q');
            put_name(set, out);
            put_name(action, out);
            put_id(record, out);
            put_fields(input, out);
        }
        AppMove::Deliver { lane, row } => {
            out.push(b'd');
            put_actor(&lane.from, out);
            put_actor(&lane.to, out);
            put_queued(row, out);
        }
        AppMove::Fire { actor, row } => {
            out.push(b'f');
            put_actor(actor, out);
            put_name(&row.timer, out);
            put_id(&row.record, out);
            put_fields(&row.input, out);
            out.push(u8::from(row.arming));
        }
        AppMove::Answer { row, path, input } => {
            out.push(b'w');
            put_answer(row, out);
            put_optional_name(path.as_ref(), out);
            put_fields(input, out);
        }
    }
}

/// What one instance offers of each action, in the app's order.
struct Offered {
    instance: Instance<Pick>,
    actions: Vec<OfferedOfAction>,
    /// Each text the instance gives an input, under which a search names a child (`children_named`).
    texts: BTreeSet<String>,
}

/// What one action is offered on: its type's slots, and each assignment of its inputs on each of them.
struct OfferedOfAction {
    /// Whether a request is offered of it: none of one whose guard refuses every request (`refuses_every`), or that a
    /// search toward one rule leaves untried (`untried`).
    requested: bool,
    records: Vec<OpaqueId>,
    assignments: Vec<Input>,
    moves: Vec<AppMove>,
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
        Self::built(app, &BTreeSet::new(), &Pinned::new(), false)
    }

    /// The first row of each of `records` that a breadth-first walk of the moves this app offers on `instance` meets,
    /// with the first run met that reaches it, the walk stopping once it has met a row of each or after `states` states;
    /// with the states it walked. The rows a plan of the witness pass is pinned to, so what it plans is near a row a run
    /// holds (S-VERIFY-04).
    pub fn first_rows(
        &self,
        instance: &Instance<Pick>,
        records: &BTreeSet<Name>,
        states: u64,
    ) -> (BTreeMap<Name, Reached>, u64) {
        let mut first: BTreeMap<Name, Reached> = BTreeMap::new();
        let walked = self.walk(instance, states, |state, _, run| {
            for (record, rows) in state.records.iter() {
                if first.contains_key(record) || !records.contains(record) {
                    continue;
                }
                if let Some((id, row)) = rows.iter().next() {
                    let (start, moves) = run();
                    first.insert(
                        record.clone(),
                        Reached {
                            row: row.fields.clone(),
                            id: Some(id.clone()),
                            start,
                            moves,
                        },
                    );
                }
            }
            records.iter().all(|record| first.contains_key(record))
        });
        (first, walked)
    }

    /// The row nearest a plan's target that a breadth-first walk of the moves this app offers on `instance` meets
    /// within `states` states: of the rows met, the first that `goal` places lowest, with that place, its record and
    /// the first run met that reaches it, after which a search may go on ([`Self::after_run`]); with the states it
    /// walked. None where `goal` places no row it meets.
    pub fn row_toward(
        &self,
        instance: &Instance<Pick>,
        states: u64,
        goal: impl Fn(&Name, &BTreeMap<Name, Value>) -> Option<usize>,
    ) -> (Option<(usize, Name, Reached)>, u64) {
        let mut nearest: Option<(usize, Name, Reached)> = None;
        let walked = self.walk(instance, states, |state, _, run| {
            for (record, rows) in state.records.iter() {
                for (id, row) in rows {
                    if let Some(place) = goal(record, &row.fields)
                        && nearest.as_ref().is_none_or(|(held, _, _)| place < *held)
                    {
                        let (start, moves) = run();
                        let reached = Reached {
                            row: row.fields.clone(),
                            id: Some(id.clone()),
                            start,
                            moves,
                        };
                        nearest = Some((place, record.clone(), reached));
                    }
                }
            }
            nearest.as_ref().is_some_and(|(place, _, _)| *place == 0)
        });
        (nearest, walked)
    }

    /// The first run a breadth-first walk of the moves this app offers on `instance` takes that ends in a move of the
    /// action at `place` the step takes, within `states` states; with the states it walked.
    pub fn run_ending_in(&self, instance: &Instance<Pick>, place: usize, states: u64) -> (Option<Vec<AppMove>>, u64) {
        let mut found = None;
        let walked = self.walk(instance, states, |_, last, run| {
            if last.is_some_and(|one_move| self.action_of(one_move) == place) {
                found = Some(run().1);
            }
            found.is_some()
        });
        (found, walked)
    }

    /// This app with the actions [`Self::past_budget`] names left untried, as a search past the budget leaves an action
    /// it can't list (S-VERIFY-04): a walk or a search of it within `states` states can list every move the rest offer
    /// at a state, and goes past it.
    pub fn leaving_past(mut self, instance: &Instance<Pick>, states: u64) -> Self {
        let past = self.past_budget(instance, states);
        self.untried.extend(past);
        self.offered = Shared::new(None);
        self
    }

    /// Of the actions that run on `instance`, those whose requests at a state, one for each record of its type and each
    /// assignment of its inputs, are more than `states`, and then the widest of the rest, until the requests of those
    /// left are no more than `states` together: a search that can't hold the moves of one state goes no further.
    fn past_budget(&self, instance: &Instance<Pick>, states: u64) -> BTreeSet<usize> {
        let mut past = BTreeSet::new();
        let mut fitting: Vec<(u64, usize)> = Vec::new();
        for action in (0..self.facts.actions.len()).filter(|&action| self.action_runs_in(action, instance)) {
            let record = self.app().actions.get(action).map(|one| &one.record);
            let records = record
                .and_then(|record| type_index(self.app(), record))
                .map_or(0, |record_type| instance.slots_of(record_type).len());
            let requests = action_assignments(&self.facts, instance, action)
                .and_then(|product| product.checked_mul(u64::try_from(records).ok()?));
            match requests {
                Some(requests) if requests <= states => fitting.push((requests, action)),
                Some(_) | None => {
                    past.insert(action);
                }
            }
        }
        // Widest last, and of two as wide, the later in the app last, so the one left untried first is the same each time.
        fitting.sort_unstable();
        let mut together = fitting
            .iter()
            .fold(0_u64, |sum, (requests, _)| sum.saturating_add(*requests));
        while together > states {
            let Some((requests, action)) = fitting.pop() else { break };
            together = together.saturating_sub(requests);
            past.insert(action);
        }
        past
    }

    /// Whether this app leaves an action untried.
    pub fn leaves_untried(&self) -> bool {
        !self.untried.is_empty()
    }

    /// The places of the actions this run's moves take.
    pub fn actions_in(&self, run: &[AppMove]) -> BTreeSet<usize> {
        run.iter()
            .map(|one_move| self.action_of(one_move))
            .filter(|place| *place < self.app().actions.len())
            .collect()
    }

    /// A breadth-first walk from where this app's searches start, by the moves it offers on `instance` as a search
    /// does, showing `met` each state it starts from, and the state each move the step takes leaves, with that move and
    /// the run to it (its start's place and its moves), until `met` says to stop or it has spent `states`; with what it
    /// spent. It spends as a search does: the states it has met, or the moves it has tried where those are more, so a
    /// walk whose moves come back to states it has met stops where a search would. A state is shown as soon as a move
    /// makes it, so a walk still shows every state the moves of its first state make. Where an action that runs has
    /// more assignments than `states`, it walks nothing, as a search stops on one ([`Self::leaving_past`] leaves them
    /// untried).
    fn walk(
        &self,
        instance: &Instance<Pick>,
        states: u64,
        mut met: impl FnMut(&AppState, Option<&AppMove>, &dyn Fn() -> (usize, Vec<AppMove>)) -> bool,
    ) -> u64 {
        let mut tried = 0_u64;
        let count = |seen: &BTreeSet<Vec<u8>>, tried: u64| u64::try_from(seen.len()).unwrap_or(u64::MAX).max(tried);
        let mut seen = BTreeSet::new();
        if !self.past_budget(instance, states).is_empty() {
            return 0;
        }
        // Each state met: the start it comes from, and the state before it with the move between them.
        let mut links: Vec<(usize, Option<(usize, AppMove)>)> = Vec::new();
        let mut frontier = std::collections::VecDeque::new();
        for (start, state) in self.start(instance).into_iter().enumerate() {
            if met(&state, None, &|| (start, Vec::new())) {
                return count(&seen, tried);
            }
            let mut bytes = Vec::new();
            put_state(&state, &mut bytes);
            if seen.insert(bytes) {
                frontier.push_back((state, links.len()));
                links.push((start, None));
            }
        }
        let mut moves = Vec::new();
        while let Some((state, at)) = frontier.pop_front() {
            if count(&seen, tried) >= states {
                break;
            }
            let start = links.get(at).map_or(0, |(start, _)| *start);
            moves.clear();
            offered_moves(self, instance, &state, &mut moves);
            for one_move in &moves {
                if count(&seen, tried) >= states {
                    break;
                }
                tried = tried.saturating_add(1);
                let mut taken = Taken::none_of(self.facts.branches.len());
                let Some(next) = self.step(&state, one_move, &mut taken) else {
                    continue;
                };
                let run = || {
                    let mut run = run_to(&links, at);
                    run.push(one_move.clone());
                    (start, run)
                };
                if met(&next, Some(one_move), &run) {
                    return count(&seen, tried);
                }
                let mut bytes = Vec::new();
                put_state(&next, &mut bytes);
                if seen.insert(bytes) {
                    frontier.push_back((next, links.len()));
                    links.push((start, Some((at, one_move.clone()))));
                }
            }
        }
        count(&seen, tried)
    }

    /// The app as the vacuity search drives it: each input nothing reads but to copy it where nothing reads it
    /// ([`inputs_nothing_reads`], by its action's record type and name and its own) takes one value, so the search spends its budget on
    /// what can enable a move (decision 153 (2)). The rules' searches try every value. The search works the set out
    /// here, from the app, so its tables are made from nothing but the app (decision 113).
    ///
    /// Its inputs also take what the rules' searches leave out, since a move it never enables is refused as dead: each
    /// member of a set a guard asks an input to be in, and for an option or another sum, each variant with each payload
    /// its type is compared with (the five ports refused on 10 November whose first moves read `or_else(i.n, 0) >= 1`
    /// and `Set(..).contains(i.kind)`).
    pub fn trying_one_value_of(app: App) -> Self {
        let one_value = inputs_nothing_reads(&app);
        Self::built(app, &one_value, &Pinned::new(), true)
    }

    fn built(app: App, one_value: &BTreeSet<(Name, Name, Name)>, pinned: &Pinned, widened: bool) -> Self {
        let outside = Outside::of_a_search();
        let facts = facts_of(&app, &outside.person, one_value, pinned, widened);
        Self {
            read_rules: facts.rules.iter().map(|_| Shared::default()).collect(),
            offered: Shared::new(None),
            runs: (0..working_shards()).map(|_| Shared::default()).collect(),
            tries: (0..working_shards()).map(|_| Shared::default()).collect(),
            after_records: (0..working_shards()).map(|_| Shared::default()).collect(),
            after_pending: (0..working_shards()).map(|_| Shared::default()).collect(),
            met: Met::default(),
            table: TransitionTable::new(app),
            facts,
            outside,
            now: search_time(),
            untried: BTreeSet::new(),
            from: None,
        }
    }

    /// This app with its searches starting from the state this run leaves, each of its moves taken by this app's own
    /// step from the empty app's state, since a state holds what the step that made it worked out of its parts: a run
    /// found from there is a run of the app only after this one, so it counts only once both replay as one. None where
    /// the step refuses a move of it.
    pub fn after_run(mut self, run: &[AppMove]) -> Option<Self> {
        let mut state = AppState::default();
        for one_move in run {
            let mut taken = Taken::none_of(self.facts.branches.len());
            state = self.step(&state, one_move, &mut taken)?;
        }
        self.from = Some(state);
        Some(self)
    }

    /// The app as a search toward one rule of a record drives it, where its rule's searches found no run and its proof
    /// was not accepted: only the actions that could lead to a move of that record are tried, the record's own, each
    /// that sends to one of those, as a message, a make, an intent, a path its outcome goes on to or a timer it arms,
    /// and the first moves of each record type one of them moves, so that a run to a move of the record deep in the app
    /// is not lost among the moves of what no move of it waits on (S-VERIFY-04). It only narrows what a search tries,
    /// so a run it finds is a run of the app, and is kept only where it replays through the whole app's step. None for a
    /// rule of no one record, or where every action could lead to one.
    pub fn toward_rule(app: App, rule: usize) -> Option<Self> {
        let record = match &app.rules.get(rule)?.form {
            RuleForm::SingleRecord { record, .. } | RuleForm::Step { record, .. } => record.clone(),
            RuleForm::CrossRecord { .. }
            | RuleForm::Liveness { .. }
            | RuleForm::RecordLiveness { .. }
            | RuleForm::Policy { .. } => return None,
        };
        let own = of_groups(&app, &BTreeSet::from([record]));
        Self::leading_to_these(app, own, &Pinned::new(), &BTreeSet::new())
    }

    /// The app as a search toward a planned run drives it ([`crate::witness`]): only the actions of the planned actions'
    /// records' groups and those that could lead to one of them are tried, as [`Self::toward_rule`] tries them, since a
    /// planned move may need a row its record's other moves make that its question does not read, as a child; and each
    /// planned input takes only its planned values, or none, which leaves its action untried. A planned action's input
    /// the plan leaves out takes one value: the solver's model of each planned move held whatever it was, so trying its
    /// every class would only multiply the states between the planned moves. It only narrows what a search tries
    /// (S-VERIFY-04). None where every action could lead to one and no input is planned, as the search would be the
    /// app's own.
    pub fn toward_plan(app: App, actions: BTreeSet<usize>, inputs: &Pinned) -> Option<Self> {
        let mut one_value = BTreeSet::new();
        for action in actions.iter().filter_map(|&at| app.actions.get(at)) {
            for (key, _) in caller_keys(&action.input) {
                let one = (action.record.clone(), action.name.clone(), key.clone());
                if !inputs.contains_key(&one) {
                    one_value.insert(one);
                }
            }
        }
        let records = actions
            .iter()
            .filter_map(|&at| app.actions.get(at))
            .map(|action| action.record.clone());
        let own = of_groups(&app, &records.collect());
        Self::leading_to_these(app, own, inputs, &one_value)
    }

    fn leading_to_these(
        app: App,
        actions: BTreeSet<usize>,
        pinned: &Pinned,
        one_value: &BTreeSet<(Name, Name, Name)>,
    ) -> Option<Self> {
        let leads = leading_to(&app, actions);
        let untried: BTreeSet<usize> = (0..app.actions.len()).filter(|place| !leads.contains(place)).collect();
        if untried.is_empty() && pinned.is_empty() && one_value.is_empty() {
            return None;
        }
        let mut toward = Self::built(app, one_value, pinned, false);
        toward.untried = untried;
        Some(toward)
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

    /// What the kernel hands a move in.
    fn server_values(&self, cause: Cause) -> ServerValues {
        self.outside.server_values(&self.now, cause)
    }

    /// One actor's records, as the store would give them to its move.
    fn records_of(&self, state: &AppState, actor: &Actor) -> ActorRecords {
        let mut records = ActorRecords::new();
        for (record, rows) in state.records.iter() {
            if !self.app().same_group(record, &actor.record) {
                continue;
            }
            for (id, fields) in rows {
                if group_id(id) == actor.id {
                    records = records.with_stored(record, id, fields.fields.clone());
                }
            }
        }
        records
    }

    /// Whether the step would refuse this action on this record for where it starts from, which most moves a search
    /// tries end on: a first move on a record that is there, or any other on one that isn't or isn't in a status it
    /// starts from. It says yes only of what `step` refuses, and `step` goes on deciding all the rest, and every refusal
    /// is one to a search. So this costs a search no answer, and `checks/explorer` holds it to the step on every move.
    fn source_refuses(&self, state: &AppState, action: &Action, record: &OpaqueId) -> bool {
        let found = state
            .records
            .get(&action.record)
            .and_then(|rows| rows.get(record))
            .map(|row| &row.fields);
        let Some(declared) = self.app().record(&action.record) else {
            return false;
        };
        let among = |from: &[Name], fields: &BTreeMap<Name, Value>| match fields.get(&declared.status) {
            Some(Value::Sum { variant, .. }) => from.contains(variant),
            // What the step makes of a status it can't read is the step's to say.
            _ => true,
        };
        match &action.sources {
            Sources::Absent | Sources::Imported => found.is_some(),
            Sources::Statuses(from) => found.is_none_or(|fields| !among(from, fields)),
            Sources::Opening(from) => found.is_some_and(|fields| !among(from, fields)),
        }
    }

    /// Whether the step itself refuses this request, however it starts, for what holds `source_refuses` to it.
    pub fn step_refuses(
        &self,
        state: &AppState,
        action: (&Name, &Name),
        record: &OpaqueId,
        input: &BTreeMap<Name, Value>,
    ) -> bool {
        matches!(
            self.run_step(state, action, record, input, (Cause::Request, None)),
            Ran::Refused
        )
    }

    /// Whether a request is refused for where it starts from, before the step is asked.
    /// An action is named by its record type and its name (S-IR-05).
    pub fn refused_at_its_source(&self, state: &AppState, (set, action): (&Name, &Name), record: &OpaqueId) -> bool {
        self.app()
            .action(set, action)
            .is_some_and(|declared| self.source_refuses(state, declared, record))
    }

    /// The one step, on the records of the move's actor, for the action at this place. What a try came to depends only
    /// on the records, which their part's number says, and on the move, so it is kept under those.
    fn run(
        &self,
        state: &AppState,
        place: Option<usize>,
        record: &OpaqueId,
        input: &BTreeMap<Name, Value>,
        (cause, sent_by): (Cause, Option<Sender<'_>>),
    ) -> Ran {
        let Some(place) = place else {
            return Ran::Refused;
        };
        let Some(declared) = self.app().actions.get(place) else {
            return Ran::Refused;
        };
        if self.source_refuses(state, declared, record) {
            return Ran::Refused;
        }
        let mut key = Vec::new();
        with_room(&mut key, move_key_room());
        key.push(cause_tag(cause));
        key.extend_from_slice(&state.records.number(&self.met).to_le_bytes());
        key.extend_from_slice(&u64::try_from(place).unwrap_or(u64::MAX).to_le_bytes());
        put_id(record, &mut key);
        put_fields(input, &mut key);
        put_sender(sent_by, &mut key);
        if let Some(ran) = kept_under(&self.tries, &key) {
            return ran;
        }
        let ran = self.run_step(
            state,
            (&declared.record, &declared.name),
            record,
            input,
            (cause, sent_by),
        );
        keep_under(&self.tries, &key, ran.clone(), working_kept());
        ran
    }

    /// What the step says of this move. The step reads the move and the records of its own actor and nothing else, and
    /// every move has one time and one principal, so what it said of them once it says each time, in whatever state the
    /// rest of the app is. A state differs from the next in little, so most moves a search tries it has seen before.
    fn run_step(
        &self,
        state: &AppState,
        (set, action): (&Name, &Name),
        record: &OpaqueId,
        input: &BTreeMap<Name, Value>,
        (cause, sent_by): (Cause, Option<Sender<'_>>),
    ) -> Ran {
        let Some(declared) = self.app().action(set, action) else {
            return Ran::Refused;
        };
        let actor = self.actor_of(&declared.record, record);
        let mut key = Vec::new();
        with_room(&mut key, state.records.plain_bytes().len());
        key.push(cause_tag(cause));
        put_name(set, &mut key);
        put_name(action, &mut key);
        put_id(record, &mut key);
        put_fields(input, &mut key);
        put_sender(sent_by, &mut key);
        for (of_type, rows) in state.records.iter() {
            if self.app().same_group(of_type, &actor.record) {
                put_name(of_type, &mut key);
                let of_this_actor = || rows.iter().filter(|(id, _)| group_id(id) == actor.id);
                put_count(of_this_actor().count(), &mut key);
                for (id, row) in of_this_actor() {
                    put_id(id, &mut key);
                    key.extend_from_slice(&row.bytes);
                }
            }
        }
        if let Some(ran) = kept_under(&self.runs, &key) {
            return ran;
        }
        let ran = self.run_fresh(state, declared, (action, record, input), (cause, sent_by));
        keep_under(&self.runs, &key, ran.clone(), working_kept());
        ran
    }

    /// The one step itself.
    fn run_fresh(
        &self,
        state: &AppState,
        declared: &Action,
        (action, record, input): (&Name, &OpaqueId, &BTreeMap<Name, Value>),
        (cause, sent_by): (Cause, Option<Sender<'_>>),
    ) -> Ran {
        let request: Vec<(String, Value)> = input
            .iter()
            .map(|(key, value)| (key.as_str().to_string(), value.clone()))
            .collect();
        let Ok(input) = declared.input.check_request(&request, &self.server_values(cause)) else {
            return Ran::Refused;
        };
        // The kernel refuses an import whose times are out of order before its step (`move_of`), so a search that tried
        // one would meet a history no record can have.
        if declared.sources == Sources::Imported && input.imported_times_in_order(&self.now).is_err() {
            return Ran::Refused;
        }
        let actor = self.actor_of(&declared.record, record);
        let one = Move {
            set: declared.record.clone(),
            action: action.clone(),
            record: record.clone(),
            input,
            now: self.now.clone(),
            principal: self.outside.person.clone(),
            cause,
        };
        // A delivered message's move reads the record that sent it, as the kernel hands it (decision 191 (j)).
        let records = self.records_of(state, &actor);
        let outcome = match sent_by {
            Some((of_type, id)) => {
                let sender = id_value(of_type, id.clone());
                step_on_message(&self.table, &records, &one, &sender)
            }
            None => step(&self.table, &records, &one),
        };
        match outcome {
            StepOutcome::Applied(moved) => Ran::Applied(Arc::new(Applied::of(&moved, self.met.next_number()))),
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

    /// What a move leaves of records. Most moves come to rows a search has seen on records it has seen, so this is
    /// worked out once for each.
    fn records_after(&self, records: &Part<Records>, moved: &Arc<Applied>) -> Part<Records> {
        let mut key = records.number(&self.met).to_le_bytes().to_vec();
        key.extend_from_slice(&moved.number.to_le_bytes());
        if let Some(after) = kept_under(&self.after_records, &key) {
            return after;
        }
        let mut after = records.clone();
        for (of_type, id, fields) in &moved.written {
            let rows = after.write().entry(of_type.clone()).or_default();
            rows.insert(id.clone(), Arc::clone(fields));
        }
        let after = after.first_met(&self.met).clone();
        keep_under(&self.after_records, &key, after.clone(), working_kept());
        after
    }

    /// What a move leaves pending, worked out once for what was pending before it, what it did, and the little of the
    /// records it reads: whether a refused make if missing finds its record there, and for a move that makes a minted
    /// record the records themselves, which its stand-in reads. A search makes few of these for all the states it
    /// reaches, since what most moves change of them doesn't depend on the records.
    fn pending_after(&self, state: &AppState, one_move: &AppMove, ran: Option<&Ran>) -> Option<Pending> {
        let mut key = Vec::new();
        with_room(&mut key, state.lanes.plain_bytes().len());
        key.extend_from_slice(&state.lanes.number(&self.met).to_le_bytes());
        key.extend_from_slice(&state.timers.number(&self.met).to_le_bytes());
        key.extend_from_slice(&state.answers.number(&self.met).to_le_bytes());
        match ran {
            Some(Ran::Applied(moved)) => {
                key.push(b'a');
                key.extend_from_slice(&moved.number.to_le_bytes());
                // A minted make's stand-in is read from what the state names, its records among them, so what such a
                // move leaves pending is kept under them too: a state with other records gets its own (`minted_stand_in`).
                if moved
                    .follow_ons
                    .iter()
                    .any(|one| matches!(one, Planned::MakeMinted { .. }))
                {
                    key.push(b'm');
                    key.extend_from_slice(&state.records.number(&self.met).to_le_bytes());
                }
            }
            Some(Ran::Refused) => {
                key.push(b'r');
                // A refused make if missing goes back by its applied path when its record is there, which is read of the
                // records, so the key holds that answer too (`finds_its_record`).
                if let AppMove::Deliver { row, .. } = one_move {
                    key.push(u8::from(self.finds_its_record(state, row)));
                }
            }
            Some(Ran::BrokeRule(_)) => key.push(b'b'),
            None => key.push(b'n'),
        }
        put_move(one_move, &mut key);
        if let Some(after) = kept_under(&self.after_pending, &key) {
            return after;
        }
        let after = self
            .work_out_pending(state, one_move, ran)
            .map(|(lanes, timers, answers)| {
                (
                    lanes.first_met(&self.met).clone(),
                    timers.first_met(&self.met).clone(),
                    answers.first_met(&self.met).clone(),
                )
            });
        keep_under(&self.after_pending, &key, after.clone(), working_kept());
        after
    }

    fn work_out_pending(&self, state: &AppState, one_move: &AppMove, ran: Option<&Ran>) -> Option<Pending> {
        let mut next = state.clone();
        match one_move {
            AppMove::Request {
                set, action, record, ..
            } => {
                if let Some(Ran::Applied(moved)) = ran {
                    self.plan_rows(&mut next, moved, (set, action), record, Delivered::Nothing);
                }
            }
            AppMove::Deliver { lane, row } => {
                let lanes = next.lanes.write();
                let rows = lanes.get_mut(lane)?;
                let oldest = rows.iter().position(|pending| pending == row)?;
                rows.remove(oldest);
                if rows.is_empty() {
                    lanes.remove(lane);
                }
                match ran {
                    Some(Ran::Applied(moved)) => {
                        let action = (&row.set, &row.action);
                        self.plan_rows(&mut next, moved, action, &row.record, Delivered::Queued(row));
                        self.go_back(&mut next, lane, row, row.on_applied.as_ref());
                    }
                    Some(Ran::Refused) => {
                        let path = if self.finds_its_record(state, row) {
                            row.on_applied.as_ref()
                        } else {
                            row.on_refused.as_ref()
                        };
                        self.go_back(&mut next, lane, row, path);
                    }
                    Some(Ran::BrokeRule(_)) | None => {}
                }
            }
            AppMove::Fire { actor, row } => {
                let key = (actor.clone(), row.timer.clone());
                if next.timers.write().remove(&key).as_ref() != Some(row) {
                    return None;
                }
                if let Some(Ran::Applied(moved)) = ran {
                    let timer = self.app().timer(&row.timer)?;
                    let fires = (&timer.record, &timer.fires);
                    self.plan_rows(&mut next, moved, fires, &row.record, Delivered::Fire(row));
                }
            }
            AppMove::Answer { row, path, .. } => {
                let waiting = next.answers.iter().position(|pending| pending == row)?;
                next.answers.write().remove(waiting);
                if let (Some(Ran::Applied(moved)), Some(path)) = (ran, path) {
                    self.plan_rows(&mut next, moved, (&row.set, path), &row.record, Delivered::Nothing);
                }
            }
        }
        Some((next.lanes, next.timers, next.answers))
    }

    /// Each follow-on of a move, as a row of its own.
    fn plan_rows(
        &self,
        state: &mut AppState,
        moved: &Applied,
        action: (&Name, &Name),
        record: &OpaqueId,
        delivered: Delivered<'_>,
    ) {
        let actor = self.actor_of(action.0, record);
        for follow_on in &moved.follow_ons {
            self.add_row(state, follow_on, action, record, &actor, delivered);
        }
    }

    fn add_row(
        &self,
        state: &mut AppState,
        follow_on: &Planned<Value>,
        (actor_type, action): (&Name, &Name),
        record: &OpaqueId,
        actor: &Actor,
        delivered: Delivered<'_>,
    ) {
        // `actor_type` is the type of the record whose move this is, which a message or a make names to its receiver as
        // its sender, and whose actions its paths and an intent on its own record are (S-IR-05).
        match follow_on {
            Planned::Intent {
                action: target,
                on,
                input,
            } => {
                let (on_type, on_id) = match on {
                    Some((child, Value::Id { id, .. })) => (child.clone(), id.clone()),
                    Some(_) | None => (actor_type.clone(), record.clone()),
                };
                let row = QueuedRow {
                    action: target.clone(),
                    set: on_type,
                    record: on_id,
                    input: input.clone(),
                    cause: Cause::IntentDelivery,
                    sender: record.clone(),
                    sent_by: None,
                    on_applied: None,
                    on_refused: None,
                    if_missing: false,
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
                // What is no id reaches no record, and the receiver refuses it. An id is of the type whose action the
                // message's move is (S-IR-05).
                let (receiver, to_id) = if let Value::Id { record: of, id } = to {
                    (of.clone(), id.clone())
                } else {
                    (actor_type.clone(), OpaqueId::new(format!("{to:?}")))
                };
                let lane = Lane {
                    from: actor.clone(),
                    to: self.actor_of(&receiver, &to_id),
                };
                let row = QueuedRow {
                    action: target.clone(),
                    set: receiver,
                    record: to_id,
                    input: input.clone(),
                    cause: Cause::Message,
                    sender: record.clone(),
                    sent_by: Some(actor_type.clone()),
                    on_applied: paths.applied.clone(),
                    on_refused: paths.refused.clone(),
                    if_missing: false,
                    arming: false,
                };
                push_queued(state, lane, row, delivered);
            }
            // A make is a message to the actor its type and id name, whoever sends it, as the kernel sends it. One whose
            // id the kernel mints goes to the type it names, under its sender's stand-in, which nothing in this state
            // names, as a minted id is a digest of what keys that make (decisions 174 and 191 (p); the made-records
            // model's `a_minted_make_is_never_turned_back`).
            Planned::Make {
                action: target,
                input,
                paths,
                if_missing,
                ..
            }
            | Planned::MakeMinted {
                action: target,
                input,
                paths,
                if_missing,
                ..
            } => {
                // A make's id is typed, so it names the type it makes; a minted one goes to the type the make names
                // (S-IR-05, decision 191 (o); decision 191 (p)).
                let (receiver, to_id) = if let Planned::MakeMinted { record: made, .. } = follow_on {
                    (made.clone(), minted_stand_in(state, actor_type, record))
                } else if let Planned::Make {
                    to: Value::Id { record: of, id },
                    ..
                } = follow_on
                {
                    (of.clone(), id.clone())
                } else {
                    (actor_type.clone(), OpaqueId::new(format!("{follow_on:?}")))
                };
                let lane = Lane {
                    from: actor.clone(),
                    to: self.actor_of(&receiver, &to_id),
                };
                let row = QueuedRow {
                    action: target.clone(),
                    set: receiver,
                    record: to_id,
                    input: input.clone(),
                    cause: Cause::Message,
                    sender: record.clone(),
                    sent_by: Some(actor_type.clone()),
                    on_applied: paths.applied.clone(),
                    on_refused: paths.refused.clone(),
                    if_missing: *if_missing,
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
                state.timers.write().insert((actor.clone(), timer.clone()), row);
            }
            Planned::CancelTimer { timer } => {
                state.timers.write().remove(&(actor.clone(), timer.clone()));
            }
            Planned::OutsideCall { paths, .. } => {
                let answers = state.answers.write();
                answers.push(answer_row((actor_type, action), record, Cause::EffectAnswer, paths));
                answers.sort();
            }
            Planned::ModuleCall { paths, .. } => {
                let answers = state.answers.write();
                answers.push(module_answer_row((actor_type, action), record, paths));
                answers.sort();
            }
            Planned::ToOtherApp { paths, .. } | Planned::Grant { paths, .. } => {
                let answers = state.answers.write();
                answers.push(answer_row((actor_type, action), record, Cause::Message, paths));
                answers.sort();
            }
            // The kernel makes this beside what a step leaves, and no step this walks plans one.
            Planned::GiveUp { .. } => {}
        }
    }

    /// Whether this row is a make if missing that finds the record it names there, which the step refuses as it refuses
    /// any first move there, and which goes back by its applied path.
    fn finds_its_record(&self, state: &AppState, row: &QueuedRow) -> bool {
        row.if_missing
            && state
                .records
                .get(&row.set)
                .is_some_and(|rows| rows.get(&row.record).is_some())
    }

    /// An outcome's own move, on the sender's record and behind whatever else the receiver sent it.
    fn go_back(&self, next: &mut AppState, lane: &Lane, row: &QueuedRow, path: Option<&Name>) {
        // A path is an action of the sender's own record type, and only a record's message or make has a sender.
        let (Some(path), Some(sender_type)) = (path, &row.sent_by) else {
            return;
        };
        let back = QueuedRow {
            action: path.clone(),
            set: sender_type.clone(),
            record: row.sender.clone(),
            input: BTreeMap::new(),
            cause: Cause::Message,
            sender: row.record.clone(),
            sent_by: None,
            on_applied: None,
            on_refused: None,
            if_missing: false,
            arming: false,
        };
        let lane = Lane {
            from: lane.to.clone(),
            to: lane.from.clone(),
        };
        push_queued(next, lane, back, Delivered::Nothing);
    }

    /// The place of the action of this record type with this name among the app's, if it has one (S-IR-05).
    fn place_of(&self, (set, action): (&Name, &Name)) -> Option<usize> {
        let named = |declared: &Action| declared.record == *set && declared.name == *action;
        self.app().actions.iter().position(named)
    }

    fn action_place(&self, action: (&Name, &Name)) -> usize {
        self.place_of(action).unwrap_or(usize::MAX)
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

    /// What this instance offers of each action, whatever the state, worked out once for the instance a search is on.
    fn offered_on(&self, instance: &Instance<Pick>) -> Arc<Offered> {
        let kept = self
            .offered
            .with(|kept| kept.as_ref().filter(|one| one.instance == *instance).map(Arc::clone));
        if let Some(offered) = kept {
            return offered;
        }
        let mut actions = Vec::new();
        for (place, action) in self.app().actions.iter().enumerate() {
            let slots = type_index(self.app(), &action.record).map(|record_type| instance.slots_of(record_type));
            let records: Vec<OpaqueId> = slots.into_iter().flatten().map(slot_id).collect();
            // A request is offered only of an action one may run and the search tries, so only such an action's inputs
            // are assigned here: an answer's are assigned as it comes (`answer_inputs`).
            let requested = !refuses_every(action, Cause::Request) && !self.untried.contains(&place);
            let assignments = if records.is_empty() || !requested {
                Vec::new()
            } else {
                self.assignments(instance, action, place)
                    .into_iter()
                    .map(Arc::new)
                    .collect()
            };
            let mut moves = Vec::new();
            for record in records.iter().filter(|_| requested) {
                for input in &assignments {
                    moves.push(AppMove::Request {
                        set: action.record.clone(),
                        action: action.name.clone(),
                        record: record.clone(),
                        input: input.clone(),
                    });
                }
            }
            actions.push(OfferedOfAction {
                requested,
                records,
                assignments,
                moves,
            });
        }
        let picks = instance.inputs.iter().flat_map(|input| input.values.iter());
        let texts = picks.filter_map(|pick| match pick {
            Pick::Value(Value::Text(text)) => Some(text.as_str().to_string()),
            Pick::Value(_) | Pick::Slot(_) => None,
        });
        let offered = Arc::new(Offered {
            instance: instance.clone(),
            actions,
            // One fresh part beside them, so an absent child is tried where the instance gives no text.
            texts: texts.chain([FRESH_TEXT.to_string()]).collect(),
        });
        self.offered.with(|kept| *kept = Some(Arc::clone(&offered)));
        offered
    }

    /// What an answer may carry on its path: the values this instance gives that action's inputs, as a request's
    /// are, so that what the report prints is what runs (S-VERIFY-04). An input with no value to try still has its
    /// outcome come, and the path refuses it.
    fn answer_inputs(&self, instance: &Instance<Pick>, (set, path): (&Name, &Name)) -> Vec<BTreeMap<Name, Value>> {
        let Some(action) = self.app().action(set, path) else {
            return vec![BTreeMap::new()];
        };
        let assignments = self.assignments(instance, action, self.action_place((set, path)));
        if assignments.is_empty() {
            return vec![BTreeMap::new()];
        }
        assignments
    }
}

/// An action's assignments in this state, where a key names a child, or `None` where none does. Such a key holds its
/// parent's slot; it takes instead each id a caller could give it: a child under that parent at each text the search
/// tries, absent or not, and each child of its type a record or a field of this state holds (S-IR-05, S-WORK-12).
fn children_named(
    app: &App,
    action: &Action,
    (assignments, texts): (&[Input], &BTreeSet<String>),
    state: &AppState,
) -> Option<Vec<Input>> {
    let mut all: Option<Vec<BTreeMap<Name, Value>>> = None;
    for (key, (record, _)) in caller_keys(&action.input).filter_map(|(key, ty)| Some((key, child_type(app, ty)?))) {
        let all = all.get_or_insert_with(|| assignments.iter().map(|input| (**input).clone()).collect());
        let mut ids: BTreeSet<OpaqueId> = BTreeSet::new();
        let parents = all.iter().filter_map(|one| one.get(key));
        for parent in parents.filter_map(|one| if let Value::Id { id, .. } = one { Some(id) } else { None }) {
            ids.extend(texts.iter().map(|text| OpaqueId::of_child(parent, text)));
        }
        for (of_type, rows) in state.records.iter() {
            ids.extend(rows.keys().filter(|_| of_type == record).cloned());
            let mut held = Vec::new();
            for field in rows.values().flat_map(|row| row.fields.values()) {
                ids_held(field, DepthLeft::of(RECURSION), &mut held);
            }
            let of_its_type = held.into_iter().filter(|(of, _)| *of == record);
            ids.extend(of_its_type.map(|(_, id)| id.clone()));
        }
        let ids: Vec<Value> = ids.into_iter().map(|id| id_value(record, id)).collect();
        let mut named = extended(all, key, &ids);
        named.sort();
        named.dedup();
        *all = named;
    }
    all.map(|all| all.into_iter().map(Arc::new).collect())
}

/// Each record's id a value holds, as deep as it goes, with its record's type, which its caller picks by. `Value::Id` is
/// the one case that holds a record's id, as `Value`'s definition says, so a new case that holds one must be named here.
fn ids_held<'v>(value: &'v Value, depth: DepthLeft, ids: &mut Vec<(&'v Name, &'v OpaqueId)>) {
    let Ok(below) = depth.deeper() else { return };
    if let Value::Id { record, id } = value {
        ids.push((record, id));
    }
    for part in value.parts() {
        ids_held(part, below.child(), ids);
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

fn answer_row((set, action): (&Name, &Name), record: &OpaqueId, cause: Cause, paths: &OutcomePaths) -> AnswerRow {
    let mut named: Vec<Name> = paths.named().cloned().collect();
    let may_end_here = [&paths.applied, &paths.failed, &paths.unknown, &paths.refused]
        .iter()
        .any(|path| path.is_none());
    named.sort();
    named.dedup();
    AnswerRow {
        maker: action.clone(),
        set: set.clone(),
        record: record.clone(),
        cause,
        paths: named,
        may_end_here,
    }
}

/// A module call's answer row: every candidate of every outcome is a move its answer may take, and an outcome with no
/// candidate may end it here (S-MODULE-06).
fn module_answer_row((set, action): (&Name, &Name), record: &OpaqueId, paths: &ModulePaths) -> AnswerRow {
    let mut named: Vec<Name> = paths.named().cloned().collect();
    let may_end_here = [&paths.applied, &paths.failed, &paths.unknown, &paths.refused]
        .iter()
        .any(|candidates| candidates.is_empty());
    named.sort();
    named.dedup();
    AnswerRow {
        maker: action.clone(),
        set: set.clone(),
        record: record.clone(),
        cause: Cause::ModuleAnswer,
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
    state.lanes.write().entry(lane).or_default().push(row);
}

impl ExploreStep for AppOnTheStep {
    type State = AppState;
    type Move = AppMove;
    type Value = Pick;

    fn facts(&self) -> AppFacts<Pick> {
        self.facts.clone()
    }

    fn start(&self, _: &Instance<Pick>) -> Vec<AppState> {
        vec![self.from.clone().unwrap_or_default()]
    }

    fn app_moves(&self, instance: &Instance<Pick>, state: &AppState, moves: &mut Vec<AppMove>) {
        let offered = self.offered_on(instance);
        for (action, one) in self.app().actions.iter().zip(&offered.actions) {
            if !one.requested {
                continue;
            }
            // A child's id is made of its parent's, so its records are those its parent's moves made, and an input that
            // names one takes what this state gives it.
            let stored = state.records.get(&action.record).into_iter().flat_map(BTreeMap::keys);
            let mut records: Vec<&OpaqueId> = stored.filter(|id| !one.records.contains(id)).collect();
            let widened = children_named(self.app(), action, (&one.assignments, &offered.texts), state);
            // Where a key names a child, its slots' moves are offered with what this state gives it; if not, as the
            // instance gave them.
            records.extend(widened.iter().flat_map(|_| &one.records));
            moves.extend(one.moves.iter().filter(|_| widened.is_none()).cloned());
            for record in records {
                for input in widened.as_ref().unwrap_or(&one.assignments) {
                    moves.push(AppMove::Request {
                        set: action.record.clone(),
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
        for ((actor, _), row) in state.timers.iter() {
            let fires = self
                .app()
                .timer(&row.timer)
                .map(|timer| self.place_of((&timer.record, &timer.fires)));
            if fires.flatten().is_some_and(|place| self.untried.contains(&place)) {
                continue;
            }
            let delivers = AppMove::Fire {
                actor: actor.clone(),
                row: row.clone(),
            };
            rows.push(row_of(FollowOn::Timer, 0, delivers));
        }
        for row in state.answers.iter() {
            let tried = |path: &&Name| {
                self.place_of((&row.set, path))
                    .is_none_or(|place| !self.untried.contains(&place))
            };
            for path in row.paths.iter().filter(tried) {
                for input in self.answer_inputs(instance, (&row.set, path)) {
                    let delivers = AppMove::Answer {
                        row: row.clone(),
                        path: Some(path.clone()),
                        input: Arc::new(input),
                    };
                    rows.push(row_of(FollowOn::Answer, 0, delivers));
                }
            }
            if row.may_end_here {
                let delivers = AppMove::Answer {
                    row: row.clone(),
                    path: None,
                    input: Input::default(),
                };
                rows.push(row_of(FollowOn::Answer, 0, delivers));
            }
        }
    }

    /// The action's name as the app declares it, from the list its facts' labels are made of (`action_label`), so that
    /// a label is only ever printed.
    fn action_name(&self, action: usize) -> Option<Name> {
        self.app().actions.get(action).map(|one| one.name.clone())
    }

    fn action_runs_in(&self, action: usize, instance: &Instance<Pick>) -> bool {
        if self.untried.contains(&action) {
            return false;
        }
        let record = self.app().actions.get(action).map(|action| &action.record);
        let record_type = record.and_then(|record| type_index(self.app(), record));
        record_type.is_some_and(|record_type| !instance.slots_of(record_type).is_empty())
    }

    fn step(&self, state: &AppState, one_move: &AppMove, taken: &mut Taken) -> Option<AppState> {
        // What ran and what it was: a request runs on what is there, and a delivery, a fire and an answer only if what
        // it delivers is still pending.
        let (acted, ran) = match one_move {
            AppMove::Request {
                set,
                action,
                record,
                input,
            } => {
                let place = self.place_of((set, action));
                (
                    Some(place),
                    Some(self.run(state, place, record, input, (Cause::Request, None))),
                )
            }
            AppMove::Deliver { lane, row } => {
                if !state.lanes.get(lane).is_some_and(|rows| rows.contains(row)) {
                    return None;
                }
                let place = self.place_of((&row.set, &row.action));
                // An intent runs as a move of its sender's actor, so one that names another group's record is refused,
                // as the kernel refuses it (S-IR-02, S-READ-01).
                let elsewhere = row.cause == Cause::IntentDelivery && group_id(&row.record) != lane.to.id;
                let ran = || self.run(state, place, &row.record, &row.input, (row.cause, row.sent_by()));
                (Some(place), Some(if elsewhere { Ran::Refused } else { ran() }))
            }
            AppMove::Fire { actor, row } => {
                if state.timers.get(&(actor.clone(), row.timer.clone())) != Some(row) {
                    return None;
                }
                let timer = self.app().timer(&row.timer)?;
                let place = self.place_of((&timer.record, &timer.fires));
                (
                    Some(place),
                    Some(self.run(state, place, &row.record, &row.input, (Cause::TimerFire, None))),
                )
            }
            AppMove::Answer { row, path, input } => {
                if !state.answers.contains(row) {
                    return None;
                }
                match path {
                    Some(path) => {
                        let place = self.place_of((&row.set, path));
                        (
                            Some(place),
                            Some(self.run(state, place, &row.record, input, (row.cause, None))),
                        )
                    }
                    None => (None, None),
                }
            }
        };
        match (&ran, acted) {
            (Some(Ran::Applied(_)), Some(place)) => mark_at(taken, place, true),
            (Some(Ran::BrokeRule(_)), Some(place)) => mark_at(taken, place, false),
            (Some(Ran::Refused), Some(place)) => {
                mark_at(taken, place, false);
                match one_move {
                    // A refused request changes nothing, and most moves a search tries are that.
                    AppMove::Request { .. } => return None,
                    AppMove::Deliver { row, .. } => {
                        taken.refuse_action();
                        // A send with no path for a refusal claims there will be none (S-WORK-12). A make if missing
                        // that finds its record there was not refused what it asked for.
                        if row.on_refused.is_none() && !self.finds_its_record(state, row) {
                            taken.refuse_send();
                        }
                    }
                    AppMove::Fire { .. } | AppMove::Answer { .. } => taken.refuse_action(),
                }
            }
            _ => {}
        }
        let records = match &ran {
            Some(Ran::Applied(moved)) => self.records_after(&state.records, moved),
            _ => state.records.clone(),
        };
        let (lanes, timers, answers) = self.pending_after(state, one_move, ran.as_ref())?;
        let broke = match ran {
            Some(Ran::BrokeRule(rule)) => Some(rule),
            _ => None,
        };
        Some(AppState {
            records,
            lanes,
            timers,
            answers,
            broke,
        })
    }

    fn action_of(&self, one_move: &AppMove) -> usize {
        match one_move {
            AppMove::Request { set, action, .. }
            | AppMove::Deliver {
                row: QueuedRow { set, action, .. },
                ..
            } => self.action_place((set, action)),
            AppMove::Fire { row, .. } => {
                let fires = self
                    .app()
                    .timer(&row.timer)
                    .map(|timer| self.action_place((&timer.record, &timer.fires)));
                fires.unwrap_or(usize::MAX)
            }
            AppMove::Answer { row, path, .. } => self.action_place((&row.set, path.as_ref().unwrap_or(&row.maker))),
        }
    }

    fn rule_at(&self, rule: usize, state: &AppState) -> RuleAt {
        if state.broke == Some(place_number(rule)) {
            return RuleAt::Broken;
        }
        // What a rule reads is the records alone, and every move has one time and one principal, so what it says of
        // one set of records it says of each state that holds them. Most states of a search differ only in what is
        // pending, and reading a rule costs far more than looking this up.
        let Some(kept) = self.read_rules.get(rule) else {
            return self.rule_on_records(rule, state);
        };
        let key = state.records.plain_bytes();
        if let Some(said) = kept.with(|read| read.get(key).copied()) {
            return said;
        }
        let said = self.rule_on_records(rule, state);
        kept.with(|read| read.insert(key, said, working_kept()));
        said
    }

    fn encode(&self, state: &AppState, renaming: &Renaming, bytes: &mut Vec<u8>) {
        if renaming.leaves_every_slot() {
            put_state(state, bytes);
        } else {
            put_state_renamed(&self.met, state, renaming, bytes);
        }
    }
    fn decode(&self, bytes: &[u8]) -> Option<AppState> {
        let mut reader = Reader { bytes, met: &self.met };
        let state = read_state(&mut reader)?;
        reader.bytes.is_empty().then_some(state)
    }

    fn rename_move(&self, one_move: &AppMove, renaming: &Renaming) -> AppMove {
        match one_move {
            AppMove::Request {
                set,
                action,
                record,
                input,
            } => AppMove::Request {
                set: set.clone(),
                action: action.clone(),
                record: renamed_id(record, renaming),
                input: Arc::new(renamed_input(input, renaming)),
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
                input: Arc::new(renamed_input(input, renaming)),
            },
        }
    }
}

impl AppOnTheStep {
    /// What a rule says of a state's records.
    fn rule_on_records(&self, rule: usize, state: &AppState) -> RuleAt {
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
                for (id, row) in rows {
                    let (this, id) = this_and_id(record, id, row);
                    all_hold = all_hold && self.reads_true(holds, &tables, Some((&this, &id)));
                }
                safe(all_hold)
            }
            RuleForm::CrossRecord { holds } => safe(reads(holds)),
            // It speaks of one move, so all that a state can say is whether its check refused the last one.
            RuleForm::Step { .. } => RuleAt::Holds,
            // It reads no record, so no state of them can change whether it holds.
            RuleForm::Policy { .. } => RuleAt::Holds,
            RuleForm::Liveness { when, leads_to } => asks(|| reads(leads_to), || reads(when)),
            // Read on the one record of its type a state holds. No record is ever removed, so the states of a run that
            // each hold one hold the same one, and a run the search reports is one in which that record waits for good.
            // A state that holds two is read as answered, so no run passes through it: the search follows one record.
            RuleForm::RecordLiveness { record, when, leads_to } => {
                let mut rows = state.records.get(record).into_iter().flatten();
                let (Some((id, row)), None) = (rows.next(), rows.next()) else {
                    return RuleAt::Answered;
                };
                let (this, id) = this_and_id(record, id, row);
                let reads = |expr: &Expr| self.reads_true(expr, &tables, Some((&this, &id)));
                asks(|| reads(leads_to), || reads(when))
            }
        }
    }

    /// Every actor's records as one set of tables, for what reads across them, with a table for each type.
    fn tables_of(&self, state: &AppState) -> Tables<Value> {
        let mut tables = Tables::new();
        for declared in &self.app().records {
            let mut rows = BTreeMap::new();
            for (id, row) in state.records.get(&declared.name).into_iter().flatten() {
                let (this, id) = this_and_id(&declared.name, id, row);
                rows.insert(id, this);
            }
            tables.insert(declared.name.clone(), Value::Map(rows.into()));
        }
        tables
    }

    /// A rule's expression on these tables. What can't be read is not true.
    fn reads_true(&self, expr: &Expr, tables: &Tables<Value>, this: Option<(&Value, &Value)>) -> bool {
        rule_reads_true(&self.table, expr, tables, this, &self.now, &self.outside.person)
    }
}

// ---- a state's bytes ----

/// A count, in as few bytes as it needs, seven bits to a byte, the high ones first and each byte but the last with its
/// top bit set. It has one form, so that one state has one set of bytes, and stored states are the search's memory.
fn put_count(count: usize, out: &mut Vec<u8>) {
    let start = out.len();
    let mut left = place_number(count);
    out.push(u8::try_from(left & 0x7f).unwrap_or(0));
    left >>= 7;
    while left != 0 {
        out.push(u8::try_from(left & 0x7f).unwrap_or(0) | 0x80);
        left >>= 7;
    }
    if let Some(written) = out.get_mut(start..) {
        written.reverse();
    }
}

/// Room for this many bytes, if there is any: a list with none still grows as it is written.
/// The room a move's key starts with (`MOVE_KEY_ROOM`).
fn move_key_room() -> usize {
    usize::try_from(MOVE_KEY_ROOM.value().0).unwrap_or(0)
}

/// The room a part's bytes start with (`PART_BYTES_ROOM`).
fn part_bytes_room() -> usize {
    usize::try_from(PART_BYTES_ROOM.value().0).unwrap_or(0)
}

/// Marks the branch of the action at this place: applied, or refused. A move of no action marks none.
fn mark_at(taken: &mut Taken, place: Option<usize>, applied: bool) {
    if let Some(place) = place {
        let branch = place.saturating_mul(2).saturating_add(usize::from(!applied));
        taken.mark(branch);
    }
}

fn with_room(out: &mut Vec<u8>, bytes: usize) {
    if out.try_reserve(bytes).is_err() {
        out.shrink_to_fit();
    }
}

fn put_piece(piece: &[u8], out: &mut Vec<u8>) {
    put_count(piece.len(), out);
    out.extend_from_slice(piece);
}

fn put_name(name: &Name, out: &mut Vec<u8>) {
    put_piece(name.as_str().as_bytes(), out);
}

fn put_id(id: &OpaqueId, out: &mut Vec<u8>) {
    put_piece(id.as_bytes(), out);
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
        CallerKind::Hook => b'f',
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
        Value::Bytes(bytes) => tag_and_piece(b'p', bytes, out),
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
    put_name(&row.set, out);
    put_id(&row.record, out);
    put_fields(&row.input, out);
    out.push(cause_tag(row.cause));
    put_id(&row.sender, out);
    put_optional_name(row.sent_by.as_ref(), out);
    put_optional_name(row.on_applied.as_ref(), out);
    put_optional_name(row.on_refused.as_ref(), out);
    out.push(u8::from(row.if_missing));
    out.push(u8::from(row.arming));
}

fn put_answer(row: &AnswerRow, out: &mut Vec<u8>) {
    put_name(&row.maker, out);
    put_name(&row.set, out);
    put_id(&row.record, out);
    out.push(cause_tag(row.cause));
    put_count(row.paths.len(), out);
    for path in &row.paths {
        put_name(path, out);
    }
    out.push(u8::from(row.may_end_here));
}

fn put_state(state: &AppState, out: &mut Vec<u8>) {
    state.records.put_piece(out);
    state.lanes.put_piece(out);
    state.timers.put_piece(out);
    state.answers.put_piece(out);
    put_broke(state, out);
}

fn put_broke(state: &AppState, out: &mut Vec<u8>) {
    out.push(u8::from(state.broke.is_some()));
    if let Some(rule) = state.broke {
        out.extend(rule.to_be_bytes());
    }
}

fn put_renamed_id(met: &Met, id: &OpaqueId, renaming: &Renaming, out: &mut Vec<u8>) {
    put_id(&met.renamed(id, renaming), out);
}

fn put_value_renamed(met: &Met, value: &Value, renaming: &Renaming, out: &mut Vec<u8>) {
    match value {
        Value::Bool(_)
        | Value::Int(_)
        | Value::Text(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::Bytes(_)
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_)
        | Value::Sum { payload: None, .. } => put_value(value, DepthLeft::of(RECURSION), out),
        Value::Id { record, id } => {
            out.push(b'l');
            put_name(record, out);
            put_renamed_id(met, id, renaming, out);
        }
        // What may hold an id inside it may sort otherwise once it is renamed, so it is renamed whole.
        Value::Record(_) | Value::List(_) | Value::Set(_) | Value::Map(_) | Value::Sum { payload: Some(_), .. } => {
            put_value(&renamed_or_same(value, renaming), DepthLeft::of(RECURSION), out);
        }
    }
}

fn put_fields_renamed(met: &Met, fields: &BTreeMap<Name, Value>, renaming: &Renaming, out: &mut Vec<u8>) {
    put_count(fields.len(), out);
    for (name, field) in fields {
        put_name(name, out);
        put_value_renamed(met, field, renaming, out);
    }
}

fn put_actor_renamed(record: &Name, id: &OpaqueId, out: &mut Vec<u8>) {
    put_name(record, out);
    put_id(id, out);
}

fn put_queued_renamed(met: &Met, row: &QueuedRow, renaming: &Renaming, out: &mut Vec<u8>) {
    put_name(&row.action, out);
    put_name(&row.set, out);
    put_renamed_id(met, &row.record, renaming, out);
    put_fields_renamed(met, &row.input, renaming, out);
    out.push(cause_tag(row.cause));
    put_renamed_id(met, &row.sender, renaming, out);
    put_optional_name(row.sent_by.as_ref(), out);
    put_optional_name(row.on_applied.as_ref(), out);
    put_optional_name(row.on_refused.as_ref(), out);
    out.push(u8::from(row.if_missing));
    out.push(u8::from(row.arming));
}

/// What `put_state` writes of this state as the renaming sends it, in the order its renamed ids sort, with no copy of
/// the state: a search asks this of every state it reaches, once for each renaming.
fn put_state_renamed(met: &Met, state: &AppState, renaming: &Renaming, out: &mut Vec<u8>) {
    let number = met.renaming_number(renaming);
    state.records.put_piece_renamed(met, number, renaming, out);
    state.lanes.put_piece_renamed(met, number, renaming, out);
    state.timers.put_piece_renamed(met, number, renaming, out);
    state.answers.put_piece_renamed(met, number, renaming, out);
    put_broke(state, out);
}

impl Writes for Records {
    fn met(met: &Met) -> &Shared<ByBytes<Part<Self>>> {
        &met.records
    }

    fn put(&self, out: &mut Vec<u8>) {
        put_count(self.len(), out);
        for (record, rows) in self {
            put_name(record, out);
            put_count(rows.len(), out);
            for (id, row) in rows {
                put_id(id, out);
                put_piece(&row.bytes, out);
            }
        }
    }

    fn put_renamed(&self, met: &Met, renaming: &Renaming, out: &mut Vec<u8>) {
        put_count(self.len(), out);
        for (record, rows) in self {
            put_name(record, out);
            put_count(rows.len(), out);
            let mut renamed: Vec<(OpaqueId, &Row)> = rows
                .iter()
                .map(|(id, row)| (met.renamed(id, renaming), row.as_ref()))
                .collect();
            renamed.sort_by(|one, other| one.0.cmp(&other.0));
            for (id, row) in renamed {
                put_id(&id, out);
                if row.names_a_record {
                    let mut bytes = Vec::new();
                    put_fields_renamed(met, &row.fields, renaming, &mut bytes);
                    put_piece(&bytes, out);
                } else {
                    put_piece(&row.bytes, out);
                }
            }
        }
    }
}

impl Writes for Lanes {
    fn met(met: &Met) -> &Shared<ByBytes<Part<Self>>> {
        &met.lanes
    }

    fn put(&self, out: &mut Vec<u8>) {
        put_count(self.len(), out);
        for (lane, rows) in self {
            put_actor(&lane.from, out);
            put_actor(&lane.to, out);
            put_count(rows.len(), out);
            for row in rows {
                put_queued(row, out);
            }
        }
    }

    fn put_renamed(&self, met: &Met, renaming: &Renaming, out: &mut Vec<u8>) {
        put_count(self.len(), out);
        let mut lanes: Vec<(&Name, OpaqueId, &Name, OpaqueId, &Vec<QueuedRow>)> = self
            .iter()
            .map(|(lane, rows)| {
                (
                    &lane.from.record,
                    met.renamed(&lane.from.id, renaming),
                    &lane.to.record,
                    met.renamed(&lane.to.id, renaming),
                    rows,
                )
            })
            .collect();
        lanes.sort_by(|one, other| (one.0, &one.1, one.2, &one.3).cmp(&(other.0, &other.1, other.2, &other.3)));
        for (from_record, from_id, to_record, to_id, rows) in lanes {
            put_actor_renamed(from_record, &from_id, out);
            put_actor_renamed(to_record, &to_id, out);
            put_count(rows.len(), out);
            for row in rows {
                put_queued_renamed(met, row, renaming, out);
            }
        }
    }
}

impl Writes for Timers {
    fn met(met: &Met) -> &Shared<ByBytes<Part<Self>>> {
        &met.timers
    }

    fn put(&self, out: &mut Vec<u8>) {
        put_count(self.len(), out);
        for ((actor, timer), row) in self {
            put_actor(actor, out);
            put_name(timer, out);
            put_id(&row.record, out);
            put_fields(&row.input, out);
            out.push(u8::from(row.arming));
        }
    }

    fn put_renamed(&self, met: &Met, renaming: &Renaming, out: &mut Vec<u8>) {
        put_count(self.len(), out);
        let mut timers: Vec<(&Name, OpaqueId, &Name, &TimerRow)> = self
            .iter()
            .map(|((actor, timer), row)| (&actor.record, met.renamed(&actor.id, renaming), timer, row))
            .collect();
        timers.sort_by(|one, other| (one.0, &one.1, one.2).cmp(&(other.0, &other.1, other.2)));
        for (actor_record, actor_id, timer, row) in timers {
            put_actor_renamed(actor_record, &actor_id, out);
            put_name(timer, out);
            put_renamed_id(met, &row.record, renaming, out);
            put_fields_renamed(met, &row.input, renaming, out);
            out.push(u8::from(row.arming));
        }
    }
}

impl Writes for Vec<AnswerRow> {
    fn met(met: &Met) -> &Shared<ByBytes<Part<Self>>> {
        &met.answers
    }

    fn put(&self, out: &mut Vec<u8>) {
        put_count(self.len(), out);
        for row in self {
            put_answer(row, out);
        }
    }

    fn put_renamed(&self, _: &Met, renaming: &Renaming, out: &mut Vec<u8>) {
        put_count(self.len(), out);
        if !self.is_empty() {
            let mut answers: Vec<AnswerRow> = self.iter().map(|row| renamed_answer(row, renaming)).collect();
            answers.sort();
            for row in &answers {
                put_answer(row, out);
            }
        }
    }
}

/// One part of a state as a piece of its own: looked up if it has been read, and if not read and written again, as only
/// the bytes a part writes as may stand for it.
fn read_part<T: Writes>(reader: &mut Reader<'_>, read: fn(&mut Reader<'_>) -> Option<T>) -> Option<Part<T>> {
    let met = reader.met;
    let piece = reader.piece()?;
    if let Some(part) = T::met(met).with(|parts| parts.get(piece).cloned()) {
        return Some(part);
    }
    let mut inside = Reader { bytes: piece, met };
    let value = read(&mut inside)?;
    if !inside.bytes.is_empty() {
        return None;
    }
    let part = Part::of(value);
    if part.plain_bytes() != piece {
        return None;
    }
    T::met(met).with(|parts| parts.insert(piece, part.clone(), working_kept()));
    Some(part)
}

/// Reads what `put_state` wrote. Anything else is no state.
struct Reader<'a> {
    bytes: &'a [u8],
    met: &'a Met,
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

    /// What `put_count` wrote, and only its one form of it: no first byte holding nothing, and no more bits than fit.
    fn next_count(&mut self) -> Option<usize> {
        let first = self.byte()?;
        if first & 0x80 != 0 && first & 0x7f == 0 {
            return None;
        }
        let mut count = u64::from(first & 0x7f);
        let mut byte = first;
        while byte & 0x80 != 0 {
            byte = self.byte()?;
            if count >> 57 != 0 {
                return None;
            }
            count = (count << 7) | u64::from(byte & 0x7f);
        }
        usize::try_from(count).ok()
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

    /// A name, read once for all the states a search reads it in: what it reads as is all its bytes say, so a copy
    /// of the last one is the same name, and a state holds few names many times.
    fn name(&mut self) -> Option<Name> {
        let piece = self.piece()?;
        self.met.names.with(|names| {
            if let Some(name) = names.get(piece) {
                return Some(name.clone());
            }
            let name = Name::parse(core::str::from_utf8(piece).ok()?).ok()?;
            names.insert(piece, name.clone(), working_kept());
            Some(name)
        })
    }

    /// An id, as `name` reads a name.
    fn id(&mut self) -> Option<OpaqueId> {
        let piece = self.piece()?;
        self.met.ids.with(|ids| {
            if let Some(id) = ids.get(piece) {
                return Some(id.clone());
            }
            let id = OpaqueId::new(core::str::from_utf8(piece).ok()?.to_string());
            ids.insert(piece, id.clone(), working_kept());
            Some(id)
        })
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
            b'f' => CallerKind::Hook,
            _ => return None,
        })
    }

    fn counted<T>(&mut self, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (0..self.next_count()?).map(|_| one(self)).collect()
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
                let fields = self.counted(|read| Some((read.name()?, read.value(below.child())?)))?;
                Value::Record(fields.into_iter().collect::<BTreeMap<_, _>>().into())
            }
            b'h' => Value::List(self.counted(|read| read.value(below.child()))?),
            b'i' => {
                let items = self.counted(|read| read.value(below.child()))?;
                Value::Set(items.into_iter().collect::<std::collections::BTreeSet<_>>().into())
            }
            b'j' => {
                let entries = self.counted(|read| Some((read.value(below.child())?, read.value(below.child())?)))?;
                Value::Map(entries.into_iter().collect::<BTreeMap<_, _>>().into())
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

    /// A row, read once for all the states a search reads it in, as `name` reads a name.
    fn row(&mut self) -> Option<Arc<Row>> {
        let piece = self.piece()?;
        if let Some(row) = self.met.rows.with(|rows| rows.get(piece).map(Arc::clone)) {
            return Some(row);
        }
        let mut reader = Reader {
            bytes: piece,
            met: self.met,
        };
        let fields = reader.fields()?;
        if !reader.bytes.is_empty() {
            return None;
        }
        let row = Row::of(fields);
        // Only the bytes it writes as may stand for it: read otherwise, it is no state's.
        if row.bytes != piece {
            return None;
        }
        self.met
            .rows
            .with(|rows| rows.insert(piece, Arc::clone(&row), working_kept()));
        Some(row)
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
            set: self.name()?,
            record: self.id()?,
            input: self.fields()?,
            cause: self.cause()?,
            sender: self.id()?,
            sent_by: self.optional_name()?,
            on_applied: self.optional_name()?,
            on_refused: self.optional_name()?,
            if_missing: self.flag()?,
            arming: self.flag()?,
        })
    }

    fn answer(&mut self) -> Option<AnswerRow> {
        let maker = self.name()?;
        let set = self.name()?;
        let record = self.id()?;
        let cause = self.cause()?;
        let paths = self.counted(Reader::name)?;
        Some(AnswerRow {
            maker,
            set,
            record,
            cause,
            paths,
            may_end_here: self.flag()?,
        })
    }
}

fn read_records(reader: &mut Reader<'_>) -> Option<Records> {
    let mut records = BTreeMap::new();
    for _ in 0..reader.next_count()? {
        let record = reader.name()?;
        let mut rows = BTreeMap::new();
        for _ in 0..reader.next_count()? {
            let id = reader.id()?;
            rows.insert(id, reader.row()?);
        }
        records.insert(record, rows);
    }
    Some(records)
}

fn read_lanes(reader: &mut Reader<'_>) -> Option<Lanes> {
    let mut lanes = BTreeMap::new();
    for _ in 0..reader.next_count()? {
        let lane = Lane {
            from: reader.actor()?,
            to: reader.actor()?,
        };
        lanes.insert(lane, reader.counted(Reader::queued)?);
    }
    Some(lanes)
}

fn read_timers(reader: &mut Reader<'_>) -> Option<Timers> {
    let mut timers = BTreeMap::new();
    for _ in 0..reader.next_count()? {
        let actor = reader.actor()?;
        let timer = reader.name()?;
        let row = TimerRow {
            timer: timer.clone(),
            record: reader.id()?,
            input: reader.fields()?,
            arming: reader.flag()?,
        };
        timers.insert((actor, timer), row);
    }
    Some(timers)
}

fn read_answers(reader: &mut Reader<'_>) -> Option<Vec<AnswerRow>> {
    reader.counted(Reader::answer)
}

fn read_state(reader: &mut Reader<'_>) -> Option<AppState> {
    let records = read_part(reader, read_records)?;
    let lanes = read_part(reader, read_lanes)?;
    let timers = read_part(reader, read_timers)?;
    let answers = read_part(reader, read_answers)?;
    let broke = if reader.flag()? { Some(reader.number()?) } else { None };
    Some(AppState {
        records,
        lanes,
        timers,
        answers,
        broke,
    })
}
