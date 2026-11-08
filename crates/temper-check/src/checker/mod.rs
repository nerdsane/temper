//! The small proof checker, the only judge of a proof (S-VERIFY-03).
//!
//! A question states facts, and a proof shows they can't all hold, so whatever was negated into them is
//! proved. A solver's proof, translated by untrusted code, and an agent's proof are the same thing here:
//! text in the one proof language, worth nothing until `check` accepts it. A proof's lines are in the
//! comment under this one.
//!
//! A step's rule is a row of `table.rs`, or the step is refused. Its conclusion is what the rule computes,
//! and if the step states one too they must be the same term. A scope's steps can't be named after it
//! closes. A proof counts when it ends on `false` with no scope open, and it names the question it proves
//! by hash, so it can't be taken for another's or restate what it proves: the statement comes from the
//! question, and nothing in a proof can add a fact to it.
//!
//! An argument is a term, a `(list ...)` of terms, or `(hash <hex>)` naming a lemma: a question a proof
//! of which this checker has accepted in this run. A stored proof goes through `check` again when it is
//! loaded, and so becomes one of these.

// A proof's lines:
//
// (proves <the question's hash>)
// (let @t1 <term>)                     ; a name for a term, for this proof
// (assume @p1 <term>)                  ; must be one of the question's facts, as it stands
// (suppose @p2 <term>)                 ; opens a scope: the term holds until it closes
// (step @p3 <rule> (<premises>) (<arguments>) [<conclusion>])
// (discharge @p4 @p3)                  ; closes the scope: (=> supposed concluded)

mod apply;
mod arith;
pub mod basis;
pub use temper_ir::hash;
pub mod schema;
pub mod table;
pub mod text;
pub mod verdict;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::limits::{Count, DepthLeft, RECURSION};
use temper_step::terms::{BOOL, FALSE, TermError, TermId, Terms};

use apply::{Context, apply_computed};
use hash::Hash;
use schema::apply_schema;
use table::{CheckerId, Form, row_named, this_checker};
use text::{Sexp, TermReader, read_question, read_sexps};
use verdict::{ProofAccepted, RunEnd, accept};

/// Why a proof was refused. These hold no text from what was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The text is not in the language.
    Malformed,
    /// A sort, an operator or a command the language does not have, or a name no declaration gave.
    Unsupported,
    /// A question tried to declare a word the language reserves.
    ReservedName,
    /// A term that can't exist.
    Term(TermError),
    /// The proof names another question.
    ObligationDiffers,
    /// An `assume` of what is not one of the question's facts.
    AssumptionNotInQuestion,
    /// A rule the table does not have.
    UnknownRule,
    /// A premise that names no step visible here.
    UnknownStep,
    /// One name given twice among what is visible.
    RepeatedName,
    /// Premises of the wrong number or shape for the rule.
    PremisesDoNotFit,
    /// Arguments of the wrong number or shape for the rule.
    ArgumentsDoNotFit,
    /// What the rule requires does not hold.
    SideConditionFails,
    /// The step states a conclusion the rule does not give.
    ConclusionDiffers,
    /// A lemma not accepted in this run, or not by this checker.
    LemmaNotHeld,
    /// A `discharge` with no scope open.
    NoScopeOpen,
    /// A number past what the checker's arithmetic holds.
    NumberTooLarge,
    /// The proof ended without reaching `false` at the top, or with a scope open.
    NoRefutation,
    /// A shape that a row's matching did not find. A rule says which of its parts this means.
    DoesNotMatch,
    /// Went past a limit, a depth limit included.
    Limit(LimitReached),
    /// The proof has more commands than its budget holds, so the rest were not run (B-04).
    StepsPastBudget,
}

impl From<TermError> for Why {
    fn from(error: TermError) -> Self {
        Self::Term(error)
    }
}

impl From<LimitReached> for Why {
    fn from(reached: LimitReached) -> Self {
        Self::Limit(reached)
    }
}

/// A refused proof: the command that failed, counted from the first, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub command: usize,
    pub why: Why,
}

/// What a rule's argument is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    Term(TermId),
    List(Vec<TermId>),
    /// A lemma's question, by the text of its hash.
    Named(String),
}

/// A proof `check` accepted: the only way to hold the token `verdict` asks for. It names what it proves
/// and which checker said so.
#[derive(Debug, PartialEq, Eq)]
pub struct Acceptance {
    token: ProofAccepted,
    obligation: Hash,
    checker: CheckerId,
}

impl Acceptance {
    /// The hash of the question this proves.
    pub fn obligation(&self) -> Hash {
        self.obligation
    }

    /// The checker that accepted it.
    pub fn checker(&self) -> CheckerId {
        self.checker
    }

    /// The token a verdict asks for, if this is a proof of this obligation and by this checker. Any
    /// other proof is no proof of it, whatever the checker said of that one.
    pub fn token_for(self, obligation: Hash) -> Option<ProofAccepted> {
        (self.obligation == obligation && self.checker == this_checker()).then_some(self.token)
    }

    /// This acceptance as another checker would hold it, for a gate to show it then counts for nothing:
    /// no token and no lemma. It can only take an acceptance away, so it forges nothing.
    pub fn as_another_checkers(self) -> Acceptance {
        Acceptance {
            checker: CheckerId {
                version: "another checker",
                ..self.checker
            },
            ..self
        }
    }
}

/// A lemma a proof may cite: a question, with what the checker said of a proof of it.
pub struct Lemma<'a> {
    pub question: &'a str,
    pub accepted: &'a Acceptance,
}

/// One rule applied in a proof.
pub struct TracedStep {
    pub rule: &'static str,
    pub premises: Vec<TermId>,
    pub conclusion: TermId,
}

/// What a proof's run did, for a gate that re-judges its steps with no trust in this code: the rules it
/// applied, and the arena its terms are in.
#[derive(Default)]
pub struct Trace {
    pub terms: Terms,
    pub steps: Vec<TracedStep>,
    /// The proof's commands it ran, which is what B-04 counts as proof-checker steps.
    pub commands_run: u64,
}

/// Checks a proof of a question, in a fresh arena. This is the only judge.
pub fn check(question: &str, proof: &str, lemmas: &[Lemma<'_>]) -> Result<Acceptance, Refusal> {
    check_traced(question, proof, lemmas, &mut Trace::default())
}

/// `check`, also saying what it did. What is in `trace` when it refuses is what it had got to.
pub fn check_traced(
    question: &str,
    proof: &str,
    lemmas: &[Lemma<'_>],
    trace: &mut Trace,
) -> Result<Acceptance, Refusal> {
    check_within(question, proof, lemmas, trace, Count(u64::MAX))
}

/// `check_traced`, stopping before the command past `most_steps` (B-04). This runs in the caller's process
/// and starts nothing, and what it spent is `trace.commands_run`.
pub fn check_within(
    question: &str,
    proof: &str,
    lemmas: &[Lemma<'_>],
    trace: &mut Trace,
    most_steps: Count,
) -> Result<Acceptance, Refusal> {
    let at_start = |why: Why| Refusal { command: 0, why };
    let terms = &mut trace.terms;
    let read = read_question(terms, question).map_err(at_start)?;
    let commands = read_sexps(proof).map_err(at_start)?;
    let mut run = Run {
        terms,
        facts: read.facts.iter().copied().collect(),
        names: BTreeMap::new(),
        visible: BTreeMap::new(),
        scopes: Vec::new(),
        last_at_top: None,
        lemma_facts: BTreeMap::new(),
        lemmas,
        steps: &mut trace.steps,
    };
    let [first, rest @ ..] = commands.as_slice() else {
        return Err(at_start(Why::NoRefutation));
    };
    let names_this_obligation = match first.list() {
        Some([Sexp::Word("proves"), Sexp::Word(hash)]) => *hash == read.obligation.hex(),
        _ => return Err(at_start(Why::Malformed)),
    };
    if !names_this_obligation {
        return Err(at_start(Why::ObligationDiffers));
    }
    for (index, command) in rest.iter().enumerate() {
        let command_number = index.saturating_add(1);
        if trace.commands_run >= most_steps.0 {
            return Err(Refusal {
                command: command_number,
                why: Why::StepsPastBudget,
            });
        }
        trace.commands_run = trace.commands_run.saturating_add(1);
        run.command(command).map_err(|why| Refusal {
            command: command_number,
            why,
        })?;
    }
    let end = RunEnd {
        names_this_obligation,
        no_scope_open: run.scopes.is_empty(),
        ends_on_false: run.last_at_top == Some(FALSE),
    };
    let token = accept(&end).ok_or(Refusal {
        command: commands.len(),
        why: Why::NoRefutation,
    })?;
    Ok(Acceptance {
        token,
        obligation: read.obligation,
        checker: this_checker(),
    })
}

struct Scope<'t> {
    assumption: TermId,
    /// The step names visible only until this scope closes.
    names: Vec<&'t str>,
}

/// One proof being checked.
struct Run<'t, 'l> {
    terms: &'l mut Terms,
    facts: BTreeSet<TermId>,
    /// What `let` named.
    names: BTreeMap<String, TermId>,
    /// What each visible step concluded.
    visible: BTreeMap<&'t str, TermId>,
    scopes: Vec<Scope<'t>>,
    /// The last conclusion reached outside any scope.
    last_at_top: Option<TermId>,
    lemma_facts: BTreeMap<String, Vec<TermId>>,
    lemmas: &'l [Lemma<'l>],
    steps: &'l mut Vec<TracedStep>,
}

impl<'t> Run<'t, '_> {
    fn command(&mut self, command: &Sexp<'t>) -> Result<(), Why> {
        match command.list().ok_or(Why::Malformed)? {
            [Sexp::Word("let"), Sexp::Word(name), term] => {
                let term = self.term(term)?;
                if self.names.insert((*name).to_string(), term).is_some() {
                    return Err(Why::RepeatedName);
                }
                Ok(())
            }
            [Sexp::Word("assume"), Sexp::Word(name), fact] => {
                let fact = self.term(fact)?;
                if !self.facts.contains(&fact) {
                    return Err(Why::AssumptionNotInQuestion);
                }
                self.conclude(name, fact)
            }
            [Sexp::Word("suppose"), Sexp::Word(name), supposed] => {
                let supposed = self.term(supposed)?;
                if self.terms.sort_of(supposed)? != BOOL {
                    return Err(Why::Term(TermError::IllSorted));
                }
                self.scopes.push(Scope {
                    assumption: supposed,
                    names: Vec::new(),
                });
                self.conclude(name, supposed)
            }
            [
                Sexp::Word("step"),
                Sexp::Word(name),
                Sexp::Word(rule),
                Sexp::List(premises),
                Sexp::List(args),
            ] => {
                let concluded = self.rule_conclusion(rule, premises, args)?;
                self.conclude(name, concluded)
            }
            [
                Sexp::Word("step"),
                Sexp::Word(name),
                Sexp::Word(rule),
                Sexp::List(premises),
                Sexp::List(args),
                stated,
            ] => {
                let concluded = self.rule_conclusion(rule, premises, args)?;
                if self.term(stated)? != concluded {
                    return Err(Why::ConclusionDiffers);
                }
                self.conclude(name, concluded)
            }
            [Sexp::Word("discharge"), Sexp::Word(name), Sexp::Word(premise)] => self.discharge(name, premise),
            _ => Err(Why::Malformed),
        }
    }

    fn term(&mut self, sexp: &Sexp<'_>) -> Result<TermId, Why> {
        let mut reader = TermReader {
            terms: self.terms,
            lets: &self.names,
            in_question: false,
        };
        reader.read(sexp, &mut Vec::new(), DepthLeft::of(RECURSION))
    }

    /// Records a step's conclusion under its name, in the innermost scope open.
    fn conclude(&mut self, name: &'t str, concluded: TermId) -> Result<(), Why> {
        if self.visible.insert(name, concluded).is_some() {
            return Err(Why::RepeatedName);
        }
        match self.scopes.last_mut() {
            Some(scope) => scope.names.push(name),
            None => self.last_at_top = Some(concluded),
        }
        Ok(())
    }

    /// Closes the innermost scope. What it held is gone, and what it showed is now conditional.
    fn discharge(&mut self, name: &'t str, premise: &str) -> Result<(), Why> {
        let concluded = *self.visible.get(premise).ok_or(Why::UnknownStep)?;
        let scope = self.scopes.pop().ok_or(Why::NoScopeOpen)?;
        for gone in &scope.names {
            self.visible.remove(gone);
        }
        let implication = self.terms.op(
            temper_step::terms::Op::Implies,
            alloc::vec![scope.assumption, concluded],
        )?;
        self.conclude(name, implication)
    }

    fn rule_conclusion(&mut self, rule: &str, premises: &[Sexp<'_>], args: &[Sexp<'_>]) -> Result<TermId, Why> {
        let row = row_named(rule).ok_or(Why::UnknownRule)?;
        let mut given_premises = Vec::new();
        for premise in premises {
            let premise = premise.word().ok_or(Why::Malformed)?;
            given_premises.push(*self.visible.get(premise).ok_or(Why::UnknownStep)?);
        }
        let mut given_args = Vec::new();
        for arg in args {
            given_args.push(self.argument(arg)?);
        }
        let concluded = match row.form {
            Form::Schema {
                vars,
                premises,
                args,
                conclusion,
            } => apply_schema(
                self.terms,
                vars,
                premises,
                args,
                conclusion,
                &given_premises,
                &given_args,
            )?,
            Form::Computed { rule, .. } => {
                let open: Vec<TermId> = self.scopes.iter().map(|scope| scope.assumption).collect();
                let context = Context {
                    open_assumptions: &open,
                    lemmas: &self.lemma_facts,
                };
                apply_computed(self.terms, rule, &given_premises, &given_args, &context)?
            }
        };
        // `reordering` and `chain_m_resolution` return their argument, of any sort. What is no formula
        // is no conclusion, as Lean's checker has it.
        if self.terms.sort_of(concluded)? != BOOL {
            return Err(Why::Term(TermError::IllSorted));
        }
        self.steps.push(TracedStep {
            rule: row.name,
            premises: given_premises,
            conclusion: concluded,
        });
        Ok(concluded)
    }

    fn argument(&mut self, arg: &Sexp<'_>) -> Result<Arg, Why> {
        match arg.list() {
            Some([Sexp::Word("list"), items @ ..]) => {
                let mut read = Vec::new();
                for item in items {
                    read.push(self.term(item)?);
                }
                Ok(Arg::List(read))
            }
            Some([Sexp::Word("hash"), Sexp::Word(hash)]) => {
                self.hold_lemma(hash)?;
                Ok(Arg::Named((*hash).to_string()))
            }
            _ => Ok(Arg::Term(self.term(arg)?)),
        }
    }

    /// Reads a cited lemma's question into this arena. It counts only if this checker accepted a proof
    /// of exactly this question in this run, and a declaration it can't share with this question refuses
    /// it, so it can't be read as being about something else.
    fn hold_lemma(&mut self, hash: &str) -> Result<(), Why> {
        if self.lemma_facts.contains_key(hash) {
            return Ok(());
        }
        let lemma = self
            .lemmas
            .iter()
            .find(|lemma| lemma.accepted.obligation.hex() == hash)
            .ok_or(Why::LemmaNotHeld)?;
        let read = read_question(self.terms, lemma.question).map_err(|_| Why::LemmaNotHeld)?;
        if read.obligation != lemma.accepted.obligation || lemma.accepted.checker != this_checker() {
            return Err(Why::LemmaNotHeld);
        }
        self.lemma_facts.insert(hash.to_string(), read.facts);
        Ok(())
    }
}
