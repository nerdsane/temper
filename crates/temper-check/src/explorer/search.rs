//! The search, level by level, as C-12's Lean proof states it for any step function: check a level in
//! order, stop at the first state that breaks the rule, and only then build the next level from it. So
//! the first bad run is one of the shortest, and it is the same on every run.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use temper_ir::limits::{Bytes, Count, Levels};
use temper_ir::values::Name;
use temper_step::explore::{AppFacts, ExploreStep, Instance, Renaming, RuleAt, Taken, offered_moves};
/*@ use temper_step::explore::{PendingRow, may_go, offers, offers_all}; @*/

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

/*@ verus! { @*/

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

/*@ } @*/

/// A report, and the states behind it. Only the first `report.states` of them are what it claims: the
/// rest come from a level it did not finish.
#[derive(Clone, Debug)]
pub struct Searched<M> {
    pub report: Report<M>,
    pub store: StateStore,
}

/*@ verus! { @*/

/// One move that was stored as an edge of the graph, for a liveness search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Edge {
    pub(super) target: u32,
    /// Which offered move it is.
    pub(super) ordinal: u32,
}

/*@ } @*/

/*@ data { @*/

/// Every move between stored states, by the state each comes from, in store order.
#[derive(Clone, Debug, Default)]
pub(super) struct Graph {
    edges: Vec<Edge>,
    ends: Vec<usize>,
}

/*@ } @*/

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
}

/*@ verus! { @*/

impl Graph {
    fn stored_bytes(&self) -> u64 {
        let edges = self.edges.len().saturating_mul(size_of::<Edge>());
        let ends = self.ends.len().saturating_mul(size_of::<usize>());
        count_of(edges.saturating_add(ends))
    }
}

/// Which of a state's offered moves this is. One past what a `u32` holds finds no move when it is read.
fn ordinal_of(ordinal: usize) -> u32 {
    u32::try_from(ordinal).ok().unwrap_or(u32::MAX)
}

/// A size as the budget counts it. One past what a `u64` holds is past any budget.
fn count_of(size: usize) -> u64 {
    u64::try_from(size).ok().unwrap_or(u64::MAX)
}

/*@ } @*/

/*@ data { @*/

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
    pub(super) enabled: Vec<bool>,
    pub(super) taken: Taken,
    pub(super) generated: u64,
    pub(super) tried: u64,
    /// Whether a refused send's claim counts. A search for a state set alone reads none.
    pub(super) reads_claims: bool,
    /// Where a send was refused, by stored state and offered move, with a journal-only send's sentence:
    /// every run of a journal-only send, and the first run of each action whose send claims otherwise,
    /// so that one refusal can't hide another.
    pub(super) refused_sends: Vec<(u32, u32, Option<String>)>,
    /// What those hold, and what their runs will hold in the report. Those runs are built once the levels are
    /// over, after the last read of the budget, so they count from when they are kept. The one run an ending
    /// holds doesn't: it is one run, whatever else the search did.
    pub(super) refused_bytes: u64,
    /// What each start state takes in a run, by which start state it is, as each of those runs holds its own.
    pub(super) start_bytes: Vec<usize>,
    /// The actions whose claim has a refused run already.
    pub(super) claim_refused: Vec<bool>,
    /// The range of the last level it finished.
    pub(super) level_start: u32,
    pub(super) level_end: u32,
    pub(super) depth: u64,
    pub(super) offered: Vec<S::Move>,
    pub(super) best: Vec<u8>,
    pub(super) trial: Vec<u8>,
}

/*@ } @*/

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

/*@ verus! { @*/

/*@
/// One list of bytes comes before another: at the first byte they differ, or by ending first. This is the order of
/// slices of bytes.
pub open spec fn comes_before(one: Seq<u8>, other: Seq<u8>) -> bool
    decreases one.len(),
{
    if other.len() == 0 {
        false
    } else if one.len() == 0 {
        true
    } else if one[0] != other[0] {
        one[0] < other[0]
    } else {
        comes_before(one.drop_first(), other.drop_first())
    }
}

/// The smallest bytes a state has under the first `count` of these renamings, the earliest of them on a tie.
pub open spec fn smallest_of<S: ExploreStep>(step: S, renamings: Seq<Renaming>, state: S::State, count: nat) -> Seq<u8>
    decreases count,
{
    if count == 0 {
        Seq::empty()
    } else if count == 1 {
        step.encoded(state, renamings[0])
    } else if comes_before(
        step.encoded(state, renamings[count - 1]),
        smallest_of(step, renamings, state, (count - 1) as nat),
    ) {
        step.encoded(state, renamings[count - 1])
    } else {
        smallest_of(step, renamings, state, (count - 1) as nat)
    }
}

/// A state's canonical bytes: all the search keeps of it.
pub open spec fn canonical<S: ExploreStep>(step: S, renamings: Seq<Renaming>, state: S::State) -> Seq<u8> {
    smallest_of(step, renamings, state, renamings.len())
}

/// A state with these exact bytes is here.
pub open spec fn is_stored(store: StateStore, bytes: Seq<u8>) -> bool {
    exists|at: int| 0 <= at < store.held() && #[trigger] store.state_at(at) == bytes
}

/// All that this move can give from this state is here.
pub open spec fn gives_only_stored<S: ExploreStep>(
    step: S,
    renamings: Seq<Renaming>,
    store: StateStore,
    state: S::State,
    one_move: S::Move,
) -> bool {
    forall|next: S::State| #[trigger] step.gives(state, one_move, next)
        ==> is_stored(store, canonical(step, renamings, next))
}

/// Every way on from this state ends in a state that is here: every move of the app's, and a copy of what every
/// row S-WORK-12 lets go delivers. This is what it means to have gone on from a state.
pub open spec fn gone_on_from<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    state: S::State,
) -> bool {
    &&& forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        ==> gives_only_stored(step, renamings, store, state, one_move)
    &&& forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(state).contains(row) && may_go(step.pending_at(state), row)
        ==> exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && gives_only_stored(step, renamings, store, state, one_move)
}

/// The search has gone on from the state stored at this index.
pub open spec fn gone_on_from_index<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    at: int,
) -> bool {
    match step.decoded(store.state_at(at)) {
        Some(state) => gone_on_from(step, instance, renamings, store, state),
        None => false,
    }
}

/// What holds of a search between its levels (S-VERIFY-04, C-12's "coverage claim is exactly true"): every state a
/// run may start in is here, the levels it has checked are the first of what is here, and it has gone on from every
/// state before the last one.
pub open spec fn levels_hold<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    level_start: u32,
    level_end: u32,
) -> bool {
    &&& level_start <= level_end <= store.held()
    &&& forall|at: int| 0 <= at < step.starts_at(instance).len()
        ==> is_stored(store, canonical(step, renamings, #[trigger] step.starts_at(instance)[at]))
    &&& forall|at: int| 0 <= at < level_start
        ==> #[trigger] gone_on_from_index(step, instance, renamings, store, at)
}

/// A real run reaches this state in this many moves: from a state a run may start in, each move one its state
/// offers and the step takes.
pub open spec fn reached_in<S: ExploreStep>(step: S, instance: Instance<S::Value>, state: S::State, moves: nat) -> bool
    decreases moves,
{
    if moves == 0 {
        step.starts_at(instance).contains(state)
    } else {
        exists|before: S::State, one_move: S::Move| {
            &&& reached_in(step, instance, before, (moves - 1) as nat)
            &&& offers(step, instance, before, one_move)
            &&& #[trigger] step.gives(before, one_move, state)
        }
    }
}

/// Renaming records changes nothing the search can miss: a move's copy is that move, and whatever a state can do,
/// the state its canonical bytes decode to can do too, with the same canonical result. S-VERIFY-04's step promises
/// this of its renamings, Lean's proof of the search assumes it, and `checks/48-explorer-search` holds the step to it.
pub open spec fn renamings_are_lawful<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
) -> bool {
    &&& forall|delivers: S::Move, copy: S::Move| #[trigger] call_ensures(S::Move::clone, (&delivers,), copy) ==> copy == delivers
    &&& forall|state: S::State, one_move: S::Move, next: S::State|
        offers(step, instance, state, one_move) && #[trigger] step.gives(state, one_move, next)
        ==> match step.decoded(canonical(step, renamings, state)) {
            Some(read) => exists|other_move: S::Move, other_next: S::State| {
                &&& offers(step, instance, read, other_move)
                &&& #[trigger] step.gives(read, other_move, other_next)
                &&& canonical(step, renamings, other_next) == canonical(step, renamings, next)
            },
            None => true,
        }
}

/// The coverage a search claims: every state a real run reaches in at most `depth` moves is in its first
/// `level_end` states, as canonical bytes. Search reports this as "explored to depth N".
pub open spec fn covers_to_depth<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    depth: u64,
    level_end: u32,
) -> bool {
    forall|state: S::State, moves: nat| moves <= depth && #[trigger] reached_in(step, instance, state, moves)
        ==> exists|at: int| 0 <= at < level_end && #[trigger] store.state_at(at) == canonical(step, renamings, state)
}

/// The coverage of a search with nothing new left: every state any real run reaches.
pub open spec fn covers_all<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
) -> bool {
    forall|state: S::State, moves: nat| #[trigger] reached_in(step, instance, state, moves)
        ==> is_stored(store, canonical(step, renamings, state))
}

/// With lawful renamings, going on from what a state's canonical bytes read as stores what it can do.
proof fn one_more_move_is_stored<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    before: S::State,
    one_move: S::Move,
    next: S::State,
    at: int,
)
    requires
        renamings_are_lawful(step, instance, renamings),
        offers(step, instance, before, one_move),
        step.gives(before, one_move, next),
        store.state_at(at) == canonical(step, renamings, before),
        gone_on_from_index(step, instance, renamings, store, at),
    ensures
        is_stored(store, canonical(step, renamings, next)),
{
    let read = step.decoded(canonical(step, renamings, before)).unwrap();
    assert(step.gives(before, one_move, next));
    let (other_move, other_next) = choose|other_move: S::Move, other_next: S::State| {
        &&& offers(step, instance, read, other_move)
        &&& #[trigger] step.gives(read, other_move, other_next)
        &&& canonical(step, renamings, other_next) == canonical(step, renamings, next)
    };
    assert(gone_on_from(step, instance, renamings, store, read));
    if step.app_moves_at(instance, read).contains(other_move) {
        assert(gives_only_stored(step, renamings, store, read, other_move));
    } else {
        let row = choose|row: PendingRow<S::Move>| {
            &&& step.pending_at(read).contains(row)
            &&& may_go(step.pending_at(read), row)
            &&& #[trigger] call_ensures(S::Move::clone, (&row.delivers,), other_move)
        };
        let copy = choose|copy: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), copy)
            && gives_only_stored(step, renamings, store, read, copy);
        assert(copy == row.delivers);
        assert(other_move == row.delivers);
        assert(gives_only_stored(step, renamings, store, read, other_move));
    }
    assert(is_stored(store, canonical(step, renamings, other_next)));
}

/// So when a search has gone on from every state it stored, it holds every state any real run reaches.
proof fn going_on_from_all_covers_all<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    level_start: u32,
    level_end: u32,
)
    requires
        renamings_are_lawful(step, instance, renamings),
        levels_hold(step, instance, renamings, store, level_start, level_end),
        level_start == level_end,
        level_end == store.held(),
    ensures
        covers_all(step, instance, renamings, store),
{
    assert forall|state: S::State, moves: nat| #[trigger] reached_in(step, instance, state, moves)
        implies is_stored(store, canonical(step, renamings, state)) by {
        reached_is_stored(step, instance, renamings, store, level_start, level_end, state, moves);
    }
}

proof fn reached_is_stored<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    level_start: u32,
    level_end: u32,
    state: S::State,
    moves: nat,
)
    requires
        renamings_are_lawful(step, instance, renamings),
        levels_hold(step, instance, renamings, store, level_start, level_end),
        level_start == level_end,
        level_end == store.held(),
        reached_in(step, instance, state, moves),
    ensures
        is_stored(store, canonical(step, renamings, state)),
    decreases moves,
{
    if moves == 0 {
        let place = choose|place: int| 0 <= place < step.starts_at(instance).len() && step.starts_at(instance)[place] == state;
        assert(is_stored(store, canonical(step, renamings, step.starts_at(instance)[place])));
    } else {
        let (before, one_move) = choose|before: S::State, one_move: S::Move| {
            &&& reached_in(step, instance, before, (moves - 1) as nat)
            &&& offers(step, instance, before, one_move)
            &&& #[trigger] step.gives(before, one_move, state)
        };
        reached_is_stored(step, instance, renamings, store, level_start, level_end, before, (moves - 1) as nat);
        let at = choose|at: int| 0 <= at < store.held() && #[trigger] store.state_at(at) == canonical(step, renamings, before);
        assert(gone_on_from_index(step, instance, renamings, store, at));
        one_more_move_is_stored(step, instance, renamings, store, before, one_move, state, at);
    }
}

/// Coverage stays as more is stored.
proof fn coverage_stays<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    before: StateStore,
    after: StateStore,
    depth: u64,
    level_end: u32,
)
    requires
        after.keeps(before),
        level_end <= before.held(),
        covers_to_depth(step, instance, renamings, before, depth, level_end),
    ensures
        covers_to_depth(step, instance, renamings, after, depth, level_end),
{
    assert forall|state: S::State, moves: nat| moves <= depth && #[trigger] reached_in(step, instance, state, moves)
        implies exists|at: int| 0 <= at < level_end && #[trigger] after.state_at(at) == canonical(step, renamings, state) by {
        let at = choose|at: int| 0 <= at < level_end && #[trigger] before.state_at(at) == canonical(step, renamings, state);
        assert(after.state_at(at) == before.state_at(at));
    }
}

/// Keeping what is stored keeps it stored.
proof fn stored_stays(before: StateStore, after: StateStore, bytes: Seq<u8>)
    requires
        after.keeps(before),
        is_stored(before, bytes),
    ensures
        is_stored(after, bytes),
{
    let at = choose|at: int| 0 <= at < before.held() && #[trigger] before.state_at(at) == bytes;
    assert(after.state_at(at) == before.state_at(at));
}

/// So having gone on from a state stays so, however much more is stored.
proof fn gone_on_stays<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    before: StateStore,
    after: StateStore,
    state: S::State,
)
    requires
        after.keeps(before),
        gone_on_from(step, instance, renamings, before, state),
    ensures
        gone_on_from(step, instance, renamings, after, state),
{
    assert forall|one_move: S::Move| gives_only_stored(step, renamings, before, state, one_move)
        implies gives_only_stored(step, renamings, after, state, one_move) by {
        assert forall|next: S::State| #[trigger] step.gives(state, one_move, next)
            implies is_stored(after, canonical(step, renamings, next)) by {
            stored_stays(before, after, canonical(step, renamings, next));
        }
    }
    assert forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(state).contains(row) && may_go(step.pending_at(state), row)
        implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && gives_only_stored(step, renamings, after, state, one_move) by {
        let one_move = choose|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && gives_only_stored(step, renamings, before, state, one_move);
        assert(gives_only_stored(step, renamings, after, state, one_move));
    }
}

/// What keeps what keeps it, keeps it.
proof fn keeps_on(first: StateStore, second: StateStore, third: StateStore)
    requires
        second.keeps(first),
        third.keeps(second),
    ensures
        third.keeps(first),
{
    assert forall|at: int| 0 <= at < first.held() implies #[trigger] third.state_at(at) == first.state_at(at) by {
        assert(second.state_at(at) == first.state_at(at));
        assert(third.state_at(at) == second.state_at(at));
    }
}

/// All that holds between levels goes on holding as more is stored.
proof fn levels_stay<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    before: StateStore,
    after: StateStore,
    level_start: u32,
    level_end: u32,
)
    requires
        after.keeps(before),
        levels_hold(step, instance, renamings, before, level_start, level_end),
    ensures
        levels_hold(step, instance, renamings, after, level_start, level_end),
{
    assert forall|at: int| 0 <= at < step.starts_at(instance).len()
        implies is_stored(after, canonical(step, renamings, #[trigger] step.starts_at(instance)[at])) by {
        stored_stays(before, after, canonical(step, renamings, step.starts_at(instance)[at]));
    }
    assert forall|at: int| 0 <= at < level_start
        implies #[trigger] gone_on_from_index(step, instance, renamings, after, at) by {
        gone_on_from_index_stays(step, instance, renamings, before, after, at);
    }
}

proof fn gone_on_from_index_stays<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    before: StateStore,
    after: StateStore,
    at: int,
)
    requires
        after.keeps(before),
        0 <= at < before.held(),
        gone_on_from_index(step, instance, renamings, before, at),
    ensures
        gone_on_from_index(step, instance, renamings, after, at),
{
    assert(after.state_at(at) == before.state_at(at));
    gone_on_stays(step, instance, renamings, before, after, step.decoded(before.state_at(at)).unwrap());
}
@*/

/// Does this come before that, as a slice of bytes orders them?
fn bytes_come_before(one: &[u8], other: &[u8]) -> bool /*@ named before @*/
/*@ ensures before == comes_before(one@, other@), @*/
{
    /*@
    proof {
        assert(one@.subrange(0, one@.len() as int) =~= one@);
        assert(other@.subrange(0, other@.len() as int) =~= other@);
    }
    @*/
    for at in 0..one.len().min(other.len())
    /*@
        invariant
            comes_before(one@.subrange(at as int, one@.len() as int), other@.subrange(at as int, other@.len() as int))
                == comes_before(one@, other@),
    @*/
    {
        let (Some(ours), Some(theirs)) = (one.get(at), other.get(at)) else {
            return false;
        };
        /*@
        proof {
            let left = one@.subrange(at as int, one@.len() as int);
            let right = other@.subrange(at as int, other@.len() as int);
            assert(left.drop_first() =~= one@.subrange(at + 1, one@.len() as int));
            assert(right.drop_first() =~= other@.subrange(at + 1, other@.len() as int));
            assert(left[0] == one@[at as int]);
            assert(right[0] == other@[at as int]);
        }
        @*/
        if *ours != *theirs {
            return *ours < *theirs;
        }
    }
    one.len() < other.len()
}

impl<'a, S: ExploreStep> Walk<'a, S> {
    /*@
    /// What every way of walking on keeps as it was: what it walks over, how far it has come and what it holds.
    spec fn walks_the_same(before: Self, after: Self) -> bool {
        &&& after.step == before.step
        &&& after.instance == before.instance
        &&& after.renamings == before.renamings
        &&& after.limits == before.limits
        &&& after.level_start == before.level_start
        &&& after.level_end == before.level_end
        &&& after.depth == before.depth
    }

    /// `walks_the_same`, with nothing more stored either.
    spec fn stores_the_same(before: Self, after: Self) -> bool {
        &&& Self::walks_the_same(before, after)
        &&& after.store == before.store
    }

    spec fn canonical_of(self, state: S::State) -> Seq<u8> {
        canonical(*self.step, self.renamings.all@, state)
    }
    @*/

    /// The stored state at an index, if there is one and it reads.
    pub(super) fn decode(&self, index: u32) -> Result<S::State, Defect> /*@ named state @*/
    /*@
        ensures
            state matches Ok(state) ==> index < self.store.held()
                && self.step.decoded(self.store.state_at(index as int)) == Some(state),
    @*/ {
        let Some(bytes) = self.store.state(index) else {
            return Err(Defect::StateNotStored);
        };
        match self.step.decode(bytes) {
            Some(state) => Ok(state),
            None => Err(Defect::StateDoesNotDecode),
        }
    }

    /// Leaves the state's canonical bytes in `best`: the smallest it has under any renaming.
    fn canonicalize(&mut self, state: &S::State)
    /*@
        ensures
            Self::stores_the_same(*old(self), *final(self)),
            final(self).best@ == old(self).canonical_of(*state),
    @*/
    {
        self.best.clear();
        let mut first = true;
        for renaming in /*@ it: @*/ self.renamings.all.iter()
        /*@
            invariant
                Self::stores_the_same(*old(self), *self),
                first == (it.index@ == 0),
                self.best@ == smallest_of(*self.step, self.renamings.all@, *state, it.index@ as nat),
        @*/
        {
            self.trial.clear();
            self.step.encode(state, renaming, &mut self.trial);
            /*@
            proof {
                assert(self.renamings.all@[it.index@ as int] == *renaming);
                assert(self.trial@ =~= self.step.encoded(*state, *renaming));
            }
            @*/
            if first || bytes_come_before(self.trial.as_slice(), self.best.as_slice()) {
                core::mem::swap(&mut self.best, &mut self.trial);
            }
            first = false;
        }
    }

    /// The first action with more assignments of its inputs than the budget holds, and how many. A product
    /// exactly at the budget runs.
    fn assignments_past_budget(&self) -> Option<LevelsEnd> /*@ named past @*/
    /*@ ensures past matches Some(end) ==> end is AssignmentsPastBudget, @*/ {
        for action in 0..self.facts.actions.len() {
            let mut product = Some(1_u64);
            for pair in self.facts.action_inputs.iter() {
                if pair.0 == action {
                    product = match product {
                        Some(total) => match u64::try_from(self.instance.how_many_values_of(pair.1)) {
                            Ok(values) => total.checked_mul(values),
                            Err(_) => None,
                        },
                        None => None,
                    };
                }
            }
            let fits = match product {
                Some(product) => product <= self.limits.max_states.0,
                None => false,
            };
            if !fits {
                return Some(LevelsEnd::AssignmentsPastBudget { action, product });
            }
        }
        None
    }

    /// Runs the levels through to an ending. `rule` is what stops it, if anything does. Each ending says only what
    /// it found: one that says nothing was left has gone on from every state it stored.
    pub(super) fn run_levels(&mut self, rule: Option<usize>) -> LevelsEnd /*@ named end @*/
    /*@
        requires
            old(self).store.well(),
            old(self).store.held() == 0,
            old(self).level_start == 0,
            old(self).level_end == 0,
            old(self).depth == 0,
        ensures
            final(self).store.well(),
            match end {
                LevelsEnd::Exhausted => {
                    &&& levels_hold(*final(self).step, *final(self).instance, final(self).renamings.all@, final(self).store, final(self).level_start, final(self).level_end)
                    &&& final(self).level_start == final(self).level_end
                    &&& final(self).level_end == final(self).store.held()
                    &&& renamings_are_lawful(*final(self).step, *final(self).instance, final(self).renamings.all@)
                        ==> covers_all(*final(self).step, *final(self).instance, final(self).renamings.all@, final(self).store)
                },
                LevelsEnd::Broken(_) | LevelsEnd::HitDepthBound | LevelsEnd::RanOutOfBudget(_) => {
                    &&& levels_hold(*final(self).step, *final(self).instance, final(self).renamings.all@, final(self).store, final(self).level_start, final(self).level_end)
                    &&& renamings_are_lawful(*final(self).step, *final(self).instance, final(self).renamings.all@)
                        ==> covers_to_depth(*final(self).step, *final(self).instance, final(self).renamings.all@, final(self).store, final(self).depth, final(self).level_end)
                },
                _ => true,
            },
    @*/ {
        let enabled = match filled(false, self.facts.actions.len()) {
            Ok(enabled) => enabled,
            Err(defect) => return LevelsEnd::Defect(defect),
        };
        let claim_refused = match filled(false, self.facts.actions.len()) {
            Ok(claim_refused) => claim_refused,
            Err(defect) => return LevelsEnd::Defect(defect),
        };
        self.enabled = enabled;
        self.claim_refused = claim_refused;
        if let Some(past) = self.assignments_past_budget() {
            return past;
        }
        let starts = self.step.start(self.instance);
        let mut ordinal = 0_usize;
        for state in /*@ it: @*/ starts.iter()
        /*@
            invariant
                self.store.well(),
                self.store.held() <= u32::MAX,
                self.level_start == 0,
                self.level_end == 0,
                self.depth == 0,
                self.step == old(self).step,
                self.instance == old(self).instance,
                self.renamings == old(self).renamings,
                starts@ == self.step.starts_at(*self.instance),
                forall|at: int| 0 <= at < it.index@
                    ==> is_stored(self.store, canonical(*self.step, self.renamings.all@, #[trigger] starts@[at])),
        @*/
        {
            /*@ let ghost before = self.store; @*/
            self.canonicalize(state);
            let mut best = Vec::new();
            core::mem::swap(&mut best, &mut self.best);
            let inserted = self.store.insert(best.as_slice(), None, ordinal_of(ordinal));
            /*@ let ghost held = best@; @*/
            self.best = best;
            if matches!(inserted, Inserted::Full) {
                return LevelsEnd::Defect(Defect::StoreFull);
            }
            let held_in_a_run = self.plain_bytes(state).len();
            self.start_bytes.push(held_in_a_run);
            /*@
            proof {
                self.store.index_names_each();
                assert(starts@[it.index@ as int] == *state);
                let filled_at = match inserted {
                    Inserted::New(index) => index as int,
                    Inserted::Seen(index) => index as int,
                    Inserted::Full => 0,
                };
                assert(self.store.state_at(filled_at) == held);
                assert(is_stored(self.store, canonical(*self.step, self.renamings.all@, *state)));
                assert forall|at: int| 0 <= at < it.index@ + 1
                    implies is_stored(self.store, canonical(*self.step, self.renamings.all@, #[trigger] starts@[at])) by {
                    if at < it.index@ {
                        stored_stays(before, self.store, canonical(*self.step, self.renamings.all@, starts@[at]));
                    }
                }
            }
            @*/
            ordinal = ordinal.saturating_add(1);
        }
        self.level_end = self.store.len();
        /*@
        proof {
            self.store.index_names_each();
            assert forall|state: S::State, moves: nat|
                moves <= self.depth && #[trigger] reached_in(*self.step, *self.instance, state, moves)
                implies exists|at: int| 0 <= at < self.level_end
                    && #[trigger] self.store.state_at(at) == canonical(*self.step, self.renamings.all@, state) by {
                assert(moves == 0);
                let place = choose|place: int| 0 <= place < starts@.len() && starts@[place] == state;
                assert(is_stored(self.store, canonical(*self.step, self.renamings.all@, starts@[place])));
            }
        }
        @*/
        loop
        /*@
            invariant
                self.store.well(),
                self.step == old(self).step,
                self.instance == old(self).instance,
                self.renamings == old(self).renamings,
                self.store.held() <= u32::MAX,
                self.level_end == self.store.held(),
                self.level_start <= self.level_end,
                levels_hold(*self.step, *self.instance, self.renamings.all@, self.store, self.level_start, self.level_end),
                renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                    ==> covers_to_depth(*self.step, *self.instance, self.renamings.all@, self.store, self.depth, self.level_end),
            decreases
                u32::MAX - self.level_start,
        @*/
        {
            if let Some(rule) = rule {
                for index in self.level_start..self.level_end
                /*@
                    invariant
                        self.store.well(),
                        levels_hold(*self.step, *self.instance, self.renamings.all@, self.store, self.level_start, self.level_end),
                        renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                            ==> covers_to_depth(*self.step, *self.instance, self.renamings.all@, self.store, self.depth, self.level_end),
                @*/
                {
                    let state = match self.decode(index) {
                        Ok(state) => state,
                        Err(defect) => return LevelsEnd::Defect(defect),
                    };
                    if matches!(self.step.rule_at(rule, &state), RuleAt::Broken) {
                        return LevelsEnd::Broken(index);
                    }
                }
            }
            if self.level_start == self.level_end {
                /*@
                proof {
                    if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                        going_on_from_all_covers_all(*self.step, *self.instance, self.renamings.all@, self.store, self.level_start, self.level_end);
                    }
                }
                @*/
                return LevelsEnd::Exhausted;
            }
            if self.depth >= self.limits.max_depth.0 {
                return LevelsEnd::HitDepthBound;
            }
            /*@ let ghost before = self.store; @*/
            let stopped = self.next_level();
            /*@
            proof {
                levels_stay(*self.step, *self.instance, self.renamings.all@, before, self.store, self.level_start, self.level_end);
                self.store.index_names_each();
                if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                    coverage_stays(*self.step, *self.instance, self.renamings.all@, before, self.store, self.depth, self.level_end);
                }
            }
            @*/
            if let Some(end) = stopped {
                return end;
            }
            // Before the level counts: no rule has read it yet, so the report must not claim it.
            if self.past_bytes_budget() {
                return LevelsEnd::RanOutOfBudget(BudgetKind::BytesPerState);
            }
            /*@
            proof {
                assert forall|at: int| 0 <= at < self.level_end
                    implies #[trigger] gone_on_from_index(*self.step, *self.instance, self.renamings.all@, self.store, at) by {
                    if at >= self.level_start {
                        assert(gone_on_from_index(*self.step, *self.instance, self.renamings.all@, self.store, at));
                    }
                }
            }
            @*/
            /*@ let ghost was_depth = self.depth; let ghost was_end = self.level_end; @*/
            self.level_start = self.level_end;
            self.level_end = self.store.len();
            self.depth = self.depth.saturating_add(1);
            /*@
            proof {
                if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                    let renamings = self.renamings.all@;
                    assert forall|state: S::State, moves: nat|
                        moves <= self.depth && #[trigger] reached_in(*self.step, *self.instance, state, moves)
                        implies exists|at: int| 0 <= at < self.level_end
                            && #[trigger] self.store.state_at(at) == canonical(*self.step, renamings, state) by {
                        if moves <= was_depth {
                            let at = choose|at: int| 0 <= at < was_end
                                && #[trigger] self.store.state_at(at) == canonical(*self.step, renamings, state);
                            assert(self.store.state_at(at) == canonical(*self.step, renamings, state));
                        } else {
                            let (earlier, one_move) = choose|earlier: S::State, one_move: S::Move| {
                                &&& reached_in(*self.step, *self.instance, earlier, (moves - 1) as nat)
                                &&& offers(*self.step, *self.instance, earlier, one_move)
                                &&& #[trigger] self.step.gives(earlier, one_move, state)
                            };
                            assert((moves - 1) as nat <= was_depth);
                            let at = choose|at: int| 0 <= at < was_end
                                && #[trigger] self.store.state_at(at) == canonical(*self.step, renamings, earlier);
                            assert(gone_on_from_index(*self.step, *self.instance, renamings, self.store, at));
                            one_more_move_is_stored(*self.step, *self.instance, renamings, self.store, earlier, one_move, state, at);
                            let found = choose|found: int| 0 <= found < self.store.held()
                                && #[trigger] self.store.state_at(found) == canonical(*self.step, renamings, state);
                            assert(self.store.state_at(found) == canonical(*self.step, renamings, state));
                        }
                    }
                }
            }
            @*/
        }
    }

    /// Whether what it has stored has reached the budget per stored state.
    fn past_bytes_budget(&self) -> bool {
        let bytes_at_the_budget = u64::from(self.store.len()).saturating_mul(self.limits.bytes_per_state.0);
        self.stored_bytes() >= bytes_at_the_budget && !self.store.is_empty()
    }

    /// Keeps a refused send's run for the report, if it is one the report lists, and says if it was.
    fn note_refused_send(&mut self, state: &S::State, index: u32, ordinal: u32, one_move: &S::Move) -> bool
/*@ ensures Self::stores_the_same(*old(self), *final(self)), @*/ {
        let mut rows = Vec::new();
        self.step.pending(state, &mut rows);
        let mut sentence = None;
        let mut found = false;
        for row in rows.iter() {
            if !found && row.delivers.eq(one_move) {
                found = true;
                sentence = row.journal_only.clone();
            }
        }
        if sentence.is_none() {
            let action = self.step.action_of(one_move);
            if !self.reads_claims {
                return false;
            }
            match self.claim_refused.get_mut(action) {
                Some(claim) if !*claim => *claim = true,
                _ => return false,
            }
        }
        self.keep_refused_send(index, ordinal, sentence);
        true
    }

    /// What a run to this stored state holds of its start state, as `refused_run` will build it. A state that
    /// isn't stored has no run, and `refused_run` makes that a defect. A run back to its start is no longer than
    /// what is stored.
    fn start_bytes_of(&self, index: u32) -> usize {
        let mut at = index;
        for _ in 0..self.store.len() {
            let Some((parent, ordinal)) = self.store.came_from(at) else {
                return 0;
            };
            if parent == at {
                return self.start_bytes.get(place_of(ordinal)).copied().unwrap_or(0);
            }
            at = parent;
        }
        0
    }

    /// The bytes of a state as it stands, with no renaming.
    pub(super) fn plain_bytes(&self, state: &S::State) -> Vec<u8> {
        let mut bytes = Vec::new();
        let identity = Renaming::identity(self.instance.slot_count());
        self.step.encode(state, &identity, &mut bytes);
        bytes
    }

    /// Adds a refused send to the list, and to what the budget counts: the list's entry, the report's, a copy
    /// of the sentence in each, the start state its run holds, and a move for each level down to here and one
    /// more.
    fn keep_refused_send(&mut self, index: u32, ordinal: u32, sentence: Option<String>)
    /*@ ensures Self::stores_the_same(*old(self), *final(self)), @*/
    {
        let sentence_bytes = match &sentence {
            Some(sentence) => sentence.as_str().len(),
            None => 0,
        };
        let moves = self.depth.saturating_add(1);
        let moves = moves.saturating_mul(count_of(size_of::<S::Move>()));
        let entries = size_of::<(u32, u32, Option<String>)>().saturating_add(size_of::<RefusedSend<S::Move>>());
        self.refused_bytes = self
            .refused_bytes
            .saturating_add(count_of(entries))
            .saturating_add(count_of(sentence_bytes.saturating_mul(2)))
            .saturating_add(count_of(self.start_bytes_of(index)))
            .saturating_add(moves);
        self.refused_sends.push((index, ordinal, sentence));
    }

    /// Everything one more move can do from the level just checked, or why it can't go on.
    fn next_level(&mut self) -> Option<LevelsEnd> /*@ named stopped @*/
    /*@
        requires
            old(self).store.well(),
            old(self).level_start <= old(self).level_end <= old(self).store.held(),
        ensures
            Self::walks_the_same(*old(self), *final(self)),
            final(self).store.well(),
            final(self).store.keeps(old(self).store),
            stopped matches Some(end) ==> end is RanOutOfBudget || end is Defect,
            stopped is None ==> forall|at: int| old(self).level_start <= at < old(self).level_end
                ==> #[trigger] gone_on_from_index(*final(self).step, *final(self).instance, final(self).renamings.all@, final(self).store, at),
    @*/ {
        for index in self.level_start..self.level_end
        /*@
            invariant
                Self::walks_the_same(*old(self), *self),
                self.store.well(),
                self.store.keeps(old(self).store),
                self.level_start <= self.level_end <= old(self).store.held(),
                forall|at: int| self.level_start <= at < index
                    ==> #[trigger] gone_on_from_index(*self.step, *self.instance, self.renamings.all@, self.store, at),
        @*/
        {
            /*@ proof { keeps_on(old(self).store, self.store, self.store); } @*/
            let state = match self.decode(index) {
                Ok(state) => state,
                Err(defect) => return Some(LevelsEnd::Defect(defect)),
            };
            let mut offered = Vec::new();
            core::mem::swap(&mut offered, &mut self.offered);
            offered_moves(self.step, self.instance, &state, &mut offered);
            /*@ let ghost before_this_state = self.store; @*/
            let mut ordinal = 0_usize;
            for one_move in /*@ it: @*/ offered.iter()
            /*@
                invariant
                    Self::walks_the_same(*old(self), *self),
                    self.store.well(),
                    before_this_state.keeps(old(self).store),
                    self.store.keeps(before_this_state),
                    self.store.keeps(old(self).store),
                    forall|at: int| 0 <= at < it.index@ ==> gives_only_stored(
                        *self.step, self.renamings.all@, self.store, state, #[trigger] offered@[at],
                    ),
            @*/
            {
                /*@ let ghost before_this_move = self.store; @*/
                if self.tried >= self.limits.max_states.0 {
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
                    return Some(LevelsEnd::RanOutOfBudget(BudgetKind::BytesPerState));
                }
                if let Some(next) = next {
                    self.generated = self.generated.saturating_add(1);
                    // Past the actions, so it marks none: a move refused and journaled enabled nothing.
                    let action = if refused_action {
                        self.enabled.len()
                    } else {
                        self.step.action_of(one_move)
                    };
                    if let Some(enabled) = self.enabled.get_mut(action) {
                        *enabled = true;
                    }
                    self.canonicalize(&next);
                    let mut best = Vec::new();
                    core::mem::swap(&mut best, &mut self.best);
                    let inserted = self.store.insert(best.as_slice(), Some(index), ordinal_of(ordinal));
                    /*@ let ghost held = best@; @*/
                    self.best = best;
                    let target = match inserted {
                        Inserted::New(target) => {
                            if u64::from(self.store.len()) > self.limits.max_states.0 {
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
                    /*@
                    proof {
                        assert(self.store.state_at(target as int) == held);
                        assert(is_stored(self.store, canonical(*self.step, self.renamings.all@, next)));
                    }
                    @*/
                }
                /*@
                proof {
                    keeps_on(before_this_state, before_this_move, self.store);
                    keeps_on(old(self).store, before_this_move, self.store);
                    assert(offered@[it.index@ as int] == *one_move);
                    assert forall|at: int| 0 <= at < it.index@ + 1 implies gives_only_stored(
                        *self.step, self.renamings.all@, self.store, state, #[trigger] offered@[at],
                    ) by {
                        if at < it.index@ {
                            assert forall|other: S::State| #[trigger] self.step.gives(state, offered@[at], other)
                                implies is_stored(self.store, canonical(*self.step, self.renamings.all@, other)) by {
                                stored_stays(before_this_move, self.store, canonical(*self.step, self.renamings.all@, other));
                            }
                        }
                    }
                }
                @*/
                ordinal = ordinal.saturating_add(1);
            }
            /*@
            proof {
                let at_index = index as int;
                assert(self.store.state_at(at_index) == before_this_state.state_at(at_index));
                let renamings = self.renamings.all@;
                assert forall|one_move: S::Move| #[trigger] self.step.app_moves_at(*self.instance, state).contains(one_move)
                    implies gives_only_stored(*self.step, renamings, self.store, state, one_move) by {
                    assert(offered@.contains(one_move));
                    let place = choose|place: int| 0 <= place < offered@.len() && offered@[place] == one_move;
                    assert(gives_only_stored(*self.step, renamings, self.store, state, offered@[place]));
                }
                assert forall|row: PendingRow<S::Move>|
                    #[trigger] self.step.pending_at(state).contains(row) && may_go(self.step.pending_at(state), row)
                    implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
                        && gives_only_stored(*self.step, renamings, self.store, state, one_move) by {
                    let place = choose|place: int| 0 <= place < offered@.len()
                        && #[trigger] call_ensures(S::Move::clone, (&row.delivers,), offered@[place]);
                    assert(gives_only_stored(*self.step, renamings, self.store, state, offered@[place]));
                }
                assert(gone_on_from(*self.step, *self.instance, renamings, self.store, state));
                assert(gone_on_from_index(*self.step, *self.instance, renamings, self.store, at_index));
                assert forall|at: int| self.level_start <= at < index + 1
                    implies #[trigger] gone_on_from_index(*self.step, *self.instance, renamings, self.store, at) by {
                    if at < index {
                        gone_on_from_index_stays(*self.step, *self.instance, renamings, before_this_state, self.store, at);
                    }
                }
            }
            @*/
            self.offered = offered;
            if let Some(graph) = &mut self.graph {
                graph.ends.push(graph.edges.len());
            }
        }
        None
    }

    /// What the budget counts as stored: the states, a liveness search's graph, and the refused sends kept.
    fn stored_bytes(&self) -> u64 {
        let graph = match &self.graph {
            Some(graph) => graph.stored_bytes(),
            None => 0,
        };
        self.store
            .stored_bytes()
            .saturating_add(graph)
            .saturating_add(self.refused_bytes)
    }
}

/*@ } @*/
