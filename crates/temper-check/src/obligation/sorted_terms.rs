use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, ImportedTime, Sources};
use temper_ir::kinds::expr::CalendarPart;
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{Record, STAMP_NAMES, Stamp};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::schema::{InputSource, ServerSource};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Int, Name, Text, Type, Value};
use temper_step::integers::decimal;
use temper_step::interpret::Tables;
use temper_step::value_side::{Step, StepError, ValueSide};

use super::model::{MapWords, Said, TEXT_SORT, Vocabulary};
use super::questions::Gap;
use super::truth_text::{
    all_of, any_of, arithmetic_text, as_texts, at_least_none_text, between_text, bound_text, call_text_of,
    choose_truth, comparison_text, equal_words, implies_text, ite_text, literal_number, not_text, number_text,
    one_call_text, tester_text, two_call_text,
};

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sort {
    Bool,
    Int,
    Time,
    Count,
    Named(String),
}

/*@ } @*/

impl Sort {
    fn word(&self) -> &str {
        match self {
            Sort::Bool => "Bool",
            Sort::Int | Sort::Time | Sort::Count => "Int",
            Sort::Named(name) => name,
        }
    }

    fn is_number(&self) -> bool {
        match self {
            Sort::Int | Sort::Time | Sort::Count => true,
            Sort::Bool | Sort::Named(_) => false,
        }
    }
}

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub text: String,
    pub sort: Sort,
}

/*@ } @*/

/*@ use super::text_means::{Model, Val, a_negation_means, a_sum_means, a_written_number_means, arithmetic_means, at_least_none_means, between_means, comparison_means, holds, is_term_text, means, not_means, truth_words_mean}; @*/
/*@ use super::truth_text::{arithmetic_of, at_least_none_of, between_of, comparison_of, not_of, number_written, one_call, two_call}; @*/
/*@ use temper_step::{compares, gives_number, is_truth, number_in as value_number, one_kind}; @*/
/*@ use vstd::prelude::*; @*/
/*@ use vstd::string::*; @*/

/*@ verus! { @*/

/*@
// ---- what an operation on numbers and truths writes, and what that means ----
//
// What an operation gives is the step over values' (`on_values.rs` in temper-step), and what a text means is
// `text_means.rs`'s, as the reader reads it. A text stands for a value when it is one term and what it means, over a
// model and the binders in scope, is that value as a solver holds it: a truth, or an integer for an integer, a count of
// milliseconds and a moment alike. Each function below writes, of texts that stand for values, a text that stands for
// what the step over values gives of those values, whenever that gives anything. Each method of `OnSortedTerms` that
// calls one does so in a line, as `OnValues`'s do.

/// A sort a solver holds as an integer.
pub open spec fn is_number_sort(sort: Sort) -> bool {
    sort is Int || sort is Time || sort is Count
}

/// This text stands for this value, over this model and these binders.
pub open spec fn stands_for(m: Model, scope: Seq<(Seq<char>, Val)>, written: Written, value: Value) -> bool {
    &&& is_term_text(written.text@)
    &&& match (written.sort, value) {
        (Sort::Bool, Value::Bool(truth)) => holds(m, scope, written.text@) == truth,
        (Sort::Int, Value::Int(number)) => number.is_well() && means(m, scope, written.text@) == Val::Number(number.number()),
        (Sort::Count, Value::Milliseconds(number)) => number.is_well() && means(m, scope, written.text@) == Val::Number(number.number()),
        (Sort::Time, Value::Time(moment)) => moment.0.is_well() && means(m, scope, written.text@) == Val::Number(moment.0.number()),
        _ => false,
    }
}

/// What `sum_of`, `difference_of` and `product_of` work out of two numbers, by the operation's word.
pub open spec fn worked_on_values(word: Seq<char>, one: Value, two: Value) -> int {
    if word == "+"@ {
        value_number(one) + value_number(two)
    } else if word == "-"@ {
        value_number(one) - value_number(two)
    } else {
        value_number(one) * value_number(two)
    }
}
@*/

fn number_sort_of(one: &Sort, two: &Sort) -> Option<Sort> /*@ named shared @*/
/*@
    ensures
        shared matches Some(sort) ==> sort == *one && sort == *two && is_number_sort(sort),
        shared is None ==> !(is_number_sort(*one) && *one == *two),
@*/
{
    match (one, two) {
        (Sort::Int, Sort::Int) => Some(Sort::Int),
        (Sort::Time, Sort::Time) => Some(Sort::Time),
        (Sort::Count, Sort::Count) => Some(Sort::Count),
        _ => None,
    }
}

fn number_sort(one: &Sort) -> Option<Sort> /*@ named sort @*/
/*@
    ensures
        sort matches Some(found) ==> found == *one,
        sort is Some <==> is_number_sort(*one),
@*/
{
    match one {
        Sort::Int => Some(Sort::Int),
        Sort::Time => Some(Sort::Time),
        Sort::Count => Some(Sort::Count),
        Sort::Bool | Sort::Named(_) => None,
    }
}

fn numbers_written(word: &str, first: &Written, second: &Written) -> Option<Written> /*@ named made @*/
/*@
    ensures
        made matches Some(written) ==> written.text@ == arithmetic_of(word@, first.text@, second.text@) && written.sort == first.sort,
        made is Some <==> (is_number_sort(first.sort) && first.sort == second.sort),
@*/
{
    let sort = number_sort_of(&first.sort, &second.sort)?;
    Some(Written {
        text: arithmetic_text(word, first.text.as_str(), second.text.as_str()),
        sort,
    })
}

fn comparison_written(less: bool, first: &Written, second: &Written) -> Option<Written> /*@ named made @*/
/*@
    ensures
        made matches Some(written) ==> written.text@ == comparison_of(less, first.text@, second.text@) && written.sort == Sort::Bool,
        made is Some <==> (is_number_sort(first.sort) && first.sort == second.sort),
@*/
{
    let _sort = number_sort_of(&first.sort, &second.sort)?;
    Some(Written {
        text: comparison_text(less, first.text.as_str(), second.text.as_str()),
        sort: Sort::Bool,
    })
}

fn negation_written(one: &Written) -> Option<Written> /*@ named made @*/
/*@
    ensures
        made matches Some(written) ==> written.text@ == one_call("-"@, one.text@) && written.sort == one.sort,
        made is Some <==> is_number_sort(one.sort),
@*/
{
    let sort = number_sort(&one.sort)?;
    Some(Written {
        text: one_call_text("-", one.text.as_str()),
        sort,
    })
}

fn later_written(moment: &Written, wait: &Written) -> Option<Written> /*@ named made @*/
/*@
    ensures
        made matches Some(written) ==> written.text@ == two_call("+"@, moment.text@, wait.text@) && written.sort == Sort::Time,
        made is Some <==> (is_number_sort(moment.sort) && is_number_sort(wait.sort)),
@*/
{
    let _moment = number_sort(&moment.sort)?;
    let _wait = number_sort(&wait.sort)?;
    Some(Written {
        text: two_call_text("+", moment.text.as_str(), wait.text.as_str()),
        sort: Sort::Time,
    })
}

fn between_written(first: &Written, second: &Written) -> Option<Written> /*@ named made @*/
/*@
    ensures
        made matches Some(written) ==> written.text@ == between_of(first.text@, second.text@) && written.sort == Sort::Count,
        made is Some <==> (is_number_sort(first.sort) && is_number_sort(second.sort)),
@*/
{
    let _first = number_sort(&first.sort)?;
    let _second = number_sort(&second.sort)?;
    Some(Written {
        text: between_text(first.text.as_str(), second.text.as_str()),
        sort: Sort::Count,
    })
}

fn truth_word(holds: bool) -> String /*@ named text @*/
/*@ ensures text@ == (if holds { "true"@ } else { "false"@ }), @*/
{
    if holds { "true".to_string() } else { "false".to_string() }
}

fn small_number_text(number: &Int) -> Option<String> /*@ named text @*/
/*@ ensures text matches Some(written) ==> number.is_well() && written@ == number_written(number.number()), @*/
{
    if !number.in_its_one_form() {
        return None;
    }
    let small = number.small()?;
    Some(number_text(small))
}

fn literal_written(value: &Value) -> Option<Written> /*@ named made @*/
/*@
    ensures
        made matches Some(written) ==> forall|m: Model, scope: Seq<(Seq<char>, Val)>| #[trigger] stands_for(m, scope, written, *value),
@*/
{
    let written = match value {
        Value::Bool(holds) => Written {
            text: truth_word(*holds),
            sort: Sort::Bool,
        },
        Value::Int(number) => Written {
            text: small_number_text(number)?,
            sort: Sort::Int,
        },
        Value::Milliseconds(number) => Written {
            text: small_number_text(number)?,
            sort: Sort::Count,
        },
        Value::Time(moment) => Written {
            text: small_number_text(&moment.0)?,
            sort: Sort::Time,
        },
        Value::Text(_)
        | Value::Sum { .. }
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Blob(_)
        | Value::Bytes(_)
        | Value::Map(_)
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => return None,
    };
    /*@
    proof {
        assert forall|m: Model, scope: Seq<(Seq<char>, Val)>| #[trigger] stands_for(m, scope, written, *value) by {
            truth_words_mean(m, scope);
            match *value {
                Value::Int(number) => a_written_number_means(m, scope, number.number()),
                Value::Milliseconds(number) => a_written_number_means(m, scope, number.number()),
                Value::Time(moment) => a_written_number_means(m, scope, moment.0.number()),
                _ => {},
            }
        }
    }
    @*/
    Some(written)
}

/*@
/// What `numbers_written` writes of texts standing for two values stands for what `sum_of`, `difference_of` or
/// `product_of` gives of them, whenever that gives anything. It gives a number only of two numbers of one kind, and
/// their texts' sorts are then one, so `numbers_written` writes something.
pub proof fn numbers_written_mean(
    m: Model,
    scope: Seq<(Seq<char>, Val)>,
    word: Seq<char>,
    first: Written,
    second: Written,
    one: Value,
    two: Value,
    made: Step<Value>,
    written: Written,
)
    requires
        word == "+"@ || word == "-"@ || word == "*"@,
        stands_for(m, scope, first, one),
        stands_for(m, scope, second, two),
        one_kind(one, two) ==> gives_number(one, worked_on_values(word, one, two), made),
        !one_kind(one, two) ==> made is Err,
        made is Ok,
    ensures
        is_number_sort(first.sort) && first.sort == second.sort,
        written.text@ == arithmetic_of(word, first.text@, second.text@) && written.sort == first.sort
            ==> stands_for(m, scope, written, made->Ok_0),
{
    arithmetic_means(m, scope, word, first.text@, second.text@);
}

/// A count of milliseconds taken from another is below zero exactly when the step over values stops on it, and the
/// condition `subtract` puts on the move, that what it wrote is at least zero, holds exactly when the step goes on.
pub proof fn a_count_left_means(
    m: Model,
    scope: Seq<(Seq<char>, Val)>,
    first: Written,
    second: Written,
    one: Value,
    two: Value,
    made: Step<Value>,
    written: Written,
)
    requires
        first.sort == Sort::Count,
        second.sort == Sort::Count,
        stands_for(m, scope, first, one),
        stands_for(m, scope, second, two),
        one_kind(one, two) ==> gives_number(one, worked_on_values("-"@, one, two), made),
        !one_kind(one, two) ==> made is Err,
        written.text@ == arithmetic_of("-"@, first.text@, second.text@),
    ensures
        holds(m, scope, at_least_none_of(written.text@)) == (made is Ok),
{
    arithmetic_means(m, scope, "-"@, first.text@, second.text@);
    at_least_none_means(m, scope, written.text@);
}

/// What `comparison_written` writes of texts standing for two values stands for what `is_below` or `is_at_most`
/// gives of them, whenever that gives anything.
pub proof fn comparison_written_means(
    m: Model,
    scope: Seq<(Seq<char>, Val)>,
    less: bool,
    first: Written,
    second: Written,
    one: Value,
    two: Value,
    made: Step<Value>,
    written: Written,
)
    requires
        stands_for(m, scope, first, one),
        stands_for(m, scope, second, two),
        compares(one, two) ==> is_truth(
            made,
            if less { value_number(one) < value_number(two) } else { value_number(one) <= value_number(two) },
        ),
        !compares(one, two) ==> made is Err,
        made is Ok,
    ensures
        is_number_sort(first.sort) && first.sort == second.sort,
        written.text@ == comparison_of(less, first.text@, second.text@) && written.sort == Sort::Bool
            ==> stands_for(m, scope, written, made->Ok_0),
{
    comparison_means(m, scope, less, first.text@, second.text@);
}

/// What `negation_written` writes of a text standing for a value stands for what `negated` gives of it, whenever that
/// gives anything.
pub proof fn negation_written_means(
    m: Model,
    scope: Seq<(Seq<char>, Val)>,
    first: Written,
    one: Value,
    made: Step<Value>,
    written: Written,
)
    requires
        stands_for(m, scope, first, one),
        match one {
            Value::Int(number) if number.is_well() => gives_number(one, -number.number(), made),
            _ => made is Err,
        },
        made is Ok,
    ensures
        is_number_sort(first.sort),
        written.text@ == one_call("-"@, first.text@) && written.sort == first.sort ==> stands_for(m, scope, written, made->Ok_0),
{
    a_negation_means(m, scope, first.text@);
}

/// What `later_written` writes of texts standing for a moment and a count of milliseconds stands for what `later_by`
/// gives of them, whenever that gives anything.
pub proof fn later_written_means(
    m: Model,
    scope: Seq<(Seq<char>, Val)>,
    moment: Written,
    wait: Written,
    time: Value,
    count: Value,
    made: Step<Value>,
    written: Written,
)
    requires
        stands_for(m, scope, moment, time),
        stands_for(m, scope, wait, count),
        match (time, count) {
            (Value::Time(start), Value::Milliseconds(after)) if start.0.is_well() && after.is_well() =>
                made matches Ok(Value::Time(later)) && later.0.is_well() && later.0.number() == start.0.number() + after.number(),
            _ => made is Err,
        },
        made is Ok,
    ensures
        is_number_sort(moment.sort) && is_number_sort(wait.sort),
        written.text@ == two_call("+"@, moment.text@, wait.text@) && written.sort == Sort::Time
            ==> stands_for(m, scope, written, made->Ok_0),
{
    a_sum_means(m, scope, moment.text@, wait.text@);
}

/// What `between_written` writes of texts standing for two moments stands for what `time_apart` gives of them,
/// whenever that gives anything.
pub proof fn between_written_means(
    m: Model,
    scope: Seq<(Seq<char>, Val)>,
    first: Written,
    second: Written,
    one: Value,
    two: Value,
    made: Step<Value>,
    written: Written,
)
    requires
        stands_for(m, scope, first, one),
        stands_for(m, scope, second, two),
        match (one, two) {
            (Value::Time(earlier), Value::Time(later)) if earlier.0.is_well() && later.0.is_well() =>
                made matches Ok(Value::Milliseconds(apart)) && apart.is_well() && apart.number() == (
                    if earlier.0.number() < later.0.number() {
                        later.0.number() - earlier.0.number()
                    } else {
                        earlier.0.number() - later.0.number()
                    }
                ),
            _ => made is Err,
        },
        made is Ok,
    ensures
        is_number_sort(first.sort) && is_number_sort(second.sort),
        written.text@ == between_of(first.text@, second.text@) && written.sort == Sort::Count
            ==> stands_for(m, scope, written, made->Ok_0),
{
    between_means(m, scope, first.text@, second.text@);
}

/// What `not` writes of a truth written as one term, `not_text` of its text, stands for what `opposite` gives of the
/// truth it stands for, whenever that gives anything.
pub proof fn not_written_means(
    m: Model,
    scope: Seq<(Seq<char>, Val)>,
    first: Written,
    one: Value,
    made: Step<Value>,
    written: Written,
)
    requires
        first.sort == Sort::Bool,
        stands_for(m, scope, first, one),
        match one {
            Value::Bool(truth) => is_truth(made, !truth),
            _ => made is Err,
        },
        made is Ok,
    ensures
        written.text@ == not_of(first.text@) && written.sort == Sort::Bool ==> stands_for(m, scope, written, made->Ok_0),
{
    not_means(m, scope, first.text@);
}
@*/

/*@ } @*/

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub record: Name,
    pub writes: Vec<(Written, Term)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    Written(Written),
    Record(BTreeMap<Name, Term>),
    Table(Table),
    Keys(Table),
    Variant {
        name: Name,
        payload: Option<Box<Term>>,
    },
    Choice {
        condition: String,
        then: Box<Term>,
        otherwise: Box<Term>,
    },
    Items(Vec<Term>),
    /// A map, as which keys it holds and what it holds at each: `has` and `at` are said of `hole`, a name that stands
    /// for any key and is put in for one before either reaches a question.
    Map(Entries),
    /// A set, as which items it holds: `member` is said of `hole`, as a map's `has` is.
    Members(Members),
    NoArm,
    /// What these terms have no form for, named.
    Unknown(Gap),
}

impl Term {
    /// The construct an unknown term in this one names: its own, or the first a choice holds.
    fn gap(&self) -> Option<Gap> {
        match self {
            Term::Unknown(gap) => Some(*gap),
            Term::Choice { then, otherwise, .. } => then.gap().or_else(|| otherwise.gap()),
            Term::Written(_)
            | Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Items(_)
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm => None,
        }
    }

    /// Unknown by the construct this term names, or else by `otherwise`: what these terms can't say of a part they
    /// were given is named by that part's own gap first.
    fn unknown_from(&self, otherwise: Gap) -> Term {
        Term::Unknown(self.gap().unwrap_or(otherwise))
    }

    /// Unknown by the construct the first of two parts names, or else by `otherwise`.
    fn either_unknown(one: &Term, two: &Term, otherwise: Gap) -> Term {
        Term::Unknown(one.gap().or_else(|| two.gap()).unwrap_or(otherwise))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entries {
    /// The sort of its keys, unknown only while it is empty: a map literal says no type.
    pub key: Option<Sort>,
    pub hole: String,
    pub has: String,
    /// What it holds at `hole`, read only where `has` holds there: `NoArm` where it can hold nothing.
    pub at: Box<Term>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Members {
    /// The sort of its items, unknown only while it is empty.
    pub item: Option<Sort>,
    pub hole: String,
    pub member: String,
    /// The same set as a term of its set sort, when these terms can write it (`set_words`): what its size is read of.
    /// Membership is still asked of `member`.
    pub set: Option<Written>,
}

/// `text` with each word that is `hole` written as `by`. A hole is a word no declaration, binder or literal uses, so
/// this puts a key in and touches nothing else; words are split as `Declarations::for_facts` splits them.
fn put_in(text: &str, hole: &str, by: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    for letter in text.chars() {
        if letter == '(' || letter == ')' || letter.is_ascii_whitespace() {
            out.push_str(if word == hole { by } else { &word });
            word.clear();
            out.push(letter);
        } else {
            word.push(letter);
        }
    }
    out.push_str(if word == hole { by } else { &word });
    out
}

/// Whether a hole (`OnSortedTerms::hole`) is in this text, which says something only once a word is put in for it.
fn words_of(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| c == '(' || c == ')' || c.is_ascii_whitespace())
        .filter(|word| !word.is_empty())
        .map(String::from)
}

/// How many definitions away from what a move owes a lighter question still keeps them. A wrong value costs only
/// solver work, never a wrong proof: a lighter question only ever drops conjuncts. Measured on one app, every
/// rule its full question proves also proves at 4 (2 misses 7 of its 13 Sector rules, 3 misses 3).
const LIGHTER_DEPTH: usize = 4;

/// A lighter question to ask before this one. In each move it keeps the namings of names within `LIGHTER_DEPTH`
/// definitions of what the move owes (the last item that names nothing), and every other item that reads no name
/// further away. It only drops conjuncts of the one fact, so its unsat proves this question too. `None` where it would
/// drop nothing.
pub fn lighter_question(question: &str) -> Option<String> {
    let at = question.rfind("(assert ")?;
    let (heading, asserted) = question.split_at(at);
    let fact = asserted.trim_end().strip_prefix("(assert ")?.strip_suffix(')')?;
    let lighter = match items_of(fact) {
        Some(("or", moves)) => {
            let mut each = Vec::new();
            for one in moves {
                each.push(move_within(one, LIGHTER_DEPTH));
            }
            format!("(or {})", each.join(" "))
        }
        Some(_) | None => move_within(fact, LIGHTER_DEPTH),
    };
    (lighter != fact).then(|| format!("{heading}(assert {lighter})\n"))
}

/// A quantifier's text, or its body alone where that settles it: what holds of every value holds of all of them, and
/// what holds of none is held by none, whatever values the sort has.
fn quantified(every: bool, name: &str, sort: &str, body: &str) -> String {
    if (every && is_true(body)) || (!every && is_false(body)) {
        return String::from(body);
    }
    bound_text(every, name, sort, body)
}

/// A write's row with each field it leaves as its record had it (`its_before`, read at the write's id) taken from `row`
/// instead, where `row` still holds that field as the record had it (`before`, read at the key). Wherever the key is the
/// write's id the two are one value, so the merge has nothing to choose and asks nothing of the key; a field some
/// earlier write set is kept as written.
fn untouched_from(written: &Term, its_before: &Term, row: &Term, before: &Term) -> Term {
    let (Term::Record(written), Term::Record(its_before), Term::Record(row), Term::Record(before)) =
        (written, its_before, row, before)
    else {
        return written.clone();
    };
    let mut made = BTreeMap::new();
    for (name, value) in written {
        let kept = match (its_before.get(name), row.get(name), before.get(name)) {
            (Some(was), Some(now), Some(first)) if was == value && now == first => now.clone(),
            (Some(_) | None, Some(_) | None, Some(_) | None) => value.clone(),
        };
        made.insert(name.clone(), kept);
    }
    Term::Record(made)
}

/// The name a naming item `(= k_some_N def)` gives, if it is one.
fn named_by(item: &str) -> Option<&str> {
    let name = item.strip_prefix("(= k_some_")?.split(' ').next()?;
    item.get(3..name.len().saturating_add(10))
}

/// One move's `(and ...)` with only what lies within `depth` definitions of what it owes.
fn move_within(fact: &str, depth: usize) -> String {
    let Some(("and", items)) = items_of(fact) else {
        return String::from(fact);
    };
    let mut defined: BTreeMap<&str, &str> = BTreeMap::new();
    for item in &items {
        if let Some(name) = named_by(item) {
            defined.entry(name).or_insert(item);
        }
    }
    let Some(owed) = items.iter().rev().find(|item| named_by(item).is_none()) else {
        return String::from(fact);
    };
    let mut far: BTreeMap<String, usize> = BTreeMap::new();
    let mut frontier: Vec<String> = words_of(owed)
        .filter(|word| defined.contains_key(word.as_str()))
        .collect();
    for name in &frontier {
        far.insert(name.clone(), 0);
    }
    let mut steps = 0_usize;
    while !frontier.is_empty() && steps < depth {
        steps = steps.saturating_add(1);
        let mut next = Vec::new();
        for name in &frontier {
            let Some(item) = defined.get(name.as_str()) else {
                continue;
            };
            for word in words_of(item) {
                if defined.contains_key(word.as_str()) && !far.contains_key(&word) {
                    far.insert(word.clone(), steps);
                    next.push(word);
                }
            }
        }
        frontier = next;
    }
    let kept: Vec<&str> = items
        .iter()
        .copied()
        .filter(|item| match named_by(item) {
            Some(name) if defined.get(name) == Some(item) => far.get(name).is_some_and(|steps| *steps < depth),
            Some(_) | None => words_of(item)
                .filter(|word| defined.contains_key(word.as_str()))
                .all(|word| far.contains_key(&word)),
        })
        .collect();
    all_of(&kept)
}

/// A list's head and its items, each an atom or a list, if the text is a list.
fn items_of(text: &str) -> Option<(&str, Vec<&str>)> {
    let inside = text.strip_prefix('(')?.strip_suffix(')')?;
    let mut items = Vec::new();
    let (mut depth, mut start) = (0_usize, None);
    for (at, letter) in inside.char_indices() {
        match letter {
            '(' => {
                start = start.or(Some(at));
                depth = depth.saturating_add(1);
            }
            ')' => {
                depth = depth.checked_sub(1)?;
                if let (0, Some(from)) = (depth, start) {
                    items.push(inside.get(from..=at)?);
                    start = None;
                }
            }
            _ if letter.is_ascii_whitespace() => {
                if let (0, Some(from)) = (depth, start) {
                    items.push(inside.get(from..at)?);
                    start = None;
                }
            }
            _ => start = start.or(Some(at)),
        }
    }
    if let Some(from) = start {
        items.push(inside.get(from..)?);
    }
    if depth != 0 || items.is_empty() {
        return None;
    }
    let head = items.remove(0);
    Some((head, items))
}

/// Whether a text is a value written as itself: a number, a constant of a sum or a text.
fn is_literal(text: &str) -> bool {
    literal_number(text).is_some() || (!text.contains(' ') && (text.starts_with("c_") || text.starts_with("t_")))
}

/// `(= text literal)`, said of each arm of the `ite`s `text` is, so a value chosen among literals is compared arm by
/// arm and the literals it is not equal to drop out. `None` past the depth this may go.
fn equal_by_arms(text: &str, literal: &str, depth: DepthLeft) -> Option<String> {
    let below = depth.deeper().ok()?;
    match items_of(text) {
        Some(("ite", arms)) => {
            let [condition, then, otherwise] = arms.as_slice() else {
                return None;
            };
            let then = equal_by_arms(then, literal, below.child())?;
            let otherwise = equal_by_arms(otherwise, literal, below.child())?;
            Some(choose_truth(condition, &then, &otherwise))
        }
        _ => Some(equal_words(text, literal, false)),
    }
}

fn holds_a_hole(text: &str) -> bool {
    text.split(|c: char| c == '(' || c == ')' || c.is_ascii_whitespace())
        .any(|word| {
            word.strip_prefix('x')
                .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        })
}

fn mentions(text: &str, name: &str) -> bool {
    text.split(|c: char| c == '(' || c == ')' || c.is_ascii_whitespace())
        .any(|word| word == name)
}

/// `term` with `hole` written as `by` in every text it holds.
fn term_put_in(term: &Term, hole: &str, by: &str, depth: DepthLeft) -> Step<Term> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    Ok(match term {
        Term::Written(written) => Term::Written(Written {
            text: put_in(&written.text, hole, by),
            sort: written.sort.clone(),
        }),
        Term::Record(fields) => {
            let mut made = BTreeMap::new();
            for (name, part) in fields {
                made.insert(name.clone(), term_put_in(part, hole, by, below.child())?);
            }
            Term::Record(made)
        }
        Term::Table(table) => Term::Table(table_put_in(table, hole, by, below.child())?),
        Term::Keys(table) => Term::Keys(table_put_in(table, hole, by, below.child())?),
        Term::Variant { name, payload } => Term::Variant {
            name: name.clone(),
            payload: match payload {
                Some(payload) => Some(Box::new(term_put_in(payload, hole, by, below.child())?)),
                None => None,
            },
        },
        Term::Choice {
            condition,
            then,
            otherwise,
        } => Term::Choice {
            condition: put_in(condition, hole, by),
            then: Box::new(term_put_in(then, hole, by, below.child())?),
            otherwise: Box::new(term_put_in(otherwise, hole, by, below.child())?),
        },
        Term::Items(items) => {
            let mut made = Vec::new();
            for item in items {
                made.push(term_put_in(item, hole, by, below.child())?);
            }
            Term::Items(made)
        }
        Term::Map(entries) => Term::Map(Entries {
            key: entries.key.clone(),
            hole: entries.hole.clone(),
            has: put_in(&entries.has, hole, by),
            at: Box::new(term_put_in(&entries.at, hole, by, below.child())?),
        }),
        Term::Members(members) => Term::Members(Members {
            item: members.item.clone(),
            hole: members.hole.clone(),
            member: put_in(&members.member, hole, by),
            set: members.set.as_ref().map(|set| Written {
                text: put_in(&set.text, hole, by),
                sort: set.sort.clone(),
            }),
        }),
        Term::NoArm => Term::NoArm,
        Term::Unknown(gap) => Term::Unknown(*gap),
    })
}

fn table_put_in(table: &Table, hole: &str, by: &str, depth: DepthLeft) -> Step<Table> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    let mut writes = Vec::new();
    for (key, row) in &table.writes {
        writes.push((
            Written {
                text: put_in(&key.text, hole, by),
                sort: key.sort.clone(),
            },
            term_put_in(row, hole, by, below.child())?,
        ));
    }
    Ok(Table {
        record: table.record.clone(),
        writes,
    })
}

/// Whether a quantifier in `text` binds a word `by` says, as `bound_text` writes a binder: `((<name> <sort>))`.
fn binds_a_word_of(text: &str, by: &str) -> bool {
    by.split(|c: char| c == '(' || c == ')' || c.is_ascii_whitespace())
        .filter(|word| !word.is_empty())
        .any(|word| text.contains(&format!("(({word} ")))
}

fn term_binds_a_word_of(term: &Term, by: &str, depth: DepthLeft) -> Step<bool> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    Ok(match term {
        Term::Written(written) => binds_a_word_of(&written.text, by),
        Term::Record(fields) => {
            for part in fields.values() {
                if term_binds_a_word_of(part, by, below.child())? {
                    return Ok(true);
                }
            }
            false
        }
        Term::Table(table) | Term::Keys(table) => {
            for (key, row) in &table.writes {
                if binds_a_word_of(&key.text, by) || term_binds_a_word_of(row, by, below.child())? {
                    return Ok(true);
                }
            }
            false
        }
        Term::Variant { payload, .. } => match payload {
            Some(payload) => term_binds_a_word_of(payload, by, below.child())?,
            None => false,
        },
        Term::Choice {
            condition,
            then,
            otherwise,
        } => {
            binds_a_word_of(condition, by)
                || term_binds_a_word_of(then, by, below.child())?
                || term_binds_a_word_of(otherwise, by, below.child())?
        }
        Term::Items(items) => {
            for item in items {
                if term_binds_a_word_of(item, by, below.child())? {
                    return Ok(true);
                }
            }
            false
        }
        Term::Map(entries) => {
            binds_a_word_of(&entries.has, by) || term_binds_a_word_of(&entries.at, by, below.child())?
        }
        Term::Members(members) => {
            binds_a_word_of(&members.member, by)
                || members.set.as_ref().is_some_and(|set| binds_a_word_of(&set.text, by))
        }
        Term::NoArm | Term::Unknown(_) => false,
    })
}

/// Whether any text `term` holds says `name`.
fn term_mentions(term: &Term, name: &str, depth: DepthLeft) -> Step<bool> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    Ok(match term {
        Term::Written(written) => mentions(&written.text, name),
        Term::Record(fields) => {
            for part in fields.values() {
                if term_mentions(part, name, below.child())? {
                    return Ok(true);
                }
            }
            false
        }
        Term::Table(table) | Term::Keys(table) => {
            for (key, row) in &table.writes {
                if mentions(&key.text, name) || term_mentions(row, name, below.child())? {
                    return Ok(true);
                }
            }
            false
        }
        Term::Variant { payload, .. } => match payload {
            Some(payload) => term_mentions(payload, name, below.child())?,
            None => false,
        },
        Term::Choice {
            condition,
            then,
            otherwise,
        } => {
            mentions(condition, name)
                || term_mentions(then, name, below.child())?
                || term_mentions(otherwise, name, below.child())?
        }
        Term::Items(items) => {
            for item in items {
                if term_mentions(item, name, below.child())? {
                    return Ok(true);
                }
            }
            false
        }
        Term::Map(entries) => mentions(&entries.has, name) || term_mentions(&entries.at, name, below.child())?,
        Term::Members(members) => {
            mentions(&members.member, name) || members.set.as_ref().is_some_and(|set| mentions(&set.text, name))
        }
        Term::NoArm | Term::Unknown(_) => false,
    })
}

const TRUE: &str = "true";
const FALSE: &str = "false";

fn is_true(text: &str) -> bool {
    text == TRUE
}

fn is_false(text: &str) -> bool {
    text == FALSE
}

fn boolean(text: &str) -> Term {
    Term::Written(Written {
        text: String::from(text),
        sort: Sort::Bool,
    })
}

fn truth(value: bool) -> Term {
    boolean(if value { TRUE } else { FALSE })
}

fn short_hash(text: &str) -> String {
    let hex = sha256(text.as_bytes()).hex();
    let short = hex.len().checked_div(size_of::<u32>()).unwrap_or(hex.len());
    hex.chars().take(short).collect()
}

fn word_with(word: &str, part: &Name) -> String {
    let letters = part.as_str();
    format!("{word}{}{letters}", letters.len())
}

fn type_text(ty: &Type, depth: DepthLeft) -> Step<String> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    Ok(match ty {
        Type::Bool => "b".to_string(),
        Type::Int => "i".to_string(),
        Type::Text => "t".to_string(),
        Type::Time => "m".to_string(),
        Type::Milliseconds => "c".to_string(),
        Type::Blob => "l".to_string(),
        Type::Bytes => "y".to_string(),
        Type::User => "u".to_string(),
        Type::Principal => "p".to_string(),
        Type::Id(_) => "d".to_string(),
        Type::ForeignId(alias) => format!("f<{}>", alias.as_str()),
        Type::List(item) => format!("L<{}>", type_text(item, below.child())?),
        Type::Set(item) => format!("S<{}>", type_text(item, below.child())?),
        Type::Map(key, value) => format!(
            "M<{},{}>",
            type_text(key, below.child())?,
            type_text(value, below.child())?
        ),
        Type::Record(fields) => {
            let mut text = "R<".to_string();
            for (name, field) in fields {
                text.push_str(name.as_str());
                text.push(':');
                text.push_str(&type_text(field, below.child())?);
                text.push(',');
            }
            text.push('>');
            text
        }
        Type::Sum(variants) => {
            let mut text = "U<".to_string();
            for (name, payload) in variants {
                text.push_str(name.as_str());
                if let Some(payload) = payload {
                    text.push(':');
                    text.push_str(&type_text(payload, below.child())?);
                }
                text.push(',');
            }
            text.push('>');
            text
        }
    })
}

#[derive(Clone, Debug)]
struct Declared {
    text: String,
    needs: Vec<String>,
    is_sort: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Declarations {
    all: BTreeMap<String, Declared>,
    word_of: BTreeMap<String, String>,
    texts: BTreeMap<String, String>,
    types: BTreeMap<String, String>,
    /// Each `g_child_id_<part>` declared, with the words of its id sort and its part's sort, for the fact that
    /// `g_parent_of` gives back the parent a child's id was made from (`OpaqueId::child`, `OpaqueId::parent_of_child`).
    child_ids: BTreeMap<String, (String, String)>,
    /// The facts each declared function is pinned by (`quotient_by`, `list_words`): asserted after every declaration,
    /// and only where a question reads that function.
    facts: BTreeMap<String, Vec<String>>,
    /// A definition a question asked for a model gives a function in place of its declaration and its facts: one a
    /// solver can build a model of, where a function pinned by a quantified fact has none (`quotient_by`).
    for_models: BTreeMap<String, String>,
}

impl Declarations {
    fn add_with_facts(&mut self, name: &str, text: String, needs: Vec<String>, facts: Vec<String>) -> String {
        let name = self.add(name, text, needs, false);
        self.facts.entry(name.clone()).or_insert(facts);
        name
    }

    fn add(&mut self, name: &str, text: String, needs: Vec<String>, is_sort: bool) -> String {
        let name: String = String::from(name);
        self.all
            .entry(name.clone())
            .or_insert(Declared { text, needs, is_sort });
        self.word_of.insert(name.clone(), name.clone());
        name
    }

    /// The names a question of these facts declares, in the order it declares them, and the text literals it reads.
    fn order_for(&self, facts: &str) -> (Vec<String>, Vec<String>) {
        let mut wanted: BTreeMap<String, ()> = BTreeMap::new();
        let mut literals: Vec<String> = Vec::new();
        for word in facts.split(|c: char| c == '(' || c == ')' || c.is_ascii_whitespace()) {
            if word.is_empty() {
                continue;
            }
            if let Some((owner, _)) = self.word_of.get_key_value(word) {
                let owner = self.word_of.get(owner).unwrap_or(owner);
                wanted.insert(owner.clone(), ());
            }
            if let Some((literal, _)) = self.texts.get_key_value(word)
                && !literals.contains(literal)
            {
                literals.push(literal.clone());
            }
        }
        let mut pending: Vec<String> = wanted.keys().cloned().collect();
        let mut order: Vec<String> = Vec::new();
        for _ in 0..self.all.len().saturating_add(1) {
            let mut still = Vec::new();
            for name in pending {
                let needs = self
                    .all
                    .get(&name)
                    .map(|declared| declared.needs.as_slice())
                    .unwrap_or_default();
                let not_in: Vec<String> = needs.iter().filter(|need| !order.contains(need)).cloned().collect();
                if not_in.is_empty() {
                    if !order.contains(&name) {
                        order.push(name);
                    }
                } else {
                    still.extend(not_in);
                    still.push(name);
                }
            }
            pending = still;
            if pending.is_empty() {
                break;
            }
        }
        (order, literals)
    }

    /// A question's declarations for these facts, with each fact a function it reads is pinned by.
    pub fn for_facts(&self, facts: &str) -> String {
        self.text_for(facts, false)
    }

    /// The same for a question asked for a model: a function with a definition for models has it in place of its
    /// declaration and facts.
    pub fn for_a_model(&self, facts: &str) -> String {
        self.text_for(facts, true)
    }

    /// The names a question of these facts declares.
    pub fn names_for(&self, facts: &str) -> BTreeSet<String> {
        self.order_for(facts).0.into_iter().collect()
    }

    fn text_for(&self, facts: &str, for_a_model: bool) -> String {
        let (order, mut literals) = self.order_for(facts);
        let defined = |name: &String| for_a_model.then(|| self.for_models.get(name)).flatten();
        let mut sorts = String::new();
        let mut functions = String::new();
        for name in &order {
            if let Some(declared) = self.all.get(name) {
                let into = if declared.is_sort { &mut sorts } else { &mut functions };
                into.push_str(defined(name).unwrap_or(&declared.text));
                into.push('\n');
            }
        }
        let mut text = sorts;
        text.push_str(&functions);
        for name in order.iter().filter(|name| defined(name).is_none()) {
            for fact in self.facts.get(name).map(Vec::as_slice).unwrap_or_default() {
                text.push_str(&format!("(assert {fact})\n"));
            }
        }
        // A child's id names its parent: the parent of the id made of a parent and a part is that parent, so a rule
        // that climbs from a child to its parent can be proven, not only enforced.
        if order.iter().any(|name| name == "g_parent_of") {
            for name in &order {
                if let Some((id, part)) = self.child_ids.get(name) {
                    text.push_str(&format!(
                        "(assert (forall ((g_of {id}) (g_part {part})) (= (g_parent_of ({name} g_of g_part)) g_of)))\n"
                    ));
                }
            }
        }
        if let [_, _, ..] = literals.as_slice() {
            literals.sort();
            let words: Vec<&str> = literals.iter().map(|literal| &**literal).collect();
            text.push_str(&format!("(assert (distinct {}))\n", words.join(" ")));
        }
        text
    }
}

/// A move, as its record type, its action and its own record's case.
type Moving = (Name, Name, Option<bool>);

/// A body a move ran over a collection's items: on the items `there` says, of `binder` (its name and sort) where it
/// ranges over more than one, the conditions it said of each (`said`), and, for a bind, what it held of each where
/// these terms say it.
struct Ran {
    binder: Option<(String, String)>,
    there: String,
    said: Vec<String>,
    /// Stop conditions from a `for_all` body while reading a rule: exact only while the `for_all` stays positive.
    pos_said: Vec<String>,
    held: Option<String>,
}

enum EachOrder {
    /// Filter, transform, fold: runs on every item, never short-circuits.
    Every,
    /// Bind (`for_all` / `exists`) over a set or keys (`Term::Keys`, `Term::Items` from `make_set`, `Term::Members`),
    /// short-circuiting on `stop_on` (`false` for `for_all`, `true` for `exists`).
    Bind { stop_on: bool },
}

/// Whether `premise` syntactically implies `goal` by classical propositional structure (identical text, `true`/`false`,
/// conjunct of `premise`, double negation on `premise`, or conjuncts/disjuncts of `goal`).
fn is_implied_by(premise: &str, goal: &str, depth: DepthLeft) -> bool {
    if premise == goal || is_true(goal) || is_false(premise) {
        return true;
    }
    let Ok(below) = depth.deeper() else {
        return false;
    };
    if let Some(("and", items)) = items_of(premise)
        && items.iter().any(|item| is_implied_by(item, goal, below.child()))
    {
        return true;
    }
    if let Some(("not", items)) = items_of(premise)
        && let [inner] = items.as_slice()
        && let Some(("not", inner_items)) = items_of(inner)
        && let [double] = inner_items.as_slice()
        && is_implied_by(double, goal, below.child())
    {
        return true;
    }
    if let Some(("and", items)) = items_of(goal) {
        return items.iter().all(|item| is_implied_by(premise, item, below.child()));
    }
    if let Some(("or", items)) = items_of(goal) {
        return items.iter().any(|item| is_implied_by(premise, item, below.child()));
    }
    false
}

impl Ran {
    /// `what`, said of every item the body ran on, or with `every` false, of some item.
    fn over(&self, every: bool, what: &str) -> String {
        let body = if every {
            implies_text(&self.there, what)
        } else {
            all_of(&[self.there.as_str(), what])
        };
        match &self.binder {
            Some((name, sort)) => quantified(every, name, sort, &body),
            None => body,
        }
    }
}

pub struct OnSortedTerms<'a> {
    app: &'a App,
    action: Option<&'a Action>,
    own: Option<(Name, bool)>,
    declared: Declarations,
    sums: BTreeMap<String, SortedMap<Name, Option<Type>>>,
    /// Each sum's sort, with the word of each of its variants' constructors.
    constructors: BTreeMap<String, BTreeMap<Name, String>>,
    records: BTreeMap<String, SortedMap<Name, Type>>,
    /// Each map's sort, with the types of its keys and values, and each set's, with its items' type.
    maps: BTreeMap<String, (Type, Type)>,
    sets: BTreeMap<String, Type>,
    /// Each list's sort, with its items' type (`list_words`).
    lists: BTreeMap<String, Type>,
    in_a_move: bool,
    /// Whether a rule's truth is being read (`begin_reading` .. `truth_read`), so partial operations (`Table::get`,
    /// `Map::get`, etc.) record the conditions that keep evaluation from stopping with an error (`rule_reads_true`).
    in_reading: Cell<bool>,
    /// The first construct that kept these terms from saying a stop condition while reading a rule.
    read_dropped: Option<Gap>,
    /// Stop conditions from an unordered `for_all` while reading a rule: exact only while the `for_all` stays in
    /// positive position (dropped to `read_dropped` if negated, compared, branched on when false, or packed in a value).
    read_positive: Vec<String>,
    /// Each branch the term being read is under: its condition, or, where these terms can't say it, why not (a choice
    /// by what has no form).
    under: Vec<Result<String, Gap>>,
    /// How many bodies over a collection's items the term being read is in (`in_a_body`).
    bodies: usize,
    /// Each binder over a table's keys, with an id the binder is not: in the part of a bind that leaves out the moved
    /// record and the ids written in that table (`bind`).
    apart: Vec<(String, String)>,
    conditions: Vec<String>,
    /// The move under way.
    moving: Option<Moving>,
    /// Each move a condition of which these terms could not say, with the first construct that kept them from it: it
    /// is left out of the move's conditions, which a question that assumes them may do, but one that asks them to hold
    /// may not (`dropped_a_condition`).
    dropped_in: Vec<(Moving, Gap)>,
    next_binder: u64,
    next_fresh: u64,
    next_hole: u64,
    /// Each text a move has named, with its name, so a text said again is said by the same name.
    named: BTreeMap<String, Written>,
    /// Each condition that only names a text: true of some value of its name whatever the move, so a question may
    /// always assume it, even one that asks the move's other conditions to hold (`only_names`).
    namings: BTreeSet<String>,
    /// This move's conditions that name a text: on no path, since each holds of its name whatever the move.
    name_conditions: Vec<String>,
    /// The word of each fold's total so far: a map whose keys it says can't be read (`fold`).
    unreadable: BTreeSet<String>,
    /// The construct whose unknown term the last truth a question reads stopped on (`truth_read`), if one did: cleared
    /// as each move's reading and each reading begins, so it names only what stopped the reading under way.
    gap_read: Cell<Option<Gap>>,
    /// Whether its questions are asked for a model (`for_a_model`), and the names those it gave declare.
    for_a_model: bool,
    asked_names: RefCell<BTreeSet<String>>,
}

pub fn rows_before(app: &App) -> Tables<Term> {
    let mut tables = BTreeMap::new();
    for record in &app.records {
        tables.insert(
            record.name.clone(),
            Term::Table(Table {
                record: record.name.clone(),
                writes: Vec::new(),
            }),
        );
    }
    tables
}

/// The words a list's sort is read with (`list_words`): its length, its item at a position, the empty list, the list
/// with one more item, all but its first, and two lists one after the other, and its items' sort.
struct ListWords {
    length: String,
    nth: String,
    empty: String,
    then: String,
    rest: String,
    joined: String,
    item: Sort,
}

/// The words a set's sort is read with (`set_words`): its size, the empty set, the set with one item put in or taken
/// out, two sets joined, met, or one less the other, and its items' sort. Membership keeps its own word, `sm_`.
struct SetWords {
    size: String,
    empty: String,
    with: String,
    without: String,
    joined: String,
    met: String,
    less: String,
    item: Sort,
}

/// How two sets make a third: what either holds, what both hold, or what the first holds and the second doesn't.
#[derive(Clone, Copy)]
enum SetJoin {
    Join,
    Meet,
    Less,
}

const ID_SORT: &str = "s_id";
pub const MOVED: &str = "k_moved";

/// The word of an input a caller gives a move of `action`: by the action's name, and its record's too where another
/// type declares a move of that name.
fn input_word(app: &App, action: &Action, key: &Name) -> String {
    let named = if app.shares_move_name(action) {
        word_with(&word_with("iq_", &action.record), &action.name)
    } else {
        word_with("i_", &action.name)
    };
    word_with(&named, key)
}

/// The words a map of this sort is read by: whether it holds a key, and what it holds there.
fn map_words(sort: &str) -> (String, String) {
    let hash = sort.strip_prefix("s_o").unwrap_or_default();
    (format!("mh_{hash}"), format!("mg_{hash}"))
}

impl<'a> OnSortedTerms<'a> {
    pub fn new(app: &'a App) -> Self {
        Self {
            app,
            action: None,
            own: None,
            declared: Declarations::default(),
            sums: BTreeMap::new(),
            constructors: BTreeMap::new(),
            records: BTreeMap::new(),
            maps: BTreeMap::new(),
            sets: BTreeMap::new(),
            lists: BTreeMap::new(),
            in_a_move: false,
            in_reading: Cell::new(false),
            read_dropped: None,
            read_positive: Vec::new(),
            under: Vec::new(),
            bodies: 0,
            apart: Vec::new(),
            conditions: Vec::new(),
            moving: None,
            dropped_in: Vec::new(),
            next_binder: 0,
            next_fresh: 0,
            next_hole: 0,
            named: BTreeMap::new(),
            namings: BTreeSet::new(),
            name_conditions: Vec::new(),
            unreadable: BTreeSet::new(),
            gap_read: Cell::new(None),
            for_a_model: false,
            asked_names: RefCell::new(BTreeSet::new()),
        }
    }

    /// The same, for questions asked for a model of a move ([`Self::vocabulary`]).
    pub fn for_a_model(app: &'a App) -> Self {
        Self {
            for_a_model: true,
            ..Self::new(app)
        }
    }

    /// A whole question asserting this: its declarations, then the assertion.
    pub fn question_of(&self, asserted: &str) -> String {
        let mut text = if self.for_a_model {
            self.asked_names.borrow_mut().extend(self.declared.names_for(asserted));
            self.declared.for_a_model(asserted)
        } else {
            self.declared.for_facts(asserted)
        };
        text.push_str(asserted);
        text
    }

    /// What each word the questions asked for a model declare means, for a move of `action`: each input a caller gives
    /// it and each field of the row it moves that they read, each with the term that says it and its sort; each sum's
    /// constructors, text constant and map's words they declare. Each is the word this side names it by, so a model of
    /// them reads back with no reading of their text.
    pub fn vocabulary(&mut self, action: &Action) -> Vocabulary {
        let names = self.asked_names.borrow().clone();
        let mut vocabulary = Vocabulary::default();
        for key in action
            .input
            .keys
            .iter()
            .filter(|key| matches!(key.source, InputSource::Caller))
        {
            let word = input_word(self.app, action, &key.name);
            if !names.contains(&word) || matches!(key.ty, Type::Record(_)) {
                continue;
            }
            if let Ok(sort) = self.sort_of(&key.ty, DepthLeft::of(RECURSION)) {
                vocabulary.inputs.push(Said {
                    name: key.name.clone(),
                    ty: key.ty.clone(),
                    term: word,
                    sort: String::from(sort.word()),
                });
            }
        }
        if names.contains(MOVED)
            && let Some(record) = self.app.record(&action.record)
        {
            for field in &record.fields {
                let word = word_with(&word_with("f_", &record.name), &field.name);
                if !names.contains(&word) || matches!(field.ty, Type::Record(_)) {
                    continue;
                }
                if let Ok(sort) = self.sort_of(&field.ty, DepthLeft::of(RECURSION)) {
                    vocabulary.fields.push(Said {
                        name: field.name.clone(),
                        ty: field.ty.clone(),
                        term: format!("({word} {MOVED})"),
                        sort: String::from(sort.word()),
                    });
                }
            }
        }
        for (sort, constructors) in &self.constructors {
            if names.contains(sort) {
                vocabulary.constructors.insert(sort.clone(), constructors.clone());
            }
        }
        for (word, text) in &self.declared.texts {
            if names.contains(word) {
                vocabulary.texts.insert(word.clone(), text.clone());
            }
        }
        vocabulary.text_sort = names.contains(TEXT_SORT);
        for (sort, (key, value)) in self.maps.clone() {
            let (has, get) = map_words(&sort);
            if !names.contains(&sort) || !names.contains(&has) {
                continue;
            }
            let (Ok(key_sort), Ok(value_sort)) = (
                self.sort_of(&key, DepthLeft::of(RECURSION)),
                self.sort_of(&value, DepthLeft::of(RECURSION)),
            ) else {
                continue;
            };
            vocabulary.maps.insert(
                sort,
                MapWords {
                    get: names.contains(&get).then_some(get),
                    has,
                    key_sort: String::from(key_sort.word()),
                    value_sort: String::from(value_sort.word()),
                },
            );
        }
        vocabulary
    }

    pub fn moved_id(&mut self) -> Term {
        let sort = self.id_sort();
        let text = self.constant(MOVED, &sort);
        Term::Written(Written { text, sort })
    }

    pub fn begin_move(&mut self, action: &'a Action, own: Option<bool>) {
        self.action = Some(action);
        self.own = own.map(|exists| (action.record.clone(), exists));
        self.in_a_move = true;
        self.in_reading.set(false);
        self.read_dropped = None;
        self.read_positive.clear();
        self.moving = Some((action.record.clone(), action.name.clone(), own));
        self.under.clear();
        self.conditions.clear();
        self.name_conditions.clear();
        self.named.clear();
        if action.sources == Sources::Imported {
            self.imported_times_in_order();
        }
    }

    /// An import's times reach its step only in order, first move, entry, last move and now, each no later than the
    /// next: the kernel refuses any other import before its step (`CheckedInput::imported_times_in_order`). So each is
    /// a condition of the move, as a guard's is.
    fn imported_times_in_order(&mut self) {
        let mut times = Vec::new();
        for which in [ImportedTime::First, ImportedTime::Entered, ImportedTime::Last] {
            times.push(self.imported(which));
        }
        times.push(self.now());
        for pair in times.iter().zip(times.iter().skip(1)) {
            if let (Ok(earlier), Ok(later)) = pair {
                let in_order = Self::comparison(earlier, later, false);
                if let Some(text) = self.truth_text(&in_order) {
                    self.goes_through_only_if(&text);
                }
            }
        }
    }

    pub fn end_move(&mut self) -> Vec<String> {
        self.in_a_move = false;
        self.moving = None;
        self.under.clear();
        let mut conditions = core::mem::take(&mut self.name_conditions);
        conditions.append(&mut self.conditions);
        conditions
    }

    /// A question's fact with each condition that only names a text (`only_names`) left out of every `and` in which
    /// nothing else kept reads its name. A name read nowhere else in that `and` can be its text's value whatever the
    /// rest says, so the fact holds of some state exactly when the one it was holds of some state.
    pub fn unread_namings_dropped(&self, fact: &str) -> String {
        self.pruned(fact, DepthLeft::of(RECURSION))
            .unwrap_or_else(|| String::from(fact))
    }

    fn pruned(&self, text: &str, depth: DepthLeft) -> Option<String> {
        let below = depth.deeper().ok()?;
        match items_of(text) {
            Some(("or", items)) => {
                let mut parts = Vec::new();
                for item in items {
                    parts.push(self.pruned(item, below.child())?);
                }
                Some(format!("(or {})", parts.join(" ")))
            }
            Some(("and", items)) => {
                let mut kept = Vec::new();
                let mut namings = Vec::new();
                for item in items {
                    if self.namings.contains(item) {
                        namings.push(item);
                    } else {
                        kept.push(self.pruned(item, below.child())?);
                    }
                }
                let mut words: BTreeSet<String> = kept.iter().flat_map(|one| words_of(one)).collect();
                loop {
                    let (read, unread): (Vec<&str>, Vec<&str>) = namings.into_iter().partition(|naming| {
                        items_of(naming)
                            .and_then(|(_, sides)| sides.first().copied())
                            .is_some_and(|name| words.contains(name))
                    });
                    namings = unread;
                    if read.is_empty() {
                        break;
                    }
                    for naming in read {
                        words.extend(words_of(naming));
                        kept.push(String::from(naming));
                    }
                }
                Some(all_of(&as_texts(&kept)))
            }
            _ => Some(String::from(text)),
        }
    }

    /// Does this condition of a move only name a text (`named`)?
    pub fn only_names(&self, condition: &str) -> bool {
        self.namings.contains(condition)
    }

    /// Did a move of this action, in this case of its own record, have a condition these terms could not say, and so
    /// left out of its conditions?
    pub fn dropped_a_condition(&self, action: &Action, own: Option<bool>) -> bool {
        self.dropped_by(action, own).is_some()
    }

    /// The construct that kept these terms from saying a condition of a move of this action, in this case of its own
    /// record, where they left one out: the first, where they left out more.
    pub fn dropped_by(&self, action: &Action, own: Option<bool>) -> Option<Gap> {
        self.dropped_in
            .iter()
            .find(|((record, name, case), _)| record.same(&action.record) && name.same(&action.name) && *case == own)
            .map(|(_, gap)| *gap)
    }

    /// Leaves a condition of the move or rule reading under way out of its conditions, which this construct kept these
    /// terms from saying.
    fn drop_condition(&mut self, gap: Gap) {
        if let (true, Some(moving)) = (self.in_a_move, &self.moving)
            && !self.dropped_in.iter().any(|(dropped, _)| dropped == moving)
        {
            self.dropped_in.push((moving.clone(), gap));
        } else if self.in_reading.get() {
            self.read_dropped.get_or_insert(gap);
        }
    }

    /// Leaves a condition out that these terms could say, but not on the path the move is on: under a branch they
    /// can't say, named by why they can't. Under none, which is outside a move, there is no condition to leave out.
    fn drop_under_a_branch(&mut self) {
        if let Some(gap) = self.under.iter().find_map(|branch| branch.as_ref().err().copied()) {
            self.drop_condition(gap);
        }
    }

    /// Runs a body over a collection's items with the conditions it says kept apart, and gives them back with what it
    /// made, for the caller to say of every item it ran on (`goes_through_each`). Nothing a body says is named
    /// (`named`), since it can read the body's item.
    fn in_a_body<Made>(&mut self, run: impl FnOnce(&mut Self) -> Made) -> (Made, Vec<String>, Vec<String>) {
        let around = core::mem::take(&mut self.conditions);
        let around_pos = core::mem::take(&mut self.read_positive);
        self.bodies = self.bodies.saturating_add(1);
        let made = run(self);
        self.bodies = self.bodies.saturating_sub(1);
        (
            made,
            core::mem::replace(&mut self.conditions, around),
            core::mem::replace(&mut self.read_positive, around_pos),
        )
    }

    /// Records a rule-reading stop condition that is exact only while the enclosing expression stays in positive
    /// position (from an unordered `for_all`).
    fn goes_through_positive(&mut self, text: &str) {
        if !self.in_reading.get() || is_true(text) {
            return;
        }
        if self.under.iter().any(Result::is_err) {
            self.drop_under_a_branch();
            return;
        }
        if !self.read_positive.iter().any(|said| said == text) {
            self.read_positive.push(String::from(text));
        }
    }

    /// Drops positive-only rule conditions when their boolean result may be negated, compared, branched on when false,
    /// or packed into a composite value.
    fn drop_positive_if_reading(&mut self) {
        if self.in_reading.get() && !self.read_positive.is_empty() {
            self.drop_condition(Gap::StopsInABody);
        }
    }

    /// The conditions bodies said, as conditions of the move or rule reading. A filter, a transform and a fold run
    /// their body on every item and stop where it stops on any (`Every`). A bind stops at the first item whose body
    /// gives `stop_on` (`for_all` false, `exists` true): in a move this is a necessary condition (`any_of(every_one,
    /// deciding)`); in a rule reading (`in_reading`), tautologies already implied by `ran.there` are stripped, ordered
    /// lists use exact left-to-right prefixes, unordered `exists` with non-tautological stop conditions drops to
    /// unknown, and unordered `for_all` records `every_one` in `read_positive` (exact in positive position).
    fn goes_through_each(&mut self, runs: &[Ran], order: EachOrder) {
        if runs.iter().all(|ran| ran.said.is_empty() && ran.pos_said.is_empty()) {
            return;
        }
        if self.in_reading.get() {
            self.read_through_each(runs, order);
            return;
        }
        let stop_on = match order {
            EachOrder::Every => None,
            EachOrder::Bind { stop_on } => Some(stop_on),
        };
        let each: Vec<String> = runs
            .iter()
            .filter(|ran| !ran.said.is_empty())
            .map(|ran| ran.over(true, &all_of(&as_texts(&ran.said))))
            .collect();
        let every_one = all_of(&as_texts(&each));
        let text = match stop_on {
            None => every_one,
            Some(stop_on) => {
                let deciding: Vec<String> = runs
                    .iter()
                    .map(|ran| {
                        let gives = match (&ran.held, stop_on) {
                            (Some(held), true) => held.clone(),
                            (Some(held), false) => not_text(held),
                            (None, _) => String::from(TRUE),
                        };
                        let mut held_up = ran.said.clone();
                        held_up.push(gives);
                        ran.over(false, &all_of(&as_texts(&held_up)))
                    })
                    .collect();
                any_of(&[every_one.as_str(), any_of(&as_texts(&deciding)).as_str()])
            }
        };
        self.goes_through_only_if(&text);
    }

    fn read_through_each(&mut self, runs: &[Ran], order: EachOrder) {
        let stripped = |there: &str, items: &[String]| -> Vec<String> {
            items
                .iter()
                .filter(|one| !is_implied_by(there, one, DepthLeft::of(RECURSION)))
                .cloned()
                .collect()
        };
        match order {
            EachOrder::Every => {
                if runs.iter().any(|ran| !stripped(&ran.there, &ran.pos_said).is_empty()) {
                    self.drop_condition(Gap::StopsInABody);
                    return;
                }
                let each: Vec<String> = runs
                    .iter()
                    .filter_map(|ran| {
                        let kept = stripped(&ran.there, &ran.said);
                        (!kept.is_empty()).then(|| ran.over(true, &all_of(&as_texts(&kept))))
                    })
                    .collect();
                if !each.is_empty() {
                    self.goes_through_only_if(&all_of(&as_texts(&each)));
                }
            }
            EachOrder::Bind { stop_on } => {
                let mut each: Vec<String> = Vec::new();
                for ran in runs {
                    let mut kept = stripped(&ran.there, &ran.said);
                    kept.extend(stripped(&ran.there, &ran.pos_said));
                    if !kept.is_empty() {
                        each.push(ran.over(true, &all_of(&as_texts(&kept))));
                    }
                }
                if each.is_empty() {
                    return;
                }
                if stop_on {
                    // `exists` over a set with an unguarded stop condition depends on iteration order.
                    self.drop_condition(Gap::StopsInABody);
                } else {
                    self.goes_through_positive(&all_of(&as_texts(&each)));
                }
            }
        }
    }

    pub fn reading_of(&mut self, action: &'a Action, own: Option<bool>) {
        self.gap_read.set(None);
        self.action = Some(action);
        self.own = own.map(|exists| (action.record.clone(), exists));
    }

    pub fn own_record_fact(&mut self, record: &Name, exists: bool) -> String {
        let sort = self.id_sort();
        let moved = self.constant(MOVED, &sort);
        let moved = Written { text: moved, sort };
        let name = format!("p_{}", record.as_str());
        let there = self.applied(&name, &[&moved], &Sort::Bool).text;
        if exists { there } else { not_text(&there) }
    }

    pub fn begin_reading(&mut self) {
        self.in_reading.set(true);
        self.under.clear();
        self.conditions.clear();
        self.read_dropped = None;
        self.read_positive.clear();
        self.gap_read.set(None);
        self.next_binder = 0;
    }

    pub fn truth_text(&self, term: &Term) -> Option<String> {
        Self::truth_within(term, DepthLeft::of(RECURSION))
    }

    /// A truth a question reads, as `truth_text` says it: where it has none because of an unknown term or a dropped
    /// stop condition, the construct that stopped it is kept for `gap_read`. When answering a rule reading
    /// (`begin_reading`), any stop conditions collected (`Table::get`, `Map::get`, etc.) are conjoined so the SMT
    /// truth matches `rule_reads_true`.
    pub fn truth_read(&self, term: &Term) -> Option<String> {
        let reading = self.in_reading.replace(false);
        let said = self.truth_text(term);
        if reading {
            if let Some(gap) = self.read_dropped {
                self.gap_read.set(Some(gap));
                return None;
            }
            let Some(text) = said else {
                self.gap_read.set(term.gap());
                return None;
            };
            self.gap_read.set(None);
            if self.conditions.is_empty() && self.read_positive.is_empty() {
                return Some(text);
            }
            let mut parts: Vec<&str> = self
                .conditions
                .iter()
                .chain(self.read_positive.iter())
                .map(String::as_str)
                .collect();
            parts.push(&text);
            return Some(all_of(&parts));
        }
        self.gap_read.set(if said.is_none() { term.gap() } else { None });
        said
    }

    /// The construct that stopped the reading under way, if an unknown term did (`truth_read`).
    pub fn gap_read(&self) -> Option<Gap> {
        self.gap_read.get()
    }

    fn truth_within(term: &Term, depth: DepthLeft) -> Option<String> {
        let below = depth.deeper().ok()?;
        match term {
            Term::Written(Written { text, sort: Sort::Bool }) => Some(text.clone()),
            Term::Choice {
                condition,
                then,
                otherwise,
            } => {
                let then = Self::truth_within(then, below.child())?;
                let otherwise = Self::truth_within(otherwise, below.child())?;
                Some(choose_truth(condition, &then, &otherwise))
            }
            Term::Written(_)
            | Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Items(_)
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => None,
        }
    }

    fn sort_named(&mut self, name: &str) -> Sort {
        let declared = self
            .declared
            .add(name, format!("(declare-sort {name} 0)"), Vec::new(), true);
        Sort::Named(declared)
    }

    fn id_sort(&mut self) -> Sort {
        self.sort_named(ID_SORT)
    }

    fn sort_of(&mut self, ty: &Type, depth: DepthLeft) -> Step<Sort> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        Ok(match ty {
            Type::Bool => Sort::Bool,
            Type::Int => Sort::Int,
            Type::Time => Sort::Time,
            Type::Milliseconds => Sort::Count,
            Type::Text => self.sort_named(TEXT_SORT),
            Type::Blob => self.sort_named("s_blob"),
            Type::Bytes => self.sort_named("s_bytes"),
            Type::User => self.sort_named("s_user"),
            Type::Principal => self.sort_named("s_principal"),
            Type::Id(_) => self.id_sort(),
            Type::ForeignId(_) => self.sort_named("s_foreign"),
            Type::List(_) | Type::Set(_) | Type::Map(..) => {
                let hash = self.word_of_type("s_o", ty, below.child())?;
                let sort = self.sort_named(&format!("s_o{hash}"));
                if let Type::Map(key, value) = ty {
                    self.maps
                        .insert(String::from(sort_name(&sort)), ((**key).clone(), (**value).clone()));
                }
                if let Type::Set(item) = ty {
                    self.sets.insert(String::from(sort_name(&sort)), (**item).clone());
                }
                if let Type::List(item) = ty {
                    self.lists.insert(String::from(sort_name(&sort)), (**item).clone());
                }
                sort
            }
            Type::Record(fields) => {
                let hash = self.word_of_type("s_r", ty, below.child())?;
                let name = format!("s_r{hash}");
                if let Some(known) = self.declared.all.get_key_value(name.as_str()) {
                    return Ok(Sort::Named(known.0.clone()));
                }
                let mut parts = String::new();
                let mut needs = Vec::new();
                let mut words = Vec::new();
                for (field, field_type) in fields {
                    let sort = self.sort_of(field_type, below.child())?;
                    if let Sort::Named(named) = &sort {
                        needs.push(named.clone());
                    }
                    let reader = format!("r_{hash}_{}", field.as_str());
                    parts.push_str(&format!(" ({reader} {})", sort.word()));
                    words.push(reader);
                }
                let constructor = format!("n_{hash}");
                let text = format!("(declare-datatype {name} (({constructor}{parts})))");
                let declared = self.declared.add(&name, text, needs, true);
                words.push(constructor);
                self.own_words(&declared, words);
                self.records.insert(declared.clone(), fields.clone());
                Sort::Named(declared)
            }
            Type::Sum(variants) => {
                let hash = self.word_of_type("s_u", ty, below.child())?;
                let name = format!("s_u{hash}");
                if let Some(known) = self.declared.all.get_key_value(name.as_str()) {
                    return Ok(Sort::Named(known.0.clone()));
                }
                let mut parts = String::new();
                let mut needs = Vec::new();
                let mut words = Vec::new();
                for (variant, payload) in variants {
                    let constructor = format!("c_{hash}_{}", variant.as_str());
                    match payload {
                        Some(payload) => {
                            let sort = self.sort_of(payload, below.child())?;
                            if let Sort::Named(named) = &sort {
                                needs.push(named.clone());
                            }
                            let reader = format!("d_{hash}_{}", variant.as_str());
                            parts.push_str(&format!(" ({constructor} ({reader} {}))", sort.word()));
                            words.push(reader);
                        }
                        None => parts.push_str(&format!(" ({constructor})")),
                    }
                    words.push(constructor);
                }
                let text = format!("(declare-datatype {name} ({}))", parts.trim_start());
                let declared = self.declared.add(&name, text, needs, true);
                self.own_words(&declared, words);
                let constructors = variants
                    .keys()
                    .map(|variant| (variant.clone(), format!("c_{hash}_{}", variant.as_str())))
                    .collect();
                self.constructors.insert(declared.clone(), constructors);
                self.sums.insert(declared.clone(), variants.clone());
                Sort::Named(declared)
            }
        })
    }

    fn word_of_type(&mut self, kind: &str, ty: &Type, depth: DepthLeft) -> Step<String> {
        let text = type_text(ty, depth)?;
        let hash = short_hash(&text);
        let word = format!("{kind}{hash}");
        if self.declared.types.get(&word).is_some_and(|held| *held != text) {
            return Err(StepError::WrongType {
                operation: "two types under one word",
            });
        }
        self.declared.types.insert(word, text);
        Ok(hash)
    }

    fn own_words(&mut self, owner: &str, words: Vec<String>) {
        for word in words {
            self.declared.word_of.insert(word, owner.to_string());
        }
    }

    fn constant(&mut self, name: &str, sort: &Sort) -> String {
        let needs = named(sort);
        self.declared
            .add(name, format!("(declare-const {name} {})", sort.word()), needs, false)
    }

    fn applied(&mut self, name: &str, args: &[&Written], sort: &Sort) -> Written {
        let words: Vec<&str> = args.iter().map(|arg| arg.sort.word()).collect();
        let mut needs = named(sort);
        for arg in args {
            needs.extend(named(&arg.sort));
        }
        let declaration = if args.is_empty() {
            format!("(declare-const {name} {})", sort.word())
        } else {
            format!("(declare-fun {name} ({}) {})", words.join(" "), sort.word())
        };
        let declared = self.declared.add(name, declaration, needs, false);
        let texts: Vec<&str> = args.iter().map(|arg| &*arg.text).collect();
        let text = call_text_of(&declared, &texts);
        Written {
            text,
            sort: sort.clone(),
        }
    }

    fn given(&mut self, name: &str, args: &[&Written], ty: &Type, depth: DepthLeft) -> Step<Term> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        if let Type::Record(fields) = ty {
            let mut made = BTreeMap::new();
            for (field, field_type) in fields {
                let part = word_with(name, field);
                made.insert(field.clone(), self.given(&part, args, field_type, below.child())?);
            }
            return Ok(Term::Record(made));
        }
        let sort = self.sort_of(ty, below.child())?;
        Ok(Term::Written(self.applied(name, args, &sort)))
    }

    fn fresh(&mut self, sort: &Sort) -> Written {
        let at = self.next_fresh;
        self.next_fresh = at.saturating_add(1);
        self.applied(&format!("k_some_{at}"), &[], sort)
    }

    fn text_literal(&mut self, text: &str) -> Term {
        let sort = self.sort_named(TEXT_SORT);
        let name = format!("t_{}", short_hash(text));
        if self.declared.texts.get(&name).is_some_and(|held| held != text) {
            return Term::Unknown(Gap::TextsShareAName);
        }
        let declared = self.constant(&name, &sort);
        self.declared.texts.insert(declared.clone(), String::from(text));
        Term::Written(Written { text: declared, sort })
    }

    fn goes_through_only_if(&mut self, text: &str) {
        if (!self.in_a_move && !self.in_reading.get()) || is_true(text) {
            return;
        }
        // On the path the move is on, which the branches it took around this say (`choose`).
        if self.under.iter().any(Result::is_err) {
            self.drop_under_a_branch();
            return;
        }
        if !self.conditions.iter().any(|said| said == text) {
            self.conditions.push(String::from(text));
        }
    }

    fn base_row(&mut self, record: &Record, id: &Written) -> Step<Term> {
        let mut made = BTreeMap::new();
        for field in &record.fields {
            let name = word_with(&word_with("f_", &record.name), &field.name);
            made.insert(
                field.name.clone(),
                self.given(&name, &[id], &field.ty, DepthLeft::of(RECURSION))?,
            );
        }
        for stamp in STAMP_NAMES {
            let stamp_name = Name::parse(stamp).map_err(|_| StepError::WrongType { operation: "a stamp" })?;
            let name = word_with(&word_with("f_", &record.name), &stamp_name);
            made.insert(
                stamp_name,
                self.given(&name, &[id], &Type::Time, DepthLeft::of(RECURSION))?,
            );
        }
        Ok(Term::Record(made))
    }

    fn is_there(&mut self, table: &Table, key: &Written) -> Term {
        let mut there = if let Some((record, exists)) = &self.own
            && *record == table.record
            && &*key.text == MOVED
        {
            (if *exists { TRUE } else { FALSE }).to_string()
        } else {
            let name = format!("p_{}", table.record.as_str());
            self.applied(&name, &[key], &Sort::Bool).text.to_string()
        };
        for (id, _) in &table.writes {
            there = any_of(&[self.same_key(key, id).as_str(), there.as_str()]);
        }
        boolean(&there)
    }

    /// Whether this key is that written id: false where a bind has left the written ids out (`apart`).
    fn same_key(&self, key: &Written, id: &Written) -> String {
        if self
            .apart
            .iter()
            .any(|(binder, written)| *binder == key.text && *written == id.text)
        {
            return String::from(FALSE);
        }
        equal_texts(key, id)
    }

    fn row_of(&mut self, table: &Table, key: &Written) -> Step<Term> {
        let Some(record) = self.app.record(&table.record) else {
            return Err(StepError::NotDeclared(table.record.clone()));
        };
        let before = self.base_row(record, key)?;
        let mut row = before.clone();
        for (id, written) in &table.writes {
            let same = self.same_key(key, id);
            let its_before = self.base_row(record, id)?;
            let written = untouched_from(written, &its_before, &row, &before);
            row = self.merged(&same, written, row, DepthLeft::of(RECURSION))?;
        }
        Ok(row)
    }

    fn merged(&mut self, condition: &str, then: Term, otherwise: Term, depth: DepthLeft) -> Step<Term> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        if is_true(condition) {
            return Ok(then);
        }
        if is_false(condition) {
            return Ok(otherwise);
        }
        if then == otherwise {
            return Ok(then);
        }
        Ok(match (then, otherwise) {
            (Term::NoArm, other) | (other, Term::NoArm) => other,
            (Term::Unknown(gap), _) | (_, Term::Unknown(gap)) => Term::Unknown(gap),
            (Term::Written(then), Term::Written(otherwise)) if then.sort == otherwise.sort => {
                let text = if then.sort == Sort::Bool {
                    choose_truth(condition, &then.text, &otherwise.text)
                } else {
                    ite_text(condition, &then.text, &otherwise.text)
                };
                Term::Written(Written { text, sort: then.sort })
            }
            (Term::Record(then), Term::Record(otherwise)) if then.keys().eq(otherwise.keys()) => {
                let mut made = BTreeMap::new();
                for ((name, one), other) in then.into_iter().zip(otherwise.into_values()) {
                    made.insert(name, self.merged(condition, one, other, below.child())?);
                }
                Term::Record(made)
            }
            (Term::Variant { name, payload }, Term::Written(other))
                if self.sums.contains_key(sort_name(&other.sort)) =>
            {
                let written = self.variant_in(&name, payload.as_deref(), &other.sort, below.child())?;
                match written {
                    Some(written) => {
                        self.merged(condition, Term::Written(written), Term::Written(other), below.child())?
                    }
                    None => Term::Unknown(Gap::ShapesDiffer),
                }
            }
            (Term::Written(other), Term::Variant { name, payload })
                if self.sums.contains_key(sort_name(&other.sort)) =>
            {
                let written = self.variant_in(&name, payload.as_deref(), &other.sort, below.child())?;
                match written {
                    Some(written) => {
                        self.merged(condition, Term::Written(other), Term::Written(written), below.child())?
                    }
                    None => Term::Unknown(Gap::ShapesDiffer),
                }
            }
            (Term::Items(items), Term::Written(other)) if self.lists.contains_key(sort_name(&other.sort)) => match self
                .items_written(&items, &other.sort, below.child())?
            {
                Some(written) => self.merged(condition, Term::Written(written), Term::Written(other), below.child())?,
                None => Term::Unknown(Gap::ShapesDiffer),
            },
            (Term::Written(other), Term::Items(items)) if self.lists.contains_key(sort_name(&other.sort)) => match self
                .items_written(&items, &other.sort, below.child())?
            {
                Some(written) => self.merged(condition, Term::Written(other), Term::Written(written), below.child())?,
                None => Term::Unknown(Gap::ShapesDiffer),
            },
            (then, otherwise) if matches!(then, Term::Map(_)) || matches!(otherwise, Term::Map(_)) => {
                match (
                    self.entries_of(&then, below.child())?,
                    self.entries_of(&otherwise, below.child())?,
                ) {
                    (Some(first), Some(second)) => self
                        .entries_merged(condition, first, second, below.child())?
                        .map_or(Term::Unknown(Gap::MapOrSetRead), Term::Map),
                    _ => Term::Unknown(Gap::MapOrSetRead),
                }
            }
            (then, otherwise) if matches!(then, Term::Members(_)) || matches!(otherwise, Term::Members(_)) => {
                match (self.members_of(&then)?, self.members_of(&otherwise)?) {
                    (Some(first), Some(second)) => self
                        .members_joined(&first, &second, |one, two| choose_truth(condition, one, two))
                        .map_or(Term::Unknown(Gap::MapOrSetRead), Term::Members),
                    _ => Term::Unknown(Gap::MapOrSetRead),
                }
            }
            (then, otherwise) => Term::Choice {
                condition: String::from(condition),
                then: Box::new(then),
                otherwise: Box::new(otherwise),
            },
        })
    }

    fn variant_in(
        &mut self,
        name: &Name,
        payload: Option<&Term>,
        sort: &Sort,
        depth: DepthLeft,
    ) -> Step<Option<Written>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        let Some(variants) = self.sums.get(sort_name(sort)) else {
            return Ok(None);
        };
        let Some(declared) = variants.get(name).cloned() else {
            return Ok(None);
        };
        let constructor = self.constructor_of(sort, name);
        let text = match (declared, payload) {
            (None, None) => constructor,
            (Some(ty), Some(payload)) => {
                let payload_sort = self.sort_of(&ty, below.child())?;
                let Some(inner) = self.written_as(payload, &payload_sort, below.child())? else {
                    return Ok(None);
                };
                one_call_text(&constructor, &inner.text)
            }
            (None, Some(_)) | (Some(_), None) => return Ok(None),
        };
        Ok(Some(Written {
            text,
            sort: sort.clone(),
        }))
    }

    fn written_as(&mut self, term: &Term, sort: &Sort, depth: DepthLeft) -> Step<Option<Written>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        Ok(match term {
            Term::Written(written) if written.sort == *sort => Some(written.clone()),
            Term::Variant { name, payload } => self.variant_in(name, payload.as_deref(), sort, below.child())?,
            Term::Choice {
                condition,
                then,
                otherwise,
            } => {
                let then = self.written_as(then, sort, below.child())?;
                let otherwise = self.written_as(otherwise, sort, below.child())?;
                match (then, otherwise) {
                    (Some(then), Some(otherwise)) if *sort == Sort::Bool => Some(Written {
                        text: choose_truth(condition, &then.text, &otherwise.text),
                        sort: sort.clone(),
                    }),
                    (Some(then), Some(otherwise)) => Some(Written {
                        text: ite_text(condition, &then.text, &otherwise.text),
                        sort: sort.clone(),
                    }),
                    _ => None,
                }
            }
            Term::Record(fields) => {
                let Some(types) = self.records.get(sort_name(sort)).cloned() else {
                    return Ok(None);
                };
                let hash = sort_name(sort).strip_prefix("s_r").unwrap_or_default().to_string();
                let mut parts = Vec::new();
                for (field, ty) in &types {
                    let field_sort = self.sort_of(ty, below.child())?;
                    let Some(value) = fields.get(field) else {
                        return Ok(None);
                    };
                    let Some(written) = self.written_as(value, &field_sort, below.child())? else {
                        return Ok(None);
                    };
                    parts.push(written.text);
                }
                Some(Written {
                    text: call_text_of(&format!("n_{hash}"), &as_texts(&parts)),
                    sort: sort.clone(),
                })
            }
            Term::Items(items) => self.items_written(items, sort, below.child())?,
            Term::Written(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => None,
        })
    }

    fn constructor_of(&self, sort: &Sort, name: &Name) -> String {
        let hash = sort_name(sort).strip_prefix("s_u").unwrap_or_default();
        format!("c_{hash}_{}", name.as_str())
    }

    fn literal_within(&mut self, value: &Value, depth: DepthLeft) -> Step<Term> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        if let Some(written) = literal_written(value) {
            return Ok(Term::Written(written));
        }
        Ok(match value {
            Value::Bool(holds) => truth(*holds),
            Value::Int(number) => Term::Written(Written {
                text: number_literal(number),
                sort: Sort::Int,
            }),
            Value::Milliseconds(number) => Term::Written(Written {
                text: number_literal(number),
                sort: Sort::Count,
            }),
            Value::Time(time) => Term::Written(Written {
                text: number_literal(&time.0),
                sort: Sort::Time,
            }),
            Value::Text(text) => self.text_literal(text),
            Value::Sum { variant, payload } => {
                let payload = match payload {
                    Some(payload) => Some(Box::new(self.literal_within(payload, below.child())?)),
                    None => None,
                };
                Term::Variant {
                    name: variant.clone(),
                    payload,
                }
            }
            Value::Record(fields) => {
                let mut made = BTreeMap::new();
                for (name, field) in fields {
                    made.insert(name.clone(), self.literal_within(field, below.child())?);
                }
                Term::Record(made)
            }
            Value::List(items) => {
                let mut made = Vec::new();
                for item in items {
                    made.push(self.literal_within(item, below.child())?);
                }
                Term::Items(made)
            }
            Value::Set(items) => {
                let mut made = Vec::new();
                for item in items {
                    made.push(self.literal_within(item, below.child())?);
                }
                Term::Items(made)
            }
            Value::Map(entries) => {
                let mut made = Vec::new();
                for (key, value) in entries.iter() {
                    made.push((
                        self.literal_within(key, below.child())?,
                        self.literal_within(value, below.child())?,
                    ));
                }
                return self.make_map(made);
            }
            Value::Blob(_)
            | Value::Bytes(_)
            | Value::Id { .. }
            | Value::ForeignId { .. }
            | Value::User(_)
            | Value::Principal(_) => Term::Unknown(Gap::OpaqueLiteral),
        })
    }

    fn equal_within(&mut self, one: &Term, two: &Term, depth: DepthLeft) -> Step<Term> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        Ok(match (one, two) {
            (Term::Unknown(gap), _) | (_, Term::Unknown(gap)) => Term::Unknown(*gap),
            (Term::NoArm, _) | (_, Term::NoArm) => Term::Unknown(Gap::ShapesDiffer),
            (Term::Written(first), Term::Written(second)) => {
                let by_arms = match (is_literal(&first.text), is_literal(&second.text)) {
                    _ if first.sort != second.sort || first.sort == Sort::Bool => None,
                    (false, true) => equal_by_arms(&first.text, &second.text, below.child()),
                    (true, false) => equal_by_arms(&second.text, &first.text, below.child()),
                    (true, true) | (false, false) => None,
                };
                if let Some(said) = by_arms {
                    boolean(&said)
                } else if first.sort == second.sort {
                    boolean(&equal_texts(first, second))
                } else {
                    Term::Unknown(Gap::ShapesDiffer)
                }
            }
            (
                Term::Choice {
                    condition,
                    then,
                    otherwise,
                },
                other,
            )
            | (
                other,
                Term::Choice {
                    condition,
                    then,
                    otherwise,
                },
            ) => {
                let first = self.equal_within(then, other, below.child())?;
                let second = self.equal_within(otherwise, other, below.child())?;
                self.merged(condition, first, second, below.child())?
            }
            (Term::Record(first), Term::Record(second)) => {
                if !first.keys().eq(second.keys()) {
                    return Ok(truth(false));
                }
                let mut all = Vec::new();
                for ((_, one_part), two_part) in first.iter().zip(second.values()) {
                    let same = self.equal_within(one_part, two_part, below.child())?;
                    let Some(text) = Self::truth_within(&same, below.child()) else {
                        return Ok(same.unknown_from(Gap::ShapesDiffer));
                    };
                    all.push(text);
                }
                boolean(&all_of(&as_texts(&all)))
            }
            (
                Term::Variant { name, payload },
                Term::Variant {
                    name: other,
                    payload: other_payload,
                },
            ) => {
                if name != other {
                    return Ok(truth(false));
                }
                match (payload, other_payload) {
                    (None, None) => truth(true),
                    (Some(first), Some(second)) => self.equal_within(first, second, below.child())?,
                    (None, Some(_)) | (Some(_), None) => truth(false),
                }
            }
            (Term::Variant { .. }, Term::Written(written)) | (Term::Written(written), Term::Variant { .. }) => {
                let variant = if matches!(one, Term::Variant { .. }) { one } else { two };
                let Term::Variant { name, payload } = variant else {
                    return Ok(Term::Unknown(Gap::ShapesDiffer));
                };
                match self.variant_in(name, payload.as_deref(), &written.sort, below.child())? {
                    Some(value) => boolean(&equal_texts(&value, written)),
                    None => Term::Unknown(Gap::ShapesDiffer),
                }
            }
            (Term::Record(_), Term::Written(written)) | (Term::Written(written), Term::Record(_)) => {
                let record = if matches!(one, Term::Record(_)) { one } else { two };
                match self.written_as(record, &written.sort, below.child())? {
                    Some(value) => boolean(&equal_texts(&value, written)),
                    None => Term::Unknown(Gap::ShapesDiffer),
                }
            }
            (Term::Items(_), Term::Written(written)) | (Term::Written(written), Term::Items(_))
                if self.lists.contains_key(sort_name(&written.sort)) =>
            {
                let items = if matches!(one, Term::Items(_)) { one } else { two };
                match self.written_as(items, &written.sort, below.child())? {
                    Some(value) => boolean(&equal_texts(&value, written)),
                    None => Term::Unknown(Gap::ShapesDiffer),
                }
            }
            _ => Term::Unknown(Gap::ShapesDiffer),
        })
    }

    fn number_of(one: &Term) -> Option<&Written> {
        match one {
            Term::Written(written) if written.sort.is_number() => Some(written),
            Term::Written(_)
            | Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Choice { .. }
            | Term::Items(_)
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => None,
        }
    }

    fn arithmetic(one: &Term, two: &Term, word: &str) -> Term {
        match (Self::number_of(one), Self::number_of(two)) {
            (Some(first), Some(second)) => {
                numbers_written(word, first, second).map_or(Term::Unknown(Gap::ShapesDiffer), Term::Written)
            }
            _ => Term::either_unknown(one, two, Gap::ShapesDiffer),
        }
    }

    /// A quotient, or with `left` a remainder, of a number by a literal, truncated toward zero as the step divides
    /// (`integers::truncates`). The quotient by `c` is `q_by_c`, a function its declaration pins to that quotient with
    /// linear facts (`quotient_by`), so the question needs no division of the solver's, which the checker can't
    /// replay. A divisor that is not a literal stays a gap: dividing by zero stops a move and makes a rule false, and a
    /// rule's reading has no condition to say a divisor isn't zero.
    fn divided_by_literal(&mut self, one: &Term, two: &Term, left: bool) -> Term {
        let gap = if left { Gap::Remainder } else { Gap::Divide };
        let (Some(first), Some(second)) = (Self::number_of(one), Self::number_of(two)) else {
            return Term::either_unknown(one, two, gap);
        };
        if first.sort != second.sort || !matches!(first.sort, Sort::Int | Sort::Count) {
            return Term::Unknown(Gap::ShapesDiffer);
        }
        let Some((negative, digits)) = literal_digits(&second.text) else {
            return Term::Unknown(gap);
        };
        if digits.bytes().all(|digit| digit == b'0') {
            // Dividing by zero stops the step, said only where the move's conditions keep that (as `get` does).
            if self.in_a_move && self.under.iter().all(Result::is_ok) {
                self.goes_through_only_if(FALSE);
                return Term::NoArm;
            }
            self.drop_under_a_branch();
            return Term::Unknown(gap);
        }
        let quotient = call_text_of(&self.quotient_by(digits), &[first.text.as_str()]);
        let text = if left {
            arithmetic_text("-", &first.text, &arithmetic_text("*", digits, &quotient))
        } else if negative {
            one_call_text("-", &quotient)
        } else {
            quotient
        };
        let made = Written {
            text,
            sort: first.sort.clone(),
        };
        if made.sort == Sort::Count {
            // A count of milliseconds below none stops the step, as `subtract` says.
            self.goes_through_only_if(&at_least_none_text(&made.text));
        }
        Term::Written(made)
    }

    /// The function giving a number's quotient by `digits`, a number above zero, truncated toward zero, declared with
    /// the facts that make it that: of `a` at or above zero, `c*q <= a < c*q + c`, and below zero, `c*q - c < a <= c*q`.
    /// Truncated division satisfies them, so they can make no question's facts contradict each other.
    fn quotient_by(&mut self, digits: &str) -> String {
        let name = format!("q_by_{digits}");
        let times = format!("(* {digits} ({name} q_of))");
        let fact = format!(
            "(forall ((q_of Int)) (and \
             (=> (>= q_of 0) (and (<= {times} q_of) (< q_of (+ {times} {digits})))) \
             (=> (< q_of 0) (and (< (- {times} {digits}) q_of) (<= q_of {times})))))"
        );
        let name =
            self.declared
                .add_with_facts(&name, format!("(declare-fun {name} (Int) Int)"), Vec::new(), vec![fact]);
        // For a model, the same quotient by the solver's own division, which a model can be built of: `digits` is above
        // zero here, as `divided_by_literal` asks only that.
        self.declared.for_models.entry(name.clone()).or_insert(format!(
            "(define-fun {name} ((q_of Int)) Int (ite (>= q_of 0) (div q_of {digits}) (- (div (- q_of) {digits}))))"
        ));
        name
    }

    /// A calendar part said as a function of the time, from 1 to `most` where it has one; facts the step's calendar
    /// satisfies, so they can make no question's facts contradict each other.
    fn calendar_part(&mut self, name: &str, at: &str, most: Option<&str>) -> String {
        let facts = most
            .map(|most| {
                let part = one_call_text(name, "cal_of");
                format!("(forall ((cal_of Int)) (and (<= 1 {part}) (<= {part} {most})))")
            })
            .into_iter()
            .collect();
        let declared = self
            .declared
            .add_with_facts(name, format!("(declare-fun {name} (Int) Int)"), Vec::new(), facts);
        one_call_text(&declared, at)
    }

    /// Of a number at or above none, how many whole `unit`s it holds past its whole `next`s, each `many` units: its
    /// quotient by `unit` less `many` times its quotient by `next`.
    fn left_over(&mut self, number: &str, unit: &str, many: &str, next: &str) -> String {
        let units = call_text_of(&self.quotient_by(unit), &[number]);
        let nexts = call_text_of(&self.quotient_by(next), &[number]);
        arithmetic_text("-", &units, &arithmetic_text("*", many, &nexts))
    }

    /// The words of this list sort, declared with facts that finite sequences satisfy, an item past either end being
    /// some one value of its sort: a length is at or above none, the empty list has none, one more item adds one and is
    /// at the old length, all but the first of a list with any has one less and each item one place on, and two lists
    /// one after the other have both lengths and the first's items before the second's. `None` for a sort no list has,
    /// and for items that are truths, which these terms choose between with no `ite`.
    fn list_words(&mut self, sort: &Sort, depth: DepthLeft) -> Step<Option<ListWords>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        let Some(item_type) = self.lists.get(sort_name(sort)).cloned() else {
            return Ok(None);
        };
        let item = self.sort_of(&item_type, below.child())?;
        if item == Sort::Bool {
            return Ok(None);
        }
        let (list, of) = (sort.word().to_string(), item.word().to_string());
        let words = ListWords {
            length: format!("l_len_{list}"),
            nth: format!("l_nth_{list}"),
            empty: format!("l_nil_{list}"),
            then: format!("l_app_{list}"),
            rest: format!("l_tl_{list}"),
            joined: format!("l_cat_{list}"),
            item,
        };
        let ListWords {
            length: len,
            nth,
            empty: nil,
            then: app,
            rest: tl,
            joined: cat,
            ..
        } = &words;
        // Each word is declared on its own with its own facts, so a question pays only for the words it reads; a fact
        // reads only words its declaration needs. Positions are guarded at or above none wherever a fact moves them.
        let list_needs = named(sort);
        let mut item_needs = list_needs.clone();
        item_needs.extend(named(&words.item));
        let with = |mut needs: Vec<String>, words: &[&String]| {
            needs.extend(words.iter().map(|word| (*word).clone()));
            needs
        };
        self.declared.add_with_facts(
            len,
            format!("(declare-fun {len} ({list}) Int)"),
            list_needs.clone(),
            vec![format!("(forall ((l_of {list})) (>= ({len} l_of) 0))")],
        );
        self.declared.add_with_facts(
            nth,
            format!("(declare-fun {nth} ({list} Int) {of})"),
            item_needs.clone(),
            Vec::new(),
        );
        self.declared.add_with_facts(
            nil,
            format!("(declare-const {nil} {list})"),
            with(list_needs.clone(), &[len]),
            vec![format!("(= ({len} {nil}) 0)")],
        );
        self.declared.add_with_facts(
            app,
            format!("(declare-fun {app} ({list} {of}) {list})"),
            with(item_needs.clone(), &[len, nth]),
            vec![
                format!("(forall ((l_of {list}) (l_item {of})) (= ({len} ({app} l_of l_item)) (+ ({len} l_of) 1)))"),
                format!(
                    "(forall ((l_of {list}) (l_item {of}) (l_at Int)) (=> (>= l_at 0) (= ({nth} ({app} l_of l_item) l_at) \
                     (ite (= l_at ({len} l_of)) l_item ({nth} l_of l_at)))))"
                ),
            ],
        );
        self.declared.add_with_facts(
            tl,
            format!("(declare-fun {tl} ({list}) {list})"),
            with(item_needs.clone(), &[len, nth]),
            vec![
                format!("(forall ((l_of {list})) (=> (> ({len} l_of) 0) (= ({len} ({tl} l_of)) (- ({len} l_of) 1))))"),
                format!(
                    "(forall ((l_of {list}) (l_at Int)) (=> (and (> ({len} l_of) 0) (>= l_at 0)) \
                     (= ({nth} ({tl} l_of) l_at) ({nth} l_of (+ l_at 1)))))"
                ),
            ],
        );
        self.declared.add_with_facts(
            cat,
            format!("(declare-fun {cat} ({list} {list}) {list})"),
            with(item_needs, &[len, nth]),
            vec![
                format!(
                    "(forall ((l_of {list}) (l_two {list})) (= ({len} ({cat} l_of l_two)) (+ ({len} l_of) ({len} l_two))))"
                ),
                format!(
                    "(forall ((l_of {list}) (l_two {list}) (l_at Int)) (=> (>= l_at 0) (= ({nth} ({cat} l_of l_two) l_at) \
                     (ite (< l_at ({len} l_of)) ({nth} l_of l_at) ({nth} l_two (- l_at ({len} l_of)))))))"
                ),
            ],
        );
        Ok(Some(words))
    }

    /// A list of these items as a term of this list sort: each added to the empty list in turn.
    fn items_written(&mut self, items: &[Term], sort: &Sort, depth: DepthLeft) -> Step<Option<Written>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        let Some(words) = self.list_words(sort, below.child())? else {
            return Ok(None);
        };
        let mut text = words.empty.clone();
        for item in items {
            let Some(written) = self.written_as(item, &words.item, below.child())? else {
                return Ok(None);
            };
            text = call_text_of(&words.then, &[text.as_str(), written.text.as_str()]);
        }
        Ok(Some(Written {
            text,
            sort: sort.clone(),
        }))
    }

    /// The sort of a list this term says, when one is written: a list of literal items has none of its own.
    fn list_sort_of(term: &Term) -> Option<Sort> {
        match term {
            Term::Written(written) => Some(written.sort.clone()),
            Term::Choice { then, otherwise, .. } => Self::list_sort_of(then).or_else(|| Self::list_sort_of(otherwise)),
            Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Items(_)
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => None,
        }
    }

    /// This list as a term of a list sort with its words, if one is written in it.
    fn list_written(&mut self, list: &Term) -> Step<Option<(Written, ListWords)>> {
        let Some(sort) = Self::list_sort_of(list) else {
            return Ok(None);
        };
        let Some(words) = self.list_words(&sort, DepthLeft::of(RECURSION))? else {
            return Ok(None);
        };
        Ok(self
            .written_as(list, &sort, DepthLeft::of(RECURSION))?
            .map(|written| (written, words)))
    }

    /// A step that stops here, where the list has no such item: said where the move's conditions keep it, as `get` does
    /// of a map with no key, and anywhere else this construct's gap.
    fn stops_here(&mut self, gap: Gap) -> Term {
        if self.in_a_move && self.under.iter().all(Result::is_ok) {
            self.goes_through_only_if(FALSE);
            return Term::NoArm;
        }
        self.drop_under_a_branch();
        Term::Unknown(gap)
    }

    /// The item at this position, or `None` past either end of a literal list; a list's item where its length is
    /// written only in a move, which a position past its ends stops, since a rule has no condition to say so.
    fn item_at(&mut self, list: &Term, position: &Term, gap: Gap) -> Step<Term> {
        let Some(at) = Self::number_of(position).filter(|at| at.sort == Sort::Int) else {
            return Ok(Term::either_unknown(list, position, gap));
        };
        if let Term::Items(items) = list
            && let Some((false, digits)) = literal_digits(&at.text)
        {
            return Ok(match digits.parse::<usize>().ok().and_then(|place| items.get(place)) {
                Some(item) => item.clone(),
                None => self.stops_here(gap),
            });
        }
        if !self.in_a_move {
            return Ok(list.unknown_from(gap));
        }
        let Some((written, words)) = self.list_written(list)? else {
            return Ok(list.unknown_from(gap));
        };
        let length = one_call_text(&words.length, &written.text);
        let within = all_of(&[
            comparison_text(false, "0", &at.text).as_str(),
            comparison_text(true, &at.text, &length).as_str(),
        ]);
        self.goes_through_only_if(&within);
        Ok(Term::Written(Written {
            text: call_text_of(&words.nth, &[written.text.as_str(), at.text.as_str()]),
            sort: words.item,
        }))
    }

    fn comparison(one: &Term, two: &Term, less: bool) -> Term {
        match (Self::number_of(one), Self::number_of(two)) {
            // One number against itself: never below itself, and never above.
            (Some(first), Some(second)) if first == second => Term::Written(Written {
                text: String::from(if less { FALSE } else { TRUE }),
                sort: Sort::Bool,
            }),
            (Some(first), Some(second)) => {
                comparison_written(less, first, second).map_or(Term::Unknown(Gap::ShapesDiffer), Term::Written)
            }
            _ => Term::either_unknown(one, two, Gap::ShapesDiffer),
        }
    }

    fn bind<Body>(&mut self, over: &Term, body: &mut Body, every: bool) -> Step<Term>
    where
        Body: FnMut(&mut Self, &Term) -> Step<Term>,
    {
        match over {
            Term::Keys(table) => {
                let at = self.next_binder;
                self.next_binder = at.saturating_add(1);
                let name = format!("v{at}");
                let sort = self.id_sort();
                let var = Written {
                    text: String::from(name.as_str()),
                    sort: sort.clone(),
                };
                // The moved record and each id written in this table, each as itself, then every other key, known to be
                // none of them (`apart`): the same claim, with no other key's row asking again whether it is one.
                let mut written: Vec<Written> = Vec::new();
                if self.own.as_ref().is_some_and(|(record, _)| *record == table.record)
                    && let Term::Written(moved) = self.moved_id()
                {
                    written.push(moved);
                }
                for (id, _) in &table.writes {
                    if !written.iter().any(|one| one.text == id.text) {
                        written.push(id.clone());
                    }
                }
                // Every key's body runs, so the conditions each says are the move's (`goes_through_each`), even where
                // what one holds can't be said.
                let mut runs = Vec::new();
                let mut said = Vec::new();
                let mut others = Vec::new();
                let mut unknown = None;
                for id in &written {
                    let (ran, one) = self.bound_at(table, id, body, every)?;
                    runs.extend(ran);
                    match one {
                        Ok(one) => said.push(one),
                        Err(gone) => {
                            unknown.get_or_insert(gone);
                        }
                    }
                    others.push(not_text(&equal_texts(&var, id)));
                }
                let kept = self.apart.len();
                self.apart
                    .extend(written.iter().map(|id| (name.clone(), id.text.clone())));
                let rest = self.bound_at(table, &var, body, every);
                self.apart.truncate(kept);
                let (ran, rest) = rest?;
                let others = all_of(&as_texts(&others));
                if let Some(mut ran) = ran {
                    ran.there = all_of(&[others.as_str(), ran.there.as_str()]);
                    ran.binder = Some((name.clone(), String::from(sort.word())));
                    runs.push(ran);
                }
                self.goes_through_each(&runs, EachOrder::Bind { stop_on: !every });
                if let Some(unknown) = unknown {
                    return Ok(unknown);
                }
                let rest = match rest {
                    Ok(rest) => rest,
                    Err(unknown) => return Ok(unknown),
                };
                let rest = if every {
                    implies_text(&others, &rest)
                } else {
                    all_of(&[&*others, &*rest])
                };
                said.push(quantified(every, &name, sort.word(), &rest));
                let said = as_texts(&said);
                Ok(boolean(&if every { all_of(&said) } else { any_of(&said) }))
            }
            Term::Items(items) => {
                let mut runs = Vec::new();
                let mut said = Vec::new();
                let mut unknown = None;
                for item in items {
                    let (held, inside, pos_inside) = self.in_a_body(|side| body(side, item));
                    let held = held?;
                    let text = self.truth_text(&held);
                    match &text {
                        Some(text) => said.push(text.clone()),
                        None => {
                            unknown.get_or_insert(held.unknown_from(Gap::ShapesDiffer));
                        }
                    }
                    runs.push(Ran {
                        binder: None,
                        there: String::from(TRUE),
                        said: inside,
                        pos_said: pos_inside,
                        held: text,
                    });
                }
                self.goes_through_each(&runs, EachOrder::Bind { stop_on: !every });
                if let Some(unknown) = unknown {
                    return Ok(unknown);
                }
                let said = as_texts(&said);
                Ok(boolean(&if every { all_of(&said) } else { any_of(&said) }))
            }
            Term::Written(_)
            | Term::Record(_)
            | Term::Table(_)
            | Term::Variant { .. }
            | Term::Choice { .. }
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => {
                let Some(members) = self.members_of(over)? else {
                    return Ok(over.unknown_from(Gap::MapOrSetRead));
                };
                if is_false(&members.member) {
                    return Ok(truth(every));
                }
                let Some(sort) = members.item.clone() else {
                    return Ok(Term::Unknown(Gap::MapOrSetRead));
                };
                let name = self.binder();
                let var = Written {
                    text: name.clone(),
                    sort: sort.clone(),
                };
                let there = put_in(&members.member, &members.hole, &name);
                let (held, inside, pos_inside) = self.in_a_body(|side| body(side, &Term::Written(var)));
                let held = held?;
                let text = self.truth_text(&held);
                self.goes_through_each(
                    &[Ran {
                        binder: Some((name.clone(), String::from(sort.word()))),
                        there: there.clone(),
                        said: inside,
                        pos_said: pos_inside,
                        held: text.clone(),
                    }],
                    EachOrder::Bind { stop_on: !every },
                );
                let Some(held) = text else {
                    return Ok(held.unknown_from(Gap::ShapesDiffer));
                };
                let body = if every {
                    implies_text(&there, &held)
                } else {
                    all_of(&[&*there, &*held])
                };
                Ok(boolean(&quantified(every, &name, sort.word(), &body)))
            }
        }
    }

    /// The words of this set sort, declared with facts that finite sets satisfy, of items of any sort with at least
    /// one value: a size is at or above none, and at least one where anything is held; the empty set holds nothing and
    /// has none; one item added holds it too and has one more unless it was held, one item taken out holds it no more
    /// and has one less if it was; a join holds what either holds and has at least either's size and at most both's;
    /// a meet holds what both hold and has at most either's; what one holds and the other doesn't is at most the
    /// first's size and at least it less the other's. `None` for a sort no set has, and for items that are truths.
    fn set_words(&mut self, sort: &Sort, depth: DepthLeft) -> Step<Option<SetWords>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        let Some(item_type) = self.sets.get(sort_name(sort)).cloned() else {
            return Ok(None);
        };
        let item = self.sort_of(&item_type, below.child())?;
        if item == Sort::Bool {
            return Ok(None);
        }
        let hash = sort_name(sort).strip_prefix("s_o").unwrap_or_default().to_string();
        // Membership is the word every set of this sort is asked with (`members_of`), declared as it declares it.
        let held = format!("sm_{hash}");
        self.applied(
            &held,
            &[
                &Written {
                    text: String::new(),
                    sort: sort.clone(),
                },
                &Written {
                    text: String::new(),
                    sort: item.clone(),
                },
            ],
            &Sort::Bool,
        );
        let (set, of) = (sort.word().to_string(), item.word().to_string());
        let words = SetWords {
            size: format!("ss_n_{set}"),
            empty: format!("ss_e_{set}"),
            with: format!("ss_i_{set}"),
            without: format!("ss_d_{set}"),
            joined: format!("ss_u_{set}"),
            met: format!("ss_m_{set}"),
            less: format!("ss_x_{set}"),
            item,
        };
        let SetWords {
            size: n,
            empty,
            with,
            without,
            joined,
            met,
            less,
            ..
        } = &words;
        let mut needs = named(sort);
        needs.extend(named(&words.item));
        needs.push(held.clone());
        let and = |words: &[&String]| {
            let mut all = needs.clone();
            all.extend(words.iter().map(|word| (*word).clone()));
            all
        };
        let two = format!("((s_of {set}) (s_two {set}))");
        let holds = |made: &str, how: &str| {
            format!("(forall ((s_of {set}) (s_two {set}) (s_at {of})) (= ({held} {made} s_at) {how}))")
        };
        self.declared.add_with_facts(
            n,
            format!("(declare-fun {n} ({set}) Int)"),
            needs.clone(),
            vec![
                format!("(forall ((s_of {set})) (>= ({n} s_of) 0))"),
                format!("(forall ((s_of {set}) (s_at {of})) (=> ({held} s_of s_at) (>= ({n} s_of) 1)))"),
            ],
        );
        self.declared.add_with_facts(
            empty,
            format!("(declare-const {empty} {set})"),
            and(&[n]),
            vec![
                format!("(= ({n} {empty}) 0)"),
                format!("(forall ((s_at {of})) (not ({held} {empty} s_at)))"),
            ],
        );
        self.declared.add_with_facts(
            with,
            format!("(declare-fun {with} ({set} {of}) {set})"),
            and(&[n]),
            vec![
                format!(
                    "(forall ((s_of {set}) (s_item {of}) (s_at {of})) (= ({held} ({with} s_of s_item) s_at) \
                     (or ({held} s_of s_at) (= s_at s_item))))"
                ),
                format!(
                    "(forall ((s_of {set}) (s_item {of})) (= ({n} ({with} s_of s_item)) \
                     (+ ({n} s_of) (ite ({held} s_of s_item) 0 1))))"
                ),
            ],
        );
        self.declared.add_with_facts(
            without,
            format!("(declare-fun {without} ({set} {of}) {set})"),
            and(&[n]),
            vec![
                format!(
                    "(forall ((s_of {set}) (s_item {of}) (s_at {of})) (= ({held} ({without} s_of s_item) s_at) \
                     (and ({held} s_of s_at) (not (= s_at s_item)))))"
                ),
                format!(
                    "(forall ((s_of {set}) (s_item {of})) (= ({n} ({without} s_of s_item)) \
                     (- ({n} s_of) (ite ({held} s_of s_item) 1 0))))"
                ),
                // What the facts above already say, said of the set it was taken from, so a solver that instantiates
                // by matching terms finds it: an item still held leaves a size of at least one.
                format!(
                    "(forall ((s_of {set}) (s_item {of}) (s_at {of})) (=> (and ({held} s_of s_at) (not (= s_at s_item))) \
                     (>= ({n} ({without} s_of s_item)) 1)))"
                ),
            ],
        );
        self.declared.add_with_facts(
            joined,
            format!("(declare-fun {joined} ({set} {set}) {set})"),
            and(&[n]),
            vec![
                holds(
                    &format!("({joined} s_of s_two)"),
                    &format!("(or ({held} s_of s_at) ({held} s_two s_at))"),
                ),
                format!(
                    "(forall {two} (and (>= ({n} ({joined} s_of s_two)) ({n} s_of)) \
                     (>= ({n} ({joined} s_of s_two)) ({n} s_two)) \
                     (<= ({n} ({joined} s_of s_two)) (+ ({n} s_of) ({n} s_two)))))"
                ),
            ],
        );
        self.declared.add_with_facts(
            met,
            format!("(declare-fun {met} ({set} {set}) {set})"),
            and(&[n]),
            vec![
                holds(
                    &format!("({met} s_of s_two)"),
                    &format!("(and ({held} s_of s_at) ({held} s_two s_at))"),
                ),
                format!(
                    "(forall {two} (and (<= ({n} ({met} s_of s_two)) ({n} s_of)) \
                     (<= ({n} ({met} s_of s_two)) ({n} s_two))))"
                ),
                format!(
                    "(forall ((s_of {set}) (s_two {set}) (s_at {of})) (=> (and ({held} s_of s_at) ({held} s_two s_at)) \
                     (>= ({n} ({met} s_of s_two)) 1)))"
                ),
            ],
        );
        self.declared.add_with_facts(
            less,
            format!("(declare-fun {less} ({set} {set}) {set})"),
            and(&[n]),
            vec![
                holds(
                    &format!("({less} s_of s_two)"),
                    &format!("(and ({held} s_of s_at) (not ({held} s_two s_at)))"),
                ),
                format!(
                    "(forall {two} (and (<= ({n} ({less} s_of s_two)) ({n} s_of)) \
                     (>= ({n} ({less} s_of s_two)) (- ({n} s_of) ({n} s_two)))))"
                ),
                format!(
                    "(forall ((s_of {set}) (s_two {set}) (s_at {of})) (=> (and ({held} s_of s_at) (not ({held} s_two s_at))) \
                     (>= ({n} ({less} s_of s_two)) 1)))"
                ),
            ],
        );
        Ok(Some(words))
    }

    /// The sort of a set this term says, when one is written in it.
    fn set_sort_of(&self, term: &Term) -> Option<Sort> {
        match term {
            Term::Written(written) if self.sets.contains_key(sort_name(&written.sort)) => Some(written.sort.clone()),
            Term::Members(members) => members.set.as_ref().map(|set| set.sort.clone()),
            Term::Choice { then, otherwise, .. } => self.set_sort_of(then).or_else(|| self.set_sort_of(otherwise)),
            Term::Written(_)
            | Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Items(_)
            | Term::Map(_)
            | Term::NoArm
            | Term::Unknown(_) => None,
        }
    }

    /// This set as a term of the set sort `sort`, if these terms can write it: stored or given, built by a join, a
    /// meet or a difference of sets they can write, or items written, each added to the empty set in turn.
    fn set_as(&mut self, term: &Term, sort: &Sort, depth: DepthLeft) -> Step<Option<Written>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        Ok(match term {
            Term::Written(written) if written.sort == *sort => Some(written.clone()),
            Term::Members(members) => members.set.clone().filter(|set| set.sort == *sort),
            Term::Items(items) => {
                let Some(words) = self.set_words(sort, below.child())? else {
                    return Ok(None);
                };
                let empty = Written {
                    text: words.empty.clone(),
                    sort: sort.clone(),
                };
                self.items_put(empty, &words.with, items, &words.item, below.child())?
            }
            Term::Choice {
                condition,
                then,
                otherwise,
            } => {
                let then = self.set_as(then, sort, below.child())?;
                let otherwise = self.set_as(otherwise, sort, below.child())?;
                match (then, otherwise) {
                    (Some(then), Some(otherwise)) => Some(Written {
                        text: ite_text(condition, &then.text, &otherwise.text),
                        sort: sort.clone(),
                    }),
                    _ => None,
                }
            }
            Term::Written(_)
            | Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Map(_)
            | Term::NoArm
            | Term::Unknown(_) => None,
        })
    }

    /// `set` with each of `items` put in or taken out by `word`, one after another.
    fn items_put(
        &mut self,
        set: Written,
        word: &str,
        items: &[Term],
        item: &Sort,
        depth: DepthLeft,
    ) -> Step<Option<Written>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        let mut text = set.text;
        for one in items {
            let Some(written) = self.written_as(one, item, below.child())? else {
                return Ok(None);
            };
            text = call_text_of(word, &[text.as_str(), written.text.as_str()]);
        }
        Ok(Some(Written { text, sort: set.sort }))
    }

    /// Two sets joined, met or one less the other, as a term of their set sort, if these terms can write both. Items
    /// joined to a set or taken out of it are put in or taken out one at a time, so its size moves by each exactly.
    fn set_joined(&mut self, how: SetJoin, one: &Term, two: &Term) -> Step<Option<Written>> {
        let below = || DepthLeft::of(RECURSION);
        let Some(sort) = self.set_sort_of(one).or_else(|| self.set_sort_of(two)) else {
            return Ok(None);
        };
        let Some(words) = self.set_words(&sort, below())? else {
            return Ok(None);
        };
        let one_by_one = match (how, one, two) {
            (SetJoin::Join, _, Term::Items(items)) => Some((one, &words.with, items)),
            (SetJoin::Join, Term::Items(items), _) => Some((two, &words.with, items)),
            (SetJoin::Less, _, Term::Items(items)) => Some((one, &words.without, items)),
            _ => None,
        };
        if let Some((set, word, items)) = one_by_one {
            let Some(set) = self.set_as(set, &sort, below())? else {
                return Ok(None);
            };
            return self.items_put(set, word, items, &words.item, below());
        }
        let (Some(first), Some(second)) = (self.set_as(one, &sort, below())?, self.set_as(two, &sort, below())?) else {
            return Ok(None);
        };
        let word = match how {
            SetJoin::Join => &words.joined,
            SetJoin::Meet => &words.met,
            SetJoin::Less => &words.less,
        };
        Ok(Some(Written {
            text: call_text_of(word, &[first.text.as_str(), second.text.as_str()]),
            sort,
        }))
    }

    /// This term as one value of a sort, if it is one: written, or a choice between values of one sort.
    fn plainly_written(&mut self, term: &Term, depth: DepthLeft) -> Step<Option<Written>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        Ok(match term {
            Term::Written(written) => Some(written.clone()),
            Term::Choice { then, .. } => match self.plainly_written(then, below.child())? {
                Some(first) => self.written_as(term, &first.sort, below.child())?,
                None => None,
            },
            Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Items(_)
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => None,
        })
    }

    /// How many items are written, each counted once: one that equals an item before it adds none.
    fn items_counted(&mut self, items: &[Term]) -> Step<Term> {
        let mut parts = Vec::new();
        for (at, item) in items.iter().enumerate() {
            let mut before = Vec::new();
            for earlier in &items[..at] {
                let same = self.equal(earlier, item)?;
                let Some(text) = self.truth_text(&same) else {
                    return Ok(same.unknown_from(Gap::Size));
                };
                before.push(text);
            }
            let seen = any_of(&as_texts(&before));
            parts.push(if is_false(&seen) {
                String::from("1")
            } else {
                ite_text(&seen, "0", "1")
            });
        }
        let text = match parts.len() {
            0 => String::from("0"),
            1 => parts.swap_remove(0),
            _ => call_text_of("+", &as_texts(&parts)),
        };
        Ok(Term::Written(Written { text, sort: Sort::Int }))
    }

    /// What a bind over a table's keys says of one key: that it is there implies what the body holds of it, or, for
    /// an exists, both; where either can't be said, the unknown term to give instead. With it, the body's run, whose
    /// conditions the caller says (`goes_through_each`): none where the key's being there can't be said, and the body
    /// doesn't run.
    fn bound_at<Body>(
        &mut self,
        table: &Table,
        key: &Written,
        body: &mut Body,
        every: bool,
    ) -> Step<(Option<Ran>, Result<String, Term>)>
    where
        Body: FnMut(&mut Self, &Term) -> Step<Term>,
    {
        let there = self.is_there(table, key);
        let Some(there) = self.truth_text(&there) else {
            return Ok((None, Err(Term::Unknown(Gap::ShapesDiffer))));
        };
        let (held, inside, pos_inside) = self.in_a_body(|side| body(side, &Term::Written(key.clone())));
        let held = held?;
        let text = self.truth_text(&held);
        let ran = Ran {
            binder: None,
            there: there.clone(),
            said: inside,
            pos_said: pos_inside,
            held: text.clone(),
        };
        let Some(held) = text else {
            return Ok((Some(ran), Err(held.unknown_from(Gap::ShapesDiffer))));
        };
        Ok((
            Some(ran),
            Ok(if every {
                implies_text(&there, &held)
            } else {
                all_of(&[&*there, &*held])
            }),
        ))
    }

    // ---- maps and sets, as which keys or items they hold and what a map holds at each ----
    //
    // A map stored in a field or given as an input is a value of a sort of its own, and what it holds is said by two
    // functions of it, `mh_` (whether it holds a key) and `mg_` (what it holds there), as a record's table is said by
    // `p_` and its fields'. Every other map is said of a hole: `put`, a literal, a merge and `mapBy` (a fold whose
    // body puts each item at itself) write what it holds of any key, from what they were given. A set of a map's keys,
    // or of a list's items, a filter and a difference are said the same way, of a hole, so a bind ranges over exactly
    // what they hold. What these can't say stays unknown, and a rule that reads it gets no question.

    fn hole(&mut self) -> String {
        let at = self.next_hole;
        self.next_hole = at.saturating_add(1);
        format!("x{at}")
    }

    /// A binder over a set said of a hole. Its name is no other binder's, here or in any text a hole is put in, so
    /// putting it in for a hole is captured by no quantifier.
    fn binder(&mut self) -> String {
        let at = self.next_hole;
        self.next_hole = at.saturating_add(1);
        format!("u{at}")
    }

    /// A map's `has` and `at` at this key, unless a quantifier in them binds a word the key says, which putting it in
    /// would capture.
    fn entry_at(&mut self, entries: &Entries, key: &Written) -> Step<Option<(String, Term)>> {
        if binds_a_word_of(&entries.has, &key.text)
            || term_binds_a_word_of(&entries.at, &key.text, DepthLeft::of(RECURSION))?
        {
            return Ok(None);
        }
        Ok(Some((
            put_in(&entries.has, &entries.hole, &key.text),
            term_put_in(&entries.at, &entries.hole, &key.text, DepthLeft::of(RECURSION))?,
        )))
    }

    /// A text that is more than a word, named: a constant the move's conditions say is equal to it wherever it is
    /// said, which says nothing more of the move than the text does, so what reads it twice, or merges on it field by
    /// field, doubles no text. The same text keeps one name. Named only in a move, outside any binder, and when no
    /// hole is in it: anywhere else there is no name for it, and this gives `None`.
    fn named(&mut self, written: &Written) -> Option<Written> {
        if !written.text.contains(' ') {
            return Some(written.clone());
        }
        if !self.in_a_move || self.bodies > 0 || self.under.iter().any(Result::is_err) || holds_a_hole(&written.text) {
            return None;
        }
        Some(self.name_for(written))
    }

    /// The name of this text, and the move's condition that it is equal to it. A text here says one value of the
    /// move wherever it is read, and a name no other condition says, so that condition holds of some value of the
    /// name on every path, and needs none.
    fn name_for(&mut self, written: &Written) -> Written {
        // Numbers of different sorts can be written alike, so a name is the same text's only in the same sort.
        let name = match self.named.get(&written.text) {
            Some(name) if name.sort == written.sort => name.clone(),
            Some(_) | None => {
                let name = self.fresh(&written.sort);
                self.named.insert(written.text.clone(), name.clone());
                name
            }
        };
        let said = equal_texts(&name, written);
        if !self.name_conditions.contains(&said) {
            self.name_conditions.push(said.clone());
        }
        self.namings.insert(said);
        name
    }

    /// A fold's total, named when it is more than a word (`named`); where it can't be, unknown.
    fn total_named(&mut self, total: Term) -> Term {
        let Term::Written(written) = &total else {
            return total;
        };
        self.named(written).map_or(Term::Unknown(Gap::Fold), Term::Written)
    }

    fn empty_map(&mut self) -> Entries {
        Entries {
            key: None,
            hole: self.hole(),
            has: String::from(FALSE),
            at: Box::new(Term::NoArm),
        }
    }

    /// What a map holds, if these terms can say it.
    fn entries_of(&mut self, map: &Term, depth: DepthLeft) -> Step<Option<Entries>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        match map {
            Term::Map(entries) => Ok(Some(entries.clone())),
            Term::Written(written) => {
                let Some((key, value)) = self.maps.get(sort_name(&written.sort)).cloned() else {
                    return Ok(None);
                };
                let key = self.sort_of(&key, below.child())?;
                let value = self.sort_of(&value, below.child())?;
                let (has_word, get_word) = map_words(sort_name(&written.sort));
                let hole = Written {
                    text: self.hole(),
                    sort: key.clone(),
                };
                let has = self.applied(&has_word, &[written, &hole], &Sort::Bool).text;
                let at = self.applied(&get_word, &[written, &hole], &value);
                Ok(Some(Entries {
                    key: Some(key),
                    hole: hole.text,
                    has,
                    at: Box::new(Term::Written(at)),
                }))
            }
            Term::Choice {
                condition,
                then,
                otherwise,
            } => {
                let (Some(then), Some(otherwise)) = (
                    self.entries_of(then, below.child())?,
                    self.entries_of(otherwise, below.child())?,
                ) else {
                    return Ok(None);
                };
                self.entries_merged(condition, then, otherwise, below.child())
            }
            Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Items(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => Ok(None),
        }
    }

    /// A map's `has` and `at` with a new hole put in for its own.
    fn entries_moved(&mut self, entries: &Entries, hole: &str) -> Step<(String, Term)> {
        Ok((
            put_in(&entries.has, &entries.hole, hole),
            term_put_in(&entries.at, &entries.hole, hole, DepthLeft::of(RECURSION))?,
        ))
    }

    fn entries_merged(
        &mut self,
        condition: &str,
        then: Entries,
        otherwise: Entries,
        depth: DepthLeft,
    ) -> Step<Option<Entries>> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        let key = match (&then.key, &otherwise.key) {
            (Some(one), Some(two)) if one != two => return Ok(None),
            (Some(one), _) | (None, Some(one)) => Some(one.clone()),
            (None, None) => None,
        };
        let hole = self.hole();
        let (then_has, then_at) = self.entries_moved(&then, &hole)?;
        let (otherwise_has, otherwise_at) = self.entries_moved(&otherwise, &hole)?;
        let at = self.merged(condition, then_at, otherwise_at, below.child())?;
        Ok(Some(Entries {
            key,
            hole,
            has: choose_truth(condition, &then_has, &otherwise_has),
            at: Box::new(at),
        }))
    }

    fn put_entry(&mut self, entries: Entries, key: &Written, value: Term) -> Step<Term> {
        if entries.key.as_ref().is_some_and(|sort| *sort != key.sort) {
            return Ok(Term::Unknown(Gap::MapOrSetRead));
        }
        let hole = self.hole();
        let (has, at) = self.entries_moved(&entries, &hole)?;
        let here = equal_texts(
            &Written {
                text: hole.clone(),
                sort: key.sort.clone(),
            },
            key,
        );
        let at = self.merged(&here, value, at, DepthLeft::of(RECURSION))?;
        Ok(Term::Map(Entries {
            key: Some(key.sort.clone()),
            hole,
            has: any_of(&[here.as_str(), has.as_str()]),
            at: Box::new(at),
        }))
    }

    /// What a set holds, if these terms can say it: a map's keys, a set stored or given, or items written.
    fn members_of(&mut self, set: &Term) -> Step<Option<Members>> {
        match set {
            Term::Members(members) => Ok(Some(members.clone())),
            Term::Map(_) => Ok(None),
            Term::Items(items) => {
                let hole = self.hole();
                let mut item: Option<Sort> = None;
                let mut said = Vec::new();
                for one in items {
                    let Term::Written(written) = one else {
                        return Ok(None);
                    };
                    if item.as_ref().is_some_and(|sort| *sort != written.sort) {
                        return Ok(None);
                    }
                    item = Some(written.sort.clone());
                    said.push(equal_texts(
                        &Written {
                            text: hole.clone(),
                            sort: written.sort.clone(),
                        },
                        written,
                    ));
                }
                Ok(Some(Members {
                    item,
                    hole,
                    member: any_of(&as_texts(&said)),
                    set: None,
                }))
            }
            Term::Written(written) => {
                let Some(item) = self.sets.get(sort_name(&written.sort)).cloned() else {
                    return Ok(None);
                };
                let item = self.sort_of(&item, DepthLeft::of(RECURSION))?;
                let hash = sort_name(&written.sort)
                    .strip_prefix("s_o")
                    .unwrap_or_default()
                    .to_string();
                let hole = Written {
                    text: self.hole(),
                    sort: item.clone(),
                };
                let member = self.applied(&format!("sm_{hash}"), &[written, &hole], &Sort::Bool).text;
                Ok(Some(Members {
                    item: Some(item),
                    hole: hole.text,
                    member,
                    set: Some(written.clone()),
                }))
            }
            Term::Choice {
                condition,
                then,
                otherwise,
            } => {
                let set = match self.set_sort_of(set) {
                    Some(sort) => self.set_as(set, &sort, DepthLeft::of(RECURSION))?,
                    None => None,
                };
                let (Some(then), Some(otherwise)) = (self.members_of(then)?, self.members_of(otherwise)?) else {
                    return Ok(None);
                };
                Ok(self
                    .members_joined(&then, &otherwise, |then, otherwise| {
                        choose_truth(condition, then, otherwise)
                    })
                    .map(|members| Members { set, ..members }))
            }
            Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::NoArm
            | Term::Unknown(_) => Ok(None),
        }
    }

    /// Two sets' members joined, item by item, by `join`; their items must be of one sort.
    fn members_joined<Join: Fn(&str, &str) -> String>(
        &mut self,
        one: &Members,
        two: &Members,
        join: Join,
    ) -> Option<Members> {
        let item = match (&one.item, &two.item) {
            (Some(first), Some(second)) if first != second => return None,
            (Some(first), _) | (None, Some(first)) => Some(first.clone()),
            (None, None) => None,
        };
        let hole = self.hole();
        let first = put_in(&one.member, &one.hole, &hole);
        let second = put_in(&two.member, &two.hole, &hole);
        Some(Members {
            item,
            hole,
            member: join(&first, &second),
            set: None,
        })
    }

    fn sets_joined<Join: Fn(&str, &str) -> String>(
        &mut self,
        how: SetJoin,
        one: &Term,
        two: &Term,
        join: Join,
    ) -> Step<Term> {
        if matches!(one, Term::Keys(_)) || matches!(two, Term::Keys(_)) {
            return Ok(Term::Unknown(Gap::TableKeys));
        }
        let (Some(first), Some(second)) = (self.members_of(one)?, self.members_of(two)?) else {
            return Ok(Term::either_unknown(one, two, Gap::MapOrSetRead));
        };
        let set = self.set_joined(how, one, two)?;
        Ok(self
            .members_joined(&first, &second, join)
            .map_or(Term::Unknown(Gap::MapOrSetRead), |members| {
                Term::Members(Members { set, ..members })
            }))
    }
}

/// Items written as numbers, each greater than the one before: the order a list holds them in is the order a set
/// would put them in.
fn in_number_order(items: &[Term]) -> bool {
    let mut last: Option<i128> = None;
    for item in items {
        let Term::Written(written) = item else {
            return false;
        };
        let Some(number) = literal_number(&written.text) else {
            return false;
        };
        if last.is_some_and(|before| before >= number) {
            return false;
        }
        last = Some(number);
    }
    true
}

fn named(sort: &Sort) -> Vec<String> {
    match sort {
        Sort::Named(name) => alloc::vec![name.clone()],
        Sort::Bool | Sort::Int | Sort::Time | Sort::Count => Vec::new(),
    }
}

fn sort_name(sort: &Sort) -> &str {
    match sort {
        Sort::Named(name) => name,
        Sort::Bool | Sort::Int | Sort::Time | Sort::Count => "",
    }
}

fn equal_texts(one: &Written, two: &Written) -> String {
    equal_words(&one.text, &two.text, one.sort == Sort::Bool)
}

/// A number literal's sign and digits, as `number_literal` writes one: `12` or `(- 12)`.
fn literal_digits(text: &str) -> Option<(bool, &str)> {
    let (negative, digits) = match text.strip_prefix("(- ").and_then(|rest| rest.strip_suffix(')')) {
        Some(digits) => (true, digits),
        None => (false, text),
    };
    (!digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit())).then_some((negative, digits))
}

fn number_literal(number: &Int) -> String {
    let text = decimal(number);
    match text.strip_prefix('-') {
        Some(digits) => format!("(- {digits})"),
        None => text,
    }
}

impl ValueSide for OnSortedTerms<'_> {
    type Term = Term;

    fn input(&mut self, key: &Name) -> Step<Term> {
        let Some(action) = self.action else {
            return Err(StepError::NoSuchInput(key.clone()));
        };
        let Some(declared) = action.input.key(key) else {
            return Err(StepError::NoSuchInput(key.clone()));
        };
        match &declared.source {
            InputSource::Server(ServerSource::Spec(value)) => self.literal(value),
            InputSource::Server(ServerSource::CommitTime) => self.now(),
            InputSource::Server(ServerSource::Principal) => self.principal(),
            InputSource::Server(ServerSource::ActingFor) => self.acting_for(),
            InputSource::Caller | InputSource::Server(ServerSource::StoredBytes) => {
                let name = input_word(self.app, action, key);
                self.given(&name, &[], &declared.ty, DepthLeft::of(RECURSION))
            }
        }
    }

    fn imported(&mut self, which: ImportedTime) -> Step<Term> {
        self.input(&which.input())
    }

    fn now(&mut self) -> Step<Term> {
        Ok(Term::Written(self.applied("k_now", &[], &Sort::Time)))
    }

    fn principal(&mut self) -> Step<Term> {
        let sort = self.sort_of(&Type::Principal, DepthLeft::of(RECURSION))?;
        Ok(Term::Written(self.applied("k_principal", &[], &sort)))
    }

    fn acting_for(&mut self) -> Step<Term> {
        let sort = self.sort_of(&Type::User, DepthLeft::of(RECURSION))?;
        Ok(Term::Written(self.applied("k_acting_for", &[], &sort)))
    }

    fn sender(&mut self) -> Step<Term> {
        let sort = self.id_sort();
        Ok(Term::Written(self.applied("k_sender", &[], &sort)))
    }

    fn caused_by(&mut self, cause: Cause) -> Step<Term> {
        let text = format!("k_caused_by_{cause:?}");
        Ok(Term::Written(self.applied(&text, &[], &Sort::Bool)))
    }

    fn caller_is(&mut self, kind: CallerKind) -> Step<Term> {
        let text = format!("k_caller_is_{kind:?}");
        Ok(Term::Written(self.applied(&text, &[], &Sort::Bool)))
    }

    fn agent_kind_is(&mut self, kind: &Name) -> Step<Term> {
        let text = word_with("k_agent_kind_is_", kind);
        Ok(Term::Written(self.applied(&text, &[], &Sort::Bool)))
    }

    fn may_go_on(&mut self, condition: &Term) -> Step<bool> {
        match self.truth_text(condition) {
            Some(text) => self.goes_through_only_if(&text),
            None => self.drop_condition(condition.gap().unwrap_or(Gap::ShapesDiffer)),
        }
        Ok(true)
    }

    fn follows(&mut self, _condition: &Term) -> Step<bool> {
        Ok(true)
    }

    fn choose<Then, Otherwise>(&mut self, condition: &Term, then: Then, otherwise: Otherwise) -> Step<Term>
    where
        Then: FnOnce(&mut Self) -> Step<Term>,
        Otherwise: FnOnce(&mut Self) -> Step<Term>,
    {
        let Some(text) = self.truth_text(condition) else {
            self.drop_positive_if_reading();
            self.under.push(Err(condition.gap().unwrap_or(Gap::ShapesDiffer)));
            let (first, second) = (then(self), otherwise(self));
            self.under.pop();
            let (first, second) = (first?, second?);
            return Ok(if first == second {
                first
            } else {
                condition.unknown_from(Gap::ShapesDiffer)
            });
        };
        if is_true(&text) {
            return then(self);
        }
        if is_false(&text) {
            return otherwise(self);
        }
        // Said once, by a name, so neither the paths under it nor a merge field by field copy it.
        let condition = Written { text, sort: Sort::Bool };
        let text = self.named(&condition).unwrap_or(condition).text;
        // Each arm's conditions hold where the move takes it: said once under its condition, nested as the arms
        // are, so no condition writes out the whole path it is on.
        let around = core::mem::take(&mut self.conditions);
        let around_pos = core::mem::take(&mut self.read_positive);
        self.under.push(Ok(text.clone()));
        let first = then(self);
        self.under.pop();
        let on = core::mem::take(&mut self.conditions);
        let on_pos = core::mem::take(&mut self.read_positive);
        self.under.push(Ok(not_text(&text)));
        let second = otherwise(self);
        self.under.pop();
        let off = core::mem::take(&mut self.conditions);
        let off_pos = core::mem::take(&mut self.read_positive);
        self.conditions = around;
        self.read_positive = around_pos;
        let second = second?;
        let otherwise_is_false = matches!(
            &second,
            Term::Written(Written {
                text,
                sort: Sort::Bool,
            }) if is_false(text)
        );
        if !otherwise_is_false {
            self.drop_positive_if_reading();
        }
        for (when, said) in [(text.clone(), on), (not_text(&text), off)] {
            let said: Vec<String> = said
                .into_iter()
                .filter(|one| !is_implied_by(&when, one, DepthLeft::of(RECURSION)))
                .collect();
            if let [_, ..] = said.as_slice() {
                let said = implies_text(&when, &all_of(&as_texts(&said)));
                if !self.conditions.contains(&said) {
                    self.conditions.push(said);
                }
            }
        }
        for (when, said) in [(text.clone(), on_pos), (not_text(&text), off_pos)] {
            let said: Vec<String> = said
                .into_iter()
                .filter(|one| !is_implied_by(&when, one, DepthLeft::of(RECURSION)))
                .collect();
            if let [_, ..] = said.as_slice() {
                let said = implies_text(&when, &all_of(&as_texts(&said)));
                if !self.read_positive.contains(&said) {
                    self.read_positive.push(said);
                }
            }
        }
        self.merged(&text, first?, second, DepthLeft::of(RECURSION))
    }

    fn for_all<Body>(&mut self, over: &Term, mut body: Body) -> Step<Term>
    where
        Body: FnMut(&mut Self, &Term) -> Step<Term>,
    {
        self.bind(over, &mut body, true)
    }

    fn exists<Body>(&mut self, over: &Term, mut body: Body) -> Step<Term>
    where
        Body: FnMut(&mut Self, &Term) -> Step<Term>,
    {
        self.bind(over, &mut body, false)
    }

    fn filter<Body>(&mut self, over: &Term, mut body: Body) -> Step<Term>
    where
        Body: FnMut(&mut Self, &Term) -> Step<Term>,
    {
        if matches!(over, Term::Keys(_)) {
            return Ok(Term::Unknown(Gap::TableKeys));
        }
        let Some(members) = self.members_of(over)? else {
            return Ok(over.unknown_from(Gap::MapOrSetRead));
        };
        let (false, Some(sort)) = (is_false(&members.member), members.item.clone()) else {
            // Nothing is kept from a set that holds nothing.
            return Ok(Term::Members(members));
        };
        let hole = self.hole();
        let word = String::from(sort.word());
        let item = Written {
            text: hole.clone(),
            sort,
        };
        let member = put_in(&members.member, &members.hole, &hole);
        let (kept, inside, pos_inside) = self.in_a_body(|side| body(side, &Term::Written(item)));
        self.goes_through_each(
            &[Ran {
                binder: Some((hole.clone(), word)),
                there: member.clone(),
                said: inside,
                pos_said: pos_inside,
                held: None,
            }],
            EachOrder::Every,
        );
        let kept = kept?;
        let Some(kept) = self.truth_text(&kept) else {
            return Ok(kept.unknown_from(Gap::ShapesDiffer));
        };
        Ok(Term::Members(Members {
            item: members.item,
            hole,
            member: all_of(&[member.as_str(), kept.as_str()]),
            set: None,
        }))
    }

    /// A set with each item turned by `body`. Items written are turned one by one, and any other set holds what some
    /// item it holds turns into: of a hole, that there is an item it holds which the body turns into it. A body that
    /// turns an item into what these terms can't write as a value of one sort, such as a set, stays a gap.
    fn transform<Body>(&mut self, over: &Term, mut body: Body) -> Step<Term>
    where
        Body: FnMut(&mut Self, &Term) -> Step<Term>,
    {
        if matches!(over, Term::Keys(_)) {
            return Ok(Term::Unknown(Gap::TableKeys));
        }
        if let Term::Items(items) = over {
            let mut runs = Vec::new();
            let mut turned_each = Vec::new();
            for item in items {
                let (turned, inside, pos_inside) = self.in_a_body(|side| body(side, item));
                turned_each.push(turned);
                runs.push(Ran {
                    binder: None,
                    there: String::from(TRUE),
                    said: inside,
                    pos_said: pos_inside,
                    held: None,
                });
            }
            self.goes_through_each(&runs, EachOrder::Every);
            let mut made = Vec::new();
            for turned in turned_each {
                let turned = turned?;
                let Some(written) = self.plainly_written(&turned, DepthLeft::of(RECURSION))? else {
                    return Ok(turned.unknown_from(Gap::Transform));
                };
                made.push(Term::Written(written));
            }
            return Ok(Term::Items(made));
        }
        let Some(members) = self.members_of(over)? else {
            return Ok(over.unknown_from(Gap::Transform));
        };
        if is_false(&members.member) {
            // A set that holds nothing turns into one that holds nothing.
            return Ok(Term::Members(Members {
                item: None,
                hole: members.hole,
                member: String::from(FALSE),
                set: None,
            }));
        }
        let Some(sort) = members.item.clone() else {
            return Ok(Term::Unknown(Gap::Transform));
        };
        let name = self.binder();
        let var = Written {
            text: name.clone(),
            sort: sort.clone(),
        };
        let there = put_in(&members.member, &members.hole, &name);
        let (turned, inside, pos_inside) = self.in_a_body(|side| body(side, &Term::Written(var)));
        self.goes_through_each(
            &[Ran {
                binder: Some((name.clone(), String::from(sort.word()))),
                there: there.clone(),
                said: inside,
                pos_said: pos_inside,
                held: None,
            }],
            EachOrder::Every,
        );
        let turned = turned?;
        let Some(turned) = self.plainly_written(&turned, DepthLeft::of(RECURSION))? else {
            return Ok(turned.unknown_from(Gap::Transform));
        };
        let hole = self.hole();
        let into = equal_texts(
            &Written {
                text: hole.clone(),
                sort: turned.sort.clone(),
            },
            &turned,
        );
        Ok(Term::Members(Members {
            item: Some(turned.sort),
            hole,
            member: quantified(false, &name, sort.word(), &all_of(&[there.as_str(), into.as_str()])),
            set: None,
        }))
    }

    /// A fold these terms say only when its body puts each item at itself, as `mapBy` does: the map it makes holds
    /// the start's entries and, at each item of the set, what the body puts there. Any other body is unknown.
    fn fold<Body>(&mut self, over: &Term, start: Term, mut body: Body) -> Step<Term>
    where
        Body: FnMut(&mut Self, &Term, &Term) -> Step<Term>,
    {
        if matches!(over, Term::Keys(_)) {
            return Ok(Term::Unknown(Gap::TableKeys));
        }
        if let Term::Items(items) = over
            && in_number_order(items)
        {
            // Numbers written in increasing order are folded in that order, whether they are a list's or a set's,
            // since a set's items go in their order too; each total is named, so the next step says it once.
            let mut total = start;
            for item in items {
                let made = body(self, &total, item)?;
                total = self.total_named(made);
                if let Term::Unknown(gap) = total {
                    return Ok(Term::Unknown(gap));
                }
            }
            return Ok(total);
        }
        let (Some(members), Some(start)) = (
            self.members_of(over)?,
            self.entries_of(&start, DepthLeft::of(RECURSION))?,
        ) else {
            return Ok(over.unknown_from(Gap::Fold));
        };
        let (false, Some(sort)) = (is_false(&members.member), members.item.clone()) else {
            // A fold over a set that holds nothing gives its start.
            return Ok(Term::Map(start));
        };
        // The body runs once, on a total no one can read (said by a word that is never declared) and an item that is
        // a hole: what it gives must be that total with the item put at itself and nothing else.
        let so_far_word = self.hole();
        self.unreadable.insert(so_far_word.clone());
        let so_far_hole = self.hole();
        let so_far = Entries {
            key: Some(sort.clone()),
            hole: so_far_hole.clone(),
            has: one_call_text(&so_far_word, &so_far_hole),
            at: Box::new(Term::NoArm),
        };
        let item = self.hole();
        let given = Written {
            text: item.clone(),
            sort: sort.clone(),
        };
        let (made, inside, pos_inside) =
            self.in_a_body(|side| body(side, &Term::Map(so_far), &Term::Written(given.clone())));
        // The body runs on every item, so what it says of an item is a condition of the move; what it says of the
        // total so far turns on the order it went through the items in, which these terms don't keep.
        if inside
            .iter()
            .chain(pos_inside.iter())
            .any(|said| mentions(said, &so_far_word) || mentions(said, &so_far_hole))
        {
            self.drop_condition(Gap::StopsInABody);
        } else {
            self.goes_through_each(
                &[Ran {
                    binder: Some((item.clone(), String::from(sort.word()))),
                    there: put_in(&members.member, &members.hole, &item),
                    said: inside,
                    pos_said: pos_inside,
                    held: None,
                }],
                EachOrder::Every,
            );
        }
        let Term::Map(made) = made? else {
            return Ok(Term::Unknown(Gap::Fold));
        };
        let here = equal_texts(
            &Written {
                text: made.hole.clone(),
                sort: sort.clone(),
            },
            &given,
        );
        let kept = one_call_text(&so_far_word, &made.hole);
        let value = *made.at;
        if made.key.as_ref() != Some(&sort)
            || made.has != any_of(&[here.as_str(), kept.as_str()])
            || term_mentions(&value, &so_far_word, DepthLeft::of(RECURSION))?
            || term_mentions(&value, &made.hole, DepthLeft::of(RECURSION))?
            || matches!(value, Term::NoArm | Term::Unknown(_))
        {
            return Ok(Term::Unknown(Gap::Fold));
        }
        if start.key.as_ref().is_some_and(|key| *key != sort) {
            return Ok(Term::Unknown(Gap::Fold));
        }
        let hole = self.hole();
        let member = put_in(&members.member, &members.hole, &hole);
        let value = term_put_in(&value, &item, &hole, DepthLeft::of(RECURSION))?;
        let (start_has, start_at) = self.entries_moved(&start, &hole)?;
        let at = self.merged(&member, value, start_at, DepthLeft::of(RECURSION))?;
        Ok(Term::Map(Entries {
            key: Some(sort),
            hole,
            has: any_of(&[member.as_str(), start_has.as_str()]),
            at: Box::new(at),
        }))
    }

    fn literal(&mut self, value: &Value) -> Step<Term> {
        self.literal_within(value, DepthLeft::of(RECURSION))
    }

    fn not(&mut self, one: &Term) -> Step<Term> {
        self.drop_positive_if_reading();
        Ok(match self.truth_text(one) {
            Some(text) => boolean(&not_text(&text)),
            None => one.unknown_from(Gap::ShapesDiffer),
        })
    }

    fn equal(&mut self, one: &Term, two: &Term) -> Step<Term> {
        self.drop_positive_if_reading();
        self.equal_within(one, two, DepthLeft::of(RECURSION))
    }

    fn negate(&mut self, one: &Term) -> Step<Term> {
        Ok(Self::number_of(one)
            .and_then(negation_written)
            .map_or_else(|| one.unknown_from(Gap::ShapesDiffer), Term::Written))
    }

    fn add(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(Self::arithmetic(one, two, "+"))
    }

    fn subtract(&mut self, one: &Term, two: &Term) -> Step<Term> {
        let made = Self::arithmetic(one, two, "-");
        match &made {
            Term::Written(Written {
                text,
                sort: Sort::Count,
            }) => self.goes_through_only_if(&at_least_none_text(text)),
            Term::Written(_) => {}
            // A count of milliseconds below none stops the step, and these terms can't say whether this one is.
            Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Choice { .. }
            | Term::Items(_)
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => self.drop_condition(made.gap().unwrap_or(Gap::ShapesDiffer)),
        }
        Ok(made)
    }

    fn multiply(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(Self::arithmetic(one, two, "*"))
    }

    fn divide(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(self.divided_by_literal(one, two, false))
    }

    fn remainder(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(self.divided_by_literal(one, two, true))
    }

    fn less(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(Self::comparison(one, two, true))
    }

    fn less_or_equal(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(Self::comparison(one, two, false))
    }

    fn time_plus(&mut self, time: &Term, count: &Term) -> Step<Term> {
        Ok(match (Self::number_of(time), Self::number_of(count)) {
            (Some(moment), Some(wait)) => {
                later_written(moment, wait).map_or(Term::Unknown(Gap::ShapesDiffer), Term::Written)
            }
            _ => Term::either_unknown(time, count, Gap::ShapesDiffer),
        })
    }

    fn time_between(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(match (Self::number_of(one), Self::number_of(two)) {
            (Some(first), Some(second)) => {
                between_written(first, second).map_or(Term::Unknown(Gap::ShapesDiffer), Term::Written)
            }
            _ => Term::either_unknown(one, two, Gap::ShapesDiffer),
        })
    }

    fn make_set(&mut self, items: Vec<Term>) -> Step<Term> {
        self.drop_positive_if_reading();
        Ok(Term::Items(items))
    }

    /// A set's size: items written are counted each once, a choice between sets has the size of the one chosen, and a
    /// set these terms can write as a term of its sort has the size its facts give (`set_words`). A set said only by
    /// which items it holds, such as a filter's, has none here.
    fn size(&mut self, set: &Term) -> Step<Term> {
        match set {
            Term::Items(items) => return self.items_counted(items),
            Term::Choice {
                condition,
                then,
                otherwise,
            } => {
                let then = self.size(then)?;
                let otherwise = self.size(otherwise)?;
                return self.merged(condition, then, otherwise, DepthLeft::of(RECURSION));
            }
            Term::Members(members) if is_false(&members.member) => {
                return Ok(Term::Written(Written {
                    text: String::from("0"),
                    sort: Sort::Int,
                }));
            }
            Term::Written(_)
            | Term::Record(_)
            | Term::Table(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => {}
        }
        let Some(sort) = self.set_sort_of(set) else {
            return Ok(set.unknown_from(Gap::Size));
        };
        let (Some(words), Some(written)) = (
            self.set_words(&sort, DepthLeft::of(RECURSION))?,
            self.set_as(set, &sort, DepthLeft::of(RECURSION))?,
        ) else {
            return Ok(set.unknown_from(Gap::Size));
        };
        Ok(Term::Written(Written {
            text: one_call_text(&words.size, &written.text),
            sort: Sort::Int,
        }))
    }

    fn contains(&mut self, set: &Term, item: &Term) -> Step<Term> {
        match set {
            Term::Keys(table) => {
                let Term::Written(key) = item else {
                    return Ok(item.unknown_from(Gap::MapOrSetRead));
                };
                Ok(self.is_there(table, key))
            }
            Term::Items(items) => {
                let mut said = Vec::new();
                for known in items {
                    let same = self.equal(known, item)?;
                    let Some(text) = self.truth_text(&same) else {
                        return Ok(same.unknown_from(Gap::ShapesDiffer));
                    };
                    said.push(text);
                }
                Ok(boolean(&any_of(&as_texts(&said))))
            }
            Term::Written(_)
            | Term::Record(_)
            | Term::Table(_)
            | Term::Variant { .. }
            | Term::Choice { .. }
            | Term::Map(_)
            | Term::Members(_)
            | Term::NoArm
            | Term::Unknown(_) => {
                let (Some(members), Term::Written(item)) = (self.members_of(set)?, item) else {
                    return Ok(Term::either_unknown(set, item, Gap::MapOrSetRead));
                };
                if is_false(&members.member) {
                    return Ok(truth(false));
                }
                if members.item.as_ref() != Some(&item.sort) || binds_a_word_of(&members.member, &item.text) {
                    return Ok(Term::Unknown(Gap::MapOrSetRead));
                }
                Ok(boolean(&put_in(&members.member, &members.hole, &item.text)))
            }
        }
    }

    fn union(&mut self, one: &Term, two: &Term) -> Step<Term> {
        self.sets_joined(SetJoin::Join, one, two, |first, second| any_of(&[first, second]))
    }

    fn intersection(&mut self, one: &Term, two: &Term) -> Step<Term> {
        self.sets_joined(SetJoin::Meet, one, two, |first, second| all_of(&[first, second]))
    }

    fn difference(&mut self, one: &Term, two: &Term) -> Step<Term> {
        self.sets_joined(SetJoin::Less, one, two, |first, second| {
            all_of(&[first, not_text(second).as_str()])
        })
    }

    fn is_subset(&mut self, one: &Term, two: &Term) -> Step<Term> {
        if matches!(one, Term::Keys(_)) || matches!(two, Term::Keys(_)) {
            return Ok(Term::Unknown(Gap::TableKeys));
        }
        let (Some(first), Some(second)) = (self.members_of(one)?, self.members_of(two)?) else {
            return Ok(Term::either_unknown(one, two, Gap::MapOrSetRead));
        };
        let Some(both) = self.members_joined(&first, &second, implies_text) else {
            return Ok(Term::Unknown(Gap::MapOrSetRead));
        };
        if is_true(&both.member) {
            return Ok(truth(true));
        }
        let Some(sort) = both.item else {
            return Ok(Term::Unknown(Gap::MapOrSetRead));
        };
        let name = self.binder();
        let body = put_in(&both.member, &both.hole, &name);
        Ok(boolean(&quantified(true, &name, sort.word(), &body)))
    }

    fn make_list(&mut self, items: Vec<Term>) -> Step<Term> {
        self.drop_positive_if_reading();
        Ok(Term::Items(items))
    }

    fn length(&mut self, list: &Term) -> Step<Term> {
        if let Term::Items(items) = list {
            return Ok(Term::Written(Written {
                text: number_text(i128::try_from(items.len()).unwrap_or(i128::MAX)),
                sort: Sort::Int,
            }));
        }
        let Some((written, words)) = self.list_written(list)? else {
            return Ok(list.unknown_from(Gap::Length));
        };
        Ok(Term::Written(Written {
            text: one_call_text(&words.length, &written.text),
            sort: Sort::Int,
        }))
    }

    fn head(&mut self, list: &Term) -> Step<Term> {
        let first = Term::Written(Written {
            text: String::from("0"),
            sort: Sort::Int,
        });
        self.item_at(list, &first, Gap::Head)
    }

    fn tail(&mut self, list: &Term) -> Step<Term> {
        if let Term::Items(items) = list {
            return Ok(match items.split_first() {
                Some((_, rest)) => Term::Items(rest.to_vec()),
                None => self.stops_here(Gap::Tail),
            });
        }
        // All but the first of an empty list stops a move, which a rule has no condition to say.
        if !self.in_a_move {
            return Ok(list.unknown_from(Gap::Tail));
        }
        let Some((written, words)) = self.list_written(list)? else {
            return Ok(list.unknown_from(Gap::Tail));
        };
        let length = one_call_text(&words.length, &written.text);
        self.goes_through_only_if(&comparison_text(true, "0", &length));
        Ok(Term::Written(Written {
            text: one_call_text(&words.rest, &written.text),
            sort: written.sort,
        }))
    }

    fn append(&mut self, list: &Term, item: &Term) -> Step<Term> {
        self.drop_positive_if_reading();
        if let Term::Items(items) = list {
            let mut longer = items.clone();
            longer.push(item.clone());
            return Ok(Term::Items(longer));
        }
        let Some((written, words)) = self.list_written(list)? else {
            return Ok(list.unknown_from(Gap::Append));
        };
        let Some(added) = self.written_as(item, &words.item, DepthLeft::of(RECURSION))? else {
            return Ok(item.unknown_from(Gap::Append));
        };
        Ok(Term::Written(Written {
            text: call_text_of(&words.then, &[written.text.as_str(), added.text.as_str()]),
            sort: written.sort,
        }))
    }

    fn concat(&mut self, one: &Term, two: &Term) -> Step<Term> {
        if let (Term::Items(first), Term::Items(second)) = (one, two) {
            let mut both = first.clone();
            both.extend(second.iter().cloned());
            return Ok(Term::Items(both));
        }
        let Some(sort) = Self::list_sort_of(one).or_else(|| Self::list_sort_of(two)) else {
            return Ok(Term::either_unknown(one, two, Gap::Concat));
        };
        let Some(words) = self.list_words(&sort, DepthLeft::of(RECURSION))? else {
            return Ok(Term::either_unknown(one, two, Gap::Concat));
        };
        let (Some(first), Some(second)) = (
            self.written_as(one, &sort, DepthLeft::of(RECURSION))?,
            self.written_as(two, &sort, DepthLeft::of(RECURSION))?,
        ) else {
            return Ok(Term::either_unknown(one, two, Gap::Concat));
        };
        Ok(Term::Written(Written {
            text: call_text_of(&words.joined, &[first.text.as_str(), second.text.as_str()]),
            sort,
        }))
    }

    fn at(&mut self, list: &Term, position: &Term) -> Step<Term> {
        self.item_at(list, position, Gap::At)
    }

    fn make_map(&mut self, entries: Vec<(Term, Term)>) -> Step<Term> {
        self.drop_positive_if_reading();
        let mut made = Term::Map(self.empty_map());
        for (key, value) in entries {
            made = self.put(made, &key, value)?;
        }
        Ok(made)
    }

    fn keys(&mut self, map: &Term) -> Step<Term> {
        if let Term::Table(table) = map {
            return Ok(Term::Keys(table.clone()));
        }
        Ok(match self.entries_of(map, DepthLeft::of(RECURSION))? {
            Some(entries) => Term::Members(Members {
                item: entries.key,
                hole: entries.hole,
                member: entries.has,
                set: None,
            }),
            None => map.unknown_from(Gap::MapOrSetRead),
        })
    }

    fn has_key(&mut self, map: &Term, key: &Term) -> Step<Term> {
        match (map, key) {
            (Term::Table(table), Term::Written(key)) => Ok(self.is_there(table, key)),
            (_, Term::Written(key)) if !matches!(map, Term::Table(_)) => {
                let Some(entries) = self.entries_of(map, DepthLeft::of(RECURSION))? else {
                    return Ok(map.unknown_from(Gap::MapOrSetRead));
                };
                if is_false(&entries.has) {
                    return Ok(truth(false));
                }
                if entries.key.as_ref() != Some(&key.sort) {
                    return Ok(Term::Unknown(Gap::MapOrSetRead));
                }
                Ok(match self.entry_at(&entries, key)? {
                    Some((has, _)) => boolean(&has),
                    None => Term::Unknown(Gap::MapOrSetRead),
                })
            }
            _ => Ok(Term::either_unknown(map, key, Gap::MapOrSetRead)),
        }
    }

    fn get(&mut self, map: &Term, key: &Term) -> Step<Term> {
        match (map, key) {
            (Term::Table(table), Term::Written(id)) => {
                let there = self.is_there(table, id);
                if let Some(text) = self.truth_text(&there) {
                    self.goes_through_only_if(&text);
                }
                self.row_of(table, id)
            }
            (_, Term::Written(key)) if !matches!(map, Term::Table(_)) => {
                let Some(entries) = self.entries_of(map, DepthLeft::of(RECURSION))? else {
                    return Ok(map.unknown_from(Gap::MapOrSetRead));
                };
                if is_false(&entries.has) {
                    // No key is in a map that holds none, and asking for one stops the step: said only where the
                    // move's conditions keep that, since anywhere else a path that stops would be merged away.
                    if self.in_a_move && self.under.iter().all(Result::is_ok) {
                        self.goes_through_only_if(FALSE);
                        return Ok(Term::NoArm);
                    }
                    self.drop_under_a_branch();
                    return Ok(Term::Unknown(Gap::MapOrSetRead));
                }
                // A fold's total so far (`fold`) can't be read, and a read of it stops on what the items before put in
                // it.
                if self.unreadable.iter().any(|word| mentions(&entries.has, word)) {
                    self.drop_condition(Gap::StopsInABody);
                    return Ok(Term::Unknown(Gap::MapOrSetRead));
                }
                // Nor can a value where a map has none.
                if matches!(*entries.at, Term::NoArm) || entries.key.as_ref() != Some(&key.sort) {
                    return Ok(Term::Unknown(Gap::MapOrSetRead));
                }
                let Some((has, at)) = self.entry_at(&entries, key)? else {
                    return Ok(Term::Unknown(Gap::MapOrSetRead));
                };
                self.goes_through_only_if(&has);
                Ok(at)
            }
            _ => Ok(Term::either_unknown(map, key, Gap::MapOrSetRead)),
        }
    }

    fn put(&mut self, map: Term, key: &Term, value: Term) -> Step<Term> {
        self.drop_positive_if_reading();
        if !matches!(map, Term::Table(_)) {
            let Term::Written(key) = key else {
                return Ok(key.unknown_from(Gap::MapOrSetRead));
            };
            let Some(entries) = self.entries_of(&map, DepthLeft::of(RECURSION))? else {
                return Ok(map.unknown_from(Gap::MapOrSetRead));
            };
            if let Term::Unknown(gap) = value {
                return Ok(Term::Unknown(gap));
            }
            return self.put_entry(entries, key, value);
        }
        match (map, key) {
            (Term::Table(mut table), Term::Written(id)) => {
                table.writes.retain(|(written, _)| written != id);
                table.writes.push((id.clone(), value));
                Ok(Term::Table(table))
            }
            (Term::Table(table), _) => {
                let sort = self.id_sort();
                let id = self.fresh(&sort);
                let mut table = table;
                table.writes.push((id, value));
                Ok(Term::Table(table))
            }
            _ => Ok(Term::Unknown(Gap::MapOrSetRead)),
        }
    }

    fn make_record(&mut self, fields: BTreeMap<Name, Term>) -> Step<Term> {
        self.drop_positive_if_reading();
        Ok(Term::Record(fields))
    }

    fn field(&mut self, of: &Term, _record: &Name, field: &Name) -> Step<Term> {
        field_of(self, of, field, DepthLeft::of(RECURSION))
    }

    fn with(&mut self, of: &Term, field: &Name, value: &Term) -> Step<Term> {
        self.drop_positive_if_reading();
        with_within(self, of, field, value, DepthLeft::of(RECURSION))
    }

    fn stamp(&mut self, of: &Term, which: Stamp) -> Step<Term> {
        let name = stamp_name(which)?;
        field_of(self, of, &name, DepthLeft::of(RECURSION))
    }

    fn stamped(&mut self, of: &Term, which: Stamp, time: &Term) -> Step<Term> {
        let name = stamp_name(which)?;
        with_within(self, of, &name, time, DepthLeft::of(RECURSION))
    }

    fn variant(&mut self, name: &Name, payload: Option<&Term>) -> Step<Term> {
        self.drop_positive_if_reading();
        Ok(Term::Variant {
            name: name.clone(),
            payload: payload.cloned().map(Box::new),
        })
    }

    fn is_variant(&mut self, on: &Term, name: &Name) -> Step<Term> {
        is_variant_within(self, on, name, DepthLeft::of(RECURSION))
    }

    fn payload(&mut self, on: &Term, name: &Name) -> Step<Term> {
        payload_within(self, on, name, DepthLeft::of(RECURSION))
    }

    fn no_matching_arm(&mut self) -> Step<Term> {
        Ok(Term::NoArm)
    }

    fn child_id(&mut self, parent: &Term, part: &Term) -> Step<Term> {
        let sort = self.id_sort();
        let (Term::Written(parent), Term::Written(part)) = (parent, part) else {
            return Ok(Term::Written(self.fresh(&sort)));
        };
        let name = format!("g_child_id_{}", part.sort.word());
        self.declared
            .child_ids
            .insert(name.clone(), (sort.word().to_string(), part.sort.word().to_string()));
        Ok(Term::Written(self.applied(&name, &[parent, part], &sort)))
    }

    fn id_of(&mut self, _record: &Name, id: &Term) -> Step<Term> {
        Ok(id.clone())
    }

    fn parent_of(&mut self, child: &Term) -> Step<Term> {
        let sort = self.id_sort();
        let Term::Written(child) = child else {
            return Ok(Term::Written(self.fresh(&sort)));
        };
        Ok(Term::Written(self.applied("g_parent_of", &[child], &sort)))
    }

    fn person_of(&mut self, principal: &Term) -> Step<Term> {
        let sort = self.sort_of(&Type::User, DepthLeft::of(RECURSION))?;
        let Term::Written(principal) = principal else {
            return Ok(Term::Written(self.fresh(&sort)));
        };
        Ok(Term::Written(self.applied("g_person_of", &[principal], &sort)))
    }

    /// A template's text with each `{}` filled by a value, said as a function of the values that only one template
    /// over values of these sorts names: the same values give the same text, and nothing more is said of it. A value
    /// these terms can't write, or a count of values the template doesn't hold, stays a gap.
    fn format(&mut self, template: &Text, values: Vec<Term>) -> Step<Term> {
        if template.matches("{}").count() != values.len() {
            return Ok(Term::Unknown(Gap::Format));
        }
        if values.is_empty() {
            return Ok(self.text_literal(template));
        }
        let mut written = Vec::new();
        for value in &values {
            match self.plainly_written(value, DepthLeft::of(RECURSION))? {
                Some(value) => written.push(value),
                None => return Ok(value.unknown_from(Gap::Format)),
            }
        }
        // Named by the sorts themselves, not their words (a time and a number share `Int`): values of two sorts never
        // meet in one function, so it says the same text of them only where the step would too.
        let sorts: Vec<String> = written.iter().map(|value| format!("{:?}", value.sort)).collect();
        let named = format!("{template}\n{}", sorts.join("\n"));
        let name = format!("g_format_{}", sha256(named.as_bytes()).hex());
        let sort = self.sort_named("s_text");
        let args: Vec<&Written> = written.iter().collect();
        Ok(Term::Written(self.applied(&name, &args, &sort)))
    }

    fn cron_next(&mut self, _schedule: &Text, _zone: &Text, _after: &Term) -> Step<Term> {
        Ok(Term::Unknown(Gap::CronNext))
    }

    /// A text's digest, said as one function of texts: the same text gives the same digest, and nothing more is said.
    fn digest(&mut self, text: &Term) -> Step<Term> {
        let sort = self.sort_named("s_text");
        Ok(match self.plainly_written(text, DepthLeft::of(RECURSION))? {
            Some(written) if written.sort == sort => Term::Written(self.applied("g_digest", &[&written], &sort)),
            Some(_) | None => text.unknown_from(Gap::Digest),
        })
    }

    /// A part of a time's date, as the step counts it (`calendar::part_of`), only in a move: a time off the calendar
    /// stops the step, which a rule has no condition to say. The step counts from an anchor `CALENDAR_ANCHOR`
    /// milliseconds before the time none and stops below it or where adding it leaves an `i64`; at or past it, the
    /// hour, minute, second and weekday are quotients of the anchored time, and the year, month and day are functions
    /// of the time, the month from 1 to 12 and the day from 1 to 31.
    fn calendar(&mut self, part: CalendarPart, time: &Term) -> Step<Term> {
        let Some(moment) = Self::number_of(time)
            .filter(|moment| moment.sort == Sort::Time)
            .cloned()
        else {
            return Ok(time.unknown_from(Gap::Calendar));
        };
        if !self.in_a_move {
            return Ok(Term::Unknown(Gap::Calendar));
        }
        let at = moment.text.as_str();
        let on = all_of(&[
            comparison_text(false, &format!("(- {CALENDAR_ANCHOR})"), at).as_str(),
            comparison_text(false, at, CALENDAR_LAST).as_str(),
        ]);
        self.goes_through_only_if(&on);
        let anchored = arithmetic_text("+", at, CALENDAR_ANCHOR);
        let text = match part {
            CalendarPart::Year => self.calendar_part("g_year", at, None),
            CalendarPart::Month => self.calendar_part("g_month", at, Some("12")),
            CalendarPart::Day => self.calendar_part("g_day", at, Some("31")),
            CalendarPart::Hour => self.left_over(&anchored, "3600000", "24", "86400000"),
            CalendarPart::Minute => self.left_over(&anchored, "60000", "60", "3600000"),
            CalendarPart::Second => self.left_over(&anchored, "1000", "60", "60000"),
            CalendarPart::Weekday => {
                // The anchor's day is a Wednesday, the third day of the week.
                let days = call_text_of(&self.quotient_by("86400000"), &[anchored.as_str()]);
                let from_monday = arithmetic_text("+", &days, "2");
                let weeks = call_text_of(&self.quotient_by("7"), &[from_monday.as_str()]);
                let day = arithmetic_text("-", &from_monday, &arithmetic_text("*", "7", &weeks));
                arithmetic_text("+", &day, "1")
            }
        };
        Ok(Term::Written(Written { text, sort: Sort::Int }))
    }
}

/// Milliseconds from the step's calendar anchor to the time none: its days back, `0x2000 * 146_097 + 0x20FA8`, each
/// of 86,400,000 milliseconds (`calendar::counted_part`).
const CALENDAR_ANCHOR: &str = "103417491225600000";
/// The last time the step's calendar counts: `i64::MAX` less `CALENDAR_ANCHOR`.
const CALENDAR_LAST: &str = "9119954545629175807";

fn stamp_name(which: Stamp) -> Step<Name> {
    let [created, updated] = STAMP_NAMES;
    let text = match which {
        Stamp::Created => created,
        Stamp::Updated => updated,
    };
    Name::parse(text).map_err(|_| StepError::WrongType { operation: "a stamp" })
}

fn field_of(side: &mut OnSortedTerms<'_>, of: &Term, field: &Name, depth: DepthLeft) -> Step<Term> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    match of {
        Term::Record(fields) => fields
            .get(field)
            .cloned()
            .ok_or_else(|| StepError::NoSuchField(field.clone())),
        Term::Choice {
            condition,
            then,
            otherwise,
        } => {
            let first = field_of(side, then, field, below.child())?;
            let second = field_of(side, otherwise, field, below.child())?;
            side.merged(condition, first, second, below.child())
        }
        Term::Written(written) => {
            let Some(types) = side.records.get(sort_name(&written.sort)).cloned() else {
                return Ok(Term::Unknown(Gap::ShapesDiffer));
            };
            let Some(ty) = types.get(field) else {
                return Err(StepError::NoSuchField(field.clone()));
            };
            let sort = side.sort_of(ty, below.child())?;
            let hash = sort_name(&written.sort).strip_prefix("s_r").unwrap_or_default();
            Ok(Term::Written(Written {
                text: one_call_text(&format!("r_{hash}_{}", field.as_str()), &written.text),
                sort,
            }))
        }
        Term::Table(_)
        | Term::Keys(_)
        | Term::Variant { .. }
        | Term::Items(_)
        | Term::Map(_)
        | Term::Members(_)
        | Term::NoArm
        | Term::Unknown(_) => Ok(of.unknown_from(Gap::ShapesDiffer)),
    }
}

fn with_within(side: &mut OnSortedTerms<'_>, of: &Term, field: &Name, value: &Term, depth: DepthLeft) -> Step<Term> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    match of {
        Term::Record(fields) => {
            let mut changed = fields.clone();
            changed.insert(field.clone(), value.clone());
            Ok(Term::Record(changed))
        }
        Term::Choice {
            condition,
            then,
            otherwise,
        } => {
            let first = with_within(side, then, field, value, below.child())?;
            let second = with_within(side, otherwise, field, value, below.child())?;
            side.merged(condition, first, second, below.child())
        }
        Term::Written(_)
        | Term::Table(_)
        | Term::Keys(_)
        | Term::Variant { .. }
        | Term::Items(_)
        | Term::Map(_)
        | Term::Members(_)
        | Term::NoArm
        | Term::Unknown(_) => Ok(of.unknown_from(Gap::ShapesDiffer)),
    }
}

fn is_variant_within(side: &mut OnSortedTerms<'_>, on: &Term, name: &Name, depth: DepthLeft) -> Step<Term> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    match on {
        Term::Variant { name: held, .. } => Ok(truth(held == name)),
        Term::Written(written) => {
            let Some(variants) = side.sums.get(sort_name(&written.sort)) else {
                return Ok(Term::Unknown(Gap::ShapesDiffer));
            };
            let Some(payload) = variants.get(name) else {
                return Ok(truth(false));
            };
            let constructor = side.constructor_of(&written.sort, name);
            Ok(boolean(&match payload {
                Some(_) => tester_text(&constructor, &written.text),
                None => two_call_text("=", &written.text, &constructor),
            }))
        }
        Term::Choice {
            condition,
            then,
            otherwise,
        } => {
            let first = is_variant_within(side, then, name, below.child())?;
            let second = is_variant_within(side, otherwise, name, below.child())?;
            side.merged(condition, first, second, below.child())
        }
        Term::Record(_)
        | Term::Table(_)
        | Term::Keys(_)
        | Term::Items(_)
        | Term::Map(_)
        | Term::Members(_)
        | Term::NoArm
        | Term::Unknown(_) => Ok(on.unknown_from(Gap::ShapesDiffer)),
    }
}

fn payload_within(side: &mut OnSortedTerms<'_>, on: &Term, name: &Name, depth: DepthLeft) -> Step<Term> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    match on {
        Term::Variant { payload, .. } => Ok(payload.as_deref().cloned().unwrap_or(Term::Unknown(Gap::ShapesDiffer))),
        Term::Written(written) => {
            let Some(variants) = side.sums.get(sort_name(&written.sort)) else {
                return Ok(Term::Unknown(Gap::ShapesDiffer));
            };
            let Some(Some(ty)) = variants.get(name).cloned() else {
                return Ok(Term::Unknown(Gap::ShapesDiffer));
            };
            let sort = side.sort_of(&ty, below.child())?;
            let hash = sort_name(&written.sort).strip_prefix("s_u").unwrap_or_default();
            Ok(Term::Written(Written {
                text: one_call_text(&format!("d_{hash}_{}", name.as_str()), &written.text),
                sort,
            }))
        }
        Term::Choice {
            condition,
            then,
            otherwise,
        } => {
            let first = payload_within(side, then, name, below.child())?;
            let second = payload_within(side, otherwise, name, below.child())?;
            side.merged(condition, first, second, below.child())
        }
        Term::Record(_)
        | Term::Table(_)
        | Term::Keys(_)
        | Term::Items(_)
        | Term::Map(_)
        | Term::Members(_)
        | Term::NoArm
        | Term::Unknown(_) => Ok(on.unknown_from(Gap::ShapesDiffer)),
    }
}
