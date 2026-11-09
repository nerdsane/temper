//! The explorer: a breadth-first search over any step function, one level at a time (S-VERIFY-04).
//!
//! It runs first at admission, to return a concrete run for a false rule, and it gives no verdict: all
//! it can say is "explored to depth N". One search runs per rule, over the records that rule mentions,
//! and one over any types that send and that no rule's search holds, since a send is a claim of its own
//! (S-WORK-12). Every bound it holds to is printed. Work counts in explored states, each stored state and
//! each move tried counting as one, and in bytes per stored state, and nothing here can read a clock.
//!
//! The core is sequential, so the same step gives the same report and the same first bad run however
//! many workers a shell may run over parts of the frontier. It follows the search and the report that
//! C-12's Lean proof states for any step function.
//!
//! - `bounds`: what one search runs over, worked out from a rule.
//! - `store`: the full canonical bytes of every state.
//! - `search`: the search itself.
//! - `liveness`: what must eventually happen, under the one fairness predicate.
//! - `replay`: what every reported run goes through before it counts.
//! - `report`: what a search claims, exactly.

pub mod bounds;
pub mod coverage;
pub mod liveness;
pub mod replay;
pub mod report;
pub mod search;
pub mod store;

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::limits::{
    BYTES_PER_EXPLORED_STATE, Bytes, Count, EXPLORED_STATES_PER_RULE, EXPLORED_STATES_WHOLE_APP, Levels,
};
use temper_step::explore::{ExploreStep, RuleKind};

use bounds::{instance_for, sends_no_rule_reaches};
use report::{BudgetKind, Report};
use search::{SearchLimits, Shortcut, search, search_sends};

/// What an app may spend on exploring, in the units B-04 names. These are calibrated once on the
/// reference machine, and the per-app total does not scale with the number of rules (B-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub max_depth: Levels,
    pub states_per_rule: Count,
    pub states_per_app: Count,
    pub bytes_per_state: Bytes,
}

impl Budget {
    /// What every app gets. Only its states and its bytes stop a search, so no depth bound is set.
    pub const CALIBRATED: Budget = Budget {
        max_depth: Levels(u64::MAX),
        states_per_rule: EXPLORED_STATES_PER_RULE.value(),
        states_per_app: EXPLORED_STATES_WHOLE_APP.value(),
        bytes_per_state: BYTES_PER_EXPLORED_STATE.value(),
    };
}

/// One report per rule, in the app's order, one for each set of types that send and that no rule's search
/// holds, and what no search ever reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppReport<M> {
    pub rules: Vec<Report<M>>,
    pub sends: Vec<Report<M>>,
    pub states: u64,
    pub never_enabled: Vec<String>,
    pub never_taken: Vec<String>,
}

impl<M> AppReport<M> {
    /// The first search that ran out of a budget, by the name of its rule or its sends, with that budget.
    /// An app with one is refused.
    pub fn out_of_budget(&self) -> Option<(&str, BudgetKind)> {
        self.rules
            .iter()
            .chain(&self.sends)
            .find_map(|report| Some((report.rule.as_deref()?, report.out_of_budget()?)))
    }
}

/// Explores every rule of an app, each with the budget a rule has and with what is left of the app's.
pub fn explore_app<S: ExploreStep>(step: &S, budget: &Budget) -> AppReport<S::Move> {
    let facts = step.facts();
    let limits_with = |left: u64| {
        let (max_states, states_budget) = if left < budget.states_per_rule.0 {
            (Count(left), BudgetKind::StatesPerApp)
        } else {
            (budget.states_per_rule, BudgetKind::StatesPerRule)
        };
        SearchLimits {
            max_depth: budget.max_depth,
            max_states,
            states_budget,
            bytes_per_state: budget.bytes_per_state,
        }
    };
    let mut left = budget.states_per_app.0;
    let mut rules = Vec::new();
    for (index, rule) in facts.rules.iter().enumerate() {
        let instance = instance_for(&facts, rule);
        let limits = limits_with(left);
        let searched = match rule.kind {
            RuleKind::Safety => search(step, &instance, Some(index), Shortcut::Renaming, &limits),
            RuleKind::Liveness => liveness::search_liveness(step, &instance, index, &limits),
        };
        left = left.saturating_sub(searched.report.spent());
        rules.push(searched.report);
    }
    let mut sends = Vec::new();
    for unreached in sends_no_rule_reaches(&facts) {
        let instance = instance_for(&facts, &unreached);
        let mut report = search_sends(step, &instance, &limits_with(left)).report;
        report.rule = Some(unreached.name);
        left = left.saturating_sub(report.spent());
        sends.push(report);
    }
    let reached_by_none = |list: fn(&Report<S::Move>) -> &Vec<String>, names: &Vec<String>| -> Vec<String> {
        let never = names
            .iter()
            .filter(|name| rules.iter().chain(&sends).all(|report| list(report).contains(name)));
        never.cloned().collect()
    };
    AppReport {
        states: rules
            .iter()
            .chain(&sends)
            .fold(0, |total, report| total.saturating_add(report.states)),
        never_enabled: reached_by_none(|rule| &rule.never_enabled, &facts.actions),
        never_taken: reached_by_none(|rule| &rule.never_taken, &facts.branches),
        rules,
        sends,
    }
}
