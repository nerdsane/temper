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
use temper_check::explorer::{AppReport, Budget, actions_past_budget, explore_app, replayed_run};
use temper_check::obligation::{Asking, NoQuestion, kind_of, obligations_of, progress_obligations_of, reach_of};
use temper_check::vacuity::fitted_rule_search;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::Cause;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::limits::{Count, PROPOSED_INPUTS_PER_ACTION};
use temper_ir::schema::InputSource;
use temper_ir::values::Name;
use temper_ir::verdict_record::{RuleOutcome, RuleVerdict};
use temper_step::explore::ExploreStep;

use crate::explore_app::{AppMove, AppOnTheStep, Pinned, compared_by_own_guards};
use crate::proof_budget::{
    AppProof, ProofBudget, ProofStore, RefusedProof, RuleProof, RuleQuestions, Spent, prove_app_on,
};
use crate::proposed::proposed_for;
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
    /// What a proof of it leaves out, printed with its bounds where it has a proof the checker accepted.
    pub rests_on: Option<&'static str>,
    /// What its proof assumes the kernel does, which its basis names.
    pub kernel_facts: Vec<KernelFact>,
}

/// What a proof of a rule about the policy leaves out: it is over the door's statements, and a request past the door's
/// limits on one request is refused whatever they say.
const DOOR_LIMITS: &str = "its proof is over the door's statements: a request past the door's limits on one request's \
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
/// search that found no run either, and run-time-enforced by that (us-atc v11 explored 0 states for each of its 16
/// rules, and 8 mutants that broke one were admitted so; focus-temper-v2, a Forum post). Its question is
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
    let mut chained = chained_proofs(app, &report, &proved, tools, proving, store)?;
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
    let mut waiting = report
        .rules
        .iter()
        .filter(|searched| matches!(searched.ending, Ending::AssignmentsPastBudget { .. }))
        .count();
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
        let not_asked = match (why, &exploration_of(&searched.ending)) {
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
        // A record's liveness rule the chain proved stands on that proof, and on the kernel fact it assumes.
        let chain_of_this = chained
            .rules
            .iter()
            .position(|proof| proof.rule == question.rule)
            .map(|at| chained.rules.remove(at));
        let (outcome, spent, proof_ran_out, refused, not_asked, kernel_facts) = match chain_of_this {
            Some(chain) => (
                chain.outcome,
                added(spent, chain.spent),
                None,
                None,
                None,
                vec![KernelFact::DueTimerFiresOrGiveUpIsJournaled],
            ),
            None => (outcome, spent, proof_ran_out, refused, not_asked, Vec::new()),
        };
        // A rule whose search stopped on an action past the budget is searched again on inputs narrowed to the budget,
        // and, with no proof accepted, on the inputs the solver proposes: only a run that search replays, or a checker
        // defect, takes the first's place. A run breaks the rule whatever its proof says.
        let (second, units, fitted) = if matches!(searched.ending, Ending::AssignmentsPastBudget { .. }) {
            let proposing = (!matches!(outcome, ProofOutcome::Accepted(_))).then_some(tools);
            let share = left
                .checked_div(u64::try_from(waiting).unwrap_or(u64::MAX))
                .unwrap_or(left);
            let mut its = share;
            let second = second_search(app, at, &rule.name, searched, proposing, exploring, &mut its);
            left = left.saturating_sub(share.saturating_sub(its));
            waiting = waiting.saturating_sub(1);
            second
        } else {
            (None, 0, None)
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
        // How far the search went, for the line: where the second found nothing, the search on narrowed inputs, which
        // leaves the verdict as the first's.
        let shown = second.as_ref().or(fitted.as_ref()).unwrap_or(searched);
        // A search on inputs narrowed to the budget that reached a state past its start and found nothing stopped on a
        // budget, as a whole search does that runs out of it: each covers part of its bounds, and neither says no run is
        // within them. One whose every move was refused at its start looked at no more than a search that never
        // stepped, and reads as that one.
        let exploration = match (&second, &fitted) {
            (None, Some(narrowed)) if narrowed.states > 1 && !matches!(rule.form, RuleForm::Policy { .. }) => {
                Exploration::StoppedOnABudget
            }
            (Some(_) | None, _) => exploration_of_rule(rule, searched, &outcome),
        };
        let not_asked = match (&second, &exploration) {
            (Some(_), Exploration::FoundARun) => Some("a second search found a run".to_string()),
            (Some(_) | None, _) => not_asked,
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
            search_said: match (&second, &fitted) {
                (Some(_), _) => format!("{} (a second search past the budget)", said_by(searched)),
                (None, Some(fitted)) => format!(
                    "{}; {} (a second search on inputs narrowed to the budget)",
                    said_by(searched),
                    said_by(fitted)
                ),
                (None, None) => said_by(searched),
            },
            depth: shown.depth_reached,
            states: shown.states,
            tried: shown.tried,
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
            rests_on: (matches!(rule.form, RuleForm::Policy { .. }) && issued.verdict() == Verdict::Proven)
                .then_some(DOOR_LIMITS),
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

/// A rule's second search, where its first stopped on an action past the budget. It searches the app with every action's
/// inputs narrowed to the budget (`fitted_rule_search`), whose report it gives back whatever it found. Then, for each
/// action past it, a walk of the app with those actions untried finds rows of its record that runs reach, and the solver
/// proposes its inputs on each (`proposed_for`), given its tools, as it is where the rule's proof was not accepted; a run
/// to a reached row, then that action on a proposed input, is kept only where it replays through the step and leaves
/// the rule broken, or where it shows a checker defect (S-VERIFY-04). Otherwise the rule keeps its first search's
/// ending. With the solver's units spent proposing.
fn second_search(
    app: &App,
    at: usize,
    rule: &Name,
    first: &Report<AppMove>,
    tools: Option<&Tools>,
    budget: &Budget,
    left: &mut u64,
) -> (Option<Report<AppMove>>, u64, Option<Report<AppMove>>) {
    let mut units = 0_u64;
    let wide = actions_past_budget(&AppOnTheStep::new(app.clone()), at, budget);
    let callers = |place: usize| {
        app.actions.get(place).into_iter().flat_map(|action| {
            action
                .input
                .keys
                .iter()
                .filter(|key| matches!(key.source, InputSource::Caller))
                .map(|key| (action.record.clone(), action.name.clone(), key.name.clone()))
        })
    };
    let untried: Pinned = wide
        .iter()
        .flat_map(|&place| callers(place))
        .map(|key| (key, None))
        .collect();
    let narrow = AppOnTheStep::with_inputs_pinned(app.clone(), &untried);
    let compared = compared_by_own_guards(app);
    let fitted = fitted_rule_search(&AppOnTheStep::new(app.clone()), at, &compared, budget, *left);
    *left = left.saturating_sub(fitted.as_ref().map_or(0, Report::spent));
    let found = fitted.as_ref().is_some_and(|searched| {
        matches!(
            searched.ending,
            Ending::Broken(_) | Ending::NeverAnswered(_) | Ending::SendRefused(_) | Ending::CheckerDefect(_)
        )
    });
    if found {
        return (fitted, units, None);
    }
    let Some(tools) = tools else {
        return (None, units, fitted);
    };
    let most = usize::try_from(PROPOSED_INPUTS_PER_ACTION.value().0).unwrap_or(usize::MAX);
    let facts = narrow.facts();
    let Some(of_rule) = facts.rules.get(at) else {
        return (None, units, fitted);
    };
    for &place in &wide {
        let Some(action) = app.actions.get(place) else {
            continue;
        };
        let walk = ((*left).min(budget.states_per_rule.0), compared.as_slice());
        let (reached, walked) = narrow.rows_reached(of_rule, &action.record, walk, most);
        *left = left.saturating_sub(walked);
        let rows: Vec<_> = reached.iter().map(|one| one.row.clone()).collect();
        let proposed = proposed_for(app, rule, place, &rows, tools);
        units = units.saturating_add(proposed.units);
        for inputs in &proposed.inputs {
            // This action's inputs the proposal leaves out take what they take in the first search.
            let mut pinned: Pinned = untried
                .iter()
                .filter(|((record, name, _), _)| *record != action.record || *name != action.name)
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            for (key, value) in inputs {
                pinned.insert(
                    (action.record.clone(), action.name.clone(), key.clone()),
                    Some(value.clone()),
                );
            }
            let step = AppOnTheStep::with_inputs_pinned(app.clone(), &pinned);
            for one in &reached {
                for moves in step.runs_ending_in(of_rule, one, place) {
                    if let Some(found) = replayed_run(&step, at, one.start, moves, first) {
                        return (Some(found), units, None);
                    }
                }
            }
        }
    }
    (None, units, fitted)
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
    let chained = prove_app_on(tools, &asked_of, &leftover, store, true)?;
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
