use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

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

use super::truth_text::{
    all_of, any_of, arithmetic_text, as_texts, at_least_none_text, between_text, bound_text, call_text_of,
    choose_truth, comparison_text, equal_words, implies_text, ite_text, not_text, number_text, one_call_text,
    tester_text, two_call_text,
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
    NoArm,
    Unknown,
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
}

impl Declarations {
    fn add(&mut self, name: &str, text: String, needs: Vec<String>, is_sort: bool) -> String {
        let name: String = String::from(name);
        self.all
            .entry(name.clone())
            .or_insert(Declared { text, needs, is_sort });
        self.word_of.insert(name.clone(), name.clone());
        name
    }

    pub fn for_facts(&self, facts: &str) -> String {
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
        let mut sorts = String::new();
        let mut functions = String::new();
        for name in &order {
            if let Some(declared) = self.all.get(name) {
                let into = if declared.is_sort { &mut sorts } else { &mut functions };
                into.push_str(&declared.text);
                into.push('\n');
            }
        }
        let mut text = sorts;
        text.push_str(&functions);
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

pub struct OnSortedTerms<'a> {
    app: &'a App,
    action: Option<&'a Action>,
    own: Option<(Name, bool)>,
    declared: Declarations,
    sums: BTreeMap<String, SortedMap<Name, Option<Type>>>,
    records: BTreeMap<String, SortedMap<Name, Type>>,
    in_a_move: bool,
    under: Vec<Option<String>>,
    conditions: Vec<String>,
    /// The move under way, as its record type, its action and its own record's case.
    moving: Option<(Name, Name, Option<bool>)>,
    /// Each move a condition of which these terms could not say: it is left out of the move's conditions, which a
    /// question that assumes them may do, but one that asks them to hold may not (`dropped_a_condition`).
    dropped_in: Vec<(Name, Name, Option<bool>)>,
    next_binder: u64,
    next_fresh: u64,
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

const ID_SORT: &str = "s_id";
pub const MOVED: &str = "k_moved";

impl<'a> OnSortedTerms<'a> {
    pub fn new(app: &'a App) -> Self {
        Self {
            app,
            action: None,
            own: None,
            declared: Declarations::default(),
            sums: BTreeMap::new(),
            records: BTreeMap::new(),
            in_a_move: false,
            under: Vec::new(),
            conditions: Vec::new(),
            moving: None,
            dropped_in: Vec::new(),
            next_binder: 0,
            next_fresh: 0,
        }
    }

    pub fn declared(&self) -> &Declarations {
        &self.declared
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
        self.moving = Some((action.record.clone(), action.name.clone(), own));
        self.under.clear();
        self.conditions.clear();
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
        core::mem::take(&mut self.conditions)
    }

    /// Did a move of this action, in this case of its own record, have a condition these terms could not say, and so
    /// left out of its conditions?
    pub fn dropped_a_condition(&self, action: &Action, own: Option<bool>) -> bool {
        self.dropped_in
            .iter()
            .any(|(record, name, case)| record.same(&action.record) && name.same(&action.name) && *case == own)
    }

    fn drop_condition(&mut self) {
        if let (true, Some(moving)) = (self.in_a_move, &self.moving)
            && !self.dropped_in.contains(moving)
        {
            self.dropped_in.push(moving.clone());
        }
    }

    pub fn reading_of(&mut self, action: &'a Action, own: Option<bool>) {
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
        self.next_binder = 0;
    }

    pub fn truth_text(&self, term: &Term) -> Option<String> {
        Self::truth_within(term, DepthLeft::of(RECURSION))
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
            | Term::NoArm
            | Term::Unknown => None,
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
            Type::Text => self.sort_named("s_text"),
            Type::Blob => self.sort_named("s_blob"),
            Type::Bytes => self.sort_named("s_bytes"),
            Type::User => self.sort_named("s_user"),
            Type::Principal => self.sort_named("s_principal"),
            Type::Id(_) => self.id_sort(),
            Type::ForeignId(_) => self.sort_named("s_foreign"),
            Type::List(_) | Type::Set(_) | Type::Map(..) => {
                let hash = self.word_of_type("s_o", ty, below.child())?;
                self.sort_named(&format!("s_o{hash}"))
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
        let sort = self.sort_named("s_text");
        let name = format!("t_{}", short_hash(text));
        if self.declared.texts.get(&name).is_some_and(|held| held != text) {
            return Term::Unknown;
        }
        let declared = self.constant(&name, &sort);
        self.declared.texts.insert(declared.clone(), String::from(text));
        Term::Written(Written { text: declared, sort })
    }

    fn goes_through_only_if(&mut self, text: &str) {
        if !self.in_a_move || is_true(text) {
            return;
        }
        let mut whens = Vec::new();
        for when in &self.under {
            let Some(when) = when else {
                self.drop_condition();
                return;
            };
            whens.push(when.clone());
        }
        let when = all_of(&as_texts(&whens));
        let said: String = implies_text(&when, text);
        if !self.conditions.contains(&said) {
            self.conditions.push(said);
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
            there = any_of(&[equal_texts(key, id).as_str(), there.as_str()]);
        }
        boolean(&there)
    }

    fn row_of(&mut self, table: &Table, key: &Written) -> Step<Term> {
        let Some(record) = self.app.record(&table.record) else {
            return Err(StepError::NotDeclared(table.record.clone()));
        };
        let mut row = self.base_row(record, key)?;
        for (id, written) in &table.writes {
            let same = equal_texts(key, id);
            row = self.merged(&same, written.clone(), row, DepthLeft::of(RECURSION))?;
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
            (Term::Unknown, _) | (_, Term::Unknown) => Term::Unknown,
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
                    None => Term::Unknown,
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
                    None => Term::Unknown,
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
            Term::Written(_) | Term::Table(_) | Term::Keys(_) | Term::Items(_) | Term::NoArm | Term::Unknown => None,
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
            Value::Blob(_)
            | Value::Bytes(_)
            | Value::Map(_)
            | Value::Id { .. }
            | Value::ForeignId { .. }
            | Value::User(_)
            | Value::Principal(_) => Term::Unknown,
        })
    }

    fn equal_within(&mut self, one: &Term, two: &Term, depth: DepthLeft) -> Step<Term> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        Ok(match (one, two) {
            (Term::Unknown, _) | (_, Term::Unknown) | (Term::NoArm, _) | (_, Term::NoArm) => Term::Unknown,
            (Term::Written(first), Term::Written(second)) => {
                if first.sort == second.sort {
                    boolean(&equal_texts(first, second))
                } else {
                    Term::Unknown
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
                        return Ok(Term::Unknown);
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
                    return Ok(Term::Unknown);
                };
                match self.variant_in(name, payload.as_deref(), &written.sort, below.child())? {
                    Some(value) => boolean(&equal_texts(&value, written)),
                    None => Term::Unknown,
                }
            }
            (Term::Record(_), Term::Written(written)) | (Term::Written(written), Term::Record(_)) => {
                let record = if matches!(one, Term::Record(_)) { one } else { two };
                match self.written_as(record, &written.sort, below.child())? {
                    Some(value) => boolean(&equal_texts(&value, written)),
                    None => Term::Unknown,
                }
            }
            _ => Term::Unknown,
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
            | Term::NoArm
            | Term::Unknown => None,
        }
    }

    fn arithmetic(one: &Term, two: &Term, word: &str) -> Term {
        match (Self::number_of(one), Self::number_of(two)) {
            (Some(first), Some(second)) => numbers_written(word, first, second).map_or(Term::Unknown, Term::Written),
            _ => Term::Unknown,
        }
    }

    fn comparison(one: &Term, two: &Term, less: bool) -> Term {
        match (Self::number_of(one), Self::number_of(two)) {
            (Some(first), Some(second)) => comparison_written(less, first, second).map_or(Term::Unknown, Term::Written),
            _ => Term::Unknown,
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
                let there = self.is_there(table, &var);
                let Some(there) = self.truth_text(&there) else {
                    return Ok(Term::Unknown);
                };
                self.under.push(None);
                let held = body(self, &Term::Written(var));
                self.under.pop();
                let Some(held) = self.truth_text(&held?) else {
                    return Ok(Term::Unknown);
                };
                let body = if every {
                    implies_text(&there, &held)
                } else {
                    all_of(&[&*there, &*held])
                };
                Ok(boolean(&bound_text(every, &name, sort.word(), &body)))
            }
            Term::Items(items) => {
                let mut said = Vec::new();
                for item in items {
                    self.under.push(None);
                    let held = body(self, item);
                    self.under.pop();
                    let Some(held) = self.truth_text(&held?) else {
                        return Ok(Term::Unknown);
                    };
                    said.push(held);
                }
                let said = as_texts(&said);
                Ok(boolean(&if every { all_of(&said) } else { any_of(&said) }))
            }
            Term::Written(_)
            | Term::Record(_)
            | Term::Table(_)
            | Term::Variant { .. }
            | Term::Choice { .. }
            | Term::NoArm
            | Term::Unknown => Ok(Term::Unknown),
        }
    }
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
                let named = if self.app.shares_move_name(action) {
                    word_with(&word_with("iq_", &action.record), &action.name)
                } else {
                    word_with("i_", &action.name)
                };
                let name = word_with(&named, key);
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
            None => self.drop_condition(),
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
            self.under.push(None);
            let (first, second) = (then(self), otherwise(self));
            self.under.pop();
            let (first, second) = (first?, second?);
            return Ok(if first == second { first } else { Term::Unknown });
        };
        if is_true(&text) {
            return then(self);
        }
        if is_false(&text) {
            return otherwise(self);
        }
        self.under.push(Some(text.clone()));
        let first = then(self);
        self.under.pop();
        self.under.push(Some(not_text(&text)));
        let second = otherwise(self);
        self.under.pop();
        self.merged(&text, first?, second?, DepthLeft::of(RECURSION))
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

    fn filter<Body>(&mut self, _over: &Term, _body: Body) -> Step<Term>
    where
        Body: FnMut(&mut Self, &Term) -> Step<Term>,
    {
        Ok(Term::Unknown)
    }

    fn transform<Body>(&mut self, _over: &Term, _body: Body) -> Step<Term>
    where
        Body: FnMut(&mut Self, &Term) -> Step<Term>,
    {
        Ok(Term::Unknown)
    }

    fn fold<Body>(&mut self, _over: &Term, _start: Term, _body: Body) -> Step<Term>
    where
        Body: FnMut(&mut Self, &Term, &Term) -> Step<Term>,
    {
        Ok(Term::Unknown)
    }

    fn literal(&mut self, value: &Value) -> Step<Term> {
        self.literal_within(value, DepthLeft::of(RECURSION))
    }

    fn not(&mut self, one: &Term) -> Step<Term> {
        Ok(match self.truth_text(one) {
            Some(text) => boolean(&not_text(&text)),
            None => Term::Unknown,
        })
    }

    fn equal(&mut self, one: &Term, two: &Term) -> Step<Term> {
        self.equal_within(one, two, DepthLeft::of(RECURSION))
    }

    fn negate(&mut self, one: &Term) -> Step<Term> {
        Ok(Self::number_of(one)
            .and_then(negation_written)
            .map_or(Term::Unknown, Term::Written))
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
            | Term::NoArm
            | Term::Unknown => self.drop_condition(),
        }
        Ok(made)
    }

    fn multiply(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(Self::arithmetic(one, two, "*"))
    }

    fn divide(&mut self, _one: &Term, _two: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn remainder(&mut self, _one: &Term, _two: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn less(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(Self::comparison(one, two, true))
    }

    fn less_or_equal(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(Self::comparison(one, two, false))
    }

    fn time_plus(&mut self, time: &Term, count: &Term) -> Step<Term> {
        Ok(match (Self::number_of(time), Self::number_of(count)) {
            (Some(moment), Some(wait)) => later_written(moment, wait).map_or(Term::Unknown, Term::Written),
            _ => Term::Unknown,
        })
    }

    fn time_between(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(match (Self::number_of(one), Self::number_of(two)) {
            (Some(first), Some(second)) => between_written(first, second).map_or(Term::Unknown, Term::Written),
            _ => Term::Unknown,
        })
    }

    fn make_set(&mut self, items: Vec<Term>) -> Step<Term> {
        Ok(Term::Items(items))
    }

    fn size(&mut self, _set: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn contains(&mut self, set: &Term, item: &Term) -> Step<Term> {
        match set {
            Term::Keys(table) => {
                let Term::Written(key) = item else {
                    return Ok(Term::Unknown);
                };
                Ok(self.is_there(table, key))
            }
            Term::Items(items) => {
                let mut said = Vec::new();
                for known in items {
                    let same = self.equal(known, item)?;
                    let Some(text) = self.truth_text(&same) else {
                        return Ok(Term::Unknown);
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
            | Term::NoArm
            | Term::Unknown => Ok(Term::Unknown),
        }
    }

    fn union(&mut self, _one: &Term, _two: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn intersection(&mut self, _one: &Term, _two: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn difference(&mut self, _one: &Term, _two: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn is_subset(&mut self, _one: &Term, _two: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn make_list(&mut self, items: Vec<Term>) -> Step<Term> {
        Ok(Term::Items(items))
    }

    fn length(&mut self, _list: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn head(&mut self, _list: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn tail(&mut self, _list: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn append(&mut self, _list: &Term, _item: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn concat(&mut self, _one: &Term, _two: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn at(&mut self, _list: &Term, _position: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn make_map(&mut self, _entries: Vec<(Term, Term)>) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn keys(&mut self, map: &Term) -> Step<Term> {
        Ok(match map {
            Term::Table(table) => Term::Keys(table.clone()),
            Term::Written(_)
            | Term::Record(_)
            | Term::Keys(_)
            | Term::Variant { .. }
            | Term::Choice { .. }
            | Term::Items(_)
            | Term::NoArm
            | Term::Unknown => Term::Unknown,
        })
    }

    fn has_key(&mut self, map: &Term, key: &Term) -> Step<Term> {
        match (map, key) {
            (Term::Table(table), Term::Written(key)) => Ok(self.is_there(table, key)),
            _ => Ok(Term::Unknown),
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
            _ => Ok(Term::Unknown),
        }
    }

    fn put(&mut self, map: Term, key: &Term, value: Term) -> Step<Term> {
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
            _ => Ok(Term::Unknown),
        }
    }

    fn make_record(&mut self, fields: BTreeMap<Name, Term>) -> Step<Term> {
        Ok(Term::Record(fields))
    }

    fn field(&mut self, of: &Term, _record: &Name, field: &Name) -> Step<Term> {
        field_of(self, of, field, DepthLeft::of(RECURSION))
    }

    fn with(&mut self, of: &Term, field: &Name, value: &Term) -> Step<Term> {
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

    fn format(&mut self, _template: &Text, _values: Vec<Term>) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn cron_next(&mut self, _schedule: &Text, _zone: &Text, _after: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn digest(&mut self, _text: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn calendar(&mut self, _part: CalendarPart, _time: &Term) -> Step<Term> {
        Ok(Term::Unknown)
    }
}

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
                return Ok(Term::Unknown);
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
        Term::Table(_) | Term::Keys(_) | Term::Variant { .. } | Term::Items(_) | Term::NoArm | Term::Unknown => {
            Ok(Term::Unknown)
        }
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
        | Term::NoArm
        | Term::Unknown => Ok(Term::Unknown),
    }
}

fn is_variant_within(side: &mut OnSortedTerms<'_>, on: &Term, name: &Name, depth: DepthLeft) -> Step<Term> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    match on {
        Term::Variant { name: held, .. } => Ok(truth(held == name)),
        Term::Written(written) => {
            let Some(variants) = side.sums.get(sort_name(&written.sort)) else {
                return Ok(Term::Unknown);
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
        Term::Record(_) | Term::Table(_) | Term::Keys(_) | Term::Items(_) | Term::NoArm | Term::Unknown => {
            Ok(Term::Unknown)
        }
    }
}

fn payload_within(side: &mut OnSortedTerms<'_>, on: &Term, name: &Name, depth: DepthLeft) -> Step<Term> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    match on {
        Term::Variant { payload, .. } => Ok(payload.as_deref().cloned().unwrap_or(Term::Unknown)),
        Term::Written(written) => {
            let Some(variants) = side.sums.get(sort_name(&written.sort)) else {
                return Ok(Term::Unknown);
            };
            let Some(Some(ty)) = variants.get(name).cloned() else {
                return Ok(Term::Unknown);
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
        Term::Record(_) | Term::Table(_) | Term::Keys(_) | Term::Items(_) | Term::NoArm | Term::Unknown => {
            Ok(Term::Unknown)
        }
    }
}
