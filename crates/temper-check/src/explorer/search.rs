//! The search, level by level, as C-12's Lean proof states it for any step function: check a level in
//! order, stop at the first state that breaks the rule, and only then build the next level from it. So
//! the first bad run is one of the shortest, and it is the same on every run.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::{Debug, Write};

use temper_ir::limits::{Bytes, Count, Levels};
use temper_ir::values::Name;
use temper_step::explore::{AppFacts, ExploreStep, Instance, Renaming, RuleAt, Taken, offered_moves};
/*@ use temper_step::explore::RecordSlots; @*/
/*@ use temper_step::explore::{PendingRow, may_go, offers, offers_all}; @*/
/*@ use super::coverage::*; @*/

use super::bounds::{Renamings, renamings};
use super::replay::{replay_taking, run_that_breaks_the_rule};
/*@ use super::replay::{is_a_bug, is_among, is_real_run}; @*/
use super::report::{Bounds, BrokenRun, BudgetKind, Defect, Ending, RefusedSend, Report};
use super::store::{Inserted, StateStore, copied, filled, place_of, same_bytes};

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

/*@ data { @*/

/// A report, and the states behind it. Only the first `report.states` of them are what it claims: the
/// rest come from a level it did not finish.
#[derive(Clone, Debug)]
pub struct Searched<M> {
    pub report: Report<M>,
    pub store: StateStore,
}

/// What a search's report calls its bounds, printed before it starts.
pub(super) struct BoundNames {
    pub(super) records: Vec<(String, usize)>,
    pub(super) inputs: Vec<(String, String)>,
    pub(super) renamed: Vec<String>,
    pub(super) not_renamed: Vec<String>,
}

/// What a search is given before it starts: the app, the renamings it tries, and what its report calls things.
pub(super) struct Setting<V> {
    pub(super) facts: AppFacts<V>,
    pub(super) renamings: Renamings,
    pub(super) bound_names: BoundNames,
    /// What each action is called, as a report names it. None if the step lists it under what no action can be called.
    pub(super) action_names: Vec<Option<Name>>,
}

/*@ } @*/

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
    /*@
    /// Where the moves out of a state start, of those it has finished.
    pub closed spec fn start_of(&self, index: int) -> int {
        if index <= 0 { 0 } else { self.ends@[index - 1] as int }
    }

    /// It holds one more move than that one, which reaches this target.
    pub closed spec fn noted_edge(&self, before: Graph, target: u32) -> bool {
        &&& self.edges@.len() == before.edges@.len() + 1
        &&& self.edges@.last().target == target
        &&& self.ends@ == before.ends@
    }

    /// It has finished one more state than that one, where it had got to.
    pub closed spec fn ended_state(&self, before: Graph) -> bool {
        &&& self.ends@.len() == before.ends@.len() + 1
        &&& forall|place: int| 0 <= place < before.ends@.len() ==> #[trigger] self.ends@[place] == before.ends@[place]
        &&& self.ends@[before.ends@.len() as int] as int == before.edges@.len()
    }

    /// How many ways it holds.
    pub closed spec fn ways_held(&self) -> nat {
        self.edges@.len()
    }

    /// This place in the graph is a move out of this finished state.
    pub closed spec fn goes_from(&self, index: int, place: int) -> bool {
        &&& 0 <= index < self.ends@.len()
        &&& self.start_of(index) <= place < self.ends@[index]
    }

    /// Where the move at this place goes.
    pub closed spec fn way_target(&self, place: int) -> u32 {
        self.edges@[place].target
    }

    /// How many states it has finished the moves of.
    pub closed spec fn finished(&self) -> nat {
        self.ends@.len()
    }

    /// The moves out of each finished state are in order, and none is cut off.
    pub closed spec fn well(&self) -> bool {
        &&& forall|one: int, later: int| 0 <= one <= later < self.ends@.len() ==> self.ends@[one] <= self.ends@[later]
        &&& forall|one: int| 0 <= one < self.ends@.len() ==> self.ends@[one] <= self.edges@.len()
    }

    /// A move out of this state, as it stored it, reaches the state stored with these bytes.
    pub closed spec fn has_way(&self, store: StateStore, index: int, upto: int, bytes: Seq<u8>) -> bool {
        exists|place: int| {
            &&& self.start_of(index) <= place < upto
            &&& 0 <= place < self.edges@.len()
            &&& self.edges@[place].target < store.held()
            &&& #[trigger] store.state_at(self.edges@[place].target as int) == bytes
        }
    }

    /// Whatever this move gives from this state, a move out of the state stored here reaches it.
    pub closed spec fn holds_move<S: ExploreStep>(
        &self,
        step: S,
        renamings: Seq<Renaming>,
        store: StateStore,
        index: int,
        upto: int,
        state: S::State,
        one_move: S::Move,
    ) -> bool {
        forall|next: S::State| #[trigger] step.gives(state, one_move, next)
            ==> self.has_way(store, index, upto, canonical(step, renamings, next))
    }

    /// It holds every way on from this state.
    pub closed spec fn holds_state<S: ExploreStep>(
        &self,
        step: S,
        instance: Instance<S::Value>,
        renamings: Seq<Renaming>,
        store: StateStore,
        index: int,
        upto: int,
        state: S::State,
    ) -> bool {
        &&& forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
            ==> self.holds_move(step, renamings, store, index, upto, state, one_move)
        &&& forall|row: PendingRow<S::Move>|
            #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
            ==> exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
                && self.holds_move(step, renamings, store, index, upto, state, one_move)
    }

    /// It holds every way on from each of the first states stored that it has finished.
    pub closed spec fn holds_all_of<S: ExploreStep>(
        &self,
        step: S,
        instance: Instance<S::Value>,
        renamings: Seq<Renaming>,
        store: StateStore,
        upto: int,
    ) -> bool {
        &&& self.well()
        &&& self.ends@.len() == upto
        &&& forall|at: int| 0 <= at < upto ==> match step.decoded(#[trigger] store.state_at(at)) {
            Some(state) => self.holds_state(step, instance, renamings, store, at, self.ends@[at] as int, state),
            None => true,
        }
    }

    /// A graph that holds all that one did, and goes on from there.
    pub closed spec fn grows_from(&self, before: Graph) -> bool {
        &&& self.ends@.len() >= before.ends@.len()
        &&& forall|place: int| 0 <= place < before.ends@.len() ==> #[trigger] self.ends@[place] == before.ends@[place]
        &&& self.edges@.len() >= before.edges@.len()
        &&& forall|place: int| 0 <= place < before.edges@.len() ==> #[trigger] self.edges@[place] == before.edges@[place]
    }

    /// A way stays when more is stored and more of the graph is written.
    proof fn way_stays(&self, later: Graph, store: StateStore, store_later: StateStore, index: int, upto: int, upto_later: int, bytes: Seq<u8>)
        requires
            self.has_way(store, index, upto, bytes),
            later.grows_from(*self),
            store_later.keeps(store),
            upto <= upto_later,
            index <= self.ends@.len(),
        ensures
            later.has_way(store_later, index, upto_later, bytes),
    {
        let place = choose|place: int| {
            &&& self.start_of(index) <= place < upto
            &&& 0 <= place < self.edges@.len()
            &&& self.edges@[place].target < store.held()
            &&& #[trigger] store.state_at(self.edges@[place].target as int) == bytes
        };
        assert(later.edges@[place] == self.edges@[place]);
        assert(store_later.state_at(later.edges@[place].target as int) == store.state_at(self.edges@[place].target as int));
        if index > 0 {
            assert(later.ends@[index - 1] == self.ends@[index - 1]);
        }
        assert(later.start_of(index) == self.start_of(index));
        assert(later.has_way(store_later, index, upto_later, bytes)) by {
            assert(store_later.state_at(later.edges@[place].target as int) == bytes);
        }
    }

    /// This one more move it noted reaches these bytes.
    proof fn way_by_this_edge(&self, before: Graph, store: StateStore, index: int, target: u32, bytes: Seq<u8>)
        requires
            self.noted_edge(before, target),
            self.grows_from(before),
            before.well(),
            before.ends@.len() == index,
            0 <= index,
            target < store.held(),
            store.state_at(target as int) == bytes,
        ensures
            self.has_way(store, index, self.edges@.len() as int, bytes),
    {
        let place = before.edges@.len() as int;
        assert(self.edges@[place] == self.edges@.last());
        if index > 0 {
            assert(self.ends@[index - 1] == before.ends@[index - 1]);
            assert(before.ends@[index - 1] <= before.edges@.len());
        }
        assert(self.start_of(index) <= place);
        assert(store.state_at(self.edges@[place].target as int) == bytes);
    }

    /// One more state, and what it held of the states before it.
    proof fn one_more_state_held<S: ExploreStep>(
        &self,
        mid: Graph,
        before: Graph,
        step: S,
        instance: Instance<S::Value>,
        renamings: Seq<Renaming>,
        store_before: StateStore,
        store: StateStore,
        index: int,
        state: S::State,
    )
        requires
            before.holds_all_of(step, instance, renamings, store_before, index),
            mid.grows_from(before),
            mid.well(),
            mid.finished() == index,
            store.keeps(store_before),
            index <= store_before.held(),
            self.ended_state(mid),
            self.edges@ == mid.edges@,
            self.well(),
            0 <= index,
            step.decoded(store.state_at(index)) == Some(state),
            mid.holds_state(step, instance, renamings, store, index, mid.edges@.len() as int, state),
        ensures
            self.holds_all_of(step, instance, renamings, store, index + 1),
    {
        assert(self.grows_from(mid)) by {
            assert forall|place: int| 0 <= place < mid.edges@.len() implies #[trigger] self.edges@[place] == mid.edges@[place] by {}
        }
        assert(self.grows_from(before)) by {
            assert forall|place: int| 0 <= place < before.ends@.len() implies #[trigger] self.ends@[place] == before.ends@[place] by {
                assert(self.ends@[place] == mid.ends@[place]);
            }
            assert forall|place: int| 0 <= place < before.edges@.len() implies #[trigger] self.edges@[place] == before.edges@[place] by {
                assert(self.edges@[place] == mid.edges@[place]);
            }
        }
        assert(self.ends@.len() == index + 1);
        assert forall|at: int| 0 <= at < index + 1 implies match step.decoded(#[trigger] store.state_at(at)) {
            Some(one) => self.holds_state(step, instance, renamings, store, at, self.ends@[at] as int, one),
            None => true,
        } by {
            if at < index {
                assert(store.state_at(at) == store_before.state_at(at));
                if let Some(one) = step.decoded(store_before.state_at(at)) {
                    assert(before.holds_state(step, instance, renamings, store_before, at, before.ends@[at] as int, one));
                    before.state_stays(*self, step, instance, renamings, store_before, store, at, before.ends@[at] as int, one);
                    assert(self.ends@[at] == before.ends@[at]);
                }
            } else {
                assert(at == index);
                assert(self.ends@[at] as int == mid.edges@.len());
                mid.state_stays(*self, step, instance, renamings, store, store, at, mid.edges@.len() as int, state);
            }
        }
    }

    /// A move a real run takes from a stored state is here, and reaches the state it gives, stored.
    pub proof fn way_on<S: ExploreStep>(
        &self,
        step: S,
        instance: Instance<S::Value>,
        renamings: Seq<Renaming>,
        store: StateStore,
        upto: int,
        index: int,
        state: S::State,
        one_move: S::Move,
        next: S::State,
    ) -> (place: int)
        requires
            renamings_are_lawful(step, instance, renamings),
            self.holds_all_of(step, instance, renamings, store, upto),
            0 <= index < upto,
            step.decoded(store.state_at(index)) == Some(state),
            offers(step, instance, state, one_move),
            step.gives(state, one_move, next),
        ensures
            self.goes_from(index, place),
            self.way_target(place) < store.held(),
            store.state_at(self.way_target(place) as int) == canonical(step, renamings, next),
    {
        let upper = self.ends@[index] as int;
        assert(self.holds_state(step, instance, renamings, store, index, upper, state));
        if step.app_moves_at(instance, state).contains(one_move) {
            assert(self.holds_move(step, renamings, store, index, upper, state, one_move));
        } else {
            let row = choose|row: PendingRow<S::Move>| {
                &&& step.pending_at(instance, state).contains(row)
                &&& may_go(step.pending_at(instance, state), row)
                &&& #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            };
            let copy = choose|copy: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), copy)
                && self.holds_move(step, renamings, store, index, upper, state, copy);
            copy_is_the_move(step, instance, renamings, row.delivers, copy);
            copy_is_the_move(step, instance, renamings, row.delivers, one_move);
            assert(self.holds_move(step, renamings, store, index, upper, state, one_move));
        }
        assert(self.has_way(store, index, upper, canonical(step, renamings, next)));
        let bytes = canonical(step, renamings, next);
        let place = choose|place: int| {
            &&& self.start_of(index) <= place < upper
            &&& 0 <= place < self.edges@.len()
            &&& self.edges@[place].target < store.held()
            &&& #[trigger] store.state_at(self.edges@[place].target as int) == bytes
        };
        place
    }

    /// A graph that holds all of these is well, and has finished them.
    pub proof fn all_held_is_well<S: ExploreStep>(
        &self,
        step: S,
        instance: Instance<S::Value>,
        renamings: Seq<Renaming>,
        store: StateStore,
        upto: int,
    )
        requires
            self.holds_all_of(step, instance, renamings, store, upto),
        ensures
            self.well(),
            self.finished() == upto,
    {
    }

    /// Only a finished state has moves out of it.
    pub proof fn only_finished_states_go(&self, index: int, place: int)
        requires
            self.goes_from(index, place),
        ensures
            0 <= index < self.finished(),
    {
    }

    /// A graph that holds nothing yet holds all of none.
    proof fn holds_none<S: ExploreStep>(&self, step: S, instance: Instance<S::Value>, renamings: Seq<Renaming>, store: StateStore)
        requires
            self.well(),
            self.finished() == 0,
        ensures
            self.holds_all_of(step, instance, renamings, store, 0),
    {
    }

    proof fn move_stays<S: ExploreStep>(
        &self,
        later: Graph,
        step: S,
        renamings: Seq<Renaming>,
        store: StateStore,
        store_later: StateStore,
        index: int,
        upto: int,
        upto_later: int,
        state: S::State,
        one_move: S::Move,
    )
        requires
            self.holds_move(step, renamings, store, index, upto, state, one_move),
            later.grows_from(*self),
            store_later.keeps(store),
            upto <= upto_later,
            index <= self.ends@.len(),
        ensures
            later.holds_move(step, renamings, store_later, index, upto_later, state, one_move),
    {
        assert forall|next: S::State| #[trigger] step.gives(state, one_move, next)
            implies later.has_way(store_later, index, upto_later, canonical(step, renamings, next)) by {
            assert(self.has_way(store, index, upto, canonical(step, renamings, next)));
            self.way_stays(later, store, store_later, index, upto, upto_later, canonical(step, renamings, next));
        }
    }

    proof fn state_stays<S: ExploreStep>(
        &self,
        later: Graph,
        step: S,
        instance: Instance<S::Value>,
        renamings: Seq<Renaming>,
        store: StateStore,
        store_later: StateStore,
        index: int,
        upto: int,
        state: S::State,
    )
        requires
            self.holds_state(step, instance, renamings, store, index, upto, state),
            later.grows_from(*self),
            store_later.keeps(store),
            index <= self.ends@.len(),
        ensures
            later.holds_state(step, instance, renamings, store_later, index, upto, state),
    {
        assert forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
            implies later.holds_move(step, renamings, store_later, index, upto, state, one_move) by {
            assert(self.holds_move(step, renamings, store, index, upto, state, one_move));
            self.move_stays(later, step, renamings, store, store_later, index, upto, upto, state, one_move);
        }
        assert forall|row: PendingRow<S::Move>|
            #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
            implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
                && later.holds_move(step, renamings, store_later, index, upto, state, one_move) by {
            let one_move = choose|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
                && self.holds_move(step, renamings, store, index, upto, state, one_move);
            self.move_stays(later, step, renamings, store, store_later, index, upto, upto, state, one_move);
        }
    }

    /// What it held of each move of this state's offered list, it holds of every way on from the state.
    proof fn state_by_these_moves<S: ExploreStep>(
        &self,
        step: S,
        instance: Instance<S::Value>,
        renamings: Seq<Renaming>,
        store: StateStore,
        index: int,
        upto: int,
        state: S::State,
        moves: Seq<S::Move>,
    )
        requires
            offers_all(step, instance, state, moves),
            forall|at: int| 0 <= at < moves.len() ==> self.holds_move(step, renamings, store, index, upto, state, #[trigger] moves[at]),
        ensures
            self.holds_state(step, instance, renamings, store, index, upto, state),
    {
        assert forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
            implies self.holds_move(step, renamings, store, index, upto, state, one_move) by {
            let at = choose|at: int| 0 <= at < moves.len() && moves[at] == one_move;
            assert(self.holds_move(step, renamings, store, index, upto, state, moves[at]));
        }
        assert forall|row: PendingRow<S::Move>|
            #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
            implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
                && self.holds_move(step, renamings, store, index, upto, state, one_move) by {
            let at = choose|at: int| 0 <= at < moves.len()
                && #[trigger] call_ensures(S::Move::clone, (&row.delivers,), moves[at]);
            assert(self.holds_move(step, renamings, store, index, upto, state, moves[at]));
        }
    }
    @*/

    /// Where the moves out of this finished state are.
    pub(super) fn ways_from(&self, index: u32) -> (usize, usize) /*@ named ways @*/
    /*@
        requires
            self.well(),
            index < self.finished(),
        ensures
            ways.0 as int == self.start_of(index as int),
            forall|place: int| ways.0 <= place < ways.1 <==> #[trigger] self.goes_from(index as int, place),
            ways.1 <= self.ways_held(),
    @*/ {
        let place = place_of(index);
        let start = match place.checked_sub(1) {
            Some(before) => self.ends.get(before).copied().unwrap_or(0),
            None => 0,
        };
        (start, self.ends.get(place).copied().unwrap_or(start))
    }

    /// Where the move at this place goes.
    pub(super) fn target_at(&self, place: usize) -> u32 /*@ named target @*/
    /*@
        requires
            place < self.ways_held(),
        ensures
            target == self.way_target(place as int),
    @*/ {
        match self.edges.get(place) {
            Some(edge) => edge.target,
            None => 0,
        }
    }

    /// A graph with nothing in it.
    pub(super) fn empty() -> Self /*@ named graph @*/
    /*@ ensures graph.well(), graph.finished() == 0, @*/ {
        Self {
            edges: Vec::new(),
            ends: Vec::new(),
        }
    }

    /// Notes one more move out of the state it is on.
    fn note_edge(&mut self, target: u32, ordinal: u32)
    /*@
        ensures
            final(self).grows_from(*old(self)),
            old(self).well() ==> final(self).well(),
            final(self).noted_edge(*old(self), target),
    @*/
    {
        self.edges.push(Edge { target, ordinal });
        /*@
        proof {
            assert forall|place: int| 0 <= place < old(self).edges@.len() implies #[trigger] self.edges@[place] == old(self).edges@[place] by {}
        }
        @*/
    }

    /// Ends the moves out of the state it is on.
    fn end_state(&mut self)
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            final(self).edges@ == old(self).edges@,
            final(self).ended_state(*old(self)),
    @*/
    {
        self.ends.push(self.edges.len());
    }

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
    pub(super) bound_names: BoundNames,
    pub(super) action_names: Vec<Option<Name>>,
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

impl<V: Debug> Setting<V> {
    /// What a search of this instance goes by, which only a person's reading says is so: what is printed of its
    /// bounds, and the names of its actions.
    pub(super) fn of<S: ExploreStep<Value = V>>(step: &S, instance: &Instance<V>, shortcut: Shortcut) -> Self {
        let facts = step.facts();
        let all = match shortcut {
            Shortcut::Renaming => renamings(instance),
            Shortcut::None => Renamings {
                all: alloc::vec![Renaming::identity(instance.slot_count())],
                not_renamed: instance.records.iter().map(|records| records.record_type).collect(),
            },
        };
        let printed = instance
            .inputs
            .iter()
            .map(|values| {
                let mut printed = String::new();
                // Writing to a String can't fail, and a value that printed in part is still a bound.
                write!(printed, "{:?}", values.values).ok();
                printed
            })
            .collect();
        let bound_names = names_of_bounds(&facts, instance, all.not_renamed.as_slice(), printed);
        // What a report names a move by is the app's name for it, which a step whose facts list a move by more than its
        // name says (DST findings 197). A step that says none lists each move by its name.
        let action_names = facts
            .actions
            .iter()
            .enumerate()
            .map(|(action, listed)| step.action_name(action).or_else(|| Name::parse(listed).ok()))
            .collect();
        Self {
            facts,
            renamings: all,
            bound_names,
            action_names,
        }
    }
}

/*@ verus! { @*/

/*@
/// What the report calls this type: the app's name for it.
pub open spec fn type_called<V>(facts: AppFacts<V>, record_type: usize) -> Seq<char> {
    if record_type < facts.record_types@.len() {
        facts.record_types@[record_type as int]@
    } else {
        Seq::empty()
    }
}

/// What the report calls this input: the app's name for it.
pub open spec fn input_called<V>(facts: AppFacts<V>, input: usize) -> Seq<char> {
    if input < facts.inputs@.len() {
        facts.inputs@[input as int].name@
    } else {
        Seq::empty()
    }
}

/// What a report prints of its bounds says what its search ran over: each type's name and how many records of it, each
/// input's name and what printed of the values tried, and which types it renamed and which it left.
pub(super) open spec fn names_say<V>(facts: AppFacts<V>, instance: Instance<V>, left: Seq<usize>, printed: Seq<String>, names: BoundNames) -> bool {
    let records = instance.records@;
    let inputs = instance.inputs@;
    &&& names.records@.len() == records.len()
    &&& forall|at: int| 0 <= at < records.len() ==> {
        &&& (#[trigger] names.records@[at]).0@ == type_called(facts, records[at].record_type)
        &&& names.records@[at].1 == records[at].count
    }
    &&& names.inputs@.len() == inputs.len()
    &&& forall|at: int| 0 <= at < inputs.len() && inputs.len() == printed.len() ==> {
        &&& (#[trigger] names.inputs@[at]).0@ == input_called(facts, inputs[at].input)
        &&& names.inputs@[at].1 == printed[at]
    }
    &&& forall|at: int| 0 <= at < records.len() ==> if left.contains(#[trigger] records[at].record_type) {
        says_it(names.not_renamed@, type_called(facts, records[at].record_type))
    } else {
        says_it(names.renamed@, type_called(facts, records[at].record_type))
    }
    &&& forall|place: int| 0 <= place < names.renamed@.len() ==> #[trigger] a_type_is_called(facts, records, records.len() as int, left, false, names.renamed@[place]@)
    &&& forall|place: int| 0 <= place < names.not_renamed@.len() ==> #[trigger] a_type_is_called(facts, records, records.len() as int, left, true, names.not_renamed@[place]@)
}

/// One of the first `count` of these, left or not as this says, is called this.
pub open spec fn a_type_is_called<V>(facts: AppFacts<V>, records: Seq<RecordSlots>, count: int, left: Seq<usize>, is_left: bool, name: Seq<char>) -> bool {
    exists|at: int| {
        &&& 0 <= at < count
        &&& left.contains((#[trigger] records[at]).record_type) == is_left
        &&& type_called(facts, records[at].record_type) == name
    }
}

/// A report prints what its search was set to run over.
pub(super) open spec fn report_names_its_bounds<M>(names: BoundNames, report: Report<M>) -> bool {
    &&& report.bounds.records == names.records
    &&& report.bounds.inputs == names.inputs
    &&& report.bounds.renamed == names.renamed
    &&& report.bounds.not_renamed == names.not_renamed
}

/// One of these says this.
pub open spec fn says_it(names: Seq<String>, name: Seq<char>) -> bool {
    exists|at: int| 0 <= at < names.len() && #[trigger] names[at]@ == name
}
@*/

fn type_name<V>(facts: &AppFacts<V>, record_type: usize) -> String /*@ named name @*/
/*@ ensures name@ == type_called(*facts, record_type), @*/
{
    match facts.record_types.get(record_type) {
        Some(name) => name.clone(),
        None => String::new(),
    }
}

fn input_name<V>(facts: &AppFacts<V>, input: usize) -> String /*@ named name @*/
/*@ ensures name@ == input_called(*facts, input), @*/
{
    match facts.inputs.get(input) {
        Some(asked) => asked.name.clone(),
        None => String::new(),
    }
}

fn is_left(left: &[usize], record_type: usize) -> bool /*@ named found @*/
/*@ ensures found == left@.contains(record_type), @*/
{
    let mut at: usize = 0;
    while at < left.len()
    /*@
        invariant
            at <= left@.len(),
            forall|before: int| 0 <= before < at ==> left@[before] != record_type,
        decreases left@.len() - at,
    @*/
    {
        if let Some(held) = left.get(at) {
            /*@ proof { assert(left@[at as int] == *held); } @*/
            if *held == record_type {
                return true;
            }
        }
        at = at.saturating_add(1);
    }
    false
}

/// What a search's report calls its bounds, from what it runs over: `printed` holds each input's values as printed.
fn names_of_bounds<V>(facts: &AppFacts<V>, instance: &Instance<V>, left: &[usize], printed: Vec<String>) -> BoundNames /*@ named names @*/
/*@ ensures names_say(*facts, *instance, left@, printed@, names), @*/
{
    let mut records: Vec<(String, usize)> = Vec::new();
    let mut renamed: Vec<String> = Vec::new();
    let mut not_renamed: Vec<String> = Vec::new();
    for held in /*@ it: @*/ instance.records.iter()
    /*@
        invariant
            records@.len() == it.index@,
            forall|at: int| 0 <= at < it.index@ ==> {
                &&& (#[trigger] records@[at]).0@ == type_called(*facts, instance.records@[at].record_type)
                &&& records@[at].1 == instance.records@[at].count
            },
            forall|at: int| 0 <= at < it.index@ ==> if left@.contains(#[trigger] instance.records@[at].record_type) {
                says_it(not_renamed@, type_called(*facts, instance.records@[at].record_type))
            } else {
                says_it(renamed@, type_called(*facts, instance.records@[at].record_type))
            },
            forall|place: int| 0 <= place < renamed@.len() ==> #[trigger] a_type_is_called(*facts, instance.records@, it.index@ as int, left@, false, renamed@[place]@),
            forall|place: int| 0 <= place < not_renamed@.len() ==> #[trigger] a_type_is_called(*facts, instance.records@, it.index@ as int, left@, true, not_renamed@[place]@),
    @*/
    {
        /*@
        let ghost at_type = it.index@ as int;
        let ghost was_records = records@;
        let ghost was_renamed = renamed@;
        let ghost was_left = not_renamed@;
        proof { assert(instance.records@[at_type] == *held); }
        @*/
        records.push((type_name(facts, held.record_type), held.count));
        let name = type_name(facts, held.record_type);
        /*@ let ghost said = name@; @*/
        if is_left(left, held.record_type) {
            not_renamed.push(name);
        } else {
            renamed.push(name);
        }
        /*@
        proof {
            assert forall|at: int| 0 <= at < at_type + 1 implies {
                &&& (#[trigger] records@[at]).0@ == type_called(*facts, instance.records@[at].record_type)
                &&& records@[at].1 == instance.records@[at].count
            } by {
                if at < at_type {
                    assert(records@[at] == was_records[at]);
                }
            }
            assert forall|at: int| 0 <= at < at_type + 1 implies if left@.contains(#[trigger] instance.records@[at].record_type) {
                says_it(not_renamed@, type_called(*facts, instance.records@[at].record_type))
            } else {
                says_it(renamed@, type_called(*facts, instance.records@[at].record_type))
            } by {
                let wanted = type_called(*facts, instance.records@[at].record_type);
                if at == at_type {
                    if left@.contains(held.record_type) {
                        assert(not_renamed@[was_left.len() as int]@ == wanted);
                    } else {
                        assert(renamed@[was_renamed.len() as int]@ == wanted);
                    }
                } else if left@.contains(instance.records@[at].record_type) {
                    let place = choose|place: int| 0 <= place < was_left.len() && #[trigger] was_left[place]@ == wanted;
                    assert(not_renamed@[place] == was_left[place]);
                } else {
                    let place = choose|place: int| 0 <= place < was_renamed.len() && #[trigger] was_renamed[place]@ == wanted;
                    assert(renamed@[place] == was_renamed[place]);
                }
            }
            assert(instance.records@[at_type] == *held);
            assert forall|place: int| 0 <= place < renamed@.len() implies #[trigger] a_type_is_called(*facts, instance.records@, at_type + 1, left@, false, renamed@[place]@) by {
                if place < was_renamed.len() {
                    assert(renamed@[place] == was_renamed[place]);
                    assert(a_type_is_called(*facts, instance.records@, at_type, left@, false, was_renamed[place]@));
                    let at = choose|at: int| {
                        &&& 0 <= at < at_type
                        &&& left@.contains((#[trigger] instance.records@[at]).record_type) == false
                        &&& type_called(*facts, instance.records@[at].record_type) == was_renamed[place]@
                    };
                    assert(left@.contains(instance.records@[at].record_type) == false);
                } else {
                    assert(left@.contains(instance.records@[at_type].record_type) == false);
                    assert(type_called(*facts, instance.records@[at_type].record_type) == renamed@[place]@);
                }
            }
            assert forall|place: int| 0 <= place < not_renamed@.len() implies #[trigger] a_type_is_called(*facts, instance.records@, at_type + 1, left@, true, not_renamed@[place]@) by {
                if place < was_left.len() {
                    assert(not_renamed@[place] == was_left[place]);
                    assert(a_type_is_called(*facts, instance.records@, at_type, left@, true, was_left[place]@));
                    let at = choose|at: int| {
                        &&& 0 <= at < at_type
                        &&& left@.contains((#[trigger] instance.records@[at]).record_type) == true
                        &&& type_called(*facts, instance.records@[at].record_type) == was_left[place]@
                    };
                    assert(left@.contains(instance.records@[at].record_type) == true);
                } else {
                    assert(left@.contains(instance.records@[at_type].record_type) == true);
                    assert(type_called(*facts, instance.records@[at_type].record_type) == not_renamed@[place]@);
                }
            }
        }
        @*/
    }
    let mut inputs: Vec<(String, String)> = Vec::new();
    let mut at: usize = 0;
    while at < instance.inputs.len()
    /*@
        invariant
            at <= instance.inputs@.len(),
            inputs@.len() == at,
            forall|one: int| 0 <= one < at && instance.inputs@.len() == printed@.len() ==> {
                &&& (#[trigger] inputs@[one]).0@ == input_called(*facts, instance.inputs@[one].input)
                &&& inputs@[one].1 == printed@[one]
            },
        decreases instance.inputs@.len() - at,
    @*/
    {
        /*@ let ghost held = inputs@; @*/
        let Some(values) = instance.inputs.as_slice().get(at) else {
            return BoundNames {
                records,
                inputs,
                renamed,
                not_renamed,
            };
        };
        let text = match printed.get(at) {
            Some(text) => text.clone(),
            None => String::new(),
        };
        inputs.push((input_name(facts, values.input), text));
        /*@
        proof {
            assert forall|one: int| 0 <= one < at + 1 && instance.inputs@.len() == printed@.len() implies {
                &&& (#[trigger] inputs@[one]).0@ == input_called(*facts, instance.inputs@[one].input)
                &&& inputs@[one].1 == printed@[one]
            } by {
                if one < at {
                    assert(inputs@[one] == held[one]);
                }
            }
        }
        @*/
        at = at.saturating_add(1);
    }
    BoundNames {
        records,
        inputs,
        renamed,
        not_renamed,
    }
}

/*@ } @*/

/// S-VERIFY-04's search for one rule, or with no rule for the whole state set. Every path it reports has
/// been replayed through the step.
pub fn search<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    rule: Option<usize>,
    shortcut: Shortcut,
    limits: &SearchLimits,
) -> Searched<S::Move> {
    search_with(step, instance, rule, Setting::of(step, instance, shortcut), limits)
}

/// The search for sends no rule's search holds: the whole state set, read only for their claims
/// (S-WORK-12). Every run it reports has been replayed through the step.
pub fn search_sends<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    limits: &SearchLimits,
) -> Searched<S::Move> {
    sends_with(step, instance, Setting::of(step, instance, Shortcut::Renaming), limits)
}

/*@ data { @*/

/// What the last run worked back went through, from a start state: each stored state, read, with what renames to it from
/// the real state there, the real moves between them, and the real state each of those moves gave, replayed through the
/// step. Neighbouring refused sends share most of their way, so the next reads what it shares from here and replays only
/// the rest. That a run built on these moves is real rests on a copy of a move being the move, which is part of
/// `renamings_are_lawful`, by Sesh's "3 yes" (decision 116).
struct RunSoFar<S: ExploreStep> {
    start_place: usize,
    chain: Vec<u32>,
    read: Vec<S::State>,
    to_canonical: Vec<Renaming>,
    moves: Vec<S::Move>,
    /// What each of `moves` gave, from the start state at `start_place`.
    replayed: Vec<S::State>,
    /// What a run holds of that start state.
    start_bytes: Option<Vec<u8>>,
}

/*@ } @*/

/*@ verus! { @*/

impl<S: ExploreStep> RunSoFar<S> {
    fn none() -> Self /*@ named made @*/
    /*@ ensures made.moves@.len() == 0, made.replayed@.len() == 0, @*/ {
        RunSoFar {
            start_place: 0,
            chain: Vec::new(),
            read: Vec::new(),
            to_canonical: Vec::new(),
            moves: Vec::new(),
            replayed: Vec::new(),
            start_bytes: None,
        }
    }
}

impl<S: ExploreStep> RunSoFar<S> {
    /// Forgets all of it, as after a run that went wrong, so the next starts from nothing.
    fn forget(&mut self)
    /*@ ensures final(self).moves@.len() == 0, final(self).replayed@.len() == 0, @*/
    {
        self.chain.clear();
        self.read.clear();
        self.to_canonical.clear();
        self.moves.clear();
        self.replayed.clear();
        self.start_bytes = None;
    }
}

/*@
impl<S: ExploreStep> RunSoFar<S> {
    /// Its moves are a real run from its start state, through the states it holds for them.
    spec fn replays(&self, step: S, instance: Instance<S::Value>) -> bool {
        is_real_run(step, instance, step.starts_at(instance)[self.start_place as int], self.moves@, self.replayed@)
    }
}

/// What a real run's first moves give is a real run.
proof fn first_of_a_real_run<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    start: S::State,
    moves: Seq<S::Move>,
    states: Seq<S::State>,
    count: int,
)
    requires
        is_real_run(step, instance, start, moves, states),
        0 <= count <= moves.len(),
    ensures
        is_real_run(step, instance, start, moves.subrange(0, count), states.subrange(0, count)),
{
    let (first_moves, first_states) = (moves.subrange(0, count), states.subrange(0, count));
    assert forall|at: int| 0 <= at < first_moves.len() implies {
        let before = if at == 0 { start } else { first_states[at - 1] };
        &&& step.gives(before, first_moves[at], #[trigger] first_states[at])
        &&& is_among(step, instance, before, first_moves[at])
    } by {
        assert(first_moves[at] == moves[at]);
        assert(first_states[at] == states[at]);
        if at > 0 {
            assert(first_states[at - 1] == states[at - 1]);
        }
    }
}
@*/

/*@ } @*/

/*@ verus! { @*/

/*@
/// What the end of a search's levels says of them.
pub(super) open spec fn ends_as_it_says<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    end: LevelsEnd,
    store: StateStore,
    level_start: u32,
    depth: u64,
    level_end: u32,
) -> bool {
    match end {
        LevelsEnd::Exhausted => {
            &&& levels_hold(step, instance, renamings, store, level_start, level_end)
            &&& level_start == level_end
            &&& level_end == store.held()
            &&& renamings_are_lawful(step, instance, renamings) ==> covers_all(step, instance, renamings, store)
            &&& renamings_are_lawful(step, instance, renamings) ==> claims_only_runs(step, instance, renamings, store, depth as int, level_end as int)
        },
        LevelsEnd::Broken(_) | LevelsEnd::HitDepthBound | LevelsEnd::RanOutOfBudget(_) => {
            &&& levels_hold(step, instance, renamings, store, level_start, level_end)
            &&& renamings_are_lawful(step, instance, renamings) ==> covers_to_depth(step, instance, renamings, store, depth, level_end)
            &&& renamings_are_lawful(step, instance, renamings) ==> claims_only_runs(step, instance, renamings, store, depth as int, level_end as int)
        },
        _ => true,
    }
}

/// These moves are a real run from a start state.
pub open spec fn is_a_run_from_a_start<S: ExploreStep>(step: S, instance: Instance<S::Value>, moves: Seq<S::Move>) -> bool {
    exists|start: S::State, states: Seq<S::State>| {
        &&& step.starts_at(instance).contains(start)
        &&& #[trigger] is_real_run(step, instance, start, moves, states)
    }
}

/// Two real runs, the second from where the first ends, are one.
proof fn runs_join<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    start: S::State,
    moves: Seq<S::Move>,
    states: Seq<S::State>,
    more: Seq<S::Move>,
    later: Seq<S::State>,
)
    requires
        is_real_run(step, instance, start, moves, states),
        is_real_run(step, instance, if states.len() == 0 { start } else { states.last() }, more, later),
    ensures
        is_real_run(step, instance, start, moves + more, states + later),
{
    let (all_moves, all_states) = (moves + more, states + later);
    let joined = if states.len() == 0 { start } else { states.last() };
    assert forall|at: int| 0 <= at < all_moves.len() implies {
        let before = if at == 0 { start } else { all_states[at - 1] };
        &&& step.gives(before, all_moves[at], #[trigger] all_states[at])
        &&& is_among(step, instance, before, all_moves[at])
    } by {
        if at < moves.len() {
            assert(all_moves[at] == moves[at]);
            assert(all_states[at] == states[at]);
            if at > 0 {
                assert(all_states[at - 1] == states[at - 1]);
            }
        } else {
            let on = at - moves.len();
            assert(all_moves[at] == more[on]);
            assert(all_states[at] == later[on]);
            if on > 0 {
                assert(all_states[at - 1] == later[on - 1]);
            } else if at > 0 {
                assert(all_states[at - 1] == states.last());
            }
        }
    }
}

/// These moves are a bug from some start state.
pub open spec fn breaks_it_from_some_start<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    moves: Seq<S::Move>,
) -> bool {
    exists|start: S::State| is_a_bug(step, instance, rule, start, moves)
}

/// What a report's ending says of the states behind it is so. A search that stopped early says how far it had got,
/// and a run it calls a bug is one.
pub open spec fn ending_is_so<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    rule: Option<usize>,
    ending: Ending<S::Move>,
    store: StateStore,
    depth: u64,
    states: u32,
) -> bool {
    match ending {
        Ending::Exhausted => {
            &&& states == store.held()
            &&& renamings_are_lawful(step, instance, renamings) ==> covers_all(step, instance, renamings, store)
            &&& renamings_are_lawful(step, instance, renamings) ==> claims_only_runs(step, instance, renamings, store, depth as int, states as int)
        },
        Ending::HitDepthBound | Ending::RanOutOfBudget(_) => {
            &&& renamings_are_lawful(step, instance, renamings) ==> covers_to_depth(step, instance, renamings, store, depth, states)
            &&& renamings_are_lawful(step, instance, renamings) ==> claims_only_runs(step, instance, renamings, store, depth as int, states as int)
        },
        Ending::Broken(run) => match rule {
            Some(rule) => breaks_it_from_some_start(step, instance, rule, run.moves@),
            None => false,
        },
        Ending::SendRefused(run) => renamings_are_lawful(step, instance, renamings) ==> is_a_run_from_a_start(step, instance, run.moves@),
        _ => true,
    }
}

/// This is the name of an action that was never said to be enabled.
pub open spec fn names_one_unsaid(said: Seq<bool>, actions: Seq<String>, name: String) -> bool {
    exists|action: int| {
        &&& 0 <= action < said.len()
        &&& !said[action]
        &&& #[trigger] actions[action] == name
    }
}

/// The actions a report says are never enabled are exactly those a search that said all it saw of the states it
/// claims never said were.
pub open spec fn never_enabled_is_so<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    actions: Seq<String>,
    never: Seq<String>,
    store: StateStore,
    states: u32,
) -> bool {
    exists|said: Seq<bool>| {
        &&& #[trigger] enabled_says_all_of(step, instance, said, store, states as int)
        &&& forall|place: int| 0 <= place < never.len() ==> names_one_unsaid(said, actions, #[trigger] never[place])
        &&& forall|action: int| 0 <= action < said.len() && action < actions.len() && !#[trigger] said[action]
            ==> never.contains(actions[action])
    }
}

/// This is the name of a branch these marks don't say any move went down.
pub open spec fn names_one_unmarked(marks: Taken, branches: Seq<String>, name: String) -> bool {
    exists|branch: int| {
        &&& 0 <= branch < branches.len()
        &&& !marks.went_down(branch)
        &&& #[trigger] branches[branch] == name
    }
}

/// The branches a report says no move went down are exactly those no move of a search it claims was marked as going
/// down. Marks with no room say of no branch, which reads as never taken and errs the safe way.
pub open spec fn never_taken_is_so<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    branches: Seq<String>,
    never: Seq<String>,
    store: StateStore,
    states: u32,
) -> bool {
    exists|marks: Taken| {
        &&& #[trigger] marks_say_all_of(step, instance, marks, store, states as int)
        &&& forall|place: int| 0 <= place < never.len() ==> names_one_unmarked(marks, branches, #[trigger] never[place])
        &&& forall|branch: int| 0 <= branch < branches.len() && !#[trigger] marks.went_down(branch)
            ==> never.contains(branches[branch])
    }
}

/// A search's report says what its levels hold (C-12's "its coverage claim is exactly true"): how far it got, how it
/// ended, what it never saw enabled or going down a branch among the states it went on from, and no others, and the
/// bounds it held to.
pub open spec fn report_is_so<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    actions: Seq<String>,
    branches: Seq<String>,
    limits: SearchLimits,
    rule: Option<usize>,
    searched: Searched<S::Move>,
) -> bool {
    let report = searched.report;
    let store = searched.store;
    let states = report.states as u32;
    let expanded = report.expanded as u32;
    &&& report.states <= u32::MAX
    &&& report.states <= store.held()
    &&& report.expanded <= report.states
    &&& ending_is_so(step, instance, renamings, rule, report.ending, store, report.depth_reached, states)
    &&& never_enabled_is_so(step, instance, actions, report.never_enabled@, store, expanded)
    &&& never_taken_is_so(step, instance, branches, report.never_taken@, store, expanded)
    &&& renamings_are_lawful(step, instance, renamings) ==> forall|at: int| 0 <= at < report.refused_sends@.len()
        ==> is_a_run_from_a_start(step, instance, #[trigger] report.refused_sends@[at].run.moves@)
    &&& report.bounds.max_depth == limits.max_depth
    &&& report.bounds.max_states == limits.max_states
    &&& report.bounds.bytes_per_state == limits.bytes_per_state
}
@*/

/// These, last first.
fn reversed(these: &[u32]) -> Vec<u32> {
    let mut made = Vec::new();
    let mut left = these.len();
    while left > 0
    /*@
        invariant
            left <= these@.len(),
        decreases left,
    @*/
    {
        left = left.wrapping_sub(1);
        if let Some(one) = these.get(left) {
            made.push(*one);
        }
    }
    made
}

impl<'a, S: ExploreStep> Walk<'a, S> {
    pub(super) fn new(
        step: &'a S,
        instance: &'a Instance<S::Value>,
        setting: Setting<S::Value>,
        limits: &SearchLimits,
        graph: Option<Graph>,
        reads_claims: bool,
    ) -> Self /*@ named walk @*/
    /*@
        ensures
            walk.step == step,
            walk.instance == instance,
            walk.renamings == setting.renamings,
            walk.facts == setting.facts,
            walk.limits == *limits,
            walk.bound_names == setting.bound_names,
            walk.graph == graph,
            walk.store.well(),
            walk.store.held() == 0,
            walk.level_start == 0,
            walk.level_end == 0,
            walk.depth == 0,
    @*/ {
        let taken = Taken::none_of(setting.facts.branches.len());
        Self {
            step,
            instance,
            renamings: setting.renamings,
            limits: *limits,
            bound_names: setting.bound_names,
            action_names: setting.action_names,
            store: StateStore::empty(),
            graph,
            enabled: Vec::new(),
            claim_refused: Vec::new(),
            taken,
            facts: setting.facts,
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

    /// The report on the levels it finished. It has gone on from all but the last of them, so what it says it never
    /// reached holds for those states, which the report counts and each of those lines names. Reading the last level's
    /// moves as well would be work its budget never counted.
    pub(super) fn into_searched(self, rule: Option<usize>, ending: Ending<S::Move>) -> Searched<S::Move> /*@ named searched @*/
    /*@
        requires
            self.store.well(),
            enabled_says_all_of(*self.step, *self.instance, self.enabled@, self.store, self.level_start as int),
            marks_say_all_of(*self.step, *self.instance, self.taken, self.store, self.level_start as int),
            self.level_start <= self.level_end <= self.store.held(),
            ending_is_so(*self.step, *self.instance, self.renamings.all@, rule, ending, self.store, self.depth, self.level_end),
        ensures
            report_is_so(*self.step, *self.instance, self.renamings.all@, self.facts.actions@, self.facts.branches@, self.limits, rule, searched),
            searched.report.ending == ending || searched.report.ending is SendRefused || searched.report.ending is CheckerDefect,
            report_names_its_bounds(self.bound_names, searched.report),
    @*/ {
        /*@ let ghost given = ending; @*/
        let mut ending = ending;
        let mut refused_sends: Vec<RefusedSend<S::Move>> = Vec::new();
        let mut claim_false: Option<BrokenRun<S::Move>> = None;
        let mut so_far = RunSoFar::none();
        /*@ proof { assert(so_far.replays(*self.step, *self.instance)); } @*/
        for refused in /*@ it: @*/ self.refused_sends.iter()
        /*@
            invariant
                ending_is_so(*self.step, *self.instance, self.renamings.all@, rule, ending, self.store, self.depth, self.level_end),
                ending == given || ending is CheckerDefect,
                so_far.replays(*self.step, *self.instance),
                renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) ==> forall|at: int| 0 <= at < refused_sends@.len()
                    ==> is_a_run_from_a_start(*self.step, *self.instance, #[trigger] refused_sends@[at].run.moves@),
                claim_false matches Some(run) ==> (
                    renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                        ==> is_a_run_from_a_start(*self.step, *self.instance, run.moves@)
                ),
        @*/
        {
            /*@ let ghost kept = refused_sends@; @*/
            match self.refused_run(refused.0, refused.1, &mut so_far) {
                Ok(run) => {
                    if refused.2.is_none() && claim_false.is_none() {
                        let copied_moves = run.moves.clone();
                        /*@
                        proof {
                            if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                                assert forall|one: int| 0 <= one < run.moves@.len() implies #[trigger] copied_moves@[one] == run.moves@[one] by {
                                    assert(vstd::pervasive::cloned(run.moves@[one], copied_moves@[one]));
                                    if copied_moves@[one] != run.moves@[one] {
                                        assert(vstd::pervasive::strictly_cloned(run.moves@[one], copied_moves@[one]));
                                        copy_is_the_move(*self.step, *self.instance, self.renamings.all@, run.moves@[one], copied_moves@[one]);
                                    }
                                }
                                assert(copied_moves@ =~= run.moves@);
                            }
                        }
                        @*/
                        claim_false = Some(BrokenRun {
                            start: run.start.clone(),
                            moves: copied_moves,
                        });
                    }
                    refused_sends.push(RefusedSend {
                        journal_only: refused.2.clone(),
                        run,
                    });
                    /*@
                    proof {
                        if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                            assert forall|at: int| 0 <= at < refused_sends@.len()
                                implies is_a_run_from_a_start(*self.step, *self.instance, #[trigger] refused_sends@[at].run.moves@) by {
                                if at < kept.len() {
                                    assert(refused_sends@[at] == kept[at]);
                                }
                            }
                        }
                    }
                    @*/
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
        let mut never_taken = Vec::new();
        for branch in 0..self.facts.branches.len()
        /*@
            invariant
                forall|place: int| 0 <= place < never_taken@.len()
                    ==> names_one_unmarked(self.taken, self.facts.branches@, #[trigger] never_taken@[place]),
                forall|one: int| 0 <= one < branch && one < self.facts.branches@.len() && !#[trigger] self.taken.went_down(one)
                    ==> never_taken@.contains(self.facts.branches@[one]),
        @*/
        {
            /*@ let ghost before = never_taken@; @*/
            if let (false, Some(name)) = (self.taken.was_taken(branch), self.facts.branches.get(branch)) {
                never_taken.push(name.clone());
                /*@
                proof {
                    let branches = self.facts.branches@;
                    assert(never_taken@.last() == branches[branch as int]);
                    assert(names_one_unmarked(self.taken, branches, branches[branch as int]));
                    assert forall|place: int| 0 <= place < never_taken@.len()
                        implies names_one_unmarked(self.taken, branches, #[trigger] never_taken@[place]) by {
                        if place < before.len() {
                            assert(never_taken@[place] == before[place]);
                        }
                    }
                    assert forall|one: int| 0 <= one < branch + 1 && one < branches.len() && !#[trigger] self.taken.went_down(one)
                        implies never_taken@.contains(branches[one]) by {
                        if one < branch {
                            let place = choose|place: int| 0 <= place < before.len() && before[place] == branches[one];
                            assert(never_taken@[place] == before[place]);
                        } else {
                            assert(never_taken@[before.len() as int] == branches[one]);
                        }
                    }
                }
                @*/
            }
        }
        let named = match rule {
            Some(rule) => self.name_of_rule(rule),
            None => None,
        };
        let stored_bytes = self.stored_bytes();
        let never_enabled = self.never_enabled();
        /*@
        proof {
            assert(enabled_says_all_of(*self.step, *self.instance, self.enabled@, self.store, self.level_start as int));
        }
        @*/
        let report = Report {
            rule: named,
            depth_reached: self.depth,
            states: u64::from(self.level_end),
            expanded: u64::from(self.level_start),
            generated: self.generated,
            tried: self.tried,
            stored_bytes,
            bounds: Bounds {
                records: self.bound_names.records,
                inputs: self.bound_names.inputs,
                renamed: self.bound_names.renamed,
                not_renamed: self.bound_names.not_renamed,
                max_depth: self.limits.max_depth,
                max_states: self.limits.max_states,
                bytes_per_state: self.limits.bytes_per_state,
            },
            never_enabled,
            never_taken,
            refused_sends,
            ending,
        };
        Searched {
            report,
            store: self.store,
        }
    }

    fn name_of_rule(&self, rule: usize) -> Option<String> {
        let facts = self.facts.rules.get(rule)?;
        Some(facts.name.clone())
    }

    /// The stored states from a start state to this one, in the order a run goes through them. Each came from the
    /// state before it, and no search stores more than it can go through.
    fn chain_to(&self, index: u32) -> Result<Vec<u32>, Defect> {
        let mut back = Vec::new();
        let mut at = index;
        for _ in 0..self.store.len() {
            back.push(at);
            let (parent, _) = match self.store.came_from(at) {
                Some(came) => came,
                None => return Err(Defect::StateNotStored),
            };
            if parent == at {
                return Ok(reversed(back.as_slice()));
            }
            at = parent;
        }
        Err(Defect::StateNotStored)
    }

    /// The real run to a stored state. The search stepped through canonical states, each renamed from
    /// what the step gave. So this works back to the moves that run without any renaming, from a start
    /// state as `start` gives it, and past the stored state to the move offered there as `then`, if any. What it shares
    /// with the last run `so_far` went through, it reads from there, and each move it adds it replays through the step
    /// from the real start, so `so_far` stays a real run. The run it gives is a copy of that one, and the move `then`.
    fn real_run(
        &self,
        index: u32,
        then: Option<u32>,
        so_far: &mut RunSoFar<S>,
        replay: bool,
    ) -> Result<(usize, Vec<S::Move>), Defect> /*@ named made @*/
    /*@
        requires
            replay ==> old(so_far).replays(*self.step, *self.instance),
        ensures
            replay ==> final(so_far).replays(*self.step, *self.instance),
            made matches Ok((start, moves)) ==> {
                &&& start == final(so_far).start_place
                &&& moves@.len() == final(so_far).moves@.len() + if then is Some { 1int } else { 0int }
                &&& forall|at: int| 0 <= at < final(so_far).moves@.len()
                    ==> vstd::pervasive::cloned(final(so_far).moves@[at], #[trigger] moves@[at])
            },
    @*/ {
        let made = self.real_run_from(index, then, so_far, replay);
        // What it went through no longer lines up with its moves once a run went wrong part way.
        if made.is_err() {
            so_far.forget();
        }
        made
    }

    /// `real_run`, but for what it leaves of `so_far` when it goes wrong. With no `replay`, it replays nothing, and what
    /// it gives goes to a replay of its own, as a run that breaks a rule does.
    fn real_run_from(
        &self,
        index: u32,
        then: Option<u32>,
        so_far: &mut RunSoFar<S>,
        replay: bool,
    ) -> Result<(usize, Vec<S::Move>), Defect> /*@ named made @*/
    /*@
        requires
            replay ==> old(so_far).replays(*self.step, *self.instance),
        ensures
            replay && made is Ok ==> final(so_far).replays(*self.step, *self.instance),
            made matches Ok((start, moves)) ==> {
                &&& start == final(so_far).start_place
                &&& moves@.len() == final(so_far).moves@.len() + if then is Some { 1int } else { 0int }
                &&& forall|at: int| 0 <= at < final(so_far).moves@.len()
                    ==> vstd::pervasive::cloned(final(so_far).moves@[at], #[trigger] moves@[at])
            },
    @*/ {
        let chain = self.chain_to(index)?;
        let mut shared = 0_usize;
        while shared < chain.len()
        /*@
            invariant
                replay ==> so_far.replays(*self.step, *self.instance),
            decreases chain@.len() - shared,
        @*/
        {
            let (Some(here), Some(there)) = (chain.get(shared), so_far.chain.get(shared)) else {
                break;
            };
            if *here != *there {
                break;
            }
            shared = shared.wrapping_add(1);
        }
        so_far.chain.truncate(shared);
        so_far.read.truncate(shared);
        so_far.to_canonical.truncate(shared);
        let keep = shared.saturating_sub(1);
        /*@ let ghost (moves_before, states_before) = (so_far.moves@, so_far.replayed@); @*/
        so_far.moves.truncate(keep);
        so_far.replayed.truncate(keep);
        /*@
        proof {
            if replay && keep <= moves_before.len() {
                first_of_a_real_run(
                    *self.step,
                    *self.instance,
                    self.step.starts_at(*self.instance)[so_far.start_place as int],
                    moves_before,
                    states_before,
                    keep as int,
                );
            }
        }
        @*/
        if shared == 0 {
            let Some(root) = chain.first() else {
                return Err(Defect::StateNotStored);
            };
            let Some((_, start_ordinal)) = self.store.came_from(*root) else {
                return Err(Defect::StateNotStored);
            };
            let starts = self.step.start(self.instance);
            let start_place = place_of(start_ordinal);
            let Some(start) = starts.get(start_place) else {
                return Err(Defect::StateNotStored);
            };
            let to_canonical = self.renaming_to(start, *root)?.clone();
            let state = self.decode(*root)?;
            so_far.start_place = start_place;
            so_far.start_bytes = None;
            so_far.chain.push(*root);
            so_far.read.push(state);
            so_far.to_canonical.push(to_canonical);
            /*@ proof { assert(so_far.moves@.len() == 0 && so_far.replayed@.len() == 0); } @*/
        }
        let mut offered = Vec::new();
        let mut taken = Taken::none_of(self.facts.branches.len());
        let mut fresh: Vec<S::Move> = Vec::new();
        let mut place = so_far.chain.len();
        while place < chain.len()
        /*@
            invariant
                replay ==> so_far.replays(*self.step, *self.instance),
            decreases chain@.len() - place,
        @*/
        {
            let Some(next) = chain.get(place) else {
                return Err(Defect::StateNotStored);
            };
            let Some((_, ordinal)) = self.store.came_from(*next) else {
                return Err(Defect::StateNotStored);
            };
            let (Some(state), Some(to_canonical)) = (so_far.read.last(), so_far.to_canonical.last()) else {
                return Err(Defect::StateNotStored);
            };
            offered_moves(self.step, self.instance, state, &mut offered);
            let does_not_replay = Defect::DoesNotReplay {
                move_number: count_of(so_far.moves.len().saturating_add(fresh.len())),
            };
            let Some(one_move) = offered.get(place_of(ordinal)) else {
                return Err(does_not_replay);
            };
            let real_move = self.step.rename_move(one_move, &to_canonical.inverse());
            let Some(after) = self.step.step(state, one_move, &mut taken) else {
                return Err(does_not_replay);
            };
            let next_to_canonical = to_canonical.then(self.renaming_to(&after, *next)?);
            let next_state = self.decode(*next)?;
            fresh.push(real_move);
            so_far.chain.push(*next);
            so_far.read.push(next_state);
            so_far.to_canonical.push(next_to_canonical);
            place = place.wrapping_add(1);
        }
        // The last move's error comes before any of the replay's, as when the whole run replayed after it was made.
        let mut last_move = None;
        if let Some(ordinal) = then {
            let (Some(state), Some(to_canonical)) = (so_far.read.last(), so_far.to_canonical.last()) else {
                return Err(Defect::StateNotStored);
            };
            offered_moves(self.step, self.instance, state, &mut offered);
            let Some(one_move) = offered.get(place_of(ordinal)) else {
                return Err(Defect::DoesNotReplay {
                    move_number: count_of(so_far.moves.len().saturating_add(fresh.len())),
                });
            };
            last_move = Some(self.step.rename_move(one_move, &to_canonical.inverse()));
        }
        if !replay {
            so_far.moves.append(&mut fresh);
        } else if !fresh.is_empty() {
            let starts = self.step.start(self.instance);
            let Some(start) = starts.get(so_far.start_place) else {
                return Err(Defect::StateNotStored);
            };
            let from = match so_far.replayed.last() {
                Some(state) => state,
                None => start,
            };
            let mut replay_taken = Taken::none_of(self.facts.branches.len());
            let mut later = match replay_taking(self.step, self.instance, from, fresh.as_slice(), &mut replay_taken) {
                Ok(later) => later,
                Err(Defect::DoesNotReplay { move_number }) => {
                    return Err(Defect::DoesNotReplay {
                        move_number: move_number.saturating_add(count_of(so_far.moves.len())),
                    });
                }
                Err(defect) => return Err(defect),
            };
            /*@
            proof {
                runs_join(
                    *self.step,
                    *self.instance,
                    self.step.starts_at(*self.instance)[so_far.start_place as int],
                    so_far.moves@,
                    so_far.replayed@,
                    fresh@,
                    later@,
                );
            }
            @*/
            so_far.moves.append(&mut fresh);
            so_far.replayed.append(&mut later);
        }
        let mut moves = so_far.moves.clone();
        if let Some(one_move) = last_move {
            moves.push(one_move);
        }
        Ok((so_far.start_place, moves))
    }

    /// The renaming that gives the bytes stored at `index`.
    fn renaming_to(&self, state: &S::State, index: u32) -> Result<&Renaming, Defect> {
        let Some(stored) = self.store.state(index) else {
            return Err(Defect::StateNotStored);
        };
        let mut bytes = Vec::new();
        for renaming in /*@ it: @*/ self.renamings.all.iter() {
            bytes.clear();
            self.step.encode(state, renaming, &mut bytes);
            if same_bytes(bytes.as_slice(), stored) {
                return Ok(renaming);
            }
        }
        Err(Defect::NoRenamingFits)
    }

    /// The real run to a state that breaks the rule, once it has replayed and shown that.
    fn broken_run(&self, rule: usize, index: u32) -> Result<BrokenRun<S::Move>, Defect> /*@ named run @*/
    /*@
        ensures
            run matches Ok(run) ==> breaks_it_from_some_start(*self.step, *self.instance, rule, run.moves@),
    @*/ {
        let (start, moves) = self.real_run(index, None, &mut RunSoFar::none(), false)?;
        let mut taken = Taken::none_of(self.facts.branches.len());
        let start = run_that_breaks_the_rule(self.step, self.instance, rule, start, moves.as_slice(), &mut taken)?;
        let run = BrokenRun {
            start: self.plain_bytes(&start),
            moves,
        };
        /*@
        proof {
            assert(is_a_bug(*self.step, *self.instance, rule, start, run.moves@));
            assert(breaks_it_from_some_start(*self.step, *self.instance, rule, run.moves@));
        }
        @*/
        Ok(run)
    }

    /// The real run that ends in a refused send, once it has replayed and shown that. All but its last move are a copy
    /// of `so_far`'s, which `real_run` replayed, so the run is real as a copy of a move is that move, which is what
    /// `renamings_are_lawful` asks first, by Sesh's "3 yes" (decision 116): "the explorer shows a refused run as real by
    /// `renamings_are_lawful`, so a shared prefix replays once, the same runs shown."
    fn refused_run(&self, index: u32, ordinal: u32, so_far: &mut RunSoFar<S>) -> Result<BrokenRun<S::Move>, Defect> /*@ named run @*/
    /*@
        requires
            old(so_far).replays(*self.step, *self.instance),
        ensures
            final(so_far).replays(*self.step, *self.instance),
            run matches Ok(run) ==> (renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                ==> is_a_run_from_a_start(*self.step, *self.instance, run.moves@)),
    @*/ {
        let (start, mut moves) = self.real_run(index, Some(ordinal), so_far, true)?;
        let starts = self.step.start(self.instance);
        /*@ let ghost start_place_of = start; @*/
        let Some(start) = starts.get(start) else {
            return Err(Defect::StateNotStored);
        };
        let Some(last_place) = moves.len().checked_sub(1) else {
            return Err(Defect::SendNotRefused);
        };
        /*@ let ghost starts_at = *start; @*/
        let mut last = moves.split_off(last_place);
        /*@ let ghost before = moves@; let ghost final_move = last@; @*/
        let state = match so_far.replayed.last() {
            Some(state) => state,
            None => start,
        };
        let mut taken = Taken::none_of(self.facts.branches.len());
        let replayed = replay_taking(self.step, self.instance, state, last.as_slice(), &mut taken);
        /*@ let ghost at_the_last = replayed; @*/
        replayed?;
        if !taken.take_refused_send() {
            return Err(Defect::SendNotRefused);
        }
        moves.append(&mut last);
        /*@
        proof {
            assert(self.step.starts_at(*self.instance).contains(starts_at)) by {
                assert(starts@[start_place_of as int] == starts_at);
            }
            if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                assert forall|one: int| 0 <= one < before.len() implies #[trigger] before[one] == so_far.moves@[one] by {
                    assert(vstd::pervasive::cloned(so_far.moves@[one], before[one]));
                    if before[one] != so_far.moves@[one] {
                        assert(vstd::pervasive::strictly_cloned(so_far.moves@[one], before[one]));
                        copy_is_the_move(*self.step, *self.instance, self.renamings.all@, so_far.moves@[one], before[one]);
                    }
                }
                assert(before =~= so_far.moves@);
                let later = at_the_last->Ok_0@;
                runs_join(*self.step, *self.instance, starts_at, before, so_far.replayed@, final_move, later);
                assert(moves@ =~= before + final_move);
                assert(is_real_run(*self.step, *self.instance, starts_at, moves@, so_far.replayed@ + later));
            }
        }
        @*/
        let start_bytes = match &so_far.start_bytes {
            Some(bytes) => bytes.clone(),
            None => {
                let bytes = self.plain_bytes(start);
                so_far.start_bytes = Some(bytes.clone());
                bytes
            }
        };
        let run = BrokenRun {
            start: start_bytes,
            moves,
        };
        /*@
        proof {
            if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                assert(is_a_run_from_a_start(*self.step, *self.instance, run.moves@)) by {
                    assert(is_real_run(*self.step, *self.instance, starts_at, run.moves@, so_far.replayed@ + at_the_last->Ok_0@));
                }
            }
        }
        @*/
        Ok(run)
    }

    /// The ending for what is said the same way of every rule.
    pub(super) fn ending_of(&self, end: LevelsEnd) -> Ending<S::Move> /*@ named ending @*/
    /*@
        ensures
            ending is Exhausted ==> end is Exhausted,
            ending is HitDepthBound ==> end is HitDepthBound,
            ending matches Ending::RanOutOfBudget(kind) ==> end == LevelsEnd::RanOutOfBudget(kind),
            !(ending is Broken),
            !(ending is NeverAnswered),
            !(ending is SendRefused),
    @*/ {
        match end {
            LevelsEnd::Broken(_) => Ending::CheckerDefect(Defect::RuleNotBroken),
            LevelsEnd::Exhausted => Ending::Exhausted,
            LevelsEnd::HitDepthBound => Ending::HitDepthBound,
            LevelsEnd::RanOutOfBudget(kind) => Ending::RanOutOfBudget(kind),
            LevelsEnd::AssignmentsPastBudget { action, product } => match self.action_names.get(action) {
                Some(Some(name)) => Ending::AssignmentsPastBudget {
                    action: name.clone(),
                    product,
                    budget: self.limits.states_budget,
                },
                _ => Ending::CheckerDefect(Defect::ActionNotNamed),
            },
            LevelsEnd::Defect(defect) => Ending::CheckerDefect(defect),
        }
    }
}

/// S-VERIFY-04's search for one rule, or with no rule for the whole state set, from what it is given.
pub(super) fn search_with<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    rule: Option<usize>,
    setting: Setting<S::Value>,
    limits: &SearchLimits,
) -> Searched<S::Move> /*@ named searched @*/
/*@
    ensures
        report_is_so(*step, *instance, setting.renamings.all@, setting.facts.actions@, setting.facts.branches@, *limits, rule, searched),
        report_names_its_bounds(setting.bound_names, searched.report),
@*/
{
    let reads_claims = rule.is_some();
    let mut walk = Walk::new(step, instance, setting, limits, None, reads_claims);
    let end = walk.run_levels(rule);
    let ending = match (end, rule) {
        (LevelsEnd::Broken(index), Some(rule)) => match walk.broken_run(rule, index) {
            Ok(run) => Ending::Broken(run),
            Err(defect) => Ending::CheckerDefect(defect),
        },
        (end, _) => walk.ending_of(end),
    };
    /*@
    proof {
        walk_ending_is_so(walk, rule, end, ending);
    }
    @*/
    walk.into_searched(rule, ending)
}

/*@
/// However a search says it ended, what its levels' end says of them holds.
proof fn walk_ending_is_so<S: ExploreStep>(walk: Walk<'_, S>, rule: Option<usize>, end: LevelsEnd, ending: Ending<S::Move>)
    requires
        ends_as_it_says(*walk.step, *walk.instance, walk.renamings.all@, end, walk.store, walk.level_start, walk.depth, walk.level_end),
        ending is Exhausted ==> end is Exhausted,
        ending is HitDepthBound ==> end is HitDepthBound,
        ending matches Ending::RanOutOfBudget(kind) ==> end == LevelsEnd::RanOutOfBudget(kind),
        !(ending is SendRefused),
        ending matches Ending::Broken(run) ==> match rule {
            Some(rule) => breaks_it_from_some_start(*walk.step, *walk.instance, rule, run.moves@),
            None => false,
        },
    ensures
        ending_is_so(*walk.step, *walk.instance, walk.renamings.all@, rule, ending, walk.store, walk.depth, walk.level_end),
{
}
@*/

/// The search for sends no rule's search holds, from what it is given.
pub(super) fn sends_with<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    setting: Setting<S::Value>,
    limits: &SearchLimits,
) -> Searched<S::Move> /*@ named searched @*/
/*@
    ensures
        report_is_so(*step, *instance, setting.renamings.all@, setting.facts.actions@, setting.facts.branches@, *limits, None, searched),
        report_names_its_bounds(setting.bound_names, searched.report),
@*/
{
    let mut walk = Walk::new(step, instance, setting, limits, None, true);
    let end = walk.run_levels(None);
    let ending = walk.ending_of(end);
    /*@
    proof {
        walk_ending_is_so(walk, None, end, ending);
    }
    @*/
    walk.into_searched(None, ending)
}

/*@ } @*/

/*@ verus! { @*/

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
    /// Its graph, if it keeps one, holds every way on from the first of its states.
    pub(super) open spec fn graph_holds_all_of(self, upto: int) -> bool {
        match self.graph {
            Some(graph) => graph.holds_all_of(*self.step, *self.instance, self.renamings.all@, self.store, upto),
            None => true,
        }
    }

    /// Both go over the same thing, under the same limits.
    pub(super) open spec fn over_the_same(before: Self, after: Self) -> bool {
        &&& after.step == before.step
        &&& after.instance == before.instance
        &&& after.renamings == before.renamings
        &&& after.facts == before.facts
        &&& after.limits == before.limits
        &&& after.bound_names == before.bound_names
    }

    /// What every way of walking on keeps as it was: what it walks over, how far it has come and what it holds.
    spec fn walks_the_same(before: Self, after: Self) -> bool {
        &&& Self::over_the_same(before, after)
        &&& after.level_start == before.level_start
        &&& after.level_end == before.level_end
        &&& after.depth == before.depth
    }

    /// This is the name of an action no state it has gone on from enables.
    spec fn names_one_never_enabled(self, name: String) -> bool {
        exists|action: int| {
            &&& 0 <= action < self.enabled@.len()
            &&& !self.enabled@[action]
            &&& #[trigger] self.facts.actions@[action] == name
        }
    }

    /// `walks_the_same`, with nothing more stored, and no more said to be enabled or marked, either.
    spec fn stores_the_same(before: Self, after: Self) -> bool {
        &&& Self::walks_the_same(before, after)
        &&& after.store == before.store
        &&& after.enabled == before.enabled
        &&& after.taken == before.taken
        &&& after.graph == before.graph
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
            self.store.well() && state is Err
                ==> index >= self.store.held() || self.step.decoded(self.store.state_at(index as int)) is None,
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
            // An action this instance holds no record of has none of its assignments tried.
            if !fits && self.step.action_runs_in(action, self.instance) {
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
            old(self).graph matches Some(graph) ==> graph.well() && graph.finished() == 0,
        ensures
            Self::over_the_same(*old(self), *final(self)),
            (final(self).graph is Some) == (old(self).graph is Some),
            end is Exhausted ==> final(self).graph_holds_all_of(final(self).level_end as int),
            final(self).store.well(),
            enabled_says_all_of(*final(self).step, *final(self).instance, final(self).enabled@, final(self).store, final(self).level_start as int),
            marks_say_all_of(*final(self).step, *final(self).instance, final(self).taken, final(self).store, final(self).level_start as int),
            final(self).level_start <= final(self).level_end <= final(self).store.held(),
            ends_as_it_says(*final(self).step, *final(self).instance, final(self).renamings.all@, end, final(self).store, final(self).level_start, final(self).depth, final(self).level_end),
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
        /*@
        proof {
            nothing_yet(*self.step, *self.instance, self.renamings.all@, self.store, starts@);
            let ghost kept = self.graph;
            if let Some(graph) = kept {
                graph.holds_none(*self.step, *self.instance, self.renamings.all@, self.store);
            }
        }
        @*/
        for state in /*@ it: @*/ starts.iter()
        /*@
            invariant
                (self.graph is Some) == (old(self).graph is Some),
                self.graph_holds_all_of(self.level_start as int),
                Self::over_the_same(*old(self), *self),
                self.store.well(),
                self.store.held() <= u32::MAX,
                self.level_start == 0,
                self.level_end == 0,
                self.depth == 0,
                self.step == old(self).step,
                enabled_says_all_of(*self.step, *self.instance, self.enabled@, self.store, self.level_start as int),
                marks_say_all_of(*self.step, *self.instance, self.taken, self.store, self.level_start as int),
                self.instance == old(self).instance,
                self.renamings == old(self).renamings,
                starts@ == self.step.starts_at(*self.instance),
                starts_stored(*self.step, self.renamings.all@, self.store, starts@, it.index@ as int),
                claims_only_runs(*self.step, *self.instance, self.renamings.all@, self.store, 0, self.store.held() as int),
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
                one_more_start(*self.step, *self.instance, self.renamings.all@, before, self.store, it.index@ as int, filled_at);
            }
            @*/
            ordinal = ordinal.saturating_add(1);
        }
        self.level_end = self.store.len();
        /*@
        proof {
            self.store.index_names_each();
            assert(starts@.len() == self.step.starts_at(*self.instance).len());
            the_first_level(*self.step, *self.instance, self.renamings.all@, self.store, self.level_end, self.depth);
        }
        @*/
        loop
        /*@
            invariant
                (self.graph is Some) == (old(self).graph is Some),
                self.graph_holds_all_of(self.level_start as int),
                Self::over_the_same(*old(self), *self),
                self.store.well(),
                self.step == old(self).step,
                self.instance == old(self).instance,
                self.renamings == old(self).renamings,
                self.store.held() <= u32::MAX,
                self.level_end == self.store.held(),
                self.level_start <= self.level_end,
                levels_hold(*self.step, *self.instance, self.renamings.all@, self.store, self.level_start, self.level_end),
                enabled_says_all_of(*self.step, *self.instance, self.enabled@, self.store, self.level_start as int),
                marks_say_all_of(*self.step, *self.instance, self.taken, self.store, self.level_start as int),
                renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                    ==> covers_to_depth(*self.step, *self.instance, self.renamings.all@, self.store, self.depth, self.level_end),
                renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                    ==> claims_only_runs(*self.step, *self.instance, self.renamings.all@, self.store, self.depth as int, self.level_end as int),
                self.depth <= self.level_start,
            decreases
                u32::MAX - self.level_start,
        @*/
        {
            if let Some(rule) = rule {
                for index in self.level_start..self.level_end
                /*@
                    invariant
                        (self.graph is Some) == (old(self).graph is Some),
                        self.graph_holds_all_of(self.level_start as int),
                        Self::over_the_same(*old(self), *self),
                        self.store.well(),
                        levels_hold(*self.step, *self.instance, self.renamings.all@, self.store, self.level_start, self.level_end),
                        enabled_says_all_of(*self.step, *self.instance, self.enabled@, self.store, self.level_start as int),
                        marks_say_all_of(*self.step, *self.instance, self.taken, self.store, self.level_start as int),
                marks_say_all_of(*self.step, *self.instance, self.taken, self.store, self.level_start as int),
                        self.level_start <= self.level_end <= self.store.held(),
                        renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                            ==> covers_to_depth(*self.step, *self.instance, self.renamings.all@, self.store, self.depth, self.level_end),
                        renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                            ==> claims_only_runs(*self.step, *self.instance, self.renamings.all@, self.store, self.depth as int, self.level_end as int),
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
            // What a level it doesn't finish notes, the report doesn't say: a line names how many states it reads, and
            // those are the states of the levels it finished going on from.
            let enabled_so_far = copied(self.enabled.as_slice());
            let taken_so_far = self.taken.copied();
            /*@ let ghost before = self.store; @*/
            /*@
            proof {
                marking_stays_of_all(*self.step, *self.instance, self.taken, taken_so_far, before, before, self.level_start as int);
            }
            @*/
            let stopped = self.next_level();
            /*@
            proof {
                levels_stay(*self.step, *self.instance, self.renamings.all@, before, self.store, self.level_start, self.level_end);
                self.store.index_names_each();
                if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                    coverage_stays(*self.step, *self.instance, self.renamings.all@, before, self.store, self.depth, self.level_end);
                    claims_stay(*self.step, *self.instance, self.renamings.all@, before, self.store, self.depth as int, self.level_end as int);
                }
                saying_stays_of_all(*self.step, *self.instance, enabled_so_far@, enabled_so_far@, before, self.store, self.level_start as int);
                marking_stays_of_all(*self.step, *self.instance, taken_so_far, taken_so_far, before, self.store, self.level_start as int);
            }
            @*/
            if let Some(end) = stopped {
                self.enabled = enabled_so_far;
                self.taken = taken_so_far;
                return end;
            }
            // Before the level counts: no rule has read it yet, so the report must not claim it.
            if self.past_bytes_budget() {
                self.enabled = enabled_so_far;
                self.taken = taken_so_far;
                return LevelsEnd::RanOutOfBudget(BudgetKind::BytesPerState);
            }
            /*@ let ghost was_depth = self.depth; let ghost was_start = self.level_start; let ghost was_end = self.level_end; @*/
            let next_end = self.store.len();
            /*@
            proof {
                let renamings = self.renamings.all@;
                the_next_level(*self.step, *self.instance, renamings, self.store, was_start, was_end, next_end);
            }
            @*/
            self.level_start = self.level_end;
            self.level_end = next_end;
            self.depth = self.depth.saturating_add(1);
            /*@
            proof {
                if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                    coverage_goes_on(*self.step, *self.instance, self.renamings.all@, self.store, was_depth, was_end, self.depth, next_end);
                }
            }
            @*/
        }
    }

    /// The name of each action no state it has gone on from enables, in the app's order: the report's "actions never
    /// enabled", and no others.
    fn never_enabled(&self) -> Vec<String> /*@ named never @*/
    /*@
        ensures
            forall|place: int| 0 <= place < never@.len() ==> self.names_one_never_enabled(#[trigger] never@[place]),
            forall|action: int| 0 <= action < self.enabled@.len() && action < self.facts.actions@.len()
                && !#[trigger] self.enabled@[action] ==> never@.contains(self.facts.actions@[action]),
    @*/ {
        let mut never = Vec::new();
        for action in 0..self.enabled.len()
        /*@
            invariant
                forall|place: int| 0 <= place < never@.len() ==> self.names_one_never_enabled(#[trigger] never@[place]),
                forall|one: int| 0 <= one < action && one < self.facts.actions@.len()
                    && !#[trigger] self.enabled@[one] ==> never@.contains(self.facts.actions@[one]),
        @*/
        {
            /*@ let ghost before = never@; @*/
            if let (Some(false), Some(name)) = (self.enabled.get(action).copied(), self.facts.actions.get(action)) {
                never.push(name.clone());
                /*@
                proof {
                    assert(never@.last() == self.facts.actions@[action as int]);
                    assert(self.names_one_never_enabled(self.facts.actions@[action as int]));
                    assert forall|place: int| 0 <= place < never@.len()
                        implies self.names_one_never_enabled(#[trigger] never@[place]) by {
                        if place < before.len() {
                            assert(never@[place] == before[place]);
                        }
                    }
                    assert forall|one: int| 0 <= one < action + 1 && one < self.facts.actions@.len()
                        && !#[trigger] self.enabled@[one] implies never@.contains(self.facts.actions@[one]) by {
                        if one < action {
                            let place = choose|place: int| 0 <= place < before.len() && before[place] == self.facts.actions@[one];
                            assert(never@[place] == before[place]);
                        } else {
                            assert(never@[before.len() as int] == self.facts.actions@[one]);
                        }
                    }
                }
                @*/
            }
        }
        never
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
        self.step.pending(self.instance, state, &mut rows);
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
            enabled_says_all_of(*old(self).step, *old(self).instance, old(self).enabled@, old(self).store, old(self).level_start as int),
            marks_say_all_of(*old(self).step, *old(self).instance, old(self).taken, old(self).store, old(self).level_start as int),
            old(self).graph_holds_all_of(old(self).level_start as int),
            old(self).store.well(),
            old(self).level_start <= old(self).level_end,
            old(self).level_end == old(self).store.held(),
            renamings_are_lawful(*old(self).step, *old(self).instance, old(self).renamings.all@)
                ==> claims_only_runs(*old(self).step, *old(self).instance, old(self).renamings.all@, old(self).store, old(self).depth as int, old(self).level_end as int),
        ensures
            Self::walks_the_same(*old(self), *final(self)),
            renamings_are_lawful(*final(self).step, *final(self).instance, final(self).renamings.all@)
                ==> claims_only_runs(*final(self).step, *final(self).instance, final(self).renamings.all@, final(self).store, final(self).depth + 1, final(self).store.held() as int),
            final(self).store.well(),
            final(self).store.keeps(old(self).store),
            stopped matches Some(end) ==> end is RanOutOfBudget || end is Defect,
            stopped is None ==> forall|at: int| old(self).level_start <= at < old(self).level_end
                ==> #[trigger] gone_on_from_index(*final(self).step, *final(self).instance, final(self).renamings.all@, final(self).store, at),
            keeps_said(*final(self).step, old(self).enabled@, final(self).enabled@),
            enabled_says_all_of(*final(self).step, *final(self).instance, final(self).enabled@, final(self).store, old(self).level_start as int),
            (final(self).graph is Some) == (old(self).graph is Some),
            stopped is None ==> final(self).graph_holds_all_of(old(self).level_end as int),
            keeps_marks(old(self).taken, final(self).taken),
            marks_say_all_of(*final(self).step, *final(self).instance, final(self).taken, final(self).store, old(self).level_start as int),
            stopped is None ==> marks_say_all_of(*final(self).step, *final(self).instance, final(self).taken, final(self).store, old(self).level_end as int),
            stopped is None ==> enabled_says_all_of(*final(self).step, *final(self).instance, final(self).enabled@, final(self).store, old(self).level_end as int),
    @*/ {
        /*@
        proof {
            if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                claims_widen_to_all(*self.step, *self.instance, self.renamings.all@, self.store, self.depth as int, self.level_end as int);
            }
        }
        @*/
        for index in self.level_start..self.level_end
        /*@
            invariant
                Self::walks_the_same(*old(self), *self),
                self.store.well(),
                self.store.keeps(old(self).store),
                self.level_start <= self.level_end <= old(self).store.held(),
                forall|at: int| self.level_start <= at < index
                    ==> #[trigger] gone_on_from_index(*self.step, *self.instance, self.renamings.all@, self.store, at),
                keeps_said(*self.step, old(self).enabled@, self.enabled@),
                enabled_says_all_of(*self.step, *self.instance, self.enabled@, self.store, index as int),
                keeps_marks(old(self).taken, self.taken),
                marks_say_all_of(*self.step, *self.instance, self.taken, self.store, index as int),
                (self.graph is Some) == (old(self).graph is Some),
                self.graph_holds_all_of(index as int),
                renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                    ==> claims_only_runs(*self.step, *self.instance, self.renamings.all@, self.store, self.depth + 1, self.store.held() as int),
                renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                    ==> claims_only_runs(*self.step, *self.instance, self.renamings.all@, self.store, self.depth as int, self.level_end as int),
                self.level_end == old(self).store.held(),
        @*/
        {
            let state = match self.decode(index) {
                Ok(state) => state,
                Err(defect) => return Some(LevelsEnd::Defect(defect)),
            };
            let mut offered = Vec::new();
            core::mem::swap(&mut offered, &mut self.offered);
            offered_moves(self.step, self.instance, &state, &mut offered);
            /*@ let ghost before_this_state = self.store; @*/
            /*@ let ghost said_before_this_state = self.enabled@; @*/
            /*@ let ghost marks_before_this_state = self.taken; @*/
            /*@ let ghost graph_before_this_state = self.graph; @*/
            let mut ordinal = 0_usize;
            for one_move in /*@ it: @*/ offered.iter()
            /*@
                invariant
                    Self::walks_the_same(*old(self), *self),
                    self.store.well(),
                    before_this_state.keeps(old(self).store),
                    self.store.keeps(before_this_state),
                    self.store.keeps(old(self).store),
                    self.level_start <= index < self.level_end,
                    self.level_end == old(self).store.held(),
                    self.step.decoded(self.store.state_at(index as int)) == Some(state),
                    forall|at: int| 0 <= at < offered@.len()
                        ==> offers(*self.step, *self.instance, state, #[trigger] offered@[at]),
                    renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                        ==> claims_only_runs(*self.step, *self.instance, self.renamings.all@, self.store, self.depth + 1, self.store.held() as int),
                    renamings_are_lawful(*self.step, *self.instance, self.renamings.all@)
                        ==> claims_only_runs(*self.step, *self.instance, self.renamings.all@, self.store, self.depth as int, self.level_end as int),
                    forall|at: int| 0 <= at < it.index@ ==> gives_only_stored(
                        *self.step, self.renamings.all@, self.store, state, #[trigger] offered@[at],
                    ),
                    keeps_said(*self.step, old(self).enabled@, said_before_this_state),
                    keeps_said(*self.step, said_before_this_state, self.enabled@),
                    keeps_said(*self.step, old(self).enabled@, self.enabled@),
                    enabled_says_all_of(*self.step, *self.instance, said_before_this_state, before_this_state, index as int),
                    enabled_says_all_of(*self.step, *self.instance, self.enabled@, self.store, index as int),
                    keeps_marks(old(self).taken, marks_before_this_state),
                    keeps_marks(marks_before_this_state, self.taken),
                    keeps_marks(old(self).taken, self.taken),
                    marks_say_all_of(*self.step, *self.instance, marks_before_this_state, before_this_state, index as int),
                    marks_say_all_of(*self.step, *self.instance, self.taken, self.store, index as int),
                    forall|at: int| 0 <= at < it.index@
                        ==> marks_this_move(*self.step, self.taken, state, #[trigger] offered@[at]),
                    (self.graph is Some) == (graph_before_this_state is Some),
                    (graph_before_this_state is Some) == (old(self).graph is Some),
                    graph_before_this_state matches Some(before) ==> before.holds_all_of(*self.step, *self.instance, self.renamings.all@, before_this_state, index as int),
                    self.graph matches Some(graph) ==> {
                        &&& graph.well()
                        &&& graph_before_this_state matches Some(before) && graph.grows_from(before)
                        &&& graph.finished() == index
                        &&& forall|at: int| 0 <= at < it.index@ ==> graph.holds_move(
                            *self.step, self.renamings.all@, self.store, index as int, graph.edges@.len() as int, state, #[trigger] offered@[at],
                        )
                    },
                    forall|at: int| 0 <= at < it.index@
                        ==> says_it_is_enabled(*self.step, self.enabled@, state, #[trigger] offered@[at]),
            @*/
            {
                /*@ let ghost before_this_move = self.store; @*/
                /*@ let ghost said_before_this_move = self.enabled@; @*/
                /*@ let ghost marks_before_this_move = self.taken; @*/
                /*@ let ghost graph_before_this_move = self.graph; @*/
                if self.tried >= self.limits.max_states.0 {
                    return Some(LevelsEnd::RanOutOfBudget(self.limits.states_budget));
                }
                self.tried = self.tried.saturating_add(1);
                // What an earlier move left is no refusal of this one.
                self.taken.take_refused_action();
                let next = self.step.step(&state, one_move, &mut self.taken);
                let refused_action = self.taken.take_refused_action();
                /*@
                proof {
                    assert(keeps_marks(marks_before_this_move, self.taken));
                    marking_stays_of_all(*self.step, *self.instance, marks_before_this_move, self.taken, before_this_move, before_this_move, index as int);
                    assert(marks_this_move(*self.step, self.taken, state, *one_move));
                }
                @*/
                /*@ let ghost goes_on = next is Some; @*/
                // Read here too, as one level can keep any number of these, each holding a run of its whole depth.
                if self.taken.take_refused_send()
                    && self.note_refused_send(&state, index, ordinal_of(ordinal), one_move)
                    && self.past_bytes_budget()
                {
                    return Some(LevelsEnd::RanOutOfBudget(BudgetKind::BytesPerState));
                }
                if let Some(next) = next {
                    self.generated = self.generated.saturating_add(1);
                    // A move refused and journaled enabled nothing.
                    if !refused_action {
                        let action = self.step.action_of(one_move);
                        if let Some(enabled) = self.enabled.get_mut(action) {
                            *enabled = true;
                        }
                    }
                    /*@
                    proof {
                        assert(keeps_said(*self.step, said_before_this_move, self.enabled@));
                        assert(self.step.gives(state, *one_move, next));
                    }
                    @*/
                    self.canonicalize(&next);
                    let mut best = Vec::new();
                    core::mem::swap(&mut best, &mut self.best);
                    let inserted = self.store.insert(best.as_slice(), Some(index), ordinal_of(ordinal));
                    /*@ let ghost held = best@; @*/
                    self.best = best;
                    /*@
                    proof {
                        saying_stays_of_all(*self.step, *self.instance, said_before_this_move, self.enabled@, before_this_move, self.store, index as int);
                        marking_stays_of_all(*self.step, *self.instance, self.taken, self.taken, before_this_move, self.store, index as int);
                        if renamings_are_lawful(*self.step, *self.instance, self.renamings.all@) {
                            let renamings = self.renamings.all@;
                            assert(offered@[it.index@ as int] == *one_move);
                            assert(before_this_move.state_at(index as int) == before_this_state.state_at(index as int));
                            match inserted {
                                Inserted::New(at) | Inserted::Seen(at) => {
                                    one_more_state(*self.step, *self.instance, renamings, before_this_move, self.store, self.depth as int, self.level_end as int, index as int, state, *one_move, next, at as int);
                                }
                                Inserted::Full => {
                                    claims_stay(*self.step, *self.instance, renamings, before_this_move, self.store, self.depth as int, self.level_end as int);
                                    claims_stay(*self.step, *self.instance, renamings, before_this_move, self.store, self.depth + 1, before_this_move.held() as int);
                                }
                            }
                        }
                    }
                    @*/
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
                    /*@ let ghost graph_before_this_edge = self.graph; @*/
                    if let Some(graph) = &mut self.graph {
                        graph.note_edge(target, ordinal_of(ordinal));
                    }
                    /*@
                    proof {
                        assert(self.store.state_at(target as int) == held);
                        assert(is_stored(self.store, canonical(*self.step, self.renamings.all@, next)));
                        let ghost kept = self.graph;
                        if let (Some(before), Some(graph)) = (graph_before_this_move, kept) {
                            graph.way_by_this_edge(before, self.store, index as int, target, canonical(*self.step, self.renamings.all@, next));
                            assert(graph.holds_move(*self.step, self.renamings.all@, self.store, index as int, graph.edges@.len() as int, state, *one_move));
                        }
                    }
                    @*/
                }
                /*@
                proof {
                    assert(keeps_said(*self.step, said_before_this_move, self.enabled@));
                    assert(says_it_is_enabled(*self.step, self.enabled@, state, *one_move));
                    saying_stays_of_all(*self.step, *self.instance, said_before_this_move, self.enabled@, before_this_move, self.store, index as int);
                    marking_stays_of_all(*self.step, *self.instance, marks_before_this_move, self.taken, before_this_move, self.store, index as int);
                    let ghost kept = self.graph;
                    if let (Some(before), Some(graph)) = (graph_before_this_move, kept) {
                        assert(graph.well());
                        assert(graph.grows_from(before));
                        assert(graph.finished() == index);
                        assert(graph.holds_move(*self.step, self.renamings.all@, self.store, index as int, graph.edges@.len() as int, state, *one_move));
                        assert forall|at: int| 0 <= at < it.index@ + 1 implies graph.holds_move(
                            *self.step, self.renamings.all@, self.store, index as int, graph.edges@.len() as int, state, #[trigger] offered@[at],
                        ) by {
                            if at < it.index@ {
                                assert(before.holds_move(*self.step, self.renamings.all@, before_this_move, index as int, before.edges@.len() as int, state, offered@[at]));
                                before.move_stays(graph, *self.step, self.renamings.all@, before_this_move, self.store, index as int, before.edges@.len() as int, graph.edges@.len() as int, state, offered@[at]);
                            } else {
                                assert(offered@[at] == *one_move);
                            }
                        }
                    }
                    assert forall|at: int| 0 <= at < it.index@ + 1
                        implies marks_this_move(*self.step, self.taken, state, #[trigger] offered@[at]) by {
                        if at < it.index@ {
                            assert(marks_this_move(*self.step, marks_before_this_move, state, offered@[at]));
                        } else {
                            assert(offered@[at] == *one_move);
                        }
                    }
                    assert forall|at: int| 0 <= at < it.index@ + 1
                        implies says_it_is_enabled(*self.step, self.enabled@, state, #[trigger] offered@[at]) by {
                        if at < it.index@ {
                            assert(says_it_is_enabled(*self.step, said_before_this_move, state, offered@[at]));
                        } else {
                            assert(offered@[at] == *one_move);
                        }
                    }
                }
                @*/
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
                let renamings = self.renamings.all@;
                gone_on_by_these_moves(*self.step, *self.instance, renamings, self.store, index as int, state, offered@);
                saying_by_these_moves(*self.step, *self.instance, self.enabled@, state, offered@);
                saying_stays_of_all(*self.step, *self.instance, said_before_this_state, self.enabled@, before_this_state, self.store, index as int);
                marking_by_these_moves(*self.step, *self.instance, self.taken, state, offered@);
                marking_stays_of_all(*self.step, *self.instance, marks_before_this_state, self.taken, before_this_state, self.store, index as int);
                assert forall|at: int| 0 <= at < index + 1 implies match self.step.decoded(#[trigger] self.store.state_at(at)) {
                    Some(one) => marks_each_way_on(*self.step, *self.instance, self.taken, one),
                    None => true,
                } by {
                    if at < index {
                        assert(match self.step.decoded(self.store.state_at(at)) {
                            Some(one) => marks_each_way_on(*self.step, *self.instance, self.taken, one),
                            None => true,
                        });
                    }
                }
                assert forall|at: int| 0 <= at < index + 1 implies match self.step.decoded(#[trigger] self.store.state_at(at)) {
                    Some(one) => notes_each_way_on(*self.step, *self.instance, self.enabled@, one),
                    None => true,
                } by {
                    if at < index {
                        assert(match self.step.decoded(self.store.state_at(at)) {
                            Some(one) => notes_each_way_on(*self.step, *self.instance, self.enabled@, one),
                            None => true,
                        });
                    }
                }
                assert forall|at: int| self.level_start <= at < index + 1
                    implies #[trigger] gone_on_from_index(*self.step, *self.instance, renamings, self.store, at) by {
                    if at < index {
                        gone_on_from_index_stays(*self.step, *self.instance, renamings, before_this_state, self.store, at);
                    }
                }
            }
            @*/
            /*@ let ghost graph_at_its_end = self.graph; @*/
            /*@
            proof {
                let ghost kept = self.graph;
                if let (Some(graph), Some(before)) = (kept, graph_before_this_state) {
                    graph.state_by_these_moves(*self.step, *self.instance, self.renamings.all@, self.store, index as int, graph.edges@.len() as int, state, offered@);
                }
            }
            @*/
            self.offered = offered;
            if let Some(graph) = &mut self.graph {
                graph.end_state();
            }
            /*@
            proof {
                let ghost kept = self.graph;
                if let (Some(graph), Some(mid), Some(before)) = (kept, graph_at_its_end, graph_before_this_state) {
                    graph.one_more_state_held(mid, before, *self.step, *self.instance, self.renamings.all@, before_this_state, self.store, index as int, state);
                }
            }
            @*/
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
