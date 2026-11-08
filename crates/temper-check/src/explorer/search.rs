//! The search, level by level, as C-12's Lean proof states it for any step function: check a level in
//! order, stop at the first state that breaks the rule, and only then build the next level from it. So
//! the first bad run is one of the shortest, and it is the same on every run.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use temper_ir::limits::{Bytes, Count, Levels};
use temper_ir::values::Name;
use temper_step::explore::{AppFacts, ExploreStep, Instance, Renaming, RuleAt, Taken, offered_moves};

use super::bounds::{Renamings, renamings};
use super::replay::{replay, run_that_breaks_the_rule};
use super::report::{Bounds, BrokenRun, BudgetKind, Defect, Ending, RefusedSend, Report};
use super::store::{Inserted, StateStore, filled, place_of};

/// Whether two states that differ only by renaming records of one type count as one. Admission's search
/// has it on. The gate turns it off to cross-check it (S-VERIFY-04), and so does a liveness search,
/// since fairness follows a row by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Renaming,
    None,
}

/// How far one search may go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchLimits {
    pub max_depth: Levels,
    /// Explored states: a search runs out past this many stored states or this many moves tried, and each
    /// assignment of an action's inputs is one move. The first level is always checked.
    pub max_states: Count,
    /// Which budget `max_states` stands for, to name when it runs out.
    pub states_budget: BudgetKind,
    /// A search that reaches this per stored state has run out.
    pub bytes_per_state: Bytes,
}

/// A report, and the states behind it. Only the first `report.states` of them are what it claims: the
/// rest come from a level it did not finish.
#[derive(Clone, Debug)]
pub struct Searched<M> {
    pub report: Report<M>,
    pub store: StateStore,
}

/// One move that was stored as an edge of the graph, for a liveness search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Edge {
    pub(super) target: u32,
    /// Which offered move it is.
    pub(super) ordinal: u32,
}

/// Every move between stored states, by the state each comes from, in store order.
#[derive(Clone, Debug, Default)]
pub(super) struct Graph {
    edges: Vec<Edge>,
    ends: Vec<usize>,
}

impl Graph {
    /// The moves out of one state.
    pub(super) fn out_of(&self, index: u32) -> &[Edge] {
        let index = place_of(index);
        let start = match index.checked_sub(1) {
            Some(before) => self.ends.get(before).copied().unwrap_or(0),
            None => 0,
        };
        let end = self.ends.get(index).copied().unwrap_or(start);
        self.edges.get(start..end).unwrap_or(&[])
    }

    fn stored_bytes(&self) -> u64 {
        let edges = self.edges.len().saturating_mul(size_of::<Edge>());
        let ends = self.ends.len().saturating_mul(size_of::<usize>());
        count_of(edges.saturating_add(ends))
    }
}

/// Which of a state's offered moves this is. One past what a `u32` holds finds no move when it is read.
fn ordinal_of(ordinal: usize) -> u32 {
    u32::try_from(ordinal).unwrap_or(u32::MAX)
}

/// A size as the budget counts it. One past what a `u64` holds is past any budget.
fn count_of(size: usize) -> u64 {
    u64::try_from(size).unwrap_or(u64::MAX)
}

/// How the levels ended, before anything is said about a rule.
pub(super) enum LevelsEnd {
    /// This state, the first of its level to do so, breaks the rule.
    Broken(u32),
    Exhausted,
    HitDepthBound,
    RanOutOfBudget(BudgetKind),
    /// Nothing ran: this action has more assignments of its inputs than the budget holds.
    AssignmentsPastBudget {
        action: usize,
        product: Option<u64>,
    },
    Defect(Defect),
}

/// One search in progress.
pub(super) struct Walk<'a, S: ExploreStep> {
    pub(super) step: &'a S,
    pub(super) instance: &'a Instance<S::Value>,
    pub(super) facts: AppFacts<S::Value>,
    pub(super) renamings: Renamings,
    pub(super) limits: SearchLimits,
    pub(super) store: StateStore,
    pub(super) graph: Option<Graph>,
    enabled: Vec<bool>,
    taken: Taken,
    generated: u64,
    tried: u64,
    /// Whether a refused send's claim counts. A search for a state set alone reads none.
    reads_claims: bool,
    /// Where a send was refused, by stored state and offered move, with a journal-only send's sentence:
    /// every run of a journal-only send, and the first run of each action whose send claims otherwise,
    /// so that one refusal can't hide another.
    refused_sends: Vec<(u32, u32, Option<String>)>,
    /// What those hold, and what their runs will hold in the report. Those runs are built once the levels are
    /// over, after the last read of the budget, so they count from when they are kept. The one run an ending
    /// holds doesn't: it is one run, whatever else the search did.
    refused_bytes: u64,
    /// What each start state takes in a run, by which start state it is, as each of those runs holds its own.
    start_bytes: Vec<usize>,
    /// The actions whose claim has a refused run already.
    claim_refused: Vec<bool>,
    /// The range of the last level it finished.
    level_start: u32,
    level_end: u32,
    depth: u64,
    offered: Vec<S::Move>,
    best: Vec<u8>,
    trial: Vec<u8>,
}

impl<'a, S: ExploreStep> Walk<'a, S> {
    pub(super) fn new(
        step: &'a S,
        instance: &'a Instance<S::Value>,
        shortcut: Shortcut,
        limits: &SearchLimits,
        graph: Option<Graph>,
        reads_claims: bool,
    ) -> Self {
        let facts = step.facts();
        let all = match shortcut {
            Shortcut::Renaming => renamings(instance),
            Shortcut::None => Renamings {
                all: alloc::vec![Renaming::identity(instance.slot_count())],
                not_renamed: instance.records.iter().map(|records| records.record_type).collect(),
            },
        };
        Self {
            step,
            instance,
            renamings: all,
            limits: *limits,
            store: StateStore::default(),
            graph,
            enabled: Vec::new(),
            claim_refused: Vec::new(),
            taken: Taken::none_of(facts.branches.len()),
            facts,
            generated: 0,
            tried: 0,
            reads_claims,
            refused_sends: Vec::new(),
            refused_bytes: 0,
            start_bytes: Vec::new(),
            level_start: 0,
            level_end: 0,
            depth: 0,
            offered: Vec::new(),
            best: Vec::new(),
            trial: Vec::new(),
        }
    }

    /// Leaves the state's canonical bytes in `best`: the smallest it has under any renaming.
    fn canonicalize(&mut self, state: &S::State) {
        self.best.clear();
        for (nth, renaming) in self.renamings.all.iter().enumerate() {
            self.trial.clear();
            self.step.encode(state, renaming, &mut self.trial);
            if nth == 0 || self.trial < self.best {
                core::mem::swap(&mut self.best, &mut self.trial);
            }
        }
    }

    /// The stored state at an index.
    pub(super) fn decode(&self, index: u32) -> Result<S::State, Defect> {
        let bytes = self.store.state(index).ok_or(Defect::StateNotStored)?;
        self.step.decode(bytes).ok_or(Defect::StateDoesNotDecode)
    }

    /// All that one state's moves do, kept out of the budget's reach: it stores nothing.
    fn note_coverage(&mut self, state: &S::State) {
        offered_moves(self.step, self.instance, state, &mut self.offered);
        for one_move in &self.offered {
            let went = self.step.step(state, one_move, &mut self.taken).is_some();
            if !self.taken.take_refused_action()
                && went
                && let Some(enabled) = self.enabled.get_mut(self.step.action_of(one_move))
            {
                *enabled = true;
            }
        }
    }

    /// The first action with more assignments of its inputs than the budget holds, and how many. A product
    /// exactly at the budget runs.
    fn assignments_past_budget(&self) -> Option<LevelsEnd> {
        (0..self.facts.actions.len()).find_map(|action| {
            let mut inputs = self.facts.action_inputs.iter().filter(|(of, _)| *of == action);
            let product = inputs.try_fold(1_u64, |total, (_, input)| {
                total.checked_mul(u64::try_from(self.instance.values_of(*input).len()).ok()?)
            });
            match product {
                Some(product) if product <= self.limits.max_states.0 => None,
                product => Some(LevelsEnd::AssignmentsPastBudget { action, product }),
            }
        })
    }

    /// Runs the levels through to an ending. `rule` is what stops it, if anything does.
    pub(super) fn run_levels(&mut self, rule: Option<usize>) -> LevelsEnd {
        (self.enabled, self.claim_refused) = match (
            filled(false, self.facts.actions.len()),
            filled(false, self.facts.actions.len()),
        ) {
            (Ok(enabled), Ok(claim_refused)) => (enabled, claim_refused),
            (Err(defect), _) | (_, Err(defect)) => return LevelsEnd::Defect(defect),
        };
        if let Some(past) = self.assignments_past_budget() {
            return past;
        }
        let starts = self.step.start(self.instance);
        for (ordinal, state) in starts.iter().enumerate() {
            self.canonicalize(state);
            let best = core::mem::take(&mut self.best);
            let inserted = self.store.insert(&best, None, ordinal_of(ordinal));
            self.best = best;
            if inserted == Inserted::Full {
                return LevelsEnd::Defect(Defect::StoreFull);
            }
            self.start_bytes.push(self.plain_bytes(state).len());
        }
        self.level_end = self.store.len();
        loop {
            if let Some(rule) = rule {
                for index in self.level_start..self.level_end {
                    let state = match self.decode(index) {
                        Ok(state) => state,
                        Err(defect) => return LevelsEnd::Defect(defect),
                    };
                    if self.step.rule_at(rule, &state) == RuleAt::Broken {
                        return LevelsEnd::Broken(index);
                    }
                }
            }
            if self.level_start == self.level_end {
                return LevelsEnd::Exhausted;
            }
            if self.depth >= self.limits.max_depth.0 {
                return LevelsEnd::HitDepthBound;
            }
            if let Some(end) = self.next_level() {
                return end;
            }
            // Before the level counts: no rule has read it yet, so the report must not claim it.
            if self.past_bytes_budget() {
                return LevelsEnd::RanOutOfBudget(BudgetKind::BytesPerState);
            }
            self.level_start = self.level_end;
            self.level_end = self.store.len();
            self.depth = self.depth.saturating_add(1);
        }
    }

    /// Whether what it has stored has reached the budget per stored state.
    fn past_bytes_budget(&self) -> bool {
        let bytes_at_the_budget = u64::from(self.store.len()).saturating_mul(self.limits.bytes_per_state.0);
        self.stored_bytes() >= bytes_at_the_budget && !self.store.is_empty()
    }

    /// Keeps a refused send's run for the report, if it is one the report lists, and says if it was.
    fn note_refused_send(&mut self, state: &S::State, index: u32, ordinal: u32, one_move: &S::Move) -> bool {
        let mut rows = Vec::new();
        self.step.pending(state, &mut rows);
        let row = rows.into_iter().find(|row| row.delivers == *one_move);
        let sentence = row.and_then(|row| row.journal_only);
        if sentence.is_none() {
            let first = self.claim_refused.get_mut(self.step.action_of(one_move));
            let Some(claim) = first.filter(|claim| self.reads_claims && !**claim) else {
                return false;
            };
            *claim = true;
        }
        self.keep_refused_send(index, ordinal, sentence);
        true
    }

    /// What a run to this stored state holds of its start state, as `refused_run` will build it. A state that
    /// isn't stored has no run, and `refused_run` makes that a defect.
    fn start_bytes_of(&self, index: u32) -> usize {
        let mut at = index;
        while let Some((parent, ordinal)) = self.store.came_from(at) {
            if parent == at {
                return self.start_bytes.get(place_of(ordinal)).copied().unwrap_or(0);
            }
            at = parent;
        }
        0
    }

    /// Adds a refused send to the list, and to what the budget counts: the list's entry, the report's, a copy
    /// of the sentence in each, the start state its run holds, and a move for each level down to here and one
    /// more.
    fn keep_refused_send(&mut self, index: u32, ordinal: u32, sentence: Option<String>) {
        let sentence_bytes = sentence.as_ref().map_or(0, String::len);
        let moves = self.depth.saturating_add(1);
        let moves = moves.saturating_mul(count_of(size_of::<S::Move>()));
        let entries = size_of::<(u32, u32, Option<String>)>().saturating_add(size_of::<RefusedSend<S::Move>>());
        let holds = [
            count_of(entries),
            count_of(sentence_bytes.saturating_mul(2)),
            count_of(self.start_bytes_of(index)),
            moves,
        ];
        self.refused_bytes = holds
            .iter()
            .fold(self.refused_bytes, |total, part| total.saturating_add(*part));
        self.refused_sends.push((index, ordinal, sentence));
    }

    /// Everything one more move can do from the level just checked, or why it can't go on.
    fn next_level(&mut self) -> Option<LevelsEnd> {
        for index in self.level_start..self.level_end {
            let state = match self.decode(index) {
                Ok(state) => state,
                Err(defect) => return Some(LevelsEnd::Defect(defect)),
            };
            let mut offered = core::mem::take(&mut self.offered);
            offered_moves(self.step, self.instance, &state, &mut offered);
            for (ordinal, one_move) in offered.iter().enumerate() {
                if self.tried >= self.limits.max_states.0 {
                    self.offered = offered;
                    return Some(LevelsEnd::RanOutOfBudget(self.limits.states_budget));
                }
                self.tried = self.tried.saturating_add(1);
                let next = self.step.step(&state, one_move, &mut self.taken);
                let refused_action = self.taken.take_refused_action();
                // Read here too, as one level can keep any number of these, each holding a run of its whole depth.
                if self.taken.take_refused_send()
                    && self.note_refused_send(&state, index, ordinal_of(ordinal), one_move)
                    && self.past_bytes_budget()
                {
                    self.offered = offered;
                    return Some(LevelsEnd::RanOutOfBudget(BudgetKind::BytesPerState));
                }
                let Some(next) = next else {
                    continue;
                };
                self.generated = self.generated.saturating_add(1);
                if !refused_action && let Some(enabled) = self.enabled.get_mut(self.step.action_of(one_move)) {
                    *enabled = true;
                }
                self.canonicalize(&next);
                let best = core::mem::take(&mut self.best);
                let inserted = self.store.insert(&best, Some(index), ordinal_of(ordinal));
                self.best = best;
                let target = match inserted {
                    Inserted::New(target) => {
                        if u64::from(self.store.len()) > self.limits.max_states.0 {
                            self.offered = offered;
                            return Some(LevelsEnd::RanOutOfBudget(self.limits.states_budget));
                        }
                        target
                    }
                    Inserted::Seen(target) => target,
                    Inserted::Full => return Some(LevelsEnd::Defect(Defect::StoreFull)),
                };
                if let Some(graph) = &mut self.graph {
                    graph.edges.push(Edge {
                        target,
                        ordinal: ordinal_of(ordinal),
                    });
                }
            }
            self.offered = offered;
            if let Some(graph) = &mut self.graph {
                graph.ends.push(graph.edges.len());
            }
        }
        None
    }

    /// What the budget counts as stored: the states, a liveness search's graph, and the refused sends kept.
    fn stored_bytes(&self) -> u64 {
        let graph = self.graph.as_ref().map_or(0, Graph::stored_bytes);
        self.store
            .stored_bytes()
            .saturating_add(graph)
            .saturating_add(self.refused_bytes)
    }

    /// The report on the levels it finished. The last of them may not have been expanded, or only in
    /// part, and what the report says it never reached must hold for every state it claims.
    pub(super) fn into_searched(mut self, rule: Option<usize>, ending: Ending<S::Move>) -> Searched<S::Move> {
        let mut ending = ending;
        let mut refused_sends = Vec::new();
        let mut claim_false = None;
        for (index, ordinal, journal_only) in &self.refused_sends {
            match self.refused_run(*index, *ordinal) {
                Ok(run) => {
                    if journal_only.is_none() && claim_false.is_none() {
                        claim_false = Some(run.clone());
                    }
                    refused_sends.push(RefusedSend {
                        journal_only: journal_only.clone(),
                        run,
                    });
                }
                Err(defect) => ending = Ending::CheckerDefect(defect),
            }
        }
        // A run is what the search is for, and a search cut short that found one has found it.
        if let (Some(run), Ending::Exhausted | Ending::HitDepthBound | Ending::RanOutOfBudget(_)) =
            (claim_false, &ending)
        {
            ending = Ending::SendRefused(run);
        }
        if !matches!(ending, Ending::Exhausted) {
            for index in self.level_start..self.level_end {
                if let Ok(state) = self.decode(index) {
                    self.note_coverage(&state);
                }
            }
        }
        let name = |index: usize, names: &[String]| names.get(index).cloned();
        let never_enabled = self.enabled.iter().enumerate().filter(|(_, enabled)| !**enabled);
        let never_enabled = never_enabled.filter_map(|(index, _)| name(index, &self.facts.actions));
        let never_taken = (0..self.facts.branches.len()).filter(|branch| !self.taken.was_taken(*branch));
        let never_taken = never_taken.filter_map(|branch| name(branch, &self.facts.branches));
        let report = Report {
            rule: rule.and_then(|rule| Some(self.facts.rules.get(rule)?.name.clone())),
            depth_reached: self.depth,
            states: u64::from(self.level_end),
            generated: self.generated,
            tried: self.tried,
            stored_bytes: self.stored_bytes(),
            bounds: self.bounds(),
            never_enabled: never_enabled.collect(),
            never_taken: never_taken.collect(),
            refused_sends,
            ending,
        };
        Searched {
            report,
            store: self.store,
        }
    }

    /// Every bound of this search, as the report prints them.
    fn bounds(&self) -> Bounds {
        let type_name = |record_type: usize| self.facts.record_types.get(record_type).cloned().unwrap_or_default();
        let is_left = |record_type: &usize| self.renamings.not_renamed.contains(record_type);
        let types = self.instance.records.iter().map(|records| records.record_type);
        Bounds {
            records: self
                .instance
                .records
                .iter()
                .map(|records| (type_name(records.record_type), records.count))
                .collect(),
            inputs: self
                .instance
                .inputs
                .iter()
                .map(|values| {
                    let input = self.facts.inputs.get(values.input);
                    let mut printed = String::new();
                    // Writing to a String can't fail, and a value that printed in part is still a bound.
                    write!(printed, "{:?}", values.values).ok();
                    (input.map(|input| input.name.clone()).unwrap_or_default(), printed)
                })
                .collect(),
            renamed: types.clone().filter(|t| !is_left(t)).map(type_name).collect(),
            not_renamed: types.filter(|t| is_left(t)).map(type_name).collect(),
            max_depth: self.limits.max_depth,
            max_states: self.limits.max_states,
            bytes_per_state: self.limits.bytes_per_state,
        }
    }

    /// The real run to a stored state. The search stepped through canonical states, each renamed from
    /// what the step gave. So this works back to the moves that run without any renaming, from a start
    /// state as `start` gives it, and past the stored state to the move offered there as `then`, if any.
    fn real_run(&self, index: u32, then: Option<u32>) -> Result<(usize, Vec<S::Move>), Defect> {
        let mut chain = alloc::vec![index];
        let mut at = index;
        loop {
            let (parent, _) = self.store.came_from(at).ok_or(Defect::StateNotStored)?;
            if parent == at {
                break;
            }
            chain.push(parent);
            at = parent;
        }
        chain.reverse();
        let (root, rest) = chain.split_first().ok_or(Defect::StateNotStored)?;
        let (_, start_ordinal) = self.store.came_from(*root).ok_or(Defect::StateNotStored)?;
        let start = self.step.start(self.instance);
        let start_place = place_of(start_ordinal);
        let start = start.get(start_place).ok_or(Defect::StateNotStored)?;
        let mut to_canonical = self.renaming_to(start, *root)?.clone();
        let mut state = self.decode(*root)?;
        let mut moves = Vec::new();
        let mut offered = Vec::new();
        let mut taken = Taken::none_of(self.facts.branches.len());
        for next in rest {
            let (_, ordinal) = self.store.came_from(*next).ok_or(Defect::StateNotStored)?;
            offered_moves(self.step, self.instance, &state, &mut offered);
            let move_number = u64::try_from(moves.len()).unwrap_or(u64::MAX);
            let does_not_replay = Defect::DoesNotReplay { move_number };
            let one_move = offered.get(place_of(ordinal)).ok_or(does_not_replay)?;
            moves.push(self.step.rename_move(one_move, &to_canonical.inverse()));
            let after = self.step.step(&state, one_move, &mut taken).ok_or(does_not_replay)?;
            to_canonical = to_canonical.then(self.renaming_to(&after, *next)?);
            state = self.decode(*next)?;
        }
        if let Some(ordinal) = then {
            offered_moves(self.step, self.instance, &state, &mut offered);
            let move_number = u64::try_from(moves.len()).unwrap_or(u64::MAX);
            let one_move = offered.get(place_of(ordinal));
            let one_move = one_move.ok_or(Defect::DoesNotReplay { move_number })?;
            moves.push(self.step.rename_move(one_move, &to_canonical.inverse()));
        }
        Ok((start_place, moves))
    }

    /// The renaming that gives the bytes stored at `index`.
    fn renaming_to(&self, state: &S::State, index: u32) -> Result<&Renaming, Defect> {
        let stored = self.store.state(index).ok_or(Defect::StateNotStored)?;
        let mut bytes = Vec::new();
        for renaming in &self.renamings.all {
            bytes.clear();
            self.step.encode(state, renaming, &mut bytes);
            if bytes == stored {
                return Ok(renaming);
            }
        }
        Err(Defect::NoRenamingFits)
    }

    /// The state's bytes, with nothing renamed.
    pub(super) fn plain_bytes(&self, state: &S::State) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.step
            .encode(state, &Renaming::identity(self.instance.slot_count()), &mut bytes);
        bytes
    }

    /// The real run to a state that breaks the rule, once it has replayed and shown that.
    fn broken_run(&self, rule: usize, index: u32) -> Result<BrokenRun<S::Move>, Defect> {
        let (start, moves) = self.real_run(index, None)?;
        let mut taken = Taken::none_of(self.facts.branches.len());
        let start = run_that_breaks_the_rule(self.step, self.instance, rule, start, &moves, &mut taken)?;
        Ok(BrokenRun {
            start: self.plain_bytes(&start),
            moves,
        })
    }

    /// The real run that ends in a refused send, once it has replayed and shown that.
    fn refused_run(&self, index: u32, ordinal: u32) -> Result<BrokenRun<S::Move>, Defect> {
        let (start, moves) = self.real_run(index, Some(ordinal))?;
        let starts = self.step.start(self.instance);
        let start = starts.get(start).ok_or(Defect::StateNotStored)?;
        let (last_move, before) = moves.split_last().ok_or(Defect::SendNotRefused)?;
        let states = replay(self.step, self.instance, start, before)?;
        let state = states.last().unwrap_or(start);
        replay(self.step, self.instance, state, core::slice::from_ref(last_move))?;
        let mut taken = Taken::none_of(self.facts.branches.len());
        self.step.step(state, last_move, &mut taken);
        if !taken.take_refused_send() {
            return Err(Defect::SendNotRefused);
        }
        Ok(BrokenRun {
            start: self.plain_bytes(start),
            moves,
        })
    }

    /// The ending for what is said the same way of every rule.
    pub(super) fn ending_of(&self, end: LevelsEnd) -> Ending<S::Move> {
        match end {
            LevelsEnd::Broken(_) => Ending::CheckerDefect(Defect::RuleNotBroken),
            LevelsEnd::Exhausted => Ending::Exhausted,
            LevelsEnd::HitDepthBound => Ending::HitDepthBound,
            LevelsEnd::RanOutOfBudget(kind) => Ending::RanOutOfBudget(kind),
            LevelsEnd::AssignmentsPastBudget { action, product } => {
                let named = self.facts.actions.get(action).map(|text| Name::parse(text));
                let Some(Ok(action)) = named else {
                    return Ending::CheckerDefect(Defect::ActionNotNamed);
                };
                Ending::AssignmentsPastBudget {
                    action,
                    product,
                    budget: self.limits.states_budget,
                }
            }
            LevelsEnd::Defect(defect) => Ending::CheckerDefect(defect),
        }
    }
}

/// S-VERIFY-04's search for one rule, or with no rule for the whole state set. Every path it reports has
/// been replayed through the step.
pub fn search<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    rule: Option<usize>,
    shortcut: Shortcut,
    limits: &SearchLimits,
) -> Searched<S::Move> {
    let mut walk = Walk::new(step, instance, shortcut, limits, None, rule.is_some());
    let ending = match (walk.run_levels(rule), rule) {
        (LevelsEnd::Broken(index), Some(rule)) => match walk.broken_run(rule, index) {
            Ok(run) => Ending::Broken(run),
            Err(defect) => Ending::CheckerDefect(defect),
        },
        (end, _) => walk.ending_of(end),
    };
    walk.into_searched(rule, ending)
}

/// The search for sends no rule's search holds: the whole state set, read only for their claims
/// (S-WORK-12). Every run it reports has been replayed through the step.
pub fn search_sends<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    limits: &SearchLimits,
) -> Searched<S::Move> {
    let mut walk = Walk::new(step, instance, Shortcut::Renaming, limits, None, true);
    let end = walk.run_levels(None);
    let ending = walk.ending_of(end);
    walk.into_searched(None, ending)
}
