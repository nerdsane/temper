//! The evaluator against a real solver, on a sample of terms (S-VERIFY-05): each term the step over solver terms built
//! on a move, with its variables set to that move's values, under definitions of its functions in the solver's own
//! language. The solver must read it as the evaluator did.
//!
//! What the sample leaves out, it says: a quantifier over every value, the function a `filter`, a `transform` or a `fold`
//! declared for itself, and the library's opaque functions, none of which a solver can compute from what it is told.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

use temper_check::evaluator::{Evaluator, NotRead};
use temper_check::obligation::on_terms::{Definition, TEXT_PREFIX, WORD_PREFIX};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_step::terms::{NameId, Node, TermId, Terms};

/// What each function of the signature means, in the solver's language. A value is one datatype, a list a chain of
/// `cons`, and a set, a map and a record that chain in order, so one value has one form and `=` is what it should be.
const DEFINITIONS: &str = r#"
(set-logic ALL)
(declare-datatypes ((Held 0)) ((
  (of_truth (truth_part Bool))
  (of_number (int_part Int))
  (of_milliseconds (ms_part Int))
  (of_time (time_part Int))
  (of_text (text_part String))
  (of_user (user_part String))
  (nothing)
  (cons (first Held) (rest Held))
  (entry (entry_key Held) (entry_value Held))
  (set_of (set_items Held))
  (map_of (map_items Held))
  (record_of (record_items Held))
  (variant_of (variant_name String) (variant_held Held))
  (id_of_record (id_record String) (id_text String))
  (stop)
)))
(define-fun truth_of ((x Held)) Bool (truth_part x))
(define-fun number_of ((x Held)) Int
  (ite ((_ is of_number) x) (int_part x) (ite ((_ is of_milliseconds) x) (ms_part x) (time_part x))))
(define-fun number_like ((x Held) (n Int)) Held (ite ((_ is of_number) x) (of_number n) (of_milliseconds n)))
(define-fun truncated ((x Int) (y Int)) Int
  (ite (= (>= x 0) (>= y 0)) (div (abs x) (abs y)) (- (div (abs x) (abs y)))))
(define-fun divide ((x Held) (y Held)) Held
  (number_like x (truncated (number_of x) (number_of y))))
(define-fun remainder ((x Held) (y Held)) Held
  (number_like x (- (number_of x) (* (number_of y) (truncated (number_of x) (number_of y))))))
(define-fun-rec comes_before ((x Held) (y Held)) Bool
  (ite ((_ is of_number) x) (< (int_part x) (int_part y))
  (ite ((_ is of_milliseconds) x) (< (ms_part x) (ms_part y))
  (ite ((_ is of_time) x) (< (time_part x) (time_part y))
  (ite ((_ is of_text) x) (str.< (text_part x) (text_part y))
  (ite ((_ is id_of_record) x) (str.< (id_text x) (id_text y))
  (ite ((_ is variant_of) x) (str.< (variant_name x) (variant_name y))
  false)))))))
(define-fun-rec in_order ((items Held) (x Held)) Held
  (ite ((_ is nothing) items) (cons x nothing)
  (ite (= (first items) x) items
  (ite (comes_before x (first items)) (cons x items)
  (cons (first items) (in_order (rest items) x))))))
(define-fun-rec entry_in_order ((items Held) (key Held) (value Held)) Held
  (ite ((_ is nothing) items) (cons (entry key value) nothing)
  (ite (= (entry_key (first items)) key) (cons (entry key value) (rest items))
  (ite (comes_before key (entry_key (first items))) (cons (entry key value) items)
  (cons (first items) (entry_in_order (rest items) key value))))))
(define-fun-rec found_in ((items Held) (x Held)) Bool
  (ite ((_ is nothing) items) false (ite (= (first items) x) true (found_in (rest items) x))))
(define-fun member ((x Held) (over Held)) Bool
  (found_in (ite ((_ is set_of) over) (set_items over) over) x))
(define-fun empty_set () Held (set_of nothing))
(define-fun set_with ((s Held) (x Held)) Held (set_of (in_order (set_items s) x)))
(define-fun-rec chain_length ((items Held)) Int
  (ite ((_ is nothing) items) 0 (+ 1 (chain_length (rest items)))))
(define-fun size ((s Held)) Int (chain_length (set_items s)))
(define-fun-rec all_in ((items Held) (out Held)) Held
  (ite ((_ is nothing) items) out (all_in (rest items) (in_order out (first items)))))
(define-fun union ((x Held) (y Held)) Held (set_of (all_in (set_items y) (set_items x))))
(define-fun-rec those_in ((items Held) (y Held)) Held
  (ite ((_ is nothing) items) nothing
  (ite (found_in y (first items)) (cons (first items) (those_in (rest items) y)) (those_in (rest items) y))))
(define-fun-rec those_not_in ((items Held) (y Held)) Held
  (ite ((_ is nothing) items) nothing
  (ite (found_in y (first items)) (those_not_in (rest items) y) (cons (first items) (those_not_in (rest items) y)))))
(define-fun intersection ((x Held) (y Held)) Held (set_of (those_in (set_items x) (set_items y))))
(define-fun difference ((x Held) (y Held)) Held (set_of (those_not_in (set_items x) (set_items y))))
(define-fun is_subset ((x Held) (y Held)) Bool ((_ is nothing) (those_not_in (set_items x) (set_items y))))
(define-fun empty_list () Held nothing)
(define-fun-rec append ((items Held) (x Held)) Held
  (ite ((_ is nothing) items) (cons x nothing) (cons (first items) (append (rest items) x))))
(define-fun length ((items Held)) Int (chain_length items))
(define-fun head ((items Held)) Held (first items))
(define-fun tail ((items Held)) Held (rest items))
(define-fun-rec concat ((x Held) (y Held)) Held
  (ite ((_ is nothing) x) y (cons (first x) (concat (rest x) y))))
(define-fun-rec at_place ((items Held) (place Int)) Held
  (ite (= place 0) (first items) (at_place (rest items) (- place 1))))
(define-fun at ((items Held) (place Held)) Held (at_place items (int_part place)))
(define-fun empty_map () Held (map_of nothing))
(define-fun put ((m Held) (key Held) (value Held)) Held (map_of (entry_in_order (map_items m) key value)))
(define-fun-rec keys_of ((items Held)) Held
  (ite ((_ is nothing) items) nothing (cons (entry_key (first items)) (keys_of (rest items)))))
(define-fun keys ((m Held)) Held (set_of (keys_of (map_items m))))
(define-fun-rec has_in ((items Held) (key Held)) Bool
  (ite ((_ is nothing) items) false
  (ite (= (entry_key (first items)) key) true (has_in (rest items) key))))
(define-fun has_key ((m Held) (key Held)) Bool (has_in (map_items m) key))
(define-fun-rec get_in ((items Held) (key Held)) Held
  (ite (= (entry_key (first items)) key) (entry_value (first items)) (get_in (rest items) key)))
(define-fun get ((m Held) (key Held)) Held (get_in (map_items m) key))
(define-fun empty_record () Held (record_of nothing))
(define-fun with ((r Held) (name String) (value Held)) Held
  (record_of (entry_in_order (record_items r) (of_text name) value)))
(define-fun field ((r Held) (name String)) Held (get_in (record_items r) (of_text name)))
(define-fun variant ((name String)) Held (variant_of name nothing))
(define-fun variant_holding ((name String) (payload Held)) Held (variant_of name payload))
(define-fun is_variant ((x Held) (name String)) Bool (= (variant_name x) name))
(define-fun payload ((x Held) (name String)) Held (variant_held x))
(define-fun id_of ((record String) (id Held)) Held (id_of_record record (id_text id)))
(define-fun id_named ((record String) (id Held)) Held (id_of_record record (text_part id)))
(define-fun child_id ((parent Held) (part Held)) Held
  (id_of_record (id_record parent)
    (str.++ (str.from_int (str.len (id_text parent))) ":" (id_text parent) (text_part part))))
"#;

/// The functions a solver is told nothing of, so a term that holds one is no sample.
fn is_opaque(function: &str) -> bool {
    matches!(function, "format" | "cron_next" | "digest" | "calendar" | "person_of")
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn number_text(value: i128) -> String {
    if value < 0 {
        format!("(- {})", value.unsigned_abs())
    } else {
        value.to_string()
    }
}

fn small(number: &Int) -> Option<i128> {
    temper_check::obligation::on_terms::small_number(number)
}

fn text_of_id(id: &OpaqueId) -> String {
    quoted(id.as_str())
}

/// A value in the solver's language, if it has one there.
pub fn value_text(value: &Value) -> Option<String> {
    Some(match value {
        Value::Bool(holds) => format!("(of_truth {holds})"),
        Value::Int(number) => format!("(of_number {})", number_text(small(number)?)),
        Value::Milliseconds(number) => format!("(of_milliseconds {})", number_text(small(number)?)),
        Value::Time(Time(moment)) => format!("(of_time {})", number_text(small(moment)?)),
        Value::Text(text) => format!("(of_text {})", quoted(text)),
        Value::User(id) => format!("(of_user {})", text_of_id(id)),
        Value::List(items) => chain(items.iter().map(value_text))?,
        Value::Set(items) => {
            let mut items: Vec<&Value> = items.iter().collect();
            items.sort_by_key(|item| solver_order(item));
            format!("(set_of {})", chain(items.into_iter().map(value_text))?)
        }
        Value::Map(entries) => {
            let mut entries: Vec<(&Value, &Value)> = entries.iter().collect();
            entries.sort_by_key(|(key, _)| solver_order(key));
            let entries = entries.into_iter().map(|(key, held)| entry_text(value_text(key), held));
            format!("(map_of {})", chain(entries)?)
        }
        Value::Record(fields) => {
            let mut fields: Vec<(&Name, &Value)> = fields.iter().collect();
            fields.sort_by_key(|(name, _)| name.as_str());
            let entries = fields
                .into_iter()
                .map(|(name, held)| entry_text(Some(format!("(of_text {})", quoted(name.as_str()))), held));
            format!("(record_of {})", chain(entries)?)
        }
        Value::Sum { variant, payload } => {
            let held = match payload {
                Some(payload) => value_text(payload)?,
                None => "nothing".to_owned(),
            };
            format!("(variant_of {} {held})", quoted(variant.as_str()))
        }
        Value::Id { record, id } => format!("(id_of_record {} {})", quoted(record.as_str()), text_of_id(id)),
        Value::Blob(_) | Value::ForeignId { .. } | Value::Principal(_) => return None,
    })
}

fn entry_text(key: Option<String>, held: &Value) -> Option<String> {
    Some(format!("(entry {} {})", key?, value_text(held)?))
}

/// Where the solver's `comes_before` puts a key among others of its kind, as the IR's own sorted maps need not: their
/// order is their keys' canonical bytes, and the solver's is by number and by text.
fn solver_order(value: &Value) -> (Option<i128>, String) {
    match value {
        Value::Int(number) | Value::Milliseconds(number) => (small(number), String::new()),
        Value::Time(Time(moment)) => (small(moment), String::new()),
        Value::Text(text) => (None, text.to_string()),
        Value::Id { id, .. } => (None, id.as_str().to_owned()),
        Value::Sum { variant, .. } => (None, variant.as_str().to_owned()),
        _ => (None, String::new()),
    }
}

fn chain(items: impl Iterator<Item = Option<String>>) -> Option<String> {
    let items: Vec<Option<String>> = items.collect();
    let mut made = "nothing".to_owned();
    for item in items.into_iter().rev() {
        made = format!("(cons {} {made})", item?);
    }
    Some(made)
}

/// A term in the solver's language, if the sample can hold it.
pub fn term_text(terms: &Terms, definitions: &BTreeMap<NameId, Definition>, term: TermId) -> Option<String> {
    let mut known = BTreeMap::new();
    written(terms, definitions, term, &mut known)
}

fn written(
    terms: &Terms,
    definitions: &BTreeMap<NameId, Definition>,
    term: TermId,
    known: &mut BTreeMap<TermId, String>,
) -> Option<String> {
    if let Some(text) = known.get(&term) {
        return Some(text.clone());
    }
    let text = match terms.node(term).ok()? {
        Node::Bool(holds) => holds.to_string(),
        Node::Int(value) => number_text(*value),
        Node::Var { name, .. } => format!("|{}|", terms.name_text(*name)?),
        Node::Op { op, args } => {
            let mut parts = vec![op.word().to_owned()];
            for arg in args {
                parts.push(written(terms, definitions, *arg, known)?);
            }
            format!("({})", parts.join(" "))
        }
        Node::Call { symbol, args } => {
            let function = terms.name_text(*symbol)?;
            if definitions.contains_key(symbol) || is_opaque(function) {
                return None;
            }
            if let Some(text) = function.strip_prefix(TEXT_PREFIX) {
                format!("(of_text {})", quoted(text))
            } else if let Some(word) = function.strip_prefix(WORD_PREFIX) {
                quoted(word)
            } else if args.is_empty() {
                function.to_owned()
            } else {
                let mut parts = vec![function.to_owned()];
                for arg in args {
                    parts.push(written(terms, definitions, *arg, known)?);
                }
                format!("({})", parts.join(" "))
            }
        }
        Node::Quantified { .. } | Node::Is { .. } | Node::Purified { .. } | Node::Witness { .. } => return None,
    };
    known.insert(term, text.clone());
    Some(text)
}

/// One question: under these definitions of the variables, is this term this value? Z3's model evaluator reads it, which
/// computes what its recursive definitions say where its search would only unfold them.
pub struct Question {
    pub what: String,
    pub text: String,
}

/// The question of one term of one move, if the sample can hold it.
pub fn question_of(
    what: String,
    terms: &Terms,
    definitions: &BTreeMap<NameId, Definition>,
    assigned: &BTreeMap<TermId, Value>,
    reader: &mut Evaluator<'_>,
    term: TermId,
) -> Option<Question> {
    let expected = match reader.read(term) {
        Ok(value) => value,
        Err(NotRead::Stopped | NotRead::NoAnswer) => return None,
    };
    let body = term_text(terms, definitions, term)?;
    let sort_is_truth = matches!(terms.sort_of(term), Ok(sort) if sort == temper_step::terms::BOOL);
    let is_number = matches!(terms.sort_of(term), Ok(sort) if sort == temper_step::terms::INT);
    let expected = match (&expected, sort_is_truth, is_number) {
        (Value::Bool(holds), true, _) => holds.to_string(),
        (Value::Int(number), _, true) => number_text(small(number)?),
        _ => value_text(&expected)?,
    };
    let mut text = String::from("(push 1)\n");
    for var in terms.free_vars(term).ok()? {
        let name = term_text(terms, definitions, *var)?;
        let value = assigned.get(var)?;
        let is_truth = matches!(terms.sort_of(*var), Ok(sort) if sort == temper_step::terms::BOOL);
        let (sort, value) = match value {
            Value::Bool(holds) if is_truth => ("Bool", holds.to_string()),
            // A value the solver's language can't hold leaves the term out of the sample.
            other => ("Held", value_text(other)?),
        };
        text.push_str(&format!("(define-fun {name} () {sort} {value})\n"));
    }
    text.push_str(&format!("(check-sat)\n(eval (= {body} {expected}))\n(pop 1)\n"));
    Some(Question { what, text })
}

/// What Z3 said of each question, in order. Exit 2 is the caller's when this can't run.
pub fn ask(solver: &str, questions: &[Question]) -> Result<Vec<String>, String> {
    let mut input = DEFINITIONS.to_owned();
    for question in questions {
        input.push_str(&question.text);
    }
    let mut child = Command::new(solver)
        .args(["-in", "-smt2"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{solver}: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("z3 took no input")?;
    let writing = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output().map_err(|e| format!("{solver}: {e}"))?;
    writing
        .join()
        .map_err(|_| "writing to z3 failed")?
        .map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    // Each question answers `sat`, for the empty model it evaluates in, and then what it comes to.
    Ok(said.lines().filter(|line| *line != "sat").map(str::to_owned).collect())
}
