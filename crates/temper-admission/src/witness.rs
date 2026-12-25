//! The one solver pass that looks for a witness a search's bounds left out: a run that breaks a rule (S-VERIFY-04), or
//! a run that ends in a move of an action the vacuity search did not show enabled (S-VERIFY-10); and the proof that an
//! action's move can never commit at all.
//!
//! A run the first searches did not reach can need values no literal of the app holds, such as a time in a window a
//! rule computes or a map entry a guard looks for, and rows that moves before it set up. The solver picks them, from
//! the end: the target is a move that breaks the rule or a move of the action that commits, asked as the rules' own
//! question of each action alone ([`model_question`]). Its model gives the move's inputs and the row it moves from, as
//! close to a row a run reaches as the move allows: the question pins each field to that row, and where it has no model
//! the fields the solver names in its core are let go, then pinned again one at a time. Each field of that row the
//! reached row does not hold is the goal of the move before, asked the same way, until a move needs only the reached
//! row, or makes its row. Each value goes in and comes back by what the question's writer says its words mean
//! ([`Vocabulary`]): the text of a question is never read.
//!
//! A plan only chooses what a search tries: the planned actions, the moves that lead to them, and each planned input at
//! its planned values alone ([`AppOnTheStep::toward_plan`]). Where that search finds nothing it plans again from the
//! row nearest the target that it reached. Only a run the search finds that replays through the whole app's step
//! counts, so a wrong plan, or a model of a row no run holds, shows nothing and refuses nothing (S-VERIFY-03).
//!
//! Every question shares the solver budget it was given (B-04), the two orders of pinning again splitting it evenly,
//! and every search and walk spends what it was given of the app's states: neither has a budget of its own.

use std::collections::{BTreeMap, BTreeSet};

use temper_check::checker::text::{Sexp, read_sexps};
use temper_check::explorer::bounds::instance_for;
use temper_check::explorer::report::{Ending, Report};
use temper_check::explorer::{Budget, replayed_run_on, search_one_rule};
use temper_check::obligation::model::{MapWords, ModelQuestion, Said, TEXT_SORT, Vocabulary, reads_back};
use temper_check::obligation::{Asking, model_question, obligations_of};
use temper_io::at_once;
use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::{Action, Effect};
use temper_ir::kinds::expr::{BinaryOp, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::limits::{Count, Z3_WORK};
use temper_ir::values::{Name, Type, Value};
use temper_step::explore::{ExploreStep, RuleFacts, RuleKind};

use crate::explore_app::{AppMove, AppOnTheStep, FRESH_TEXT, Pinned, action_label, first_move, one_value_of};
use crate::proof_budget::ProofBudget;
use crate::solvers::{Answer, Tools, ask_cvc5_counted, z3_core_or_values_counted};

/// A row of a record, by its fields.
pub type Row = BTreeMap<Name, Value>;

/// What a witness is sought for: a run that breaks the rule at this place in the app, or a run that ends in a move of
/// the action at this place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Breaks(usize),
    Commits(usize),
}

impl Target {
    /// The rule whose question asks for the target's last move: the rule, or of the action that no move of it is taken.
    fn rule(self, app: &App) -> Option<Rule> {
        match self {
            Self::Breaks(at) => app.rules.get(at).cloned(),
            Self::Commits(place) => app.actions.get(place).and_then(commit_rule),
        }
    }

    /// The actions whose moves may be the target's last: of a rule, every action, since a move of any may break one of
    /// several records; of an action, that one.
    fn last_moves(self, app: &App) -> Vec<usize> {
        match self {
            Self::Breaks(_) => (0..app.actions.len()).collect(),
            Self::Commits(place) => vec![place],
        }
    }
}

/// A step rule that no move of this action is taken: its question has a model just where some state lets a move of it
/// through its guard and its step. The question both of its witness and of its proof that it never commits.
fn commit_rule(action: &Action) -> Option<Rule> {
    Some(Rule {
        name: Name::parse("no_move_taken").ok()?,
        sentence: Sentence("No move of this action is taken.".into()),
        form: RuleForm::Step {
            record: action.record.clone(),
            holds: Expr::Literal(Value::Bool(false)),
        },
        helper_facts: Vec::new(),
        proof_steps: Vec::new(),
        leads_to_outline: Vec::new(),
    })
}

/// What a plan names: its actions by place, the values each of their inputs takes, and the row each planned move moves
/// from, as its record and the fields it holds that the plan's start does not, nearest the target first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub actions: BTreeSet<usize>,
    pub inputs: Pinned,
    pub goals: Vec<(Name, Vec<(Name, Value)>)>,
}

impl Plan {
    /// Another plan's actions and input values, added to this one's.
    fn take_in(&mut self, other: &Self) {
        self.actions.extend(other.actions.iter().copied());
        for (key, values) in &other.inputs {
            let held = self.inputs.entry(key.clone()).or_default();
            for value in values {
                if !held.contains(value) {
                    held.push(value.clone());
                }
            }
        }
    }

    /// The place of the goal nearest the target that this row of this record meets.
    fn nearest_goal(&self, record: &Name, row: &Row) -> Option<usize> {
        self.goals
            .iter()
            .position(|(of, goal)| of == record && goal.iter().all(|(field, value)| meets(value, row.get(field))))
    }
}

/// Whether a row's value of a field meets a goal's, as [`goal_of`] says it: a map holds each of the goal's entries, and
/// any other value is the goal's.
fn meets(goal: &Value, held: Option<&Value>) -> bool {
    match (goal, held) {
        (Value::Map(entries), Some(Value::Map(held))) if !entries.is_empty() => entries
            .iter()
            .all(|(key, value)| held.iter().any(|(at, there)| at == key && there == value)),
        (goal, held) => held == Some(goal),
    }
}

/// A plan toward the target from `starts`, a row of each record a run reaches; with the solver's units spent. Each
/// level asks each action that may make the next move, in the app's order, for a move to the goal (first the target)
/// and takes the first that has one: its inputs join the plan, and, unless it makes its row, the fields of the row it
/// moves from that its record's start does not meet ([`meets`]) are the next goal, for the actions of that record. A
/// plan ends at a move that makes its row or needs only its start. None where no action moves to a goal, a goal comes
/// again, or the solver's work spent reaches `allowance` (B-04), which every question shares and the two orders of
/// pinning again split evenly.
fn plan_toward(
    app: &App,
    target: Target,
    starts: &BTreeMap<Name, Row>,
    tools: &Tools,
    allowance: u64,
) -> (Option<Plan>, u64) {
    let mut units = 0_u64;
    let Some(target_rule) = target.rule(app) else {
        return (None, units);
    };
    // Where a move needs some of its pins let go, which of them it pins again first is the record's field order, and no
    // question tells which the runs before it can meet: where that plan reaches no goal, plan once more in the other.
    let directions = [false, true];
    for (tried, backward) in directions.into_iter().enumerate() {
        let others = u64::try_from(directions.len().saturating_sub(tried))
            .unwrap_or(1)
            .max(1);
        let share = allowance.saturating_sub(units).checked_div(others).unwrap_or(0);
        let from = units;
        let mut plan = Plan::default();
        let mut seen: BTreeSet<(Name, Vec<(Name, Value)>)> = BTreeSet::new();
        let mut goal = target_rule.clone();
        let mut candidates = target.last_moves(app);
        let planned = 'level: loop {
            let mut moved = None;
            for &place in &candidates {
                let left = share.saturating_sub(units.saturating_sub(from));
                if left == 0 {
                    break 'level None;
                }
                let Some(action) = app.actions.get(place) else {
                    continue;
                };
                let start = starts.get(&action.record);
                let (found, used) = move_to(app, &goal, place, (start, backward), (tools, left));
                units = units.saturating_add(used);
                if let Some(found) = found {
                    moved = Some((place, found));
                    break;
                }
            }
            let Some((place, Moved { inputs, before })) = moved else {
                break None;
            };
            let Some(action) = app.actions.get(place) else {
                break None;
            };
            plan.actions.insert(place);
            for (key, value) in inputs {
                let values = plan
                    .inputs
                    .entry((action.record.clone(), action.name.clone(), key))
                    .or_default();
                if !values.contains(&value) {
                    values.push(value);
                }
            }
            // A move that makes its row needs no row before it.
            let Some(before) = before else {
                break Some(plan);
            };
            let start = starts.get(&action.record);
            let differs: Vec<(Name, Value)> = before
                .into_iter()
                .filter(|(field, value)| !meets(value, start.and_then(|start| start.get(field))))
                .collect();
            if differs.is_empty() {
                break Some(plan);
            }
            if !seen.insert((action.record.clone(), differs.clone())) {
                break None;
            }
            goal = goal_rule(&action.record, goal_of(&action.record, &differs));
            plan.goals.push((action.record.clone(), differs));
            candidates = (0..app.actions.len())
                .filter(|&at| app.actions.get(at).is_some_and(|one| one.record == action.record))
                .collect();
        };
        if planned.is_some() {
            return (planned, units);
        }
    }
    (None, units)
}

/// What a goal of these fields' values says of a row: each field holds its value, and a map each entry of it.
fn goal_of(record: &Name, differs: &[(Name, Value)]) -> Expr {
    let mut said = Vec::new();
    for (field, value) in differs {
        let of = Expr::Field {
            of: Box::new(Expr::This),
            record: record.clone(),
            field: field.clone(),
        };
        if let Value::Map(entries) = value
            && !entries.is_empty()
        {
            for (key, value) in entries.iter() {
                let key = Expr::Literal(key.clone());
                let keys = Expr::Unary(UnaryOp::Keys, Box::new(of.clone()));
                said.push(Expr::Binary(BinaryOp::Contains, Box::new(keys), Box::new(key.clone())));
                let at = Expr::Binary(BinaryOp::Get, Box::new(of.clone()), Box::new(key));
                said.push(Expr::Binary(
                    BinaryOp::Equal,
                    Box::new(at),
                    Box::new(Expr::Literal(value.clone())),
                ));
            }
        } else {
            said.push(Expr::Binary(
                BinaryOp::Equal,
                Box::new(of),
                Box::new(Expr::Literal(value.clone())),
            ));
        }
    }
    Expr::Many(ManyOp::And, said)
}

/// A rule of one record that a goal does not hold: its question asks for a move from a row the goal does not hold of
/// to one it does.
fn goal_rule(record: &Name, goal: Expr) -> Rule {
    Rule {
        name: Name::parse("planned_goal").unwrap_or_else(|_| record.clone()),
        sentence: Sentence("No move reaches the planned goal.".into()),
        form: RuleForm::SingleRecord {
            record: record.clone(),
            holds: Expr::Unary(UnaryOp::Not, Box::new(goal)),
        },
        helper_facts: Vec::new(),
        proof_steps: Vec::new(),
        leads_to_outline: Vec::new(),
    }
}

/// A move a model gives: its inputs, and the row it moves from, none where it makes its row.
struct Moved {
    inputs: Row,
    before: Option<Row>,
}

/// How one value of a model reads back: one word, or a map's entries.
enum Shape {
    One,
    Map(Vec<Entry>),
}

/// One witness of a map's keys: whether the map holds it, the witness, and the map's value at it where the question
/// reads values.
struct Entry {
    has: String,
    key: String,
    value: Option<String>,
}

/// One value a model is asked for: an input of the move or a field of the row it moves from, the word the model names
/// it by and the sort that word is of, what the question is told so that it does, and how it reads back.
struct Read {
    name: Name,
    ty: Type,
    word: String,
    sort: String,
    said: String,
    shape: Shape,
}

impl Read {
    fn words(&self) -> Vec<String> {
        match &self.shape {
            Shape::One => vec![self.word.clone()],
            Shape::Map(entries) => entries
                .iter()
                .flat_map(|entry| [Some(entry.has.clone()), Some(entry.key.clone()), entry.value.clone()])
                .flatten()
                .collect(),
        }
    }
}

/// The entries of a map a model names: a map's value in a model is a function, which no value reads back, so the
/// question is told that each key the map holds is one of these witnesses. A model with more is barred, which only
/// narrows what is planned.
const MAP_ENTRIES: usize = 2;

/// Whether a model's value of this type reads back: one [`reads_back`] reads, or a text, which is an element named by
/// the texts it is told apart from.
fn readable(ty: &Type) -> bool {
    matches!(ty, Type::Text) || reads_back(ty)
}

/// How to read one value the vocabulary says a question reads, as the word `word`: a value [`readable`] reads, or a
/// map keyed by texts or numbers of such values, which the question reads by its words for maps of that sort. None for
/// any other.
fn read_of(said: &Said, word: String, vocabulary: &Vocabulary) -> Option<Read> {
    let mut told = format!(
        "(declare-const {word} {})\n(assert (= {word} {}))\n",
        said.sort, said.term
    );
    let shape = if let Type::Map(key, value) = &said.ty
        && matches!(key.as_ref(), Type::Text | Type::Int)
        && readable(value)
    {
        let MapWords {
            has,
            get,
            key_sort,
            value_sort,
        } = vocabulary.maps.get(&said.sort)?;
        let mut entries = Vec::new();
        for at in 1..=MAP_ENTRIES {
            let (key, held) = (format!("{word}_key{at}"), format!("{word}_has{at}"));
            told.push_str(&format!(
                    "(declare-const {key} {key_sort})\n(declare-const {held} Bool)\n(assert (= {held} ({has} {word} {key})))\n"
                ));
            let value = get.as_ref().map(|get| {
                let value = format!("{word}_value{at}");
                told.push_str(&format!(
                    "(declare-const {value} {value_sort})\n(assert (= {value} ({get} {word} {key})))\n"
                ));
                value
            });
            entries.push(Entry { has: held, key, value });
        }
        let witnesses: Vec<String> = entries.iter().map(|entry| format!("(= w_k {})", entry.key)).collect();
        told.push_str(&format!(
            "(assert (forall ((w_k {key_sort})) (=> ({has} {word} w_k) (or {}))))\n",
            witnesses.join(" ")
        ));
        Shape::Map(entries)
    } else if readable(&said.ty) {
        Shape::One
    } else {
        return None;
    };
    Some(Read {
        name: said.name.clone(),
        ty: said.ty.clone(),
        sort: said.sort.clone(),
        word,
        said: told,
        shape,
    })
}

/// A move of the action at `place` that breaks `goal`, as close to `start`, the row of its record a run reaches, as the
/// move allows; with the units spent. Each case of its question is asked in turn, and the first with a model gives it.
fn move_to(
    app: &App,
    goal: &Rule,
    place: usize,
    (start, backward): (Option<&Row>, bool),
    (tools, allowance): (&Tools, u64),
) -> (Option<Moved>, u64) {
    let mut units = 0_u64;
    let (Some(action), Some(Ok(ModelQuestion { cases, vocabulary }))) =
        (app.actions.get(place), model_question(app, goal, place))
    else {
        return (None, units);
    };
    let makes = first_move(action);
    for case in &cases {
        // A case of a move that writes nothing the goal reads says only that it has no model.
        if case.trim() == "(assert false)" {
            continue;
        }
        let left = allowance.saturating_sub(units);
        if left == 0 {
            break;
        }
        let (found, used) = move_in_case(case, &vocabulary, (makes, start, backward), (tools, left));
        units = units.saturating_add(used);
        if found.is_some() {
            return (found, units);
        }
    }
    (None, units)
}

/// [`move_to`] in one case of its question. Its question pins each field of the row the move is from that it reads to
/// `start`'s value, each pin named; where it has no model, the pins the solver names as its core are let go, until it
/// has one, and then each let go is pinned again where it still has one, so the row differs from `start` only where the
/// move needs it to: in the record's field order, or where `backward`, in the other. A move that makes its row is from
/// no row, so it pins none and reads none.
fn move_in_case(
    case: &str,
    vocabulary: &Vocabulary,
    (makes, start, backward): (bool, Option<&Row>, bool),
    (tools, allowance): (&Tools, u64),
) -> (Option<Moved>, u64) {
    let mut units = 0_u64;
    let mut fresh = 0_usize;
    let mut word = || {
        fresh = fresh.saturating_add(1);
        format!("w_{fresh}")
    };
    let inputs: Vec<Read> = vocabulary
        .inputs
        .iter()
        .filter_map(|said| read_of(said, word(), vocabulary))
        .collect();
    let fields: Vec<Read> = if makes {
        Vec::new()
    } else {
        vocabulary
            .fields
            .iter()
            .filter_map(|said| read_of(said, word(), vocabulary))
            .collect()
    };
    // Each text the case names, by its word: the vocabulary's, and a word of its own for each text `start` holds that
    // none stands for, so that a pin can name it. No two are one text, so a model's element of one reads back as it.
    let mut texts: BTreeMap<String, String> = vocabulary.texts.clone();
    let mut told_texts = String::new();
    if vocabulary.text_sort
        && let Some(start) = start
        && !makes
    {
        let mut held = BTreeSet::new();
        let mut values: Vec<&Value> = start.values().collect();
        while let Some(value) = values.pop() {
            if let Value::Text(text) = value {
                held.insert(text.as_str().to_string());
            } else if let Value::Map(entries) = value {
                for (key, value) in entries.iter() {
                    values.push(key);
                    values.push(value);
                }
            }
        }
        held.retain(|text| !texts.values().any(|named| named == text));
        for (at, text) in held.into_iter().enumerate() {
            let word = format!("w_text{at}");
            told_texts.push_str(&format!("(declare-const {word} {TEXT_SORT})\n"));
            texts.insert(word, text);
        }
        if texts.len() > 1 {
            let words: Vec<&str> = texts.keys().map(String::as_str).collect();
            told_texts.push_str(&format!("(assert (distinct {}))\n", words.join(" ")));
        }
    }
    // A value of `start` as the case writes it in this sort: a text by the word that stands for it, anything else as the
    // vocabulary writes it.
    let write = |sort: &str, value: &Value| -> Option<String> {
        if let Value::Text(text) = value {
            return texts
                .iter()
                .find(|(_, held)| held.as_str() == text.as_str())
                .map(|(word, _)| word.clone());
        }
        vocabulary.written(sort, value)
    };
    // Each field's pin to `start`, where `start` has a value the case can write: a map's, that each witness holds one of
    // its entries and the rest none, so a map of more entries than witnesses has none.
    let pins: Vec<(String, String)> = fields
        .iter()
        .enumerate()
        .filter_map(|(at, read)| {
            let value = start?.get(&read.name)?;
            let pin = match (&read.shape, value, &read.ty) {
                (Shape::Map(entries), Value::Map(held), Type::Map(_, _)) if held.len() <= entries.len() => {
                    let words = vocabulary.maps.get(&read.sort)?;
                    let mut said = Vec::new();
                    let mut held = held.iter();
                    for entry in entries {
                        let Some((key, value)) = held.next() else {
                            said.push(format!("(not {})", entry.has));
                            continue;
                        };
                        said.push(entry.has.clone());
                        said.push(format!("(= {} {})", entry.key, write(&words.key_sort, key)?));
                        if let Some(word) = &entry.value {
                            said.push(format!("(= {word} {})", write(&words.value_sort, value)?));
                        }
                    }
                    format!("(and {})", said.join(" "))
                }
                (Shape::Map(_), _, _) => return None,
                (Shape::One, value, _) => format!("(= {} {})", read.word, write(&read.sort, value)?),
            };
            Some((format!("w_pin{at}"), pin))
        })
        .collect();
    let told: String = inputs
        .iter()
        .chain(&fields)
        .map(|read| read.said.as_str())
        .chain([told_texts.as_str()])
        .collect();
    let mut words: Vec<String> = inputs.iter().chain(&fields).flat_map(Read::words).collect();
    words.extend(texts.keys().cloned());
    let ask = |kept: &[bool], units: &mut u64| -> Option<(bool, String)> {
        let pinned: String = pins
            .iter()
            .zip(kept)
            .filter(|(_, kept)| **kept)
            .map(|((name, pin), _)| format!("(assert (! {pin} :named {name}))\n"))
            .collect();
        let left = allowance.saturating_sub(*units);
        if left == 0 {
            return None;
        }
        let work = Count(Z3_WORK.value().0.min(left));
        let question = format!("{case}{told}{pinned}");
        let (answer, printed, used) = z3_core_or_values_counted(tools, &question, &words, work).ok()?;
        // Each call counts at least a unit, so a solver that reports none still ends the plan.
        *units = units.saturating_add(used.0.max(1));
        match answer.as_str() {
            "sat" => Some((true, printed)),
            "unsat" => Some((false, printed)),
            _ => None,
        }
    };
    let mut kept = vec![true; pins.len()];
    let mut model = loop {
        let Some((has_model, printed)) = ask(&kept, &mut units) else {
            return (None, units);
        };
        if has_model {
            break printed;
        }
        let Some(core) = core_of(&printed) else {
            return (None, units);
        };
        let mut let_go = false;
        for (at, (name, _)) in pins.iter().enumerate() {
            if core.contains(name)
                && let Some(one) = kept.get_mut(at)
                && *one
            {
                *one = false;
                let_go = true;
            }
        }
        // A case with no model whatever its pins is the move's answer: it can't reach the goal.
        if !let_go {
            return (None, units);
        }
    };
    let order: Vec<usize> = match backward {
        false => (0..kept.len()).collect(),
        true => (0..kept.len()).rev().collect(),
    };
    for at in order {
        if kept.get(at).copied().unwrap_or(true) {
            continue;
        }
        let mut again = kept.clone();
        if let Some(one) = again.get_mut(at) {
            *one = true;
        }
        if let Some((true, printed)) = ask(&again, &mut units) {
            kept = again;
            model = printed;
        }
    }
    let Ok(read) = read_sexps(&model) else {
        return (None, units);
    };
    let Some(said) = values_of(&read) else {
        return (None, units);
    };
    let mut namer = Namer::new(&texts, &said);
    let read_all = |reads: &[Read], namer: &mut Namer| -> Option<Row> {
        reads
            .iter()
            .map(|read| Some((read.name.clone(), value_read(read, vocabulary, &said, namer)?)))
            .collect()
    };
    let (Some(inputs), Some(row)) = (read_all(&inputs, &mut namer), read_all(&fields, &mut namer)) else {
        return (None, units);
    };
    let before = (!makes).then_some(row);
    (Some(Moved { inputs, before }), units)
}

/// The names of the assertions an unsat core holds, as the solver answered `(get-unsat-core)`.
fn core_of(printed: &str) -> Option<BTreeSet<String>> {
    let read = read_sexps(printed).ok()?;
    read.iter().find_map(|one| match one {
        Sexp::List(names) if names.iter().all(|name| matches!(name, Sexp::Word(_))) => Some(
            names
                .iter()
                .filter_map(|name| match name {
                    Sexp::Word(word) => Some((*word).to_string()),
                    Sexp::Quoted(_) | Sexp::List(_) => None,
                })
                .collect(),
        ),
        Sexp::Word(_) | Sexp::Quoted(_) | Sexp::List(_) => None,
    })
}

/// What a model gave each word it was asked for, as the solver answered `(get-value (...))`: each word with its value.
fn values_of<'a, 't>(read: &'a [Sexp<'t>]) -> Option<BTreeMap<&'t str, &'a Sexp<'t>>> {
    let pairs = read.iter().find_map(|one| match one {
        Sexp::List(pairs)
            if !pairs.is_empty()
                && pairs
                    .iter()
                    .all(|pair| matches!(pair, Sexp::List(parts) if parts.len() == 2)) =>
        {
            Some(pairs)
        }
        Sexp::Word(_) | Sexp::Quoted(_) | Sexp::List(_) => None,
    })?;
    let mut said = BTreeMap::new();
    for pair in pairs {
        if let Sexp::List(parts) = pair
            && let [Sexp::Word(word), value] = parts.as_slice()
        {
            said.insert(*word, value);
        }
    }
    Some(said)
}

/// An element of a model, as one word: what it is called, so that two of one element are one.
fn element(value: &Sexp<'_>) -> Option<String> {
    match value {
        Sexp::Word(word) => Some((*word).to_string()),
        Sexp::List(parts) => {
            let parts: Option<Vec<String>> = parts.iter().map(element).collect();
            Some(format!("({})", parts?.join(" ")))
        }
        Sexp::Quoted(_) => None,
    }
}

/// The texts of a model's text elements: a text the case names its own, and any other element a fresh text no text
/// of the case is, the same for one element wherever it is read.
struct Namer {
    of: BTreeMap<String, String>,
    taken: BTreeSet<String>,
}

impl Namer {
    fn new(texts: &BTreeMap<String, String>, said: &BTreeMap<&str, &Sexp<'_>>) -> Self {
        let mut of = BTreeMap::new();
        for (word, text) in texts {
            if let Some(element) = said.get(word.as_str()).and_then(|value| element(value)) {
                of.insert(element, text.clone());
            }
        }
        let taken = texts.values().cloned().collect();
        Self { of, taken }
    }

    /// The text of this element.
    fn text(&mut self, element: String) -> String {
        if let Some(text) = self.of.get(&element) {
            return text.clone();
        }
        let mut at = 1_usize;
        let fresh = loop {
            let text = match at {
                1 => FRESH_TEXT.to_string(),
                at => format!("{FRESH_TEXT}-{at}"),
            };
            if !self.taken.contains(&text) {
                break text;
            }
            at = at.saturating_add(1);
        };
        self.taken.insert(fresh.clone());
        self.of.insert(element, fresh.clone());
        fresh
    }
}

/// One value as a model gave it.
fn value_read(
    read: &Read,
    vocabulary: &Vocabulary,
    said: &BTreeMap<&str, &Sexp<'_>>,
    namer: &mut Namer,
) -> Option<Value> {
    let one = |word: &str, (sort, ty): (&str, &Type), namer: &mut Namer| -> Option<Value> {
        let given = said.get(word)?;
        if matches!(ty, Type::Text) {
            return Some(Value::Text(namer.text(element(given)?).as_str().into()));
        }
        vocabulary.read(sort, ty, given)
    };
    match (&read.shape, &read.ty) {
        (Shape::One, ty) => one(read.word.as_str(), (&read.sort, ty), namer),
        (Shape::Map(entries), Type::Map(key_type, value_type)) => {
            let words = vocabulary.maps.get(&read.sort)?;
            let mut held: BTreeMap<Value, Value> = BTreeMap::new();
            for entry in entries {
                if !matches!(said.get(entry.has.as_str()), Some(Sexp::Word("true"))) {
                    continue;
                }
                let key = one(entry.key.as_str(), (&words.key_sort, key_type), namer)?;
                let value = match &entry.value {
                    Some(word) => one(word.as_str(), (&words.value_sort, value_type), namer)?,
                    // The case reads no value of it, so any value does.
                    None => one_value_of(value_type)?,
                };
                held.insert(key, value);
            }
            Some(Value::Map(held.into()))
        }
        (Shape::Map(_), _) => None,
    }
}

/// A rule's facts that mention every record type, for a walk or a search over all of the app's.
fn every_record(step: &AppOnTheStep) -> RuleFacts {
    RuleFacts {
        name: "the app's actions".to_string(),
        kind: RuleKind::Safety,
        mentions: (0..step.facts().record_types.len()).collect(),
        compares: Vec::new(),
        at_least: 0,
    }
}

/// The first row of each record type a walk of the app reaches within `states` states, each action past them untried,
/// as a search leaves it; with the states walked. These are the rows a plan is pinned to, so what it plans is near a row
/// a run holds.
fn starts_of(app: &App, states: u64) -> (BTreeMap<Name, Row>, u64) {
    let step = AppOnTheStep::new(app.clone());
    let instance = instance_for(&step.facts(), &every_record(&step));
    let step = step.leaving_past(&instance, states);
    let records: BTreeSet<Name> = app.actions.iter().map(|action| action.record.clone()).collect();
    let (first, walked) = step.first_rows(&instance, &records, states);
    let rows = first
        .into_iter()
        .map(|(record, reached)| (record, reached.row))
        .collect();
    (rows, walked)
}

/// What a search toward a plan found.
enum Found {
    /// A run that breaks the rule, as its report says it.
    Broken(Box<Report<AppMove>>),
    /// A run that ends in a move of the action.
    Committed(Vec<AppMove>),
}

/// A witness for the target: the staged search toward plans of it. Each stage plans from `starts` ([`plan_toward`]) and
/// searches, from where the runs before it end, on the planned actions and those that lead to them, each planned input
/// at its planned values ([`AppOnTheStep::toward_plan`]), every plan so far included. Where it finds no witness, it goes
/// on from the row nearest the target that the plan's goals place and a walk of the same search meets: that row is its
/// record's start for the next plan, and its run is added to the runs before. It goes on only from a row past where
/// it searched from and never plans from the same starts twice, and it plans only while the solver's work it has spent
/// is under `allowance`, so it ends. A run is kept only where, after the runs it went on from, it replays through the
/// whole app's step: for a rule, leaving it broken. With the solver's units spent; `left` is what is left of the app's
/// states, which it spends. Each search of a rule that finds no run is offered to `furthest` ([`keep_furthest`]).
fn staged(
    app: &App,
    target: Target,
    (mut starts, first): (BTreeMap<Name, Row>, Option<&Report<AppMove>>),
    (tools, allowance): (&Tools, u64),
    (budget, left, furthest): (&Budget, &mut u64, &mut Option<Report<AppMove>>),
) -> (Option<Found>, u64) {
    let mut units = 0_u64;
    let whole = AppOnTheStep::new(app.clone());
    let mut run_before: Vec<AppMove> = Vec::new();
    let mut planned = Plan::default();
    let mut planned_from: Vec<BTreeMap<Name, Row>> = Vec::new();
    loop {
        let room = allowance.saturating_sub(units);
        if planned_from.contains(&starts) || room == 0 || *left == 0 {
            return (None, units);
        }
        let (plan, used) = plan_toward(app, target, &starts, tools, room);
        units = units.saturating_add(used);
        planned_from.push(starts.clone());
        let Some(plan) = plan else {
            return (None, units);
        };
        planned.take_in(&plan);
        let toward = AppOnTheStep::toward_plan(app.clone(), planned.actions.clone(), &planned.inputs)
            .unwrap_or_else(|| AppOnTheStep::new(app.clone()));
        let Some(toward) = toward.after_run(&run_before) else {
            return (None, units);
        };
        let facts = toward.facts();
        let instance = match target {
            Target::Breaks(at) => match facts.rules.get(at) {
                Some(of_rule) => instance_for(&facts, of_rule),
                None => return (None, units),
            },
            Target::Commits(_) => instance_for(&facts, &every_record(&toward)),
        };
        let states = (*left).min(budget.states_per_rule.0);
        let toward = toward.leaving_past(&instance, states);
        match (target, first) {
            (Target::Breaks(at), Some(first)) => {
                let Some(searched) = search_one_rule(&toward, at, budget, *left) else {
                    return (None, units);
                };
                *left = left.saturating_sub(searched.spent());
                if let Ending::Broken(run) = &searched.ending {
                    let mut moves = run_before;
                    moves.extend(run.moves.iter().cloned());
                    let replayed = replayed_run_on(&whole, &instance, at, 0, moves, first);
                    return (replayed.map(|report| Found::Broken(Box::new(report))), units);
                }
                keep_furthest(furthest, searched);
            }
            (Target::Commits(place), _) => {
                let (run, walked) = toward.run_ending_in(&instance, place, states);
                *left = left.saturating_sub(walked);
                if let Some(run) = run {
                    let mut moves = run_before;
                    moves.extend(run);
                    let replays = AppOnTheStep::new(app.clone()).after_run(&moves).is_some();
                    return (replays.then_some(Found::Committed(moves)), units);
                }
            }
            (Target::Breaks(_), None) => return (None, units),
        }
        let (nearest, walked) = toward.row_toward(&instance, (*left).min(budget.states_per_rule.0), |record, row| {
            plan.nearest_goal(record, row)
        });
        *left = left.saturating_sub(walked);
        // A row the search's start already holds is no way on.
        let Some((_, record, reached)) = nearest.filter(|(_, _, reached)| !reached.moves.is_empty()) else {
            return (None, units);
        };
        run_before.extend(reached.moves);
        starts.insert(record, reached.row);
    }
}

/// A run that breaks the rule at `at` of the app, whose first search, `first`, stopped on an action past the budget, or
/// on its budget where its proof was not accepted (S-VERIFY-04): by the app's own search with the actions past the
/// budget untried ([`AppOnTheStep::leaving_past`]), where it leaves one; then by a search on the actions that could lead to a move of the rule's record alone
/// ([`AppOnTheStep::toward_rule`]), so a run deep in the app is not lost among the moves of what no move of the record
/// waits on; then toward the runs the solver plans ([`staged`]), within `allowance`, what the rule's proof left of its Z3
/// budget (B-04). `left` is what is left of the app's states, which they spend. A run that replays through the whole
/// app's step leaving the rule broken, a send the whole app's search finds refused, or a checker defect, is what it
/// found. Where it found none, the search of these that went furthest, which covers part of the rule's bounds as the
/// first does, and the solver's units spent.
pub fn run_breaking(
    app: &App,
    at: usize,
    first: &Report<AppMove>,
    (tools, allowance): (&Tools, u64),
    (budget, left): (&Budget, &mut u64),
) -> Witnessed {
    let whole = AppOnTheStep::new(app.clone());
    let mut furthest = None;
    let states = (*left).min(budget.states_per_rule.0);
    let narrowed = [
        Some(AppOnTheStep::new(app.clone())),
        AppOnTheStep::toward_rule(app.clone(), at),
    ];
    for (whole_app, step) in [true, false].into_iter().zip(narrowed) {
        let Some(step) = step else { continue };
        let facts = step.facts();
        let Some(of_rule) = facts.rules.get(at) else { continue };
        let instance = instance_for(&facts, of_rule);
        let step = step.leaving_past(&instance, states);
        // With nothing left untried, the app's own search is the first again.
        if whole_app && !step.leaves_untried() {
            continue;
        }
        let Some(searched) = search_one_rule(&step, at, budget, *left) else {
            continue;
        };
        *left = left.saturating_sub(searched.spent());
        let found = match &searched.ending {
            Ending::Broken(run) => replayed_run_on(&whole, &instance, at, 0, run.moves.clone(), first),
            // A send refused is one the whole app's search met; a slice leaves out what may answer it otherwise.
            Ending::SendRefused(_) if whole_app => Some(searched.clone()),
            Ending::CheckerDefect(_) => Some(searched.clone()),
            Ending::SendRefused(_)
            | Ending::NeverAnswered(_)
            | Ending::Exhausted
            | Ending::HitDepthBound
            | Ending::RanOutOfBudget(_)
            | Ending::AssignmentsPastBudget { .. } => None,
        };
        if found.is_some() {
            return Witnessed {
                found,
                furthest: None,
                units: 0,
            };
        }
        keep_furthest(&mut furthest, searched);
    }
    let (starts, walked) = starts_of(app, states);
    *left = left.saturating_sub(walked);
    let (found, units) = staged(
        app,
        Target::Breaks(at),
        (starts, Some(first)),
        (tools, allowance),
        (budget, left, &mut furthest),
    );
    match found {
        Some(Found::Broken(report)) => Witnessed {
            found: Some(*report),
            furthest: None,
            units,
        },
        Some(Found::Committed(_)) | None => Witnessed {
            found: None,
            furthest,
            units,
        },
    }
}

/// What the witness pass found of a rule ([`run_breaking`]).
pub struct Witnessed {
    /// The run that breaks it, a send refused or a checker defect.
    pub found: Option<Report<AppMove>>,
    /// Where it found none, its search that went furthest, past more states than any other, found no run.
    pub furthest: Option<Report<AppMove>>,
    /// The solver's units spent.
    pub units: u64,
}

/// Keeps the search that went past more states: a search that found no run covers part of its rule's bounds.
fn keep_furthest(furthest: &mut Option<Report<AppMove>>, searched: Report<AppMove>) {
    if furthest.as_ref().is_none_or(|held| searched.states > held.states) {
        *furthest = Some(searched);
    }
}

/// Of these actions the vacuity search did not show enabled, in order, each that a run the solver plans shows enabled,
/// with that run, each action's plan within one rule's Z3 budget (B-04) and an even share of what is left of the app's
/// states, `left`, which they spend. Every action a run's moves take is enabled, so each run may show more than its own.
/// Each action's search depends on nothing but the app, its share and the same starts, so they all run at once and are
/// read in the order wanted: the answer is the same on any number of cores (S-VERIFY-07).
pub fn shown_enabled(
    app: &App,
    wanted: &[usize],
    (tools, allowance): (&Tools, u64),
    (budget, left): (&Budget, &mut u64),
) -> (BTreeMap<usize, Vec<AppMove>>, u64) {
    let mut shown: BTreeMap<usize, Vec<AppMove>> = BTreeMap::new();
    let mut units = 0_u64;
    if wanted.is_empty() {
        return (shown, units);
    }
    let (starts, walked) = starts_of(app, (*left).min(budget.states_per_rule.0));
    *left = left.saturating_sub(walked);
    let count = u64::try_from(wanted.len()).unwrap_or(u64::MAX);
    let share = (*left).checked_div(count).unwrap_or(0);
    let searched = at_once(wanted, |&place| {
        let mut its = share;
        let (found, used) = staged(
            app,
            Target::Commits(place),
            (starts.clone(), None),
            (tools, allowance),
            (budget, &mut its, &mut None),
        );
        (found, used, share.saturating_sub(its))
    });
    let whole = AppOnTheStep::new(app.clone());
    for (found, used, spent) in searched {
        *left = left.saturating_sub(spent);
        units = units.saturating_add(used);
        if let Some(Found::Committed(run)) = found {
            for taken in whole.actions_in(&run) {
                if wanted.contains(&taken) {
                    shown.entry(taken).or_insert_with(|| run.clone());
                }
            }
        }
    }
    (shown, units)
}

/// How a run that shows an action enabled reads in a verdict's lines: the action, and how many moves the run takes.
pub fn shown_text(app: &App, place: usize, run: &[AppMove]) -> String {
    let named = app
        .actions
        .get(place)
        .map_or_else(String::new, |action| action_label(app, action));
    format!("{named} (a run of {} moves)", run.len())
}

/// Why the action at this place in the app can never commit, as a refusal says it; none where a solver did not show it.
/// The question is the commit question ([`commit_rule`]) of each move of the action alone, unpinned: only where cvc5
/// answers unsat on every case of it does no state let a move through. One it could not answer, that ran out of its
/// budget, or that it could not ask, says nothing, so the action stands. A contradiction in how the questions write a
/// move then refuses the bundle, never reads as a proof.
pub fn never_commits(app: &App, place: usize, tools: &Tools) -> Option<String> {
    let action = app.actions.get(place)?;
    let never = commit_rule(action)?;
    let name = never.name.clone();
    let alone = App {
        actions: vec![action.clone()],
        rules: vec![never],
        ..app.clone()
    };
    let asked = obligations_of(&alone, Asking::OnePerMove)
        .into_iter()
        .find(|one| one.rule == name)?;
    let questions = asked.questions.ok()?;
    if questions.is_empty() {
        return None;
    }
    for question in &questions {
        match ask_cvc5_counted(tools, question, ProofBudget::CALIBRATED.cvc5_per_rule) {
            Ok((Answer::Unsat { .. }, _)) => {}
            Ok((Answer::Sat | Answer::Unknown | Answer::BudgetExhausted, _)) | Err(_) => return None,
        }
    }
    let mut why = format!(
        "no move of {} can ever commit: a solver finds no state where its guard and its step both let one through, so \
         a rule over it would hold of nothing",
        action_label(app, action)
    );
    // A put of a child is a make, which the step refuses where that child is there already (S-COMMIT-04): a guard that
    // needs the child then stops every move, the commonest way to write such an action.
    let made: Vec<&str> = action
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Spawn { record, .. } => Some(record.as_str()),
            Effect::Set { .. } => None,
        })
        .collect();
    if let Some(record) = made.first() {
        why.push_str(&format!(
            "; its put of a {record} makes a new one, which is refused where that {record} is there already, so a \
             guard that needs it stops every move (set changes one that is there)"
        ));
    }
    Some(why)
}

/// Why the first action of the app that can never commit is refused, in the app's order; none where a solver showed
/// none of them.
pub fn first_never_committing(app: &App, tools: &Tools) -> Option<String> {
    (0..app.actions.len()).find_map(|place| never_commits(app, place, tools))
}
