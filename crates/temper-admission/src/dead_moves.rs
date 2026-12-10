//! The actions no move of which can ever commit, as a solver shows them (S-VERIFY-10): what a rule's proof over such an
//! action holds of is nothing, so admission refuses the action rather than let a verdict read as proven of it.
//!
//! The question is the rules' own, of a step rule that no move of the action is taken, on the app holding that action
//! alone: it can hold just where some state lets a move of it through its guard and its step. Where cvc5 shows each case
//! of it can't, no state does. One it could not answer, or that ran out of its budget, says nothing, so the action
//! stands. A contradiction in how the questions write a move then refuses the bundle, never reads as a proof.

use temper_check::obligation::{Asking, obligations_of};
use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::Effect;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::values::{Name, Value};

use crate::explore_app::action_label;
use crate::proof_budget::ProofBudget;
use crate::solvers::{Answer, Tools, ask_cvc5_counted};

/// Why the action at this place in the app can never commit, as a refusal says it; none where a solver did not show it.
pub fn never_commits(app: &App, place: usize, tools: &Tools) -> Option<String> {
    let action = app.actions.get(place)?;
    let name = Name::parse("no_move_taken").ok()?;
    let never = Rule {
        name: name.clone(),
        sentence: Sentence("No move of this action is taken.".into()),
        form: RuleForm::Step {
            record: action.record.clone(),
            holds: Expr::Literal(Value::Bool(false)),
        },
        helper_facts: Vec::new(),
        proof_steps: Vec::new(),
        leads_to_outline: Vec::new(),
    };
    let alone = App {
        actions: vec![action.clone()],
        rules: vec![never],
        ..app.clone()
    };
    let asked = obligations_of(&alone, Asking::OnePerMove)
        .into_iter()
        .find(|one| one.rule == name)?;
    let questions = asked.questions.ok()?;
    if questions.is_empty() {
        return None;
    }
    for question in &questions {
        match ask_cvc5_counted(tools, question, ProofBudget::CALIBRATED.cvc5_per_rule) {
            Ok((Answer::Unsat { .. }, _)) => {}
            Ok((Answer::Sat | Answer::Unknown | Answer::BudgetExhausted, _)) | Err(_) => return None,
        }
    }
    let mut why = format!(
        "no move of {} can ever commit: a solver finds no state where its guard and its step both let one through, so \
         a rule over it would hold of nothing",
        action_label(app, action)
    );
    // A put of a child is a make, which the step refuses where that child is there already (S-COMMIT-04): a guard that
    // needs the child then stops every move, the commonest way to write such an action.
    let made: Vec<&str> = action
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Spawn { record, .. } => Some(record.as_str()),
            Effect::Set { .. } => None,
        })
        .collect();
    if let Some(record) = made.first() {
        why.push_str(&format!(
            "; its put of a {record} makes a new one, which is refused where that {record} is there already, so a \
             guard that needs it stops every move (set changes one that is there)"
        ));
    }
    Some(why)
}

/// Why the first action of the app that can never commit is refused, in the app's order; none where a solver showed
/// none of them.
pub fn first_never_committing(app: &App, tools: &Tools) -> Option<String> {
    (0..app.actions.len()).find_map(|place| never_commits(app, place, tools))
}
