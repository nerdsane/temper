//! The mutation corpus (S-VERIFY-03): cvc5's proofs with one thing wrong, every one of which the
//! checker must refuse. Mutants are made by position, with no random choice, so that a run's corpus is
//! that proof's corpus, and from the proof as the solver wrote it, so the translation is in the way too.
//!
//! A mutant must really be wrong, not just different, or refusing it shows nothing, and the corpus is not
//! filtered by asking the checker, which would make it pass by construction. So each kind below only
//! makes what its shape says can't still be a proof. One that still can be is a fault here, and the proof check
//! failing on it is how it gets found. The audit run shows how Ethos judges the same mutants.

use temper_check::checker::Why;
use temper_check::checker::text::{Sexp, read_sexps, write_sexp};
use temper_ir::limits::{DepthLeft, RECURSION};

use temper_solvers::solvers::solver_rule_names;

/// The ways a proof is broken, as SPEC lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    EditedStep,
    RemovedFact,
    CutOff,
    WrongRuleName,
    SwappedArguments,
}

impl Kind {
    /// All of them, in the order they are reported.
    pub const ALL: [Kind; 5] = [
        Kind::EditedStep,
        Kind::RemovedFact,
        Kind::CutOff,
        Kind::WrongRuleName,
        Kind::SwappedArguments,
    ];

    /// How SPEC says it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::EditedStep => "edited step",
            Kind::RemovedFact => "removed fact",
            Kind::CutOff => "cut-off proof",
            Kind::WrongRuleName => "wrong rule name",
            Kind::SwappedArguments => "swapped arguments",
        }
    }
}

/// One broken proof, as a solver would have written it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mutant {
    pub kind: Kind,
    /// The command it broke, counted from the first.
    pub at: usize,
    pub proof: String,
}

fn write_all(commands: &[Sexp<'_>]) -> Result<String, Why> {
    let mut text = String::new();
    for command in commands {
        write_sexp(command, &mut text, DepthLeft::of(RECURSION))?;
        text.push('\n');
    }
    Ok(text)
}

/// A `step` command's list, if this is one.
fn step_of<'p, 'a>(command: &'p Sexp<'a>) -> Option<&'p [Sexp<'a>]> {
    match command.list() {
        Some(items @ [Sexp::Word("step"), ..]) => Some(items),
        _ => None,
    }
}

/// The name a step or assumption gives, if this command gives one.
fn name_of<'a>(command: &Sexp<'a>) -> Option<&'a str> {
    match command.list() {
        Some(
            [
                Sexp::Word("step" | "assume" | "assume-push" | "step-pop"),
                Sexp::Word(name),
                ..,
            ],
        ) => Some(name),
        _ => None,
    }
}

/// Where a keyword's value sits in a step's list.
fn after_keyword(items: &[Sexp<'_>], keyword: &str) -> Option<usize> {
    items
        .iter()
        .position(|item| item.word() == Some(keyword))
        .map(|at| at.saturating_add(1))
}

/// Whether any later command's premises name this.
fn used_later(commands: &[Sexp<'_>], from: usize, name: &str) -> bool {
    commands.iter().skip(from.saturating_add(1)).any(|command| {
        let Some(items) = command.list() else {
            return false;
        };
        let Some(at) = after_keyword(items, ":premises") else {
            return false;
        };
        items
            .get(at)
            .and_then(Sexp::list)
            .is_some_and(|premises| premises.iter().any(|premise| premise.word() == Some(name)))
    })
}

/// Every mutant of one proof, as the solver wrote it.
pub fn mutants_of(solver_proof: &str) -> Result<Vec<Mutant>, Why> {
    let commands = read_sexps(solver_proof)?;
    let mut mutants = Vec::new();
    cut_off(&commands, &mut mutants)?;
    for (at, command) in commands.iter().enumerate() {
        removed_fact(&commands, at, command, &mut mutants)?;
        if step_of(command).is_some() {
            edited_step(&commands, at, &mut mutants)?;
            wrong_rule_name(&commands, at, &mut mutants)?;
            swapped_arguments(&commands, at, &mut mutants)?;
        }
    }
    Ok(mutants)
}

/// The proof up to, and not including, the last step and points evenly spread before it. None of these
/// ends on the `false` the whole proof ends on, as only the last step concludes it at the top.
fn cut_off(commands: &[Sexp<'_>], mutants: &mut Vec<Mutant>) -> Result<(), Why> {
    let last_step = commands.iter().rposition(|command| step_of(command).is_some());
    let Some(last_step) = last_step else {
        return Ok(());
    };
    let stride = (commands.len() / 8).max(1);
    let mut at = last_step;
    loop {
        mutants.push(Mutant {
            kind: Kind::CutOff,
            at,
            proof: write_all(commands.get(..at).unwrap_or_default())?,
        });
        let Some(earlier) = at.checked_sub(stride) else {
            return Ok(());
        };
        at = earlier;
    }
}

/// The proof without one fact or step that a later step names as a premise.
fn removed_fact(commands: &[Sexp<'_>], at: usize, command: &Sexp<'_>, mutants: &mut Vec<Mutant>) -> Result<(), Why> {
    let Some(name) = name_of(command) else {
        return Ok(());
    };
    if !used_later(commands, at, name) {
        return Ok(());
    }
    let mut kept = commands.to_vec();
    if at < kept.len() {
        kept.remove(at);
    }
    mutants.push(Mutant {
        kind: Kind::RemovedFact,
        at,
        proof: write_all(&kept)?,
    });
    Ok(())
}

/// The sorts a term's text shows.
enum Reads {
    Formula,
    Number,
}

/// What a term's head shows its sort to be. A bare name or a call shows nothing.
fn reads_as(term: &Sexp<'_>) -> Option<Reads> {
    let head = match term {
        Sexp::Word(word) => *word,
        Sexp::List(items) => items.first()?.word()?,
        Sexp::Quoted(_) => return None,
    };
    match head {
        "true" | "false" | "=" | "distinct" | "not" | "and" | "or" | "=>" | "xor" | "<" | "<=" | ">" | ">="
        | "forall" | "exists" => Some(Reads::Formula),
        "+" | "-" | "*" => Some(Reads::Number),
        word if word.parse::<i128>().is_ok() => Some(Reads::Number),
        _ => None,
    }
}

/// What the proof named this, if `define` gave it a name, or else the term itself.
fn defined<'p, 'a>(commands: &'p [Sexp<'a>], term: &'p Sexp<'a>) -> &'p Sexp<'a> {
    let Some(name) = term.word() else {
        return term;
    };
    let body = commands.iter().find_map(|command| match command.list() {
        Some([Sexp::Word("define"), Sexp::Word(defined), Sexp::List(params), body])
            if *defined == name && params.is_empty() =>
        {
            Some(body)
        }
        _ => None,
    });
    body.unwrap_or(term)
}

/// A term of the same sort that means something else, when its text shows the sort: a formula negated,
/// or a number with one added.
fn changed<'a>(commands: &[Sexp<'a>], term: &Sexp<'a>) -> Option<Sexp<'a>> {
    Some(match reads_as(defined(commands, term))? {
        Reads::Formula => Sexp::List(vec![Sexp::Word("not"), term.clone()]),
        Reads::Number => Sexp::List(vec![Sexp::Word("+"), term.clone(), Sexp::Word("1")]),
    })
}

/// One term changed. An equation keeps its shape and has one side changed, so a rule that rewrites reaches
/// its side condition: negating the whole would only be refused for not being an equation. A term whose
/// text shows no sort is negated, which is refused if it was no formula.
fn edited_item<'a>(commands: &[Sexp<'a>], term: &Sexp<'a>) -> Sexp<'a> {
    if let Some([equals @ Sexp::Word("="), left, right]) = defined(commands, term).list() {
        if let Some(right) = changed(commands, right) {
            return Sexp::List(vec![equals.clone(), left.clone(), right]);
        }
        if let Some(left) = changed(commands, left) {
            return Sexp::List(vec![equals.clone(), left, right.clone()]);
        }
    }
    changed(commands, term).unwrap_or_else(|| Sexp::List(vec![Sexp::Word("not"), term.clone()]))
}

/// A term a step was given, changed: a list has its first item changed.
fn edited_term<'a>(commands: &[Sexp<'a>], term: &Sexp<'a>) -> Sexp<'a> {
    if let Some([Sexp::Word("@list"), first, rest @ ..]) = term.list() {
        let mut list = vec![Sexp::Word("@list"), edited_item(commands, first)];
        list.extend_from_slice(rest);
        return Sexp::List(list);
    }
    edited_item(commands, term)
}

/// The proof with one command replaced.
fn with_replaced(commands: &[Sexp<'_>], at: usize, replacement: &Sexp<'_>) -> Result<String, Why> {
    let mut text = String::new();
    for (index, command) in commands.iter().enumerate() {
        let line = if index == at { replacement } else { command };
        write_sexp(line, &mut text, DepthLeft::of(RECURSION))?;
        text.push('\n');
    }
    Ok(text)
}

/// The proof with one step's meaning changed: a number it was given is moved by one, or a term it was
/// given is changed, or, if it was given nothing, its first premise is the step before instead. An
/// assumption won't do for that step: a proof that supposes what it just showed gets the same formula
/// from it, and is still a proof.
fn edited_step(commands: &[Sexp<'_>], at: usize, mutants: &mut Vec<Mutant>) -> Result<(), Why> {
    let Some(items) = commands.get(at).and_then(step_of) else {
        return Ok(());
    };
    let moved_number: String;
    let mut edited = items.to_vec();
    let arg_place = after_keyword(items, ":args");
    let premise_place = after_keyword(items, ":premises");
    let at_args = arg_place.and_then(|place| items.get(place)).and_then(Sexp::list);
    let at_premises = premise_place.and_then(|place| items.get(place)).and_then(Sexp::list);
    if let (Some(place), Some([first, rest @ ..])) = (arg_place, at_args) {
        let new_first = match first.word().map(str::parse::<i128>) {
            Some(Ok(number)) => {
                moved_number = number.saturating_add(1).to_string();
                Sexp::Word(&moved_number)
            }
            _ => edited_term(commands, first),
        };
        let mut args = vec![new_first];
        args.extend_from_slice(rest);
        if let Some(slot) = edited.get_mut(place) {
            *slot = Sexp::List(args);
        }
    } else if let (Some(place), Some(premises @ [_, rest @ ..])) = (premise_place, at_premises) {
        let is_premise = |name: &str| premises.iter().any(|premise| premise.word() == Some(name));
        let before = commands
            .iter()
            .take(at)
            .rev()
            .filter(|command| step_of(command).is_some())
            .find_map(name_of);
        let Some(before) = before.filter(|name| !is_premise(name)) else {
            return Ok(());
        };
        let mut new_premises = vec![Sexp::Word(before)];
        new_premises.extend_from_slice(rest);
        if let Some(slot) = edited.get_mut(place) {
            *slot = Sexp::List(new_premises);
        }
    } else {
        return Ok(());
    }
    mutants.push(Mutant {
        kind: Kind::EditedStep,
        at,
        proof: with_replaced(commands, at, &Sexp::List(edited))?,
    });
    Ok(())
}

/// The proof with one step citing a rule it did not use: first one no table has, then the next after its own among
/// the rules a solver's proof may name, the table's and those the translation writes out in it.
fn wrong_rule_name(commands: &[Sexp<'_>], at: usize, mutants: &mut Vec<Mutant>) -> Result<(), Why> {
    let Some(items) = commands.get(at).and_then(step_of) else {
        return Ok(());
    };
    let Some(place) = after_keyword(items, ":rule") else {
        return Ok(());
    };
    let rule = items.get(place).and_then(Sexp::word).unwrap_or_default();
    let names = solver_rule_names();
    let next = names
        .iter()
        .position(|name| *name == rule)
        .and_then(|own| names.get(own.saturating_add(1)).or(names.first()));
    let mut wrong_names = vec!["no_such_rule"];
    wrong_names.extend(next.copied());
    for wrong in wrong_names {
        let mut new_items = items.to_vec();
        if let Some(slot) = new_items.get_mut(place) {
            *slot = Sexp::Word(wrong);
        }
        mutants.push(Mutant {
            kind: Kind::WrongRuleName,
            at,
            proof: with_replaced(commands, at, &Sexp::List(new_items))?,
        });
    }
    Ok(())
}

/// The proof with a step's first two premises, or its first two arguments, the other way round, when
/// they differ.
fn swapped_arguments(commands: &[Sexp<'_>], at: usize, mutants: &mut Vec<Mutant>) -> Result<(), Why> {
    let Some(items) = commands.get(at).and_then(step_of) else {
        return Ok(());
    };
    for keyword in [":premises", ":args"] {
        let Some(place) = after_keyword(items, keyword) else {
            continue;
        };
        let Some(listed) = items.get(place).and_then(Sexp::list) else {
            continue;
        };
        let [first, second, rest @ ..] = listed else {
            continue;
        };
        if first == second {
            continue;
        }
        let mut swapped = vec![second.clone(), first.clone()];
        swapped.extend_from_slice(rest);
        let mut new_items = items.to_vec();
        if let Some(slot) = new_items.get_mut(place) {
            *slot = Sexp::List(swapped);
        }
        mutants.push(Mutant {
            kind: Kind::SwappedArguments,
            at,
            proof: with_replaced(commands, at, &Sexp::List(new_items))?,
        });
    }
    Ok(())
}
