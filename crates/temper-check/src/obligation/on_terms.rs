//! The step over solver terms (S-VERIFY-05): [`OnTerms`] is what the prover passes the one step, and
//! [`move_over_terms`] runs that step over it, the generated rule checks included.
//!
//! A value is one term of the sort `Held`, since the step's operations say nothing of a value's type. Truth and
//! numbers are the solver's own: a guard's arithmetic is `+` and `<=` on `Int` under `of_number` and `number_of`, and a
//! choice is `ite`. Everything else is a function [`SIGNATURE`] declares, so a term says what happened and computes
//! nothing. What each of those functions means is the evaluator's to say, on a move's concrete values, and a solver's
//! once a question gives it the facts about them.
//!
//! A condition does not stop a run here. It is noted, in order, and the run goes on, so the formula is the conditions
//! and what the move leaves if they hold. What can't be built where a run goes on, in a branch that may never be taken,
//! is a term that stops if it is ever read.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::action::Action;
use temper_ir::kinds::expr::CalendarPart;
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{STAMP_NAMES, Stamp};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Int, Name, Text, Time, Value};
use temper_step::interpret::{Decided, Tables, transition};
use temper_step::terms::{BOOL, INT, NameId, Node, Op, Quantifier, SortId, TermError, TermId, Terms};
use temper_step::value_side::{Step, StepError, ValueSide};
use temper_step::{Move, TransitionTable};

/// A function's parameters and result, as [`SIGNATURE`] says them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Truth,
    Number,
    Held,
    /// A name: a field's, a variant's, a record type's.
    Word,
}

/// Every function a step over solver terms can call, and its sorts.
pub const SIGNATURE: &[(&str, &[Of], Of)] = &[
    ("of_truth", &[Of::Truth], Of::Held),
    ("truth_of", &[Of::Held], Of::Truth),
    ("of_number", &[Of::Number], Of::Held),
    ("of_milliseconds", &[Of::Number], Of::Held),
    ("of_time", &[Of::Number], Of::Held),
    ("number_of", &[Of::Held], Of::Number),
    ("number_like", &[Of::Held, Of::Number], Of::Held),
    ("divide", &[Of::Held, Of::Held], Of::Held),
    ("remainder", &[Of::Held, Of::Held], Of::Held),
    ("member", &[Of::Held, Of::Held], Of::Truth),
    ("empty_set", &[], Of::Held),
    ("set_with", &[Of::Held, Of::Held], Of::Held),
    ("size", &[Of::Held], Of::Number),
    ("union", &[Of::Held, Of::Held], Of::Held),
    ("intersection", &[Of::Held, Of::Held], Of::Held),
    ("difference", &[Of::Held, Of::Held], Of::Held),
    ("is_subset", &[Of::Held, Of::Held], Of::Truth),
    ("empty_list", &[], Of::Held),
    ("append", &[Of::Held, Of::Held], Of::Held),
    ("length", &[Of::Held], Of::Number),
    ("head", &[Of::Held], Of::Held),
    ("tail", &[Of::Held], Of::Held),
    ("concat", &[Of::Held, Of::Held], Of::Held),
    ("at", &[Of::Held, Of::Held], Of::Held),
    ("empty_map", &[], Of::Held),
    ("put", &[Of::Held, Of::Held, Of::Held], Of::Held),
    ("keys", &[Of::Held], Of::Held),
    ("has_key", &[Of::Held, Of::Held], Of::Truth),
    ("get", &[Of::Held, Of::Held], Of::Held),
    ("empty_record", &[], Of::Held),
    ("with", &[Of::Held, Of::Word, Of::Held], Of::Held),
    ("field", &[Of::Held, Of::Word], Of::Held),
    ("variant", &[Of::Word], Of::Held),
    ("variant_holding", &[Of::Word, Of::Held], Of::Held),
    ("is_variant", &[Of::Held, Of::Word], Of::Truth),
    ("payload", &[Of::Held, Of::Word], Of::Held),
    ("stop", &[], Of::Held),
    ("child_id", &[Of::Held, Of::Held], Of::Held),
    ("id_of", &[Of::Word, Of::Held], Of::Held),
    ("id_named", &[Of::Word, Of::Held], Of::Held),
    ("person_of", &[Of::Held], Of::Held),
    ("format", &[Of::Held, Of::Held], Of::Held),
    ("cron_next", &[Of::Held, Of::Held, Of::Held], Of::Held),
    ("digest", &[Of::Held], Of::Held),
    ("calendar", &[Of::Word, Of::Held], Of::Held),
];

/// How a function's name says it is a literal, with the literal after it.
pub const TEXT_PREFIX: &str = "text:";
pub const WORD_PREFIX: &str = "word:";

/// The calendar's parts, by the word a term names each with.
pub const CALENDAR_PARTS: [(&str, CalendarPart); 7] = [
    ("year", CalendarPart::Year),
    ("month", CalendarPart::Month),
    ("day", CalendarPart::Day),
    ("hour", CalendarPart::Hour),
    ("minute", CalendarPart::Minute),
    ("second", CalendarPart::Second),
    ("weekday", CalendarPart::Weekday),
];

/// What a variable of the formula stands for, of what the kernel hands a move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fact {
    Input(Name),
    Now,
    Principal,
    ActingFor,
    /// The record whose message the move takes (decision 191 (j)).
    Sender,
    CausedBy(Cause),
    CallerIs(CallerKind),
    AgentKindIs(Name),
}

impl Fact {
    /// Its value on this move, handed this sender if a message caused it, if it has one there: an input not given, a
    /// person nobody acts for and the sender of a move no message caused have none.
    pub fn on(&self, one: &Move, sender: Option<&Value>) -> Option<Value> {
        match self {
            Fact::Sender => sender.cloned(),
            Fact::Input(key) => one.input.get(key).cloned(),
            Fact::Now => Some(Value::Time(one.now.clone())),
            Fact::Principal => Some(Value::Principal(one.principal.clone())),
            Fact::ActingFor => one.principal.person().cloned().map(Value::User),
            Fact::CausedBy(cause) => Some(Value::Bool(one.cause == *cause)),
            Fact::CallerIs(kind) => Some(Value::Bool(one.principal.kind() == *kind)),
            Fact::AgentKindIs(kind) => Some(Value::Bool(one.principal.agent_kind() == Some(kind))),
        }
    }
}

/// What a `filter`, a `transform` or a `fold` runs for each item, which the term that calls it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Filter,
    Transform,
    Fold,
}

/// One function the step's run over a collection declared: its first argument is the collection, a fold's second what
/// it starts from, and the rest are what its body reads, so that a solver sees what the function depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition {
    pub way: Way,
    pub item: TermId,
    /// What a fold holds so far.
    pub total: Option<TermId>,
    pub body: TermId,
}

/// A number as a term can hold it, if it can.
pub fn small_number(number: &Int) -> Option<i128> {
    if number.magnitude().len() > size_of::<u128>() {
        return None;
    }
    let shifted = |total: u128, byte: &u8| total.wrapping_shl(u8::BITS) | u128::from(*byte);
    let magnitude = i128::try_from(number.magnitude().iter().fold(0, shifted)).ok()?;
    if number.is_negative() {
        magnitude.checked_neg()
    } else {
        Some(magnitude)
    }
}

fn stopped_by(error: TermError) -> StepError {
    match error {
        TermError::Limit(reached) => StepError::Limit(reached),
        TermError::IllSorted
        | TermError::UnknownName
        | TermError::DeclaredTwice
        | TermError::NotInThisArena
        | TermError::WouldCapture
        | TermError::WitnessOfOpenFormula
        | TermError::BadBinder
        | TermError::BadDatatype
        | TermError::KeyHoldsAMap => StepError::WrongType {
            operation: "a solver term",
        },
    }
}

/// The step over solver terms, for one move.
pub struct OnTerms {
    terms: Terms,
    held: SortId,
    word: SortId,
    conditions: Vec<TermId>,
    /// The condition of each follow-on that happens only on one, in the order the step met them. A run keeps every
    /// such follow-on, and its reading on a move's values leaves out each whose condition is false there.
    follow_on_conditions: Vec<TermId>,
    facts: Vec<(TermId, Fact)>,
    definitions: BTreeMap<NameId, Definition>,
    made: u64,
    past_a_limit: bool,
}

impl OnTerms {
    pub fn new() -> Step<Self> {
        let mut terms = Terms::new();
        let held = terms.declare_sort("Held").map_err(stopped_by)?;
        let word = terms.declare_sort("Word").map_err(stopped_by)?;
        let sort_of = |of: &Of| match of {
            Of::Truth => BOOL,
            Of::Number => INT,
            Of::Held => held,
            Of::Word => word,
        };
        for (name, params, result) in SIGNATURE {
            let params = params.iter().map(sort_of).collect();
            terms
                .declare_function(name, params, sort_of(result))
                .map_err(stopped_by)?;
        }
        Ok(Self {
            terms,
            held,
            word,
            conditions: Vec::new(),
            follow_on_conditions: Vec::new(),
            facts: Vec::new(),
            definitions: BTreeMap::new(),
            made: 0,
            past_a_limit: false,
        })
    }

    pub fn terms(&self) -> &Terms {
        &self.terms
    }

    /// The conditions of the move, in the order the step noted them.
    pub fn conditions(&self) -> &[TermId] {
        &self.conditions
    }

    /// The condition of each follow-on that happens only on one, in the order the run kept them.
    pub fn follow_on_conditions(&self) -> &[TermId] {
        &self.follow_on_conditions
    }

    /// The variables of what the kernel hands a move that this run read.
    pub fn facts(&self) -> &[(TermId, Fact)] {
        &self.facts
    }

    pub fn definitions(&self) -> &BTreeMap<NameId, Definition> {
        &self.definitions
    }

    /// Did a term of this move grow past what a term may be? What a move's term can't hold says nothing of the move.
    pub fn went_past_a_limit(&self) -> bool {
        self.past_a_limit
    }

    fn noting_a_limit(&mut self, made: Result<TermId, TermError>) -> Step<TermId> {
        self.past_a_limit |= matches!(made, Err(TermError::Limit(_)));
        made.map_err(stopped_by)
    }

    fn apply(&mut self, function: &str, args: Vec<TermId>) -> Step<TermId> {
        let symbol = self.terms.name(function);
        let made = self.terms.call(symbol, args);
        self.noting_a_limit(made)
    }

    fn op(&mut self, op: Op, args: Vec<TermId>) -> Step<TermId> {
        let made = self.terms.op(op, args);
        self.noting_a_limit(made)
    }

    /// What `outer` was built from, if it is one of these functions of one thing.
    fn inside(&self, outer: TermId, functions: &[&str]) -> Option<TermId> {
        let Node::Call { symbol, args } = self.terms.node(outer).ok()? else {
            return None;
        };
        let [inner] = args.as_slice() else {
            return None;
        };
        functions.contains(&self.terms.name_text(*symbol)?).then_some(*inner)
    }

    fn truth(&mut self, held: TermId) -> Step<TermId> {
        match self.inside(held, &["of_truth"]) {
            Some(truth) => Ok(truth),
            None => self.apply("truth_of", vec![held]),
        }
    }

    fn number(&mut self, held: TermId) -> Step<TermId> {
        match self.inside(held, &["of_number", "of_milliseconds", "of_time"]) {
            Some(number) => Ok(number),
            None => self.apply("number_of", vec![held]),
        }
    }

    /// A number of the kind `kind_of` is.
    fn number_like(&mut self, kind_of: TermId, number: TermId) -> Step<TermId> {
        if self.inside(kind_of, &["of_number"]).is_some() {
            return self.apply("of_number", vec![number]);
        }
        self.apply("number_like", vec![kind_of, number])
    }

    fn of_truth(&mut self, truth: TermId) -> Step<TermId> {
        self.apply("of_truth", vec![truth])
    }

    fn compared(&mut self, op: Op, one: TermId, two: TermId) -> Step<TermId> {
        let (first, second) = (self.number(one)?, self.number(two)?);
        let holds = self.op(op, vec![first, second])?;
        self.of_truth(holds)
    }

    fn arithmetic(&mut self, op: Op, one: TermId, two: TermId) -> Step<TermId> {
        let (first, second) = (self.number(one)?, self.number(two)?);
        let result = self.op(op, vec![first, second])?;
        self.number_like(one, result)
    }

    fn literal_named(&mut self, prefix: &str, text: &str, sort: SortId) -> Step<TermId> {
        let name = format!("{prefix}{text}");
        let symbol = self
            .terms
            .declare_function(&name, Vec::new(), sort)
            .map_err(stopped_by)?;
        self.terms.call(symbol, Vec::new()).map_err(stopped_by)
    }

    fn text(&mut self, text: &str) -> Step<TermId> {
        self.literal_named(TEXT_PREFIX, text, self.held)
    }

    fn word(&mut self, text: &str) -> Step<TermId> {
        self.literal_named(WORD_PREFIX, text, self.word)
    }

    fn number_literal(&mut self, number: &Int) -> Step<TermId> {
        let small = small_number(number).ok_or(StepError::WrongType {
            operation: "a number past what a term can hold",
        })?;
        Ok(self.terms.int(small))
    }

    fn fresh(&mut self, sort: SortId) -> TermId {
        self.made = self.made.saturating_add(1);
        self.terms.var(&format!("item_{}", self.made), sort)
    }

    /// A variable of what the kernel hands a move, one for each thing it is asked for.
    fn fact(&mut self, name: &str, sort: SortId, fact: Fact) -> TermId {
        let var = self.terms.var(name, sort);
        if !self.facts.iter().any(|(known, _)| *known == var) {
            self.facts.push((var, fact));
        }
        var
    }

    /// What a body gives, or if it can't be built, the term that stops if it is ever read.
    fn or_stop(&mut self, body: impl FnOnce(&mut Self) -> Step<TermId>) -> Step<TermId> {
        match body(self) {
            Ok(term) => Ok(term),
            Err(_) => self.apply("stop", Vec::new()),
        }
    }

    fn quantified(&mut self, quantifier: Quantifier, item: TermId, body: TermId) -> Step<TermId> {
        let holds = self
            .terms
            .quantified(quantifier, vec![item], body)
            .map_err(stopped_by)?;
        self.of_truth(holds)
    }

    /// The function a `filter`, `transform` or `fold` is: a new name for each, over what its body reads.
    fn defined(&mut self, definition: Definition, over: TermId, start: Option<TermId>) -> Step<TermId> {
        let reads: Vec<TermId> = self
            .terms
            .free_vars(definition.body)
            .map_err(stopped_by)?
            .iter()
            .copied()
            .filter(|var| *var != definition.item && Some(*var) != definition.total)
            .collect();
        let mut args = vec![over];
        args.extend(start);
        args.extend(reads);
        let mut params = Vec::new();
        for arg in &args {
            params.push(self.terms.sort_of(*arg).map_err(stopped_by)?);
        }
        self.made = self.made.saturating_add(1);
        let name = format!("run_{}", self.made);
        let symbol = self
            .terms
            .declare_function(&name, params, self.held)
            .map_err(stopped_by)?;
        self.definitions.insert(symbol, definition);
        self.terms.call(symbol, args).map_err(stopped_by)
    }

    /// A value the spec writes, as what the step's own operations would have made it from.
    fn literal_at(&mut self, value: &Value, depth: DepthLeft) -> Step<TermId> {
        let below = depth.deeper().map_err(StepError::Limit)?;
        match value {
            Value::Bool(holds) => {
                let holds = self.terms.truth(*holds);
                self.of_truth(holds)
            }
            Value::Int(number) => {
                let number = self.number_literal(number)?;
                self.apply("of_number", vec![number])
            }
            Value::Milliseconds(number) => {
                let number = self.number_literal(number)?;
                self.apply("of_milliseconds", vec![number])
            }
            Value::Time(Time(moment)) => {
                let moment = self.number_literal(moment)?;
                self.apply("of_time", vec![moment])
            }
            Value::Text(text) => self.text(text),
            Value::Record(fields) => {
                let mut record = self.apply("empty_record", Vec::new())?;
                for (field, held) in fields {
                    let held = self.literal_at(held, below.child())?;
                    let field = self.word(field.as_str())?;
                    record = self.apply("with", vec![record, field, held])?;
                }
                Ok(record)
            }
            Value::List(items) => {
                let mut list = self.apply("empty_list", Vec::new())?;
                for item in items {
                    let item = self.literal_at(item, below.child())?;
                    list = self.apply("append", vec![list, item])?;
                }
                Ok(list)
            }
            Value::Set(items) => {
                let mut set = self.apply("empty_set", Vec::new())?;
                for item in items {
                    let item = self.literal_at(item, below.child())?;
                    set = self.apply("set_with", vec![set, item])?;
                }
                Ok(set)
            }
            Value::Map(entries) => {
                let mut map = self.apply("empty_map", Vec::new())?;
                for (key, held) in entries {
                    let key = self.literal_at(key, below.child())?;
                    let held = self.literal_at(held, below.child())?;
                    map = self.apply("put", vec![map, key, held])?;
                }
                Ok(map)
            }
            Value::Sum { variant, payload } => {
                let name = self.word(variant.as_str())?;
                match payload {
                    Some(payload) => {
                        let payload = self.literal_at(payload, below.child())?;
                        self.apply("variant_holding", vec![name, payload])
                    }
                    None => self.apply("variant", vec![name]),
                }
            }
            Value::Id { record, id } => {
                let record = self.word(record.as_str())?;
                let id = self.text(id.as_str())?;
                self.apply("id_named", vec![record, id])
            }
            Value::Blob(_) | Value::ForeignId { .. } | Value::User(_) | Value::Principal(_) => {
                Err(StepError::WrongType {
                    operation: "a literal no spec may write",
                })
            }
        }
    }

    fn stamp_word(&mut self, which: Stamp) -> Step<TermId> {
        let [created, updated] = STAMP_NAMES;
        self.word(match which {
            Stamp::Created => created,
            Stamp::Updated => updated,
        })
    }
}

impl ValueSide for OnTerms {
    type Term = TermId;

    fn input(&mut self, key: &Name) -> Step<TermId> {
        let name = format!("input_{}", key.as_str());
        Ok(self.fact(&name, self.held, Fact::Input(key.clone())))
    }

    fn now(&mut self) -> Step<TermId> {
        Ok(self.fact("now", self.held, Fact::Now))
    }

    fn principal(&mut self) -> Step<TermId> {
        Ok(self.fact("principal", self.held, Fact::Principal))
    }

    fn acting_for(&mut self) -> Step<TermId> {
        Ok(self.fact("acting_for", self.held, Fact::ActingFor))
    }

    fn sender(&mut self) -> Step<TermId> {
        Ok(self.fact("sender", self.held, Fact::Sender))
    }

    fn caused_by(&mut self, cause: Cause) -> Step<TermId> {
        let var = self.fact(&format!("caused_by_{cause:?}"), BOOL, Fact::CausedBy(cause));
        self.of_truth(var)
    }

    fn caller_is(&mut self, kind: CallerKind) -> Step<TermId> {
        let var = self.fact(&format!("caller_is_{kind:?}"), BOOL, Fact::CallerIs(kind));
        self.of_truth(var)
    }

    fn agent_kind_is(&mut self, kind: &Name) -> Step<TermId> {
        let var = self.fact(
            &format!("agent_kind_is_{}", kind.as_str()),
            BOOL,
            Fact::AgentKindIs(kind.clone()),
        );
        self.of_truth(var)
    }

    fn may_go_on(&mut self, condition: &TermId) -> Step<bool> {
        let condition = self.truth(*condition)?;
        self.conditions.push(condition);
        Ok(true)
    }

    fn follows(&mut self, condition: &TermId) -> Step<bool> {
        let condition = self.truth(*condition)?;
        self.follow_on_conditions.push(condition);
        Ok(true)
    }

    fn choose<Then, Otherwise>(&mut self, condition: &TermId, then: Then, otherwise: Otherwise) -> Step<TermId>
    where
        Then: FnOnce(&mut Self) -> Step<TermId>,
        Otherwise: FnOnce(&mut Self) -> Step<TermId>,
    {
        let condition = self.truth(*condition)?;
        let then = self.or_stop(then)?;
        let otherwise = self.or_stop(otherwise)?;
        self.op(Op::Ite, vec![condition, then, otherwise])
    }

    fn for_all<Body>(&mut self, over: &TermId, mut body: Body) -> Step<TermId>
    where
        Body: FnMut(&mut Self, &TermId) -> Step<TermId>,
    {
        let item = self.fresh(self.held);
        let answer = self.or_stop(|side| body(side, &item))?;
        let holds = self.truth(answer)?;
        let member = self.apply("member", vec![item, *over])?;
        let implied = self.op(Op::Implies, vec![member, holds])?;
        self.quantified(Quantifier::Forall, item, implied)
    }

    fn exists<Body>(&mut self, over: &TermId, mut body: Body) -> Step<TermId>
    where
        Body: FnMut(&mut Self, &TermId) -> Step<TermId>,
    {
        let item = self.fresh(self.held);
        let answer = self.or_stop(|side| body(side, &item))?;
        let holds = self.truth(answer)?;
        let member = self.apply("member", vec![item, *over])?;
        let both = self.op(Op::And, vec![member, holds])?;
        self.quantified(Quantifier::Exists, item, both)
    }

    fn filter<Body>(&mut self, over: &TermId, mut body: Body) -> Step<TermId>
    where
        Body: FnMut(&mut Self, &TermId) -> Step<TermId>,
    {
        let item = self.fresh(self.held);
        let body = self.or_stop(|side| body(side, &item))?;
        let definition = Definition {
            way: Way::Filter,
            item,
            total: None,
            body,
        };
        self.defined(definition, *over, None)
    }

    fn transform<Body>(&mut self, over: &TermId, mut body: Body) -> Step<TermId>
    where
        Body: FnMut(&mut Self, &TermId) -> Step<TermId>,
    {
        let item = self.fresh(self.held);
        let body = self.or_stop(|side| body(side, &item))?;
        let definition = Definition {
            way: Way::Transform,
            item,
            total: None,
            body,
        };
        self.defined(definition, *over, None)
    }

    fn fold<Body>(&mut self, over: &TermId, start: TermId, mut body: Body) -> Step<TermId>
    where
        Body: FnMut(&mut Self, &TermId, &TermId) -> Step<TermId>,
    {
        let item = self.fresh(self.held);
        let total = self.fresh(self.held);
        let body = self.or_stop(|side| body(side, &total, &item))?;
        let definition = Definition {
            way: Way::Fold,
            item,
            total: Some(total),
            body,
        };
        self.defined(definition, *over, Some(start))
    }

    fn literal(&mut self, value: &Value) -> Step<TermId> {
        self.literal_at(value, DepthLeft::of(RECURSION))
    }

    fn not(&mut self, one: &TermId) -> Step<TermId> {
        let truth = self.truth(*one)?;
        let denied = self.terms.not(truth).map_err(stopped_by)?;
        self.of_truth(denied)
    }

    fn equal(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        let same = self.terms.equals(*one, *two).map_err(stopped_by)?;
        self.of_truth(same)
    }

    fn negate(&mut self, one: &TermId) -> Step<TermId> {
        let number = self.number(*one)?;
        let negated = self.op(Op::Neg, vec![number])?;
        self.apply("of_number", vec![negated])
    }

    fn add(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.arithmetic(Op::Add, *one, *two)
    }

    fn subtract(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.arithmetic(Op::Sub, *one, *two)
    }

    fn multiply(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.arithmetic(Op::Mul, *one, *two)
    }

    fn divide(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.apply("divide", vec![*one, *two])
    }

    fn remainder(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.apply("remainder", vec![*one, *two])
    }

    fn less(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.compared(Op::Lt, *one, *two)
    }

    fn less_or_equal(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.compared(Op::Le, *one, *two)
    }

    fn time_plus(&mut self, time: &TermId, count: &TermId) -> Step<TermId> {
        let (moment, count) = (self.number(*time)?, self.number(*count)?);
        let later = self.op(Op::Add, vec![moment, count])?;
        self.apply("of_time", vec![later])
    }

    fn time_between(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        let (first, second) = (self.number(*one)?, self.number(*two)?);
        let earlier_first = self.op(Op::Lt, vec![first, second])?;
        let forward = self.op(Op::Sub, vec![second, first])?;
        let backward = self.op(Op::Sub, vec![first, second])?;
        let between = self.op(Op::Ite, vec![earlier_first, forward, backward])?;
        self.apply("of_milliseconds", vec![between])
    }

    fn make_set(&mut self, items: Vec<TermId>) -> Step<TermId> {
        let mut set = self.apply("empty_set", Vec::new())?;
        for item in items {
            set = self.apply("set_with", vec![set, item])?;
        }
        Ok(set)
    }

    fn size(&mut self, set: &TermId) -> Step<TermId> {
        let size = self.apply("size", vec![*set])?;
        self.apply("of_number", vec![size])
    }

    fn contains(&mut self, set: &TermId, item: &TermId) -> Step<TermId> {
        let held = self.apply("member", vec![*item, *set])?;
        self.of_truth(held)
    }

    fn union(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.apply("union", vec![*one, *two])
    }

    fn intersection(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.apply("intersection", vec![*one, *two])
    }

    fn difference(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.apply("difference", vec![*one, *two])
    }

    fn is_subset(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        let inside = self.apply("is_subset", vec![*one, *two])?;
        self.of_truth(inside)
    }

    fn make_list(&mut self, items: Vec<TermId>) -> Step<TermId> {
        let mut list = self.apply("empty_list", Vec::new())?;
        for item in items {
            list = self.apply("append", vec![list, item])?;
        }
        Ok(list)
    }

    fn length(&mut self, list: &TermId) -> Step<TermId> {
        let length = self.apply("length", vec![*list])?;
        self.apply("of_number", vec![length])
    }

    fn head(&mut self, list: &TermId) -> Step<TermId> {
        self.apply("head", vec![*list])
    }

    fn tail(&mut self, list: &TermId) -> Step<TermId> {
        self.apply("tail", vec![*list])
    }

    fn append(&mut self, list: &TermId, item: &TermId) -> Step<TermId> {
        self.apply("append", vec![*list, *item])
    }

    fn concat(&mut self, one: &TermId, two: &TermId) -> Step<TermId> {
        self.apply("concat", vec![*one, *two])
    }

    fn at(&mut self, list: &TermId, position: &TermId) -> Step<TermId> {
        self.apply("at", vec![*list, *position])
    }

    fn make_map(&mut self, entries: Vec<(TermId, TermId)>) -> Step<TermId> {
        let mut map = self.apply("empty_map", Vec::new())?;
        for (key, value) in entries {
            map = self.apply("put", vec![map, key, value])?;
        }
        Ok(map)
    }

    fn keys(&mut self, map: &TermId) -> Step<TermId> {
        self.apply("keys", vec![*map])
    }

    fn has_key(&mut self, map: &TermId, key: &TermId) -> Step<TermId> {
        let has = self.apply("has_key", vec![*map, *key])?;
        self.of_truth(has)
    }

    /// Reading what the map was just given under this key is that value. Each effect reads and writes one row, so without
    /// this a move's term doubles with each effect it has.
    fn get(&mut self, map: &TermId, key: &TermId) -> Step<TermId> {
        if let Ok(Node::Call { symbol, args }) = self.terms.node(*map)
            && let [_, written, value] = args.as_slice()
            && *written == *key
            && self.terms.name_text(*symbol) == Some("put")
        {
            return Ok(*value);
        }
        self.apply("get", vec![*map, *key])
    }

    fn put(&mut self, map: TermId, key: &TermId, value: TermId) -> Step<TermId> {
        self.apply("put", vec![map, *key, value])
    }

    fn make_record(&mut self, fields: BTreeMap<Name, TermId>) -> Step<TermId> {
        let mut record = self.apply("empty_record", Vec::new())?;
        for (field, value) in fields {
            let field = self.word(field.as_str())?;
            record = self.apply("with", vec![record, field, value])?;
        }
        Ok(record)
    }

    fn field(&mut self, of: &TermId, _record: &Name, field: &Name) -> Step<TermId> {
        let field = self.word(field.as_str())?;
        self.apply("field", vec![*of, field])
    }

    fn with(&mut self, of: &TermId, field: &Name, value: &TermId) -> Step<TermId> {
        let field = self.word(field.as_str())?;
        self.apply("with", vec![*of, field, *value])
    }

    fn stamp(&mut self, of: &TermId, which: Stamp) -> Step<TermId> {
        let field = self.stamp_word(which)?;
        self.apply("field", vec![*of, field])
    }

    fn stamped(&mut self, of: &TermId, which: Stamp, time: &TermId) -> Step<TermId> {
        let field = self.stamp_word(which)?;
        self.apply("with", vec![*of, field, *time])
    }

    fn variant(&mut self, name: &Name, payload: Option<&TermId>) -> Step<TermId> {
        let name = self.word(name.as_str())?;
        match payload {
            Some(payload) => self.apply("variant_holding", vec![name, *payload]),
            None => self.apply("variant", vec![name]),
        }
    }

    fn is_variant(&mut self, on: &TermId, name: &Name) -> Step<TermId> {
        let name = self.word(name.as_str())?;
        let holds = self.apply("is_variant", vec![*on, name])?;
        self.of_truth(holds)
    }

    fn payload(&mut self, on: &TermId, name: &Name) -> Step<TermId> {
        let name = self.word(name.as_str())?;
        self.apply("payload", vec![*on, name])
    }

    fn no_matching_arm(&mut self) -> Step<TermId> {
        self.apply("stop", Vec::new())
    }

    fn child_id(&mut self, parent: &TermId, part: &TermId) -> Step<TermId> {
        self.apply("child_id", vec![*parent, *part])
    }

    fn id_of(&mut self, record: &Name, id: &TermId) -> Step<TermId> {
        let record = self.word(record.as_str())?;
        self.apply("id_of", vec![record, *id])
    }

    fn made_id(&mut self, record: &Name, text: &TermId) -> Step<TermId> {
        let record = self.word(record.as_str())?;
        self.apply("id_named", vec![record, *text])
    }

    fn person_of(&mut self, principal: &TermId) -> Step<TermId> {
        self.apply("person_of", vec![*principal])
    }

    fn format(&mut self, template: &Text, values: Vec<TermId>) -> Step<TermId> {
        let template = self.text(template.as_str())?;
        let values = self.make_list(values)?;
        self.apply("format", vec![template, values])
    }

    fn cron_next(&mut self, schedule: &Text, zone: &Text, after: &TermId) -> Step<TermId> {
        let (schedule, zone) = (self.text(schedule.as_str())?, self.text(zone.as_str())?);
        self.apply("cron_next", vec![schedule, zone, *after])
    }

    fn digest(&mut self, text: &TermId) -> Step<TermId> {
        self.apply("digest", vec![*text])
    }

    fn calendar(&mut self, part: CalendarPart, time: &TermId) -> Step<TermId> {
        let named = CALENDAR_PARTS.iter().find(|(_, named)| *named == part);
        let word = named.map_or(String::new(), |(word, _)| word.to_string());
        let part = self.word(&word)?;
        self.apply("calendar", vec![part, *time])
    }
}

/// One action's move over solver terms, with what it read and what it came to.
pub struct OverTerms {
    pub side: OnTerms,
    /// The variable of each record type's table before the move.
    pub tables: BTreeMap<Name, TermId>,
    /// The variable of the id the move names.
    pub id: TermId,
    /// What the step gave: where it stopped being able to go on counts as a stop after the conditions it noted.
    pub decided: Step<Decided<TermId>>,
}

/// The one step, then every generated rule check on the next records it computed, as [`temper_step::step`] runs them.
fn checked_transition(
    side: &mut OnTerms,
    table: &TransitionTable,
    action: &Action,
    before: &Tables<TermId>,
    id: &TermId,
) -> Step<Decided<TermId>> {
    let app = table.app();
    let moved = match transition(side, app, action, before, id, &DepthLeft::whole(RECURSION))? {
        Decided::Applied(moved) => moved,
        Decided::Refused(refusal) => return Ok(Decided::Refused(refusal)),
    };
    for check in table.checks() {
        if let Some(refusal) = check.run(side, app, action, before, &moved) {
            return Ok(Decided::Refused(refusal));
        }
    }
    Ok(Decided::Applied(moved))
}

/// Runs the one step over solver terms, its generated rule checks included, on these record types' tables.
pub fn move_over_terms<'t>(
    table: &TransitionTable,
    action: &Action,
    record_types: impl Iterator<Item = &'t Name>,
) -> Step<OverTerms> {
    let mut side = OnTerms::new()?;
    let held = side.held;
    let mut tables: Tables<TermId> = BTreeMap::new();
    for record in record_types {
        tables.insert(
            record.clone(),
            side.terms.var(&format!("table_{}", record.as_str()), held),
        );
    }
    let id = side.terms.var("id", held);
    let decided = checked_transition(&mut side, table, action, &tables, &id);
    Ok(OverTerms {
        side,
        tables,
        id,
        decided,
    })
}
