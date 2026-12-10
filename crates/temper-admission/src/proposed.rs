//! Inputs the solver proposes for an action past a rule's search budget (S-VERIFY-04). The rule's question, asked of
//! that action alone, is whether a move of it can break the rule; each model the solver finds names the action's
//! inputs, and a second search tries each. A model only proposes (S-VERIFY-03): it can name a state no run reaches,
//! and only a run the second search replays through the step counts.

use std::collections::BTreeMap;

use temper_check::checker::text::{Sexp, read_sexps};
use temper_check::obligation::{Asking, obligations_of};
use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::limits::{PROPOSED_INPUTS_PER_ACTION, Z3_WORK};
use temper_ir::schema::InputSource;
use temper_ir::values::{Int, Name, Time, Type, Value};

use crate::solvers::{Tools, z3_model_counted};

/// What the solver proposed for an action: each proposal's value of each input it names, and the units it spent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proposed {
    pub inputs: Vec<BTreeMap<Name, Value>>,
    pub units: u64,
}

/// Up to [`PROPOSED_INPUTS_PER_ACTION`] proposals for the inputs of the action at `place`, from models of the rule's
/// question asked of that action alone, each new one barred from repeating those before. Where runs reach rows of the
/// action's record (`rows`), each question pins the moved row's fields to one of them in turn, since the question's
/// row before the move is any at all and a model of it can stand on a row no run holds. None where the question has no
/// model, the solver gives no answer, or a value does not read back as its input's type.
pub fn proposed_for(app: &App, rule: &Name, place: usize, rows: &[BTreeMap<Name, Value>], tools: &Tools) -> Proposed {
    let mut proposed = Proposed::default();
    let Some(action) = app.actions.get(place) else {
        return proposed;
    };
    let alone = App {
        actions: vec![action.clone()],
        ..app.clone()
    };
    let question = obligations_of(&alone, Asking::OnePerRule)
        .into_iter()
        .find(|obligation| obligation.rule == *rule)
        .and_then(|obligation| obligation.questions.ok())
        .and_then(|questions| questions.into_iter().next());
    let Some(question) = question else {
        return proposed;
    };
    let asked: Vec<(String, &Name, &Type)> = caller_inputs(action)
        .filter(|(name, _, ty)| readable(ty) && names_word(&question, name))
        .collect();
    if asked.is_empty() {
        return proposed;
    }
    let constants: Vec<String> = asked.iter().map(|(name, _, _)| name.clone()).collect();
    let pins: Vec<String> = rows
        .iter()
        .filter_map(|row| row_pinned(&question, &action.record, row))
        .collect();
    let mut barred = String::new();
    for round in 0..PROPOSED_INPUTS_PER_ACTION.value().0 {
        let pin = usize::try_from(round)
            .ok()
            .and_then(|round| pins.get(round.checked_rem(pins.len())?))
            .map_or("", String::as_str);
        let text = format!("{question}{pin}{barred}");
        let Ok((model, used)) = z3_model_counted(tools, &text, &constants, Z3_WORK.value()) else {
            break;
        };
        proposed.units = proposed.units.saturating_add(used.0);
        // A pinned row with no model leaves the next row to try; with none pinned, no model is the last answer.
        let Some(model) = model else {
            if pins.is_empty() {
                break;
            }
            continue;
        };
        let Some(read) = read_model(&model, &asked) else {
            break;
        };
        let equal: Vec<String> = read
            .iter()
            .map(|one| format!("(= {} {})", one.constant, one.written))
            .collect();
        barred.push_str(&format!("(assert (not (and {})))\n", equal.join(" ")));
        let inputs: BTreeMap<Name, Value> = read.into_iter().map(|one| (one.key, one.value)).collect();
        if proposed.inputs.contains(&inputs) {
            if pins.is_empty() {
                break;
            }
            continue;
        }
        proposed.inputs.push(inputs);
    }
    proposed
}

/// The assertions that pin the question's moved row (`k_moved`) to a row a run reached: each field the question reads
/// whose value it writes as this reads it back, a number, a truth or a variant with no payload. None where the
/// question names no moved row or pins none of its fields.
fn row_pinned(question: &str, record: &Name, row: &BTreeMap<Name, Value>) -> Option<String> {
    const MOVED: &str = "k_moved";
    if !names_word(question, MOVED) {
        return None;
    }
    let of_record = word_with("f_", record.as_str());
    let mut pinned = String::new();
    for (field, value) in row {
        let function = word_with(&of_record, field.as_str());
        if !names_word(question, &function) {
            continue;
        }
        let Some(written) = written_as(question, &function, value) else {
            continue;
        };
        pinned.push_str(&format!("(assert (= ({function} {MOVED}) {written}))\n"));
    }
    (!pinned.is_empty()).then_some(pinned)
}

/// A value as the question writes it, for a field read by `function`: a sum's variant by the constructor of the sort
/// the question declares the function's value in (`s_u<hash>`, constructors `c_<hash>_<variant>`).
fn written_as(question: &str, function: &str, value: &Value) -> Option<String> {
    let number = |int: &Int| {
        let digits = int.to_decimal();
        match digits.strip_prefix('-') {
            Some(positive) => format!("(- {positive})"),
            None => digits,
        }
    };
    match value {
        Value::Bool(truth) => Some(truth.to_string()),
        Value::Int(int) | Value::Milliseconds(int) | Value::Time(Time(int)) => Some(number(int)),
        Value::Sum { variant, payload: None } => {
            let declared = question.split(&format!("(declare-fun {function} (")).nth(1)?;
            let (_, after) = declared.split_once(')')?;
            let sort = after
                .split(|c: char| c == ')' || c.is_ascii_whitespace())
                .find(|word| !word.is_empty())?;
            let hash = sort.strip_prefix("s_u")?;
            Some(format!("c_{hash}_{}", variant.as_str()))
        }
        Value::Sum { payload: Some(_), .. }
        | Value::Text(_)
        | Value::Blob(_)
        | Value::Bytes(_)
        | Value::User(_)
        | Value::Principal(_)
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Record(_) => None,
    }
}

/// Proposals for the inputs of the action at `place` that its guard takes, on these reached rows as [`proposed_for`]
/// pins them: the question of a step rule that no move of it keeps, which is satisfiable just where its guard is. How a
/// solver shows an action past the budget enabled, before a run replays it (S-VERIFY-10).
pub fn guard_proposals(app: &App, place: usize, rows: &[BTreeMap<Name, Value>], tools: &Tools) -> Proposed {
    let (Some(action), Ok(name)) = (app.actions.get(place), Name::parse("guard_holds")) else {
        return Proposed::default();
    };
    let never = Rule {
        name: name.clone(),
        sentence: Sentence("No move of this action is taken.".into()),
        form: RuleForm::Step {
            record: action.record.clone(),
            holds: Expr::Literal(Value::Bool(false)),
        },
        helper_facts: Vec::new(),
        proof_steps: Vec::new(),
        leads_to_outline: Vec::new(),
    };
    let alone = App {
        actions: vec![action.clone()],
        rules: vec![never],
        ..app.clone()
    };
    proposed_for(&alone, &name, 0, rows, tools)
}

/// A value a model proposed, as a line prints it: a number, a truth, a time or a variant.
pub fn value_text(value: &Value) -> String {
    match value {
        Value::Bool(truth) => truth.to_string(),
        Value::Int(int) | Value::Milliseconds(int) | Value::Time(Time(int)) => int.to_decimal(),
        Value::Sum { variant, .. } => variant.as_str().to_string(),
        Value::Text(_)
        | Value::Blob(_)
        | Value::Bytes(_)
        | Value::User(_)
        | Value::Principal(_)
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Record(_) => "?".to_string(),
    }
}

/// Each input a caller gives the action, with the constant its question names it by (`OnSortedTerms::input`: the
/// action is the only one of its question's app, so it shares its name with none).
fn caller_inputs(action: &Action) -> impl Iterator<Item = (String, &Name, &Type)> {
    let named = word_with("i_", action.name.as_str());
    action
        .input
        .keys
        .iter()
        .filter(|key| matches!(key.source, InputSource::Caller))
        .map(move |key| (word_with(&named, key.name.as_str()), &key.name, &key.ty))
}

/// A word and a part, as the question's terms join them: the part's length in bytes, then the part.
fn word_with(word: &str, part: &str) -> String {
    format!("{word}{}{part}", part.len())
}

/// Whether the question names this word, as its declarations are found (`Declarations::for_facts`).
fn names_word(question: &str, word: &str) -> bool {
    question
        .split(|c: char| c == '(' || c == ')' || c.is_ascii_whitespace())
        .any(|found| found == word)
}

/// The types whose values a model writes as this reads them back: a number, a truth, or a variant with no payload.
fn readable(ty: &Type) -> bool {
    match ty {
        Type::Bool | Type::Int | Type::Milliseconds | Type::Time => true,
        Type::Sum(variants) => !variants.is_empty() && variants.values().all(Option::is_none),
        Type::Text
        | Type::Blob
        | Type::Bytes
        | Type::User
        | Type::Principal
        | Type::Id(_)
        | Type::ForeignId(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::Record(_) => false,
    }
}

/// One input's value in a model: the constant its question names it by, the text the model wrote, its key and value.
struct ReadBack {
    constant: String,
    written: String,
    key: Name,
    value: Value,
}

/// Each asked constant's value in a model, or `None` unless every one reads back as its input's type.
fn read_model(model: &str, asked: &[(String, &Name, &Type)]) -> Option<Vec<ReadBack>> {
    let read = read_sexps(model).ok()?;
    let [Sexp::List(pairs)] = read.as_slice() else {
        return None;
    };
    let mut found = Vec::new();
    for (name, key, ty) in asked {
        let value = pairs.iter().find_map(|pair| {
            if let Sexp::List(parts) = pair
                && let [Sexp::Word(word), value] = parts.as_slice()
                && *word == name.as_str()
            {
                Some(value)
            } else {
                None
            }
        })?;
        let (written, value) = value_of(value, ty)?;
        found.push(ReadBack {
            constant: name.clone(),
            written,
            key: (*key).clone(),
            value,
        });
    }
    Some(found)
}

/// A model's value as this type's, with the text it was written as.
fn value_of(written: &Sexp<'_>, ty: &Type) -> Option<(String, Value)> {
    let number = |written: &Sexp<'_>| -> Option<(String, Int)> {
        match written {
            Sexp::Word(digits) => Some(((*digits).to_string(), Int::from_decimal(digits).ok()?)),
            Sexp::List(parts) => {
                let [Sexp::Word("-"), Sexp::Word(digits)] = parts.as_slice() else {
                    return None;
                };
                let negative = format!("-{digits}");
                Some((format!("(- {digits})"), Int::from_decimal(&negative).ok()?))
            }
            Sexp::Quoted(_) => None,
        }
    };
    match ty {
        Type::Bool => match written {
            Sexp::Word("true") => Some(("true".to_string(), Value::Bool(true))),
            Sexp::Word("false") => Some(("false".to_string(), Value::Bool(false))),
            Sexp::Word(_) | Sexp::Quoted(_) | Sexp::List(_) => None,
        },
        Type::Int => number(written).map(|(text, int)| (text, Value::Int(int))),
        Type::Milliseconds => number(written).map(|(text, int)| (text, Value::Milliseconds(int))),
        Type::Time => number(written).map(|(text, int)| (text, Value::Time(Time(int)))),
        Type::Sum(variants) => {
            let Sexp::Word(constructor) = written else {
                return None;
            };
            // `c_<hash>_<variant>` (`OnSortedTerms::sort_of`): the hash is hex, so the first underscore ends it.
            let (_, variant) = constructor.strip_prefix("c_")?.split_once('_')?;
            let variant = Name::parse(variant).ok()?;
            match variants.get(&variant) {
                Some(None) => Some(((*constructor).to_string(), Value::Sum { variant, payload: None })),
                Some(Some(_)) | None => None,
            }
        }
        Type::Text
        | Type::Blob
        | Type::Bytes
        | Type::User
        | Type::Principal
        | Type::Id(_)
        | Type::ForeignId(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::Record(_) => None,
    }
}
