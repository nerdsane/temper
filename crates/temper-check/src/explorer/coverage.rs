//! What it means for a search to have covered what it says: S-VERIFY-04's report, and C-12's "its coverage claim is
//! exactly true". Nothing here runs. `search.rs` proves its levels against these, and `checks/49-core-proofs` proves
//! both. The Lean proof in `proofs/lean/explorer` says what these say of a model of the search, for any step function.

/*@ use temper_step::explore::{ExploreStep, Instance, PendingRow, Renaming, Taken, may_go, offers, offers_all}; @*/
/*@ use super::store::StateStore; @*/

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
pub closed spec fn gone_on_from<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    state: S::State,
) -> bool {
    &&& forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        ==> gives_only_stored(step, renamings, store, state, one_move)
    &&& forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        ==> exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && gives_only_stored(step, renamings, store, state, one_move)
}

/// This move takes this state somewhere, and not only to journal that it was refused.
pub open spec fn goes_through<S: ExploreStep>(step: S, state: S::State, one_move: S::Move) -> bool {
    &&& exists|next: S::State| #[trigger] step.gives(state, one_move, next)
    &&& !step.journals_a_refusal(state, one_move)
}

/// If this move goes through here, the search has said its action is enabled.
pub open spec fn says_it_is_enabled<S: ExploreStep>(step: S, enabled: Seq<bool>, state: S::State, one_move: S::Move) -> bool {
    goes_through(step, state, one_move) && step.action_is(one_move) < enabled.len()
        ==> enabled[step.action_is(one_move) as int]
}

/// The search has said so of every way on from this state: every move of the app's, and a copy of what every row
/// S-WORK-12 lets go delivers.
pub open spec fn notes_each_way_on<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    enabled: Seq<bool>,
    state: S::State,
) -> bool {
    &&& forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        ==> says_it_is_enabled(step, enabled, state, one_move)
    &&& forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        ==> exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && says_it_is_enabled(step, enabled, state, one_move)
}

/// An action not said to be enabled is enabled by no state among the first this many stored: S-VERIFY-04's "actions
/// never enabled", which is a claim about every state the report claims.
pub open spec fn enabled_says_all_of<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    enabled: Seq<bool>,
    store: StateStore,
    upto: int,
) -> bool {
    forall|at: int| 0 <= at < upto ==> match step.decoded(#[trigger] store.state_at(at)) {
        Some(state) => notes_each_way_on(step, instance, enabled, state),
        None => true,
    }
}

/// Every branch this move goes down here that these marks have room for, they say it went down.
pub open spec fn marks_this_move<S: ExploreStep>(step: S, marks: Taken, state: S::State, one_move: S::Move) -> bool {
    forall|branch: int| 0 <= branch < marks.notes() && #[trigger] step.goes_down(state, one_move, branch)
        ==> marks.went_down(branch)
}

/// These marks say so of every way on from this state: every move of the app's, and a copy of what every row
/// S-WORK-12 lets go delivers.
pub open spec fn marks_each_way_on<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    marks: Taken,
    state: S::State,
) -> bool {
    &&& forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        ==> marks_this_move(step, marks, state, one_move)
    &&& forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        ==> exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && marks_this_move(step, marks, state, one_move)
}

/// These marks say so of the first of these states that read.
pub open spec fn marks_say_all_of<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    marks: Taken,
    store: StateStore,
    upto: int,
) -> bool {
    forall|at: int| 0 <= at < upto ==> match step.decoded(#[trigger] store.state_at(at)) {
        Some(state) => marks_each_way_on(step, instance, marks, state),
        None => true,
    }
}

/// These marks say all those do.
pub open spec fn keeps_marks(before: Taken, after: Taken) -> bool {
    &&& after.notes() == before.notes()
    &&& forall|branch: int| #[trigger] before.went_down(branch) ==> after.went_down(branch)
}

/// What marks say of a state they stay saying.
pub proof fn marking_stays<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    before: Taken,
    after: Taken,
    state: S::State,
)
    requires
        keeps_marks(before, after),
        marks_each_way_on(step, instance, before, state),
    ensures
        marks_each_way_on(step, instance, after, state),
{
    assert forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        implies marks_this_move(step, after, state, one_move) by {
        assert(marks_this_move(step, before, state, one_move));
    }
    assert forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && marks_this_move(step, after, state, one_move) by {
        let one_move = choose|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && marks_this_move(step, before, state, one_move);
        assert(marks_this_move(step, after, state, one_move));
    }
}

/// What marks say of the states before it they stay saying, of those states.
pub proof fn marking_stays_of_all<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    before: Taken,
    after: Taken,
    store_before: StateStore,
    store_after: StateStore,
    upto: int,
)
    requires
        keeps_marks(before, after),
        marks_say_all_of(step, instance, before, store_before, upto),
        store_after.keeps(store_before),
        upto <= store_before.held(),
    ensures
        marks_say_all_of(step, instance, after, store_after, upto),
{
    assert forall|at: int| 0 <= at < upto implies match step.decoded(#[trigger] store_after.state_at(at)) {
        Some(state) => marks_each_way_on(step, instance, after, state),
        None => true,
    } by {
        assert(store_after.state_at(at) == store_before.state_at(at));
        if let Some(state) = step.decoded(store_before.state_at(at)) {
            marking_stays(step, instance, before, after, state);
        }
    }
}

/// What marks say of each move of this state's offered list, they say of every way on from the state.
pub proof fn marking_by_these_moves<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    marks: Taken,
    state: S::State,
    moves: Seq<S::Move>,
)
    requires
        offers_all(step, instance, state, moves),
        forall|at: int| 0 <= at < moves.len() ==> marks_this_move(step, marks, state, #[trigger] moves[at]),
    ensures
        marks_each_way_on(step, instance, marks, state),
{
    assert forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        implies marks_this_move(step, marks, state, one_move) by {
        let at = choose|at: int| 0 <= at < moves.len() && moves[at] == one_move;
        assert(marks_this_move(step, marks, state, moves[at]));
    }
    assert forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && marks_this_move(step, marks, state, one_move) by {
        let at = choose|at: int| 0 <= at < moves.len()
            && #[trigger] call_ensures(S::Move::clone, (&row.delivers,), moves[at]);
        assert(marks_this_move(step, marks, state, moves[at]));
    }
}

/// These hold all those do.
pub open spec fn keeps_said<S: ExploreStep>(step: S, before: Seq<bool>, after: Seq<bool>) -> bool {
    &&& after.len() == before.len()
    &&& forall|action: int| 0 <= action < before.len() && #[trigger] before[action] ==> after[action]
}

/// What the search said of a state it stays saying.
pub proof fn saying_stays<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    before: Seq<bool>,
    after: Seq<bool>,
    state: S::State,
)
    requires
        keeps_said(step, before, after),
        notes_each_way_on(step, instance, before, state),
    ensures
        notes_each_way_on(step, instance, after, state),
{
    assert forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        implies says_it_is_enabled(step, after, state, one_move) by {
        assert(says_it_is_enabled(step, before, state, one_move));
    }
    assert forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && says_it_is_enabled(step, after, state, one_move) by {
        let one_move = choose|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && says_it_is_enabled(step, before, state, one_move);
        assert(says_it_is_enabled(step, after, state, one_move));
    }
}

/// What the search said of the states before it stays saying, of those states.
pub proof fn saying_stays_of_all<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    before: Seq<bool>,
    after: Seq<bool>,
    store_before: StateStore,
    store_after: StateStore,
    upto: int,
)
    requires
        keeps_said(step, before, after),
        enabled_says_all_of(step, instance, before, store_before, upto),
        store_after.keeps(store_before),
        upto <= store_before.held(),
    ensures
        enabled_says_all_of(step, instance, after, store_after, upto),
{
    assert forall|at: int| 0 <= at < upto implies match step.decoded(#[trigger] store_after.state_at(at)) {
        Some(state) => notes_each_way_on(step, instance, after, state),
        None => true,
    } by {
        assert(store_after.state_at(at) == store_before.state_at(at));
        if let Some(state) = step.decoded(store_before.state_at(at)) {
            saying_stays(step, instance, before, after, state);
        }
    }
}

/// What it said of each move of this state's offered list, it said of every way on from the state.
pub proof fn saying_by_these_moves<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    enabled: Seq<bool>,
    state: S::State,
    moves: Seq<S::Move>,
)
    requires
        offers_all(step, instance, state, moves),
        forall|at: int| 0 <= at < moves.len() ==> says_it_is_enabled(step, enabled, state, #[trigger] moves[at]),
    ensures
        notes_each_way_on(step, instance, enabled, state),
{
    assert forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        implies says_it_is_enabled(step, enabled, state, one_move) by {
        let at = choose|at: int| 0 <= at < moves.len() && moves[at] == one_move;
        assert(says_it_is_enabled(step, enabled, state, moves[at]));
    }
    assert forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && says_it_is_enabled(step, enabled, state, one_move) by {
        let at = choose|at: int| 0 <= at < moves.len()
            && #[trigger] call_ensures(S::Move::clone, (&row.delivers,), moves[at]);
        assert(says_it_is_enabled(step, enabled, state, moves[at]));
    }
}

/// The search has gone on from the state stored at this index.
pub closed spec fn gone_on_from_index<S: ExploreStep>(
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
pub closed spec fn levels_hold<S: ExploreStep>(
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
pub closed spec fn reached_in<S: ExploreStep>(step: S, instance: Instance<S::Value>, state: S::State, moves: nat) -> bool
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

/// Says which case of `renamings_are_lawful` a proof asks about. It holds of everything, and only keeps those cases
/// from answering each other for ever.
pub open spec fn asked_of<S: ExploreStep>(_state: S::State, _read: S::State, _one_move: S::Move, _next: S::State) -> bool {
    true
}

/// Renaming records changes nothing the search can miss: a move's copy is that move, and whatever a state can do, the
/// state its canonical bytes decode to can do too, with the same canonical result, and the other way round. S-VERIFY-04's
/// step promises this of its renamings, Lean's proof of the search assumes it, and `checks/48-explorer-search` holds the
/// step to it.
pub closed spec fn renamings_are_lawful<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
) -> bool {
    &&& forall|delivers: S::Move, copy: S::Move| #[trigger] call_ensures(S::Move::clone, (&delivers,), copy) ==> copy == delivers
    &&& forall|state: S::State, read: S::State, one_move: S::Move, next: S::State|
        #[trigger] asked_of::<S>(state, read, one_move, next)
        ==> {
            &&& (offers(step, instance, state, one_move)
                && step.gives(state, one_move, next)
                && step.decoded(canonical(step, renamings, state)) == Some(read))
                ==> exists|other_move: S::Move, other_next: S::State| {
                    &&& offers(step, instance, read, other_move)
                    &&& step.gives(read, other_move, other_next)
                    &&& canonical(step, renamings, other_next) == canonical(step, renamings, next)
                }
            &&& (step.decoded(canonical(step, renamings, state)) == Some(read)
                && offers(step, instance, read, one_move)
                && step.gives(read, one_move, next))
                ==> exists|real_move: S::Move, real_next: S::State| {
                    &&& offers(step, instance, state, real_move)
                    &&& step.gives(state, real_move, real_next)
                    &&& canonical(step, renamings, real_next) == canonical(step, renamings, next)
                }
        }
}

/// These bytes are the canonical form of a state a real run reaches in at most this many moves.
pub closed spec fn comes_of_a_run<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    bytes: Seq<u8>,
    most_moves: int,
) -> bool {
    exists|state: S::State, moves: nat| {
        &&& moves <= most_moves
        &&& #[trigger] reached_in(step, instance, state, moves)
        &&& canonical(step, renamings, state) == bytes
    }
}

/// And every one of a search's first states comes of a real run within this many moves.
pub closed spec fn claims_only_runs<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    most_moves: int,
    upto: int,
) -> bool {
    forall|at: int| 0 <= at < upto ==> comes_of_a_run(step, instance, renamings, #[trigger] store.state_at(at), most_moves)
}

/// The coverage a search claims: every state a real run reaches in at most `depth` moves is in its first
/// `level_end` states, as canonical bytes. Search reports this as "explored to depth N".
pub closed spec fn covers_to_depth<S: ExploreStep>(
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
pub closed spec fn covers_all<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
) -> bool {
    forall|state: S::State, moves: nat| #[trigger] reached_in(step, instance, state, moves)
        ==> is_stored(store, canonical(step, renamings, state))
}

/// With lawful renamings, going on from what a state's canonical bytes read as stores what it can do.
pub proof fn one_more_move_is_stored<S: ExploreStep>(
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
    assert(asked_of::<S>(before, read, one_move, next));
    let (other_move, other_next) = choose|other_move: S::Move, other_next: S::State| {
        &&& offers(step, instance, read, other_move)
        &&& step.gives(read, other_move, other_next)
        &&& canonical(step, renamings, other_next) == canonical(step, renamings, next)
    };
    assert(gone_on_from(step, instance, renamings, store, read));
    if step.app_moves_at(instance, read).contains(other_move) {
        assert(gives_only_stored(step, renamings, store, read, other_move));
    } else {
        let row = choose|row: PendingRow<S::Move>| {
            &&& step.pending_at(instance, read).contains(row)
            &&& may_go(step.pending_at(instance, read), row)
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

/// A move's copy is that move, of a step with lawful renamings.
pub proof fn copy_is_the_move<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    delivers: S::Move,
    copy: S::Move,
)
    requires
        renamings_are_lawful(step, instance, renamings),
        call_ensures(S::Move::clone, (&delivers,), copy),
    ensures
        copy == delivers,
{
}

/// A start state is reached in no moves.
pub proof fn a_start_is_reached<S: ExploreStep>(step: S, instance: Instance<S::Value>, start: S::State)
    requires
        step.starts_at(instance).contains(start),
    ensures
        reached_in(step, instance, start, 0),
{
}

/// A move on from a state reached is one more reached.
pub proof fn one_more_is_reached<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    before: S::State,
    moves: nat,
    one_move: S::Move,
    next: S::State,
)
    requires
        reached_in(step, instance, before, moves),
        offers(step, instance, before, one_move),
        step.gives(before, one_move, next),
    ensures
        reached_in(step, instance, next, moves + 1),
{
    assert(reached_in(step, instance, next, moves + 1)) by {
        assert(((moves + 1) - 1) as nat == moves);
    }
}

/// A search with nothing new left holds every state a real run reaches.
pub proof fn what_is_reached_is_stored<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    state: S::State,
    moves: nat,
)
    requires
        covers_all(step, instance, renamings, store),
        reached_in(step, instance, state, moves),
    ensures
        is_stored(store, canonical(step, renamings, state)),
{
}

/// So when a search has gone on from every state it stored, it holds every state any real run reaches.
pub proof fn going_on_from_all_covers_all<S: ExploreStep>(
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

pub proof fn reached_is_stored<S: ExploreStep>(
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

/// What one more move from a state of a real run stores, comes of a real run one move longer.
pub proof fn one_more_move_is_a_run<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    bytes: Seq<u8>,
    most_moves: int,
    read: S::State,
    one_move: S::Move,
    next: S::State,
)
    requires
        renamings_are_lawful(step, instance, renamings),
        comes_of_a_run(step, instance, renamings, bytes, most_moves),
        step.decoded(bytes) == Some(read),
        offers(step, instance, read, one_move),
        step.gives(read, one_move, next),
    ensures
        comes_of_a_run(step, instance, renamings, canonical(step, renamings, next), most_moves + 1),
{
    let (state, moves) = choose|state: S::State, moves: nat| {
        &&& moves <= most_moves
        &&& #[trigger] reached_in(step, instance, state, moves)
        &&& canonical(step, renamings, state) == bytes
    };
    assert(asked_of::<S>(state, read, one_move, next));
    let (real_move, real_next) = choose|real_move: S::Move, real_next: S::State| {
        &&& offers(step, instance, state, real_move)
        &&& step.gives(state, real_move, real_next)
        &&& canonical(step, renamings, real_next) == canonical(step, renamings, next)
    };
    assert(reached_in(step, instance, state, moves));
    assert(step.gives(state, real_move, real_next));
    assert(reached_in(step, instance, real_next, moves + 1)) by {
        assert(((moves + 1) - 1) as nat == moves);
    }
}

/// Claims stay as more is stored.
pub proof fn claims_stay<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    before: StateStore,
    after: StateStore,
    most_moves: int,
    upto: int,
)
    requires
        after.keeps(before),
        upto <= before.held(),
        claims_only_runs(step, instance, renamings, before, most_moves, upto),
    ensures
        claims_only_runs(step, instance, renamings, after, most_moves, upto),
{
    assert forall|at: int| 0 <= at < upto
        implies comes_of_a_run(step, instance, renamings, #[trigger] after.state_at(at), most_moves) by {
        assert(after.state_at(at) == before.state_at(at));
        assert(comes_of_a_run(step, instance, renamings, before.state_at(at), most_moves));
    }
}

/// A claim within so many moves is a claim within more.
pub proof fn claims_widen<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    most_moves: int,
    upto: int,
)
    requires
        claims_only_runs(step, instance, renamings, store, most_moves, upto),
    ensures
        claims_only_runs(step, instance, renamings, store, most_moves + 1, upto),
{
    assert forall|at: int| 0 <= at < upto
        implies comes_of_a_run(step, instance, renamings, #[trigger] store.state_at(at), most_moves + 1) by {
        assert(comes_of_a_run(step, instance, renamings, store.state_at(at), most_moves));
        let (state, moves) = choose|state: S::State, moves: nat| {
            &&& moves <= most_moves
            &&& #[trigger] reached_in(step, instance, state, moves)
            &&& canonical(step, renamings, state) == store.state_at(at)
        };
        assert(reached_in(step, instance, state, moves));
    }
}

/// Coverage stays as more is stored.
pub proof fn coverage_stays<S: ExploreStep>(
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
pub proof fn stored_stays(before: StateStore, after: StateStore, bytes: Seq<u8>)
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
pub proof fn gone_on_stays<S: ExploreStep>(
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
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && gives_only_stored(step, renamings, after, state, one_move) by {
        let one_move = choose|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && gives_only_stored(step, renamings, before, state, one_move);
        assert(gives_only_stored(step, renamings, after, state, one_move));
    }
}

/// What keeps what keeps it, keeps it.
pub proof fn keeps_on(first: StateStore, second: StateStore, third: StateStore)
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
pub proof fn levels_stay<S: ExploreStep>(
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

pub proof fn gone_on_from_index_stays<S: ExploreStep>(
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

/// These first `count` of a search's starting states are stored.
pub closed spec fn starts_stored<S: ExploreStep>(
    step: S,
    renamings: Seq<Renaming>,
    store: StateStore,
    starts: Seq<S::State>,
    count: int,
) -> bool {
    forall|at: int| 0 <= at < count ==> is_stored(store, canonical(step, renamings, #[trigger] starts[at]))
}

/// Nothing is stored yet, so nothing is claimed.
pub proof fn nothing_yet<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    starts: Seq<S::State>,
)
    requires
        store.held() == 0,
    ensures
        starts_stored(step, renamings, store, starts, 0),
        claims_only_runs(step, instance, renamings, store, 0, 0),
{
}

/// One more state a run may start in is stored, and it is a run of no moves.
pub proof fn one_more_start<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    before: StateStore,
    after: StateStore,
    count: int,
    at: int,
)
    requires
        after.keeps(before),
        0 <= count < step.starts_at(instance).len(),
        0 <= at < after.held(),
        after.held() <= before.held() + 1,
        after.state_at(at) == canonical(step, renamings, step.starts_at(instance)[count]),
        after.held() > before.held() ==> at == before.held(),
        starts_stored(step, renamings, before, step.starts_at(instance), count),
        claims_only_runs(step, instance, renamings, before, 0, before.held() as int),
    ensures
        starts_stored(step, renamings, after, step.starts_at(instance), count + 1),
        claims_only_runs(step, instance, renamings, after, 0, after.held() as int),
{
    let starts = step.starts_at(instance);
    assert forall|place: int| 0 <= place < count + 1
        implies is_stored(after, canonical(step, renamings, #[trigger] starts[place])) by {
        if place < count {
            stored_stays(before, after, canonical(step, renamings, starts[place]));
        } else {
            assert(after.state_at(at) == canonical(step, renamings, starts[place]));
        }
    }
    let start = starts[count];
    assert(starts.contains(start)) by {
        assert(starts[count] == start);
    }
    assert(reached_in(step, instance, start, 0nat));
    assert forall|place: int| 0 <= place < after.held()
        implies comes_of_a_run(step, instance, renamings, #[trigger] after.state_at(place), 0) by {
        if place < before.held() {
            assert(after.state_at(place) == before.state_at(place));
            assert(comes_of_a_run(step, instance, renamings, before.state_at(place), 0));
        } else {
            assert(place == at);
            assert(reached_in(step, instance, start, 0nat));
            assert(canonical(step, renamings, start) == after.state_at(place));
        }
    }
}

/// With every start stored, the first level is what the search claims.
pub proof fn the_first_level<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    level_end: u32,
    depth: u64,
)
    requires
        depth == 0,
        level_end == store.held(),
        starts_stored(step, renamings, store, step.starts_at(instance), step.starts_at(instance).len() as int),
    ensures
        levels_hold(step, instance, renamings, store, 0, level_end),
        covers_to_depth(step, instance, renamings, store, depth, level_end),
{
    let starts = step.starts_at(instance);
    assert forall|state: S::State, moves: nat| moves <= depth && #[trigger] reached_in(step, instance, state, moves)
        implies exists|at: int| 0 <= at < level_end && #[trigger] store.state_at(at) == canonical(step, renamings, state) by {
        assert(moves == 0);
        let place = choose|place: int| 0 <= place < starts.len() && starts[place] == state;
        assert(is_stored(store, canonical(step, renamings, starts[place])));
    }
}

/// A search that has gone on from its last level holds the next.
pub proof fn the_next_level<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    level_start: u32,
    level_end: u32,
    next_end: u32,
)
    requires
        levels_hold(step, instance, renamings, store, level_start, level_end),
        next_end == store.held(),
        forall|at: int| level_start <= at < level_end
            ==> #[trigger] gone_on_from_index(step, instance, renamings, store, at),
    ensures
        levels_hold(step, instance, renamings, store, level_end, next_end),
{
    assert forall|at: int| 0 <= at < level_end
        implies #[trigger] gone_on_from_index(step, instance, renamings, store, at) by {
        if at >= level_start {
            assert(gone_on_from_index(step, instance, renamings, store, at));
        }
    }
}

/// And covers one move more.
pub proof fn coverage_goes_on<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    depth: u64,
    level_end: u32,
    next_depth: u64,
    next_end: u32,
)
    requires
        renamings_are_lawful(step, instance, renamings),
        covers_to_depth(step, instance, renamings, store, depth, level_end),
        levels_hold(step, instance, renamings, store, level_end, next_end),
        next_end == store.held(),
        next_depth <= depth + 1,
    ensures
        covers_to_depth(step, instance, renamings, store, next_depth, next_end),
{
    assert forall|state: S::State, moves: nat| moves <= next_depth && #[trigger] reached_in(step, instance, state, moves)
        implies exists|at: int| 0 <= at < next_end && #[trigger] store.state_at(at) == canonical(step, renamings, state) by {
        if moves <= depth {
            let at = choose|at: int| 0 <= at < level_end && #[trigger] store.state_at(at) == canonical(step, renamings, state);
            assert(store.state_at(at) == canonical(step, renamings, state));
        } else {
            let (earlier, one_move) = choose|earlier: S::State, one_move: S::Move| {
                &&& reached_in(step, instance, earlier, (moves - 1) as nat)
                &&& offers(step, instance, earlier, one_move)
                &&& #[trigger] step.gives(earlier, one_move, state)
            };
            assert((moves - 1) as nat <= depth);
            let at = choose|at: int| 0 <= at < level_end && #[trigger] store.state_at(at) == canonical(step, renamings, earlier);
            assert(gone_on_from_index(step, instance, renamings, store, at));
            one_more_move_is_stored(step, instance, renamings, store, earlier, one_move, state, at);
            let found = choose|found: int| 0 <= found < store.held() && #[trigger] store.state_at(found) == canonical(step, renamings, state);
            assert(store.state_at(found) == canonical(step, renamings, state));
        }
    }
}

/// Going on from every state of a level leaves what one state offers stored, or says what is not.
pub proof fn gone_on_by_these_moves<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    at: int,
    state: S::State,
    moves: Seq<S::Move>,
)
    requires
        step.decoded(store.state_at(at)) == Some(state),
        offers_all(step, instance, state, moves),
        forall|place: int| 0 <= place < moves.len()
            ==> gives_only_stored(step, renamings, store, state, #[trigger] moves[place]),
    ensures
        gone_on_from_index(step, instance, renamings, store, at),
{
    assert forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        implies gives_only_stored(step, renamings, store, state, one_move) by {
        assert(moves.contains(one_move));
        let place = choose|place: int| 0 <= place < moves.len() && moves[place] == one_move;
        assert(gives_only_stored(step, renamings, store, state, moves[place]));
    }
    assert forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        implies exists|one_move: S::Move| #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
            && gives_only_stored(step, renamings, store, state, one_move) by {
        let place = choose|place: int| 0 <= place < moves.len()
            && #[trigger] call_ensures(S::Move::clone, (&row.delivers,), moves[place]);
        assert(gives_only_stored(step, renamings, store, state, moves[place]));
    }
}

/// What the search stores from a state it claims, it can claim, one move further.
pub proof fn one_more_state<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    before: StateStore,
    after: StateStore,
    depth: int,
    level_end: int,
    index: int,
    state: S::State,
    one_move: S::Move,
    next: S::State,
    at: int,
)
    requires
        renamings_are_lawful(step, instance, renamings),
        after.keeps(before),
        0 <= index < level_end <= before.held(),
        0 <= at < after.held(),
        after.held() <= before.held() + 1,
        after.state_at(at) == canonical(step, renamings, next),
        after.held() > before.held() ==> at == before.held(),
        step.decoded(before.state_at(index)) == Some(state),
        offers(step, instance, state, one_move),
        step.gives(state, one_move, next),
        claims_only_runs(step, instance, renamings, before, depth, level_end),
        claims_only_runs(step, instance, renamings, before, depth + 1, before.held() as int),
    ensures
        claims_only_runs(step, instance, renamings, after, depth, level_end),
        claims_only_runs(step, instance, renamings, after, depth + 1, after.held() as int),
{
    assert(comes_of_a_run(step, instance, renamings, before.state_at(index), depth));
    one_more_move_is_a_run(step, instance, renamings, before.state_at(index), depth, state, one_move, next);
    claims_stay(step, instance, renamings, before, after, depth, level_end);
    assert forall|place: int| 0 <= place < after.held()
        implies comes_of_a_run(step, instance, renamings, #[trigger] after.state_at(place), depth + 1) by {
        if place < before.held() {
            assert(after.state_at(place) == before.state_at(place));
            assert(comes_of_a_run(step, instance, renamings, before.state_at(place), depth + 1));
        } else {
            assert(place == at);
        }
    }
}

/// The states a level's start is claimed for hold at the next level too.
pub proof fn claims_widen_to_all<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    depth: int,
    upto: int,
)
    requires
        claims_only_runs(step, instance, renamings, store, depth, upto),
        upto == store.held(),
    ensures
        claims_only_runs(step, instance, renamings, store, depth + 1, store.held() as int),
{
    claims_widen(step, instance, renamings, store, depth, upto);
}
@*/

/*@ } @*/
