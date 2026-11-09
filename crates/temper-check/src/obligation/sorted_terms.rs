//! The one step over solver terms for a proof: what `temper_step::interpret` computes when it is handed text of the
//! one proof language instead of values. `on_terms` is the same step for S-VERIFY-05's comparison with values, where
//! a value is one sort and a term computes nothing. A proof needs sorts a solver and the small checker can reason
//! over with no facts about what an operation means, so here a value has its own.
//!
//! A record is not a term here: it stays a map from each field to that field's term, so a move's next record
//! is one term per field, as `termsAfter` in `proofs/lean/translation/Translation/Questions.lean` has it. A
//! record type's stored rows are functions of an id: `f_<type>_<field>` for a field and `p_<type>` for being
//! there. So one question covers any number of records. Every name comes from the app with a prefix on it,
//! which keeps it from what a solver holds as its own: a field called `mod` is `f_<type>_mod` here.
//!
//! What the language has no form for is [`Term::Unknown`], which stands for some value of the right type and
//! says nothing of which. A condition that is unknown is left out of what a question may assume, and that can
//! only lose a proof. A rule that is unknown on the records after a move has no question at all, and is never
//! proven: S-VERIFY-03's unsupported construct. Each step of a move that can stop on a value says what would
//! stop it, as a condition of the move, so a question asks nothing of a move that stops, as `moveAllowed` does.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::expr::CalendarPart;
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{Record, STAMP_NAMES, Stamp};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::schema::{InputSource, ServerSource};
use temper_ir::values::{Name, Type, Value};
use temper_step::integers::decimal;
use temper_step::interpret::Tables;
use temper_step::value_side::{Step, StepError, ValueSide};

/// What a word of the proof language says of a term's values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sort {
    Bool,
    Int,
    /// A moment, which is an integer to a solver.
    Time,
    /// A count of milliseconds, which is an integer to a solver, and which a step stops on below zero.
    Count,
    /// A sort or a datatype, by the name it is declared under.
    Named(String),
}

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

/// Text of the proof language, of one sort.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub text: String,
    pub sort: Sort,
}

/// The rows of a record type, as the rows before the move with these writes over them, the last one last.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub record: Name,
    pub writes: Vec<(Written, Term)>,
}

/// What the step computes with.
#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    Written(Written),
    /// A record value, by field, its two stamps among them.
    Record(BTreeMap<Name, Term>),
    Table(Table),
    /// The ids of a table's rows.
    Keys(Table),
    /// A value of a sum, before anything has said which sum.
    Variant {
        name: Name,
        payload: Option<Box<Term>>,
    },
    /// One of two values that have no one sort to write them in.
    Choice {
        condition: String,
        then: Box<Term>,
        otherwise: Box<Term>,
    },
    /// A set or list whose items are known.
    Items(Vec<Term>),
    /// What a match gives when no arm took its value, which the condition of the last arm rules out.
    NoArm,
    /// Some value this language has no form for.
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

/// Not this.
pub fn not_text(one: &str) -> String {
    if is_true(one) {
        return FALSE.to_string();
    }
    if is_false(one) {
        return TRUE.to_string();
    }
    // What is under one `not` is one term, since `one` is.
    if let Some(under) = one.strip_prefix("(not ").and_then(|rest| rest.strip_suffix(')')) {
        return under.to_string();
    }
    format!("(not {one})")
}

/// A list of truth values under one operator, with its identity left out, and what settles it standing for the whole.
fn under_one_operator<'t>(
    items: impl IntoIterator<Item = &'t str>,
    word: &str,
    identity: &str,
    settles: &str,
) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for item in items {
        if item == settles {
            return settles.to_string();
        }
        if item != identity && !kept.contains(&item) {
            kept.push(item);
        }
    }
    match kept.as_slice() {
        [] => identity.to_string(),
        [one] => (*one).to_string(),
        many => format!("({word} {})", many.join(" ")),
    }
}

/// All of these.
pub fn all_of<'t>(items: impl IntoIterator<Item = &'t str>) -> String {
    under_one_operator(items, "and", TRUE, FALSE)
}

/// One of these.
pub fn any_of<'t>(items: impl IntoIterator<Item = &'t str>) -> String {
    under_one_operator(items, "or", FALSE, TRUE)
}

/// If the first, the second.
pub fn implies_text(when: &str, then: &str) -> String {
    any_of([not_text(when).as_str(), then])
}

/// `(ite c a b)` for truth values, in the fewest words.
fn choose_truth(condition: &str, then: &str, otherwise: &str) -> String {
    if is_true(condition) || then == otherwise {
        return then.to_string();
    }
    if is_false(condition) {
        return otherwise.to_string();
    }
    if is_true(then) {
        return any_of([condition, otherwise]);
    }
    if is_false(then) {
        return all_of([not_text(condition).as_str(), otherwise]);
    }
    if is_true(otherwise) {
        return implies_text(condition, then);
    }
    if is_false(otherwise) {
        return all_of([condition, then]);
    }
    format!("(ite {condition} {then} {otherwise})")
}

/// The first of a hash's hex, which keeps two types' names apart and says nothing of an app.
fn short_hash(text: &str) -> String {
    let hex = sha256(text.as_bytes()).hex();
    let short = hex.len().checked_div(size_of::<u32>()).unwrap_or(hex.len());
    hex.chars().take(short).collect()
}

/// One type as text, each form its own.
fn type_text(ty: &Type, depth: DepthLeft) -> Step<String> {
    let below = depth.deeper().map_err(StepError::Limit)?;
    Ok(match ty {
        Type::Bool => "b".to_string(),
        Type::Int => "i".to_string(),
        Type::Text => "t".to_string(),
        Type::Time => "m".to_string(),
        Type::Milliseconds => "c".to_string(),
        Type::Blob => "l".to_string(),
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

/// One declaration a question may need: its text, and the sorts it names.
#[derive(Clone, Debug)]
struct Declared {
    text: String,
    needs: Vec<String>,
    is_sort: bool,
}

/// What a question can say, each kept under every word that needs it declared.
#[derive(Clone, Debug, Default)]
pub struct Declarations {
    /// Each declaration, by the name it declares.
    all: BTreeMap<String, Declared>,
    /// What a word needs declared: a datatype for its constructors and selectors, or itself.
    word_of: BTreeMap<String, String>,
    /// Every text literal, whose values differ.
    texts: BTreeMap<String, ()>,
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

    /// The commands that declare what these facts name, sorts first and each after what it needs, and the
    /// facts about literals they call for. A question holds nothing it doesn't name, so a change to an app that
    /// doesn't touch a question leaves its hash as it was.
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
            if let Some((literal, ())) = self.texts.get_key_value(word)
                && !literals.contains(literal)
            {
                literals.push(literal.clone());
            }
        }
        let mut pending: Vec<String> = wanted.keys().cloned().collect();
        let mut order: Vec<String> = Vec::new();
        // Each name goes in after those it needs, and only so many rounds can be needed.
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
        if let [_, _, ..] = literals.as_slice() {
            literals.sort();
            let words: Vec<&str> = literals.iter().map(|literal| &**literal).collect();
            text.push_str(&format!("(assert (distinct {}))\n", words.join(" ")));
        }
        text
    }
}

/// The step over solver terms, for an app's moves and its rules.
pub struct OnSortedTerms<'a> {
    app: &'a App,
    action: Option<&'a Action>,
    /// Does the move's own record exist? It is known once a move's case is, and is asked otherwise.
    own: Option<(Name, bool)>,
    declared: Declarations,
    sums: BTreeMap<String, BTreeMap<Name, Option<Type>>>,
    records: BTreeMap<String, BTreeMap<Name, Type>>,
    /// Whether what is read now can stop the move, which a rule's reading can't.
    in_a_move: bool,
    /// The conditions the path is under, innermost last. `None` is one this language can't write, or a binder's:
    /// nothing under one can be said of the move as a whole.
    under: Vec<Option<String>>,
    conditions: Vec<String>,
    next_binder: u64,
    next_fresh: u64,
}

/// A record type's rows, as they are before any move.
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

/// The name of a declared id of any record type.
const ID_SORT: &str = "s_id";
/// The moved record's id.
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
            next_binder: 0,
            next_fresh: 0,
        }
    }

    pub fn declared(&self) -> &Declarations {
        &self.declared
    }

    /// The id a move's own record goes by.
    pub fn moved_id(&mut self) -> Term {
        let sort = self.id_sort();
        let text = self.constant(MOVED, &sort);
        Term::Written(Written { text, sort })
    }

    /// Starts one move of this action: `own` says whether its record exists, if that is settled.
    pub fn begin_move(&mut self, action: &'a Action, own: Option<bool>) {
        self.action = Some(action);
        self.own = own.map(|exists| (action.record.clone(), exists));
        self.in_a_move = true;
        self.under.clear();
        self.conditions.clear();
    }

    /// Ends a move: all it must meet to go through.
    pub fn end_move(&mut self) -> Vec<String> {
        self.in_a_move = false;
        self.under.clear();
        core::mem::take(&mut self.conditions)
    }

    /// What is read next is read of this move, whose own record's being there is settled.
    pub fn reading_of(&mut self, action: &'a Action, own: Option<bool>) {
        self.action = Some(action);
        self.own = own.map(|exists| (action.record.clone(), exists));
    }

    /// That the moved record is or is not there, as a fact.
    pub fn own_record_fact(&mut self, record: &Name, exists: bool) -> String {
        let sort = self.id_sort();
        let moved = self.constant(MOVED, &sort);
        let moved = Written { text: moved, sort };
        let name = format!("p_{}", record.as_str());
        let there = self.applied(&name, &[&moved], &Sort::Bool).text;
        if exists { there } else { String::from(not_text(&there)) }
    }

    /// The bound variables of what is read next start again, so a rule read twice is one text if nothing it
    /// reads changed.
    pub fn begin_reading(&mut self) {
        self.next_binder = 0;
    }

    /// A term's truth as text, if it can be written.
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
                Some(String::from(choose_truth(condition, &then, &otherwise)))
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

    // ---- declaring ----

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
            Type::User => self.sort_named("s_user"),
            Type::Principal => self.sort_named("s_principal"),
            Type::Id(_) => self.id_sort(),
            Type::ForeignId(_) => self.sort_named("s_foreign"),
            // A collection's operations have no meaning to a solver here, so only equal ones can be seen equal.
            Type::List(_) | Type::Set(_) | Type::Map(..) => {
                let hash = short_hash(&type_text(ty, below.child())?);
                self.sort_named(&format!("s_o{hash}"))
            }
            Type::Record(fields) => {
                let hash = short_hash(&type_text(ty, below.child())?);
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
                let hash = short_hash(&type_text(ty, below.child())?);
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

    fn own_words(&mut self, owner: &String, words: Vec<String>) {
        for word in words {
            self.declared.word_of.insert(String::from(word), owner.clone());
        }
    }

    /// A declared constant.
    fn constant(&mut self, name: &str, sort: &Sort) -> String {
        let needs = named(sort);
        self.declared
            .add(name, format!("(declare-const {name} {})", sort.word()), needs, false)
    }

    /// A declared function, applied.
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
        let text = if args.is_empty() {
            declared
        } else {
            String::from(format!("({declared} {})", texts.join(" ")))
        };
        Written {
            text,
            sort: sort.clone(),
        }
    }

    /// Whatever value of this type this function gives.
    fn given(&mut self, name: &str, args: &[&Written], ty: &Type, depth: DepthLeft) -> Step<Term> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        if let Type::Record(fields) = ty {
            let mut made = BTreeMap::new();
            for (field, field_type) in fields {
                let part = format!("{name}_{}", field.as_str());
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
        let declared = self.constant(&name, &sort);
        self.declared.texts.insert(declared.clone(), ());
        Term::Written(Written { text: declared, sort })
    }

    // ---- what stops a move ----

    /// Records that the move goes through only if this holds, on the path it is on.
    fn goes_through_only_if(&mut self, text: &str) {
        if !self.in_a_move || is_true(text) {
            return;
        }
        let mut whens = Vec::new();
        for when in &self.under {
            let Some(when) = when else {
                return;
            };
            whens.push(when.clone());
        }
        let when = all_of(whens.iter().map(|when| &**when));
        let said: String = String::from(implies_text(&when, text));
        if !self.conditions.contains(&said) {
            self.conditions.push(said);
        }
    }

    // ---- a record's rows ----

    fn base_row(&mut self, record: &Record, id: &Written) -> Step<Term> {
        let mut made = BTreeMap::new();
        for field in &record.fields {
            let name = format!("f_{}_{}", record.name.as_str(), field.name.as_str());
            made.insert(
                field.name.clone(),
                self.given(&name, &[id], &field.ty, DepthLeft::of(RECURSION))?,
            );
        }
        for stamp in STAMP_NAMES {
            let name = format!("f_{}_{stamp}", record.name.as_str());
            let stamp_name = Name::parse(stamp).map_err(|_| StepError::WrongType { operation: "a stamp" })?;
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
            there = any_of([equal_texts(key, id).as_str(), there.as_str()]);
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

    /// One of two terms, by a condition.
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
                    format!("(ite {condition} {} {})", then.text, otherwise.text)
                };
                Term::Written(Written {
                    text: String::from(text),
                    sort: then.sort,
                })
            }
            (Term::Record(then), Term::Record(otherwise)) if then.keys().eq(otherwise.keys()) => {
                let mut made = BTreeMap::new();
                for ((name, one), other) in then.into_iter().zip(otherwise.into_values()) {
                    made.insert(name, self.merged(condition, one, other, below.child())?);
                }
                Term::Record(made)
            }
            // A sum's value and a named sum: the sum is known, so the value can be written.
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

    /// A sum's value as text of this sort, if that sum has it and its payload can be written.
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
                format!("({constructor} {})", inner.text)
            }
            (None, Some(_)) | (Some(_), None) => return Ok(None),
        };
        Ok(Some(Written {
            text: String::from(text),
            sort: sort.clone(),
        }))
    }

    /// A term as text of this sort, if it can be.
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
                        text: String::from(choose_truth(condition, &then.text, &otherwise.text)),
                        sort: sort.clone(),
                    }),
                    (Some(then), Some(otherwise)) => Some(Written {
                        text: String::from(format!("(ite {condition} {} {})", then.text, otherwise.text)),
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
                let mut parts = format!("(n_{hash}");
                for (field, ty) in &types {
                    let field_sort = self.sort_of(ty, below.child())?;
                    let Some(value) = fields.get(field) else {
                        return Ok(None);
                    };
                    let Some(written) = self.written_as(value, &field_sort, below.child())? else {
                        return Ok(None);
                    };
                    parts.push(' ');
                    parts.push_str(&written.text);
                }
                parts.push(')');
                Some(Written {
                    text: String::from(parts),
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

    /// A literal of the app, as deep as it goes.
    fn literal_within(&mut self, value: &Value, depth: DepthLeft) -> Step<Term> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        Ok(match value {
            Value::Bool(holds) => truth(*holds),
            Value::Int(number) => Term::Written(Written {
                text: String::from(number_literal(number)),
                sort: Sort::Int,
            }),
            Value::Milliseconds(number) => Term::Written(Written {
                text: String::from(number_literal(number)),
                sort: Sort::Count,
            }),
            Value::Time(time) => Term::Written(Written {
                text: String::from(number_literal(&time.0)),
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
                boolean(&all_of(all.iter().map(|text| &**text)))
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

    /// Two numbers of one kind, or nothing if either can't be written.
    fn two_numbers<'t>(one: &'t Term, two: &'t Term) -> Option<(&'t Written, &'t Written)> {
        let (first, second) = (Self::number_of(one)?, Self::number_of(two)?);
        (first.sort == second.sort).then_some((first, second))
    }

    /// An operation on two numbers, worked out here when both are literals.
    fn arithmetic(one: &Term, two: &Term, word: &str) -> Term {
        let Some((first, second)) = Self::two_numbers(one, two) else {
            return Term::Unknown;
        };
        let worked_out = literal_number(&first.text)
            .zip(literal_number(&second.text))
            .and_then(|(a, b)| match word {
                "+" => a.checked_add(b),
                "-" => a.checked_sub(b),
                "*" => a.checked_mul(b),
                _ => None,
            });
        let text = match worked_out {
            Some(number) => number_text(number),
            None => format!("({word} {} {})", first.text, second.text),
        };
        Term::Written(Written {
            text: String::from(text),
            sort: first.sort.clone(),
        })
    }

    /// A comparison of two numbers, settled here when both are literals.
    fn comparison(one: &Term, two: &Term, word: &str) -> Term {
        let Some((first, second)) = Self::two_numbers(one, two) else {
            return Term::Unknown;
        };
        if let (Some(a), Some(b)) = (literal_number(&first.text), literal_number(&second.text)) {
            return truth(if word == "<" { a < b } else { a <= b });
        }
        boolean(&format!("({word} {} {})", first.text, second.text))
    }

    /// One bind over a table's ids or over known items: `forall` or `exists`.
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
                let binder = format!("(({name} {}))", sort.word());
                Ok(boolean(&if every {
                    format!("(forall {binder} {})", implies_text(&there, &held))
                } else {
                    format!("(exists {binder} {})", all_of([&*there, &*held]))
                }))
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
                let texts = said.iter().map(|text| &**text);
                Ok(boolean(&if every { all_of(texts) } else { any_of(texts) }))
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
    if one.text == two.text {
        return TRUE.to_string();
    }
    if let (Some(first), Some(second)) = (literal_number(&one.text), literal_number(&two.text)) {
        return (if first == second { TRUE } else { FALSE }).to_string();
    }
    if is_a_distinct_literal(&one.text) && is_a_distinct_literal(&two.text) {
        return FALSE.to_string();
    }
    // Two different literals of a number, or of a truth value, are decided here, as they would be at once.
    if one.sort == Sort::Bool {
        if is_true(&one.text) {
            return two.text.to_string();
        }
        if is_true(&two.text) {
            return one.text.to_string();
        }
    }
    format!("(= {} {})", one.text, two.text)
}

/// The number this text is, if it is a literal.
fn literal_number(text: &str) -> Option<i128> {
    if let Some(negative) = text.strip_prefix("(- ").and_then(|rest| rest.strip_suffix(')')) {
        return negative.parse::<i128>().ok()?.checked_neg();
    }
    text.parse().ok()
}

/// A number as the text of a literal.
fn number_text(number: i128) -> String {
    if number < 0 {
        format!("(- {})", number.unsigned_abs())
    } else {
        number.to_string()
    }
}

/// Is this text one literal of a sum with no payload or a text's, each of which differs from any other of its sort?
fn is_a_distinct_literal(text: &str) -> bool {
    !text.contains(' ') && (text.starts_with("c_") || text.starts_with("t_"))
}

fn number_literal(number: &temper_ir::values::Int) -> String {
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
                let name = format!("i_{}_{}", action.name.as_str(), key.as_str());
                self.given(&name, &[], &declared.ty, DepthLeft::of(RECURSION))
            }
        }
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

    fn caused_by(&mut self, cause: Cause) -> Step<Term> {
        let text = format!("k_caused_by_{cause:?}");
        Ok(Term::Written(self.applied(&text, &[], &Sort::Bool)))
    }

    fn caller_is(&mut self, kind: CallerKind) -> Step<Term> {
        let text = format!("k_caller_is_{kind:?}");
        Ok(Term::Written(self.applied(&text, &[], &Sort::Bool)))
    }

    fn agent_kind_is(&mut self, kind: &Name) -> Step<Term> {
        let text = format!("k_agent_kind_is_{}", short_hash(kind.as_str()));
        Ok(Term::Written(self.applied(&text, &[], &Sort::Bool)))
    }

    fn may_go_on(&mut self, condition: &Term) -> Step<bool> {
        if let Some(text) = self.truth_text(condition) {
            self.goes_through_only_if(&text);
        }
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
        self.under.push(Some(String::from(not_text(&text))));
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
        Ok(match Self::number_of(one) {
            Some(number) => Term::Written(Written {
                text: String::from(format!("(- {})", number.text)),
                sort: number.sort.clone(),
            }),
            None => Term::Unknown,
        })
    }

    fn add(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(Self::arithmetic(one, two, "+"))
    }

    fn subtract(&mut self, one: &Term, two: &Term) -> Step<Term> {
        let made = Self::arithmetic(one, two, "-");
        if let Term::Written(Written {
            text,
            sort: Sort::Count,
        }) = &made
        {
            let at_least_none = match literal_number(text) {
                Some(number) => (if number < 0 { FALSE } else { TRUE }).to_string(),
                None => format!("(>= {text} 0)"),
            };
            self.goes_through_only_if(&at_least_none);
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
        Ok(Self::comparison(one, two, "<"))
    }

    fn less_or_equal(&mut self, one: &Term, two: &Term) -> Step<Term> {
        Ok(Self::comparison(one, two, "<="))
    }

    fn time_plus(&mut self, time: &Term, count: &Term) -> Step<Term> {
        let (Some(moment), Some(amount)) = (Self::number_of(time), Self::number_of(count)) else {
            return Ok(Term::Unknown);
        };
        Ok(Term::Written(Written {
            text: String::from(format!("(+ {} {})", moment.text, amount.text)),
            sort: Sort::Time,
        }))
    }

    fn time_between(&mut self, one: &Term, two: &Term) -> Step<Term> {
        let (Some(first), Some(second)) = (Self::number_of(one), Self::number_of(two)) else {
            return Ok(Term::Unknown);
        };
        Ok(Term::Written(Written {
            text: String::from(format!(
                "(ite (< {a} {b}) (- {b} {a}) (- {a} {b}))",
                a = first.text,
                b = second.text
            )),
            sort: Sort::Count,
        }))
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
                Ok(boolean(&any_of(said.iter().map(|text| &**text))))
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
                // What was written under this very id is gone, whatever came between.
                table.writes.retain(|(written, _)| written != id);
                table.writes.push((id.clone(), value));
                Ok(Term::Table(table))
            }
            (Term::Table(table), _) => {
                // A row under an id this language can't write is under some id: a fresh one says that.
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
        Ok(Term::Written(self.applied(&name, &[parent, part], &sort)))
    }

    fn id_of(&mut self, _record: &Name, id: &Term) -> Step<Term> {
        Ok(id.clone())
    }

    fn person_of(&mut self, principal: &Term) -> Step<Term> {
        let sort = self.sort_of(&Type::User, DepthLeft::of(RECURSION))?;
        let Term::Written(principal) = principal else {
            return Ok(Term::Written(self.fresh(&sort)));
        };
        Ok(Term::Written(self.applied("g_person_of", &[principal], &sort)))
    }

    fn format(&mut self, _template: &str, _values: Vec<Term>) -> Step<Term> {
        Ok(Term::Unknown)
    }

    fn cron_next(&mut self, _schedule: &str, _zone: &str, _after: &Term) -> Step<Term> {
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
                text: String::from(format!("(r_{hash}_{} {})", field.as_str(), written.text)),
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
                Some(_) => format!("((_ is {constructor}) {})", written.text),
                None => format!("(= {} {constructor})", written.text),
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
                text: String::from(format!("(d_{hash}_{} {})", name.as_str(), written.text)),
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
