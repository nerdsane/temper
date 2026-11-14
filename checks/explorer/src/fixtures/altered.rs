//! One step function with one thing changed: what it says once a run replays, what rules the app has, or
//! how many bytes a state takes.
//!
//! The search only ever steps states it decoded from its store, and a reported run replays from `start`.
//! So a state here knows which of the two it is in, and a step can tell the two different things, on any
//! of the paths a reported run goes through (S-VERIFY-04).

use temper_step::explore::{AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, Taken};

/// What a step says differently once it is replaying a run.
#[derive(Clone, Debug)]
pub enum Lie<M> {
    /// It refuses every move.
    StepRefuses,
    /// It takes every move, and offers none.
    NotOffered,
    /// No rule reads as broken or waiting.
    RuleHolds,
    /// What a liveness rule asks for comes once this many moves have replayed.
    AnsweredAfter(u8),
    /// A receiver takes the send it refused.
    SendTaken,
    /// One more row is pending that can go, and it never goes.
    Owes(M),
    /// Each move leaves a mark in the state's bytes, so no state ever comes back.
    Drifts,
}

/// A state, and whether a run is replaying through it.
#[derive(Clone, Debug)]
pub struct Driven<S> {
    pub state: S,
    replaying: bool,
    moves: u8,
}

pub struct Altered<F: ExploreStep> {
    pub fixture: F,
    lie: Option<Lie<F::Move>>,
    /// In place of its own rules, these, which hold wherever they are read.
    rules: Option<Vec<RuleFacts>>,
    more_types: Vec<String>,
    /// Bytes added to each stored state.
    padding: usize,
}

impl<F: ExploreStep> Altered<F> {
    fn plain(fixture: F) -> Self {
        Self {
            fixture,
            lie: None,
            rules: None,
            more_types: Vec::new(),
            padding: 0,
        }
    }

    pub fn telling_the_truth(fixture: F) -> Self {
        Self::plain(fixture)
    }

    pub fn lying(fixture: F, lie: Lie<F::Move>) -> Self {
        Self {
            lie: Some(lie),
            ..Self::plain(fixture)
        }
    }

    pub fn with_rules(fixture: F, more_types: &[&str], rules: Vec<RuleFacts>) -> Self {
        Self {
            rules: Some(rules),
            more_types: more_types.iter().map(ToString::to_string).collect(),
            ..Self::plain(fixture)
        }
    }

    pub fn padded(fixture: F, padding: usize) -> Self {
        Self {
            padding,
            ..Self::plain(fixture)
        }
    }

    fn lies_with(&self, state: &Driven<F::State>, lie: fn(&Lie<F::Move>) -> bool) -> bool {
        state.replaying && self.lie.as_ref().is_some_and(lie)
    }

    fn marks_bytes(&self) -> bool {
        matches!(self.lie, Some(Lie::Drifts))
    }
}

impl<F: ExploreStep> ExploreStep for Altered<F> {
    type State = Driven<F::State>;
    type Move = F::Move;
    type Value = F::Value;

    fn facts(&self) -> AppFacts<F::Value> {
        let mut facts = self.fixture.facts();
        facts.record_types.extend(self.more_types.iter().cloned());
        if let Some(rules) = &self.rules {
            facts.rules = rules.clone();
        }
        facts
    }

    fn start(&self, instance: &Instance<F::Value>) -> Vec<Driven<F::State>> {
        let starts = self.fixture.start(instance).into_iter();
        starts
            .map(|state| Driven {
                state,
                replaying: true,
                moves: 0,
            })
            .collect()
    }

    fn app_moves(&self, instance: &Instance<F::Value>, state: &Driven<F::State>, moves: &mut Vec<F::Move>) {
        if !self.lies_with(state, |lie| matches!(lie, Lie::NotOffered)) {
            self.fixture.app_moves(instance, &state.state, moves);
        }
    }

    fn pending(&self, instance: &Instance<Self::Value>, state: &Driven<F::State>, rows: &mut Vec<PendingRow<F::Move>>) {
        if self.lies_with(state, |lie| matches!(lie, Lie::NotOffered)) {
            return;
        }
        self.fixture.pending(instance, &state.state, rows);
        if let (true, Some(Lie::Owes(owed))) = (state.replaying, &self.lie) {
            rows.push(PendingRow {
                follow_on: FollowOn::Timer,
                position: 0,
                held: false,
                journal_only: None,
                delivers: owed.clone(),
            });
        }
    }

    fn step(&self, state: &Driven<F::State>, one_move: &F::Move, taken: &mut Taken) -> Option<Driven<F::State>> {
        if self.lies_with(state, |lie| matches!(lie, Lie::StepRefuses)) {
            return None;
        }
        let next = self.fixture.step(&state.state, one_move, taken)?;
        if self.lies_with(state, |lie| matches!(lie, Lie::SendTaken)) {
            taken.take_refused_send();
        }
        Some(Driven {
            state: next,
            replaying: state.replaying,
            moves: state.moves.saturating_add(u8::from(state.replaying)),
        })
    }

    fn action_of(&self, one_move: &F::Move) -> usize {
        self.fixture.action_of(one_move)
    }

    fn rule_at(&self, rule: usize, state: &Driven<F::State>) -> RuleAt {
        if self.lies_with(state, |lie| matches!(lie, Lie::RuleHolds)) || self.rules.is_some() {
            return RuleAt::Holds;
        }
        match (&self.lie, state.replaying) {
            (Some(Lie::AnsweredAfter(moves)), true) if state.moves > *moves => RuleAt::Answered,
            _ => self.fixture.rule_at(rule, &state.state),
        }
    }

    fn encode(&self, state: &Driven<F::State>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        self.fixture.encode(&state.state, renaming, bytes);
        if self.marks_bytes() {
            bytes.push(state.moves);
        }
        bytes.resize(bytes.len() + self.padding, 0);
    }

    fn decode(&self, bytes: &[u8]) -> Option<Driven<F::State>> {
        let added = self.padding + usize::from(self.marks_bytes());
        let body = bytes.get(..bytes.len().checked_sub(added)?)?;
        Some(Driven {
            state: self.fixture.decode(body)?,
            replaying: false,
            moves: 0,
        })
    }

    fn rename_move(&self, one_move: &F::Move, renaming: &Renaming) -> F::Move {
        self.fixture.rename_move(one_move, renaming)
    }

    fn action_runs_in(&self, action: usize, instance: &Instance<F::Value>) -> bool {
        self.fixture.action_runs_in(action, instance)
    }
}
