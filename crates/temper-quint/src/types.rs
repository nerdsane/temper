//! The types v2's own typechecker reads a spec with, and the unifier over them (S-IR-02).
//!
//! These are Quint's types: sums and records as rows, aliases written out, a type variable unified by a
//! row-aware unifier, and with one thing more. Under the shipped library a time, a count of milliseconds,
//! an id, a user, a principal and a cause are types of their own (`Nominal`), so v2 refuses what mixes
//! them with an integer or text. It only ever refuses more than Quint this way: to Quint's tools each is its
//! alias, and `show` writes each so, which is what `checks/49-quint-skin` compares.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::limits::DepthLeft;

use crate::refusal::{Reason, TypeWord};

/// What the shipped library's own types are, to v2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nominal {
    Time,
    Millis,
    Id,
    ForeignId,
    User,
    Principal,
    Cause,
    Blob,
}

impl Nominal {
    /// Every one, by the name the library gives it.
    pub const ALL: [(&'static str, Nominal); 8] = [
        ("Time", Nominal::Time),
        ("Millis", Nominal::Millis),
        ("Id", Nominal::Id),
        ("ForeignId", Nominal::ForeignId),
        ("User", Nominal::User),
        ("Principal", Nominal::Principal),
        ("Cause", Nominal::Cause),
        ("Blob", Nominal::Blob),
    ];

    fn word(self) -> TypeWord {
        match self {
            Nominal::Time => TypeWord::Time,
            Nominal::Millis => TypeWord::Millis,
            Nominal::Id => TypeWord::Id,
            Nominal::ForeignId => TypeWord::ForeignId,
            Nominal::User => TypeWord::User,
            Nominal::Principal => TypeWord::Principal,
            Nominal::Cause => TypeWord::Cause,
            Nominal::Blob => TypeWord::Blob,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Int,
    Bool,
    Str,
    /// A type not known yet.
    Var(usize),
    /// A quantified variable, an annotation's or a generalized one.
    Named(String),
    /// A `type T` with nothing behind it.
    Constant(String),
    Set(Box<Ty>),
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Tuple(Vec<Ty>),
    Record(Row),
    Sum(Row),
    Oper(Vec<Ty>, Box<Ty>),
    /// One of the library's own types, and for an id or a foreign id what the alias over it says.
    Nominal(Nominal, Option<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tail {
    Closed,
    Var(usize),
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub fields: BTreeMap<String, Ty>,
    pub tail: Tail,
}

impl Row {
    pub fn closed(fields: BTreeMap<String, Ty>) -> Self {
        Self {
            fields,
            tail: Tail::Closed,
        }
    }
}

/// Why two types do not unify.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clash {
    Reason(Reason),
    Limit(LimitReached),
}

impl From<LimitReached> for Clash {
    fn from(reached: LimitReached) -> Self {
        Clash::Limit(reached)
    }
}

impl From<Clash> for Reason {
    fn from(clash: Clash) -> Self {
        match clash {
            Clash::Reason(reason) => reason,
            Clash::Limit(reached) => Reason::Limit(reached),
        }
    }
}

fn word_of(ty: &Ty) -> TypeWord {
    match ty {
        Ty::Int => TypeWord::Int,
        Ty::Bool => TypeWord::Bool,
        Ty::Str => TypeWord::Str,
        Ty::Var(_) | Ty::Named(_) => TypeWord::Variable,
        Ty::Constant(_) => TypeWord::Constant,
        Ty::Set(_) => TypeWord::Set,
        Ty::List(_) => TypeWord::List,
        Ty::Map(..) => TypeWord::Map,
        Ty::Tuple(_) => TypeWord::Tuple,
        Ty::Record(_) => TypeWord::Record,
        Ty::Sum(_) => TypeWord::Sum,
        Ty::Oper(..) => TypeWord::Operator,
        Ty::Nominal(kind, _) => kind.word(),
    }
}

/// What is known of the variables so far.
#[derive(Default)]
pub struct Unifier {
    types: Vec<Option<Ty>>,
    tails: Vec<Option<Row>>,
}

impl Unifier {
    pub fn fresh(&mut self) -> Ty {
        self.types.push(None);
        Ty::Var(self.types.len().saturating_sub(1))
    }

    pub fn fresh_tail(&mut self) -> Tail {
        self.tails.push(None);
        Tail::Var(self.tails.len().saturating_sub(1))
    }

    /// The type a variable is bound to, as far as is known at its top.
    pub fn shallow(&self, ty: &Ty) -> Ty {
        let mut current = ty;
        while let Ty::Var(variable) = current {
            match self.types.get(*variable) {
                Some(Some(bound)) => current = bound,
                Some(None) | None => break,
            }
        }
        current.clone()
    }

    /// A row with every bound tail's fields pulled up.
    fn flat_row(&self, row: &Row) -> Row {
        let mut flat = row.clone();
        while let Tail::Var(variable) = flat.tail {
            let Some(Some(bound)) = self.tails.get(variable) else {
                break;
            };
            for (label, ty) in &bound.fields {
                flat.fields.insert(label.clone(), ty.clone());
            }
            flat.tail = bound.tail.clone();
        }
        flat
    }

    fn occurs(&self, variable: usize, ty: &Ty, depth: DepthLeft) -> Result<bool, Clash> {
        let below = depth.deeper()?;
        let ty = self.shallow(ty);
        let row_occurs = |row: &Row| -> Result<bool, Clash> {
            for field in self.flat_row(row).fields.values() {
                if self.occurs(variable, field, below.child())? {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        Ok(match &ty {
            Ty::Var(other) => *other == variable,
            Ty::Int | Ty::Bool | Ty::Str | Ty::Named(_) | Ty::Constant(_) | Ty::Nominal(..) => false,
            Ty::Set(item) | Ty::List(item) => self.occurs(variable, item, below.child())?,
            Ty::Map(key, value) => {
                self.occurs(variable, key, below.child())? || self.occurs(variable, value, below.child())?
            }
            Ty::Tuple(items) => {
                let mut found = false;
                for item in items {
                    found = found || self.occurs(variable, item, below.child())?;
                }
                found
            }
            Ty::Record(row) | Ty::Sum(row) => row_occurs(row)?,
            Ty::Oper(arguments, result) => {
                let mut found = self.occurs(variable, result, below.child())?;
                for argument in arguments {
                    found = found || self.occurs(variable, argument, below.child())?;
                }
                found
            }
        })
    }

    /// Makes two types one, or says why they can't be.
    pub fn unify(&mut self, one: &Ty, two: &Ty, depth: DepthLeft) -> Result<(), Clash> {
        let below = depth.deeper()?;
        let (one, two) = (self.shallow(one), self.shallow(two));
        match (&one, &two) {
            (Ty::Var(first), Ty::Var(second)) if first == second => Ok(()),
            (Ty::Var(variable), other) | (other, Ty::Var(variable)) => {
                if self.occurs(*variable, other, below.child())? {
                    return Err(Clash::Reason(Reason::InfiniteType));
                }
                if let Some(slot) = self.types.get_mut(*variable) {
                    *slot = Some(other.clone());
                }
                Ok(())
            }
            (Ty::Int, Ty::Int) | (Ty::Bool, Ty::Bool) | (Ty::Str, Ty::Str) => Ok(()),
            (Ty::Named(first), Ty::Named(second)) if first == second => Ok(()),
            (Ty::Constant(first), Ty::Constant(second)) if first == second => Ok(()),
            (Ty::Set(first), Ty::Set(second)) | (Ty::List(first), Ty::List(second)) => {
                self.unify(first, second, below.child())
            }
            (Ty::Map(key_one, value_one), Ty::Map(key_two, value_two)) => {
                self.unify(key_one, key_two, below.child())?;
                self.unify(value_one, value_two, below.child())
            }
            (Ty::Tuple(first), Ty::Tuple(second)) => {
                if first.len() != second.len() {
                    return Err(Clash::Reason(Reason::WrongArgumentCount));
                }
                for (item_one, item_two) in first.iter().zip(second) {
                    self.unify(item_one, item_two, below.child())?;
                }
                Ok(())
            }
            (Ty::Oper(arguments_one, result_one), Ty::Oper(arguments_two, result_two)) => {
                if arguments_one.len() != arguments_two.len() {
                    return Err(Clash::Reason(Reason::WrongArgumentCount));
                }
                for (argument_one, argument_two) in arguments_one.iter().zip(arguments_two) {
                    self.unify(argument_one, argument_two, below.child())?;
                }
                self.unify(result_one, result_two, below.child())
            }
            (Ty::Record(first), Ty::Record(second)) | (Ty::Sum(first), Ty::Sum(second)) => {
                self.unify_rows(first, second, below.child())
            }
            (Ty::Nominal(first, said_one), Ty::Nominal(second, said_two))
                if first == second && (said_one.is_none() || said_two.is_none() || said_one == said_two) =>
            {
                Ok(())
            }
            (Ty::Nominal(Nominal::Id, _), Ty::Int) | (Ty::Int, Ty::Nominal(Nominal::Id, _)) => {
                Err(Clash::Reason(Reason::OrderingOrArithmeticOnAnId))
            }
            (Ty::Named(_), _) | (_, Ty::Named(_)) => Err(Clash::Reason(Reason::AnnotationTooGeneral)),
            _ => Err(Clash::Reason(Reason::TypeMismatch {
                expected: word_of(&one),
                found: word_of(&two),
            })),
        }
    }

    fn unify_rows(&mut self, one: &Row, two: &Row, depth: DepthLeft) -> Result<(), Clash> {
        let below = depth.deeper()?;
        let (one, two) = (self.flat_row(one), self.flat_row(two));
        let mut only_one = BTreeMap::new();
        for (label, ty) in &one.fields {
            match two.fields.get(label) {
                Some(other) => self.unify(ty, other, below.child())?,
                None => {
                    only_one.insert(label.clone(), ty.clone());
                }
            }
        }
        let only_two: BTreeMap<String, Ty> = two
            .fields
            .iter()
            .filter(|(label, _)| !one.fields.contains_key(*label))
            .map(|(label, ty)| (label.clone(), ty.clone()))
            .collect();
        match (&one.tail, &two.tail) {
            (Tail::Var(first), Tail::Var(second)) if first == second => {
                if only_one.is_empty() && only_two.is_empty() {
                    Ok(())
                } else {
                    Err(Clash::Reason(Reason::InfiniteType))
                }
            }
            (Tail::Var(first), Tail::Var(second)) => {
                let shared = self.fresh_tail();
                self.bind_tail(
                    *first,
                    Row {
                        fields: only_two,
                        tail: shared.clone(),
                    },
                );
                self.bind_tail(
                    *second,
                    Row {
                        fields: only_one,
                        tail: shared,
                    },
                );
                Ok(())
            }
            (Tail::Var(variable), other) if only_one.is_empty() => {
                self.bind_tail(
                    *variable,
                    Row {
                        fields: only_two,
                        tail: other.clone(),
                    },
                );
                Ok(())
            }
            (other, Tail::Var(variable)) if only_two.is_empty() => {
                self.bind_tail(
                    *variable,
                    Row {
                        fields: only_one,
                        tail: other.clone(),
                    },
                );
                Ok(())
            }
            (Tail::Closed, Tail::Closed) if only_one.is_empty() && only_two.is_empty() => Ok(()),
            (Tail::Named(first), Tail::Named(second))
                if first == second && only_one.is_empty() && only_two.is_empty() =>
            {
                Ok(())
            }
            (Tail::Closed | Tail::Named(_) | Tail::Var(_), Tail::Closed | Tail::Named(_) | Tail::Var(_)) => {
                Err(Clash::Reason(Reason::LabelsDiffer))
            }
        }
    }

    fn bind_tail(&mut self, variable: usize, row: Row) {
        if let Some(slot) = self.tails.get_mut(variable) {
            *slot = Some(row);
        }
    }

    /// A type with everything known about it written in.
    pub fn resolve(&self, ty: &Ty, depth: DepthLeft) -> Result<Ty, LimitReached> {
        let below = depth.deeper()?;
        let ty = self.shallow(ty);
        Ok(match ty {
            Ty::Int | Ty::Bool | Ty::Str | Ty::Var(_) | Ty::Named(_) | Ty::Constant(_) | Ty::Nominal(..) => ty,
            Ty::Set(item) => Ty::Set(Box::new(self.resolve(&item, below.child())?)),
            Ty::List(item) => Ty::List(Box::new(self.resolve(&item, below.child())?)),
            Ty::Map(key, value) => Ty::Map(
                Box::new(self.resolve(&key, below.child())?),
                Box::new(self.resolve(&value, below.child())?),
            ),
            Ty::Tuple(items) => {
                let mut resolved = Vec::new();
                for item in &items {
                    resolved.push(self.resolve(item, below.child())?);
                }
                Ty::Tuple(resolved)
            }
            Ty::Record(row) => Ty::Record(self.resolve_row(&row, below.child())?),
            Ty::Sum(row) => Ty::Sum(self.resolve_row(&row, below.child())?),
            Ty::Oper(arguments, result) => {
                let mut resolved = Vec::new();
                for argument in &arguments {
                    resolved.push(self.resolve(argument, below.child())?);
                }
                Ty::Oper(resolved, Box::new(self.resolve(&result, below.child())?))
            }
        })
    }

    fn resolve_row(&self, row: &Row, depth: DepthLeft) -> Result<Row, LimitReached> {
        let below = depth.deeper()?;
        let flat = self.flat_row(row);
        let mut fields = BTreeMap::new();
        for (label, ty) in &flat.fields {
            fields.insert(label.clone(), self.resolve(ty, below.child())?);
        }
        Ok(Row {
            fields,
            tail: flat.tail,
        })
    }
}

/// Every variable still unknown in a resolved type becomes a quantified one.
pub fn generalize(ty: &Ty, depth: DepthLeft) -> Result<Ty, LimitReached> {
    let below = depth.deeper()?;
    Ok(match ty {
        Ty::Var(variable) => Ty::Named(variable_name(*variable)),
        Ty::Int | Ty::Bool | Ty::Str | Ty::Named(_) | Ty::Constant(_) | Ty::Nominal(..) => ty.clone(),
        Ty::Set(item) => Ty::Set(Box::new(generalize(item, below.child())?)),
        Ty::List(item) => Ty::List(Box::new(generalize(item, below.child())?)),
        Ty::Map(key, value) => Ty::Map(
            Box::new(generalize(key, below.child())?),
            Box::new(generalize(value, below.child())?),
        ),
        Ty::Tuple(items) => {
            let mut general = Vec::new();
            for item in items {
                general.push(generalize(item, below.child())?);
            }
            Ty::Tuple(general)
        }
        Ty::Record(row) => Ty::Record(generalize_row(row, below.child())?),
        Ty::Sum(row) => Ty::Sum(generalize_row(row, below.child())?),
        Ty::Oper(arguments, result) => {
            let mut general = Vec::new();
            for argument in arguments {
                general.push(generalize(argument, below.child())?);
            }
            Ty::Oper(general, Box::new(generalize(result, below.child())?))
        }
    })
}

fn generalize_row(row: &Row, depth: DepthLeft) -> Result<Row, LimitReached> {
    let below = depth.deeper()?;
    let mut fields = BTreeMap::new();
    for (label, field) in &row.fields {
        fields.insert(label.clone(), generalize(field, below.child())?);
    }
    let tail = match &row.tail {
        Tail::Var(variable) => Tail::Named(variable_name(*variable)),
        Tail::Closed | Tail::Named(_) => row.tail.clone(),
    };
    Ok(Row { fields, tail })
}

/// A generalized variable's name, which no annotation can write.
fn variable_name(variable: usize) -> String {
    let mut name = String::from("_t");
    name.push_str(&variable.to_string());
    name
}

/// A scheme's quantified variables made fresh, for one use of it.
pub fn instantiate(unifier: &mut Unifier, ty: &Ty, depth: DepthLeft) -> Result<Ty, LimitReached> {
    let mut seen = BTreeMap::new();
    let mut seen_tails = BTreeMap::new();
    instantiate_with(unifier, ty, depth, &mut seen, &mut seen_tails)
}

fn instantiate_with(
    unifier: &mut Unifier,
    ty: &Ty,
    depth: DepthLeft,
    seen: &mut BTreeMap<String, Ty>,
    seen_tails: &mut BTreeMap<String, Tail>,
) -> Result<Ty, LimitReached> {
    let below = depth.deeper()?;
    Ok(match ty {
        Ty::Named(name) => match seen.get(name) {
            Some(fresh) => fresh.clone(),
            None => {
                let fresh = unifier.fresh();
                seen.insert(name.clone(), fresh.clone());
                fresh
            }
        },
        Ty::Int | Ty::Bool | Ty::Str | Ty::Var(_) | Ty::Constant(_) | Ty::Nominal(..) => ty.clone(),
        Ty::Set(item) => Ty::Set(Box::new(instantiate_with(
            unifier,
            item,
            below.child(),
            seen,
            seen_tails,
        )?)),
        Ty::List(item) => Ty::List(Box::new(instantiate_with(
            unifier,
            item,
            below.child(),
            seen,
            seen_tails,
        )?)),
        Ty::Map(key, value) => Ty::Map(
            Box::new(instantiate_with(unifier, key, below.child(), seen, seen_tails)?),
            Box::new(instantiate_with(unifier, value, below.child(), seen, seen_tails)?),
        ),
        Ty::Tuple(items) => {
            let mut made = Vec::new();
            for item in items {
                made.push(instantiate_with(unifier, item, below.child(), seen, seen_tails)?);
            }
            Ty::Tuple(made)
        }
        Ty::Record(row) | Ty::Sum(row) => {
            let mut fields = BTreeMap::new();
            for (label, field) in &row.fields {
                fields.insert(
                    label.clone(),
                    instantiate_with(unifier, field, below.child(), seen, seen_tails)?,
                );
            }
            let tail = match &row.tail {
                Tail::Named(name) => match seen_tails.get(name) {
                    Some(fresh) => fresh.clone(),
                    None => {
                        let fresh = unifier.fresh_tail();
                        seen_tails.insert(name.clone(), fresh.clone());
                        fresh
                    }
                },
                Tail::Closed | Tail::Var(_) => row.tail.clone(),
            };
            let made = Row { fields, tail };
            if matches!(ty, Ty::Record(_)) {
                Ty::Record(made)
            } else {
                Ty::Sum(made)
            }
        }
        Ty::Oper(arguments, result) => {
            let mut made = Vec::new();
            for argument in arguments {
                made.push(instantiate_with(unifier, argument, below.child(), seen, seen_tails)?);
            }
            Ty::Oper(
                made,
                Box::new(instantiate_with(unifier, result, below.child(), seen, seen_tails)?),
            )
        }
    })
}

/// A type in the one form both sides of `checks/49-quint-skin` print, variables named by first use.
pub fn show(ty: &Ty, plain: &BTreeMap<Nominal, Ty>, depth: DepthLeft) -> Result<String, LimitReached> {
    let mut out = String::new();
    let mut names = BTreeMap::new();
    write_type(ty, plain, depth, &mut names, &mut out)?;
    Ok(out)
}

fn named_by_first_use(key: String, names: &mut BTreeMap<String, String>) -> &str {
    let next = names.len();
    names.entry(key).or_insert_with(|| {
        let mut name = String::from("v");
        name.push_str(&next.to_string());
        name
    })
}

fn write_type(
    ty: &Ty,
    plain: &BTreeMap<Nominal, Ty>,
    depth: DepthLeft,
    names: &mut BTreeMap<String, String>,
    out: &mut String,
) -> Result<(), LimitReached> {
    let below = depth.deeper()?;
    match ty {
        Ty::Int => out.push_str("int"),
        Ty::Bool => out.push_str("bool"),
        Ty::Str => out.push_str("str"),
        Ty::Var(variable) => out.push_str(named_by_first_use(variable_name(*variable), names)),
        Ty::Named(name) => out.push_str(named_by_first_use(name.clone(), names)),
        Ty::Constant(name) => out.push_str(name),
        Ty::Set(item) => {
            out.push_str("Set[");
            write_type(item, plain, below.child(), names, out)?;
            out.push(']');
        }
        Ty::List(item) => {
            out.push_str("List[");
            write_type(item, plain, below.child(), names, out)?;
            out.push(']');
        }
        Ty::Map(key, value) => {
            out.push('(');
            write_type(key, plain, below.child(), names, out)?;
            out.push_str("->");
            write_type(value, plain, below.child(), names, out)?;
            out.push(')');
        }
        Ty::Tuple(items) => {
            out.push('(');
            write_list(items, plain, below.child(), names, out)?;
            out.push(')');
        }
        Ty::Record(row) => {
            out.push('{');
            write_row(row, plain, below.child(), names, out)?;
            out.push('}');
        }
        Ty::Sum(row) => {
            out.push('<');
            write_row(row, plain, below.child(), names, out)?;
            out.push('>');
        }
        Ty::Oper(arguments, result) => {
            out.push('(');
            write_list(arguments, plain, below.child(), names, out)?;
            out.push_str(")=>");
            write_type(result, plain, below.child(), names, out)?;
        }
        Ty::Nominal(kind, _) => match plain.get(kind) {
            Some(written) => write_type(written, plain, below.child(), names, out)?,
            None => out.push_str(nominal_name(*kind)),
        },
    }
    Ok(())
}

fn nominal_name(kind: Nominal) -> &'static str {
    Nominal::ALL
        .iter()
        .find(|(_, one)| *one == kind)
        .map_or("nominal", |(name, _)| name)
}

fn write_list(
    items: &[Ty],
    plain: &BTreeMap<Nominal, Ty>,
    depth: DepthLeft,
    names: &mut BTreeMap<String, String>,
    out: &mut String,
) -> Result<(), LimitReached> {
    let below = depth.deeper()?;
    let mut first = true;
    for item in items {
        if !first {
            out.push(',');
        }
        first = false;
        write_type(item, plain, below.child(), names, out)?;
    }
    Ok(())
}

fn write_row(
    row: &Row,
    plain: &BTreeMap<Nominal, Ty>,
    depth: DepthLeft,
    names: &mut BTreeMap<String, String>,
    out: &mut String,
) -> Result<(), LimitReached> {
    let below = depth.deeper()?;
    let mut first = true;
    for (label, ty) in &row.fields {
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(label);
        out.push(':');
        write_type(ty, plain, below.child(), names, out)?;
    }
    match &row.tail {
        Tail::Closed => {}
        Tail::Var(variable) => {
            out.push('|');
            out.push_str(named_by_first_use(variable_name(*variable), names));
        }
        Tail::Named(name) => {
            out.push('|');
            out.push_str(named_by_first_use(name.clone(), names));
        }
    }
    Ok(())
}
