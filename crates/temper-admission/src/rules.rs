//! The install checks' second step: a verdict for every rule (S-VERIFY-03, S-VERIFY-04), in SPEC's order. The
//! explorer goes first over the one step, for a concrete run if a rule is false. Then a solver writes a proof and
//! the one small checker judges it. A rule's verdict is `verdict_of`'s, on what those really gave, and it says
//! proven, runtime-enforced or rejected and never more. A rule that runs out of a budget says which, and a proof
//! is reused only for the same obligation hash, under the same checker (`proof_budget`).
//!
//! The first path calls [`judge_rules`] with an app the loader took.

use std::string::ToString;

use temper_check::checker::basis::{Basis, issue};
use temper_check::checker::table::this_checker;
use temper_check::checker::verdict::{Assumes, Exploration, Facts, ProofOutcome, RefusedAs, Verdict};
use temper_check::explorer::report::{Ending, Report};
use temper_check::explorer::{AppReport, Budget, explore_app};
use temper_check::obligation::{Asking, NoQuestion, kind_of, obligations_of, reach_of};
use temper_ir::kinds::App;
use temper_ir::kinds::principal::Cause;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::verdict_record::{RuleOutcome, RuleVerdict};

use crate::explore_app::{AppMove, AppOnTheStep};
use crate::proof_budget::{ProofBudget, ProofStore, RefusedProof, RuleQuestions, Spent, prove_app_on};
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
    /// What would fix it, if it was rejected.
    pub fix: Option<&'static str>,
    /// The one record's type its search follows, for a record's liveness rule: a state that holds two is read as
    /// answered, so a run two make is beyond what it searched (S-VERIFY-04's bound, printed).
    pub follows: Option<String>,
}

/// What the second step made of an app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesJudged {
    pub rules: Vec<RuleJudgement>,
    /// Each search of sends no rule's search holds, as (what it covers, how it ended and to what bounds).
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
        Ending::RanOutOfBudget(_) | Ending::AssignmentsPastBudget { .. } => Exploration::StoppedOnABudget,
        Ending::CheckerDefect(_) => Exploration::DidNotFinish,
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

/// What fixes a rule whose search found a send its receiver refuses, where the send names no path for a refusal. A
/// message or a make may be given one; an intent has none, so only a guard is open to it. A refused send's run always
/// ends on its delivery (`refuse_send` is the `Deliver` arm's).
const MESSAGE_FIX: &str = "its search found a message or a make its receiver refuses, where it names no path for a \
    refusal: guard the move that sends it, or give it a path for a refusal";
const GUARD_FIX: &str = "its search found an intent its receiver refuses, and an intent has no path for a refusal: \
    guard the move that asks for it";

/// The fix for a run that ends on this refused send, by what the send is.
fn send_fix(run: &[AppMove]) -> &'static str {
    match run.last() {
        Some(AppMove::Deliver { row, .. }) if row.cause == Cause::Message => MESSAGE_FIX,
        Some(_) | None => GUARD_FIX,
    }
}

/// A search's first line, with no line's end in it.
fn said_by(report: &Report<AppMove>) -> String {
    report.ending_line()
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
/// store holds, which only ever saves work. Budgets are what the install checks hold every app to.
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
    let mut span = temper_io::telemetry::begin("admission.explore");
    let report = explore_rules(app, exploring);
    temper_io::telemetry::count(&mut span, "temper.states", report.states);
    drop(span);
    let mut defect = None;
    for searched in report.rules.iter().chain(&report.sends) {
        if matches!(searched.ending, Ending::CheckerDefect(_)) {
            defect = Some(format!("a checker defect: {}", said_by(searched)));
        }
    }
    let mut sends = Vec::new();
    for searched in &report.sends {
        // As the vacuity step's line of a search does: how it ended, how far it went and the bounds it searched to.
        let printed = format!("{searched}");
        let said: Vec<&str> = printed.lines().map(str::trim).collect();
        sends.push((searched.rule.clone().unwrap_or_default(), said.join("; ")));
        if matches!(searched.ending, Ending::SendRefused(_)) {
            defect = Some(said_by(searched));
        }
    }

    // A run settles a rule, and goes to no solver. All else goes to one, a search that stopped on a budget too: it says
    // nothing of the rule, and the checker's acceptance stands for any number of records, however far it got.
    let questions = questions_of(app, Asking::OnePerRule);
    let mut asked_of: Vec<RuleQuestions> = Vec::new();
    for ((question, why), searched) in questions.iter().zip(&report.rules) {
        let is_open = matches!(
            exploration_of(&searched.ending),
            Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget
        );
        if is_open && why.is_none() {
            asked_of.push(question.clone());
        }
    }
    // Each rule's proof on its own thread, and the app's budgets taken in the rules' order after, so the verdicts are
    // the ones one thread gives (`prove_app_on`).
    let mut span = temper_io::telemetry::begin("admission.prove");
    temper_io::telemetry::count(
        &mut span,
        "temper.rules_asked",
        u64::try_from(asked_of.len()).unwrap_or(u64::MAX),
    );
    let proved = prove_app_on(tools, &asked_of, proving, store, true);
    if proved.is_err() {
        temper_io::telemetry::failed(&mut span);
    }
    drop(span);
    let proved = proved?;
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
            (_, Exploration::DidNotFinish) => Some("no search says anything of it".to_string()),
            (Some(why), Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget) => {
                Some(no_question_text(*why).to_string())
            }
            (None, Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget) => None,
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
            // Not read from the question: it is what every question asked today assumes, and nothing here computes it.
            // A record's liveness rule is asked that what it leads to holds at once wherever its condition does, which
            // assumes nothing of what the kernel does, and any other liveness rule is asked nothing (`obligations_of`),
            // so the checker's clause on a proven liveness rule holds only as far as that does. A question that asks of
            // a fair step, or of someone acting, must set this from what it asks.
            assumes: Assumes::OnlyWhatTheKernelDoes,
        };
        let basis = Basis::today(solver.clone(), this_checker(), Vec::new(), Vec::new());
        let run = matches!(facts.exploration, Exploration::FoundARun).then(|| said_by(searched));
        let refusal = refused.as_ref().map(|refused| refused.refusal);
        let issued = issue(facts, basis, run, refusal).map_err(|_| StepFailed::EvidenceDoesNotFit)?;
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
            // A run that ends on a send its receiver refuses shows the send's claim false, so the fix is the send's.
            fix: if let Ending::SendRefused(run) = &searched.ending {
                Some(send_fix(&run.moves))
            } else {
                issued.suggested_fix()
            },
            follows: match &rule.form {
                RuleForm::RecordLiveness { record, .. } => Some(record.as_str().to_string()),
                RuleForm::SingleRecord { .. }
                | RuleForm::CrossRecord { .. }
                | RuleForm::Liveness { .. }
                | RuleForm::Step { .. }
                | RuleForm::Policy { .. } => None,
            },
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
    })
}
