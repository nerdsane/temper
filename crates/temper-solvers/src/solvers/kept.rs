//! cvc5's rules that the checker's table doesn't keep, written out in rules it does (decision 170, stage 2).
//! `chain_resolution` is written as `chain_m_resolution`, `factoring` as `reordering`, `absorb` as the path down to
//! what its `and` or `or` holds, and `not_or_elim`, `not_and` and `cnf_or_pos` through the two rows that are data,
//! `cnf_and_neg`, `split`, `aci_norm` and `resolution`. A chain of resolutions, `process_scope`, `and_elim`,
//! `and_intro` and `nary_cong` stay rows: written out, they made the proofs checked slower than decision 170's speed
//! bar allows.
//!
//! Writing them out needs what each step said, and cvc5 prints that when asked (`--proof-print-conclusion`). What is
//! worked out here only shapes what is written: the checker works out every step again, so a clause worked out wrong
//! here is a step it refuses, and costs the proof. Where a clause must be the one a chain or a factoring gives,
//! `chain_m_resolution` or `reordering` holds what the checker derived to it, not what cvc5 printed. Nothing here is
//! trusted.

use std::collections::BTreeMap;

use temper_check::checker::Why;
use temper_check::checker::text::{Sexp, write_sexp};
use temper_ir::limits::{DepthLeft, RECURSION};

use super::{StepParts, Translation};

/// A term as the proof wrote it, with every name it defined read as what it names, so that two texts of one term are one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key<'a> {
    Word(&'a str),
    Quoted(&'a str),
    List(Vec<usize>),
}

/// Each term met so far, numbered, so that one term written two ways gets one number.
#[derive(Default)]
pub(super) struct Numbered<'a> {
    keys: BTreeMap<Key<'a>, usize>,
    named: BTreeMap<&'a str, usize>,
}

impl<'a> Numbered<'a> {
    fn number(&mut self, key: Key<'a>) -> usize {
        let next = self.keys.len();
        *self.keys.entry(key).or_insert(next)
    }

    /// The number of a term, through the names `defined` gives.
    fn of(&mut self, defined: &BTreeMap<&'a str, Sexp<'a>>, sexp: &Sexp<'a>, depth: DepthLeft) -> Result<usize, Why> {
        match sexp {
            Sexp::Word(word) => {
                let word = *word;
                if let Some(number) = self.named.get(word) {
                    return Ok(*number);
                }
                let Some(body) = defined.get(word) else {
                    return Ok(self.number(Key::Word(word)));
                };
                let below = depth.deeper()?;
                let number = self.of(defined, body, below.child())?;
                self.named.insert(word, number);
                Ok(number)
            }
            Sexp::Quoted(text) => Ok(self.number(Key::Quoted(text))),
            Sexp::List(items) => {
                let below = depth.deeper()?;
                let mut numbers = Vec::new();
                for item in items {
                    numbers.push(self.of(defined, item, below.child())?);
                }
                Ok(self.number(Key::List(numbers)))
            }
        }
    }
}

/// The items of an application of this operator, if that is what this is.
fn items_under<'s, 'a>(shape: &'s Sexp<'a>, op: &str) -> Option<&'s [Sexp<'a>]> {
    match shape.list() {
        Some([Sexp::Word(head), items @ ..]) if *head == op => Some(items),
        _ => None,
    }
}

/// The list `op` and these items make, or `op`'s identity, `true` for `and` and `false` for `or`, if there are none.
fn list_or_identity<'a>(op: &'static str, items: &[Sexp<'a>]) -> Sexp<'a> {
    if items.is_empty() {
        return Sexp::Word(if op == "and" { "true" } else { "false" });
    }
    let mut list = vec![Sexp::Word(op)];
    list.extend_from_slice(items);
    Sexp::List(list)
}

/// A clause from its literals: none is `false`, one is itself, and more are an `or`.
fn clause_of<'a>(literals: &[Sexp<'a>]) -> Sexp<'a> {
    match literals {
        [] => Sexp::Word("false"),
        [one] => one.clone(),
        _ => list_or_identity("or", literals),
    }
}

fn not<'a>(term: &Sexp<'a>) -> Sexp<'a> {
    Sexp::List(vec![Sexp::Word("not"), term.clone()])
}

/// The literal a clause on the polarity's side holds, and the one on the other side.
fn pivot_sides<'a>(polarity: bool, pivot: &Sexp<'a>) -> (Sexp<'a>, Sexp<'a>) {
    if polarity {
        (pivot.clone(), not(pivot))
    } else {
        (not(pivot), pivot.clone())
    }
}

/// A term as written, as the proof language writes a term that is already its own.
fn written(sexp: &Sexp<'_>) -> Result<String, Why> {
    let mut out = String::new();
    write_sexp(sexp, &mut out, DepthLeft::of(RECURSION))?;
    Ok(out)
}

impl<'a> Translation<'a> {
    /// Steps of the rules the table doesn't keep, written in the rules it does. It says whether it wrote anything: a
    /// step of any other rule is the caller's to write. What the step says, where this can tell, goes in `said`.
    pub(super) fn written_in_kept_rules(&mut self, name: &'a str, parts: &StepParts<'_, 'a>) -> Result<bool, Why> {
        let premises = parts.premises;
        let args = parts.args;
        let rule = parts.rule;
        let said = if rule == "chain_resolution" {
            self.chain_resolution(name, parts)?
        } else if rule == "factoring" {
            // The clause with each literal at its first place, which `reordering` takes from the clause the checker
            // has, whatever cvc5 printed of it.
            let [Sexp::Word(premise)] = premises else {
                return Err(Why::PremisesDoNotFit);
            };
            let Some(clause) = self.said.get(premise).cloned() else {
                return self.unknown_premise(name, parts);
            };
            let target = self.once(&clause)?;
            self.write(name, "reordering", &[premise.to_string()], &[self.text(&target)?]);
            Some(target)
        } else if rule == "absorb" {
            self.absorb(name, parts)?
        } else if rule == "dt-collapse-tester-singleton" {
            // For a 1-constructor datatype, `dt_split(x)` gives `(is c x)` alone, and `true_intro` gives
            // `(= (is c x) true)`.
            let Some(claim) = parts.printed.or(parts.conclusion) else {
                return Err(Why::ArgumentsDoNotFit);
            };
            let shape = self.shape(claim);
            let Some([lhs, Sexp::Word("true")]) = items_under(&shape, "=") else {
                return Err(Why::ArgumentsDoNotFit);
            };
            let lhs_shape = self.shape(lhs);
            let x = match lhs_shape.list() {
                Some([Sexp::Word("is"), Sexp::Word(_), x]) => x.clone(),
                Some([Sexp::List(head), x])
                    if matches!(head.as_slice(), [Sexp::Word("_"), Sexp::Word("is"), Sexp::Word(_)]) =>
                {
                    x.clone()
                }
                _ => return Err(Why::ArgumentsDoNotFit),
            };
            let split = format!("{name}.split");
            let x_text = self.text(&x)?;
            self.write(&split, "dt_split", &[], &[x_text]);
            self.write(name, "true_intro", &[split], &[]);
            Some(claim.clone())
        } else if rule == "not_or_elim" {
            // An item denied of an `or` denied is what `cnf_or_neg`'s clause leaves once the `or` is resolved away.
            let ([Sexp::Word(premise)], [index]) = (premises, args) else {
                return Err(Why::PremisesDoNotFit);
            };
            let Some(said) = self.said.get(premise).cloned() else {
                return self.unknown_premise(name, parts);
            };
            let shape = self.shape(&said);
            let Some([list]) = items_under(&shape, "not") else {
                return Err(Why::PremisesDoNotFit);
            };
            let list = list.clone();
            let at = self.place_named(index)?;
            let (row_args, item) = self.around(&list, "or", at)?;
            let clause = format!("{name}.clause");
            self.write(&clause, "cnf_or_neg", &[], &row_args);
            let pivot = self.text(&list)?;
            self.write(
                name,
                "resolution",
                &[clause, premise.to_string()],
                &["true".to_string(), pivot],
            );
            Some(not(&item))
        } else if rule == "not_and" {
            // The clause `cnf_and_neg` gives of an `and`, resolved with the `and` denied, leaves every item denied.
            let [Sexp::Word(premise)] = premises else {
                return Err(Why::PremisesDoNotFit);
            };
            let Some(said) = self.said.get(premise).cloned() else {
                return self.unknown_premise(name, parts);
            };
            let shape = self.shape(&said);
            let Some([conjunction]) = items_under(&shape, "not") else {
                return Err(Why::PremisesDoNotFit);
            };
            let conjunction = conjunction.clone();
            let conjunction_shape = self.shape(&conjunction);
            let Some(items) = items_under(&conjunction_shape, "and").map(<[Sexp<'a>]>::to_vec) else {
                return Err(Why::PremisesDoNotFit);
            };
            let clause = format!("{name}.clause");
            let conjunction_text = self.text(&conjunction)?;
            self.write(&clause, "cnf_and_neg", &[], std::slice::from_ref(&conjunction_text));
            let resolved = [clause, premise.to_string()];
            self.write(name, "resolution", &resolved, &["true".to_string(), conjunction_text]);
            let denied: Vec<Sexp<'a>> = items.iter().map(not).collect();
            Some(clause_of(&denied))
        } else if rule == "cnf_and_pos" || rule == "cnf_or_neg" {
            // Rows that are data now, whose `List` arguments are the items before and after the one cvc5 names.
            let [list, index] = args else {
                return Err(Why::ArgumentsDoNotFit);
            };
            let and = rule == "cnf_and_pos";
            let at = self.place_named(index)?;
            let (row_args, item) = self.around(list, if and { "and" } else { "or" }, at)?;
            let premise_names = self.names(premises)?;
            self.write(name, rule, &premise_names, &row_args);
            Some(if and {
                clause_of(&[not(list), item])
            } else {
                clause_of(&[list.clone(), not(&item)])
            })
        } else if rule == "cnf_or_pos" {
            // `(or (not D) D0 .. Dn)` is `split`'s `(or D (not D))` flattened.
            let [disjunction] = args else {
                return Err(Why::ArgumentsDoNotFit);
            };
            let shape = self.shape(disjunction);
            let Some(items) = items_under(&shape, "or").map(<[Sexp<'a>]>::to_vec) else {
                return Err(Why::ArgumentsDoNotFit);
            };
            let split = format!("{name}.split");
            let premise_names = self.names(premises)?;
            self.write(&split, "split", &premise_names, &[self.text(disjunction)?]);
            let mut target = vec![not(disjunction)];
            target.extend(items);
            let target = clause_of(&target);
            let both = clause_of(&[disjunction.clone(), not(disjunction)]);
            let aci = format!("{name}.aci");
            let equation = format!("(= {} {})", self.text(&both)?, self.text(&target)?);
            self.write(&aci, "aci_norm", &[], &[equation]);
            self.write(name, "eq_resolve", &[split, aci], &[]);
            Some(target)
        } else {
            return Ok(false);
        };
        if let Some(said) = said {
            self.said.insert(name, said);
        }
        Ok(true)
    }

    /// A step one of whose premises nothing said: written as `resolution` of what it was given, which the checker
    /// refuses, for a premise no step gave if that is why.
    fn unknown_premise(&mut self, name: &'a str, parts: &StepParts<'_, 'a>) -> Result<bool, Why> {
        let premise_names = self.names(parts.premises)?;
        let mut args = Vec::new();
        for arg in parts.args {
            args.push(written(&self.argument(arg)?)?);
        }
        self.write(name, "resolution", &premise_names, &args);
        Ok(true)
    }

    /// cvc5's `chain_resolution`, as the one `chain_m_resolution` whose clause given is what cvc5's chain leaves: that
    /// rule holds what the checker resolved to to holding that clause's literals and no others.
    fn chain_resolution(&mut self, name: &'a str, parts: &StepParts<'_, 'a>) -> Result<Option<Sexp<'a>>, Why> {
        let [pols, pivots] = parts.args else {
            return Err(Why::ArgumentsDoNotFit);
        };
        let (Some(polarities), Some(pivot_items)) = (self.list_items(pols), self.list_items(pivots)) else {
            return Err(Why::ArgumentsDoNotFit);
        };
        let Some((_, rest)) = parts.premises.split_first() else {
            return Err(Why::PremisesDoNotFit);
        };
        if polarities.len() != rest.len() || pivot_items.len() != rest.len() || rest.is_empty() {
            return Err(Why::ArgumentsDoNotFit);
        }
        let mut clauses = Vec::new();
        for premise in parts.premises {
            let said = premise.word().and_then(|word| self.said.get(word)).cloned();
            let Some(said) = said else {
                self.unknown_premise(name, parts)?;
                return Ok(None);
            };
            clauses.push(said);
        }
        let mut sides = Vec::new();
        for (pol, pivot) in polarities.iter().zip(&pivot_items) {
            let shape = self.shape(pol);
            let polarity = if shape == Sexp::Word("true") {
                true
            } else if shape == Sexp::Word("false") {
                false
            } else {
                return Err(Why::ArgumentsDoNotFit);
            };
            sides.push((polarity, pivot.clone()));
        }
        let target = self.chain_left(&clauses, &sides)?;
        let premise_names = self.names(parts.premises)?;
        let args = [
            self.text(&target)?,
            written(&self.argument(pols)?)?,
            written(&self.argument(pivots)?)?,
        ];
        self.write(name, "chain_m_resolution", &premise_names, &args);
        Ok(Some(target))
    }

    /// What cvc5's `chain_resolution` leaves, as `chainResolution` in `Checker/Rules/Clauses.lean` says: from the last
    /// clause back, each gives up the other side of its own pivot and the side taken of every pivot after it, once each,
    /// and the first gives up the side taken of every pivot.
    fn chain_left(&mut self, clauses: &[Sexp<'a>], sides: &[(bool, Sexp<'a>)]) -> Result<Sexp<'a>, Why> {
        let mut left: Vec<Sexp<'a>> = Vec::new();
        let mut taken: Vec<Sexp<'a>> = Vec::new();
        for (clause, (polarity, pivot)) in clauses.iter().skip(1).zip(sides).rev() {
            let (here, there) = pivot_sides(*polarity, pivot);
            if !self.same(clause, &there)? {
                let items = self.clause_list(clause).ok_or(Why::PremisesDoNotFit)?;
                let mut takes = vec![there];
                takes.extend(taken.iter().cloned());
                let mut kept = self.list_diff(&items, takes)?;
                kept.extend(left);
                left = kept;
            }
            taken.insert(0, here);
        }
        let first = clauses.first().ok_or(Why::PremisesDoNotFit)?;
        let first_taken = taken.first().cloned().ok_or(Why::ArgumentsDoNotFit)?;
        if self.same(first, &first_taken)? {
            return Ok(clause_of(&left));
        }
        let items = self.clause_list(first).ok_or(Why::PremisesDoNotFit)?;
        let mut kept = self.list_diff(&items, taken)?;
        kept.extend(left);
        Ok(clause_of(&kept))
    }

    /// `eo::list_diff`: these items, where each of `takes` takes out one of them, the first it meets.
    fn list_diff(&mut self, items: &[Sexp<'a>], mut takes: Vec<Sexp<'a>>) -> Result<Vec<Sexp<'a>>, Why> {
        let mut kept = Vec::new();
        for item in items {
            let mut found = None;
            for (at, take) in takes.iter().enumerate() {
                if self.same(item, take)? {
                    found = Some(at);
                    break;
                }
            }
            match found {
                Some(at) => {
                    takes.remove(at);
                }
                None => kept.push(item.clone()),
            }
        }
        Ok(kept)
    }

    /// A clause as `eo::list_diff` reads it: an `or` is its items, `false` holds none, and anything else is no list.
    fn clause_list(&self, clause: &Sexp<'a>) -> Option<Vec<Sexp<'a>>> {
        let shape = self.shape(clause);
        if shape == Sexp::Word("false") {
            return Some(Vec::new());
        }
        items_under(&shape, "or").map(<[Sexp<'a>]>::to_vec)
    }

    /// `absorb`: `(= t false)` for an `and` holding `false` through its own nesting, or `(= t true)` for an `or` holding
    /// `true`. Written as the path down to it, each list taken from the one above it.
    fn absorb(&mut self, name: &'a str, parts: &StepParts<'_, 'a>) -> Result<Option<Sexp<'a>>, Why> {
        let [claim] = parts.args else {
            return Err(Why::ArgumentsDoNotFit);
        };
        let shape = self.shape(claim);
        let Some([whole, value]) = items_under(&shape, "=") else {
            return Err(Why::ArgumentsDoNotFit);
        };
        // As the rule did: an equation, then one whose side is `false` or `true`, then the list holding it.
        let value = self.shape(value);
        let and = value == Sexp::Word("false");
        if !and && value != Sexp::Word("true") {
            return Err(Why::SideConditionFails);
        }
        let (op, zero) = if and { ("and", "false") } else { ("or", "true") };
        if !self.holds_zero(whole, op, zero, DepthLeft::of(RECURSION))? {
            return Err(Why::SideConditionFails);
        }
        // The path from the whole down to its zero, each a list of `op` holding the next at that place.
        let mut path: Vec<(Sexp<'a>, usize)> = Vec::new();
        let mut at = whole.clone();
        loop {
            let at_shape = self.shape(&at);
            let Some(items) = items_under(&at_shape, op).map(<[Sexp<'a>]>::to_vec) else {
                return Err(Why::SideConditionFails);
            };
            if let Some(place) = items.iter().position(|item| self.shape(item) == Sexp::Word(zero)) {
                path.push((at, place));
                break;
            }
            let mut deeper = None;
            for (place, item) in items.iter().enumerate() {
                if self.holds_zero(item, op, zero, DepthLeft::of(RECURSION))? {
                    deeper = Some((place, item.clone()));
                    break;
                }
            }
            let (place, item) = deeper.ok_or(Why::SideConditionFails)?;
            path.push((at, place));
            at = item;
        }
        let whole_text = self.text(whole)?;
        if and {
            let mut have = format!("{name}.whole");
            self.out.push_str(&format!("(suppose {have} {whole_text})\n"));
            for (list, place) in &path {
                let item = format!("{have}.next");
                let (row_args, _) = self.around(list, op, *place)?;
                let clause = format!("{item}.clause");
                self.write(&clause, "cnf_and_pos", &[], &row_args);
                let pivot = self.text(list)?;
                self.write(&item, "resolution", &[have, clause], &["true".to_string(), pivot]);
                have = item;
            }
            let discharged = format!("{name}.discharged");
            self.out.push_str(&format!("(discharge {discharged} {have})\n"));
            let denied = format!("{name}.denied");
            self.write(&denied, "bool-impl-false1", &[], &[whole_text]);
            let not_whole = format!("{name}.not");
            self.write(&not_whole, "eq_resolve", &[discharged, denied], &[]);
            self.write(name, "false_intro", &[not_whole], &[]);
        } else {
            let truth = format!("{name}.true");
            self.write(&truth, "refl", &[], &["true".to_string()]);
            let mut have = format!("{name}.holds");
            self.write(&have, "true_elim", &[truth], &[]);
            let mut inner = Sexp::Word("true");
            for (list, place) in path.iter().rev() {
                let item = format!("{have}.next");
                let (row_args, _) = self.around(list, op, *place)?;
                let clause = format!("{item}.clause");
                self.write(&clause, "cnf_or_neg", &[], &row_args);
                let pivot = self.text(&inner)?;
                self.write(&item, "resolution", &[clause, have], &["false".to_string(), pivot]);
                have = item;
                inner = list.clone();
            }
            self.write(name, "true_intro", &[have], &[]);
        }
        Ok(Some(claim.clone()))
    }

    /// Whether `term` is a list of `op` holding `zero`, through its own nesting.
    fn holds_zero(&self, term: &Sexp<'a>, op: &str, zero: &str, depth: DepthLeft) -> Result<bool, Why> {
        let shape = self.shape(term);
        let Some(items) = items_under(&shape, op) else {
            return Ok(false);
        };
        let below = depth.deeper()?;
        for item in items {
            if self.shape(item) == Sexp::Word(zero) || self.holds_zero(item, op, zero, below.child())? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// A place cvc5 names.
    fn place_named(&self, index: &Sexp<'a>) -> Result<usize, Why> {
        self.shape(index)
            .word()
            .and_then(|word| word.parse::<usize>().ok())
            .ok_or(Why::ArgumentsDoNotFit)
    }

    /// The `List` arguments of a row for the item at this place of the list `op` makes `list`, as the rows read them:
    /// the items before it, it, and those after, each list `op`'s own, or its identity for none. And that item.
    fn around(&self, list: &Sexp<'a>, op: &'static str, at: usize) -> Result<(Vec<String>, Sexp<'a>), Why> {
        let shape = self.shape(list);
        let Some(items) = items_under(&shape, op) else {
            return Err(Why::ArgumentsDoNotFit);
        };
        let item = items.get(at).cloned().ok_or(Why::ArgumentsDoNotFit)?;
        let before = list_or_identity(op, items.get(..at).unwrap_or_default());
        let after = list_or_identity(op, items.get(at.saturating_add(1)..).unwrap_or_default());
        Ok((vec![self.text(&before)?, self.text(&item)?, self.text(&after)?], item))
    }

    /// A formula's literals as a clause: `false` holds none, an `or` holds its items, and anything else is one literal.
    fn literals(&self, clause: &Sexp<'a>) -> Vec<Sexp<'a>> {
        let shape = self.shape(clause);
        if shape == Sexp::Word("false") {
            return Vec::new();
        }
        match items_under(&shape, "or") {
            Some(items) => items.to_vec(),
            None => vec![clause.clone()],
        }
    }

    /// A clause with each literal kept at its first place.
    fn once(&mut self, clause: &Sexp<'a>) -> Result<Sexp<'a>, Why> {
        let mut kept: Vec<Sexp<'a>> = Vec::new();
        for literal in self.literals(clause) {
            if !self.among(&literal, &kept)? {
                kept.push(literal);
            }
        }
        Ok(clause_of(&kept))
    }

    fn among(&mut self, term: &Sexp<'a>, terms: &[Sexp<'a>]) -> Result<bool, Why> {
        for held in terms {
            if self.same(term, held)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether two texts are one term.
    fn same(&mut self, a: &Sexp<'a>, b: &Sexp<'a>) -> Result<bool, Why> {
        let a = self.numbered.of(&self.defined, a, DepthLeft::of(RECURSION))?;
        let b = self.numbered.of(&self.defined, b, DepthLeft::of(RECURSION))?;
        Ok(a == b)
    }

    /// A term with the names it is defined as read through, as far as its head.
    fn shape(&self, sexp: &Sexp<'a>) -> Sexp<'a> {
        let mut shape = sexp;
        let mut left = RECURSION.value().0;
        while let Some(body) = shape.word().and_then(|word| self.defined.get(word)) {
            if left == 0 {
                break;
            }
            left = left.saturating_sub(1);
            shape = body;
        }
        shape.clone()
    }

    /// The items of a list the proof wrote or named.
    fn list_items(&self, arg: &Sexp<'a>) -> Option<Vec<Sexp<'a>>> {
        if let Sexp::Word(name) = arg
            && let Some(items) = self.lists.get(name)
        {
            return Some(items.clone());
        }
        match arg.list() {
            Some([Sexp::Word("@list"), items @ ..]) => Some(items.to_vec()),
            _ => None,
        }
    }

    /// The premises, which must be names.
    fn names(&self, premises: &[Sexp<'a>]) -> Result<Vec<String>, Why> {
        premises
            .iter()
            .map(|premise| premise.word().map(str::to_string).ok_or(Why::PremisesDoNotFit))
            .collect()
    }

    /// A term as the proof language writes it.
    fn text(&self, sexp: &Sexp<'a>) -> Result<String, Why> {
        written(&self.term(sexp, DepthLeft::of(RECURSION))?)
    }

    /// Writes one step. The one under the solver's own name states what the solver's step stated, if it stated anything.
    fn write(&mut self, name: &str, rule: &str, premises: &[String], args: &[String]) {
        self.out.push_str(&format!(
            "(step {name} {rule} ({}) ({})",
            premises.join(" "),
            args.join(" ")
        ));
        if let Some((stating, stated)) = &self.stating
            && *stating == name
        {
            self.out.push(' ');
            let mut text = String::new();
            if write_sexp(stated, &mut text, DepthLeft::of(RECURSION)).is_ok() {
                self.out.push_str(&text);
            }
        }
        self.out.push_str(")\n");
    }
}
