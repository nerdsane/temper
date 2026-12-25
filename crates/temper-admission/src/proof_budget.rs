//! What proving an app may cost (B-04): one budget per rule and one per app, in each named solver's own
//! resource units and in proof-checker steps, and never a clock. Each solver is told what is left, so its
//! search stops there. A rule past its budget, or past what the app has left, gets no proof, and its verdict's
//! bounds name the budget it ran out of: a safety rule whose reads stay inside one actor is then runtime-enforced,
//! as every move checks it, and any other is rejected, as not yet proven or as needing coordination, which refuses
//! the app (`temper_check::checker::verdict`). The rules after it still get theirs, so one hard rule can't starve
//! the rest. The explorer's half of the budget is `temper_check::explorer::Budget`.
//!
//! cvc5 does not look at its count while it writes out a proof, so an answer reached inside a budget can
//! end past it. All it used is counted, and a proof that ran past is not taken, so no rule is proven past its
//! budget, and a proof that ran past did so by at most what it took to write it. Such a rule is judged as unproven,
//! as above.
//!
//! A proof is stored by its obligation's hash under the checker that accepted it, so a change re-proves
//! only the obligations it changed: the rest ask no solver. A stored proof is worth nothing until the
//! small checker accepts it again, which it does here, in this process. It is stored with what the solvers
//! spent on it, and that is charged again, so what fits is the app's own and not its history's: no app gets
//! in by trying again, or by growing a rule at a time, and what the store holds can save work and never
//! change an answer. An app pays for a proof's solvers once: a question it paid for already, as two rules asking one
//! joint question do, is charged only the checker's run again, since no solver runs for it. That rests on the checker reading a question as cvc5 and Z3 do, since a stored proof
//! asks neither, so the reader refuses what they could read otherwise (`checker::text`). Only admission's
//! program reads a file (S-VERIFY-07), so the store here is in memory, and its text is what the program
//! keeps beside its verdicts.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::string::ToString;

use temper_check::checker::text::{read_question, read_sexps};
use temper_check::checker::verdict::ProofOutcome;
use temper_check::checker::{Acceptance, Refusal, ThisChecker, Trace, Why, check_by};
use temper_check::obligation::lighter_question;
use temper_io::at_once;
use temper_ir::limits::{
    CHECKER_STEPS_PER_RULE, CHECKER_STEPS_WHOLE_APP, CVC5_UNITS_PER_RULE, CVC5_UNITS_PER_START, CVC5_UNITS_WHOLE_APP,
    Count, EXPLORED_STATES_PER_RULE, EXPLORED_STATES_WHOLE_APP, Z3_UNITS_PER_RULE, Z3_UNITS_PER_START,
    Z3_UNITS_WHOLE_APP,
};
use temper_step::terms::Terms;

use crate::solvers::{
    Answer, SecondOpinion, SolverFailure, Tools, ask_cvc5_counted, second_opinion_counted, translate,
};
use crate::store;

/// What an app may spend on proving, in the units B-04 names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProofBudget {
    pub cvc5_per_rule: Count,
    pub cvc5_per_app: Count,
    pub z3_per_rule: Count,
    pub z3_per_app: Count,
    pub steps_per_rule: Count,
    pub steps_per_app: Count,
}

/// How many rules an app's proof budget gives a whole rule's budget each: as many as the explorer's does, as the
/// largest of users' apps holds 47 (`EXPLORED_STATES_WHOLE_APP`). An app of more rules shares that many.
const RULES_AN_APP_COVERS: u64 = EXPLORED_STATES_WHOLE_APP.value().0 / EXPLORED_STATES_PER_RULE.value().0;

impl ProofBudget {
    /// The calibration's budgets: what one rule gets, and the least an app gets (`for_app_of`).
    pub const CALIBRATED: ProofBudget = ProofBudget {
        cvc5_per_rule: CVC5_UNITS_PER_RULE.value(),
        cvc5_per_app: CVC5_UNITS_WHOLE_APP.value(),
        z3_per_rule: Z3_UNITS_PER_RULE.value(),
        z3_per_app: Z3_UNITS_WHOLE_APP.value(),
        steps_per_rule: CHECKER_STEPS_PER_RULE.value(),
        steps_per_app: CHECKER_STEPS_WHOLE_APP.value(),
    };

    /// What an app of `rules` rules gets: a whole rule's budget for each, up to `RULES_AN_APP_COVERS`, and never less
    /// than this budget's per-app total. So an app whose rules all hold isn't refused for how many it has, and a rule
    /// still can't spend another's, as the per-rule budget stays.
    #[must_use]
    pub fn for_app_of(self, rules: usize) -> ProofBudget {
        let covered = u64::try_from(rules).unwrap_or(u64::MAX).min(RULES_AN_APP_COVERS);
        let total = |per_rule: Count, per_app: Count| Count(per_app.0.max(per_rule.0.saturating_mul(covered)));
        ProofBudget {
            cvc5_per_app: total(self.cvc5_per_rule, self.cvc5_per_app),
            z3_per_app: total(self.z3_per_rule, self.z3_per_app),
            steps_per_app: total(self.steps_per_rule, self.steps_per_app),
            ..self
        }
    }

    /// What one question that proves `rules` rules at once gets as a rule's budget: theirs together, as it does each
    /// one's work. What the app has left still bounds it.
    #[must_use]
    pub fn for_rules_at_once(self, rules: usize) -> ProofBudget {
        let times = |per_rule: Count| Count(per_rule.0.saturating_mul(u64::try_from(rules).unwrap_or(u64::MAX)));
        ProofBudget {
            cvc5_per_rule: times(self.cvc5_per_rule),
            z3_per_rule: times(self.z3_per_rule),
            steps_per_rule: times(self.steps_per_rule),
            ..self
        }
    }
}

/// Which budget ran out. A refusal names it, and its rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofBudgetKind {
    Cvc5UnitsPerRule,
    Cvc5UnitsPerApp,
    Z3UnitsPerRule,
    Z3UnitsPerApp,
    CheckerStepsPerRule,
    CheckerStepsPerApp,
}

impl fmt::Display for ProofBudgetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Cvc5UnitsPerRule => "cvc5 units per rule",
            Self::Cvc5UnitsPerApp => "cvc5 units per app",
            Self::Z3UnitsPerRule => "z3 units per rule",
            Self::Z3UnitsPerApp => "z3 units per app",
            Self::CheckerStepsPerRule => "proof-checker steps per rule",
            Self::CheckerStepsPerApp => "proof-checker steps per app",
        })
    }
}

/// What was spent, each start of a solver charged at its start charge, and a stored proof at what it cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spent {
    pub cvc5: u64,
    pub z3: u64,
    pub steps: u64,
}

/// One rule and the questions that prove it, each an obligation of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleQuestions {
    pub rule: String,
    pub questions: Vec<String>,
}

/// What the checker refused of a solver's proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedProof {
    pub refusal: Refusal,
    /// The rule of the step it refused, if a step of the proof is what it refused.
    pub proof_rule: Option<String>,
}

/// What became of proving one rule. It is accepted only if all its questions were.
#[derive(Debug, PartialEq, Eq)]
pub struct RuleProof {
    pub rule: String,
    pub outcome: ProofOutcome,
    pub spent: Spent,
    /// The budget it ran out of, if it did.
    pub ran_out: Option<ProofBudgetKind>,
    /// What the checker refused, if it refused.
    pub refused: Option<RefusedProof>,
}

/// What became of proving an app.
#[derive(Debug, PartialEq, Eq)]
pub struct AppProof {
    pub rules: Vec<RuleProof>,
    pub spent: Spent,
    /// How many questions went to a solver.
    pub asked: u64,
    /// How many questions a stored proof answered.
    pub reused: u64,
    /// The store keys of the proofs whose solvers' work this app has paid for.
    pub paid: BTreeSet<String>,
}

impl AppProof {
    /// The first rule that ran out of a budget, with that budget. Nothing on admission's path reads this: each such
    /// rule's verdict says what became of it, runtime-enforced inside one actor and rejected otherwise, as the
    /// module's head says.
    pub fn out_of_budget(&self) -> Option<(&str, ProofBudgetKind)> {
        self.rules
            .iter()
            .find_map(|rule| Some((rule.rule.as_str(), rule.ran_out?)))
    }
}

/// A proof, and what the solvers spent on it, their starts included.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stored {
    cvc5: u64,
    z3: u64,
    proof: String,
}

/// Proofs by obligation hash under the checker that accepted them, so a proof is reused only under that
/// checker. A solver is no part of the key: it only proposes, and its change voids no proof.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProofStore {
    proofs: BTreeMap<String, Stored>,
    /// The directory under `--store` that keeps proofs between admissions, one file each, if this store keeps them.
    kept_in: Option<String>,
    /// What that directory held of each key taken from it, so a proof is written only when it differs: never twice,
    /// and a held proof the checker refused gives way to the one found in its place.
    kept: BTreeMap<String, Stored>,
}

impl ProofStore {
    /// A store that keeps its proofs in this directory between admissions (S-VERIFY-03): a proof found once is
    /// reused by every later admission that asks its question, under the same checker, and is checked again by the
    /// small checker each time, so what the directory holds can save work and never pass a rule.
    pub fn kept_in(directory: &str) -> Self {
        Self {
            kept_in: Some(directory.to_owned()),
            ..Self::default()
        }
    }

    /// Takes from the directory the kept proof of each question these rules ask that this store does not hold yet.
    /// A file that is not there, can't be read, or holds another key's proof is no proof.
    fn take_kept(&mut self, rules: &[RuleQuestions], checker: ThisChecker) {
        let Some(directory) = self.kept_in.clone() else {
            return;
        };
        for question in rules.iter().flat_map(|rule| &rule.questions) {
            let Ok(read) = read_question(&mut Terms::new(), question) else {
                continue;
            };
            let key = Self::key(checker, &read.obligation.hex());
            if self.proofs.contains_key(&key) {
                continue;
            }
            let text = store::read_kept_proof(&directory, &key).unwrap_or_default();
            if let Some(stored) = Self::from_text(&text).proofs.remove(&key) {
                self.kept.insert(key.clone(), stored.clone());
                self.proofs.insert(key, stored);
            }
        }
    }

    /// Writes each proof the directory does not hold as it is, whole or not at all. A store that can't take one finds
    /// it again next time.
    fn keep_new(&mut self) {
        let Some(directory) = &self.kept_in else {
            return;
        };
        for (key, stored) in &self.proofs {
            if self.kept.get(key) == Some(stored) {
                continue;
            }
            let one = Self {
                proofs: BTreeMap::from([(key.clone(), stored.clone())]),
                ..Self::default()
            };
            if store::write_kept_proof(directory, key, &one.text()).is_ok() {
                self.kept.insert(key.clone(), stored.clone());
            }
        }
    }

    fn key(checker: ThisChecker, obligation: &str) -> String {
        let checker = checker.id();
        format!("{}-{}-{obligation}", checker.version, checker.table.hex())
    }

    /// What `text` wrote. Reading stops at what it can't read, since all that costs is work to do again.
    pub fn from_text(text: &str) -> Self {
        let mut proofs = BTreeMap::new();
        let mut lines = text.lines();
        while let Some(head) = lines.next() {
            let words: Vec<&str> = head.split(' ').collect();
            let ["proof", key, cvc5, z3, count] = words.as_slice() else {
                break;
            };
            let (Ok(cvc5), Ok(z3), Ok(count)) = (cvc5.parse(), z3.parse(), count.parse::<usize>()) else {
                break;
            };
            let body: Vec<&str> = lines.by_ref().take(count).collect();
            if body.len() != count {
                break;
            }
            let mut proof = body.join("\n");
            proof.push('\n');
            proofs.insert(key.to_string(), Stored { cvc5, z3, proof });
        }
        Self {
            proofs,
            ..Self::default()
        }
    }

    /// The store as text: for each proof, a line with its key, its costs and its length, and then its lines.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for (key, stored) in &self.proofs {
            let count = stored.proof.lines().count();
            text.push_str(&format!("proof {key} {} {} {count}\n", stored.cvc5, stored.z3));
            text.push_str(&stored.proof);
        }
        text
    }
}

/// How one question ended.
enum QuestionEnd {
    Outcome(ProofOutcome),
    /// The checker refused this proof.
    Refused(RefusedProof),
    RanOut(ProofBudgetKind),
}

/// How one run of the small checker ended.
enum CheckerEnd {
    Accepted(Acceptance),
    Refused(Refusal),
    RanOut(ProofBudgetKind),
}

/// The rule of the proof's command the checker refused, if that command is a step.
fn rule_of_command(proof: &str, command: usize) -> Option<String> {
    let commands = read_sexps(proof).ok()?;
    let items = commands.get(command)?.list()?;
    let mut items = items.iter();
    if items.next()?.word()? != "step" {
        return None;
    }
    items.next()?;
    items.next()?.word().map(ToString::to_string)
}

/// What a budget has left for this rule, and which budget that is: the lesser of the rule's and the app's.
fn left_of(
    per_rule: Count,
    rule_spent: u64,
    per_app: Count,
    app_spent: u64,
    kinds: (ProofBudgetKind, ProofBudgetKind),
) -> (u64, ProofBudgetKind) {
    let rule_left = per_rule.0.saturating_sub(rule_spent);
    let app_left = per_app.0.saturating_sub(app_spent);
    if app_left < rule_left {
        (app_left, kinds.1)
    } else {
        (rule_left, kinds.0)
    }
}

/// What the checker said of a stored proof, run before the walk over the rules got to it, and what that run spent.
struct Rechecked {
    said: Result<Acceptance, Refusal>,
    commands: u64,
}

/// One app being proved.
struct Prover<'a> {
    tools: &'a Tools,
    budget: &'a ProofBudget,
    store: &'a mut ProofStore,
    checker: ThisChecker,
    rechecked: BTreeMap<String, Rechecked>,
    rule: Spent,
    app: Spent,
    asked: u64,
    reused: u64,
    /// The keys it looked a stored proof up under, so that one proved on its own can tell what an earlier one stored.
    looked_up: Vec<String>,
    /// The keys of the proofs whose solvers' work the app has paid for.
    paid: BTreeSet<String>,
}

/// A stored proof the checker must accept again, for a question of this app.
struct ToRecheck<'a> {
    key: String,
    question: &'a str,
    proof: &'a str,
}

/// Runs the checker on the stored proofs these rules have, at once on every core, and says what it said of each. The
/// walk over the rules still charges each as it comes to it, so this saves time and changes no answer and no charge: a
/// proof is a function of its question and its text, and the walk replays what a budget would have done to its run.
/// It runs no more of them than the app's whole budget of steps could.
fn recheck_stored(
    rules: &[RuleQuestions],
    store: &ProofStore,
    budget: &ProofBudget,
    checker: ThisChecker,
) -> BTreeMap<String, Rechecked> {
    let mut wanted: Vec<ToRecheck<'_>> = Vec::new();
    let mut known = std::collections::BTreeSet::new();
    let mut lines: u64 = 0;
    for question in rules.iter().flat_map(|rule| &rule.questions) {
        let Ok(read) = read_question(&mut Terms::new(), question) else {
            continue;
        };
        let key = ProofStore::key(checker, &read.obligation.hex());
        let Some(stored) = store.proofs.get(&key) else {
            continue;
        };
        lines = lines.saturating_add(u64::try_from(stored.proof.lines().count()).unwrap_or(u64::MAX));
        if lines > budget.steps_per_app.0 {
            break;
        }
        if known.insert(key.clone()) {
            wanted.push(ToRecheck {
                key,
                question,
                proof: &stored.proof,
            });
        }
    }
    let most = Count(budget.steps_per_rule.0.min(budget.steps_per_app.0));
    let said = at_once(&wanted, |one| {
        let mut trace = Trace::default();
        let said = check_by(checker, one.question, one.proof, &[], &mut trace, most);
        Rechecked {
            said,
            commands: trace.commands_run,
        }
    });
    wanted
        .into_iter()
        .zip(said)
        // A run that stopped on its budget says only that this one did. The walk runs it again, under what it has left.
        .filter(|(_, run)| {
            !matches!(
                run.said,
                Err(Refusal {
                    why: Why::StepsPastBudget,
                    ..
                })
            )
        })
        .map(|(one, run)| (one.key, run))
        .collect()
}

impl Prover<'_> {
    fn spend(&mut self, add: Spent) {
        for spent in [&mut self.rule, &mut self.app] {
            spent.cvc5 = spent.cvc5.saturating_add(add.cvc5);
            spent.z3 = spent.z3.saturating_add(add.z3);
            spent.steps = spent.steps.saturating_add(add.steps);
        }
    }

    fn cvc5_left(&self) -> (u64, ProofBudgetKind) {
        left_of(
            self.budget.cvc5_per_rule,
            self.rule.cvc5,
            self.budget.cvc5_per_app,
            self.app.cvc5,
            (ProofBudgetKind::Cvc5UnitsPerRule, ProofBudgetKind::Cvc5UnitsPerApp),
        )
    }

    fn z3_left(&self) -> (u64, ProofBudgetKind) {
        left_of(
            self.budget.z3_per_rule,
            self.rule.z3,
            self.budget.z3_per_app,
            self.app.z3,
            (ProofBudgetKind::Z3UnitsPerRule, ProofBudgetKind::Z3UnitsPerApp),
        )
    }

    fn steps_left(&self) -> (u64, ProofBudgetKind) {
        left_of(
            self.budget.steps_per_rule,
            self.rule.steps,
            self.budget.steps_per_app,
            self.app.steps,
            (
                ProofBudgetKind::CheckerStepsPerRule,
                ProofBudgetKind::CheckerStepsPerApp,
            ),
        )
    }

    /// What the checker says of a stored proof: what it said already if it ran, as a budget would have left that run.
    fn run_stored(&mut self, key: &str, question: &str, proof: &str) -> CheckerEnd {
        let Some(run) = self.rechecked.remove(key) else {
            return self.run_checker(question, proof);
        };
        let (left, kind) = self.steps_left();
        if run.commands > left {
            // Under this budget it would have stopped before the command past what's left, having spent that.
            self.spend(Spent {
                steps: left,
                ..Spent::default()
            });
            return CheckerEnd::RanOut(kind);
        }
        self.spend(Spent {
            steps: run.commands,
            ..Spent::default()
        });
        match run.said {
            Ok(acceptance) => CheckerEnd::Accepted(acceptance),
            Err(refusal) => CheckerEnd::Refused(refusal),
        }
    }

    fn run_checker(&mut self, question: &str, proof: &str) -> CheckerEnd {
        let (left, kind) = self.steps_left();
        let mut trace = Trace::default();
        let result = check_by(self.checker, question, proof, &[], &mut trace, Count(left));
        self.spend(Spent {
            steps: trace.commands_run,
            ..Spent::default()
        });
        match result {
            Ok(acceptance) => CheckerEnd::Accepted(acceptance),
            Err(Refusal {
                why: Why::StepsPastBudget,
                ..
            }) => CheckerEnd::RanOut(kind),
            Err(refusal) => CheckerEnd::Refused(refusal),
        }
    }

    /// Asks Z3 about what the checker accepted. Its counterexample means no proof counts, and its having no
    /// answer is no objection, unless what stopped it was the budget.
    fn second_opinion(&mut self, question: &str) -> Result<Option<QuestionEnd>, SolverFailure> {
        let (left, kind) = self.z3_left();
        let start = Z3_UNITS_PER_START.value().0;
        if left <= start {
            return Ok(Some(QuestionEnd::RanOut(kind)));
        }
        let most = left.saturating_sub(start);
        let (opinion, used) = second_opinion_counted(self.tools, question, Count(most))?;
        self.spend(Spent {
            z3: start.saturating_add(used.0),
            ..Spent::default()
        });
        if used.0 > most || (opinion == SecondOpinion::NoAnswer && used.0 == most) {
            return Ok(Some(QuestionEnd::RanOut(kind)));
        }
        Ok(match opinion {
            SecondOpinion::Counterexample => Some(QuestionEnd::Outcome(ProofOutcome::CheckerRefused)),
            SecondOpinion::Agrees | SecondOpinion::NoAnswer => None,
        })
    }

    fn question(&mut self, question: &str) -> Result<QuestionEnd, SolverFailure> {
        let mut terms = Terms::new();
        let Ok(read) = read_question(&mut terms, question) else {
            return Ok(QuestionEnd::Outcome(ProofOutcome::Unsupported));
        };
        let obligation = read.obligation;
        let hash = obligation.hex();
        let accepted = |acceptance: Acceptance| {
            QuestionEnd::Outcome(match acceptance.token_for(obligation) {
                Some(token) => ProofOutcome::Accepted(token),
                None => ProofOutcome::CheckerRefused,
            })
        };
        // A stored proof the checker no longer accepts is as good as none.
        let key = ProofStore::key(self.checker, &hash);
        self.looked_up.push(key.clone());
        if let Some(stored) = self.store.proofs.get(&key).cloned() {
            let (cvc5, z3) = if self.paid.contains(&key) {
                (0, 0)
            } else {
                (stored.cvc5, stored.z3)
            };
            let (cvc5_left, cvc5_kind) = self.cvc5_left();
            if cvc5 > cvc5_left {
                return Ok(QuestionEnd::RanOut(cvc5_kind));
            }
            let (z3_left, z3_kind) = self.z3_left();
            if z3 > z3_left {
                return Ok(QuestionEnd::RanOut(z3_kind));
            }
            match self.run_stored(&key, question, &stored.proof) {
                CheckerEnd::Accepted(acceptance) => {
                    self.reused = self.reused.saturating_add(1);
                    self.spend(Spent { cvc5, z3, steps: 0 });
                    self.paid.insert(key);
                    return Ok(accepted(acceptance));
                }
                CheckerEnd::RanOut(kind) => return Ok(QuestionEnd::RanOut(kind)),
                CheckerEnd::Refused(_) => {}
            }
        }
        let (left, kind) = self.cvc5_left();
        let start = CVC5_UNITS_PER_START.value().0;
        if left <= start {
            return Ok(QuestionEnd::RanOut(kind));
        }
        let most = left.saturating_sub(start);
        self.asked = self.asked.saturating_add(1);
        let (answer, used) = ask_cvc5_counted(self.tools, question, Count(most))?;
        let cvc5 = start.saturating_add(used.0);
        self.spend(Spent {
            cvc5,
            ..Spent::default()
        });
        if used.0 > most {
            return Ok(QuestionEnd::RanOut(kind));
        }
        let proof = match answer {
            Answer::Unsat { proof } => proof,
            Answer::Sat => return Ok(QuestionEnd::Outcome(ProofOutcome::SolverFoundAModel)),
            Answer::Unknown => return Ok(QuestionEnd::Outcome(ProofOutcome::SolverSaidUnknown)),
            Answer::BudgetExhausted => return Ok(QuestionEnd::RanOut(kind)),
        };
        let translated = match translate(&proof, &hash) {
            Ok(translated) => translated,
            Err(why) => {
                return Ok(QuestionEnd::Refused(RefusedProof {
                    refusal: Refusal { command: 0, why },
                    proof_rule: None,
                }));
            }
        };
        match self.run_checker(question, &translated) {
            CheckerEnd::RanOut(kind) => Ok(QuestionEnd::RanOut(kind)),
            CheckerEnd::Refused(refusal) => Ok(QuestionEnd::Refused(RefusedProof {
                refusal,
                proof_rule: rule_of_command(&translated, refusal.command),
            })),
            CheckerEnd::Accepted(acceptance) => {
                let z3_before = self.app.z3;
                if let Some(end) = self.second_opinion(question)? {
                    return Ok(end);
                }
                let stored = Stored {
                    cvc5,
                    z3: self.app.z3.saturating_sub(z3_before),
                    proof: translated,
                };
                self.paid.insert(key.clone());
                self.store.proofs.insert(key, stored);
                Ok(accepted(acceptance))
            }
        }
    }
}

/// Proves every rule of an app, each with the budget a rule has and with what is left of the app's.
pub fn prove_app(
    tools: &Tools,
    rules: &[RuleQuestions],
    budget: &ProofBudget,
    store: &mut ProofStore,
) -> Result<AppProof, SolverFailure> {
    prove_app_on(tools, rules, budget, store, false)
}

/// `prove_app`, with each rule first proved on its own, side by side on this machine's threads (`temper_io::at_once`), from what
/// the store held, when `side_by_side` says so. Then each is
/// taken smallest question first, as `prove_app` takes them: one whose share of what was left of the app's budgets was still all
/// a rule may spend, and that looked up no proof the store held or a rule before it stored, asked and was told just what it
/// would have been, so it keeps what it found. Any other is proved again, in its place. So each verdict is the one `prove_app`
/// gives on one thread.
pub fn prove_app_on(
    tools: &Tools,
    rules: &[RuleQuestions],
    budget: &ProofBudget,
    store: &mut ProofStore,
    side_by_side: bool,
) -> Result<AppProof, SolverFailure> {
    prove_app_paid(tools, rules, budget, store, BTreeSet::new(), side_by_side)
}

/// `prove_app_on` for an app that already paid for the proofs `paid` names, as its joint and chained passes have; what
/// it returns holds those too.
pub(crate) fn prove_app_paid(
    tools: &Tools,
    rules: &[RuleQuestions],
    budget: &ProofBudget,
    store: &mut ProofStore,
    paid: BTreeSet<String>,
    side_by_side: bool,
) -> Result<AppProof, SolverFailure> {
    let checker = ThisChecker::worked_out();
    store.take_kept(rules, checker);
    let rechecked = recheck_stored(rules, store, budget, checker);
    let ahead = if side_by_side {
        let alone = Alone {
            tools,
            budget,
            snapshot: store,
            checker,
        };
        at_once(rules, |rule| alone.prove(rule))
    } else {
        Vec::new()
    };
    let snapshot = store.clone();
    let mut prover = Prover {
        tools,
        budget,
        store,
        checker,
        rechecked,
        rule: Spent::default(),
        app: Spent::default(),
        asked: 0,
        reused: 0,
        looked_up: Vec::new(),
        paid,
    };
    let mut stored_since: BTreeSet<String> = BTreeSet::new();
    let mut proved: Vec<Option<RuleProof>> = rules.iter().map(|_| None).collect();
    let mut ahead: Vec<Option<Result<ProvedAlone, SolverFailure>>> = ahead.into_iter().map(Some).collect();
    // The rules taken smallest question first, each verdict back in its rule's place. cvc5 spends roughly a unit per
    // question byte (`prove_rule`), so an app's budget goes first to the rules that cost it least, and a rule it can't
    // prove takes only what the smaller ones left, never their share.
    let mut order: Vec<usize> = (0..rules.len()).collect();
    order.sort_by_key(|&at| {
        rules
            .get(at)
            .map_or(0, |rule| rule.questions.iter().map(String::len).sum::<usize>())
    });
    for at in order {
        let (Some(rule), Some(place)) = (rules.get(at), proved.get_mut(at)) else {
            continue;
        };
        let room = |per_app: Count, per_rule: Count, before: u64| per_app.0.saturating_sub(before) >= per_rule.0;
        let fits = room(budget.cvc5_per_app, budget.cvc5_per_rule, prover.app.cvc5)
            && room(budget.z3_per_app, budget.z3_per_rule, prover.app.z3)
            && room(budget.steps_per_app, budget.steps_per_rule, prover.app.steps);
        let kept = match ahead.get_mut(at).and_then(Option::take) {
            Some(Ok(one))
                if fits
                    && one
                        .looked_up
                        .iter()
                        .all(|key| !stored_since.contains(key) && !snapshot.proofs.contains_key(key)) =>
            {
                Some(one)
            }
            Some(_) | None => None,
        };
        if let Some(one) = kept {
            prover.app = Spent {
                cvc5: prover.app.cvc5.saturating_add(one.proof.spent.cvc5),
                z3: prover.app.z3.saturating_add(one.proof.spent.z3),
                steps: prover.app.steps.saturating_add(one.proof.spent.steps),
            };
            prover.asked = prover.asked.saturating_add(one.asked);
            prover.reused = prover.reused.saturating_add(one.reused);
            for (key, stored) in one.stored {
                stored_since.insert(key.clone());
                prover.paid.insert(key.clone());
                prover.store.proofs.insert(key, stored);
            }
            *place = Some(one.proof);
        } else {
            let before: BTreeSet<String> = prover.store.proofs.keys().cloned().collect();
            *place = Some(prover.prove_rule(rule)?);
            for key in prover.store.proofs.keys() {
                if !before.contains(key) {
                    stored_since.insert(key.clone());
                }
            }
        }
    }
    let (spent, asked, reused, paid) = (prover.app, prover.asked, prover.reused, prover.paid);
    store.keep_new();
    Ok(AppProof {
        rules: proved.into_iter().flatten().collect(),
        spent,
        asked,
        reused,
        paid,
    })
}

/// One rule proved on its own, from what the store held, with what it stored and looked up.
struct ProvedAlone {
    proof: RuleProof,
    asked: u64,
    reused: u64,
    looked_up: Vec<String>,
    stored: Vec<(String, Stored)>,
}

/// Each rule of an app, proved on its own.
struct Alone<'a> {
    tools: &'a Tools,
    budget: &'a ProofBudget,
    snapshot: &'a ProofStore,
    checker: ThisChecker,
}

impl Alone<'_> {
    fn prove(&self, rule: &RuleQuestions) -> Result<ProvedAlone, SolverFailure> {
        let mut store = self.snapshot.clone();
        let mut prover = Prover {
            tools: self.tools,
            budget: self.budget,
            store: &mut store,
            checker: self.checker,
            rechecked: BTreeMap::new(),
            rule: Spent::default(),
            app: Spent::default(),
            asked: 0,
            reused: 0,
            looked_up: Vec::new(),
            // A rule kept from here looked up no key the store held, and every key the app paid for is in it.
            paid: BTreeSet::new(),
        };
        let proof = prover.prove_rule(rule)?;
        let (asked, reused, looked_up) = (prover.asked, prover.reused, prover.looked_up);
        let stored = store
            .proofs
            .into_iter()
            .filter(|(key, _)| !self.snapshot.proofs.contains_key(key))
            .collect();
        Ok(ProvedAlone {
            proof,
            asked,
            reused,
            looked_up,
            stored,
        })
    }
}

impl Prover<'_> {
    /// One rule's questions, in order, under what is left of its budget and the app's.
    fn prove_rule(&mut self, rule: &RuleQuestions) -> Result<RuleProof, SolverFailure> {
        self.rule = Spent::default();
        let mut outcome = ProofOutcome::NotTried;
        let mut ran_out = None;
        let mut refused = None;
        for question in &rule.questions {
            // A lighter question first: it only drops conjuncts, so its proof proves this one. Anything else it ends
            // in says nothing of this question, which is asked whole, unless the budget ran out. It is asked only where
            // it drops more bytes than a start costs units: cvc5 spends roughly a unit per question byte (0.7 to 1.6
            // on one app), so a lighter question that drops less cannot pay for the start it adds when it fails.
            let worth_asking = |lighter: &String| {
                u64::try_from(question.len().saturating_sub(lighter.len()))
                    .is_ok_and(|dropped| dropped > CVC5_UNITS_PER_START.value().0)
            };
            if let Some(lighter) = lighter_question(question).filter(worth_asking) {
                match self.question(&lighter)? {
                    QuestionEnd::Outcome(accepted @ ProofOutcome::Accepted(_)) => {
                        outcome = accepted;
                        continue;
                    }
                    QuestionEnd::RanOut(kind) => {
                        outcome = ProofOutcome::BudgetExhausted;
                        ran_out = Some(kind);
                        break;
                    }
                    QuestionEnd::Outcome(_) | QuestionEnd::Refused(_) => {}
                }
            }
            match self.question(question)? {
                QuestionEnd::Outcome(accepted @ ProofOutcome::Accepted(_)) => outcome = accepted,
                QuestionEnd::Outcome(other) => {
                    outcome = other;
                    break;
                }
                QuestionEnd::Refused(proof) => {
                    outcome = ProofOutcome::CheckerRefused;
                    refused = Some(proof);
                    break;
                }
                QuestionEnd::RanOut(kind) => {
                    outcome = ProofOutcome::BudgetExhausted;
                    ran_out = Some(kind);
                    break;
                }
            }
        }
        Ok(RuleProof {
            rule: rule.rule.clone(),
            outcome,
            spent: self.rule,
            ran_out,
            refused,
        })
    }
}
