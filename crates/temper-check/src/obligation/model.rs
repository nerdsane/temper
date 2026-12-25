//! A rule's question asked for a model of a move, with what each word it declares means (`model_question`). The side
//! that writes a question names every word in it, so it says what each stands for as it names it: a model then reads
//! back as values, and a value is written into a question, with no reading of the question's text. A model only
//! proposes (S-VERIFY-03): nothing a verdict rests on reads one.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::values::{Int, Name, Time, Type, Value};

use crate::checker::text::Sexp;

/// The sort of texts, as a question declares it.
pub const TEXT_SORT: &str = "s_text";

/// A rule's question for a model of a move of one action: each case, and what its words mean.
#[derive(Clone, Debug, Default)]
pub struct ModelQuestion {
    pub cases: Vec<String>,
    pub vocabulary: Vocabulary,
}

/// One value a question reads: an input of the move, or a field of the row it moves, by its name and type, with the
/// term that says it and the sort that term is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub name: Name,
    pub ty: Type,
    pub term: String,
    pub sort: String,
}

/// How a question reads a map of one sort: whether it holds a key, what it holds there where it reads that, and the
/// sorts of its keys and values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapWords {
    pub has: String,
    pub get: Option<String>,
    pub key_sort: String,
    pub value_sort: String,
}

/// What the words a question asked for a model declares mean.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vocabulary {
    /// Each input a caller gives the move that a case reads.
    pub inputs: Vec<Said>,
    /// Each field of the row the move is from that a case reads.
    pub fields: Vec<Said>,
    /// Each text constant a case declares, with the text it stands for.
    pub texts: BTreeMap<String, String>,
    /// Whether a case declares the sort of texts.
    pub text_sort: bool,
    /// Each sum's sort a case declares, with the constructor word of each of its variants.
    pub constructors: BTreeMap<String, BTreeMap<Name, String>>,
    /// Each map's sort a case declares, with the words it is read by.
    pub maps: BTreeMap<String, MapWords>,
}

impl Vocabulary {
    /// A value as a question writes it in this sort: a truth, a number, a count, a time, a variant with no payload by
    /// its constructor, or a text by the constant that stands for it. None for any other, which a question can't be
    /// told here.
    pub fn written(&self, sort: &str, value: &Value) -> Option<String> {
        match value {
            Value::Bool(truth) => Some(truth.to_string()),
            Value::Int(int) | Value::Milliseconds(int) | Value::Time(Time(int)) => Some(number_text(int)),
            Value::Sum { variant, payload: None } => self.constructors.get(sort)?.get(variant).cloned(),
            Value::Text(text) => self
                .texts
                .iter()
                .find(|(_, held)| held.as_str() == text.as_str())
                .map(|(word, _)| word.clone()),
            Value::Sum { payload: Some(_), .. }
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

    /// A value of this type, in this sort, as a model gave it: a truth, a number, a count, a time or a variant with no
    /// payload, by its constructor. None for any other: a text or a map is an element the caller names.
    pub fn read(&self, sort: &str, ty: &Type, given: &Sexp<'_>) -> Option<Value> {
        match ty {
            Type::Bool => match given {
                Sexp::Word("true") => Some(Value::Bool(true)),
                Sexp::Word("false") => Some(Value::Bool(false)),
                Sexp::Word(_) | Sexp::Quoted(_) | Sexp::List(_) => None,
            },
            Type::Int => number_of(given).map(Value::Int),
            Type::Milliseconds => number_of(given).map(Value::Milliseconds),
            Type::Time => number_of(given).map(|int| Value::Time(Time(int))),
            Type::Sum(variants) => {
                let Sexp::Word(word) = given else {
                    return None;
                };
                let (variant, _) = self
                    .constructors
                    .get(sort)?
                    .iter()
                    .find(|(_, constructor)| constructor.as_str() == *word)?;
                match variants.get(variant) {
                    Some(None) => Some(Value::Sum {
                        variant: variant.clone(),
                        payload: None,
                    }),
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
}

/// Whether a model's value of this type reads back as one ([`Vocabulary::read`]): a truth, a number, a count, a time
/// or a sum none of whose variants carries a payload.
pub fn reads_back(ty: &Type) -> bool {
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

/// A number as a question writes it: its digits, or below zero `(- digits)`.
fn number_text(int: &Int) -> String {
    let digits = int.to_decimal();
    match digits.strip_prefix('-') {
        Some(positive) => alloc::format!("(- {positive})"),
        None => digits,
    }
}

/// A number as a model writes it: its digits, or `(- digits)`.
fn number_of(given: &Sexp<'_>) -> Option<Int> {
    match given {
        Sexp::Word(digits) => Int::from_decimal(digits).ok(),
        Sexp::List(parts) => {
            let [Sexp::Word("-"), Sexp::Word(digits)] = parts.as_slice() else {
                return None;
            };
            Int::from_decimal(&alloc::format!("-{digits}")).ok()
        }
        Sexp::Quoted(_) => None,
    }
}
