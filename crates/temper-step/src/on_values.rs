//! The value side: the step over the IR's values, for the runtime, the simulator and the explorer.
//!
//! Every operation charges what it costs against one move's work limit, so a spec whose fold doubles a
//! list or an integer stops with a typed limit and not by taking the node's memory (C-03, C-04). A
//! value that is not of the type an operation needs stops the same way, typed.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cmp::Ordering;

use temper_ir::errors::InputError;
use temper_ir::hash::sha256;
use temper_ir::kinds::expr::CalendarPart;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{STAMP_NAMES, Stamp};
use temper_ir::limits::{Count, MOVE_WORK};
use temper_ir::schema::CheckedInput;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};

use crate::integers;
use crate::value_side::{Step, StepError, ValueSide};

/// What the kernel hands one move, the move's input among it.
#[derive(Clone, Copy, Debug)]
pub struct MoveFacts<'a> {
    pub input: &'a CheckedInput,
    pub now: &'a Time,
    pub principal: &'a Principal,
    pub cause: Cause,
}

/// The step over values, for one move.
pub struct OnValues<'a> {
    facts: MoveFacts<'a>,
    work: u64,
}

fn wrong_type<T>(operation: &'static str) -> Step<T> {
    Err(StepError::WrongType { operation })
}

/// What integer arithmetic stops on is its own result not being one form of a number, which it never
/// is. A stop is still what comes of it, as of any value that is not what it should be.
fn from_input_error(error: InputError) -> StepError {
    match error {
        InputError::Limit(reached) => StepError::Limit(reached),
        InputError::Malformed { reading } => StepError::WrongType { operation: reading },
    }
}

fn truth(value: bool) -> Value {
    Value::Bool(value)
}

fn count_of(items: usize) -> Value {
    Value::Int(Int::from_i128(i128::try_from(items).unwrap_or(i128::MAX)))
}

fn as_bool(value: &Value, operation: &'static str) -> Step<bool> {
    let Value::Bool(holds) = value else {
        return wrong_type(operation);
    };
    Ok(*holds)
}

fn as_set<'v>(value: &'v Value, operation: &'static str) -> Step<&'v BTreeSet<Value>> {
    let Value::Set(items) = value else {
        return wrong_type(operation);
    };
    Ok(items)
}

fn as_list<'v>(value: &'v Value, operation: &'static str) -> Step<&'v [Value]> {
    let Value::List(items) = value else {
        return wrong_type(operation);
    };
    Ok(items)
}

fn as_map<'v>(value: &'v Value, operation: &'static str) -> Step<&'v BTreeMap<Value, Value>> {
    let Value::Map(entries) = value else {
        return wrong_type(operation);
    };
    Ok(entries)
}

fn as_record<'v>(value: &'v Value, operation: &'static str) -> Step<&'v BTreeMap<Name, Value>> {
    let Value::Record(fields) = value else {
        return wrong_type(operation);
    };
    Ok(fields)
}

/// The items a bind or a fold runs over, in their order: a list's, or a set's in the values' order.
fn items_of(over: &Value, operation: &'static str) -> Step<Vec<Value>> {
    if let Value::Set(items) = over {
        return Ok(items.iter().cloned().collect());
    }
    let Value::List(items) = over else {
        return wrong_type(operation);
    };
    Ok(items.clone())
}

/// One collection's items back in the form they came in.
fn same_form(over: &Value, items: Vec<Value>) -> Value {
    if matches!(over, Value::Set(_)) {
        Value::Set(items.into_iter().collect())
    } else {
        Value::List(items)
    }
}

fn stamp_name(which: Stamp) -> Step<Name> {
    let [created, updated] = STAMP_NAMES;
    let text = match which {
        Stamp::Created => created,
        Stamp::Updated => updated,
    };
    Name::parse(text).map_err(from_input_error)
}

/// Two integers, or two counts of milliseconds, of which a result of the same kind is made.
fn same_number_kind<'v>(one: &'v Value, two: &'v Value, operation: &'static str) -> Step<(&'v Int, &'v Int, bool)> {
    match (one, two) {
        (Value::Int(first), Value::Int(second)) => Ok((first, second, false)),
        (Value::Milliseconds(first), Value::Milliseconds(second)) => Ok((first, second, true)),
        _ => wrong_type(operation),
    }
}

fn number_of_kind(number: Int, is_milliseconds: bool) -> Step<Value> {
    if !is_milliseconds {
        return Ok(Value::Int(number));
    }
    if number.is_negative() {
        return Err(StepError::NegativeMilliseconds);
    }
    Ok(Value::Milliseconds(number))
}

fn plain_text(value: &Value) -> String {
    match value {
        Value::Text(text) => text.clone(),
        Value::Bool(holds) => holds.to_string(),
        Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) => integers::decimal(number),
        Value::Sum { variant, payload: None } => variant.as_str().to_string(),
        Value::Id { id, .. } | Value::ForeignId { id, .. } | Value::User(id) => id.as_str().to_string(),
        other @ (Value::Blob(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Sum { .. }
        | Value::Principal(_)) => format!("{other:?}"),
    }
}

impl<'a> OnValues<'a> {
    pub fn new(facts: MoveFacts<'a>) -> Self {
        Self { facts, work: 0 }
    }

    /// One operation's cost: the number of things it touched.
    fn charge(&mut self, amount: usize) -> Step<()> {
        let amount = u64::try_from(amount).unwrap_or(u64::MAX);
        self.work = self.work.saturating_add(amount).saturating_add(1);
        MOVE_WORK.within(Count(self.work)).map_err(StepError::Limit)?;
        Ok(())
    }

    /// The quotient and remainder of two numbers of one kind, and whether that kind is milliseconds.
    fn divided(&mut self, one: &Value, two: &Value, operation: &'static str) -> Step<(Int, Int, bool)> {
        let (first, second, kind) = same_number_kind(one, two, operation)?;
        self.charge(first.magnitude().len().saturating_mul(second.magnitude().len()))?;
        match integers::divide(first, second).map_err(from_input_error)? {
            Some((quotient, remainder)) => Ok((quotient, remainder, kind)),
            None => Err(StepError::DivideByZero),
        }
    }

    fn ordering(&mut self, one: &Value, two: &Value, operation: &'static str) -> Step<Ordering> {
        self.charge(0)?;
        match (one, two) {
            (Value::Int(first), Value::Int(second)) | (Value::Milliseconds(first), Value::Milliseconds(second)) => {
                Ok(first.cmp(second))
            }
            (Value::Time(first), Value::Time(second)) => Ok(first.cmp(second)),
            _ => wrong_type(operation),
        }
    }

    fn both_sets<'v>(
        &mut self,
        one: &'v Value,
        two: &'v Value,
        operation: &'static str,
    ) -> Step<(&'v BTreeSet<Value>, &'v BTreeSet<Value>)> {
        let (first, second) = (as_set(one, operation)?, as_set(two, operation)?);
        self.charge(first.len().saturating_add(second.len()))?;
        Ok((first, second))
    }

    /// Runs a body over each item, stopping when `stop_on` comes back.
    fn any_item_gives(
        &mut self,
        over: &Value,
        stop_on: bool,
        operation: &'static str,
        mut body: impl FnMut(&mut Self, &Value) -> Step<Value>,
    ) -> Step<bool> {
        for item in items_of(over, operation)? {
            self.charge(1)?;
            let answer = body(self, &item)?;
            if as_bool(&answer, operation)? == stop_on {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl ValueSide for OnValues<'_> {
    type Term = Value;

    fn input(&mut self, key: &Name) -> Step<Value> {
        match self.facts.input.get(key) {
            Some(value) => {
                self.charge(0)?;
                Ok(value.clone())
            }
            None => Err(StepError::NoSuchInput(key.clone())),
        }
    }

    fn now(&mut self) -> Step<Value> {
        Ok(Value::Time(self.facts.now.clone()))
    }

    fn principal(&mut self) -> Step<Value> {
        Ok(Value::Principal(self.facts.principal.clone()))
    }

    fn acting_for(&mut self) -> Step<Value> {
        let person = self.facts.principal.acting_for().cloned();
        person.map(Value::User).ok_or(StepError::NoPerson)
    }

    fn caused_by(&mut self, cause: Cause) -> Step<Value> {
        Ok(truth(self.facts.cause == cause))
    }

    fn caller_is(&mut self, kind: CallerKind) -> Step<Value> {
        Ok(truth(self.facts.principal.kind() == kind))
    }

    fn may_go_on(&mut self, condition: &Value) -> Step<bool> {
        as_bool(condition, "a condition")
    }

    fn choose<Then, Otherwise>(&mut self, condition: &Value, then: Then, otherwise: Otherwise) -> Step<Value>
    where
        Then: FnOnce(&mut Self) -> Step<Value>,
        Otherwise: FnOnce(&mut Self) -> Step<Value>,
    {
        if as_bool(condition, "a choice")? {
            then(self)
        } else {
            otherwise(self)
        }
    }

    fn for_all<Body>(&mut self, over: &Value, body: Body) -> Step<Value>
    where
        Body: FnMut(&mut Self, &Value) -> Step<Value>,
    {
        Ok(truth(!self.any_item_gives(over, false, "for all", body)?))
    }

    fn exists<Body>(&mut self, over: &Value, body: Body) -> Step<Value>
    where
        Body: FnMut(&mut Self, &Value) -> Step<Value>,
    {
        Ok(truth(self.any_item_gives(over, true, "exists", body)?))
    }

    fn filter<Body>(&mut self, over: &Value, mut body: Body) -> Step<Value>
    where
        Body: FnMut(&mut Self, &Value) -> Step<Value>,
    {
        let mut kept = Vec::new();
        for item in items_of(over, "filter")? {
            self.charge(1)?;
            let answer = body(self, &item)?;
            if as_bool(&answer, "filter")? {
                kept.push(item);
            }
        }
        Ok(same_form(over, kept))
    }

    fn transform<Body>(&mut self, over: &Value, mut body: Body) -> Step<Value>
    where
        Body: FnMut(&mut Self, &Value) -> Step<Value>,
    {
        let mut made = Vec::new();
        for item in items_of(over, "transform")? {
            self.charge(1)?;
            made.push(body(self, &item)?);
        }
        Ok(same_form(over, made))
    }

    fn fold<Body>(&mut self, over: &Value, start: Value, mut body: Body) -> Step<Value>
    where
        Body: FnMut(&mut Self, &Value, &Value) -> Step<Value>,
    {
        let mut total = start;
        for item in items_of(over, "fold")? {
            self.charge(1)?;
            total = body(self, &total, &item)?;
        }
        Ok(total)
    }

    fn literal(&mut self, value: &Value) -> Step<Value> {
        self.charge(0)?;
        Ok(value.clone())
    }

    fn not(&mut self, one: &Value) -> Step<Value> {
        Ok(truth(!as_bool(one, "not")?))
    }

    fn equal(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(0)?;
        Ok(truth(one == two))
    }

    fn negate(&mut self, one: &Value) -> Step<Value> {
        let Value::Int(number) = one else {
            return wrong_type("negate");
        };
        self.charge(number.magnitude().len())?;
        integers::negate(number).map(Value::Int).map_err(from_input_error)
    }

    fn add(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second, kind) = same_number_kind(one, two, "add")?;
        self.charge(first.magnitude().len().saturating_add(second.magnitude().len()))?;
        number_of_kind(integers::add(first, second).map_err(from_input_error)?, kind)
    }

    fn subtract(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second, kind) = same_number_kind(one, two, "subtract")?;
        self.charge(first.magnitude().len().saturating_add(second.magnitude().len()))?;
        number_of_kind(integers::subtract(first, second).map_err(from_input_error)?, kind)
    }

    fn multiply(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second, kind) = same_number_kind(one, two, "multiply")?;
        self.charge(first.magnitude().len().saturating_mul(second.magnitude().len()))?;
        number_of_kind(integers::multiply(first, second).map_err(from_input_error)?, kind)
    }

    fn divide(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (quotient, _, kind) = self.divided(one, two, "divide")?;
        number_of_kind(quotient, kind)
    }

    fn remainder(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (_, remainder, kind) = self.divided(one, two, "remainder")?;
        number_of_kind(remainder, kind)
    }

    fn less(&mut self, one: &Value, two: &Value) -> Step<Value> {
        Ok(truth(self.ordering(one, two, "less")?.is_lt()))
    }

    fn less_or_equal(&mut self, one: &Value, two: &Value) -> Step<Value> {
        Ok(truth(self.ordering(one, two, "less or equal")?.is_le()))
    }

    fn time_plus(&mut self, time: &Value, count: &Value) -> Step<Value> {
        let (Value::Time(Time(moment)), Value::Milliseconds(count)) = (time, count) else {
            return wrong_type("a time plus milliseconds");
        };
        self.charge(0)?;
        let later = integers::add(moment, count).map_err(from_input_error)?;
        Ok(Value::Time(Time(later)))
    }

    fn time_between(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (Value::Time(Time(first)), Value::Time(Time(second))) = (one, two) else {
            return wrong_type("the time between two times");
        };
        self.charge(0)?;
        let (later, earlier) = if first < second {
            (second, first)
        } else {
            (first, second)
        };
        let between = integers::subtract(later, earlier).map_err(from_input_error)?;
        Ok(Value::Milliseconds(between))
    }

    fn make_set(&mut self, items: Vec<Value>) -> Step<Value> {
        self.charge(items.len())?;
        Ok(Value::Set(items.into_iter().collect()))
    }

    fn size(&mut self, set: &Value) -> Step<Value> {
        self.charge(0)?;
        Ok(count_of(as_set(set, "size")?.len()))
    }

    fn contains(&mut self, set: &Value, item: &Value) -> Step<Value> {
        self.charge(0)?;
        Ok(truth(as_set(set, "contains")?.contains(item)))
    }

    fn union(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second) = self.both_sets(one, two, "union")?;
        Ok(Value::Set(first.union(second).cloned().collect()))
    }

    fn intersection(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second) = self.both_sets(one, two, "intersection")?;
        Ok(Value::Set(first.intersection(second).cloned().collect()))
    }

    fn difference(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second) = self.both_sets(one, two, "difference")?;
        Ok(Value::Set(first.difference(second).cloned().collect()))
    }

    fn is_subset(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second) = (as_set(one, "is subset")?, as_set(two, "is subset")?);
        self.charge(first.len())?;
        Ok(truth(first.is_subset(second)))
    }

    fn make_list(&mut self, items: Vec<Value>) -> Step<Value> {
        self.charge(items.len())?;
        Ok(Value::List(items))
    }

    fn length(&mut self, list: &Value) -> Step<Value> {
        self.charge(0)?;
        Ok(count_of(as_list(list, "length")?.len()))
    }

    fn head(&mut self, list: &Value) -> Step<Value> {
        self.charge(0)?;
        let first = as_list(list, "head")?.first();
        first.cloned().ok_or(StepError::EmptyList)
    }

    fn tail(&mut self, list: &Value) -> Step<Value> {
        let items = as_list(list, "tail")?;
        self.charge(items.len())?;
        let (_, rest) = items.split_first().ok_or(StepError::EmptyList)?;
        Ok(Value::List(rest.to_vec()))
    }

    fn append(&mut self, list: &Value, item: &Value) -> Step<Value> {
        let items = as_list(list, "append")?;
        self.charge(items.len())?;
        let mut longer = items.to_vec();
        longer.push(item.clone());
        Ok(Value::List(longer))
    }

    fn concat(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second) = (as_list(one, "concat")?, as_list(two, "concat")?);
        self.charge(first.len().saturating_add(second.len()))?;
        let mut both = first.to_vec();
        both.extend_from_slice(second);
        Ok(Value::List(both))
    }

    fn at(&mut self, list: &Value, position: &Value) -> Step<Value> {
        let (items, Value::Int(position)) = (as_list(list, "at")?, position) else {
            return wrong_type("at");
        };
        self.charge(0)?;
        let item = position_in_list(position).and_then(|position| items.get(position));
        item.cloned().ok_or(StepError::NoSuchPosition)
    }

    fn make_map(&mut self, entries: Vec<(Value, Value)>) -> Step<Value> {
        self.charge(entries.len())?;
        Ok(Value::Map(entries.into_iter().collect()))
    }

    fn keys(&mut self, map: &Value) -> Step<Value> {
        let entries = as_map(map, "keys")?;
        self.charge(entries.len())?;
        Ok(Value::Set(entries.keys().cloned().collect()))
    }

    fn has_key(&mut self, map: &Value, key: &Value) -> Step<Value> {
        self.charge(0)?;
        Ok(truth(as_map(map, "has key")?.contains_key(key)))
    }

    fn get(&mut self, map: &Value, key: &Value) -> Step<Value> {
        self.charge(0)?;
        let found = as_map(map, "get")?.get(key);
        found.cloned().ok_or(StepError::NoSuchKey)
    }

    fn put(&mut self, map: Value, key: &Value, value: Value) -> Step<Value> {
        self.charge(0)?;
        let Value::Map(mut entries) = map else {
            return wrong_type("put");
        };
        entries.insert(key.clone(), value);
        Ok(Value::Map(entries))
    }

    fn make_record(&mut self, fields: BTreeMap<Name, Value>) -> Step<Value> {
        self.charge(fields.len())?;
        Ok(Value::Record(fields))
    }

    fn field(&mut self, of: &Value, _record: &Name, field: &Name) -> Step<Value> {
        self.charge(0)?;
        let found = as_record(of, "a field")?.get(field);
        found.cloned().ok_or_else(|| StepError::NoSuchField(field.clone()))
    }

    fn with(&mut self, of: &Value, field: &Name, value: &Value) -> Step<Value> {
        let fields = as_record(of, "a field's new value")?;
        self.charge(fields.len())?;
        let mut changed = fields.clone();
        changed.insert(field.clone(), value.clone());
        Ok(Value::Record(changed))
    }

    fn stamp(&mut self, of: &Value, which: Stamp) -> Step<Value> {
        self.charge(0)?;
        let name = stamp_name(which)?;
        let found = as_record(of, "a record's time")?.get(&name);
        found.cloned().ok_or(StepError::NoSuchField(name))
    }

    fn stamped(&mut self, of: &Value, which: Stamp, time: &Value) -> Step<Value> {
        let name = stamp_name(which)?;
        self.with(of, &name, time)
    }

    fn variant(&mut self, name: &Name, payload: Option<&Value>) -> Step<Value> {
        self.charge(0)?;
        Ok(Value::Sum {
            variant: name.clone(),
            payload: payload.cloned().map(Box::new),
        })
    }

    fn is_variant(&mut self, on: &Value, name: &Name) -> Step<Value> {
        self.charge(0)?;
        let Value::Sum { variant, .. } = on else {
            return wrong_type("a variant's name");
        };
        Ok(truth(variant == name))
    }

    fn payload(&mut self, on: &Value, name: &Name) -> Step<Value> {
        self.charge(0)?;
        if let Value::Sum {
            variant,
            payload: Some(payload),
        } = on
            && variant == name
        {
            return Ok(payload.as_ref().clone());
        }
        Err(StepError::NoPayload(name.clone()))
    }

    fn no_matching_arm(&mut self) -> Step<Value> {
        Err(StepError::NoMatchingArm)
    }

    /// The id type's one constructor. Each part's length goes first, so that no two pairs of a parent
    /// and a part give one id. No code reads an id back into its parts.
    fn child_id(&mut self, parent: &Value, part: &Value) -> Step<Value> {
        let Value::Id { record, id } = parent else {
            return wrong_type("a child's parent id");
        };
        let part = plain_text(part);
        self.charge(id.as_str().len().saturating_add(part.len()))?;
        Ok(Value::Id {
            record: record.clone(),
            id: OpaqueId::new(format!("{}:{}{part}", id.as_str().len(), id.as_str())),
        })
    }

    fn id_of(&mut self, record: &Name, id: &Value) -> Step<Value> {
        self.charge(0)?;
        let Value::Id { id, .. } = id else {
            return wrong_type("a record's id");
        };
        Ok(Value::Id {
            record: record.clone(),
            id: id.clone(),
        })
    }

    fn person_of(&mut self, principal: &Value) -> Step<Value> {
        self.charge(0)?;
        let Value::Principal(principal) = principal else {
            return wrong_type("a principal's person");
        };
        let person = match principal.kind() {
            CallerKind::Person => Some(principal.id()),
            CallerKind::AgentForPerson | CallerKind::App | CallerKind::Platform | CallerKind::Anonymous => {
                principal.acting_for()
            }
        };
        person.cloned().map(Value::User).ok_or(StepError::NoPerson)
    }

    fn format(&mut self, template: &str, values: Vec<Value>) -> Step<Value> {
        let mut pieces = template.split("{}");
        let mut text = String::from(pieces.next().unwrap_or_default());
        let mut values = values.iter();
        for piece in pieces {
            let value = values.next().ok_or(StepError::FormatArguments)?;
            text.push_str(&plain_text(value));
            text.push_str(piece);
        }
        if values.next().is_some() {
            return Err(StepError::FormatArguments);
        }
        self.charge(text.len())?;
        Ok(Value::Text(text))
    }

    fn cron_next(&mut self, _schedule: &str, _zone: &str, _after: &Value) -> Step<Value> {
        Err(StepError::NoCronFunction)
    }

    fn digest(&mut self, text: &Value) -> Step<Value> {
        let Value::Text(text) = text else {
            return wrong_type("a digest of text");
        };
        self.charge(text.len())?;
        Ok(Value::Text(sha256(text.as_bytes()).hex()))
    }

    fn calendar(&mut self, part: CalendarPart, time: &Value) -> Step<Value> {
        let Value::Time(Time(moment)) = time else {
            return wrong_type("a calendar part of a time");
        };
        self.charge(0)?;
        let millis = whole_millis(moment).ok_or(StepError::TimeOffTheCalendar)?;
        Ok(Value::Int(Int::from_i128(i128::from(calendar_part(part, millis)))))
    }
}

/// How far from the epoch a time can have a calendar date: 2^56 milliseconds, some two million years.
const CALENDAR_BYTES: usize = 7;

/// A time's milliseconds, if the calendar reaches it.
fn whole_millis(moment: &Int) -> Option<i64> {
    let magnitude = moment.magnitude();
    if magnitude.len() > CALENDAR_BYTES {
        return None;
    }
    let size = magnitude.iter().fold(0_i64, |so_far, byte| {
        so_far.wrapping_mul(256).wrapping_add(i64::from(*byte))
    });
    Some(if moment.is_negative() {
        size.wrapping_neg()
    } else {
        size
    })
}

const MILLIS_A_SECOND: i64 = 1000;
const MILLIS_A_DAY: i64 = 86_400_000;

/// One UTC part of a time, on the Gregorian calendar carried back. The date is the known count from days
/// to year, month and day, whose years run from March, so a leap day comes last. No sum here can overflow
/// on what `whole_millis` lets through.
fn calendar_part(part: CalendarPart, millis: i64) -> i64 {
    let days = millis.div_euclid(MILLIS_A_DAY);
    let seconds = millis.rem_euclid(MILLIS_A_DAY).div_euclid(MILLIS_A_SECOND);
    let (year, month, day) = civil_date(days);
    match part {
        CalendarPart::Year => year,
        CalendarPart::Month => month,
        CalendarPart::Day => day,
        CalendarPart::Hour => seconds.div_euclid(3600),
        CalendarPart::Minute => seconds.rem_euclid(3600).div_euclid(60),
        CalendarPart::Second => seconds.rem_euclid(60),
        // The epoch's day was a Thursday.
        CalendarPart::Weekday => days.wrapping_add(3).rem_euclid(7).wrapping_add(1),
    }
}

/// The year, month and day of a count of days from the epoch.
fn civil_date(days: i64) -> (i64, i64, i64) {
    let from_year_zero = days.wrapping_add(719_468);
    let era = from_year_zero.div_euclid(146_097);
    let day_of_era = from_year_zero.rem_euclid(146_097);
    let year_of_era = day_of_era
        .wrapping_sub(day_of_era.div_euclid(1460))
        .wrapping_add(day_of_era.div_euclid(36_524))
        .wrapping_sub(day_of_era.div_euclid(146_096))
        .div_euclid(365);
    let whole_years = year_of_era
        .wrapping_mul(365)
        .wrapping_add(year_of_era.div_euclid(4))
        .wrapping_sub(year_of_era.div_euclid(100));
    let day_of_year = day_of_era.wrapping_sub(whole_years);
    let shifted_month = day_of_year.wrapping_mul(5).wrapping_add(2).div_euclid(153);
    let month_starts = shifted_month.wrapping_mul(153).wrapping_add(2).div_euclid(5);
    let day = day_of_year.wrapping_sub(month_starts).wrapping_add(1);
    let month = if shifted_month < 10 {
        shifted_month.wrapping_add(3)
    } else {
        shifted_month.wrapping_sub(9)
    };
    let march_year = year_of_era.wrapping_add(era.wrapping_mul(400));
    let year = if month <= 2 {
        march_year.wrapping_add(1)
    } else {
        march_year
    };
    (year, month, day)
}

/// An integer as a list's position, if a list can have it.
fn position_in_list(position: &Int) -> Option<usize> {
    if position.is_negative() || position.magnitude().len() > size_of::<usize>() {
        return None;
    }
    let shifted = |total: usize, byte: &u8| total.wrapping_shl(u8::BITS) | usize::from(*byte);
    Some(position.magnitude().iter().fold(0, shifted))
}
