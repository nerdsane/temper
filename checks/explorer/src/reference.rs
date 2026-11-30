//! Stateright, driving the same step function through the same `offered_moves`. It knows nothing of the
//! explorer's search, its store or its renaming, so it can tell when one of those drops a state.

use std::fmt::Debug;
use std::hash::Hash;

use stateright::{Checker, Model, Property, StateRecorder};
use temper_step::explore::{ExploreStep, Instance, RuleAt, Taken, offered_moves};

const RULE: &str = "the rule";

pub struct Driver<F: ExploreStep> {
    pub fixture: F,
    pub instance: Instance<F::Value>,
    pub rule: Option<usize>,
    pub branches: usize,
}

/// What a step function needs to be driven from Stateright's threads.
pub trait Drivable:
    ExploreStep<
        State: Debug + Hash + Eq + Send + Sync + 'static,
        Move: Hash + Eq + Send + Sync + 'static,
        Value: Send + Sync + 'static,
    > + Copy
    + Send
    + Sync
    + 'static
{
}

impl<F> Drivable for F where
    F: ExploreStep<
            State: Debug + Hash + Eq + Send + Sync + 'static,
            Move: Hash + Eq + Send + Sync + 'static,
            Value: Send + Sync + 'static,
        > + Copy
        + Send
        + Sync
        + 'static
{
}

impl<F: Drivable> Model for Driver<F> {
    type State = F::State;
    type Action = F::Move;

    fn init_states(&self) -> Vec<F::State> {
        self.fixture.start(&self.instance)
    }

    fn actions(&self, state: &F::State, actions: &mut Vec<F::Move>) {
        offered_moves(&self.fixture, &self.instance, state, actions);
    }

    fn next_state(&self, state: &F::State, action: F::Move) -> Option<F::State> {
        self.fixture.step(state, &action, &mut Taken::none_of(self.branches))
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![Property::always(RULE, |model: &Self, state: &F::State| {
            model
                .rule
                .is_none_or(|rule| model.fixture.rule_at(rule, state) != RuleAt::Broken)
        })]
    }
}

fn driver<F: Drivable>(fixture: F, instance: &Instance<F::Value>, rule: Option<usize>) -> Driver<F> {
    Driver {
        fixture,
        instance: instance.clone(),
        rule,
        branches: fixture.facts().branches.len(),
    }
}

/// Every state reachable in this instance, as Stateright finds them.
pub fn state_set<F: Drivable>(fixture: F, instance: &Instance<F::Value>) -> Vec<F::State> {
    let (recorder, recorded) = StateRecorder::new_with_accessor();
    driver(fixture, instance, None)
        .checker()
        .threads(1)
        .visitor(recorder)
        .spawn_bfs()
        .join();
    recorded()
}

/// How many moves the first bad run takes, breadth first on one thread, if any run breaks the rule.
pub fn first_bad_run<F: Drivable>(fixture: F, instance: &Instance<F::Value>, rule: usize) -> Option<usize> {
    let checker = driver(fixture, instance, Some(rule))
        .checker()
        .threads(1)
        .spawn_bfs()
        .join();
    checker.discovery(RULE).map(|path| path.into_actions().len())
}

/// How many next states and how many distinct states Stateright generates, with nothing recorded.
pub fn run_only<F: Drivable>(fixture: F, instance: &Instance<F::Value>) -> (usize, usize) {
    let checker = driver(fixture, instance, None).checker().threads(1).spawn_bfs().join();
    (checker.state_count(), checker.unique_state_count())
}
