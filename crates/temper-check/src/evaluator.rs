//! The one small evaluator (S-VERIFY-05): what a term of the step over solver terms comes to on a move's concrete
//! values, which the invariant compares with what the step over values did, and the gate with a real solver.
//!
//! It shares nothing with the step over values but the value types and the library's opaque functions, so a value-trait
//! operation that means something else over values is seen to. A term reads the way a run over values does: in order, an
//! `ite` only down the branch it takes, and a stop wherever the value side would have stopped, which refuses the move.
//! Its integers are `i128`, as a term's are, and a number past that is no answer, which never counts as agreeing.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::hash::sha256;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Count, DepthLeft, MOVE_WORK, RECURSION};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_step::calendar::part_of;
use temper_step::terms::{NameId, Node, Op, Quantifier, TermId, Terms};

use crate::obligation::{CALENDAR_PARTS, Definition, SIGNATURE, TEXT_PREFIX, WORD_PREFIX, Way, small_number};

/// Why a term has no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotRead {
    /// Over values this would have stopped the move, so the move is refused.
    Stopped,
    /// It is past what this evaluator can read, which says nothing about the move.
    NoAnswer,
}

fn number(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn truth(holds: bool) -> Value {
    Value::Bool(holds)
}

fn small(of: &Int) -> Result<i128, NotRead> {
    small_number(of).ok_or(NotRead::NoAnswer)
}

fn count_of(items: usize) -> Result<Value, NotRead> {
    i128::try_from(items).map(number).map_err(|_| NotRead::NoAnswer)
}

/// A count of milliseconds is never below zero, and a number that would be one stops.
fn milliseconds(count: i128) -> Result<Value, NotRead> {
    if count < 0 {
        return Err(NotRead::Stopped);
    }
    Ok(Value::Milliseconds(Int::from_i128(count)))
}

fn word_of(held: &str) -> Result<Name, NotRead> {
    Name::parse(held).map_err(|_| NotRead::NoAnswer)
}

fn items_of(over: &Value) -> Result<Vec<Value>, NotRead> {
    match over {
        Value::List(items) => Ok(items.clone()),
        Value::Set(items) => Ok(items.iter().cloned().collect()),
        Value::Bool(_)
        | Value::Int(_)
        | Value::Text(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::Record(_)
        | Value::Map(_)
        | Value::Sum { .. }
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => Err(NotRead::Stopped),
    }
}

fn in_the_form_of(over: &Value, items: Vec<Value>) -> Value {
    if matches!(over, Value::Set(_)) {
        Value::Set(items.into_iter().collect())
    } else {
        Value::List(items)
    }
}

fn as_number(value: &Value) -> Result<i128, NotRead> {
    match value {
        Value::Int(of) | Value::Milliseconds(of) | Value::Time(Time(of)) => small(of),
        Value::Bool(_)
        | Value::Text(_)
        | Value::Blob(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Sum { .. }
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => Err(NotRead::Stopped),
    }
}

/// What a value of the library's format reads as.
fn in_a_format(value: &Value) -> String {
    match value {
        Value::Text(text) => text.clone(),
        Value::Bool(holds) => holds.to_string(),
        Value::Int(of) | Value::Milliseconds(of) | Value::Time(Time(of)) => {
            small_number(of).map_or_else(|| format!("{of:?}"), |small| small.to_string())
        }
        Value::Sum { variant, payload: None } => variant.as_str().to_string(),
        Value::Id { id, .. } | Value::ForeignId { id, .. } | Value::User(id) => id.as_str().to_string(),
        Value::Blob(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Sum { .. }
        | Value::Principal(_) => format!("{value:?}"),
    }
}

fn formatted(template: &str, values: &[Value]) -> Result<Value, NotRead> {
    let mut parts = template.split("{}");
    let mut made = String::from(parts.next().unwrap_or_default());
    let mut values = values.iter();
    for part in parts {
        made.push_str(&in_a_format(values.next().ok_or(NotRead::Stopped)?));
        made.push_str(part);
    }
    if values.next().is_some() {
        return Err(NotRead::Stopped);
    }
    Ok(Value::Text(made))
}

fn the_person(principal: &Principal) -> Result<Value, NotRead> {
    let person = match principal.kind() {
        CallerKind::Person => Some(principal.id()),
        CallerKind::AgentForPerson | CallerKind::App | CallerKind::Platform | CallerKind::Anonymous => {
            principal.acting_for()
        }
    };
    person.cloned().map(Value::User).ok_or(NotRead::Stopped)
}

fn calendar_part(part: &str, moment: &Int) -> Result<Value, NotRead> {
    let (_, part) = CALENDAR_PARTS
        .iter()
        .find(|(word, _)| *word == part)
        .ok_or(NotRead::NoAnswer)?;
    let found = part_of(*part, moment).map_err(|_| NotRead::Stopped)?;
    Ok(number(i128::from(found)))
}

/// What the function named means on its arguments' values. One of the signature's on values it has no meaning for
/// stops, as a value of the wrong type does over values.
fn meaning(function: &str, args: &[Value]) -> Result<Value, NotRead> {
    match (function, args) {
        ("of_truth" | "truth_of", [held @ Value::Bool(_)]) | ("of_number", [held @ Value::Int(_)]) => Ok(held.clone()),
        ("number_of", [held]) => as_number(held).map(number),
        ("of_milliseconds", [count]) => milliseconds(as_number(count)?),
        ("of_time", [moment]) => Ok(Value::Time(Time(Int::from_i128(as_number(moment)?)))),
        ("number_like", [Value::Int(_), made]) => Ok(made.clone()),
        ("number_like", [Value::Milliseconds(_), made]) => milliseconds(as_number(made)?),
        ("divide" | "remainder", [Value::Int(one), Value::Int(two)]) => {
            divided(function, small(one)?, small(two)?).map(number)
        }
        ("divide" | "remainder", [Value::Milliseconds(one), Value::Milliseconds(two)]) => {
            milliseconds(divided(function, small(one)?, small(two)?)?)
        }
        ("member", [item, Value::Set(items)]) => Ok(truth(items.contains(item))),
        ("member", [item, Value::List(items)]) => Ok(truth(items.contains(item))),
        ("empty_set", []) => Ok(Value::Set(BTreeSet::new())),
        ("set_with", [Value::Set(items), item]) => {
            let mut more = items.clone();
            more.insert(item.clone());
            Ok(Value::Set(more))
        }
        ("size", [Value::Set(items)]) => count_of(items.len()),
        ("union", [Value::Set(one), Value::Set(two)]) => Ok(Value::Set(one.union(two).cloned().collect())),
        ("intersection", [Value::Set(one), Value::Set(two)]) => {
            Ok(Value::Set(one.intersection(two).cloned().collect()))
        }
        ("difference", [Value::Set(one), Value::Set(two)]) => Ok(Value::Set(one.difference(two).cloned().collect())),
        ("is_subset", [Value::Set(one), Value::Set(two)]) => Ok(truth(one.is_subset(two))),
        ("empty_list", []) => Ok(Value::List(Vec::new())),
        ("append", [Value::List(items), item]) => {
            let mut more = items.clone();
            more.push(item.clone());
            Ok(Value::List(more))
        }
        ("length", [Value::List(items)]) => count_of(items.len()),
        ("head", [Value::List(items)]) => items.first().cloned().ok_or(NotRead::Stopped),
        ("tail", [Value::List(items)]) => {
            let (_, rest) = items.split_first().ok_or(NotRead::Stopped)?;
            Ok(Value::List(rest.to_vec()))
        }
        ("concat", [Value::List(one), Value::List(two)]) => {
            let mut both = one.clone();
            both.extend(two.iter().cloned());
            Ok(Value::List(both))
        }
        ("at", [Value::List(items), Value::Int(place)]) => {
            let place = usize::try_from(small(place)?).map_err(|_| NotRead::Stopped)?;
            items.get(place).cloned().ok_or(NotRead::Stopped)
        }
        ("empty_map", []) => Ok(Value::Map(BTreeMap::new())),
        ("put", [Value::Map(entries), key, value]) => {
            let mut more = entries.clone();
            more.insert(key.clone(), value.clone());
            Ok(Value::Map(more))
        }
        ("keys", [Value::Map(entries)]) => Ok(Value::Set(entries.keys().cloned().collect())),
        ("has_key", [Value::Map(entries), key]) => Ok(truth(entries.contains_key(key))),
        ("get", [Value::Map(entries), key]) => entries.get(key).cloned().ok_or(NotRead::Stopped),
        ("empty_record", []) => Ok(Value::Record(BTreeMap::new())),
        ("with", [Value::Record(fields), Value::Text(field), value]) => {
            let mut changed = fields.clone();
            changed.insert(word_of(field)?, value.clone());
            Ok(Value::Record(changed))
        }
        ("field", [Value::Record(fields), Value::Text(field)]) => {
            fields.get(&word_of(field)?).cloned().ok_or(NotRead::Stopped)
        }
        ("variant", [Value::Text(name)]) => Ok(Value::Sum {
            variant: word_of(name)?,
            payload: None,
        }),
        ("variant_holding", [Value::Text(name), payload]) => Ok(Value::Sum {
            variant: word_of(name)?,
            payload: Some(payload.clone().into()),
        }),
        ("is_variant", [Value::Sum { variant, .. }, Value::Text(name)]) => Ok(truth(variant.as_str() == name)),
        ("payload", [Value::Sum { variant, payload }, Value::Text(name)]) if variant.as_str() == name => {
            match payload {
                Some(payload) => Ok(payload.as_ref().clone()),
                None => Err(NotRead::Stopped),
            }
        }
        ("child_id", [Value::Id { record, id }, part]) => {
            let part = in_a_format(part);
            Ok(Value::Id {
                record: record.clone(),
                id: OpaqueId::new(format!("{}:{}{part}", id.as_str().len(), id.as_str())),
            })
        }
        ("id_of", [Value::Text(record), Value::Id { id, .. }]) => Ok(Value::Id {
            record: word_of(record)?,
            id: id.clone(),
        }),
        ("id_named", [Value::Text(record), Value::Text(id)]) => Ok(Value::Id {
            record: word_of(record)?,
            id: OpaqueId::new(id.clone()),
        }),
        ("person_of", [Value::Principal(principal)]) => the_person(principal),
        ("format", [Value::Text(template), Value::List(values)]) => formatted(template, values),
        ("digest", [Value::Text(text)]) => Ok(Value::Text(sha256(text.as_bytes()).hex())),
        ("calendar", [Value::Text(part), Value::Time(Time(moment))]) => calendar_part(part, moment),
        _ if SIGNATURE.iter().any(|(name, _, _)| *name == function) => Err(NotRead::Stopped),
        _ => Err(NotRead::NoAnswer),
    }
}

fn divided(function: &str, one: i128, two: i128) -> Result<i128, NotRead> {
    if two == 0 {
        return Err(NotRead::Stopped);
    }
    let made = if function == "divide" {
        one.checked_div(two)
    } else {
        one.checked_rem(two)
    };
    made.ok_or(NotRead::NoAnswer)
}

fn numbers(args: &[Value]) -> Result<Vec<i128>, NotRead> {
    args.iter().map(as_number).collect()
}

fn compared(args: &[Value], holds: fn(&i128, &i128) -> bool) -> Result<Value, NotRead> {
    let [first, second] = numbers(args)?[..] else {
        return Err(NotRead::NoAnswer);
    };
    Ok(truth(holds(&first, &second)))
}

/// What an operator of the language means on its arguments' values. `ite` is not here, since it reads one branch.
fn operator(op: Op, args: &[Value]) -> Result<Value, NotRead> {
    match op {
        Op::Not => match args {
            [Value::Bool(holds)] => Ok(truth(!holds)),
            _ => Err(NotRead::Stopped),
        },
        Op::Implies => match args {
            [Value::Bool(first), Value::Bool(second)] => Ok(truth(!first || *second)),
            _ => Err(NotRead::Stopped),
        },
        Op::Eq => match args {
            [first, second] => Ok(truth(first == second)),
            _ => Err(NotRead::NoAnswer),
        },
        Op::Add => {
            let total = numbers(args)?.into_iter().try_fold(0_i128, i128::checked_add);
            total.map(number).ok_or(NotRead::NoAnswer)
        }
        Op::Mul => {
            let total = numbers(args)?.into_iter().try_fold(1_i128, i128::checked_mul);
            total.map(number).ok_or(NotRead::NoAnswer)
        }
        Op::Sub => {
            let [first, second] = numbers(args)?[..] else {
                return Err(NotRead::NoAnswer);
            };
            first.checked_sub(second).map(number).ok_or(NotRead::NoAnswer)
        }
        Op::Neg => {
            let [only] = numbers(args)?[..] else {
                return Err(NotRead::NoAnswer);
            };
            only.checked_neg().map(number).ok_or(NotRead::NoAnswer)
        }
        Op::Lt => compared(args, i128::lt),
        Op::Le => compared(args, i128::le),
        Op::Gt => compared(args, i128::gt),
        Op::Ge => compared(args, i128::ge),
        Op::And | Op::Or | Op::Ite | Op::Xor | Op::Distinct | Op::Select | Op::Store => Err(NotRead::NoAnswer),
    }
}

/// The evaluator, over one arena and what its variables hold on one move.
pub struct Evaluator<'a> {
    terms: &'a Terms,
    definitions: &'a BTreeMap<NameId, Definition>,
    assigned: BTreeMap<TermId, Value>,
    /// The variables a body is being read under, whose values change as it goes.
    bound: Vec<TermId>,
    /// What each term that reads none of those came to, since terms share their parts.
    known: BTreeMap<TermId, Result<Value, NotRead>>,
    work: u64,
}

impl<'a> Evaluator<'a> {
    pub fn new(
        terms: &'a Terms,
        definitions: &'a BTreeMap<NameId, Definition>,
        assigned: BTreeMap<TermId, Value>,
    ) -> Self {
        Self {
            terms,
            definitions,
            assigned,
            bound: Vec::new(),
            known: BTreeMap::new(),
            work: 0,
        }
    }

    /// What this term comes to.
    pub fn read(&mut self, term: TermId) -> Result<Value, NotRead> {
        self.read_at(term, DepthLeft::of(RECURSION))
    }

    /// Whether a truth holds, reading it as a condition.
    pub fn holds(&mut self, term: TermId) -> Result<bool, NotRead> {
        match self.read(term)? {
            Value::Bool(holds) => Ok(holds),
            Value::Int(_)
            | Value::Text(_)
            | Value::Time(_)
            | Value::Milliseconds(_)
            | Value::Blob(_)
            | Value::Record(_)
            | Value::List(_)
            | Value::Set(_)
            | Value::Map(_)
            | Value::Sum { .. }
            | Value::Id { .. }
            | Value::ForeignId { .. }
            | Value::User(_)
            | Value::Principal(_) => Err(NotRead::Stopped),
        }
    }

    fn charge(&mut self, amount: usize) -> Result<(), NotRead> {
        let amount = u64::try_from(amount).unwrap_or(u64::MAX);
        self.work = self.work.saturating_add(amount).saturating_add(1);
        MOVE_WORK.within(Count(self.work)).map_err(|_| NotRead::NoAnswer)?;
        Ok(())
    }

    fn reads_something_bound(&self, term: TermId) -> Result<bool, NotRead> {
        let free = self.terms.free_vars(term).map_err(|_| NotRead::NoAnswer)?;
        Ok(free.iter().any(|var| self.bound.contains(var)))
    }

    fn read_at(&mut self, term: TermId, depth: DepthLeft) -> Result<Value, NotRead> {
        let keep = !self.reads_something_bound(term)?;
        if keep && let Some(known) = self.known.get(&term) {
            return known.clone();
        }
        let read = self.read_anew(term, depth);
        if keep {
            self.known.insert(term, read.clone());
        }
        read
    }

    fn read_anew(&mut self, term: TermId, depth: DepthLeft) -> Result<Value, NotRead> {
        let below = depth.deeper().map_err(|_| NotRead::NoAnswer)?;
        self.charge(0)?;
        let terms = self.terms;
        match terms.node(term).map_err(|_| NotRead::NoAnswer)? {
            Node::Bool(holds) => Ok(truth(*holds)),
            Node::Int(value) => Ok(number(*value)),
            Node::Var { .. } => self.assigned.get(&term).cloned().ok_or(NotRead::Stopped),
            Node::Op { op: Op::Ite, args } => {
                let [condition, then, otherwise] = args.as_slice() else {
                    return Err(NotRead::NoAnswer);
                };
                let Value::Bool(holds) = self.read_at(*condition, below.child())? else {
                    return Err(NotRead::Stopped);
                };
                self.read_at(if holds { *then } else { *otherwise }, below.child())
            }
            Node::Op { op, args } => {
                let mut values = Vec::new();
                for arg in args {
                    values.push(self.read_at(*arg, below.child())?);
                }
                operator(*op, &values)
            }
            Node::Call { symbol, args } => {
                let name = terms.name_text(*symbol).ok_or(NotRead::NoAnswer)?;
                if let Some(literal) = name
                    .strip_prefix(TEXT_PREFIX)
                    .or_else(|| name.strip_prefix(WORD_PREFIX))
                {
                    return Ok(Value::Text(literal.to_string()));
                }
                if let Some(definition) = self.definitions.get(symbol).copied() {
                    return self.run_over(&definition, args, below.child());
                }
                let mut values = Vec::new();
                for arg in args {
                    values.push(self.read_at(*arg, below.child())?);
                }
                let touched = values.iter().map(|value| value.parts().len()).sum();
                self.charge(touched)?;
                meaning(name, &values)
            }
            Node::Quantified { quantifier, vars, body } => {
                let [item] = vars.as_slice() else {
                    return Err(NotRead::NoAnswer);
                };
                self.quantified(*quantifier, *item, *body, below.child())
            }
            Node::Is { .. } | Node::Purified { .. } | Node::Witness { .. } => Err(NotRead::NoAnswer),
        }
    }

    /// Reads `body` with `var` holding `value`.
    fn holding(&mut self, var: TermId, value: Value, body: TermId, depth: DepthLeft) -> Result<Value, NotRead> {
        self.assigned.insert(var, value);
        self.read_at(body, depth)
    }

    /// `forall x. x in over => body`, or `exists x. x in over and body`, over the items in the value side's order,
    /// stopping at the first that settles it.
    fn quantified(
        &mut self,
        quantifier: Quantifier,
        item: TermId,
        body: TermId,
        depth: DepthLeft,
    ) -> Result<Value, NotRead> {
        let (guard, inner) = match (quantifier, self.terms.node(body)) {
            (Quantifier::Forall, Ok(Node::Op { op: Op::Implies, args }))
            | (Quantifier::Exists, Ok(Node::Op { op: Op::And, args })) => match args.as_slice() {
                [guard, inner] => (*guard, *inner),
                _ => return Err(NotRead::NoAnswer),
            },
            _ => return Err(NotRead::NoAnswer),
        };
        let Ok(Node::Call { args, .. }) = self.terms.node(guard) else {
            return Err(NotRead::NoAnswer);
        };
        let [_, over] = args.as_slice() else {
            return Err(NotRead::NoAnswer);
        };
        let below = depth.deeper().map_err(|_| NotRead::NoAnswer)?;
        let items = items_of(&self.read_at(*over, below.child())?)?;
        let settles_on = matches!(quantifier, Quantifier::Exists);
        self.bound.push(item);
        let mut answer = Ok(truth(!settles_on));
        for one in items {
            let read = self
                .charge(1)
                .and_then(|()| self.holding(item, one, inner, below.child()));
            match read {
                Ok(Value::Bool(holds)) if holds == settles_on => {
                    answer = Ok(truth(settles_on));
                    break;
                }
                Ok(Value::Bool(_)) => {}
                Ok(_) => {
                    answer = Err(NotRead::Stopped);
                    break;
                }
                Err(why) => {
                    answer = Err(why);
                    break;
                }
            }
        }
        self.bound.pop();
        answer
    }

    /// A `filter`, `transform` or `fold` function: its body read for each item, in the value side's order.
    fn run_over(&mut self, definition: &Definition, args: &[TermId], depth: DepthLeft) -> Result<Value, NotRead> {
        let below = depth.deeper().map_err(|_| NotRead::NoAnswer)?;
        let over = args.first().ok_or(NotRead::NoAnswer)?;
        let over = self.read_at(*over, below.child())?;
        let items = items_of(&over)?;
        self.bound.push(definition.item);
        let mut kept = Vec::new();
        let mut made = Ok(());
        let mut total = match definition.total {
            Some(total) => {
                self.bound.push(total);
                let start = args.get(1).ok_or(NotRead::NoAnswer)?;
                Some((total, self.read_at(*start, below.child())?))
            }
            None => None,
        };
        for item in items {
            if let Some((var, so_far)) = &total {
                self.assigned.insert(*var, so_far.clone());
            }
            let read = self
                .charge(1)
                .and_then(|()| self.holding(definition.item, item.clone(), definition.body, below.child()));
            match (definition.way, read) {
                (_, Err(why)) => {
                    made = Err(why);
                    break;
                }
                (Way::Filter, Ok(Value::Bool(true))) => kept.push(item),
                (Way::Filter, Ok(Value::Bool(false))) => {}
                (Way::Filter, Ok(_)) => {
                    made = Err(NotRead::Stopped);
                    break;
                }
                (Way::Transform, Ok(value)) => kept.push(value),
                (Way::Fold, Ok(value)) => {
                    if let Some((_, so_far)) = &mut total {
                        *so_far = value;
                    }
                }
            }
        }
        self.bound.pop();
        if let Some((var, so_far)) = total {
            self.bound.pop();
            self.assigned.remove(&var);
            made?;
            return Ok(so_far);
        }
        made?;
        Ok(in_the_form_of(&over, kept))
    }
}
