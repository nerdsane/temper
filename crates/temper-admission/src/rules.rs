//! The install gate's second step: a verdict for every rule (S-VERIFY-03, S-VERIFY-04), in SPEC's order. The
//! explorer goes first over the one step, for a concrete run if a rule is false. Then a solver writes a proof and
//! the one small checker judges it. A rule's verdict is `verdict_of`'s, on what those really gave, and it says
//! proven, runtime-enforced or rejected and never more. A rule that runs out of a budget says which, and a proof
//! is reused only for the same obligation hash, under the same checker (`proof_budget`).
//!
//! The first path calls [`judge_rules`] with an app the loader took.

use std::collections::BTreeSet;
use std::string::ToString;

use temper_check::checker::basis::{Basis, EvidenceDoesNotFit, issue};
use temper_check::checker::table::this_checker;
use temper_check::checker::verdict::{Assumes, Exploration, Facts, ProofOutcome, RefusedAs, RuleKind, Verdict};
use temper_check::explorer::report::{Ending, Report};
use temper_check::explorer::{AppReport, Budget, explore_app};
use temper_check::obligation::{Asking, NoQuestion, obligations_of, reach_of};
use temper_ir::kinds::App;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::verdict_record::{RuleOutcome, RuleVerdict};

use crate::explore_app::{AppMove, AppOnTheStep};
use crate::proof_budget::{ProofBudget, ProofStore, RefusedProof, RuleQuestions, Spent, prove_app};
use crate::solvers::{SolverFailure, Tools};

/// What became of one rule, with the numbers behind its verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleJudgement {
    pub verdict: RuleVerdict,
    /// How its search ended: its first line, as the report prints it.
    pub search_said: String,
    /// The deepest level the search finished.
    pub depth: u64,
    /// The states it stored.
    pub states: u64,
    /// The moves it tried, each assignment of an input counting as one.
    pub tried: u64,
    /// The budget it ran out of, of either engine, if it did.
    pub ran_out: Option<String>,
    /// What its proof spent.
    pub spent: Spent,
    /// Why it was never asked, if it wasn't.
    pub not_asked: Option<String>,
    /// What the checker refused in a solver's proof of it.
    pub refused: Option<RefusedProof>,
}

/// What the second step made of an app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesJudged {
    pub rules: Vec<RuleJudgement>,
    /// Each search of sends no rule's search holds, as (what it covers, how it ended).
    pub sends: Vec<(String, String)>,
    /// Stored states over every search.
    pub states: u64,
    /// Explored states over every search, which is what the budget counts.
    pub explored: u64,
    pub spent: Spent,
    pub asked: u64,
    pub reused: u64,
    /// What refuses the bundle whatever its rules: a run that does not replay, or a send that is refused.
    pub defect: Option<String>,
    /// Each run where a journal-only send is refused, with its sentence, which refuses nothing and goes on the policy
    /// sheet (S-POLICY-08).
    pub refused_sends: Vec<String>,
}

/// Why the step could not run, which counts as failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepFailed {
    Solver(SolverFailure),
    EvidenceDoesNotFit,
}

impl From<SolverFailure> for StepFailed {
    fn from(failure: SolverFailure) -> Self {
        Self::Solver(failure)
    }
}

impl From<EvidenceDoesNotFit> for StepFailed {
    fn from(_: EvidenceDoesNotFit) -> Self {
        Self::EvidenceDoesNotFit
    }
}

fn outcome_of(verdict: Verdict) -> RuleOutcome {
    match verdict {
        Verdict::Proven => RuleOutcome::Proven,
        Verdict::RuntimeEnforced => RuleOutcome::RuntimeEnforced,
        Verdict::Rejected(RefusedAs::False) => RuleOutcome::RejectedFalse,
        Verdict::Rejected(RefusedAs::NeedsCoordination) => RuleOutcome::RejectedNeedsCoordination,
        Verdict::Rejected(RefusedAs::NotYetProven) => RuleOutcome::RejectedNotYetProven,
    }
}

/// What a search says, for a verdict. A search gives no verdict, and the only way it is reported is how far it got.
/// A rule about the policy reads no record, so no search says anything of it, and it is run-time-enforced by nothing:
/// it counts as a search that did not finish, so it can't read as held by a check it has none of.
fn exploration_of_rule<M>(rule: &Rule, ending: &Ending<M>) -> Exploration {
    if matches!(rule.form, RuleForm::Policy { .. }) {
        return Exploration::DidNotFinish;
    }
    exploration_of(ending)
}

fn exploration_of<M>(ending: &Ending<M>) -> Exploration {
    match ending {
        Ending::Broken(_) | Ending::NeverAnswered(_) | Ending::SendRefused(_) => Exploration::FoundARun,
        Ending::Exhausted | Ending::HitDepthBound => Exploration::NoRunWithinItsBounds,
        Ending::RanOutOfBudget(_) | Ending::AssignmentsPastBudget { .. } | Ending::CheckerDefect(_) => {
            Exploration::DidNotFinish
        }
    }
}

fn no_question_text(why: NoQuestion) -> &'static str {
    match why {
        NoQuestion::LivenessHasNoOutlineLowering => "a liveness rule has no question yet",
        NoQuestion::PolicyIsReadByItsOwnCheck => "a rule about the policy is its own check's, which is not joined yet",
        NoQuestion::ReadsWhatHasNoForm => "it reads what the proof language has no form for",
        NoQuestion::StepCouldNotRun => "the step could not run over solver terms",
    }
}

fn kind_of(rule: &Rule) -> RuleKind {
    match rule.form {
        RuleForm::Liveness { .. } => RuleKind::Liveness,
        RuleForm::SingleRecord { .. }
        | RuleForm::CrossRecord { .. }
        | RuleForm::Step { .. }
        | RuleForm::Policy { .. } => RuleKind::Safety,
    }
}

/// A search's first line, with no line's end in it.
fn said_by(report: &Report<AppMove>) -> String {
    report.ending_line()
}

/// Each run on which a journal-only send was refused, once however many searches saw it, with its sentence.
fn journal_only_runs(report: &AppReport<AppMove>) -> Vec<String> {
    let mut runs = BTreeSet::new();
    for searched in report.rules.iter().chain(&report.sends) {
        for refused in &searched.refused_sends {
            if let Some(sentence) = &refused.journal_only {
                runs.insert(format!("{sentence}: {:?}", refused.run.moves));
            }
        }
    }
    runs.into_iter().collect()
}

/// The explorer on every rule, over the one step, under what is left of the app's budget.
pub fn explore_rules(app: &App, budget: &Budget) -> AppReport<AppMove> {
    explore_app(&AppOnTheStep::new(app.clone()), budget)
}

/// The rules of an app, by name, as questions, each with its reason where it has none.
pub fn questions_of(app: &App, asking: Asking) -> Vec<(RuleQuestions, Option<NoQuestion>)> {
    let mut all = Vec::new();
    for obligation in obligations_of(app, asking) {
        let (questions, why) = match obligation.questions {
            Ok(questions) => (questions, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        all.push((
            RuleQuestions {
                rule: obligation.rule.as_str().to_string(),
                questions,
            },
            why,
        ));
    }
    all
}

/// One verdict for every rule of an app the loader took, from nothing but the app, the pinned tools and what the
/// store holds, which only ever saves work. Budgets are what the gate holds every app to.
pub fn judge_rules(app: &App, tools: &Tools, store: &mut ProofStore) -> Result<RulesJudged, StepFailed> {
    judge_rules_under(app, tools, store, &Budget::CALIBRATED, &ProofBudget::CALIBRATED)
}

/// The same under these budgets, which only a measurement names otherwise.
pub fn judge_rules_under(
    app: &App,
    tools: &Tools,
    store: &mut ProofStore,
    exploring: &Budget,
    proving: &ProofBudget,
) -> Result<RulesJudged, StepFailed> {
    let report = explore_rules(app, exploring);
    let mut defect = None;
    for searched in report.rules.iter().chain(&report.sends) {
        if matches!(searched.ending, Ending::CheckerDefect(_)) {
            defect = Some(format!("a checker defect: {}", said_by(searched)));
        }
    }
    let mut sends = Vec::new();
    for searched in &report.sends {
        sends.push((searched.rule.clone().unwrap_or_default(), said_by(searched)));
        if matches!(searched.ending, Ending::SendRefused(_)) {
            defect = Some(said_by(searched));
        }
    }
    let refused_sends = journal_only_runs(&report);

    // Only what the search left open goes to a solver: a run settles a rule, and a search that ran out of its
    // budget leaves nothing a proof can admit.
    let questions = questions_of(app, Asking::OnePerRule);
    let mut asked_of: Vec<RuleQuestions> = Vec::new();
    for ((question, why), searched) in questions.iter().zip(&report.rules) {
        let is_open = matches!(exploration_of(&searched.ending), Exploration::NoRunWithinItsBounds);
        if is_open && why.is_none() {
            asked_of.push(question.clone());
        }
    }
    let proved = prove_app(tools, &asked_of, proving, store)?;
    let mut proofs = proved.rules.into_iter();
    let (mut next_proof, solver) = (proofs.next(), String::new());

    let mut rules = Vec::new();
    for ((rule, (question, why)), searched) in app.rules.iter().zip(&questions).zip(&report.rules) {
        let exploration = exploration_of_rule(rule, &searched.ending);
        let proof_of_this = match &next_proof {
            Some(proof) if proof.rule == question.rule => {
                let mut taken = None;
                core::mem::swap(&mut next_proof, &mut taken);
                next_proof = proofs.next();
                taken
            }
            Some(_) | None => None,
        };
        let not_asked = match (why, &exploration) {
            (_, Exploration::FoundARun) => Some("the search found a run".to_string()),
            (_, Exploration::DidNotFinish) => Some("the search ran out of its budget".to_string()),
            (Some(why), Exploration::NoRunWithinItsBounds) => Some(no_question_text(*why).to_string()),
            (None, Exploration::NoRunWithinItsBounds) => None,
        };
        let (outcome, spent, proof_ran_out, refused) = match proof_of_this {
            Some(proof) => (
                proof.outcome,
                proof.spent,
                proof.ran_out.map(|kind| kind.to_string()),
                proof.refused,
            ),
            None => {
                let outcome = if why.is_some() {
                    ProofOutcome::Unsupported
                } else {
                    ProofOutcome::NotTried
                };
                (outcome, Spent::default(), None, None)
            }
        };
        let facts = Facts {
            kind: kind_of(rule),
            reach: reach_of(app, rule),
            exploration,
            proof: outcome,
            assumes: Assumes::OnlyWhatTheKernelDoes,
        };
        let basis = Basis::today(solver.clone(), this_checker(), Vec::new(), Vec::new());
        let run = matches!(facts.exploration, Exploration::FoundARun).then(|| said_by(searched));
        let refusal = refused.as_ref().map(|refused| refused.refusal);
        let issued = issue(facts, basis, run, refusal)?;
        let ran_out = match searched.out_of_budget() {
            Some(kind) => Some(kind.to_string()),
            None => proof_ran_out,
        };
        rules.push(RuleJudgement {
            verdict: RuleVerdict {
                rule: question.rule.clone(),
                outcome: outcome_of(issued.verdict()),
            },
            search_said: said_by(searched),
            depth: searched.depth_reached,
            states: searched.states,
            tried: searched.tried,
            ran_out,
            spent,
            not_asked,
            refused,
        });
    }
    let explored = report
        .rules
        .iter()
        .chain(&report.sends)
        .map(Report::spent)
        .fold(0, u64::saturating_add);
    Ok(RulesJudged {
        rules,
        sends,
        states: report.states,
        explored,
        spent: proved.spent,
        asked: proved.asked,
        reused: proved.reused,
        defect,
        refused_sends,
    })
}
