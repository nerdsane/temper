//! What must eventually happen. A liveness rule is false when some real, fair run reaches a state where
//! the rule asks for something and from there on never gives it, and fair means what the one fairness
//! predicate says (S-VERIFY-04). No run counts that only a person or an agent could end: nobody has to
//! act, so a run may stop anywhere the kernel owes nothing.
//!
//! This searches with no renaming: the predicate follows each pending row by name around a cycle, and a
//! renamed state would change the name. It costs states, and that shows in the report's bounds.

use alloc::vec::Vec;

use temper_step::explore::{
    ExploreStep, Instance, PendingRow, Renaming, RuleAt, Taken, may_go_next, offered_moves, run_is_fair,
};
/*@ use temper_step::explore::is_fair; @*/

use super::replay::replay_taking;
/*@ use super::replay::is_real_run; @*/
use super::report::{Defect, Ending, NeverAnsweredRun};
use super::search::{Edge, Graph, LevelsEnd, SearchLimits, Searched, Shortcut, Walk};
use super::store::{filled, place_of, same_bytes};

/// S-VERIFY-04's search for one liveness rule, whose path has been replayed through the step.
pub fn search_liveness<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    rule: usize,
    limits: &SearchLimits,
) -> Searched<S::Move> {
    let mut walk = Walk::new(step, instance, Shortcut::None, limits, Some(Graph::default()), true);
    let ending = match walk.run_levels(None) {
        LevelsEnd::Exhausted => match never_answered(&walk, rule) {
            Ok(Some(run)) => Ending::NeverAnswered(run),
            Ok(None) => Ending::Exhausted,
            Err(defect) => Ending::CheckerDefect(defect),
        },
        end @ (LevelsEnd::Broken(_)
        | LevelsEnd::HitDepthBound
        | LevelsEnd::RanOutOfBudget(_)
        | LevelsEnd::AssignmentsPastBudget { .. }
        | LevelsEnd::Defect(_)) => walk.ending_of(end),
    };
    walk.into_searched(Some(rule), ending)
}

/// The rows of a stored state.
fn rows_of<S: ExploreStep>(walk: &Walk<'_, S>, index: u32) -> Result<Vec<PendingRow<S::Move>>, Defect> {
    let state = walk.decode(index)?;
    let mut rows = Vec::new();
    walk.step.pending(walk.instance, &state, &mut rows);
    Ok(rows)
}

fn is_set(flags: &[bool], index: u32) -> bool {
    flags.get(place_of(index)).copied().unwrap_or(false)
}

fn set(flags: &mut [bool], index: u32, value: bool) {
    if let Some(flag) = flags.get_mut(place_of(index)) {
        *flag = value;
    }
}

/// A word per stored state, read and written without a chance of a panic.
fn number_at(numbers: &[u32], index: u32) -> u32 {
    numbers.get(place_of(index)).copied().unwrap_or(0)
}

fn set_number(numbers: &mut [u32], index: u32, value: u32) {
    if let Some(number) = numbers.get_mut(place_of(index)) {
        *number = value;
    }
}

/// The states from which a run can stay unanswered, having asked, and how each was reached from a state
/// that asks. Each state's entry is the state before it, and a state that asks names none.
struct OpenRegion {
    open: Vec<bool>,
    came_from: Vec<Option<u32>>,
}

fn open_region<S: ExploreStep>(walk: &Walk<'_, S>, graph: &Graph, rule: usize) -> Result<OpenRegion, Defect> {
    let count = place_of(walk.store.len());
    let mut open = filled(false, count)?;
    let mut answered = filled(false, count)?;
    let mut came_from = filled(None, count)?;
    let mut queue = Vec::new();
    for index in 0..walk.store.len() {
        let state = walk.decode(index)?;
        match walk.step.rule_at(rule, &state) {
            RuleAt::Waiting => {
                set(&mut open, index, true);
                queue.push(index);
            }
            RuleAt::Answered => set(&mut answered, index, true),
            RuleAt::Holds | RuleAt::Broken => {}
        }
    }
    let mut next = 0;
    while let Some(index) = queue.get(next).copied() {
        next = next.saturating_add(1);
        for edge in graph.out_of(index) {
            if !is_set(&open, edge.target) && !is_set(&answered, edge.target) {
                set(&mut open, edge.target, true);
                if let Some(place) = came_from.get_mut(place_of(edge.target)) {
                    *place = Some(index);
                }
                queue.push(edge.target);
            }
        }
    }
    Ok(OpenRegion { open, came_from })
}

/// Tarjan's search for strongly connected parts, with a stack of its own, over the region's moves only.
/// Returns the first part in its order with a fair cycle through it.
fn first_fair_part<S: ExploreStep>(
    walk: &Walk<'_, S>,
    graph: &Graph,
    open: &[bool],
) -> Result<Option<Vec<u32>>, Defect> {
    let count = place_of(walk.store.len());
    let mut number = filled(0_u32, count)?;
    let mut lowest = filled(0_u32, count)?;
    let mut on_stack = filled(false, count)?;
    let mut stack = Vec::new();
    let mut next_number: u32 = 1;
    let mut frames: Vec<(u32, usize)> = Vec::new();
    for root in 0..walk.store.len() {
        if !is_set(open, root) || number_at(&number, root) != 0 {
            continue;
        }
        frames.push((root, 0));
        set_number(&mut number, root, next_number);
        set_number(&mut lowest, root, next_number);
        next_number = next_number.saturating_add(1);
        stack.push(root);
        set(&mut on_stack, root, true);
        while let Some((node, next_edge)) = frames.last_mut() {
            let node = *node;
            if let Some(edge) = graph.out_of(node).get(*next_edge) {
                *next_edge = next_edge.saturating_add(1);
                let target = edge.target;
                if !is_set(open, target) {
                    continue;
                }
                if number_at(&number, target) == 0 {
                    set_number(&mut number, target, next_number);
                    set_number(&mut lowest, target, next_number);
                    next_number = next_number.saturating_add(1);
                    stack.push(target);
                    set(&mut on_stack, target, true);
                    frames.push((target, 0));
                } else if is_set(&on_stack, target) {
                    let low = number_at(&lowest, node).min(number_at(&number, target));
                    set_number(&mut lowest, node, low);
                }
                continue;
            }
            frames.pop();
            if let Some((parent, _)) = frames.last() {
                let low = number_at(&lowest, *parent).min(number_at(&lowest, node));
                set_number(&mut lowest, *parent, low);
            }
            if number_at(&lowest, node) != number_at(&number, node) {
                continue;
            }
            let mut part = Vec::new();
            while let Some(member) = stack.pop() {
                set(&mut on_stack, member, false);
                part.push(member);
                if member == node {
                    break;
                }
            }
            let has_a_cycle = part.len() > 1 || graph.out_of(node).iter().any(|edge| edge.target == node);
            if has_a_cycle {
                let mut rows = Vec::new();
                for member in &part {
                    rows.push(rows_of(walk, *member)?);
                }
                if run_is_fair(&rows) {
                    return Ok(Some(part));
                }
            }
        }
    }
    Ok(None)
}

/// The edges of the shortest way from `from`, over at least one move, to a state that `reached` likes,
/// staying inside `within`.
fn way_to(graph: &Graph, within: &[bool], from: u32, reached: impl Fn(u32) -> bool) -> Option<Vec<Edge>> {
    let mut seen = filled(false, within.len()).ok()?;
    let mut queue: Vec<(u32, Option<usize>, Option<Edge>)> = alloc::vec![(from, None, None)];
    let mut next = 0;
    while let Some((at, _, _)) = queue.get(next).copied() {
        let this = next;
        next = next.saturating_add(1);
        for edge in graph.out_of(at) {
            if !is_set(within, edge.target) {
                continue;
            }
            if reached(edge.target) {
                let mut way = alloc::vec![*edge];
                let mut back = Some(this);
                while let Some((_, before, Some(step))) = back.and_then(|at| queue.get(at).copied()) {
                    way.push(step);
                    back = before;
                }
                way.reverse();
                return Some(way);
            }
            if !is_set(&seen, edge.target) {
                set(&mut seen, edge.target, true);
                queue.push((edge.target, Some(this), Some(*edge)));
            }
        }
    }
    None
}

/// The moves the given edges stand for, from `from`.
fn moves_along<S: ExploreStep>(walk: &Walk<'_, S>, from: u32, edges: &[Edge]) -> Result<Vec<S::Move>, Defect> {
    let mut moves = Vec::new();
    let mut offered = Vec::new();
    let mut at = from;
    for edge in edges {
        let state = walk.decode(at)?;
        offered_moves(walk.step, walk.instance, &state, &mut offered);
        let move_number = u64::try_from(moves.len()).unwrap_or(u64::MAX);
        let one_move = offered.get(place_of(edge.ordinal));
        moves.push(one_move.ok_or(Defect::DoesNotReplay { move_number })?.clone());
        at = edge.target;
    }
    Ok(moves)
}

/// A way round a fair part, back to `entry`, that leaves every row `entry` holds behind at some point.
fn fair_cycle<S: ExploreStep>(
    walk: &Walk<'_, S>,
    graph: &Graph,
    part: &[u32],
    entry: u32,
) -> Result<Vec<S::Move>, Defect> {
    let mut within = filled(false, place_of(walk.store.len()))?;
    for member in part {
        set(&mut within, *member, true);
    }
    let mut rows_at = Vec::new();
    for index in 0..walk.store.len() {
        rows_at.push(if is_set(&within, index) {
            rows_of(walk, index)?
        } else {
            Vec::new()
        });
    }
    let lacks = |row: &PendingRow<S::Move>, index: u32| {
        !rows_at
            .get(place_of(index))
            .is_some_and(|rows| may_go_next(rows).iter().any(|other| other.delivers == row.delivers))
    };
    let owed: Vec<&PendingRow<S::Move>> = rows_at
        .get(place_of(entry))
        .map_or(Vec::new(), |rows| may_go_next(rows));
    let mut cycle = Vec::new();
    let mut at = entry;
    let mut visited = alloc::vec![entry];
    for row in owed {
        if visited.iter().any(|state| lacks(row, *state)) {
            continue;
        }
        let way = way_to(graph, &within, at, |index| lacks(row, index)).ok_or(Defect::RunNotFair)?;
        cycle.extend(moves_along(walk, at, &way)?);
        visited.extend(way.iter().map(|edge| edge.target));
        at = way.last().map_or(at, |edge| edge.target);
    }
    if at != entry || cycle.is_empty() {
        let way = way_to(graph, &within, at, |index| index == entry).ok_or(Defect::CycleDoesNotClose)?;
        cycle.extend(moves_along(walk, at, &way)?);
    }
    Ok(cycle)
}

/// The moves from a start state to a state of the region: down the search's own tree to a state that
/// asks, and from there along the way the region was found.
fn run_to<S: ExploreStep>(
    walk: &Walk<'_, S>,
    graph: &Graph,
    region: &OpenRegion,
    entry: u32,
) -> Result<(usize, Vec<S::Move>), Defect> {
    let mut in_region = alloc::vec![entry];
    let mut at = entry;
    while let Some(before) = region.came_from.get(place_of(at)).copied().flatten() {
        in_region.push(before);
        at = before;
    }
    let asks = at;
    let mut chain = alloc::vec![asks];
    loop {
        let (parent, _) = walk.store.came_from(at).ok_or(Defect::StateNotStored)?;
        if parent == at {
            break;
        }
        chain.push(parent);
        at = parent;
    }
    let (_, start_ordinal) = walk.store.came_from(at).ok_or(Defect::StateNotStored)?;
    chain.reverse();
    let mut moves = Vec::new();
    let mut offered = Vec::new();
    for (from, to) in chain.iter().zip(chain.iter().skip(1)) {
        let (_, ordinal) = walk.store.came_from(*to).ok_or(Defect::StateNotStored)?;
        offered_moves(walk.step, walk.instance, &walk.decode(*from)?, &mut offered);
        let move_number = u64::try_from(moves.len()).unwrap_or(u64::MAX);
        let one_move = offered.get(place_of(ordinal));
        moves.push(one_move.ok_or(Defect::DoesNotReplay { move_number })?.clone());
    }
    in_region.reverse();
    for (from, to) in in_region.iter().zip(in_region.iter().skip(1)) {
        let edge = graph.out_of(*from).iter().find(|edge| edge.target == *to);
        let edge = edge.ok_or(Defect::StateNotStored)?;
        moves.extend(moves_along(walk, *from, core::slice::from_ref(edge))?);
    }
    Ok((place_of(start_ordinal), moves))
}

/// The real, fair run that never answers the rule, if there is one. It has replayed before it is returned,
/// and on that replay the rule asked and never was answered, and the run was fair by the predicate.
fn never_answered<S: ExploreStep>(
    walk: &Walk<'_, S>,
    rule: usize,
) -> Result<Option<NeverAnsweredRun<S::Move>>, Defect> {
    let Some(graph) = &walk.graph else {
        return Err(Defect::StateNotStored);
    };
    let region = open_region(walk, graph, rule)?;
    let mut stops_here = None;
    for index in 0..walk.store.len() {
        if is_set(&region.open, index) && run_is_fair(core::slice::from_ref(&rows_of(walk, index)?)) {
            stops_here = Some(index);
            break;
        }
    }
    let (entry, cycle) = match stops_here {
        Some(index) => (index, Vec::new()),
        None => {
            let Some(part) = first_fair_part(walk, graph, &region.open)? else {
                return Ok(None);
            };
            let Some(entry) = part.iter().min().copied() else {
                return Ok(None);
            };
            (entry, fair_cycle(walk, graph, &part, entry)?)
        }
    };
    let (start_at, to_cycle) = run_to(walk, graph, &region, entry)?;
    let mut taken = Taken::none_of(walk.facts.branches.len());
    let start = run_that_never_answers(walk.step, walk.instance, rule, start_at, &to_cycle, &cycle, &mut taken)?;
    Ok(Some(NeverAnsweredRun {
        start: walk.plain_bytes(&start),
        to_cycle,
        cycle,
    }))
}

/*@ verus! { @*/

/*@
/// Of these states in order, the last that says anything of the rule asks for what it has not given.
pub open spec fn left_waiting<S: ExploreStep>(step: S, rule: usize, states: Seq<S::State>) -> bool
    decreases states.len(),
{
    states.len() > 0 && match step.says_of(rule, states.last()) {
        RuleAt::Waiting => true,
        RuleAt::Answered => false,
        RuleAt::Holds | RuleAt::Broken => left_waiting(step, rule, states.drop_last()),
    }
}

/// What the explorer says when it reports a liveness rule false: this run starts where a run may start, every move
/// of it is real, the rule has asked and not been answered where it reaches the cycle, nothing round the cycle
/// answers it, the cycle comes back to the state it left, and by the one fairness predicate nothing is owed
/// throughout it (C-12's "every bug it reports is a real run", S-VERIFY-04). An empty cycle is a run that stops
/// there, with nothing owed. It holds whatever the search did to find the run, and of any step function.
pub open spec fn is_a_liveness_bug<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    start: S::State,
    to_cycle: Seq<S::Move>,
    cycle: Seq<S::Move>,
) -> bool {
    &&& step.starts_at(instance).contains(start)
    &&& exists|before: Seq<S::State>, round: Seq<S::State>, rows: Seq<Vec<PendingRow<S::Move>>>|
        #[trigger] never_answers_along(step, instance, rule, start, to_cycle, cycle, before, round, rows)
}

/// These are the states the run goes through to the cycle and round it, and the rows of each state of the cycle.
pub open spec fn never_answers_along<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    start: S::State,
    to_cycle: Seq<S::Move>,
    cycle: Seq<S::Move>,
    before: Seq<S::State>,
    round: Seq<S::State>,
    rows: Seq<Vec<PendingRow<S::Move>>>,
) -> bool {
    let entry = if before.len() == 0 { start } else { before.last() };
    &&& is_real_run(step, instance, start, to_cycle, before)
    &&& is_real_run(step, instance, entry, cycle, round)
    &&& left_waiting(step, rule, seq![start] + before)
    &&& forall|at: int| 0 <= at < round.len() ==> step.says_of(rule, #[trigger] round[at]) != RuleAt::Answered
    &&& round.len() > 0 ==> exists|renaming: Renaming, slots: nat| {
        &&& #[trigger] renaming.renames_nothing(slots)
        &&& step.encoded(round.last(), renaming) == step.encoded(entry, renaming)
    }
    &&& rows.len() == round.len() + 1
    &&& rows[0]@ == step.pending_at(instance, entry)
    &&& forall|at: int| 0 <= at < round.len() ==> (#[trigger] rows[at + 1])@ == step.pending_at(instance, round[at])
    &&& is_fair(rows)
}
@*/

/// The start of a run the explorer may report as never answering this rule: the start state at this place, which
/// has to be one, and the moves replayed through the step and held to all that the report claims of them.
pub(super) fn run_that_never_answers<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    rule: usize,
    start_at: usize,
    to_cycle: &[S::Move],
    cycle: &[S::Move],
    taken: &mut Taken,
) -> Result<S::State, Defect> /*@ named start @*/
/*@
    ensures
        start matches Ok(start) ==> is_a_liveness_bug(*step, *instance, rule, start, to_cycle@, cycle@),
@*/
{
    let mut starts = step.start(instance);
    if start_at >= starts.len() {
        return Err(Defect::StateNotStored);
    }
    let start = starts.swap_remove(start_at);
    let before = replay_taking(step, instance, &start, to_cycle, taken)?;
    let entry = match before.last() {
        Some(last) => last,
        None => &start,
    };
    let round = replay_taking(step, instance, entry, cycle, taken)?;

    let mut waiting = waits_after(false, step.rule_at(rule, &start));
    /*@
    proof {
        let first = seq![start] + before@.take(0);
        assert(first.last() == start);
        assert(first.drop_last() =~= Seq::<S::State>::empty());
        assert(!left_waiting(*step, rule, first.drop_last()));
    }
    @*/
    for state in /*@ it: @*/ before.iter()
    /*@
        invariant
            waiting == left_waiting(*step, rule, seq![start] + before@.take(it.index@ as int)),
    @*/
    {
        /*@ let ghost so_far = seq![start] + before@.take(it.index@ as int); @*/
        waiting = waits_after(waiting, step.rule_at(rule, state));
        /*@
        proof {
            let now = seq![start] + before@.take(it.index@ + 1);
            assert(now.drop_last() =~= so_far);
            assert(now.last() == *state);
        }
        @*/
    }
    /*@ proof { assert(before@.take(before@.len() as int) =~= before@); } @*/
    if !waiting {
        return Err(Defect::RuleNotWaiting);
    }
    for state in /*@ it: @*/ round.iter()
    /*@
        invariant
            forall|at: int| 0 <= at < it.index@ ==> step.says_of(rule, #[trigger] round@[at]) != RuleAt::Answered,
    @*/
    {
        /*@ proof { assert(round@[it.index@ as int] == *state); } @*/
        if let RuleAt::Answered = step.rule_at(rule, state) {
            return Err(Defect::RuleNotWaiting);
        }
    }

    let renaming = Renaming::identity(instance.slot_count());
    if let Some(last) = round.last() {
        let mut bytes_of_last = Vec::new();
        step.encode(last, &renaming, &mut bytes_of_last);
        let mut bytes_of_entry = Vec::new();
        step.encode(entry, &renaming, &mut bytes_of_entry);
        if !same_bytes(bytes_of_last.as_slice(), bytes_of_entry.as_slice()) {
            return Err(Defect::CycleDoesNotClose);
        }
        /*@
        proof {
            assert(bytes_of_last@ =~= step.encoded(*last, renaming));
            assert(bytes_of_entry@ =~= step.encoded(*entry, renaming));
            assert(step.encoded(round@.last(), renaming) == step.encoded(*entry, renaming));
        }
        @*/
    }

    let mut rows: Vec<Vec<PendingRow<S::Move>>> = Vec::new();
    let mut at_entry = Vec::new();
    step.pending(instance, entry, &mut at_entry);
    /*@ proof { assert(at_entry@ =~= step.pending_at(*instance, *entry)); } @*/
    rows.push(at_entry);
    for state in /*@ it: @*/ round.iter()
    /*@
        invariant
            rows@.len() == it.index@ + 1,
            rows@[0]@ == step.pending_at(*instance, *entry),
            forall|at: int| 0 <= at < it.index@ ==> (#[trigger] rows@[at + 1])@ == step.pending_at(*instance, round@[at]),
    @*/
    {
        let mut at_state = Vec::new();
        step.pending(instance, state, &mut at_state);
        /*@
        proof {
            assert(at_state@ =~= step.pending_at(*instance, *state));
            assert(round@[it.index@ as int] == *state);
        }
        @*/
        rows.push(at_state);
    }
    if !run_is_fair(rows.as_slice()) {
        return Err(Defect::RunNotFair);
    }
    /*@
    proof {
        assert(never_answers_along(*step, *instance, rule, start, to_cycle@, cycle@, before@, round@, rows@));
    }
    @*/
    Ok(start)
}

/// Is a liveness rule waiting, if it was or not before this state said this of it?
fn waits_after(before: bool, says: RuleAt) -> bool /*@ named after @*/
/*@
    ensures
        after == match says {
            RuleAt::Waiting => true,
            RuleAt::Answered => false,
            RuleAt::Holds | RuleAt::Broken => before,
        },
@*/
{
    match says {
        RuleAt::Waiting => true,
        RuleAt::Answered => false,
        RuleAt::Holds | RuleAt::Broken => before,
    }
}

/*@ } @*/
