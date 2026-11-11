//! The value side: the step over the IR's values, for the runtime, the simulator and the explorer.
//!
//! Every operation charges what it costs against one move's work limit, so a spec whose fold doubles a
//! list or an integer stops with a typed limit and not by taking the node's memory (C-03, C-04). A
//! value that is not of the type an operation needs stops the same way, typed.
//!
//! What an operation gives is a function Verus proves (C-12), and its method here charges for it and calls it.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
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
use temper_ir::sorted::{SortedMap, SortedSet};
use temper_ir::values::{Int, Name, OpaqueId, Text, Time, Value};

use crate::value_side::{Step, StepError, ValueSide, are_equal, copy_of};
use crate::{calendar, integers};
/*@ use crate::value_side::{comparing_is_being_one, copies_are_the_term, terms_behave}; @*/
/*@ use temper_ir::ids::is_id_text; @*/
/*@ use temper_ir::values::{lemma_a_number_of_bytes_is_not_zero, lemma_magnitude_bounds, magnitude_of}; @*/

/*@ verus! { @*/

/// What the kernel hands one move, the move's input among it.
#[derive(Clone, Copy, Debug)]
pub struct MoveFacts<'a> {
    pub input: &'a CheckedInput,
    pub now: &'a Time,
    pub principal: &'a Principal,
    pub cause: Cause,
    /// The record whose message this move takes, as an id of its type, if a message caused it (decision 191 (j)): the
    /// kernel fills it from the message it delivered.
    pub sender: Option<&'a Value>,
}

/// The step over values, for one move.
pub struct OnValues<'a> {
    facts: MoveFacts<'a>,
    work: u64,
}

impl<'a> OnValues<'a> {
    pub fn new(facts: MoveFacts<'a>) -> Self {
        Self { facts, work: 0 }
    }
}

/*@
/// The number a value holds, a moment's among them.
pub open spec fn number_in(value: Value) -> int {
    match value {
        Value::Int(number) | Value::Milliseconds(number) => number.number(),
        Value::Time(moment) => moment.0.number(),
        _ => 0,
    }
}

/// Two numbers of one kind, an integer or a count of milliseconds, each in the one form a number has.
pub open spec fn one_kind(one: Value, two: Value) -> bool {
    match (one, two) {
        (Value::Int(first), Value::Int(second)) => first.is_well() && second.is_well(),
        (Value::Milliseconds(first), Value::Milliseconds(second)) => first.is_well() && second.is_well(),
        _ => false,
    }
}

/// What an operation on numbers of the kind of `like` gives for this number: that kind's number, a count of
/// milliseconds stopping below zero, as `StepError::NegativeMilliseconds` and Lean's `Expr.stops` say.
pub open spec fn gives_number(like: Value, number: int, made: Step<Value>) -> bool {
    match like {
        Value::Milliseconds(_) => if number < 0 {
            made == Err::<Value, StepError>(StepError::NegativeMilliseconds)
        } else {
            made matches Ok(Value::Milliseconds(result)) && result.is_well() && result.number() == number
        },
        _ => made matches Ok(Value::Int(result)) && result.is_well() && result.number() == number,
    }
}

/// Two numbers that compare: of one kind, or two moments.
pub open spec fn compares(one: Value, two: Value) -> bool {
    match (one, two) {
        (Value::Time(first), Value::Time(second)) => first.0.is_well() && second.0.is_well(),
        _ => one_kind(one, two),
    }
}

/// What this value says of truth, and nothing else stops: the truth of this.
pub open spec fn is_truth(made: Step<Value>, holds: bool) -> bool {
    made == Ok::<Value, StepError>(Value::Bool(holds))
}

/// A count of things, as a number.
pub open spec fn is_count(made: Step<Value>, count: int) -> bool {
    made matches Ok(Value::Int(result)) && result.is_well() && result.number() == count
}
@*/

fn wrong_type<T>(operation: &'static str) -> Step<T> /*@ named made @*/
/*@ ensures made is Err, @*/
{
    Err(StepError::WrongType { operation })
}

fn truth(value: bool) -> Value /*@ named made @*/
/*@ ensures made == Value::Bool(value), @*/
{
    Value::Bool(value)
}

/// A count as a number, past what a `u64` holds being that much.
fn count_of(items: usize) -> Value /*@ named made @*/
/*@ ensures made matches Value::Int(number) && number.is_well() && number.number() == items, @*/
{
    Value::Int(Int::of_count(u64::try_from(items).ok().unwrap_or(u64::MAX)))
}

fn as_bool(value: &Value, operation: &'static str) -> Step<bool> /*@ named read @*/
/*@
    ensures
        match *value {
            Value::Bool(holds) => read == Ok::<bool, StepError>(holds),
            _ => read is Err,
        },
@*/
{
    let Value::Bool(holds) = value else {
        return wrong_type(operation);
    };
    Ok(*holds)
}

fn as_set<'v>(value: &'v Value, operation: &'static str) -> Step<&'v SortedSet<Value>> /*@ named read @*/
/*@
    ensures
        match *value {
            Value::Set(items) => read matches Ok(set) && *set == items,
            _ => read is Err,
        },
@*/
{
    let Value::Set(items) = value else {
        return wrong_type(operation);
    };
    Ok(items)
}

fn as_list<'v>(value: &'v Value, operation: &'static str) -> Step<&'v [Value]> /*@ named read @*/
/*@
    ensures
        match *value {
            Value::List(items) => read matches Ok(list) && list@ == items@,
            _ => read is Err,
        },
@*/
{
    let Value::List(items) = value else {
        return wrong_type(operation);
    };
    Ok(items.as_slice())
}

fn as_map<'v>(value: &'v Value, operation: &'static str) -> Step<&'v SortedMap<Value, Value>> /*@ named read @*/
/*@
    ensures
        match *value {
            Value::Map(entries) => read matches Ok(map) && *map == entries,
            _ => read is Err,
        },
@*/
{
    let Value::Map(entries) = value else {
        return wrong_type(operation);
    };
    Ok(entries)
}

fn as_record<'v>(value: &'v Value, operation: &'static str) -> Step<&'v SortedMap<Name, Value>> /*@ named read @*/
/*@
    ensures
        match *value {
            Value::Record(fields) => read matches Ok(record) && *record == fields,
            _ => read is Err,
        },
@*/
{
    let Value::Record(fields) = value else {
        return wrong_type(operation);
    };
    Ok(fields)
}

/// Two integers, or two counts of milliseconds, of which a result of the same kind is made.
fn same_number_kind<'v>(one: &'v Value, two: &'v Value, operation: &'static str) -> Step<(&'v Int, &'v Int, bool)> /*@ named kinds @*/
/*@
    ensures
        one_kind(*one, *two) ==> (kinds matches Ok((first, second, is_milliseconds)) && {
            &&& first.is_well()
            &&& second.is_well()
            &&& first.number() == number_in(*one)
            &&& second.number() == number_in(*two)
            &&& is_milliseconds == (*one is Milliseconds)
        }),
        !one_kind(*one, *two) ==> kinds is Err,
@*/
{
    let (first, second, is_milliseconds) = match (one, two) {
        (Value::Int(first), Value::Int(second)) => (first, second, false),
        (Value::Milliseconds(first), Value::Milliseconds(second)) => (first, second, true),
        _ => return wrong_type(operation),
    };
    if first.in_its_one_form() && second.in_its_one_form() {
        Ok((first, second, is_milliseconds))
    } else {
        wrong_type(operation)
    }
}

fn number_of_kind(number: Int, is_milliseconds: bool) -> Step<Value> /*@ named made @*/
/*@
    requires
        number.is_well(),
    ensures
        is_milliseconds ==> gives_number(Value::Milliseconds(number), number.number(), made),
        !is_milliseconds ==> gives_number(Value::Int(number), number.number(), made),
@*/
{
    if !is_milliseconds {
        return Ok(Value::Int(number));
    }
    if number.is_negative() {
        /*@ proof { number.sign_and_magnitude_say_the_number(); lemma_magnitude_bounds(number.magnitude_is()); lemma_a_number_of_bytes_is_not_zero(number.magnitude_is()); } @*/
        return Err(StepError::NegativeMilliseconds);
    }
    /*@ proof { number.sign_and_magnitude_say_the_number(); } @*/
    Ok(Value::Milliseconds(number))
}

/// What one operation's arithmetic gave, as a value of that kind.
fn number_or_stop(number: Result<Int, InputError>, is_milliseconds: bool) -> Step<Value> /*@ named made @*/
/*@
    requires
        number matches Ok(number) && number.is_well(),
    ensures
        number matches Ok(number) && {
            &&& is_milliseconds ==> gives_number(Value::Milliseconds(number), number.number(), made)
            &&& !is_milliseconds ==> gives_number(Value::Int(number), number.number(), made)
        },
@*/
{
    match number {
        Ok(number) => number_of_kind(number, is_milliseconds),
        Err(_) => wrong_type("a number"),
    }
}

fn negated(one: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *one {
            Value::Int(number) if number.is_well() => gives_number(*one, -number.number(), made),
            _ => made is Err,
        },
@*/
{
    let Value::Int(number) = one else {
        return wrong_type("negate");
    };
    if !number.in_its_one_form() {
        return wrong_type("negate");
    }
    number_or_stop(integers::negate(number), false)
}

fn sum_of(one: &Value, two: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        one_kind(*one, *two) ==> gives_number(*one, number_in(*one) + number_in(*two), made),
        !one_kind(*one, *two) ==> made is Err,
@*/
{
    let (first, second, kind) = same_number_kind(one, two, "add")?;
    number_or_stop(integers::add(first, second), kind)
}

fn difference_of(one: &Value, two: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        one_kind(*one, *two) ==> gives_number(*one, number_in(*one) - number_in(*two), made),
        !one_kind(*one, *two) ==> made is Err,
@*/
{
    let (first, second, kind) = same_number_kind(one, two, "subtract")?;
    number_or_stop(integers::subtract(first, second), kind)
}

fn product_of(one: &Value, two: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        one_kind(*one, *two) ==> gives_number(*one, number_in(*one) * number_in(*two), made),
        !one_kind(*one, *two) ==> made is Err,
@*/
{
    let (first, second, kind) = same_number_kind(one, two, "multiply")?;
    number_or_stop(integers::multiply(first, second), kind)
}

/// The quotient and remainder of two numbers of one kind, and whether that kind is milliseconds.
fn divided(one: &Value, two: &Value, operation: &'static str) -> Step<(Int, Int, bool)> /*@ named made @*/
/*@
    ensures
        made matches Ok((quotient, remainder, is_milliseconds)) ==> {
            &&& one_kind(*one, *two)
            &&& number_in(*two) != 0
            &&& quotient.is_well()
            &&& remainder.is_well()
            &&& integers::truncates(number_in(*one), number_in(*two), quotient.number(), remainder.number())
            &&& is_milliseconds == (*one is Milliseconds)
        },
        one_kind(*one, *two) && number_in(*two) != 0 ==> made is Ok,
        !one_kind(*one, *two) ==> made is Err,
        one_kind(*one, *two) && number_in(*two) == 0 ==> made == Err::<(Int, Int, bool), StepError>(StepError::DivideByZero),
@*/
{
    let (first, second, kind) = same_number_kind(one, two, operation)?;
    match integers::divide(first, second) {
        Ok(Some((quotient, remainder))) => Ok((quotient, remainder, kind)),
        Ok(None) => Err(StepError::DivideByZero),
        Err(_) => wrong_type(operation),
    }
}

fn quotient_of(one: &Value, two: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        one_kind(*one, *two) && number_in(*two) != 0 ==> exists|quotient: int, left: int| {
            &&& #[trigger] integers::truncates(number_in(*one), number_in(*two), quotient, left)
            &&& gives_number(*one, quotient, made)
        },
        !one_kind(*one, *two) || number_in(*two) == 0 ==> made is Err,
@*/
{
    let (quotient, _remainder, kind) = divided(one, two, "divide")?;
    /*@ let ghost (q, r) = (quotient.number(), _remainder.number()); @*/
    let made = number_of_kind(quotient, kind);
    /*@ proof { assert(integers::truncates(number_in(*one), number_in(*two), q, r)); assert(gives_number(*one, q, made)); } @*/
    made
}

fn remainder_of(one: &Value, two: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        one_kind(*one, *two) && number_in(*two) != 0 ==> exists|quotient: int, left: int| {
            &&& #[trigger] integers::truncates(number_in(*one), number_in(*two), quotient, left)
            &&& gives_number(*one, left, made)
        },
        !one_kind(*one, *two) || number_in(*two) == 0 ==> made is Err,
@*/
{
    let (_quotient, remainder, kind) = divided(one, two, "remainder")?;
    /*@ let ghost (q, r) = (_quotient.number(), remainder.number()); @*/
    let made = number_of_kind(remainder, kind);
    /*@ proof { assert(integers::truncates(number_in(*one), number_in(*two), q, r)); assert(gives_number(*one, r, made)); } @*/
    made
}

fn ordering(one: &Value, two: &Value, operation: &'static str) -> Step<Ordering> /*@ named made @*/
/*@
    ensures
        compares(*one, *two) ==> (made matches Ok(order) && {
            &&& order is Less <==> number_in(*one) < number_in(*two)
            &&& order is Equal <==> number_in(*one) == number_in(*two)
            &&& order is Greater <==> number_in(*one) > number_in(*two)
        }),
        !compares(*one, *two) ==> made is Err,
@*/
{
    let (first, second) = match (one, two) {
        (Value::Int(first), Value::Int(second)) | (Value::Milliseconds(first), Value::Milliseconds(second)) => {
            (first, second)
        }
        (Value::Time(first), Value::Time(second)) => (&first.0, &second.0),
        _ => return wrong_type(operation),
    };
    if first.in_its_one_form() && second.in_its_one_form() {
        Ok(first.compared(second))
    } else {
        wrong_type(operation)
    }
}

fn is_below(one: &Value, two: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        compares(*one, *two) ==> is_truth(made, number_in(*one) < number_in(*two)),
        !compares(*one, *two) ==> made is Err,
@*/
{
    let order = ordering(one, two, "less")?;
    Ok(truth(matches!(order, Ordering::Less)))
}

fn is_at_most(one: &Value, two: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        compares(*one, *two) ==> is_truth(made, number_in(*one) <= number_in(*two)),
        !compares(*one, *two) ==> made is Err,
@*/
{
    let order = ordering(one, two, "less or equal")?;
    Ok(truth(!matches!(order, Ordering::Greater)))
}

fn opposite(one: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *one {
            Value::Bool(holds) => is_truth(made, !holds),
            _ => made is Err,
        },
@*/
{
    Ok(truth(!as_bool(one, "not")?))
}

fn later_by(time: &Value, count: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match (*time, *count) {
            (Value::Time(moment), Value::Milliseconds(wait)) if moment.0.is_well() && wait.is_well() =>
                made matches Ok(Value::Time(later)) && later.0.is_well() && later.0.number() == moment.0.number() + wait.number(),
            _ => made is Err,
        },
@*/
{
    let (Value::Time(moment), Value::Milliseconds(count)) = (time, count) else {
        return wrong_type("a time plus milliseconds");
    };
    if !moment.0.in_its_one_form() || !count.in_its_one_form() {
        return wrong_type("a time plus milliseconds");
    }
    match integers::add(&moment.0, count) {
        Ok(later) => Ok(Value::Time(Time(later))),
        Err(_) => wrong_type("a time plus milliseconds"),
    }
}

fn time_apart(one: &Value, two: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match (*one, *two) {
            (Value::Time(first), Value::Time(second)) if first.0.is_well() && second.0.is_well() =>
                made matches Ok(Value::Milliseconds(between)) && between.is_well()
                    && between.number() == (if first.0.number() < second.0.number() {
                        second.0.number() - first.0.number()
                    } else {
                        first.0.number() - second.0.number()
                    }),
            _ => made is Err,
        },
@*/
{
    let (Value::Time(first), Value::Time(second)) = (one, two) else {
        return wrong_type("the time between two times");
    };
    if !first.0.in_its_one_form() || !second.0.in_its_one_form() {
        return wrong_type("the time between two times");
    }
    let (later, earlier) = if matches!(first.0.compared(&second.0), Ordering::Less) {
        (&second.0, &first.0)
    } else {
        (&first.0, &second.0)
    };
    match integers::subtract(later, earlier) {
        Ok(between) => Ok(Value::Milliseconds(between)),
        Err(_) => wrong_type("the time between two times"),
    }
}

/// These items from this place on, after what `into` holds.
fn with_copies(mut into: Vec<Value>, items: &[Value], from: usize) -> Vec<Value> /*@ named made @*/
/*@
    requires
        from <= items@.len(),
    ensures
        copies_are_the_term::<Value>() ==> made@ =~= into@ + items@.skip(from as int),
@*/
{
    let mut at = from;
    /*@ let ghost before = into@; @*/
    while at < items.len()
    /*@
        invariant
            from <= at <= items@.len(),
            copies_are_the_term::<Value>() ==> into@ =~= before + items@.subrange(from as int, at as int),
        decreases items@.len() - at,
    @*/
    {
        /*@ let ghost held = into@; @*/
        if let Some(item) = items.get(at) {
            let copy = copy_of(item);
            into.push(copy);
        }
        /*@
        proof {
            if copies_are_the_term::<Value>() {
                assert(items@.subrange(from as int, at + 1) =~= items@.subrange(from as int, at as int).push(items@[at as int]));
                assert(into@ =~= held.push(items@[at as int]));
            }
        }
        @*/
        at = at.saturating_add(1);
    }
    /*@ proof { assert(items@.subrange(from as int, items@.len() as int) =~= items@.skip(from as int)); } @*/
    into
}

fn head_of(list: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *list {
            Value::List(items) => {
                &&& items@.len() == 0 ==> made == Err::<Value, StepError>(StepError::EmptyList)
                &&& items@.len() > 0 && copies_are_the_term::<Value>() ==> made == Ok::<Value, StepError>(items@[0])
            },
            _ => made is Err,
        },
@*/
{
    match as_list(list, "head")?.first() {
        Some(first) => Ok(copy_of(first)),
        None => Err(StepError::EmptyList),
    }
}

fn tail_of(list: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *list {
            Value::List(items) => {
                &&& items@.len() == 0 ==> made == Err::<Value, StepError>(StepError::EmptyList)
                &&& items@.len() > 0 && copies_are_the_term::<Value>() ==> (made matches Ok(Value::List(rest)) && rest@ =~= items@.skip(1))
            },
            _ => made is Err,
        },
@*/
{
    let items = as_list(list, "tail")?;
    if items.is_empty() {
        return Err(StepError::EmptyList);
    }
    Ok(Value::List(with_copies(Vec::new(), items, 1)))
}

fn appended(list: &Value, item: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *list {
            Value::List(items) => copies_are_the_term::<Value>() ==> (made matches Ok(Value::List(longer)) && longer@ =~= items@.push(*item)),
            _ => made is Err,
        },
@*/
{
    let items = as_list(list, "append")?;
    let mut longer = with_copies(Vec::new(), items, 0);
    /*@ let ghost held = longer@; @*/
    let copy = copy_of(item);
    longer.push(copy);
    /*@ proof { assert(items@.skip(0) =~= items@); } @*/
    Ok(Value::List(longer))
}

fn both_lists(one: &Value, two: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match (*one, *two) {
            (Value::List(first), Value::List(second)) => copies_are_the_term::<Value>()
                ==> (made matches Ok(Value::List(both)) && both@ =~= first@ + second@),
            _ => made is Err,
        },
@*/
{
    let (first, second) = (as_list(one, "concat")?, as_list(two, "concat")?);
    let both = with_copies(Vec::new(), first, 0);
    /*@ proof { assert(first@.skip(0) =~= first@); assert(second@.skip(0) =~= second@); } @*/
    Ok(Value::List(with_copies(both, second, 0)))
}

/*@
proof fn lemma_more_bytes_say_no_less(bytes: Seq<u8>, count: nat)
    requires
        count <= bytes.len(),
    ensures
        magnitude_of(bytes.take(count as int)) <= magnitude_of(bytes),
    decreases bytes.len() - count,
{
    if count < bytes.len() {
        lemma_more_bytes_say_no_less(bytes, count + 1);
        let (shorter, longer) = (bytes.take(count as int), bytes.take((count + 1) as int));
        assert(longer.drop_last() =~= shorter);
        assert(magnitude_of(shorter) <= magnitude_of(longer)) by (nonlinear_arith)
            requires magnitude_of(longer) == 256 * magnitude_of(shorter) + longer.last() as int, longer.last() as int >= 0, magnitude_of(shorter) >= 0;
    } else {
        assert(bytes.take(count as int) =~= bytes);
    }
}
@*/

/// An integer as a list's position, if a list can have it.
fn position_in_list(position: &Int) -> Option<usize> /*@ named found @*/
/*@
    requires
        position.is_well(),
    ensures
        found matches Some(at) ==> at as int == position.number(),
        found is None ==> position.number() < 0 || position.number() > usize::MAX,
@*/
{
    /*@ proof { position.sign_and_magnitude_say_the_number(); lemma_magnitude_bounds(position.magnitude_is()); } @*/
    if position.is_negative() {
        /*@ proof { lemma_a_number_of_bytes_is_not_zero(position.magnitude_is()); } @*/
        return None;
    }
    let bytes = position.magnitude();
    let mut total: usize = 0;
    let mut at: usize = 0;
    /*@ proof { assert(bytes@.take(0) =~= Seq::<u8>::empty()); } @*/
    while at < bytes.len()
    /*@
        invariant
            at <= bytes@.len(),
            bytes@ == position.magnitude_is(),
            !position.below_zero(),
            total as int == magnitude_of(bytes@.take(at as int)),
            position.number() == magnitude_of(bytes@),
        decreases bytes@.len() - at,
    @*/
    {
        let byte = bytes.get(at)?;
        /*@
        proof {
            let longer = bytes@.take(at + 1);
            assert(longer.drop_last() =~= bytes@.take(at as int));
            assert(longer.last() == *byte);
            assert(magnitude_of(longer) == 256 * magnitude_of(longer.drop_last()) + *byte as int);
            lemma_more_bytes_say_no_less(bytes@, (at + 1) as nat);
        }
        @*/
        let worth_of_a_byte = 1_usize << u8::BITS;
        /*@ proof { assert(worth_of_a_byte == 256) by (bit_vector) requires worth_of_a_byte == 1usize << 8u32; } @*/
        let shifted = total.checked_mul(worth_of_a_byte)?;
        total = shifted.checked_add(usize::from(*byte))?;
        at = at.saturating_add(1);
    }
    /*@ proof { assert(bytes@.take(bytes@.len() as int) =~= bytes@); } @*/
    Some(total)
}

fn item_at(list: &Value, position: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match (*list, *position) {
            (Value::List(items), Value::Int(at)) if at.is_well() => {
                &&& 0 <= at.number() < items@.len() && copies_are_the_term::<Value>() ==> made == Ok::<Value, StepError>(items@[at.number()])
                &&& !(0 <= at.number() < items@.len()) ==> made == Err::<Value, StepError>(StepError::NoSuchPosition)
            },
            _ => made is Err,
        },
@*/
{
    let (items, Value::Int(position)) = (as_list(list, "at")?, position) else {
        return wrong_type("at");
    };
    if !position.in_its_one_form() {
        return wrong_type("at");
    }
    let count = items.len();
    let place = match position_in_list(position) {
        Some(place) if place < count => place,
        _ => return Err(StepError::NoSuchPosition),
    };
    match items.get(place) {
        Some(item) => Ok(copy_of(item)),
        None => Err(StepError::NoSuchPosition),
    }
}

fn length_of(list: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *list {
            Value::List(items) => is_count(made, items@.len() as int),
            _ => made is Err,
        },
@*/
{
    Ok(count_of(as_list(list, "length")?.len()))
}

fn size_of_set(set: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *set {
            Value::Set(items) => is_count(made, items@.len() as int),
            _ => made is Err,
        },
@*/
{
    Ok(count_of(as_set(set, "size")?.items().len()))
}

/*@
/// The first of these entries at this key holds this.
pub open spec fn first_at<K, V>(entries: Seq<(K, V)>, key: K, value: V) -> bool {
    exists|at: int| {
        &&& 0 <= at < entries.len()
        &&& #[trigger] entries[at] == (key, value)
        &&& forall|before: int| 0 <= before < at ==> (#[trigger] entries[before]).0 != key
    }
}

/// None of these entries is at this key.
pub open spec fn none_at<K, V>(entries: Seq<(K, V)>, key: K) -> bool {
    forall|at: int| 0 <= at < entries.len() ==> (#[trigger] entries[at]).0 != key
}
@*/

/// What a sorted list of entries holds at this key: the first it finds, one being all there is.
fn at_key<'m, K: PartialEq, V>(entries: &'m [(K, V)], key: &K) -> Option<&'m V> /*@ named found @*/
/*@
    ensures
        comparing_is_being_one::<K>() ==> match found {
            Some(value) => first_at(entries@, *key, *value),
            None => none_at(entries@, *key),
        },
@*/
{
    let mut at: usize = 0;
    while at < entries.len()
    /*@
        invariant
            at <= entries@.len(),
            comparing_is_being_one::<K>() ==> forall|before: int| 0 <= before < at ==> (#[trigger] entries@[before]).0 != *key,
        decreases entries@.len() - at,
    @*/
    {
        let entry = entries.get(at)?;
        /*@ proof { assert(entries@[at as int] == *entry); } @*/
        if are_equal(&entry.0, key) {
            /*@
            proof {
                if comparing_is_being_one::<K>() {
                    assert(entries@[at as int] == (*key, entry.1));
                }
            }
            @*/
            return Some(&entry.1);
        }
        at = at.saturating_add(1);
    }
    None
}

fn is_in_set(set: &Value, item: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *set {
            Value::Set(items) => comparing_is_being_one::<Value>() ==> is_truth(made, items@.contains(*item)),
            _ => made is Err,
        },
@*/
{
    Ok(truth(holds_item(as_set(set, "contains")?.items(), item)))
}

fn has_entry(map: &Value, key: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *map {
            Value::Map(entries) => comparing_is_being_one::<Value>() ==> is_truth(made, !none_at(entries@, *key)),
            _ => made is Err,
        },
@*/
{
    Ok(truth(at_key(as_map(map, "has key")?.entries(), key).is_some()))
}

fn entry_at(map: &Value, key: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *map {
            Value::Map(entries) => terms_behave::<Value>() ==> match made {
                Ok(value) => first_at(entries@, *key, value),
                Err(why) => why == StepError::NoSuchKey && none_at(entries@, *key),
            },
            _ => made is Err,
        },
@*/
{
    match at_key(as_map(map, "get")?.entries(), key) {
        Some(found) => Ok(copy_of(found)),
        None => Err(StepError::NoSuchKey),
    }
}

fn field_of(of: &Value, field: &Name, operation: &'static str) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *of {
            Value::Record(fields) => terms_behave::<Value>() && comparing_is_being_one::<Name>() ==> match made {
                Ok(value) => first_at(fields@, *field, value),
                Err(why) => why == StepError::NoSuchField(*field) && none_at(fields@, *field),
            },
            _ => made is Err,
        },
@*/
{
    match at_key(as_record(of, operation)?.entries(), field) {
        Some(found) => Ok(copy_of(found)),
        None => Err(StepError::NoSuchField(field.clone())),
    }
}

fn a_variant(name: &Name, payload: Option<&Value>) -> Value /*@ named made @*/
/*@
    ensures
        copies_are_the_term::<Value>() ==> made == (Value::Sum {
            variant: *name,
            payload: match payload {
                Some(value) => Some(Box::new(*value)),
                None => None,
            },
        }),
@*/
{
    let held = match payload {
        Some(value) => Some(Box::new(copy_of(value))),
        None => None,
    };
    Value::Sum {
        variant: name.clone(),
        payload: held,
    }
}

fn is_this_variant(on: &Value, name: &Name) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *on {
            Value::Sum { variant, .. } => comparing_is_being_one::<Name>() ==> is_truth(made, variant == *name),
            _ => made is Err,
        },
@*/
{
    let Value::Sum { variant, .. } = on else {
        return wrong_type("a variant's name");
    };
    Ok(truth(are_equal(variant, name)))
}

fn payload_of(on: &Value, name: &Name) -> Step<Value> /*@ named made @*/
/*@
    ensures
        terms_behave::<Value>() && comparing_is_being_one::<Name>() ==> match made {
            Ok(value) => *on matches Value::Sum { variant, payload: Some(held) } && variant == *name && *held == value,
            Err(why) => why == StepError::NoPayload(*name)
                && !(*on matches Value::Sum { variant, payload: Some(held) } && variant == *name),
        },
@*/
{
    let Value::Sum {
        variant,
        payload: Some(payload),
    } = on
    else {
        return Err(StepError::NoPayload(name.clone()));
    };
    if are_equal(variant, name) {
        Ok(copy_of(&**payload))
    } else {
        Err(StepError::NoPayload(name.clone()))
    }
}

fn id_as(record: &Name, id: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *id {
            Value::Id { id: held, .. } => copies_are_the_term::<OpaqueId>() ==> made == Ok::<Value, StepError>(Value::Id { record: *record, id: held }),
            _ => made is Err,
        },
@*/
{
    let Value::Id { id, .. } = id else {
        return wrong_type("a record's id");
    };
    Ok(Value::Id {
        record: record.clone(),
        id: copy_of(id),
    })
}

/// The id a make names its record by: its text, as an id of the type it makes, if that text is an id's (S-IR-05), and
/// otherwise a stop that refuses the sender's move, so nothing is sent (decision 164 (s)).
fn made_id_of(record: &Name, text: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *text {
            Value::Text(held) => match made {
                Ok(value) => is_id_text(held@)
                    && (value matches Value::Id { record: named, id } && named == *record && id@ == held@),
                Err(why) => !is_id_text(held@) && why == StepError::NotAnId,
            },
            _ => made is Err,
        },
@*/
{
    let Value::Text(held) = text else {
        return wrong_type("a made record's id");
    };
    match OpaqueId::parse_bytes(held.as_bytes()) {
        Ok(id) => Ok(Value::Id {
            record: record.clone(),
            id,
        }),
        Err(_) => Err(StepError::NotAnId),
    }
}

fn person_in(principal: &Principal) -> Step<Value> /*@ named made @*/
/*@
    ensures
        copies_are_the_term::<OpaqueId>() ==> match principal.the_person() {
            Some(person) => made == Ok::<Value, StepError>(Value::User(person)),
            None => made == Err::<Value, StepError>(StepError::NoPerson),
        },
@*/
{
    match principal.person() {
        Some(person) => Ok(Value::User(copy_of(person))),
        None => Err(StepError::NoPerson),
    }
}

fn person_of_value(principal: &Value) -> Step<Value> /*@ named made @*/
/*@
    ensures
        match *principal {
            Value::Principal(held) => copies_are_the_term::<OpaqueId>() ==> match held.the_person() {
                Some(person) => made == Ok::<Value, StepError>(Value::User(person)),
                None => made == Err::<Value, StepError>(StepError::NoPerson),
            },
            _ => made is Err,
        },
@*/
{
    let Value::Principal(principal) = principal else {
        return wrong_type("a principal's person");
    };
    person_in(principal)
}

/*@
/// What a fold gives over these items from this start, given what its body gives each total and item.
pub open spec fn folded<T>(items: Seq<T>, start: T, each: spec_fn(T, T) -> Option<T>) -> Option<T>
    decreases items.len(),
{
    if items.len() == 0 {
        Some(start)
    } else {
        match folded(items.drop_last(), start, each) {
            Some(total) => each(total, items.last()),
            None => None,
        }
    }
}

/// Whether going through these items, a body that gives each of them this, it comes on one that gives what stops it.
pub open spec fn comes_on(items: Seq<Value>, stop_on: bool, each: spec_fn(Value) -> Option<Value>) -> Option<bool>
    decreases items.len(),
{
    if items.len() == 0 {
        Some(false)
    } else {
        match comes_on(items.drop_last(), stop_on, each) {
            Some(true) => Some(true),
            Some(false) => match each(items.last()) {
                Some(Value::Bool(answer)) => Some(answer == stop_on),
                _ => None,
            },
            None => None,
        }
    }
}

/// What these items become, one for one, given what a body gives each.
pub open spec fn transformed(items: Seq<Value>, each: spec_fn(Value) -> Option<Value>) -> Option<Seq<Value>>
    decreases items.len(),
{
    if items.len() == 0 {
        Some(Seq::empty())
    } else {
        match (transformed(items.drop_last(), each), each(items.last())) {
            (Some(made), Some(one)) => Some(made.push(one)),
            _ => None,
        }
    }
}

/// Those of these items a body says true of, given what it gives each.
pub open spec fn kept_by(items: Seq<Value>, each: spec_fn(Value) -> Option<Value>) -> Option<Seq<Value>>
    decreases items.len(),
{
    if items.len() == 0 {
        Some(Seq::empty())
    } else {
        match (kept_by(items.drop_last(), each), each(items.last())) {
            (Some(kept), Some(Value::Bool(answer))) => Some(if answer { kept.push(items.last()) } else { kept }),
            _ => None,
        }
    }
}

/// This says what this body gives each item, whatever it was asked on.
pub open spec fn says_what_each_gives<S, F: FnMut(&mut S, &Value) -> Step<Value>>(body: F, each: spec_fn(Value) -> Option<Value>) -> bool {
    forall|side: &mut S, item: &Value, given: Value| #[trigger] body.ensures((side, item), Ok::<Value, StepError>(given)) ==> each(*item) == Some(given)
}
@*/

/*@
/// Once it has come on one, it has, however many items there are past those.
proof fn lemma_comes_on_stays(items: Seq<Value>, count: int, stop_on: bool, each: spec_fn(Value) -> Option<Value>)
    requires
        0 <= count <= items.len(),
        comes_on(items.take(count), stop_on, each) == Some(true),
    ensures
        comes_on(items, stop_on, each) == Some(true),
    decreases items.len() - count,
{
    if count == items.len() {
        assert(items.take(count) =~= items);
    } else {
        let longer = items.take(count + 1);
        assert(longer.drop_last() =~= items.take(count));
        lemma_comes_on_stays(items, count + 1, stop_on, each);
    }
}
@*/

/// Runs a body over each item, stopping when `stop_on` comes back.
fn any_gives<S, F: FnMut(&mut S, &Value) -> Step<Value>>(
    side: &mut S,
    items: &[Value],
    stop_on: bool,
    operation: &'static str,
    mut body: F,
) -> Step<bool> /*@ named made @*/
/*@
    requires
        forall|one: &mut S, item: &Value| #[trigger] body.requires((one, item)),
    ensures
        made matches Ok(found) ==> forall|each: spec_fn(Value) -> Option<Value>|
            says_what_each_gives::<S, F>(body, each) ==> #[trigger] comes_on(items@, stop_on, each) == Some(found),
@*/
{
    let mut at: usize = 0;
    let mut found = false;
    /*@ let ghost given_body = body; @*/
    /*@ proof { assert(items@.take(0) =~= Seq::<Value>::empty()); } @*/
    while at < items.len() && !found
    /*@
        invariant
            at <= items@.len(),
            body == given_body,
            forall|one: &mut S, item: &Value| #[trigger] body.requires((one, item)),
            forall|each: spec_fn(Value) -> Option<Value>|
                says_what_each_gives::<S, F>(body, each) ==> #[trigger] comes_on(items@.take(at as int), stop_on, each) == Some(found),
        decreases items@.len() - at,
    @*/
    {
        /*@ let ghost before = at as int; @*/
        let Some(item) = items.get(at) else {
            return Err(StepError::NoSuchPosition);
        };
        let answer = body(side, item)?;
        let holds = as_bool(&answer, operation)?;
        /*@
        proof {
            assert(items@[before] == *item);
            let longer = items@.take(before + 1);
            assert(longer.drop_last() =~= items@.take(before));
            assert(longer.last() == *item);
            assert forall|each: spec_fn(Value) -> Option<Value>| says_what_each_gives::<S, F>(body, each)
                implies #[trigger] comes_on(longer, stop_on, each) == Some(holds == stop_on) by {
                assert(each(*item) == Some(answer));
                assert(comes_on(items@.take(before), stop_on, each) == Some(false));
            }
        }
        @*/
        found = holds == stop_on;
        at = at.saturating_add(1);
    }
    /*@
    proof {
        assert forall|each: spec_fn(Value) -> Option<Value>| says_what_each_gives::<S, F>(body, each)
            implies #[trigger] comes_on(items@, stop_on, each) == Some(found) by {
            if found {
                lemma_comes_on_stays(items@, at as int, stop_on, each);
            } else {
                assert(items@.take(items@.len() as int) =~= items@);
            }
        }
    }
    @*/
    Ok(found)
}

/// Whether this set holds this item, by comparing.
fn holds_item(items: &[Value], item: &Value) -> bool /*@ named holds @*/
/*@ ensures comparing_is_being_one::<Value>() ==> holds == items@.contains(*item), @*/
{
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            at <= items@.len(),
            comparing_is_being_one::<Value>() ==> forall|before: int| 0 <= before < at ==> #[trigger] items@[before] != *item,
        decreases items@.len() - at,
    @*/
    {
        if let Some(held) = items.get(at) {
            /*@ proof { assert(items@[at as int] == *held); } @*/
            if are_equal(held, item) {
                return true;
            }
        }
        at = at.saturating_add(1);
    }
    false
}

/*@
/// Each of these is one of `from` that `other` holds or doesn't as this says, and each such is here.
pub open spec fn are_those_of<T>(made: Seq<T>, from: Seq<T>, other: Seq<T>, in_other: bool) -> bool {
    &&& forall|one: T| #[trigger] made.contains(one) ==> from.contains(one) && other.contains(one) == in_other
    &&& forall|one: T| #[trigger] from.contains(one) && other.contains(one) == in_other ==> made.contains(one)
}
@*/

/// Copies of those of `from` that `other` holds, or doesn't, as this says.
fn those_of(from: &[Value], other: &[Value], in_other: bool) -> Vec<Value> /*@ named made @*/
/*@ ensures terms_behave::<Value>() ==> are_those_of(made@, from@, other@, in_other), @*/
{
    let mut made: Vec<Value> = Vec::new();
    for item in /*@ it: @*/ from.iter()
    /*@
        invariant
            terms_behave::<Value>() ==> are_those_of(made@, from@.take(it.index@ as int), other@, in_other),
    @*/
    {
        /*@ let ghost before = made@; let ghost at = it.index@ as int; @*/
        /*@ proof { assert(from@[at] == *item); } @*/
        if holds_item(other, item) == in_other {
            made.push(copy_of(item));
        }
        /*@
        proof {
            if terms_behave::<Value>() {
                lemma_a_longer_prefix_holds(from@, at, *item);
                assert forall|one: Value| #[trigger] made@.contains(one) implies from@.take(at + 1).contains(one) && other@.contains(one) == in_other by {
                    let place = choose|place: int| 0 <= place < made@.len() && made@[place] == one;
                    if place < before.len() {
                        assert(before[place] == one);
                        assert(before.contains(one));
                    }
                }
                assert forall|one: Value| #[trigger] from@.take(at + 1).contains(one) && other@.contains(one) == in_other implies made@.contains(one) by {
                    if one == *item {
                        assert(made@[made@.len() - 1] == one);
                    } else {
                        assert(from@.take(at).contains(one));
                        assert(before.contains(one));
                        let place = choose|place: int| 0 <= place < before.len() && before[place] == one;
                        assert(made@[place] == one);
                    }
                }
            }
        }
        @*/
    }
    /*@ proof { assert(from@.take(from@.len() as int) =~= from@); } @*/
    made
}

/*@
/// What the first this many and one more hold, is what the first this many hold and that one.
proof fn lemma_a_longer_prefix_holds<T>(all: Seq<T>, count: int, next: T)
    requires
        0 <= count < all.len(),
        all[count] == next,
    ensures
        forall|one: T| #[trigger] all.take(count + 1).contains(one) <==> all.take(count).contains(one) || one == next,
{
    assert(all.take(count + 1) =~= all.take(count).push(next));
    assert forall|one: T| #[trigger] all.take(count + 1).contains(one) <==> all.take(count).contains(one) || one == next by {
        let longer = all.take(count + 1);
        let shorter = all.take(count);
        if longer.contains(one) && one != next {
            let at = choose|at: int| 0 <= at < longer.len() && longer[at] == one;
            assert(shorter[at] == one);
        }
        if shorter.contains(one) {
            let at = choose|at: int| 0 <= at < shorter.len() && shorter[at] == one;
            assert(longer[at] == one);
        }
        if one == next {
            assert(longer[count] == next);
        }
    }
}
@*/

/// Copies of what either holds: the first's, then those of the second that the first doesn't hold.
fn in_either(first: &[Value], second: &[Value]) -> Vec<Value> /*@ named made @*/
/*@
    ensures
        terms_behave::<Value>() ==> forall|one: Value| #[trigger] made@.contains(one) <==> first@.contains(one) || second@.contains(one),
@*/
{
    let rest = those_of(second, first, false);
    let mine = with_copies(Vec::new(), first, 0);
    /*@ proof { assert(first@.skip(0) =~= first@); assert(rest@.skip(0) =~= rest@); } @*/
    let made = with_copies(mine, rest.as_slice(), 0);
    /*@
    proof {
        if terms_behave::<Value>() {
            assert(made@ =~= first@ + rest@);
            assert forall|one: Value| #[trigger] made@.contains(one) <==> first@.contains(one) || second@.contains(one) by {
                if made@.contains(one) {
                    let at = choose|at: int| 0 <= at < made@.len() && made@[at] == one;
                    if at >= first@.len() {
                        assert(rest@[at - first@.len()] == one);
                        assert(rest@.contains(one));
                    } else {
                        assert(first@[at] == one);
                    }
                }
                if first@.contains(one) {
                    let at = choose|at: int| 0 <= at < first@.len() && first@[at] == one;
                    assert(made@[at] == one);
                } else if second@.contains(one) {
                    assert(rest@.contains(one));
                    let at = choose|at: int| 0 <= at < rest@.len() && rest@[at] == one;
                    assert(made@[first@.len() + at] == one);
                }
            }
        }
    }
    @*/
    made
}

/// Whether `other` holds each of these.
fn all_held(items: &[Value], other: &[Value]) -> bool /*@ named holds @*/
/*@
    ensures
        comparing_is_being_one::<Value>() ==> holds == forall|at: int| 0 <= at < items@.len() ==> other@.contains(#[trigger] items@[at]),
@*/
{
    let mut at: usize = 0;
    while at < items.len()
    /*@
        invariant
            at <= items@.len(),
            comparing_is_being_one::<Value>() ==> forall|before: int| 0 <= before < at ==> other@.contains(#[trigger] items@[before]),
        decreases items@.len() - at,
    @*/
    {
        if let Some(item) = items.get(at) {
            /*@ proof { assert(items@[at as int] == *item); } @*/
            if !holds_item(other, item) {
                return false;
            }
        }
        at = at.saturating_add(1);
    }
    true
}

/// Runs a body over each item, keeping what it makes of each.
fn made_of_each<S, F: FnMut(&mut S, &Value) -> Step<Value>>(
    side: &mut S,
    items: &[Value],
    mut body: F,
) -> Step<Vec<Value>> /*@ named made @*/
/*@
    requires
        forall|one: &mut S, item: &Value| #[trigger] body.requires((one, item)),
    ensures
        made matches Ok(values) ==> forall|each: spec_fn(Value) -> Option<Value>|
            says_what_each_gives::<S, F>(body, each) ==> #[trigger] transformed(items@, each) == Some(values@),
@*/
{
    let mut made: Vec<Value> = Vec::new();
    let mut at: usize = 0;
    /*@ let ghost given_body = body; @*/
    /*@ proof { assert(items@.take(0) =~= Seq::<Value>::empty()); } @*/
    while at < items.len()
    /*@
        invariant
            at <= items@.len(),
            body == given_body,
            forall|one: &mut S, item: &Value| #[trigger] body.requires((one, item)),
            forall|each: spec_fn(Value) -> Option<Value>|
                says_what_each_gives::<S, F>(body, each) ==> #[trigger] transformed(items@.take(at as int), each) == Some(made@),
        decreases items@.len() - at,
    @*/
    {
        /*@ let ghost before = at as int; let ghost held = made@; @*/
        let Some(item) = items.get(at) else {
            return Err(StepError::NoSuchPosition);
        };
        let one = body(side, item)?;
        /*@ let ghost gave = one; @*/
        made.push(one);
        /*@
        proof {
            assert(items@[before] == *item);
            let longer = items@.take(before + 1);
            assert(longer.drop_last() =~= items@.take(before));
            assert(longer.last() == *item);
            assert forall|each: spec_fn(Value) -> Option<Value>| says_what_each_gives::<S, F>(body, each)
                implies #[trigger] transformed(longer, each) == Some(made@) by {
                assert(each(*item) == Some(gave));
                assert(transformed(items@.take(before), each) == Some(held));
            }
        }
        @*/
        at = at.saturating_add(1);
    }
    /*@ proof { assert(items@.take(items@.len() as int) =~= items@); } @*/
    Ok(made)
}

/// Runs a body over each item, keeping those it says true of.
fn those_kept<S, F: FnMut(&mut S, &Value) -> Step<Value>>(
    side: &mut S,
    items: Vec<Value>,
    mut body: F,
) -> Step<Vec<Value>> /*@ named made @*/
/*@
    requires
        forall|one: &mut S, item: &Value| #[trigger] body.requires((one, item)),
    ensures
        made matches Ok(values) ==> copies_are_the_term::<Value>() ==> forall|each: spec_fn(Value) -> Option<Value>|
            says_what_each_gives::<S, F>(body, each) ==> #[trigger] kept_by(items@, each) == Some(values@),
@*/
{
    let mut kept: Vec<Value> = Vec::new();
    let mut at: usize = 0;
    /*@ let ghost given_body = body; @*/
    /*@ proof { assert(items@.take(0) =~= Seq::<Value>::empty()); } @*/
    while at < items.len()
    /*@
        invariant
            at <= items@.len(),
            body == given_body,
            forall|one: &mut S, item: &Value| #[trigger] body.requires((one, item)),
            copies_are_the_term::<Value>() ==> forall|each: spec_fn(Value) -> Option<Value>|
                says_what_each_gives::<S, F>(body, each) ==> #[trigger] kept_by(items@.take(at as int), each) == Some(kept@),
        decreases items@.len() - at,
    @*/
    {
        /*@ let ghost before = at as int; let ghost held = kept@; @*/
        let Some(item) = items.as_slice().get(at) else {
            return Err(StepError::NoSuchPosition);
        };
        let answer = body(side, item)?;
        if as_bool(&answer, "filter")? {
            kept.push(copy_of(item));
        }
        /*@
        proof {
            assert(items@[before] == *item);
            let longer = items@.take(before + 1);
            assert(longer.drop_last() =~= items@.take(before));
            assert(longer.last() == *item);
            if copies_are_the_term::<Value>() {
                assert forall|each: spec_fn(Value) -> Option<Value>| says_what_each_gives::<S, F>(body, each)
                    implies #[trigger] kept_by(longer, each) == Some(kept@) by {
                    assert(each(*item) == Some(answer));
                    assert(kept_by(items@.take(before), each) == Some(held));
                }
            }
        }
        @*/
        at = at.saturating_add(1);
    }
    /*@ proof { assert(items@.take(items@.len() as int) =~= items@); } @*/
    Ok(kept)
}

/// Runs a body over each item, from this start, each time on what it last gave.
fn fold_of<S, F: FnMut(&mut S, &Value, &Value) -> Step<Value>>(
    side: &mut S,
    items: &[Value],
    start: Value,
    mut body: F,
) -> Step<Value> /*@ named made @*/
/*@
    requires
        forall|one: &mut S, total: &Value, item: &Value| #[trigger] body.requires((one, total, item)),
    ensures
        made matches Ok(value) ==> forall|each: spec_fn(Value, Value) -> Option<Value>|
            (forall|one: &mut S, total: &Value, item: &Value, given: Value|
                #[trigger] body.ensures((one, total, item), Ok::<Value, StepError>(given)) ==> each(*total, *item) == Some(given))
            ==> #[trigger] folded(items@, start, each) == Some(value),
@*/
{
    /*@ let ghost from = start; @*/
    let mut total = start;
    let mut at: usize = 0;
    /*@ let ghost given_body = body; @*/
    /*@ proof { assert(items@.take(0) =~= Seq::<Value>::empty()); } @*/
    while at < items.len()
    /*@
        invariant
            at <= items@.len(),
            body == given_body,
            forall|one: &mut S, total: &Value, item: &Value| #[trigger] body.requires((one, total, item)),
            forall|each: spec_fn(Value, Value) -> Option<Value>|
                (forall|one: &mut S, total: &Value, item: &Value, given: Value|
                    #[trigger] body.ensures((one, total, item), Ok::<Value, StepError>(given)) ==> each(*total, *item) == Some(given))
                ==> #[trigger] folded(items@.take(at as int), from, each) == Some(total),
        decreases items@.len() - at,
    @*/
    {
        /*@ let ghost before = at as int; let ghost was = total; @*/
        let Some(item) = items.get(at) else {
            return Err(StepError::NoSuchPosition);
        };
        let next = body(side, &total, item)?;
        /*@
        proof {
            assert(items@[before] == *item);
            let longer = items@.take(before + 1);
            assert(longer.drop_last() =~= items@.take(before));
            assert(longer.last() == *item);
            assert forall|each: spec_fn(Value, Value) -> Option<Value>|
                (forall|one: &mut S, total: &Value, item: &Value, given: Value|
                    #[trigger] body.ensures((one, total, item), Ok::<Value, StepError>(given)) ==> each(*total, *item) == Some(given))
                implies #[trigger] folded(longer, from, each) == Some(next) by {
                assert(folded(items@.take(before), from, each) == Some(was));
                assert(each(was, *item) == Some(next));
            }
        }
        @*/
        total = next;
        at = at.saturating_add(1);
    }
    /*@ proof { assert(items@.take(items@.len() as int) =~= items@); } @*/
    Ok(total)
}

/*@ } @*/

/// The items a bind or a fold runs over, in their order: a list's, or a set's in the values' order.
fn items_of(over: &Value, operation: &'static str) -> Step<Vec<Value>> {
    if let Value::Set(items) = over {
        let mut in_order: Vec<Value> = items.iter().cloned().collect();
        in_order.sort();
        return Ok(in_order);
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

/// What integer arithmetic stops on is its own result not being one form of a number, which it never
/// is. A stop is still what comes of it, as of any value that is not what it should be.
fn or_stop<T>(result: Result<T, InputError>) -> Step<T> {
    result.map_err(|error| match error {
        InputError::Limit(reached) => StepError::Limit(reached),
        InputError::Malformed { reading } => StepError::WrongType { operation: reading },
    })
}

fn stamp_name(which: Stamp) -> Step<Name> {
    let [created, updated] = STAMP_NAMES;
    let text = match which {
        Stamp::Created => created,
        Stamp::Updated => updated,
    };
    or_stop(Name::parse(text))
}

fn plain_text(value: &Value) -> String {
    match value {
        Value::Text(text) => text.as_str().to_string(),
        Value::Bool(holds) => holds.to_string(),
        Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) => integers::decimal(number),
        Value::Sum { variant, payload: None } => variant.as_str().to_string(),
        Value::Id { id, .. } | Value::ForeignId { id, .. } | Value::User(id) => id.to_string(),
        other @ (Value::Blob(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Sum { .. }
        | Value::Principal(_)) => format!("{other:?}"),
    }
}

/// How many digits a number holds, which is what working on it costs.
fn digits_in(value: &Value) -> usize {
    match value {
        Value::Int(number) | Value::Milliseconds(number) => number.magnitude().len(),
        Value::Bool(_)
        | Value::Text(_)
        | Value::Time(_)
        | Value::Blob(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Sum { .. }
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => 0,
    }
}

/// How many items a list holds, which is what copying it costs.
fn items_in(value: &Value) -> usize {
    if let Value::List(items) = value { items.len() } else { 0 }
}

impl OnValues<'_> {
    /// One operation's cost: the number of things it touched.
    fn charge(&mut self, amount: usize) -> Step<()> {
        let amount = u64::try_from(amount).unwrap_or(u64::MAX);
        self.work = self.work.saturating_add(amount).saturating_add(1);
        MOVE_WORK.within(Count(self.work)).map_err(StepError::Limit)?;
        Ok(())
    }

    fn both_sets<'v>(
        &mut self,
        one: &'v Value,
        two: &'v Value,
        operation: &'static str,
    ) -> Step<(&'v SortedSet<Value>, &'v SortedSet<Value>)> {
        let (first, second) = (as_set(one, operation)?, as_set(two, operation)?);
        self.charge(first.len().saturating_add(second.len()))?;
        Ok((first, second))
    }

    /// Runs a body over each item, charging for each, stopping when `stop_on` comes back.
    fn any_item_gives(
        &mut self,
        over: &Value,
        stop_on: bool,
        operation: &'static str,
        mut body: impl FnMut(&mut Self, &Value) -> Step<Value>,
    ) -> Step<bool> {
        let items = items_of(over, operation)?;
        any_gives(
            self,
            items.as_slice(),
            stop_on,
            operation,
            |side: &mut Self, item: &Value| {
                side.charge(1)?;
                body(side, item)
            },
        )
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
        person_in(self.facts.principal)
    }

    fn sender(&mut self) -> Step<Value> {
        self.facts.sender.cloned().ok_or(StepError::NoSender)
    }

    fn caused_by(&mut self, cause: Cause) -> Step<Value> {
        Ok(truth(self.facts.cause == cause))
    }

    fn caller_is(&mut self, kind: CallerKind) -> Step<Value> {
        Ok(truth(self.facts.principal.kind() == kind))
    }

    fn agent_kind_is(&mut self, kind: &Name) -> Step<Value> {
        Ok(truth(self.facts.principal.agent_kind() == Some(kind)))
    }

    fn may_go_on(&mut self, condition: &Value) -> Step<bool> {
        as_bool(condition, "a condition")
    }

    fn follows(&mut self, condition: &Value) -> Step<bool> {
        as_bool(condition, "a follow-on's condition")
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
        let kept = those_kept(self, items_of(over, "filter")?, |side: &mut Self, item: &Value| {
            side.charge(1)?;
            body(side, item)
        })?;
        Ok(same_form(over, kept))
    }

    fn transform<Body>(&mut self, over: &Value, mut body: Body) -> Step<Value>
    where
        Body: FnMut(&mut Self, &Value) -> Step<Value>,
    {
        let items = items_of(over, "transform")?;
        let made = made_of_each(self, items.as_slice(), |side: &mut Self, item: &Value| {
            side.charge(1)?;
            body(side, item)
        })?;
        Ok(same_form(over, made))
    }

    fn fold<Body>(&mut self, over: &Value, start: Value, mut body: Body) -> Step<Value>
    where
        Body: FnMut(&mut Self, &Value, &Value) -> Step<Value>,
    {
        let items = items_of(over, "fold")?;
        fold_of(
            self,
            items.as_slice(),
            start,
            |side: &mut Self, total: &Value, item: &Value| {
                side.charge(1)?;
                body(side, total, item)
            },
        )
    }

    fn literal(&mut self, value: &Value) -> Step<Value> {
        self.charge(0)?;
        Ok(value.clone())
    }

    fn not(&mut self, one: &Value) -> Step<Value> {
        opposite(one)
    }

    fn equal(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(0)?;
        Ok(truth(are_equal(one, two)))
    }

    fn negate(&mut self, one: &Value) -> Step<Value> {
        self.charge(digits_in(one))?;
        negated(one)
    }

    fn add(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(digits_in(one).saturating_add(digits_in(two)))?;
        sum_of(one, two)
    }

    fn subtract(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(digits_in(one).saturating_add(digits_in(two)))?;
        difference_of(one, two)
    }

    fn multiply(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(digits_in(one).saturating_mul(digits_in(two)))?;
        product_of(one, two)
    }

    fn divide(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(digits_in(one).saturating_mul(digits_in(two)))?;
        quotient_of(one, two)
    }

    fn remainder(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(digits_in(one).saturating_mul(digits_in(two)))?;
        remainder_of(one, two)
    }

    fn less(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(0)?;
        is_below(one, two)
    }

    fn less_or_equal(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(0)?;
        is_at_most(one, two)
    }

    fn time_plus(&mut self, time: &Value, count: &Value) -> Step<Value> {
        self.charge(0)?;
        later_by(time, count)
    }

    fn time_between(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(0)?;
        time_apart(one, two)
    }

    fn make_set(&mut self, items: Vec<Value>) -> Step<Value> {
        self.charge(items.len())?;
        Ok(Value::Set(items.into_iter().collect()))
    }

    fn size(&mut self, set: &Value) -> Step<Value> {
        self.charge(0)?;
        size_of_set(set)
    }

    fn contains(&mut self, set: &Value, item: &Value) -> Step<Value> {
        self.charge(0)?;
        is_in_set(set, item)
    }

    fn union(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second) = self.both_sets(one, two, "union")?;
        Ok(Value::Set(
            in_either(first.items(), second.items()).into_iter().collect(),
        ))
    }

    fn intersection(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second) = self.both_sets(one, two, "intersection")?;
        let both = those_of(first.items(), second.items(), true);
        Ok(Value::Set(both.into_iter().collect()))
    }

    fn difference(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second) = self.both_sets(one, two, "difference")?;
        let left = those_of(first.items(), second.items(), false);
        Ok(Value::Set(left.into_iter().collect()))
    }

    fn is_subset(&mut self, one: &Value, two: &Value) -> Step<Value> {
        let (first, second) = (as_set(one, "is subset")?, as_set(two, "is subset")?);
        self.charge(first.len())?;
        Ok(truth(all_held(first.items(), second.items())))
    }

    fn make_list(&mut self, items: Vec<Value>) -> Step<Value> {
        self.charge(items.len())?;
        Ok(Value::List(items))
    }

    fn length(&mut self, list: &Value) -> Step<Value> {
        self.charge(0)?;
        length_of(list)
    }

    fn head(&mut self, list: &Value) -> Step<Value> {
        self.charge(0)?;
        head_of(list)
    }

    fn tail(&mut self, list: &Value) -> Step<Value> {
        self.charge(items_in(list))?;
        tail_of(list)
    }

    fn append(&mut self, list: &Value, item: &Value) -> Step<Value> {
        self.charge(items_in(list))?;
        appended(list, item)
    }

    fn concat(&mut self, one: &Value, two: &Value) -> Step<Value> {
        self.charge(items_in(one).saturating_add(items_in(two)))?;
        both_lists(one, two)
    }

    fn at(&mut self, list: &Value, position: &Value) -> Step<Value> {
        self.charge(0)?;
        item_at(list, position)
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
        has_entry(map, key)
    }

    fn get(&mut self, map: &Value, key: &Value) -> Step<Value> {
        self.charge(0)?;
        entry_at(map, key)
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
        Ok(Value::Record(fields.into_iter().collect()))
    }

    fn field(&mut self, of: &Value, _record: &Name, field: &Name) -> Step<Value> {
        self.charge(0)?;
        field_of(of, field, "a field")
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
        field_of(of, &stamp_name(which)?, "a record's time")
    }

    fn stamped(&mut self, of: &Value, which: Stamp, time: &Value) -> Step<Value> {
        let name = stamp_name(which)?;
        self.with(of, &name, time)
    }

    fn variant(&mut self, name: &Name, payload: Option<&Value>) -> Step<Value> {
        self.charge(0)?;
        Ok(a_variant(name, payload))
    }

    fn is_variant(&mut self, on: &Value, name: &Name) -> Step<Value> {
        self.charge(0)?;
        is_this_variant(on, name)
    }

    fn payload(&mut self, on: &Value, name: &Name) -> Step<Value> {
        self.charge(0)?;
        payload_of(on, name)
    }

    fn no_matching_arm(&mut self) -> Step<Value> {
        Err(StepError::NoMatchingArm)
    }

    /// The id type's one way of making a child's, `OpaqueId::child`, which refuses a part that can't be read back from the right.
    fn child_id(&mut self, parent: &Value, part: &Value) -> Step<Value> {
        let Value::Id { record, id } = parent else {
            return wrong_type("a child's parent id");
        };
        let part = plain_text(part);
        let child = id.child(&part).map_err(|_| StepError::NotAChildId)?;
        self.charge(child.byte_length())?;
        Ok(Value::Id {
            record: record.clone(),
            id: child,
        })
    }

    fn id_of(&mut self, record: &Name, id: &Value) -> Step<Value> {
        self.charge(0)?;
        id_as(record, id)
    }

    fn made_id(&mut self, record: &Name, text: &Value) -> Step<Value> {
        self.charge(0)?;
        made_id_of(record, text)
    }

    fn person_of(&mut self, principal: &Value) -> Step<Value> {
        self.charge(0)?;
        person_of_value(principal)
    }

    fn format(&mut self, template: &Text, values: Vec<Value>) -> Step<Value> {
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
        Ok(Value::Text(text.into()))
    }

    fn cron_next(&mut self, _schedule: &Text, _zone: &Text, _after: &Value) -> Step<Value> {
        Err(StepError::NoCronFunction)
    }

    fn digest(&mut self, text: &Value) -> Step<Value> {
        let Value::Text(text) = text else {
            return wrong_type("a digest of text");
        };
        self.charge(text.len())?;
        Ok(Value::Text(sha256(text.as_bytes()).hex().into()))
    }

    fn calendar(&mut self, part: CalendarPart, time: &Value) -> Step<Value> {
        let Value::Time(Time(moment)) = time else {
            return wrong_type("a calendar part of a time");
        };
        self.charge(0)?;
        let found = calendar::part_of(part, moment)?;
        Ok(Value::Int(Int::from_i128(i128::from(found))))
    }
}
