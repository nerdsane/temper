//! The install checks' second step on apps the one loader takes, through the production explorer, solvers and small
//! checker (S-VERIFY-01, S-VERIFY-03, S-VERIFY-04, B-04). The fixtures under `gate_apps/` hold a rule of each ending,
//! by name, and `checks/admission-binary/app.qnt` holds a state space no budget can hold.

use std::fs;

use temper_admission::explore_app::AppOnTheStep;
use temper_admission::gate::verdict_with;
use temper_admission::proof_budget::{ProofBudget, ProofStore, RuleQuestions, prove_app, prove_app_on};
use temper_admission::rules::{RulesJudged, explore_rules, judge_rules, judge_rules_under, questions_of};
use temper_admission::solvers::{SecondOpinion, Tools, second_opinion_counted};
use temper_admission::vacuity::{vacuity_of, vacuity_with};
use temper_check::checker::text::read_question;
use temper_check::checker::verdict::ProofOutcome;
use temper_check::explorer::report::{BudgetKind, Ending};
use temper_check::explorer::{Budget, explore_app};
use temper_check::loader::{Admitted, BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_check::obligation::{Asking, Gap, NoQuestion, obligations_of};
use temper_ir::kinds::App;
use temper_ir::limits::{Count, DESTINATION_DEADLINE_CEILING};
use temper_ir::verdict_record::{RuleOutcome, VerdictRecord};
use temper_step::TransitionTable;
use temper_step::terms::Terms;

use crate::compare::Log;

const LAMPS: &str = "checks/explorer/gate_apps/lamps.qnt";
const ALL_PROVEN: &str = "checks/explorer/gate_apps/all_proven.qnt";
const EVERY_OPERATOR: &str = "checks/explorer/gate_apps/every_operator.qnt";
const COUNTER: &str = "checks/admission-binary/app.qnt";
const TALLIES: &str = "checks/explorer/gate_apps/tallies.qnt";
const REGISTRY: &str = "checks/kernel-generic/registry/registry.qnt";
const FORMS: &str = "checks/quint-skin/forms/forms.qnt";
const SHOP: &str = "checks/quint-skin/shop";
const STATUS_LEFT: &str = "checks/explorer/gate_apps/status_left.qnt";
const IF_ANY: &str = "checks/explorer/gate_apps/if_any.qnt";
const WIDE_GUARD_BROKEN: &str = "checks/explorer/gate_apps/wide_guard_broken.qnt";
const WIDE_GUARD_MENDED: &str = "checks/explorer/gate_apps/wide_guard_mended.qnt";
const SMALL_BESIDE_WIDE_BROKEN: &str = "checks/explorer/gate_apps/small_beside_wide_broken.qnt";
const SHELF_PUT_OVER: &str = "checks/explorer/gate_apps/shelf_put_over.qnt";
const STRIPS: &str = "checks/explorer/gate_apps/strips_in_open_sectors.qnt";
const QUOTIENTS: &str = "checks/explorer/gate_apps/quotients.qnt";
const LISTS: &str = "checks/explorer/gate_apps/lists.qnt";
const SIZES: &str = "checks/explorer/gate_apps/sizes.qnt";
const TRANSFORMS: &str = "checks/explorer/gate_apps/transforms.qnt";
const LIBRARY: &str = "checks/explorer/gate_apps/library.qnt";
const DROPPED: &str = "checks/explorer/gate_apps/dropped.qnt";
const BODIES: &str = "checks/explorer/gate_apps/bodies.qnt";
const LAMP_PAST_BUDGET: &str = "checks/vacuity-and-seeds/read-inputs.qnt";

fn ceilings() -> Ceilings {
    Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    }
}

fn spec_of(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn loaded(path: &str) -> Result<Admitted, String> {
    let at = std::path::Path::new(path);
    let mut files = Vec::new();
    if at.is_dir() {
        let mut names = Vec::new();
        for entry in fs::read_dir(at).map_err(|e| format!("{path}: {e}"))? {
            names.push(entry.map_err(|e| format!("{path}: {e}"))?.path());
        }
        names.sort();
        for name in names {
            let shown = name.display().to_string();
            let is_spec = name.extension().is_some_and(|extension| extension == "qnt");
            let is_source = name.extension().is_some_and(|extension| extension == "rs");
            if is_spec {
                files.push(BundleFile {
                    path: shown.clone(),
                    text: spec_of(&shown)?,
                });
            } else if is_source {
                files.push(BundleFile {
                    text: fs::read_to_string(&name).map_err(|e| format!("{shown}: {e}"))?,
                    path: shown,
                });
            }
        }
    } else {
        files.push(BundleFile {
            path: path.to_string(),
            text: spec_of(path)?,
        });
    }
    load(&files, &ceilings()).map_err(|refusal| format!("{path}: {refusal:?}"))
}

fn app_of(path: &str) -> Result<App, String> {
    Ok(loaded(path)?.ir)
}

fn outcome_of(judged: &RulesJudged, rule: &str) -> Option<RuleOutcome> {
    judged
        .rules
        .iter()
        .find(|one| one.verdict.rule == rule)
        .map(|one| one.verdict.outcome)
}

fn judge(path: &str, tools: &Tools) -> Result<RulesJudged, String> {
    judge_rules(&app_of(path)?, tools, &mut ProofStore::default()).map_err(|failure| format!("{path}: {failure:?}"))
}

/// Each rule of the fixture ends as what it was written to.
fn each_rule_ends_as_written(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let judged = judge(LAMPS, tools)?;
    let expected = [
        ("mod_stays_small", RuleOutcome::Proven),
        ("exp_stays_zero", RuleOutcome::RejectedFalse),
        ("sqrt_not_below_zero", RuleOutcome::RuntimeEnforced),
        ("mod_never_falls", RuleOutcome::RuntimeEnforced),
        ("either_is_small", RuleOutcome::RejectedNeedsCoordination),
        ("only_one_lit", RuleOutcome::RejectedFalse),
        ("broken_is_mended", RuleOutcome::RejectedFalse),
        ("lit_has_its_mod", RuleOutcome::Proven),
        ("each_broken_is_mended", RuleOutcome::RejectedFalse),
    ];
    for (rule, outcome) in expected {
        let found = outcome_of(&judged, rule);
        log.check(
            found == Some(outcome),
            format!("{rule} gets the verdict {} and it got {found:?}", outcome.word()),
        );
    }
    log.check(
        judged.defect.is_none(),
        format!("no defect in the search: {:?}", judged.defect),
    );
    for rule in judged
        .rules
        .iter()
        .filter(|one| one.verdict.outcome == RuleOutcome::RejectedFalse)
    {
        log.check(
            rule.spent.cvc5 == 0 && rule.spent.z3 == 0 && rule.spent.steps == 0,
            format!(
                "{}: a run settles a rule, and no solver is asked: {:?}",
                rule.verdict.rule, rule.spent
            ),
        );
    }
    let calibrated = ProofBudget::CALIBRATED;
    for rule in &judged.rules {
        log.check(
            rule.spent.cvc5 <= calibrated.cvc5_per_rule.0
                && rule.spent.z3 <= calibrated.z3_per_rule.0
                && rule.spent.steps <= calibrated.steps_per_rule.0,
            format!("{}: inside a rule's budget at {:?}", rule.verdict.rule, rule.spent),
        );
    }
    let proven = judged.rules.iter().find(|one| one.verdict.rule == "mod_stays_small");
    log.check(
        proven.is_some_and(|one| one.states > 1),
        "the search got past a person's first move, whose key reads who they act for, themselves",
    );
    log.check(
        judged.rules.iter().any(|one| one.refused.is_some()),
        "a solver's proof the checker refuses shows as a refusal, with the rule it refused",
    );
    Ok(())
}

/// A question is what the checker reads, and a field named as a solver's own function is written under another
/// name, so it means what it says.
fn names_a_solver_keeps_are_renamed(log: &mut Log) -> Result<(), String> {
    let app = app_of(LAMPS)?;
    let obligations = obligations_of(&app, Asking::OnePerRule);
    let kept = ["mod", "exp", "abs", "sqrt", "div", "is_int"];
    for obligation in &obligations {
        let Ok(questions) = &obligation.questions else {
            continue;
        };
        for question in questions {
            log.check(
                read_question(&mut Terms::new(), question).is_ok(),
                format!("{}: the checker's reader takes its question", obligation.rule.as_str()),
            );
            let words: Vec<&str> = question
                .split(|c: char| c == '(' || c == ')' || c.is_ascii_whitespace())
                .collect();
            log.check(
                !kept.iter().any(|name| words.contains(name)),
                format!(
                    "{}: no name of the app stands bare in its question",
                    obligation.rule.as_str()
                ),
            );
        }
    }
    let liveness = obligations.iter().find(|one| one.rule.as_str() == "broken_is_mended");
    log.check(
        liveness.is_some_and(|one| one.questions == Err(NoQuestion::LivenessHasNoOutlineLowering)),
        "a liveness rule has no question, and so is never proven",
    );
    // A record's own liveness rule has its single-record questions, that its condition implies its target (S-VERIFY-03).
    let each = obligations.iter().find(|one| one.rule.as_str() == "lit_has_its_mod");
    log.check(
        each.is_some_and(|one| matches!(&one.questions, Ok(asked) if !asked.is_empty())),
        "a record's own liveness rule has its questions",
    );
    Ok(())
}

/// A rule the search can't finish says so, by the budget, and goes on to a proof: the checker's acceptance is what
/// makes it proven, however far its search got.
fn a_search_past_its_budget_says_so(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let judged = judge(COUNTER, tools)?;
    let rule = judged.rules.first().ok_or("the counter has a rule")?;
    log.check(
        rule.verdict.outcome == RuleOutcome::Proven
            && rule.ran_out.as_deref() == Some(&BudgetKind::StatesPerRule.to_string()),
        format!(
            "a count with no bound runs out of a rule's states and says so, and a proof makes it proven: {} {:?}",
            rule.verdict.outcome.word(),
            rule.ran_out
        ),
    );
    log.check(
        judged.asked > 0,
        "and a solver is asked, since a search cut off says nothing of the rule",
    );
    let app = app_of(COUNTER)?;
    let proofs: Vec<RuleQuestions> = questions_of(&app, Asking::OnePerRule)
        .into_iter()
        .map(|(question, _)| question)
        .collect();
    let proved = prove_app(tools, &proofs, &ProofBudget::CALIBRATED, &mut ProofStore::default())
        .map_err(|failure| format!("{failure:?}"))?;
    log.check(
        proved
            .rules
            .iter()
            .all(|rule| matches!(rule.outcome, ProofOutcome::Accepted(_))),
        "though a proof of it exists, so what stopped it is the search's budget",
    );
    let narrow = Budget {
        states_per_rule: Count(4),
        states_per_app: Count(4),
        ..Budget::CALIBRATED
    };
    let judged = judge_rules_under(
        &app_of(ALL_PROVEN)?,
        tools,
        &mut ProofStore::default(),
        &narrow,
        &ProofBudget::CALIBRATED,
    )
    .map_err(|failure| format!("{failure:?}"))?;
    log.check(
        judged.rules.iter().all(|rule| rule.ran_out.is_some()),
        "a search stopped short names what stopped it, on an app whose rule is true",
    );
    log.check(
        judged
            .rules
            .iter()
            .all(|rule| rule.verdict.outcome == RuleOutcome::Proven),
        "and a proof the checker accepted is enough, however far its search got",
    );
    // What makes that safe: a rule a whole search shows false has no such proof, so one stopped short of its run reads
    // as unproved, and never as proven.
    let whole = judge(LAMPS, tools)?;
    let cut_short = judge_rules_under(
        &app_of(LAMPS)?,
        tools,
        &mut ProofStore::default(),
        &narrow,
        &ProofBudget::CALIBRATED,
    )
    .map_err(|failure| format!("{failure:?}"))?;
    let false_rules: Vec<&str> = whole
        .rules
        .iter()
        .filter(|rule| rule.verdict.outcome == RuleOutcome::RejectedFalse)
        .map(|rule| rule.verdict.rule.as_str())
        .collect();
    log.check(
        false_rules.len() == 4
            && false_rules
                .iter()
                .all(|rule| outcome_of(&cut_short, rule).is_some_and(|one| one != RuleOutcome::Proven)),
        format!("no rule a whole search shows false is proven with its search cut short: {false_rules:?}"),
    );
    Ok(())
}

/// A rule inside one actor that its search stopped short of, with no proof, is runtime-enforced, so the check it
/// generates is all that stands in the way. `a_stopped_rule_refuses_every_move` held that on the machine a node runs,
/// until decision 204 (a) retired it. Here is what the search and the solvers admission runs make of the same app.
fn a_rule_stopped_short_is_runtime_enforced(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let judged = judge(TALLIES, tools)?;
    log.check(
        judged.defect.is_none(),
        format!(
            "a feeder's message, with a path for how it ends, is no defect: {:?}",
            judged.defect
        ),
    );
    log.check(
        judged.rules.len() == 2
            && judged.rules.iter().all(|rule| {
                rule.verdict.outcome == RuleOutcome::RuntimeEnforced
                    && rule.ran_out.as_deref() == Some(&BudgetKind::StatesPerRule.to_string())
            }),
        format!(
            "a rule false past its search's budget, with no proof, is runtime-enforced: {:?}",
            judged
                .rules
                .iter()
                .map(|rule| (rule.verdict.outcome.word(), rule.ran_out.clone()))
                .collect::<Vec<_>>()
        ),
    );
    let table = TransitionTable::new(app_of(TALLIES)?);
    log.check(
        judged.rules.iter().all(|rule| {
            table
                .checks()
                .iter()
                .any(|check| check.rule().as_str() == rule.verdict.rule)
        }),
        "and each generates its check, which every move runs",
    );
    Ok(())
}

/// A rule's proof is reused only for the same obligation, and that asks no solver.
fn a_stored_proof_goes_with_its_obligation(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let app = app_of(ALL_PROVEN)?;
    let mut store = ProofStore::default();
    let first = judge_rules(&app, tools, &mut store).map_err(|failure| format!("{failure:?}"))?;
    log.check(first.asked == 1 && first.reused == 0, "the first run asks a solver");
    let no_solvers = Tools {
        cvc5: "/no/cvc5".to_string(),
        z3: "/no/z3".to_string(),
        ..tools.clone()
    };
    let again = judge_rules(&app, &no_solvers, &mut store).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        again.asked == 0 && again.reused == 1 && again.rules == first.rules,
        "the same obligation again asks no solver, with none there, and comes to the same",
    );
    let spec = spec_of(ALL_PROVEN)?;
    let changed = spec.replace("flips: t.flips + 1", "flips: t.flips + 2");
    let files = [BundleFile {
        path: "spec.qnt".to_string(),
        text: changed,
    }];
    let other = load(&files, &ceilings()).map_err(|refusal| format!("{refusal:?}"))?;
    let after = judge_rules(&other.ir, tools, &mut store).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        after.asked == 1 && after.reused == 0,
        format!(
            "a move that changed is another obligation: asked {}, reused {}",
            after.asked, after.reused
        ),
    );
    Ok(())
}

/// What the install checks write: every rule's verdict, the steps not run, and the same bytes each time.
fn the_gate_writes_each_verdict(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let spec = spec_of(ALL_PROVEN)?;
    let first = verdict_with(spec.as_bytes(), Vec::new(), tools);
    let again = verdict_with(spec.as_bytes(), Vec::new(), tools);
    log.check(first == again, "the same bundle gets the same record");
    log.check(
        first.rules.iter().all(|rule| rule.outcome == RuleOutcome::Proven) && !first.rules.is_empty(),
        format!("every rule of it is proven: {:?}", first.rules),
    );
    // The evolution check runs on a first version and names what it compared, and the vacuity and seed checks have not
    // landed: Sesh lets a first version with rules and no modules be admitted with that step named as not run (decision
    // 115), and no other.
    log.check(
        first.is_admitting() && first.refused_at.is_none(),
        format!(
            "and it is admitted, a first version with no module: {:?}",
            first.refused_at
        ),
    );
    log.check(
        first.basis.steps_not_run.is_empty(),
        format!(
            "its basis leaves no step not run: {:?}",
            first.basis.steps_not_run
        ),
    );
    log.check(
        first.basis.bounds.iter().any(|bound| {
            bound.starts_with("the evolution check against stored records: a first version")
                && bound.contains("read at no log position")
        }),
        format!(
            "its basis says what the evolution check compared: {:?}",
            first.basis.bounds
        ),
    );
    let lamps = spec_of(LAMPS)?;
    let record = verdict_with(lamps.as_bytes(), Vec::new(), tools);
    log.check(
        record
            .refused_at
            .as_deref()
            .is_some_and(|step| step.starts_with("a verdict for every rule: rejected")),
        format!("a rejected rule refuses at this step, by name: {:?}", record.refused_at),
    );
    log.check(
        record.refused_at.as_deref().is_some_and(|step| {
            step.contains("(rejected-false: ") && step.contains("change the rule, or the moves that break it")
        }),
        format!("and it says which of the three it is and what would fix it: {:?}", record.refused_at),
    );
    log.check(
        record
            .basis
            .bounds
            .iter()
            .any(|bound| bound.contains("explored to depth")),
        "and a basis says how far each search went",
    );
    let no_solvers = Tools {
        cvc5: "/no/cvc5".to_string(),
        z3: "/no/z3".to_string(),
        ..tools.clone()
    };
    let cant = verdict_with(spec.as_bytes(), Vec::new(), &no_solvers);
    log.check(
        cant.refused_at
            .as_deref()
            .is_some_and(|step| step.starts_with("a verdict for every rule"))
            && !cant.is_admitting(),
        format!("a step that can't run counts as failed: {:?}", cant.refused_at),
    );
    Ok(())
}

/// Room for any proof, so that what stops one is its answer and not its budget.
fn open_budget() -> ProofBudget {
    let wide = Count(4_000_000_000);
    ProofBudget {
        cvc5_per_rule: wide,
        cvc5_per_app: wide,
        z3_per_rule: wide,
        z3_per_app: wide,
        steps_per_rule: wide,
        steps_per_app: wide,
    }
}

/// A rule that holds only when a follow-on lands first has no proof either side will take, and is rejected as false,
/// with no solver asked (S-WORK-12). A send that names a path for its refusal claims nothing, so no refusal is held
/// against it, and what proof its rule has stands.
pub fn a_stale_follow_on_has_no_proof(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let door = crate::apps::door();
    let judged = judge_rules(&door, tools, &mut ProofStore::default()).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        outcome_of(&judged, "brought_only_while_open") == Some(RuleOutcome::RejectedFalse) && judged.asked == 0,
        format!(
            "the door: the stale bring's run rejects its rule as false, and no solver is asked: {:?}, asked {}",
            outcome_of(&judged, "brought_only_while_open"),
            judged.asked
        ),
    );
    let proofs: Vec<RuleQuestions> = questions_of(&door, Asking::OnePerRule)
        .into_iter()
        .filter(|(_, why)| why.is_none())
        .map(|(question, _)| question)
        .collect();
    log.check(
        !proofs.is_empty(),
        "the door: the obligation builder gives its rule a question",
    );
    let proved = prove_app(tools, &proofs, &open_budget(), &mut ProofStore::default())
        .map_err(|failure| format!("{failure:?}"))?;
    log.check(
        !proved
            .rules
            .iter()
            .any(|rule| matches!(rule.outcome, ProofOutcome::Accepted(_))),
        "the door: and asked directly, no proof of it is accepted",
    );

    let noted = crate::apps::sends(true);
    let judged = judge_rules(&noted, tools, &mut ProofStore::default()).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        judged.defect.is_none() && outcome_of(&judged, "seats_are_seats").is_some_and(|outcome| !outcome.is_rejected()),
        format!(
            "sends that each name a path: no refusal is held against them, so their rule stands: {:?}, {:?}",
            outcome_of(&judged, "seats_are_seats"),
            judged.defect
        ),
    );
    Ok(())
}

/// A follow-on that depends on the status its move leaves (decision 146), as admission's explorer and prover read it. A
/// touch that leaves a pager ringing nudges it, so a rule that no pager is nudged is false on a run the explorer finds, with
/// no solver asked, and asked directly, no proof of it is accepted. A touch that leaves it quiet sends nothing, so nothing
/// nudges a quiet pager, and a rule saying so is not rejected: a reading that sent the nudge from quiet too would find a run
/// against it. A loader that refuses the form fails this, which is what `main` did before the form was built.
pub fn a_follow_on_on_the_status_left_is_seen(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let app = match app_of(STATUS_LEFT) {
        Ok(app) => app,
        Err(why) => {
            log.check(
                false,
                format!("status left: the loader takes a follow-on that depends on the status its move leaves: {why}"),
            );
            return Ok(());
        }
    };
    let judged = judge_rules(&app, tools, &mut ProofStore::default()).map_err(|failure| format!("{failure:?}"))?;
    let never = judged.rules.iter().find(|one| one.verdict.rule == "never_nudged");
    log.check(
        never.is_some_and(|rule| {
            rule.verdict.outcome == RuleOutcome::RejectedFalse
                && rule.spent.cvc5 == 0
                && rule.spent.z3 == 0
                && rule.spent.steps == 0
        }),
        format!(
            "status left: a touch that leaves a pager ringing nudges it, so never_nudged is false on a run and no solver is asked: {:?}",
            never.map(|rule| (rule.verdict.outcome, &rule.spent))
        ),
    );
    let quiet = outcome_of(&judged, "a_quiet_pager_is_never_nudged");
    log.check(
        quiet.is_some_and(|outcome| !outcome.is_rejected()),
        format!("status left: a touch that leaves a pager quiet has no follow-on, so no run nudges a quiet pager: {quiet:?}"),
    );
    log.check(
        judged.defect.is_none(),
        format!("status left: no defect in the search: {:?}", judged.defect),
    );
    let proofs: Vec<RuleQuestions> = questions_of(&app, Asking::OnePerRule)
        .into_iter()
        .filter(|(question, why)| why.is_none() && question.rule == "never_nudged")
        .map(|(question, _)| question)
        .collect();
    log.check(
        !proofs.is_empty(),
        "status left: the obligation builder gives never_nudged a question",
    );
    let proved = prove_app(tools, &proofs, &open_budget(), &mut ProofStore::default())
        .map_err(|failure| format!("{failure:?}"))?;
    log.check(
        !proved
            .rules
            .iter()
            .any(|rule| matches!(rule.outcome, ProofOutcome::Accepted(_))),
        "status left: and asked directly, no proof that no pager is nudged is accepted",
    );
    Ok(())
}

/// A message to the record an optional id names, sent only while it names one (decision 146), as admission's explorer
/// and prover read it. A nudge of a watched ticket tells its desk, so a rule that no desk hears is false on a run the
/// explorer finds, with no solver asked, and asked directly, no proof of it is accepted: a reading that never sent the
/// message finds no such run. A nudge of a ticket no desk watches sends nothing and still happens, so a rule that no
/// such ticket is nudged is false on a run too: a reading that sent the message with no id would stop that nudge. Each
/// nudge sends one message at most, so a rule that a ticket is told no more often than it is nudged is not rejected. A
/// loader that refuses the form fails this, which is what `main` did before the form was built.
pub fn a_message_if_any_is_seen(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let app = match app_of(IF_ANY) {
        Ok(app) => app,
        Err(why) => {
            log.check(
                false,
                format!("if any: the loader takes a message to the record an optional id names: {why}"),
            );
            return Ok(());
        }
    };
    let judged = judge_rules(&app, tools, &mut ProofStore::default()).map_err(|failure| format!("{failure:?}"))?;
    let false_on_a_run = [
        ("no_desk_hears", "a nudge of a watched ticket tells its desk"),
        (
            "an_unwatched_ticket_is_never_nudged",
            "a nudge of a ticket no desk watches sends nothing and still happens",
        ),
    ];
    for (name, why) in false_on_a_run {
        let found = judged.rules.iter().find(|one| one.verdict.rule == name);
        log.check(
            found.is_some_and(|rule| {
                rule.verdict.outcome == RuleOutcome::RejectedFalse
                    && rule.spent.cvc5 == 0
                    && rule.spent.z3 == 0
                    && rule.spent.steps == 0
            }),
            format!(
                "if any: {why}, so {name} is false on a run and no solver is asked: {:?}",
                found.map(|rule| (rule.verdict.outcome, &rule.spent))
            ),
        );
    }
    let once = outcome_of(&judged, "told_at_most_once_a_nudge");
    log.check(
        once.is_some_and(|outcome| !outcome.is_rejected()),
        format!(
            "if any: each nudge sends one message at most, so no run tells a ticket more often than it is nudged: {once:?}"
        ),
    );
    log.check(
        judged.defect.is_none(),
        format!("if any: no defect in the search: {:?}", judged.defect),
    );
    let proofs: Vec<RuleQuestions> = questions_of(&app, Asking::OnePerRule)
        .into_iter()
        .filter(|(question, why)| why.is_none() && question.rule == "no_desk_hears")
        .map(|(question, _)| question)
        .collect();
    log.check(
        !proofs.is_empty(),
        "if any: the obligation builder gives no_desk_hears a question",
    );
    let proved = prove_app(tools, &proofs, &open_budget(), &mut ProofStore::default())
        .map_err(|failure| format!("{failure:?}"))?;
    log.check(
        !proved
            .rules
            .iter()
            .any(|rule| matches!(rule.outcome, ProofOutcome::Accepted(_))),
        "if any: and asked directly, no proof that no desk hears is accepted",
    );
    Ok(())
}

/// A rule a concrete run shows false can't also have a proof the checker takes: that would be the two sides of the one
/// step reading an app two ways. And every app a person wrote reads through the step over solver terms.
fn the_sides_of_the_step_agree(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let open = open_budget();
    for path in [LAMPS, ALL_PROVEN, EVERY_OPERATOR, COUNTER, REGISTRY, FORMS, SHOP] {
        let app = app_of(path)?;
        let step = AppOnTheStep::new(app.clone());
        let report = explore_app(&step, &Budget::CALIBRATED);
        let same_report = explore_rules(&app, &Budget::CALIBRATED);
        log.check(
            report == same_report,
            format!("{path}: the install checks' search is the explorer's, the same each time"),
        );
        let proofs: Vec<RuleQuestions> = questions_of(&app, Asking::OnePerRule)
            .into_iter()
            .filter(|(_, why)| why.is_none())
            .map(|(question, _)| question)
            .collect();
        let proved =
            prove_app(tools, &proofs, &open, &mut ProofStore::default()).map_err(|failure| format!("{failure:?}"))?;
        for searched in &report.rules {
            if !matches!(searched.ending, Ending::Broken(_)) {
                continue;
            }
            let name = searched.rule.as_deref().unwrap_or_default();
            let accepted = proved
                .rules
                .iter()
                .any(|rule| rule.rule == name && matches!(rule.outcome, ProofOutcome::Accepted(_)));
            log.check(
                !accepted,
                format!("{path}: {name} has a run that breaks it and no proof of it stands"),
            );
        }
    }
    Ok(())
}

/// A rule whose first search stops on an action past its budget is searched again (S-VERIFY-04): a run there, on inputs
/// the solver proposes or by a small action beside the wide one, rejects it as false, replayed through the step, and
/// the mended twin is never rejected as false.
fn a_rule_past_its_budget_is_searched_again(tools: &Tools, log: &mut Log) -> Result<(), String> {
    for path in [WIDE_GUARD_BROKEN, SMALL_BESIDE_WIDE_BROKEN] {
        let judged = judge(path, tools)?;
        let rule = judged.rules.iter().find(|one| one.verdict.rule == "level_holds");
        log.check(
            rule.is_some_and(|rule| {
                rule.verdict.outcome == RuleOutcome::RejectedFalse
                    && rule.search_said.contains("false, on this run")
                    && rule.search_said.contains("a second search")
            }),
            format!(
                "{path}: level_holds is false on a run a second search replays: {:?}",
                rule.map(|rule| (rule.verdict.outcome, &rule.search_said))
            ),
        );
        log.check(
            judged.defect.is_none(),
            format!("{path}: no defect in the search: {:?}", judged.defect),
        );
    }
    let judged = judge(WIDE_GUARD_MENDED, tools)?;
    let rule = judged.rules.iter().find(|one| one.verdict.rule == "level_holds");
    log.check(
        rule.is_some_and(|rule| {
            rule.verdict.outcome != RuleOutcome::RejectedFalse && rule.search_said.contains("past its states per rule")
        }),
        format!(
            "{WIDE_GUARD_MENDED}: level_holds stops on tune past the budget and is not false, though searched again: \
             {:?}",
            rule.map(|rule| (rule.verdict.outcome, &rule.search_said))
        ),
    );
    log.check(
        judged.defect.is_none(),
        format!("{WIDE_GUARD_MENDED}: no defect in the search: {:?}", judged.defect),
    );
    Ok(())
}

/// A move that can never commit is refused, never proven over: relabel's guard needs a book its put would make, its
/// inputs are past what the bounded search tries, and the rule it would break comes back proven of no move at all, so
/// the gate refuses relabel by a solver. With set in place of put, relabel commits, and a run that puts up a shelf,
/// shelves a book and relabels it is found, so the rule is refused as false and never proven.
fn a_move_that_never_commits_is_refused(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let spec = spec_of(SHELF_PUT_OVER)?;
    let record = verdict_with(spec.as_bytes(), Vec::new(), tools);
    let refused = record.refused_at.clone().unwrap_or_default();
    log.check(
        refused.contains("no move of relabel can ever commit") && refused.contains("set changes one that is there"),
        format!("{SHELF_PUT_OVER}: relabel is refused as a move that never commits: {refused}"),
    );
    let put = "book_record_rows.put(child_id(v.id, i.part), { status: book_record::Lent })";
    let set = "book_record_rows.set(child_id(v.id, i.part), { status: book_record::Lent })";
    let mended = verdict_with(spec.replacen(put, set, 1).as_bytes(), Vec::new(), tools);
    let refused = mended.refused_at.clone().unwrap_or_default();
    let broken = mended
        .rules
        .iter()
        .any(|rule| rule.rule == "label_never_changes" && rule.outcome == RuleOutcome::RejectedFalse);
    log.check(
        !refused.contains("can ever commit") && broken,
        format!(
            "{SHELF_PUT_OVER} with set: relabel commits and label_never_changes is refused as false: {refused} {:?}",
            mended.rules
        ),
    );
    Ok(())
}

/// A rule over every child with its parent, climbing to it by parent_of, is one actor's and proven: a parent's add_strip
/// makes a held strip only while it is open, and the parent of child_id(sector, part) is that sector. With a close move
/// as well, a strip is held in a closed sector and the rule is false.
fn a_rule_over_each_child_and_its_parent_is_proven(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let spec = spec_of(STRIPS)?;
    let outcome = |record: &VerdictRecord| {
        record
            .rules
            .iter()
            .find(|rule| rule.rule == "held_in_an_open_sector")
            .map(|rule| rule.outcome)
    };
    let record = verdict_with(spec.as_bytes(), Vec::new(), tools);
    log.check(
        record.refused_at.is_none() && outcome(&record) == Some(RuleOutcome::Proven),
        format!(
            "{STRIPS}: held_in_an_open_sector is admitted proven: {:?} {:?}",
            record.refused_at, record.rules
        ),
    );
    let raw = fs::read_to_string(STRIPS).map_err(|e| format!("{STRIPS}: {e}"))?;
    let closing = raw
        .replacen(
            r#"{ name: "add_strip", from: Statuses([Open]) },"#,
            r#"{ name: "add_strip", from: Statuses([Open]) }, { name: "close", from: Statuses([Open]) },"#,
            1,
        )
        .replacen(
            "  pure def add_strip_guard(",
            "  pure def close_guard(v: View, i: NoInput, c: Ctx): bool = true\n  pure def close_apply(v: View, i: NoInput, \
             c: Ctx): Move[View, Do, Msg, Ask] = { next: { ...v, self: { ...v.self, status: Closed } }, follow: [] }\n  \
             pure def add_strip_guard(",
            1,
        )
        .replacen(r#"moves: ["open", "add_strip"]"#, r#"moves: ["open", "add_strip", "close"]"#, 1);
    let record = verdict_with(closing.as_bytes(), Vec::new(), tools);
    log.check(
        outcome(&record) == Some(RuleOutcome::RejectedFalse),
        format!(
            "{STRIPS} with close: held_in_an_open_sector is false: {:?} {:?}",
            record.refused_at, record.rules
        ),
    );
    Ok(())
}

/// What the proof language has no form for loses a proof, and never makes one, and the verdict names it.
fn what_has_no_form_is_never_proven(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let app = app_of(EVERY_OPERATOR)?;
    let obligations = obligations_of(&app, Asking::OnePerRule);
    let no_form = obligations.iter().find(|one| one.rule.as_str() == "note_is_read");
    log.check(
        no_form.is_some_and(|one| one.questions == Err(NoQuestion::Untranslatable(Gap::Fold))),
        "a rule that folds over a list has no question, since a fold over one has no form here, and says it is the fold",
    );
    let has_form = obligations.iter().find(|one| one.rule.as_str() == "level_is_kept");
    log.check(
        has_form.is_some_and(|one| one.questions.is_ok()),
        "and one beside it still has, since what it reads does, whatever the moves' other values are",
    );
    let judged = judge(EVERY_OPERATOR, tools)?;
    log.check(
        outcome_of(&judged, "note_is_read") != Some(RuleOutcome::Proven),
        format!(
            "a rule with no question is not proven: {:?}",
            outcome_of(&judged, "note_is_read")
        ),
    );
    // The verdict the gate writes names the construct, so no rule goes to run time in silence (a Forum post).
    let record = verdict_with(spec_of(EVERY_OPERATOR)?.as_bytes(), Vec::new(), tools);
    let said = record
        .sheet
        .iter()
        .find(|line| line.contains("note_is_read explored to depth"));
    log.check(
        said.is_some_and(|line| line.contains("; platform_gap: fold: ")),
        format!("and the verdict's sheet names it as a platform gap: {said:?}"),
    );
    let kept = record
        .sheet
        .iter()
        .find(|line| line.contains("level_is_kept explored to depth"));
    log.check(
        kept.is_some_and(|line| !line.contains("platform_gap")),
        format!("and names none for the rule beside it: {kept:?}"),
    );
    Ok(())
}

/// A quotient or remainder by a literal has a form, truncated toward zero as the step divides: what holds of it is
/// proven, in a move or in a rule, what floored division would say instead is not, and a divisor that is not a literal
/// is still named as a gap.
fn quotients_by_a_literal_are_proven(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let judged = judge(QUOTIENTS, tools)?;
    for rule in [
        "half_is_kept",
        "rest_is_small",
        "neg_rounds_toward_none",
        "level_halves",
    ] {
        log.check(
            outcome_of(&judged, rule) == Some(RuleOutcome::Proven),
            format!("{QUOTIENTS}: {rule} is proven: {:?}", outcome_of(&judged, rule)),
        );
    }
    log.check(
        outcome_of(&judged, "neg_rounds_down") == Some(RuleOutcome::RejectedFalse),
        format!(
            "{QUOTIENTS}: neg_rounds_down, what flooring would say, is shown false: {:?}",
            outcome_of(&judged, "neg_rounds_down")
        ),
    );
    log.check(
        outcome_of(&judged, "ratio_is_kept") != Some(RuleOutcome::Proven),
        format!(
            "{QUOTIENTS}: ratio_is_kept, over a divisor that is not a literal, is not proven: {:?}",
            outcome_of(&judged, "ratio_is_kept")
        ),
    );
    let record = verdict_with(spec_of(QUOTIENTS)?.as_bytes(), Vec::new(), tools);
    let said = record
        .sheet
        .iter()
        .find(|line| line.contains("ratio_is_kept explored to depth"));
    log.check(
        said.is_some_and(|line| line.contains("; platform_gap: divide: ")),
        format!("{QUOTIENTS}: and the sheet names its divide as a platform gap: {said:?}"),
    );
    Ok(())
}

/// A list's length, appends, tails and joins have a form: what holds of them is proven, by induction over every move
/// that changes one, what a search shows false is rejected, what is false only past the search is not proven, and a
/// list's first item read in a rule is still named as a gap.
fn lists_have_a_form(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let judged = judge(LISTS, tools)?;
    for rule in ["marks_are_counted", "count_is_the_length"] {
        log.check(
            outcome_of(&judged, rule) == Some(RuleOutcome::Proven),
            format!("{LISTS}: {rule} is proven: {:?}", outcome_of(&judged, rule)),
        );
    }
    log.check(
        outcome_of(&judged, "marks_stay_single") == Some(RuleOutcome::RejectedFalse),
        format!(
            "{LISTS}: marks_stay_single is shown false: {:?}",
            outcome_of(&judged, "marks_stay_single")
        ),
    );
    log.check(
        !matches!(
            outcome_of(&judged, "marks_stay_short"),
            Some(RuleOutcome::Proven) | None
        ),
        format!(
            "{LISTS}: marks_stay_short, false past the search, is not proven: {:?}",
            outcome_of(&judged, "marks_stay_short")
        ),
    );
    let record = verdict_with(spec_of(LISTS)?.as_bytes(), Vec::new(), tools);
    let said = record
        .sheet
        .iter()
        .find(|line| line.contains("head_is_named explored to depth"));
    log.check(
        said.is_some_and(|line| line.contains("; platform_gap: head: ")),
        format!("{LISTS}: and a first item read in a rule is named as a platform gap: {said:?}"),
    );
    Ok(())
}

/// The facts a question says of a list sort hold together: with the empty list and ground terms of every list word
/// over it and over some list, Z3 finds no contradiction, and the same with the length of all but the first left
/// unguarded (which says the empty list's is below none) it does, so the query can see one.
fn list_facts_hold_together(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let app = app_of(LISTS)?;
    let obligations = obligations_of(&app, Asking::OnePerRule);
    let asked = obligations
        .iter()
        .find(|one| one.rule.as_str() == "count_is_the_length")
        .and_then(|one| one.questions.as_ref().ok())
        .and_then(|questions| questions.first())
        .ok_or_else(|| format!("{LISTS}: count_is_the_length has no question"))?;
    let lines: Vec<&str> = asked.lines().collect();
    let declared = lines
        .iter()
        .find_map(|line| line.strip_prefix("(declare-fun l_len_"))
        .and_then(|rest| rest.split_once(' '))
        .map(|(list, _)| list.to_string())
        .ok_or_else(|| format!("{LISTS}: count_is_the_length's question declares no list length"))?;
    let item = lines
        .iter()
        .find_map(|line| line.strip_prefix(&format!("(declare-fun l_nth_{declared} ({declared} Int) ")))
        .and_then(|rest| rest.strip_suffix(')'))
        .map(str::to_string)
        .ok_or_else(|| format!("{LISTS}: count_is_the_length's question declares no list item"))?;
    let word = |name: &str| format!("l_{name}_{declared}");
    let mut query: Vec<String> = lines
        .iter()
        .filter(|line| {
            line.starts_with("(declare-sort")
                || (line.starts_with("(declare-") && line.contains(" l_"))
                || (line.starts_with("(assert") && line.contains("l_of"))
        })
        .map(|line| line.to_string())
        .collect();
    let (len, nth, nil, app_word, tl, cat) = (word("len"), word("nth"), word("nil"), word("app"), word("tl"), word("cat"));
    query.push(format!("(declare-const {nil} {declared})"));
    query.push(format!("(assert (= ({len} {nil}) 0))"));
    query.push(format!("(declare-const g_list {declared})"));
    query.push(format!("(declare-const g_item {item})"));
    let mut at = 0;
    for base in [nil.clone(), String::from("g_list"), format!("({app_word} {nil} g_item)")] {
        for (term, sort) in [
            (format!("({len} ({tl} {base}))"), "Int"),
            (format!("({nth} ({tl} {base}) 0)"), item.as_str()),
            (format!("({len} ({cat} {base} {base}))"), "Int"),
            (format!("({nth} ({cat} {base} g_list) 0)"), item.as_str()),
            (format!("({len} ({app_word} {base} g_item))"), "Int"),
            (format!("({nth} ({app_word} {base} g_item) 0)"), item.as_str()),
        ] {
            query.push(format!("(declare-const g_{at} {sort})"));
            query.push(format!("(assert (= g_{at} {term}))"));
            at += 1;
        }
    }
    let held = query.join("\n");
    let unguarded = format!("{held}\n(assert (forall ((l_of {declared})) (= ({len} ({tl} l_of)) (- ({len} l_of) 1))))");
    let work = temper_ir::limits::Z3_WORK.value();
    let together = second_opinion_counted(tools, &held, work).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        together.0 != SecondOpinion::Agrees,
        format!("{LISTS}: the list facts with ground terms hold together: {:?}", together.0),
    );
    let apart = second_opinion_counted(tools, &unguarded, work).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        apart.0 == SecondOpinion::Agrees,
        format!(
            "{LISTS}: and with the unguarded length of all but the first, they don't: {:?}",
            apart.0
        ),
    );
    Ok(())
}

/// A set's size has a form: what holds of it is proven, by induction over every move that adds, takes out, joins,
/// meets or takes away, a set written with one item twice is counted once, what a search shows false is rejected, what
/// is false only past the search is not proven (one of them proven only if a written item were counted twice), and a
/// filtered set's size read in a rule is still named as a gap.
fn sizes_have_a_form(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let judged = judge(SIZES, tools)?;
    for rule in [
        "tags_are_counted",
        "count_is_the_size",
        "tags_never_empty",
        "none_holds_nothing",
        "picked_stays_single",
        "twice_counts_once",
    ] {
        log.check(
            outcome_of(&judged, rule) == Some(RuleOutcome::Proven),
            format!("{SIZES}: {rule} is proven: {:?}", outcome_of(&judged, rule)),
        );
    }
    log.check(
        outcome_of(&judged, "tags_stay_single") == Some(RuleOutcome::RejectedFalse),
        format!(
            "{SIZES}: tags_stay_single is shown false: {:?}",
            outcome_of(&judged, "tags_stay_single")
        ),
    );
    for rule in ["tags_stay_few", "written_twice_is_two"] {
        log.check(
            !matches!(outcome_of(&judged, rule), Some(RuleOutcome::Proven) | None),
            format!(
                "{SIZES}: {rule}, false past the search, is not proven: {:?}",
                outcome_of(&judged, rule)
            ),
        );
    }
    let record = verdict_with(spec_of(SIZES)?.as_bytes(), Vec::new(), tools);
    let said = record
        .sheet
        .iter()
        .find(|line| line.contains("filtered_is_named explored to depth"));
    log.check(
        said.is_some_and(|line| line.contains("; platform_gap: size: ")),
        format!("{SIZES}: and a filtered set's size read in a rule is named as a platform gap: {said:?}"),
    );
    Ok(())
}

/// A set with each item turned has a form: what holds of what it turns into is proven, by induction over every move,
/// what a search shows false is rejected, what is false only past the search is not proven (one of them proven if a
/// turned set held less than it does), and items turned into sets are still named as a gap.
fn transforms_have_a_form(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let judged = judge(TRANSFORMS, tools)?;
    for rule in ["shifted_are_above_one", "first_shift_stays"] {
        log.check(
            outcome_of(&judged, rule) == Some(RuleOutcome::Proven),
            format!("{TRANSFORMS}: {rule} is proven: {:?}", outcome_of(&judged, rule)),
        );
    }
    log.check(
        outcome_of(&judged, "shifted_stay_small") == Some(RuleOutcome::RejectedFalse),
        format!(
            "{TRANSFORMS}: shifted_stay_small is shown false: {:?}",
            outcome_of(&judged, "shifted_stay_small")
        ),
    );
    for rule in ["shifted_stay_few", "turned_stay_few"] {
        log.check(
            !matches!(outcome_of(&judged, rule), Some(RuleOutcome::Proven) | None),
            format!(
                "{TRANSFORMS}: {rule}, false past the search, is not proven: {:?}",
                outcome_of(&judged, rule)
            ),
        );
    }
    let record = verdict_with(spec_of(TRANSFORMS)?.as_bytes(), Vec::new(), tools);
    let said = record
        .sheet
        .iter()
        .find(|line| line.contains("turned_sets_are_named explored to depth"));
    log.check(
        said.is_some_and(|line| line.contains("; platform_gap: transform: ")),
        format!("{TRANSFORMS}: and items turned into sets are named as a platform gap: {said:?}"),
    );
    Ok(())
}

/// The library's digest, format and calendar parts have a form, read in guards (a rule can't read them): a guard none
/// of them can make hold is proven never to, one that holds within the search's depth is shown false, one that holds
/// only past it (an hour of 23, a year before 1970, a label's digest equal to a text) is not proven never to, and a
/// template filled short stays a gap.
fn library_parts_have_a_form(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let judged = judge(LIBRARY, tools)?;
    for rule in ["dial_holds", "calendar_holds", "digests_agree", "formats_agree"] {
        log.check(
            outcome_of(&judged, rule) == Some(RuleOutcome::Proven),
            format!("{LIBRARY}: {rule} is proven: {:?}", outcome_of(&judged, rule)),
        );
    }
    for rule in ["first_never_seen", "never_thursday"] {
        log.check(
            outcome_of(&judged, rule) == Some(RuleOutcome::RejectedFalse),
            format!("{LIBRARY}: {rule} is shown false: {:?}", outcome_of(&judged, rule)),
        );
    }
    for rule in ["never_late", "never_old", "never_hit"] {
        log.check(
            !matches!(outcome_of(&judged, rule), Some(RuleOutcome::Proven) | None),
            format!(
                "{LIBRARY}: {rule}, false past the search, is not proven: {:?}",
                outcome_of(&judged, rule)
            ),
        );
    }
    log.check(
        !matches!(outcome_of(&judged, "never_misformatted"), Some(RuleOutcome::Proven) | None),
        format!(
            "{LIBRARY}: and a template filled short stays a gap, never proven: {:?}",
            outcome_of(&judged, "never_misformatted")
        ),
    );
    Ok(())
}

/// A rule asked over a move that left a condition out, with no run found and no proof, is not sent to run time in
/// silence: its sheet line names the construct and the move. A proven rule over the same moves names nothing, and nor
/// does an open rule on a record no such move writes.
fn dropped_conditions_are_named(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let record = verdict_with(spec_of(DROPPED)?.as_bytes(), Vec::new(), tools);
    let line_of = |rule: &str| {
        record
            .sheet
            .iter()
            .find(|line| line.contains(&format!("| {rule} explored to depth")))
            .cloned()
    };
    for (rule, said) in [
        (
            "never_risky",
            "; platform_gap: stops_in_a_body: move risk dropped a condition reading ",
        ),
        (
            "never_odd",
            "; platform_gap: transform: move odd_out dropped a condition reading ",
        ),
    ] {
        let line = line_of(rule);
        log.check(
            line.as_deref().is_some_and(|line| line.contains(said)),
            format!("{DROPPED}: {rule}, asked over a move that left a condition out, names it: {line:?}"),
        );
    }
    for rule in ["n_stays_up", "tag_stays_small"] {
        let line = line_of(rule);
        log.check(
            line.as_deref().is_some_and(|line| !line.contains("platform_gap")),
            format!("{DROPPED}: and {rule}, proven or on a record no such move writes, names none: {line:?}"),
        );
    }
    let judged = judge(DROPPED, tools)?;
    log.check(
        outcome_of(&judged, "n_stays_up") == Some(RuleOutcome::Proven),
        format!("{DROPPED}: n_stays_up is proven: {:?}", outcome_of(&judged, "n_stays_up")),
    );
    Ok(())
}

/// A move's conditions said inside a body over a set's items are its conditions: rules true only because a filter, a
/// mapBy and an exists stop on a key the map doesn't hold are proven, and no line names a gap. Rules false only past the
/// search's depth are not: a copy that held of no shelf, or of every number rather than every key, or an exists said to
/// read every key, would prove them.
fn bodies_say_each_items_conditions(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let judged = judge(BODIES, tools)?;
    for rule in ["kept_are_in_m", "copied_keys_are_in_m", "checked_has_a_key_in_m"] {
        log.check(
            outcome_of(&judged, rule) == Some(RuleOutcome::Proven),
            format!("{BODIES}: {rule} is proven: {:?}", outcome_of(&judged, rule)),
        );
    }
    for rule in ["copies_hold_one_key", "copied_m_holds_seven", "checked_keys_are_in_m"] {
        log.check(
            outcome_of(&judged, rule) == Some(RuleOutcome::RuntimeEnforced),
            format!(
                "{BODIES}: {rule}, false past the search's depth, is not proven: {:?}",
                outcome_of(&judged, rule)
            ),
        );
    }
    let record = verdict_with(spec_of(BODIES)?.as_bytes(), Vec::new(), tools);
    let named: Vec<&String> = record
        .sheet
        .iter()
        .filter(|line| line.contains("platform_gap"))
        .collect();
    log.check(named.is_empty(), format!("{BODIES}: no rule names a gap: {named:?}"));
    Ok(())
}

/// The facts the questions say of calendar parts hold together: with ground terms of each part and quotient at the
/// first time the calendar counts, the time none and the last time, Z3 finds no contradiction, and the same with a day
/// of 32 it does, so the query can see one.
fn calendar_facts_hold_together(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let app = app_of(LIBRARY)?;
    let obligations = obligations_of(&app, Asking::OnePerRule);
    let mut lines: Vec<String> = Vec::new();
    for asked in obligations
        .iter()
        .filter_map(|one| one.questions.as_ref().ok())
        .flatten()
    {
        for line in asked.lines() {
            if !lines.iter().any(|seen| seen == line) {
                lines.push(line.to_string());
            }
        }
    }
    let words: Vec<String> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("(declare-fun "))
        .filter_map(|rest| rest.strip_suffix(" (Int) Int)"))
        .filter(|name| ["g_year", "g_month", "g_day"].contains(name) || name.starts_with("q_by_"))
        .map(String::from)
        .collect();
    for each in ["g_year", "g_month", "g_day", "q_by_3600000", "q_by_86400000", "q_by_7"] {
        if !words.iter().any(|word| word == each) {
            return Err(format!("{LIBRARY}: no question declares {each}"));
        }
    }
    let mut query: Vec<String> = words
        .iter()
        .map(|word| format!("(declare-fun {word} (Int) Int)"))
        .collect();
    query.extend(
        lines
            .iter()
            .filter(|line| line.starts_with("(assert (forall ((cal_of") || line.starts_with("(assert (forall ((q_of"))
            .cloned(),
    );
    let mut at = 0;
    for time in ["(- 103417491225600000)", "0", "9119954545629175807"] {
        for word in &words {
            query.push(format!("(declare-const g_{at} Int)"));
            query.push(format!("(assert (= g_{at} ({word} {time})))"));
            at += 1;
        }
    }
    let holds = query.join("\n");
    let off = format!("{holds}\n(assert (= (g_day 0) 32))");
    let work = temper_ir::limits::Z3_WORK.value();
    let together = second_opinion_counted(tools, &holds, work).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        together.0 != SecondOpinion::Agrees,
        format!("{LIBRARY}: the calendar facts with ground terms hold together: {:?}", together.0),
    );
    let apart = second_opinion_counted(tools, &off, work).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        apart.0 == SecondOpinion::Agrees,
        format!("{LIBRARY}: and with a day of 32, they don't: {:?}", apart.0),
    );
    Ok(())
}

/// The facts the questions say of a set sort hold together: with the empty set and ground terms of every set word over
/// it and over some set, Z3 finds no contradiction, and the same with the size of a set with one taken out left
/// unguarded (which says the empty set less one has a size below none) it does, so the query can see one.
fn set_facts_hold_together(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let app = app_of(SIZES)?;
    let obligations = obligations_of(&app, Asking::OnePerRule);
    let mut lines: Vec<String> = Vec::new();
    for asked in obligations
        .iter()
        .filter_map(|one| one.questions.as_ref().ok())
        .flatten()
    {
        for line in asked.lines() {
            if !lines.iter().any(|seen| seen == line) {
                lines.push(line.to_string());
            }
        }
    }
    let declared = lines
        .iter()
        .find_map(|line| line.strip_prefix("(declare-fun ss_n_"))
        .and_then(|rest| rest.split_once(' '))
        .map(|(set, _)| set.to_string())
        .ok_or_else(|| format!("{SIZES}: no question declares a set size"))?;
    let (held, item) = lines
        .iter()
        .find_map(|line| {
            line.strip_prefix("(declare-fun ")
                .and_then(|rest| rest.split_once(&format!(" ({declared} ")))
                .filter(|(name, _)| name.starts_with("sm_"))
                .and_then(|(name, rest)| rest.strip_suffix(") Bool)").map(|item| (name.to_string(), item.to_string())))
        })
        .ok_or_else(|| format!("{SIZES}: no question declares membership of {declared}"))?;
    let word = |name: &str| format!("ss_{name}_{declared}");
    let (n, empty, with, without, joined, met, less) = (
        word("n"),
        word("e"),
        word("i"),
        word("d"),
        word("u"),
        word("m"),
        word("x"),
    );
    for each in [&n, &empty, &with, &without, &joined, &met, &less] {
        if !lines.iter().any(|line| line.starts_with("(declare-") && line.contains(&format!(" {each} "))) {
            return Err(format!("{SIZES}: no question declares {each}"));
        }
    }
    let mut query: Vec<String> = lines
        .iter()
        .filter(|line| {
            line.starts_with("(declare-sort")
                || (line.starts_with("(declare-") && (line.contains(" ss_") || line.contains(" sm_")))
                || line.starts_with("(assert (forall ((s_of")
                || line.starts_with("(assert (forall ((s_at")
                || line.starts_with(&format!("(assert (= ({n} {empty}) 0))"))
        })
        .cloned()
        .collect();
    query.push(format!("(declare-const g_set {declared})"));
    query.push(format!("(declare-const g_item {item})"));
    let mut at = 0;
    for base in [empty.clone(), String::from("g_set"), format!("({with} {empty} g_item)")] {
        for made in [
            format!("({with} {base} g_item)"),
            format!("({without} {base} g_item)"),
            format!("({joined} {base} g_set)"),
            format!("({met} {base} g_set)"),
            format!("({less} {base} g_set)"),
        ] {
            query.push(format!("(declare-const g_{at} Int)"));
            query.push(format!("(assert (= g_{at} ({n} {made})))"));
            query.push(format!("(declare-const g_{at}_held Bool)"));
            query.push(format!("(assert (= g_{at}_held ({held} {made} g_item)))"));
            at += 1;
        }
    }
    let holds = query.join("\n");
    let unguarded =
        format!("{holds}\n(assert (forall ((s_of {declared}) (s_item {item})) (= ({n} ({without} s_of s_item)) (- ({n} s_of) 1))))");
    let work = temper_ir::limits::Z3_WORK.value();
    let together = second_opinion_counted(tools, &holds, work).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        together.0 != SecondOpinion::Agrees,
        format!("{SIZES}: the set facts with ground terms hold together: {:?}", together.0),
    );
    let apart = second_opinion_counted(tools, &unguarded, work).map_err(|failure| format!("{failure:?}"))?;
    log.check(
        apart.0 == SecondOpinion::Agrees,
        format!(
            "{SIZES}: and with the unguarded size of a set less one, they don't: {:?}",
            apart.0
        ),
    );
    Ok(())
}

/// Each rule proved on its own thread and taken in the app's order is what one rule after another proves, field by field.
fn proofs_side_by_side_are_proofs_in_turn(tools: &Tools, log: &mut Log) -> Result<(), String> {
    for path in [LAMPS, ALL_PROVEN, EVERY_OPERATOR] {
        let app = app_of(path)?;
        let questions: Vec<RuleQuestions> = questions_of(&app, temper_check::obligation::Asking::OnePerRule)
            .into_iter()
            .filter(|(_, why)| why.is_none())
            .map(|(question, _)| question)
            .collect();
        let in_turn = prove_app(tools, &questions, &ProofBudget::CALIBRATED, &mut ProofStore::default())
            .map_err(|failure| format!("{path}: {failure:?}"))?;
        let side_by_side = prove_app_on(
            tools,
            &questions,
            &ProofBudget::CALIBRATED,
            &mut ProofStore::default(),
            true,
        )
        .map_err(|failure| format!("{path}: {failure:?}"))?;
        log.check(
            side_by_side == in_turn,
            format!(
                "{path}: {} rules proved side by side, as one after another",
                questions.len()
            ),
        );
    }
    Ok(())
}

/// An action past the budget is shown enabled by a run a solver plans: the lamp's fit has 16,384 assignments of its
/// inputs, so the first search stops before any state, and with no solver fit and every move after it stay not shown,
/// none called dead. With solvers, fit and every other move are shown, each by a run replayed through the step.
fn an_action_past_the_budget_is_shown_by_a_planned_run(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let app = app_of(LAMP_PAST_BUDGET)?;
    let not_shown = |lines: &[String]| -> Vec<String> {
        lines
            .iter()
            .filter(|line| line.starts_with("vacuity: vacuity not shown for "))
            .cloned()
            .collect()
    };
    let alone = vacuity_of(&app).map_err(|failure| format!("{LAMP_PAST_BUDGET}: {failure:?}"))?;
    let alone_not_shown = not_shown(&alone);
    log.check(
        ["fit", "switch_on"].iter().all(|action| {
            alone_not_shown
                .iter()
                .any(|line| line.contains(&format!("for {action}: its search stopped at its budget")))
        }),
        format!("{LAMP_PAST_BUDGET} with no solver: fit and switch_on are not shown, and neither is dead: {alone:?}"),
    );
    let with = vacuity_with(&app, Some(tools)).map_err(|failure| format!("{LAMP_PAST_BUDGET}: {failure:?}"))?;
    let shown = with.iter().any(|line| {
        line.starts_with("vacuity: shown enabled by runs a solver planned, each replayed through the step")
            && line.contains("fit (")
    });
    log.check(
        shown && not_shown(&with).is_empty(),
        format!("{LAMP_PAST_BUDGET} with solvers: fit is shown by a planned run, and every move after it: {with:?}"),
    );
    Ok(())
}

pub fn run(tools: &Tools, log: &mut Log) -> Result<(), String> {
    proofs_side_by_side_are_proofs_in_turn(tools, log)?;
    what_has_no_form_is_never_proven(tools, log)?;
    quotients_by_a_literal_are_proven(tools, log)?;
    lists_have_a_form(tools, log)?;
    list_facts_hold_together(tools, log)?;
    sizes_have_a_form(tools, log)?;
    set_facts_hold_together(tools, log)?;
    transforms_have_a_form(tools, log)?;
    library_parts_have_a_form(tools, log)?;
    calendar_facts_hold_together(tools, log)?;
    dropped_conditions_are_named(tools, log)?;
    bodies_say_each_items_conditions(tools, log)?;
    each_rule_ends_as_written(tools, log)?;
    a_rule_past_its_budget_is_searched_again(tools, log)?;
    a_move_that_never_commits_is_refused(tools, log)?;
    a_rule_over_each_child_and_its_parent_is_proven(tools, log)?;
    an_action_past_the_budget_is_shown_by_a_planned_run(tools, log)?;
    names_a_solver_keeps_are_renamed(log)?;
    a_search_past_its_budget_says_so(tools, log)?;
    a_rule_stopped_short_is_runtime_enforced(tools, log)?;
    a_stored_proof_goes_with_its_obligation(tools, log)?;
    the_gate_writes_each_verdict(tools, log)?;
    the_sides_of_the_step_agree(tools, log)
}
