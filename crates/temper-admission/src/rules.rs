//! The install checks' second step: a verdict for every rule (S-VERIFY-03, S-VERIFY-04), in SPEC's order. The
//! explorer goes first over the one step, for a concrete run if a rule is false. Then a solver writes a proof and
//! the one small checker judges it. A rule's verdict is `verdict_of`'s, on what those really gave, and it says
//! proven, runtime-enforced or rejected and never more. A rule that runs out of a budget says which, and a proof
//! is reused only for the same obligation hash, under the same checker (`proof_budget`).
//!
//! The first path calls [`judge_rules`] with an app the loader took.

use std::string::ToString;

use temper_check::checker::basis::{Basis, KernelFact, issue};
use temper_check::checker::table::this_checker;
use temper_check::checker::verdict::{Assumes, Exploration, Facts, ProofOutcome, RefusedAs, Verdict};
use temper_check::explorer::report::{Ending, Report};
use temper_check::explorer::{AppReport, Budget, explore_app};
use temper_check::obligation::{
    Asking, DroppedCondition, Gap, NoQuestion, dropped_conditions_of, kind_of, obligations_of, progress_obligations_of,
    reach_of,
};
use temper_ir::kinds::App;
use temper_ir::kinds::expr::{Expr, ManyOp};
use temper_ir::kinds::principal::Cause;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::limits::Count;
use temper_ir::values::Name;
use temper_ir::verdict_record::{RuleOutcome, RuleVerdict};

use crate::explore_app::{AppMove, AppOnTheStep};
use crate::proof_budget::{
    AppProof, ProofBudget, ProofStore, RefusedProof, RuleProof, RuleQuestions, Spent, prove_app_on, prove_app_paid,
};
use crate::solvers::{SolverFailure, Tools};
use crate::witness::{Witnessed, run_breaking};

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
    /// The construct the proof language has no form for that sent it to run time unasked, when that is why, or that a
    /// move its question reads left a condition out over, when it was asked and not proven: the record's bounds name it
    /// (`gate::bounds_of`), so no rule is runtime-enforced in silence.
    pub platform_gap: Option<PlatformGap>,
    /// What the checker refused in a solver's proof of it.
    pub refused: Option<RefusedProof>,
    /// What would fix it, if it was rejected.
    pub fix: Option<&'static str>,
    /// The one record's type its search follows, for a record's liveness rule: a state that holds two is read as
    /// answered, so a run two make is beyond what it searched (S-VERIFY-04's bound, printed).
    pub follows: Option<String>,
    /// What a proof of it leaves out, printed with its bounds where it has a proof the checker accepted.
    pub rests_on: Option<&'static str>,
    /// What its proof assumes the kernel does, which its basis names.
    pub kernel_facts: Vec<KernelFact>,
}

/// What a proof of a rule about the policy leaves out: it is over the authorizer's statements, and a request past the authorizer's
/// limits on one request is refused whatever they say.
const AUTHORIZER_LIMITS: &str = "its proof is over the authorizer's statements: a request past the authorizer's limits on one request's \
    values, depth and work is refused as an engine error, which no statement decides";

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
/// unless the checker accepted its proof, it counts as a search that did not finish, so it can't read as held by a check
/// it has none of. With its proof accepted it counts as its search ended, which found no run, as none can.
///
/// So does a rule whose search never took a step: one that could not list an action's inputs, or ran out of its budget
/// before it tried a move, looked at nothing and says nothing, so unless its proof was accepted it can't read as a
/// search that found no run either, and run-time-enforced by that (an app explored 0 states for each of its 16
/// rules, and 8 mutants that broke one were admitted so). Its question is
/// still asked, as a proof holds for any number of records however far the search got.
fn exploration_of_rule<M>(rule: &Rule, searched: &Report<M>, proof: &ProofOutcome) -> Exploration {
    let accepted = matches!(proof, ProofOutcome::Accepted(_));
    if matches!(rule.form, RuleForm::Policy { .. }) && !accepted {
        return Exploration::DidNotFinish;
    }
    let stepped = searched.states > 0 || searched.tried > 0;
    let never_stepped = match &searched.ending {
        Ending::AssignmentsPastBudget { .. } => true,
        Ending::RanOutOfBudget(_) => !stepped,
        Ending::Broken(_)
        | Ending::NeverAnswered(_)
        | Ending::SendRefused(_)
        | Ending::Exhausted
        | Ending::HitDepthBound
        | Ending::CheckerDefect(_) => false,
    };
    if never_stepped && !accepted {
        return Exploration::DidNotFinish;
    }
    exploration_of(&searched.ending)
}

fn exploration_of<M>(ending: &Ending<M>) -> Exploration {
    match ending {
        Ending::Broken(_) | Ending::NeverAnswered(_) | Ending::SendRefused(_) => Exploration::FoundARun,
        Ending::Exhausted | Ending::HitDepthBound => Exploration::NoRunWithinItsBounds,
        Ending::RanOutOfBudget(_) | Ending::AssignmentsPastBudget { .. } => Exploration::StoppedOnABudget,
        Ending::CheckerDefect(_) => Exploration::DidNotFinish,
    }
}

/// Why a rule has no question. A construct the proof language has no form for is named, as `platform_gap: <name>`, so
/// whoever reads the receipt knows which construct sent the rule to run time, and doesn't write around it in the dark.
fn no_question_text(why: NoQuestion) -> String {
    match why {
        NoQuestion::LivenessHasNoOutlineLowering => "a liveness rule has no question yet".to_string(),
        NoQuestion::PolicyIsReadByItsOwnCheck => {
            "a rule about the policy is its own check's, which is not joined yet".to_string()
        }
        NoQuestion::ReadsWhatHasNoForm => "it reads what the proof language has no form for".to_string(),
        NoQuestion::Untranslatable(gap) => PlatformGap::Reads(gap).said(),
        NoQuestion::StepCouldNotRun => "the step could not run over solver terms".to_string(),
    }
}

/// A construct the proof language has no form for, by how it touched a rule: the rule reads it, and so has no
/// question, or a move the rule's question reads left a condition out over it, and so the question let the move go
/// through without that condition. The second says no more than that: not that the condition is why no proof stood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformGap {
    Reads(Gap),
    DroppedBy { action: Name, gap: Gap },
}

impl PlatformGap {
    /// As a receipt says it, `platform_gap: <name>: ` first.
    pub fn said(&self) -> String {
        match self {
            PlatformGap::Reads(gap) => format!(
                "platform_gap: {}: it reads {}, which the proof language has no form for yet",
                gap.name(),
                gap.what()
            ),
            PlatformGap::DroppedBy { action, gap } => format!(
                "platform_gap: {}: move {} dropped a condition reading {}, which the proof language has no form for yet",
                gap.name(),
                action.as_str(),
                gap.what()
            ),
        }
    }
}

/// The first move whose condition was left out among the moves a rule's question reads (`questions_of_rule`): of a
/// single record's rule or a step's, those that write its record; of a record's liveness rule, its record's own; of a
/// rule across records, every one. A policy's rule reads no move, and a liveness rule has no question.
fn dropped_for(rule: &Rule, dropped: &[DroppedCondition]) -> Option<PlatformGap> {
    let read = |one: &&DroppedCondition| match &rule.form {
        RuleForm::SingleRecord { record, .. } | RuleForm::Step { record, .. } => one.written.contains(record),
        RuleForm::RecordLiveness { record, .. } => one.record == *record,
        RuleForm::CrossRecord { .. } => true,
        RuleForm::Liveness { .. } | RuleForm::Policy { .. } => false,
    };
    dropped.iter().find(read).map(|one| PlatformGap::DroppedBy {
        action: one.action.clone(),
        gap: one.gap,
    })
}

/// The construct a rule reads that the proof language has no form for, when that is why it has no question.
fn gap_of(why: NoQuestion) -> Option<PlatformGap> {
    match why {
        NoQuestion::Untranslatable(gap) => Some(PlatformGap::Reads(gap)),
        NoQuestion::LivenessHasNoOutlineLowering
        | NoQuestion::PolicyIsReadByItsOwnCheck
        | NoQuestion::ReadsWhatHasNoForm
        | NoQuestion::StepCouldNotRun => None,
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
    // A rule's proof budget for each of the app's rules (`ProofBudget::for_app_of`).
    let proving = &proving.for_app_of(app.rules.len());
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
    let dropped = dropped_conditions_of(app);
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
    // Each rule's proof on its own thread, and the app's budgets taken smallest question first after, so the verdicts
    // are the ones one thread gives (`prove_app_on`).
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
    let mut proved = proved?;
    joint_proofs(app, &mut proved, tools, proving, store)?;
    let mut chained = chained_proofs(app, &report, &proved, tools, proving, store)?;
    // The rules a second search runs for, counted before any runs, so each takes an even share of what is left: whether a
    // rule's proof was accepted is its chain's outcome where the chain proved it, and its own otherwise, as below.
    let mut waiting = report
        .rules
        .iter()
        .zip(&questions)
        .filter(|(searched, (question, _))| {
            let accepted_in = |proofs: &[RuleProof]| {
                proofs
                    .iter()
                    .find(|proof| proof.rule == question.rule)
                    .map(|proof| matches!(proof.outcome, ProofOutcome::Accepted(_)))
            };
            let accepted = accepted_in(&chained.rules)
                .or_else(|| accepted_in(&proved.rules))
                .unwrap_or(false);
            searched_again(searched, accepted)
        })
        .count();
    let mut proofs = proved.rules.into_iter();
    let (mut next_proof, solver) = (proofs.next(), String::new());

    let mut rules = Vec::new();
    // What the first searches left of the app's budget, for the second searches of rules they stopped on (S-VERIFY-04).
    let mut left = report
        .rules
        .iter()
        .chain(&report.sends)
        .map(Report::spent)
        .fold(exploring.states_per_app.0, u64::saturating_sub);
    // Each second search takes an even share of what is left, so the first rules stopped on never spend all of it.
    for (at, ((rule, (question, why)), searched)) in app.rules.iter().zip(&questions).zip(&report.rules).enumerate() {
        let proof_of_this = match &next_proof {
            Some(proof) if proof.rule == question.rule => {
                let mut taken = None;
                core::mem::swap(&mut next_proof, &mut taken);
                next_proof = proofs.next();
                taken
            }
            Some(_) | None => None,
        };
        let (not_asked, platform_gap) = match (why, &exploration_of(&searched.ending)) {
            (_, Exploration::FoundARun) => (Some("the search found a run".to_string()), None),
            (_, Exploration::DidNotFinish) => (Some("no search says anything of it".to_string()), None),
            (Some(why), Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget) => {
                (Some(no_question_text(*why)), gap_of(*why))
            }
            (None, Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget) => (None, None),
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
        // A record's liveness rule the chain proved stands on that proof, and on the kernel fact it assumes.
        let chain_of_this = chained
            .rules
            .iter()
            .position(|proof| proof.rule == question.rule)
            .map(|at| chained.rules.remove(at));
        let (outcome, spent, proof_ran_out, refused, (not_asked, platform_gap), kernel_facts) = match chain_of_this {
            Some(chain) => (
                chain.outcome,
                added(spent, chain.spent),
                None,
                None,
                (None, None),
                vec![KernelFact::DueTimerFiresOrGiveUpIsJournaled],
            ),
            None => (
                outcome,
                spent,
                proof_ran_out,
                refused,
                (not_asked, platform_gap),
                Vec::new(),
            ),
        };
        // A rule whose search stopped on an action past the budget or ran out of its budget, with no proof accepted, is
        // searched again, past the budget and toward a run the solver plans (`witness::run_breaking`): only a run that
        // replays, a send refused or a checker defect takes the first's place.
        let Witnessed {
            found: second,
            furthest,
            units,
        } = if searched_again(searched, matches!(outcome, ProofOutcome::Accepted(_))) {
            let share = left
                .checked_div(u64::try_from(waiting).unwrap_or(u64::MAX))
                .unwrap_or(left);
            let mut its = share;
            let allowance = proving.z3_per_rule.0.saturating_sub(spent.z3);
            let second = run_breaking(app, at, searched, (tools, allowance), (exploring, &mut its));
            left = left.saturating_sub(share.saturating_sub(its));
            waiting = waiting.saturating_sub(1);
            second
        } else {
            Witnessed {
                found: None,
                furthest: None,
                units: 0,
            }
        };
        let spent = Spent {
            z3: spent.z3.saturating_add(units),
            ..spent
        };
        if let Some(found) = &second
            && matches!(found.ending, Ending::CheckerDefect(_))
        {
            defect = Some(format!("a checker defect: {}", said_by(found)));
        }
        let searched = second.as_ref().unwrap_or(searched);
        // How far the search went, for the line: where the second found nothing, its search that went furthest, which
        // leaves the verdict as the first's.
        let shown = second.as_ref().or(furthest.as_ref()).unwrap_or(searched);
        // A search past the budget that reached a state past its start and found nothing stopped on a budget, as a whole
        // search does that runs out of it: each covers part of its bounds, and neither says no run is within them. One
        // whose every move was refused at its start looked at no more than a search that never stepped, and reads as
        // that one.
        let exploration = match (&second, &furthest) {
            (None, Some(further)) if further.states > 1 && !matches!(rule.form, RuleForm::Policy { .. }) => {
                Exploration::StoppedOnABudget
            }
            (Some(_) | None, _) => exploration_of_rule(rule, searched, &outcome),
        };
        let (not_asked, platform_gap) = match (&second, &exploration) {
            (Some(_), Exploration::FoundARun) => (Some("a second search found a run".to_string()), None),
            (Some(_) | None, _) => (not_asked, platform_gap),
        };
        // A rule asked, with no run found and no proof that stood, whose question let a move go through without a
        // condition the proof language has no form for, says so: it is not sent to run time in silence.
        let asked_and_open = why.is_none()
            && matches!(
                exploration,
                Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget
            )
            && !matches!(outcome, ProofOutcome::Accepted(_));
        let platform_gap = match platform_gap {
            Some(read) => Some(read),
            None if asked_and_open => dropped_for(rule, &dropped),
            None => None,
        };
        let facts = Facts {
            kind: kind_of(rule),
            reach: reach_of(app, rule),
            exploration,
            proof: outcome,
            // Not read from the question: it is what every question asked today assumes, and nothing here computes it.
            // A record's liveness rule is asked that what it leads to holds at once wherever its condition does, which
            // assumes nothing of what the kernel does, or else that the status timers of its record carry it along a
            // chain of stages, which assumes only that a due timer fires or its give-up is journaled, and its basis
            // names that fact (`kernel_facts`). Any other liveness rule is asked nothing (`obligations_of`), so the
            // checker's clause on a proven liveness rule holds only as far as those do. A question that asks of
            // someone acting must set this from what it asks.
            assumes: Assumes::OnlyWhatTheKernelDoes,
        };
        let basis = Basis::today(solver.clone(), this_checker(), kernel_facts.clone(), Vec::new());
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
            search_said: match (&second, &furthest) {
                (Some(_), _) => format!("{} (a second search past the budget)", said_by(searched)),
                (None, Some(further)) => format!(
                    "{}; {} (a second search past the budget, which found no run)",
                    said_by(searched),
                    said_by(further)
                ),
                (None, None) => said_by(searched),
            },
            depth: shown.depth_reached,
            states: shown.states,
            tried: shown.tried,
            ran_out,
            spent,
            not_asked,
            platform_gap,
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
            rests_on: (matches!(rule.form, RuleForm::Policy { .. }) && issued.verdict() == Verdict::Proven)
                .then_some(AUTHORIZER_LIMITS),
            kernel_facts,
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
        spent: added(proved.spent, chained.spent),
        asked: proved.asked.saturating_add(chained.asked),
        reused: proved.reused.saturating_add(chained.reused),
        defect,
    })
}

/// Whether a rule's first search is followed by the witness pass (`run_breaking`): it stopped on an action past the
/// budget, which a run breaks whatever its proof says, or it ran out of its budget and the rule's proof was not
/// accepted, so a run deeper than it went would decide the rule.
fn searched_again(first: &Report<AppMove>, proof_accepted: bool) -> bool {
    match first.ending {
        Ending::AssignmentsPastBudget { .. } => true,
        Ending::RanOutOfBudget(_) => !proof_accepted,
        Ending::Broken(_)
        | Ending::NeverAnswered(_)
        | Ending::SendRefused(_)
        | Ending::Exhausted
        | Ending::HitDepthBound
        | Ending::CheckerDefect(_) => false,
    }
}

/// Each record's rule its own question did not prove because the solver found a model or did not know, asked again as
/// all its record's rules together: one rule holding their conjunction, assumed before each move and owed after it, so
/// its proof is an induction on all of them at once and proves each, and a rule false of some state stays unproven
/// however the others hold it up. Asked with all its rules' budgets, under what is left of the app's, after every
/// rule's own proof; only a proof the checker accepted takes the place of the rule's own. Two such rules of one record
/// ask the same question: the first asks it, and the rest only once the checker accepted it, from the store, so a
/// solver never answers it twice and the app pays for its solvers once.
fn joint_proofs(
    app: &App,
    proved: &mut AppProof,
    tools: &Tools,
    proving: &ProofBudget,
    store: &mut ProofStore,
) -> Result<(), StepFailed> {
    let stuck = |rule: &Rule| {
        proved.rules.iter().any(|proof| {
            proof.rule == rule.name.as_str()
                && matches!(
                    proof.outcome,
                    ProofOutcome::SolverFoundAModel | ProofOutcome::SolverSaidUnknown
                )
        })
    };
    let mut first = Vec::new();
    let mut rest = Vec::new();
    for rule in app.rules.iter().filter(|rule| stuck(rule)) {
        let RuleForm::SingleRecord { record, .. } = &rule.form else {
            continue;
        };
        let all: Vec<Expr> = app
            .rules
            .iter()
            .filter_map(|other| match &other.form {
                RuleForm::SingleRecord { record: theirs, holds } if theirs == record => Some(holds.clone()),
                RuleForm::SingleRecord { .. }
                | RuleForm::CrossRecord { .. }
                | RuleForm::Liveness { .. }
                | RuleForm::RecordLiveness { .. }
                | RuleForm::Step { .. }
                | RuleForm::Policy { .. } => None,
            })
            .collect();
        let all_count = all.len();
        if all_count > 1 {
            let mut asked = rule.clone();
            asked.form = RuleForm::SingleRecord {
                record: record.clone(),
                holds: Expr::Many(ManyOp::And, all),
            };
            let asked_already = first.iter().any(|(theirs, _, _)| theirs == record);
            if asked_already {
                rest.push((record.clone(), asked, all_count));
            } else {
                first.push((record.clone(), asked, all_count));
            }
        }
    }
    let mut proven = Vec::new();
    for (record, asked, rules) in first {
        if asked_together(app, asked, rules, proved, tools, proving, store)? {
            proven.push(record);
        }
    }
    for (record, asked, rules) in rest {
        if proven.contains(&record) {
            asked_together(app, asked, rules, proved, tools, proving, store)?;
        }
    }
    Ok(())
}

/// A joint rule of `rules` rules asked with their budgets together (`ProofBudget::for_rules_at_once`), under what is
/// left of the app's, its proof taking the place of its rule's own if the checker accepted it, which it says.
fn asked_together(
    app: &App,
    asked: Rule,
    rules: usize,
    proved: &mut AppProof,
    tools: &Tools,
    proving: &ProofBudget,
    store: &mut ProofStore,
) -> Result<bool, StepFailed> {
    let mut joint = app.clone();
    joint.rules = vec![asked];
    let asked_of: Vec<RuleQuestions> = questions_of(&joint, Asking::OnePerRule)
        .into_iter()
        .filter_map(|(questions, why)| why.is_none().then_some(questions))
        .collect();
    let mut proven = false;
    if asked_of.is_empty() {
        return Ok(proven);
    }
    let left = |all: Count, spent: u64| Count(all.0.saturating_sub(spent));
    let leftover = ProofBudget {
        cvc5_per_app: left(proving.cvc5_per_app, proved.spent.cvc5),
        z3_per_app: left(proving.z3_per_app, proved.spent.z3),
        steps_per_app: left(proving.steps_per_app, proved.spent.steps),
        ..proving.for_rules_at_once(rules)
    };
    let together = prove_app_paid(
        tools,
        &asked_of,
        &leftover,
        store,
        core::mem::take(&mut proved.paid),
        true,
    )?;
    proved.paid = together.paid;
    proved.spent = added(proved.spent, together.spent);
    proved.asked = proved.asked.saturating_add(together.asked);
    proved.reused = proved.reused.saturating_add(together.reused);
    for joint_proof in together.rules {
        if let Some(own) = proved.rules.iter_mut().find(|own| own.rule == joint_proof.rule) {
            own.spent = added(own.spent, joint_proof.spent);
            if matches!(joint_proof.outcome, ProofOutcome::Accepted(_)) {
                own.outcome = joint_proof.outcome;
                proven = true;
            }
        }
    }
    Ok(proven)
}

/// What the chain proved, and what asking it spent.
struct Chained {
    rules: Vec<RuleProof>,
    spent: Spent,
    asked: u64,
    reused: u64,
}

/// Each record's liveness rule whose search found no run and whose at-once question the checker did not accept, asked
/// of the chain of stages its record's status timers carry it along (`progress_obligations_of`), under what is left of
/// the app's budgets, and only where every rule the step checks on a move is proven. Only the proofs the checker
/// accepted are kept: one it did not leaves the rule as its at-once question did.
fn chained_proofs(
    app: &App,
    report: &AppReport<AppMove>,
    proved: &AppProof,
    tools: &Tools,
    proving: &ProofBudget,
    store: &mut ProofStore,
) -> Result<Chained, StepFailed> {
    let accepted = |rule: &str| {
        proved
            .rules
            .iter()
            .any(|proof| proof.rule == rule && matches!(proof.outcome, ProofOutcome::Accepted(_)))
    };
    let open = |rule: &str| {
        app.rules.iter().zip(&report.rules).any(|(one, searched)| {
            one.name.as_str() == rule
                && matches!(
                    exploration_of(&searched.ending),
                    Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget
                )
        })
    };
    // The step checks every rule of a record, a step or records together on each move, a fire's too, and refuses one
    // that breaks it or that it can't read: so a fire is surely let through only where each such rule is proven.
    let checked_by_the_step = |rule: &Rule| {
        matches!(
            rule.form,
            RuleForm::SingleRecord { .. } | RuleForm::CrossRecord { .. } | RuleForm::Step { .. }
        )
    };
    let checks_proven = app
        .rules
        .iter()
        .filter(|rule| checked_by_the_step(rule))
        .all(|rule| accepted(rule.name.as_str()));
    let mut asked_of = Vec::new();
    for obligation in progress_obligations_of(app, Asking::OnePerRule) {
        let rule = obligation.rule.as_str().to_string();
        if let (true, false, Ok(questions)) = (open(&rule), accepted(&rule), obligation.questions) {
            asked_of.push(RuleQuestions { rule, questions });
        }
    }
    let nothing = Chained {
        rules: Vec::new(),
        spent: Spent::default(),
        asked: 0,
        reused: 0,
    };
    if !checks_proven || asked_of.is_empty() {
        return Ok(nothing);
    }
    let left = |all: Count, spent: u64| Count(all.0.saturating_sub(spent));
    let leftover = ProofBudget {
        cvc5_per_app: left(proving.cvc5_per_app, proved.spent.cvc5),
        z3_per_app: left(proving.z3_per_app, proved.spent.z3),
        steps_per_app: left(proving.steps_per_app, proved.spent.steps),
        ..*proving
    };
    let chained = prove_app_paid(tools, &asked_of, &leftover, store, proved.paid.clone(), true)?;
    Ok(Chained {
        rules: chained
            .rules
            .into_iter()
            .filter(|proof| matches!(proof.outcome, ProofOutcome::Accepted(_)))
            .collect(),
        spent: chained.spent,
        asked: chained.asked,
        reused: chained.reused,
    })
}

fn added(one: Spent, other: Spent) -> Spent {
    Spent {
        cvc5: one.cvc5.saturating_add(other.cvc5),
        z3: one.z3.saturating_add(other.z3),
        steps: one.steps.saturating_add(other.steps),
    }
}
