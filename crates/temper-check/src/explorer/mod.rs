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
use temper_step::explore::{AppFacts, ExploreStep, Instance, Renaming, RuleFacts, RuleKind, Taken};

use bounds::{instance_for, sends_no_rule_reaches};
use replay::run_that_breaks_the_rule;
use report::{BrokenRun, BudgetKind, Defect, Ending, Report};
use search::{SearchLimits, Shortcut, action_assignments, search, search_sends};

/*@ data { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub max_depth: Levels,
    pub states_per_rule: Count,
    pub states_per_app: Count,
    pub bytes_per_state: Bytes,
}

/*@ } @*/

impl Budget {
    pub const CALIBRATED: Budget = Budget {
        max_depth: Levels(u64::MAX),
        states_per_rule: EXPLORED_STATES_PER_RULE.value(),
        states_per_app: EXPLORED_STATES_WHOLE_APP.value(),
        bytes_per_state: BYTES_PER_EXPLORED_STATE.value(),
    };
}

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppReport<M> {
    pub rules: Vec<Report<M>>,
    pub sends: Vec<Report<M>>,
    pub states: u64,
    pub never_enabled: Vec<String>,
    pub never_taken: Vec<String>,
}

#[derive(Clone, Copy)]
enum Listed {
    NeverEnabled,
    NeverTaken,
}

/*@ } @*/

impl<M> AppReport<M> {
    pub fn out_of_budget(&self) -> Option<(&str, BudgetKind)> {
        self.rules
            .iter()
            .chain(&self.sends)
            .find_map(|report| Some((report.rule.as_deref()?, report.out_of_budget()?)))
    }
}

struct OnThisApp<'s, S: ExploreStep> {
    step: &'s S,
    facts: AppFacts<S::Value>,
    sends: Vec<RuleFacts>,
}

impl<S: ExploreStep> SearchesOfAnApp<S::Move> for OnThisApp<'_, S> {
    fn rules(&self) -> usize {
        self.facts.rules.len()
    }

    fn sends(&self) -> usize {
        self.sends.len()
    }

    fn search_rule(&mut self, at: usize, limits: &SearchLimits) -> Option<Report<S::Move>> {
        let rule = self.facts.rules.get(at)?;
        let instance = instance_for(&self.facts, rule);
        let searched = match rule.kind {
            RuleKind::Safety => search(self.step, &instance, Some(at), Shortcut::Renaming, limits),
            RuleKind::Liveness => liveness::search_liveness(self.step, &instance, at, limits),
        };
        Some(searched.report)
    }

    fn search_send(&mut self, at: usize, limits: &SearchLimits) -> Option<Report<S::Move>> {
        let unreached = self.sends.get(at)?;
        let instance = instance_for(&self.facts, unreached);
        let mut report = search_sends(self.step, &instance, limits).report;
        report.rule = Some(unreached.name.clone());
        Some(report)
    }
}

pub fn explore_app<S: ExploreStep>(step: &S, budget: &Budget) -> AppReport<S::Move> {
    let facts = step.facts();
    let sends = sends_no_rule_reaches(&facts);
    let mut searches = OnThisApp {
        step,
        facts: facts.clone(),
        sends,
    };
    let (rules, sends) = spending(&mut searches, budget);
    app_report_of(rules, sends, facts.actions.as_slice(), facts.branches.as_slice())
}

/// The actions a rule's search can't list the inputs of under the budget, by their place among the app's: those that
/// stop its first search with none of its states explored (S-VERIFY-04).
pub fn actions_past_budget<S: ExploreStep>(step: &S, rule: usize, budget: &Budget) -> Vec<usize> {
    let facts = step.facts();
    let Some(of_rule) = facts.rules.get(rule) else {
        return Vec::new();
    };
    let instance = instance_for(&facts, of_rule);
    (0..facts.actions.len())
        .filter(|&action| {
            let fits = action_assignments(&facts, &instance, action)
                .is_some_and(|product| product <= budget.states_per_rule.0);
            !fits && step.action_runs_in(action, &instance)
        })
        .collect()
}

/// One safety rule's search on its own, under what is left of the app's budget: the part of a rule's second search
/// that explores, with the actions past the budget untried, its other actions as its first search does (S-VERIFY-04). A
/// liveness rule has none.
pub fn search_one_rule<S: ExploreStep>(step: &S, rule: usize, budget: &Budget, left: u64) -> Option<Report<S::Move>> {
    let facts = step.facts();
    let of_rule = facts.rules.get(rule)?;
    if !matches!(of_rule.kind, RuleKind::Safety) {
        return None;
    }
    let instance = instance_for(&facts, of_rule);
    let limits = limits_with(budget, left);
    Some(search(step, &instance, Some(rule), Shortcut::Renaming, &limits).report)
}

/// A run a rule's second search proposes, kept only where it replays through the step from the rule's `start`-th start
/// and leaves the rule broken (`run_that_breaks_the_rule`): the first search's report, ending on that run, or on the
/// checker's defect where a run of offered moves does not replay (S-VERIFY-04).
pub fn replayed_run<S: ExploreStep>(
    step: &S,
    rule: usize,
    start: usize,
    moves: Vec<S::Move>,
    first: &Report<S::Move>,
) -> Option<Report<S::Move>> {
    let facts = step.facts();
    let instance = instance_for(&facts, facts.rules.get(rule)?);
    replayed_run_on(step, &instance, rule, start, moves, first)
}

/// [`replayed_run`], with the run's moves offered on this instance of the rule's, the one the search that found them
/// was on: its values are the rule's own, narrowed.
pub fn replayed_run_on<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    rule: usize,
    start: usize,
    moves: Vec<S::Move>,
    first: &Report<S::Move>,
) -> Option<Report<S::Move>> {
    let facts = step.facts();
    let mut taken = Taken::none_of(facts.branches.len());
    let state = match run_that_breaks_the_rule(step, instance, rule, start, &moves, &mut taken) {
        Ok(state) => state,
        Err(Defect::RuleNotBroken) => return None,
        Err(defect) => {
            return Some(Report {
                ending: Ending::CheckerDefect(defect),
                ..first.clone()
            });
        }
    };
    let mut bytes = Vec::new();
    step.encode(&state, &Renaming::identity(instance.slot_count()), &mut bytes);
    Some(Report {
        depth_reached: u64::try_from(moves.len()).unwrap_or(u64::MAX),
        ending: Ending::Broken(BrokenRun { start: bytes, moves }),
        ..first.clone()
    })
}

/*@ verus! { @*/

/*@
/// What this search may spend, with this much left of the app's: what a rule may, or what is left if that is less, and
/// it names that budget when it runs out.
pub open spec fn limits_are(budget: Budget, left: u64, limits: SearchLimits) -> bool {
    &&& limits.max_depth == budget.max_depth
    &&& limits.bytes_per_state == budget.bytes_per_state
    &&& if left < budget.states_per_rule.0 {
        limits.max_states.0 == left && limits.states_budget == BudgetKind::StatesPerApp
    } else {
        limits.max_states == budget.states_per_rule && limits.states_budget == BudgetKind::StatesPerRule
    }
}

/// What a search spends of a budget, as `Report::spent` has it.
pub open spec fn spent_by<M>(report: Report<M>) -> u64 {
    if report.tried < report.states { report.states } else { report.tried }
}

/// What is left of this after these searches.
pub open spec fn left_after<M>(left: u64, reports: Seq<Report<M>>) -> u64
    decreases reports.len(),
{
    if reports.len() == 0 {
        left
    } else {
        let before = left_after(left, reports.drop_last());
        let spent = spent_by(reports.last());
        if spent > before { 0 } else { (before - spent) as u64 }
    }
}

/// What a report says its search was given is what the budget gives of what the searches before it left.
pub open spec fn each_had_what_was_left<M>(budget: Budget, left: u64, reports: Seq<Report<M>>) -> bool {
    forall|at: int| 0 <= at < reports.len() ==> #[trigger] was_given(budget, left_after(left, reports.take(at)), reports[at])
}

/// What this report says its search could spend is what this much left gives.
pub open spec fn was_given<M>(budget: Budget, left: u64, report: Report<M>) -> bool {
    &&& report.bounds.max_depth == budget.max_depth
    &&& report.bounds.bytes_per_state == budget.bytes_per_state
    &&& report.bounds.max_states.0 == if left < budget.states_per_rule.0 { left } else { budget.states_per_rule.0 }
}
@*/

trait SearchesOfAnApp<M> {
    fn rules(&self) -> usize;
    fn sends(&self) -> usize;
    fn search_rule(&mut self, at: usize, limits: &SearchLimits) -> Option<Report<M>> /*@ named made @*/
    /*@
        ensures
            made matches Some(report) ==> {
                &&& report.bounds.max_depth == limits.max_depth
                &&& report.bounds.max_states == limits.max_states
                &&& report.bounds.bytes_per_state == limits.bytes_per_state
            },
    @*/;
    fn search_send(&mut self, at: usize, limits: &SearchLimits) -> Option<Report<M>> /*@ named made @*/
    /*@
        ensures
            made matches Some(report) ==> {
                &&& report.bounds.max_depth == limits.max_depth
                &&& report.bounds.max_states == limits.max_states
                &&& report.bounds.bytes_per_state == limits.bytes_per_state
            },
    @*/;
}

fn limits_with(budget: &Budget, left: u64) -> SearchLimits /*@ named limits @*/
/*@ ensures limits_are(*budget, left, limits), @*/
{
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
}

fn with_the_rest<M>(/*@ whole: Ghost<u64>, @*/ reports: &mut Vec<Report<M>>, report: Report<M>, left: u64) -> u64 /*@ named rest @*/
/*@
    requires
        left == left_after(whole@, old(reports)@),
    ensures
        final(reports)@ == old(reports)@.push(report),
        rest == left_after(whole@, final(reports)@),
@*/
{
    let rest = left.saturating_sub(report.spent());
    /*@ let ghost before = reports@; @*/
    reports.push(report);
    /*@
    proof {
        assert(reports@.drop_last() =~= before);
        assert(reports@.last() == report);
    }
    @*/
    rest
}

fn spending<M, W: SearchesOfAnApp<M>>(searches: &mut W, budget: &Budget) -> (Vec<Report<M>>, Vec<Report<M>>) /*@ named made @*/
/*@
    ensures
        each_had_what_was_left(*budget, budget.states_per_app.0, made.0@),
        each_had_what_was_left(*budget, left_after(budget.states_per_app.0, made.0@), made.1@),
@*/
{
    let mut left = budget.states_per_app.0;
    /*@ let ghost whole = left; @*/
    let mut rules: Vec<Report<M>> = Vec::new();
    let mut at: usize = 0;
    let count = searches.rules();
    while at < count
    /*@
        invariant
            left == left_after(whole, rules@),
            whole == budget.states_per_app.0,
            each_had_what_was_left(*budget, whole, rules@),
        decreases count - at,
    @*/
    {
        let limits = limits_with(budget, left);
        let Some(report) = searches.search_rule(at, &limits) else {
            at = count;
            continue;
        };
        /*@ let ghost held = rules@; let ghost now = report; @*/
        left = with_the_rest(/*@ Ghost(whole), @*/ &mut rules, report, left);
        /*@
        proof {
            assert forall|place: int| 0 <= place < rules@.len() implies #[trigger] was_given(*budget, left_after(whole, rules@.take(place)), rules@[place]) by {
                if place < held.len() {
                    assert(rules@.take(place) =~= held.take(place));
                    assert(rules@[place] == held[place]);
                } else {
                    assert(rules@.take(place) =~= held);
                    assert(rules@[place] == now);
                }
            }
        }
        @*/
        at = at.saturating_add(1);
    }
    /*@ let ghost after_rules = left; @*/
    let mut sends: Vec<Report<M>> = Vec::new();
    let mut at: usize = 0;
    let count = searches.sends();
    while at < count
    /*@
        invariant
            left == left_after(after_rules, sends@),
            each_had_what_was_left(*budget, after_rules, sends@),
        decreases count - at,
    @*/
    {
        let limits = limits_with(budget, left);
        let Some(report) = searches.search_send(at, &limits) else {
            at = count;
            continue;
        };
        /*@ let ghost held = sends@; let ghost now = report; @*/
        left = with_the_rest(/*@ Ghost(after_rules), @*/ &mut sends, report, left);
        /*@
        proof {
            assert forall|place: int| 0 <= place < sends@.len() implies #[trigger] was_given(*budget, left_after(after_rules, sends@.take(place)), sends@[place]) by {
                if place < held.len() {
                    assert(sends@.take(place) =~= held.take(place));
                    assert(sends@[place] == held[place]);
                } else {
                    assert(sends@.take(place) =~= held);
                    assert(sends@[place] == now);
                }
            }
        }
        @*/
        at = at.saturating_add(1);
    }
    (rules, sends)
}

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
