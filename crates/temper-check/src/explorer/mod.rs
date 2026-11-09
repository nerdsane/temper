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

/*@ data { @*/

/// One report per rule, in the app's order, one for each set of types that send and that no rule's search
/// holds, and what no search reached among the states it expanded, which each report counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppReport<M> {
    pub rules: Vec<Report<M>>,
    pub sends: Vec<Report<M>>,
    pub states: u64,
    pub never_enabled: Vec<String>,
    pub never_taken: Vec<String>,
}

/// Which list of a report a total reads.
#[derive(Clone, Copy)]
enum Listed {
    NeverEnabled,
    NeverTaken,
}

/*@ } @*/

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
    app_report_of(rules, sends, facts.actions.as_slice(), facts.branches.as_slice())
}

/*@ verus! { @*/

/*@
/// This text is one of these.
pub open spec fn has_text(list: Seq<String>, text: Seq<char>) -> bool {
    exists|at: int| 0 <= at < list.len() && #[trigger] list[at]@ == text
}

spec fn listed<M>(report: Report<M>, which: Listed) -> Seq<String> {
    match which {
        Listed::NeverEnabled => report.never_enabled@,
        Listed::NeverTaken => report.never_taken@,
    }
}

/// Every one of these reports lists this text.
spec fn each_lists<M>(reports: Seq<Report<M>>, which: Listed, text: Seq<char>) -> bool {
    forall|at: int| 0 <= at < reports.len() ==> has_text(listed(#[trigger] reports[at], which), text)
}

/// These are exactly the names every report lists.
spec fn are_what_all_list<M>(rules: Seq<Report<M>>, sends: Seq<Report<M>>, which: Listed, names: Seq<String>, kept: Seq<String>) -> bool {
    &&& forall|place: int| 0 <= place < kept.len() ==> {
        &&& has_text(names, #[trigger] kept[place]@)
        &&& each_lists(rules, which, kept[place]@)
        &&& each_lists(sends, which, kept[place]@)
    }
    &&& forall|at: int| 0 <= at < names.len() && each_lists(rules, which, #[trigger] names[at]@) && each_lists(sends, which, names[at]@)
        ==> has_text(kept, names[at]@)
}

/// What these reports' states come to, a total past what a `u64` holds being that much.
pub open spec fn states_of<M>(reports: Seq<Report<M>>) -> nat
    decreases reports.len(),
{
    if reports.len() == 0 {
        0
    } else {
        (states_of(reports.drop_last()) + reports.last().states) as nat
    }
}

spec fn most_of_a_u64(total: int) -> u64 {
    if total > u64::MAX { u64::MAX } else { total as u64 }
}
@*/

fn is_one_of(list: &[String], text: &str) -> bool /*@ named found @*/
/*@ ensures found == has_text(list@, text@), @*/
{
    for one in /*@ it: @*/ list.iter()
    /*@ invariant forall|at: int| 0 <= at < it.index@ ==> #[trigger] list@[at]@ != text@, @*/
    {
        /*@ proof { assert(list@[it.index@ as int] == *one); } @*/
        if one.as_str() == text {
            return true;
        }
    }
    false
}

fn each_lists_it<M>(reports: &[Report<M>], which: Listed, text: &str) -> bool /*@ named all @*/
/*@ ensures all == each_lists(reports@, which, text@), @*/
{
    for report in /*@ it: @*/ reports.iter()
    /*@ invariant forall|at: int| 0 <= at < it.index@ ==> has_text(listed(#[trigger] reports@[at], which), text@), @*/
    {
        /*@ proof { assert(reports@[it.index@ as int] == *report); } @*/
        let list = match which {
            Listed::NeverEnabled => report.never_enabled.as_slice(),
            Listed::NeverTaken => report.never_taken.as_slice(),
        };
        if !is_one_of(list, text) {
            return false;
        }
    }
    true
}

fn what_all_list<M>(rules: &[Report<M>], sends: &[Report<M>], which: Listed, names: &[String]) -> Vec<String> /*@ named kept @*/
/*@ ensures are_what_all_list(rules@, sends@, which, names@, kept@), @*/
{
    let mut kept: Vec<String> = Vec::new();
    for name in /*@ it: @*/ names.iter()
    /*@
        invariant
            forall|place: int| 0 <= place < kept@.len() ==> {
                &&& has_text(names@, #[trigger] kept@[place]@)
                &&& each_lists(rules@, which, kept@[place]@)
                &&& each_lists(sends@, which, kept@[place]@)
            },
            forall|at: int| 0 <= at < it.index@ && each_lists(rules@, which, #[trigger] names@[at]@) && each_lists(sends@, which, names@[at]@)
                ==> has_text(kept@, names@[at]@),
    @*/
    {
        /*@ let ghost before = kept@; @*/
        /*@ proof { assert(names@[it.index@ as int] == *name); assert(has_text(names@, name@)); } @*/
        if each_lists_it(rules, which, name.as_str()) && each_lists_it(sends, which, name.as_str()) {
            let copy = name.clone();
            /*@ proof { assert(copy@ == name@); } @*/
            kept.push(copy);
            /*@
            proof {
                assert forall|place: int| 0 <= place < kept@.len() implies {
                    &&& has_text(names@, #[trigger] kept@[place]@)
                    &&& each_lists(rules@, which, kept@[place]@)
                    &&& each_lists(sends@, which, kept@[place]@)
                } by {
                    if place < before.len() {
                        assert(kept@[place] == before[place]);
                    } else {
                        assert(kept@[place] == copy);
                    }
                }
                assert forall|at: int| 0 <= at < it.index@ + 1 && each_lists(rules@, which, #[trigger] names@[at]@) && each_lists(sends@, which, names@[at]@)
                    implies has_text(kept@, names@[at]@) by {
                    if at < it.index@ {
                        assert(has_text(before, names@[at]@));
                        let place = choose|place: int| 0 <= place < before.len() && #[trigger] before[place]@ == names@[at]@;
                        assert(kept@[place] == before[place]);
                    } else {
                        assert(kept@[before.len() as int]@ == names@[at]@);
                    }
                }
            }
            @*/
        }
    }
    kept
}

fn states_in<M>(reports: &[Report<M>], total: u64) -> u64 /*@ named made @*/
/*@ ensures made == most_of_a_u64(total as int + states_of(reports@) as int), @*/
{
    let mut made = total;
    for report in /*@ it: @*/ reports.iter()
    /*@ invariant made == most_of_a_u64(total as int + states_of(reports@.take(it.index@ as int)) as int), @*/
    {
        /*@ let ghost at = it.index@ as int; @*/
        made = made.saturating_add(report.states);
        /*@
        proof {
            let upto = reports@.take(at + 1);
            assert(upto.drop_last() =~= reports@.take(at));
            assert(upto.last() == *report);
        }
        @*/
    }
    /*@ proof { assert(reports@.take(reports@.len() as int) =~= reports@); } @*/
    made
}

/// What a whole app's searches add up to: how many states they claim, and what none of them reached among the states
/// it expanded.
fn app_report_of<M>(
    rules: Vec<Report<M>>,
    sends: Vec<Report<M>>,
    actions: &[String],
    branches: &[String],
) -> AppReport<M> /*@ named made @*/
/*@
    ensures
        made.rules@ == rules@,
        made.sends@ == sends@,
        made.states == most_of_a_u64(states_of(rules@) as int + states_of(sends@) as int),
        are_what_all_list(rules@, sends@, Listed::NeverEnabled, actions@, made.never_enabled@),
        are_what_all_list(rules@, sends@, Listed::NeverTaken, branches@, made.never_taken@),
@*/
{
    let in_rules = states_in(rules.as_slice(), 0);
    let states = states_in(sends.as_slice(), in_rules);
    /*@
    proof {
        let (one, two) = (states_of(rules@) as int, states_of(sends@) as int);
        assert(most_of_a_u64(most_of_a_u64(one) as int + two) == most_of_a_u64(one + two));
    }
    @*/
    let never_enabled = what_all_list(rules.as_slice(), sends.as_slice(), Listed::NeverEnabled, actions);
    let never_taken = what_all_list(rules.as_slice(), sends.as_slice(), Listed::NeverTaken, branches);
    AppReport {
        states,
        never_enabled,
        never_taken,
        rules,
        sends,
    }
}

/*@ } @*/
