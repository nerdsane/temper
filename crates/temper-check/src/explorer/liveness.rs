//! What must eventually happen. A liveness rule is false when some real, fair run reaches a state where
//! the rule asks for something and from there on never gives it, and fair means what the one fairness
//! predicate says (S-VERIFY-04). No run counts that only a person or an agent could end: nobody has to
//! act, so a run may stop anywhere the kernel owes nothing.
//!
//! This searches with no renaming: the predicate follows each pending row by name around a cycle, and a
//! renamed state would change the name. It costs states, and that shows in the report's bounds.

/*@ use alloc::string::String; @*/
use alloc::vec::Vec;

use temper_step::explore::{
    ExploreStep, Instance, PendingRow, Renaming, RuleAt, Taken, may_go_next, offered_moves, run_is_fair,
};
/*@ use temper_step::explore::{delivered_by_none, delivered_by_one, is_fair, may_go, offers, stays_not_owed, stays_owed}; @*/
/*@ use super::coverage::*; @*/

use super::replay::replay_taking;
/*@ use super::replay::{is_among, is_real_run}; @*/
use super::report::{Defect, Ending, NeverAnsweredRun};
use super::search::{Edge, Graph, LevelsEnd, SearchLimits, Searched, Setting, Shortcut, Walk};
/*@ use super::search::{ending_is_so, report_is_so, report_names_its_bounds}; @*/
use super::store::{filled, place_of, same_bytes};
/*@ use super::store::StateStore; @*/

/*@ data { @*/

/// What a search of a whole region found.
pub(super) enum Found<M> {
    /// A run that may never answer, from the start state at this place, to check.
    Run {
        start_at: usize,
        to_cycle: Vec<M>,
        cycle: Vec<M>,
    },
    /// No run, by the states of this region, and these parts of it, in the order the search closed them.
    NoRun { open: Vec<bool>, parts: Vec<Vec<u32>> },
}

/*@ } @*/

/*@ verus! { @*/

/// What finds a run in a region. Nothing here promises anything, so no proof rests on it: what the proofs below say
/// holds whatever this answers, since they check what it says.
pub(super) trait FindsRuns<S: ExploreStep> {
    fn find_for(&self, walk: &Walk<'_, S>, rule: usize) -> Result<Found<S::Move>, Defect>;
}

/*@ } @*/

/// Finds a run by a search over the graph of what was stored.
struct OverTheGraph;

impl<S: ExploreStep> FindsRuns<S> for OverTheGraph {
    fn find_for(&self, walk: &Walk<'_, S>, rule: usize) -> Result<Found<S::Move>, Defect> {
        never_answered(walk, rule)
    }
}

/// S-VERIFY-04's search for one liveness rule, whose path has been replayed through the step.
pub fn search_liveness<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    rule: usize,
    limits: &SearchLimits,
) -> Searched<S::Move> {
    liveness_with(
        step,
        instance,
        rule,
        Setting::of(step, instance, Shortcut::None),
        limits,
        &OverTheGraph,
    )
}

/// The rows of a stored state.
fn rows_of<S: ExploreStep>(walk: &Walk<'_, S>, index: u32) -> Result<Vec<PendingRow<S::Move>>, Defect> {
    let state = walk.decode(index)?;
    let mut rows = Vec::new();
    walk.step.pending(walk.instance, &state, &mut rows);
    Ok(rows)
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
    closed: &mut Vec<Vec<u32>>,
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
            closed.push(part);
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

/// The run that never answers the rule, if there is one, or what says there is none. Whichever it is, what it says is
/// checked before it counts: a run replays and shows the rule asked and never was answered, fairly, and no run shows
/// by its region and its parts.
fn never_answered<S: ExploreStep>(walk: &Walk<'_, S>, rule: usize) -> Result<Found<S::Move>, Defect> {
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
            let mut parts = Vec::new();
            let Some(part) = first_fair_part(walk, graph, &region.open, &mut parts)? else {
                return Ok(Found::NoRun {
                    open: region.open,
                    parts,
                });
            };
            let Some(entry) = part.iter().min().copied() else {
                return Err(Defect::StateNotStored);
            };
            (entry, fair_cycle(walk, graph, &part, entry)?)
        }
    };
    let (start_at, to_cycle) = run_to(walk, graph, &region, entry)?;
    Ok(Found::Run {
        start_at,
        to_cycle,
        cycle,
    })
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

/*@
/// What a step has to keep for a search that finds no run to say it has missed none: moves compare as what they are,
/// and a state's bytes with no renaming read back as that state. No proof here shows a step keeps them, and
/// `docs/TRUSTED-BASE.md` names them.
pub open spec fn moves_and_bytes_are_as_they_are<S: ExploreStep>(step: S) -> bool {
    &&& forall|one: S::Move, other: S::Move, said: bool| #[trigger] call_ensures(S::Move::eq, (&one, &other), said)
        ==> said == (one == other)
    &&& forall|state: S::State, renaming: Renaming, slots: nat|
        #[trigger] renaming.renames_nothing(slots) && #[trigger] step.encoded(state, renaming) == step.encoded(state, renaming)
        ==> step.decoded(step.encoded(state, renaming)) == Some(state)
}

/// These moves are a run that never answers this rule, from some start state.
pub open spec fn never_answers_from_some_start<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    to_cycle: Seq<S::Move>,
    cycle: Seq<S::Move>,
) -> bool {
    exists|start: S::State| is_a_liveness_bug(step, instance, rule, start, to_cycle, cycle)
}

/// No real, fair run leaves this rule asked and never answered.
pub open spec fn no_run_never_answers<S: ExploreStep>(step: S, instance: Instance<S::Value>, rule: usize) -> bool {
    forall|start: S::State, to_cycle: Seq<S::Move>, cycle: Seq<S::Move>|
        !#[trigger] is_a_liveness_bug(step, instance, rule, start, to_cycle, cycle)
}

/// What a liveness search's report says: all that any search's does, that a run it reports is one, and that when it
/// reports none, of a step that promises what it should, there is none.
pub open spec fn liveness_report_is_so<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    actions: Seq<String>,
    branches: Seq<String>,
    limits: SearchLimits,
    rule: usize,
    searched: Searched<S::Move>,
) -> bool {
    &&& report_is_so(step, instance, renamings, actions, branches, limits, Some(rule), searched)
    &&& searched.report.ending matches Ending::NeverAnswered(run)
        ==> never_answers_from_some_start(step, instance, rule, run.to_cycle@, run.cycle@)
    &&& searched.report.ending is Exhausted
        && renamings_are_lawful(step, instance, renamings)
        && moves_and_bytes_are_as_they_are(step)
        ==> no_run_never_answers(step, instance, rule)
}

/// Of the first of these states: each reads, what the region holds of it is what the rule says of it, and a state in
/// the region owes something, so that no run can stop there.
spec fn region_reads<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    store: StateStore,
    open: Seq<bool>,
    answered: Seq<bool>,
    upto: int,
) -> bool {
    forall|at: int| 0 <= at < upto ==> match step.decoded(#[trigger] store.state_at(at)) {
        Some(state) => {
            &&& step.says_of(rule, state) == RuleAt::Waiting ==> open[at]
            &&& answered[at] == (step.says_of(rule, state) == RuleAt::Answered)
            &&& open[at] ==> exists|row: PendingRow<S::Move>| #[trigger] step.pending_at(instance, state).contains(row)
                && may_go(step.pending_at(instance, state), row)
        },
        None => false,
    }
}

/// What each state's part is, by number, and past any number for a state that is in none.
spec fn numbers_of(part_of: Seq<Option<u32>>) -> Seq<u32> {
    Seq::new(part_of.len(), |at: int| match part_of[at] {
        Some(number) => number,
        None => u32::MAX,
    })
}

/// What each state's part is holds it.
spec fn parts_hold(parts: Seq<Vec<u32>>, part_of: Seq<u32>, upto: int) -> bool {
    forall|at: int| 0 <= at < part_of.len() && #[trigger] part_of[at] != u32::MAX ==> {
        &&& part_of[at] < upto
        &&& parts[part_of[at] as int]@.contains(at as u32)
    }
}

/// Every move out of the region stays in it or answers, and goes no further on in the parts' order, so that a way
/// back round to where it started stays in one part.
spec fn ways_stay(graph: Graph, open: Seq<bool>, answered: Seq<bool>, part_of: Seq<u32>, upto: int) -> bool {
    forall|at: int| 0 <= at < upto && #[trigger] open[at] ==> {
        &&& part_of[at] != u32::MAX
        &&& forall|place: int| #[trigger] graph.goes_from(at, place) ==> way_stays(graph, open, answered, part_of, at, place)
    }
}

spec fn way_stays(graph: Graph, open: Seq<bool>, answered: Seq<bool>, part_of: Seq<u32>, at: int, place: int) -> bool {
    let target = graph.way_target(place) as int;
    &&& 0 <= target < open.len()
    &&& if open[target] { part_of[target] <= part_of[at] } else { answered[target] }
}

/// These are the pending rows of these stored states.
spec fn rows_of_part<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    store: StateStore,
    part: Seq<u32>,
    rows: Seq<Vec<PendingRow<S::Move>>>,
) -> bool {
    &&& rows.len() == part.len()
    &&& forall|at: int| 0 <= at < part.len() ==> #[trigger] rows_of_member(step, instance, store, part[at], rows[at])
}

/// These are the pending rows of this stored state.
spec fn rows_of_member<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    store: StateStore,
    member: u32,
    rows: Vec<PendingRow<S::Move>>,
) -> bool {
    match step.decoded(store.state_at(member as int)) {
        Some(state) => rows@ == step.pending_at(instance, state),
        None => false,
    }
}

/// A way round is in this part.
spec fn goes_round(graph: Graph, part: Seq<u32>) -> bool {
    ||| part.len() > 1
    ||| part.len() == 1 && exists|place: int| #[trigger] graph.goes_from(part[0] as int, place) && graph.way_target(place) == part[0]
}

/// A row stays owed all round this part.
spec fn owes_all_round<S: ExploreStep>(step: S, instance: Instance<S::Value>, store: StateStore, part: Seq<u32>) -> bool {
    exists|rows: Seq<Vec<PendingRow<S::Move>>>, row: PendingRow<S::Move>|
        #[trigger] rows_of_part(step, instance, store, part, rows) && #[trigger] stays_owed(row, rows)
}

/// All that says a search has missed no run.
spec fn region_shows<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    store: StateStore,
    graph: Graph,
    renamings: Seq<Renaming>,
    open: Seq<bool>,
    answered: Seq<bool>,
    part_of: Seq<u32>,
    parts: Seq<Vec<u32>>,
) -> bool {
    let held = store.held() as int;
    &&& store.held() <= u32::MAX
    &&& renamings_are_lawful(step, instance, renamings)
    &&& moves_and_bytes_are_as_they_are(step)
    &&& covers_all(step, instance, renamings, store)
    &&& renamings.len() == 1
    &&& exists|slots: nat| renamings[0].renames_nothing(slots)
    &&& graph.holds_all_of(step, instance, renamings, store, held)
    &&& open.len() == held
    &&& answered.len() == held
    &&& part_of.len() == held
    &&& region_reads(step, instance, rule, store, open, answered, held)
    &&& parts_hold(parts, part_of, parts.len() as int)
    &&& ways_stay(graph, open, answered, part_of, held)
    &&& forall|one: int| 0 <= one < parts.len() && #[trigger] goes_round(graph, parts[one]@)
        ==> owes_all_round(step, instance, store, parts[one]@)
}

/// These states come one from another by these moves, each offered.
spec fn is_chain<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    states: Seq<S::State>,
    moves: Seq<S::Move>,
) -> bool {
    &&& states.len() == moves.len() + 1
    &&& forall|at: int| 0 <= at < moves.len() ==> {
        &&& offers(step, instance, states[at], #[trigger] moves[at])
        &&& step.gives(states[at], moves[at], states[at + 1])
    }
}

/// A state's bytes read back as that state.
proof fn reads_its_bytes<S: ExploreStep>(step: S, renamings: Seq<Renaming>, state: S::State)
    requires
        moves_and_bytes_are_as_they_are(step),
        renamings.len() == 1,
        exists|slots: nat| renamings[0].renames_nothing(slots),
    ensures
        step.decoded(canonical(step, renamings, state)) == Some(state),
{
    let slots = choose|slots: nat| renamings[0].renames_nothing(slots);
    assert(canonical(step, renamings, state) == step.encoded(state, renamings[0]));
    assert(step.encoded(state, renamings[0]) == step.encoded(state, renamings[0]));
}

/// A real run is a chain, and what it passes through is what it offers.
proof fn real_run_is_a_chain<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    start: S::State,
    moves: Seq<S::Move>,
    states: Seq<S::State>,
)
    requires
        moves_and_bytes_are_as_they_are(step),
        is_real_run(step, instance, start, moves, states),
    ensures
        is_chain(step, instance, seq![start] + states, moves),
{
    let all = seq![start] + states;
    assert forall|at: int| 0 <= at < moves.len() implies {
        &&& offers(step, instance, all[at], #[trigger] moves[at])
        &&& step.gives(all[at], moves[at], all[at + 1])
    } by {
        let before = if at == 0 { start } else { states[at - 1] };
        assert(all[at] == before);
        assert(all[at + 1] == states[at]);
        assert(step.gives(before, moves[at], states[at]));
        assert(is_among(step, instance, before, moves[at]));
        let offered = choose|offered: S::Move| {
            &&& offers(step, instance, before, offered)
            &&& #[trigger] call_ensures(S::Move::eq, (&offered, &moves[at]), true)
        };
        assert(offered == moves[at]);
    }
}

/// What a chain from a start state passes through is stored.
proof fn chain_is_stored<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    renamings: Seq<Renaming>,
    store: StateStore,
    states: Seq<S::State>,
    moves: Seq<S::Move>,
    at: int,
)
    requires
        covers_all(step, instance, renamings, store),
        is_chain(step, instance, states, moves),
        step.starts_at(instance).contains(states[0]),
        0 <= at < states.len(),
    ensures
        reached_in(step, instance, states[at], at as nat),
        is_stored(store, canonical(step, renamings, states[at])),
    decreases at,
{
    if at == 0 {
        a_start_is_reached(step, instance, states[0]);
    } else {
        chain_is_stored(step, instance, renamings, store, states, moves, at - 1);
        assert(offers(step, instance, states[at - 1], moves[at - 1]));
        assert(states[(at - 1) + 1] == states[at]);
        one_more_is_reached(step, instance, states[at - 1], (at - 1) as nat, moves[at - 1], states[at]);
        assert(((at - 1) as nat + 1) as nat == at as nat);
    }
    what_is_reached_is_stored(step, instance, renamings, store, states[at], at as nat);
}

/// A move from a state of the region that does not answer stays in the region, and no further on in its parts.
proof fn one_way_on<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    store: StateStore,
    graph: Graph,
    renamings: Seq<Renaming>,
    open: Seq<bool>,
    answered: Seq<bool>,
    part_of: Seq<u32>,
    parts: Seq<Vec<u32>>,
    at: int,
    state: S::State,
    one_move: S::Move,
    next: S::State,
) -> (target: int)
    requires
        region_shows(step, instance, rule, store, graph, renamings, open, answered, part_of, parts),
        0 <= at < store.held(),
        store.state_at(at) == canonical(step, renamings, state),
        open[at],
        offers(step, instance, state, one_move),
        step.gives(state, one_move, next),
        step.says_of(rule, next) != RuleAt::Answered,
    ensures
        0 <= target < store.held(),
        store.state_at(target) == canonical(step, renamings, next),
        open[target],
        part_of[target] <= part_of[at],
        exists|place: int| #[trigger] graph.goes_from(at, place) && graph.way_target(place) as int == target,
{
    reads_its_bytes(step, renamings, state);
    reads_its_bytes(step, renamings, next);
    let held = store.held() as int;
    let place = graph.way_on(step, instance, renamings, store, held, at, state, one_move, next);
    let target = graph.way_target(place) as int;
    assert(way_stays(graph, open, answered, part_of, at, place));
    assert(step.decoded(store.state_at(target)) == Some(next));
    assert(answered[target] == (step.says_of(rule, next) == RuleAt::Answered));
    target
}

/// The state a run left waiting at is in the region.
proof fn left_waiting_is_open<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    store: StateStore,
    graph: Graph,
    renamings: Seq<Renaming>,
    open: Seq<bool>,
    answered: Seq<bool>,
    part_of: Seq<u32>,
    parts: Seq<Vec<u32>>,
    states: Seq<S::State>,
    moves: Seq<S::Move>,
) -> (at: int)
    requires
        region_shows(step, instance, rule, store, graph, renamings, open, answered, part_of, parts),
        is_chain(step, instance, states, moves),
        step.starts_at(instance).contains(states[0]),
        left_waiting(step, rule, states),
    ensures
        0 <= at < store.held(),
        store.state_at(at) == canonical(step, renamings, states.last()),
        open[at],
    decreases states.len(),
{
    let last = states.last();
    reads_its_bytes(step, renamings, last);
    chain_is_stored(step, instance, renamings, store, states, moves, states.len() - 1);
    match step.says_of(rule, last) {
        RuleAt::Waiting => {
            let at = choose|at: int| 0 <= at < store.held() && #[trigger] store.state_at(at) == canonical(step, renamings, last);
            assert(step.decoded(store.state_at(at)) == Some(last));
            at
        },
        RuleAt::Answered => {
            assert(false);
            0
        },
        RuleAt::Holds | RuleAt::Broken => {
            let (earlier, gone) = (states.drop_last(), moves.drop_last());
            assert(left_waiting(step, rule, earlier));
            assert(earlier.len() > 0);
            assert(earlier[0] == states[0]);
            assert forall|one: int| 0 <= one < gone.len() implies {
                &&& offers(step, instance, earlier[one], #[trigger] gone[one])
                &&& step.gives(earlier[one], gone[one], earlier[one + 1])
            } by {
                assert(gone[one] == moves[one]);
                assert(offers(step, instance, states[one], moves[one]));
            }
            let before = left_waiting_is_open(step, instance, rule, store, graph, renamings, open, answered, part_of, parts, earlier, gone);
            let k = moves.len() - 1;
            assert(offers(step, instance, states[k], moves[k]));
            assert(states[k + 1] == last);
            assert(earlier.last() == states[k]);
            one_way_on(step, instance, rule, store, graph, renamings, open, answered, part_of, parts, before, states[k], moves[k], last)
        },
    }
}

/// The stored states one way round a cycle passes through, from this one, as far as this. The first is where it
/// starts, each comes by a move out of the one before, all are in the region and none is further on in its parts.
proof fn way_round<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    store: StateStore,
    graph: Graph,
    renamings: Seq<Renaming>,
    open: Seq<bool>,
    answered: Seq<bool>,
    part_of: Seq<u32>,
    parts: Seq<Vec<u32>>,
    states: Seq<S::State>,
    moves: Seq<S::Move>,
    from: int,
    upto: int,
) -> (way: Seq<int>)
    requires
        region_shows(step, instance, rule, store, graph, renamings, open, answered, part_of, parts),
        is_chain(step, instance, states, moves),
        forall|one: int| 0 < one < states.len() ==> step.says_of(rule, #[trigger] states[one]) != RuleAt::Answered,
        0 <= from < store.held(),
        store.state_at(from) == canonical(step, renamings, states[0]),
        open[from],
        0 <= upto < states.len(),
    ensures
        way.len() == upto + 1,
        way[0] == from,
        forall|one: int| 0 <= one < way.len() ==> {
            &&& 0 <= #[trigger] way[one] < store.held()
            &&& store.state_at(way[one]) == canonical(step, renamings, states[one])
            &&& open[way[one]]
            &&& part_of[way[one]] <= part_of[from]
        },
        forall|one: int| 0 <= one < way.len() - 1 ==> part_of[#[trigger] way[one + 1]] <= part_of[way[one]],
        upto > 0 ==> exists|place: int| #[trigger] graph.goes_from(from, place) && graph.way_target(place) as int == way[1],
    decreases upto,
{
    if upto == 0 {
        seq![from]
    } else {
        let before = way_round(step, instance, rule, store, graph, renamings, open, answered, part_of, parts, states, moves, from, upto - 1);
        let k = upto - 1;
        assert(offers(step, instance, states[k], moves[k]));
        let target = one_way_on(step, instance, rule, store, graph, renamings, open, answered, part_of, parts, before[k], states[k], moves[k], states[k + 1]);
        let way = before.push(target);
        assert(way[upto] == target);
        assert forall|one: int| 0 <= one < way.len() implies {
            &&& 0 <= #[trigger] way[one] < store.held()
            &&& store.state_at(way[one]) == canonical(step, renamings, states[one])
            &&& open[way[one]]
            &&& part_of[way[one]] <= part_of[from]
        } by {
            if one < upto {
                assert(way[one] == before[one]);
            } else {
                assert(way[one] == target);
                assert(part_of[before[k]] <= part_of[from]);
            }
        }
        assert forall|one: int| 0 <= one < way.len() - 1 implies part_of[#[trigger] way[one + 1]] <= part_of[way[one]] by {
            if one + 1 < upto {
                assert(way[one + 1] == before[one + 1]);
                assert(way[one] == before[one]);
            } else {
                assert(way[one] == before[k]);
            }
        }
        if upto > 1 {
            assert(way[1] == before[1]);
        } else {
            assert(before[0] == from);
        }
        way
    }
}

/// All a way's states from one point on have the part of the last, if the first has too.
proof fn way_stays_in_its_part(part_of: Seq<u32>, way: Seq<int>, at: int, upto: int)
    requires
        way.len() >= 1,
        forall|one: int| 0 <= one < way.len() - 1 ==> part_of[#[trigger] way[one + 1]] <= part_of[way[one]],
        part_of[way[0]] == part_of[way.last()],
        0 <= at <= upto < way.len(),
    ensures
        part_of[way[upto]] <= part_of[way[at]],
    decreases upto - at,
{
    if at < upto {
        way_stays_in_its_part(part_of, way, at, upto - 1);
        assert(part_of[way[(upto - 1) + 1]] <= part_of[way[upto - 1]]);
    }
}

proof fn way_is_one_part(part_of: Seq<u32>, way: Seq<int>, at: int)
    requires
        way.len() >= 1,
        forall|one: int| 0 <= one < way.len() - 1 ==> part_of[#[trigger] way[one + 1]] <= part_of[way[one]],
        part_of[way[0]] == part_of[way.last()],
        0 <= at < way.len(),
    ensures
        part_of[way[at]] == part_of[way[0]],
{
    way_stays_in_its_part(part_of, way, 0, at);
    way_stays_in_its_part(part_of, way, at, way.len() - 1);
}

/// Each state of a part owed a row all round it has an allowed row that delivers what that row does.
proof fn owed_at_each_member<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    store: StateStore,
    part: Seq<u32>,
    rows: Seq<Vec<PendingRow<S::Move>>>,
    row: PendingRow<S::Move>,
    member: u32,
    state: S::State,
) -> (other: PendingRow<S::Move>)
    requires
        moves_and_bytes_are_as_they_are(step),
        rows_of_part(step, instance, store, part, rows),
        stays_owed(row, rows),
        part.contains(member),
        step.decoded(store.state_at(member as int)) == Some(state),
    ensures
        step.pending_at(instance, state).contains(other),
        may_go(step.pending_at(instance, state), other),
        other.delivers == row.delivers,
{
    let at = choose|at: int| 0 <= at < part.len() && part[at] == member;
    assert(rows_of_member(step, instance, store, part[at], rows[at]));
    assert(rows[at]@ == step.pending_at(instance, state));
    if at == 0 {
        row
    } else {
        assert(delivered_by_one(row, rows[at]));
        let other = choose|other: PendingRow<S::Move>| {
            &&& #[trigger] rows[at]@.contains(other)
            &&& may_go(rows[at]@, other)
            &&& call_ensures(S::Move::eq, (&other.delivers, &row.delivers), true)
        };
        other
    }
}

/// So no way round is fair: it would have to stop owing a row that stays owed all round the part that holds it.
proof fn no_way_round_is_fair<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    store: StateStore,
    graph: Graph,
    renamings: Seq<Renaming>,
    open: Seq<bool>,
    answered: Seq<bool>,
    part_of: Seq<u32>,
    parts: Seq<Vec<u32>>,
    entry: S::State,
    round: Seq<S::State>,
    rows: Seq<Vec<PendingRow<S::Move>>>,
    way: Seq<int>,
)
    requires
        region_shows(step, instance, rule, store, graph, renamings, open, answered, part_of, parts),
        round.len() > 0,
        way.len() == round.len() + 1,
        forall|one: int| 0 <= one < way.len() ==> {
            &&& 0 <= #[trigger] way[one] < store.held()
            &&& open[way[one]]
            &&& part_of[way[one]] == part_of[way[0]]
        },
        store.state_at(way[0]) == canonical(step, renamings, entry),
        forall|one: int| 0 <= one < round.len() ==> store.state_at(way[one + 1]) == canonical(step, renamings, #[trigger] round[one]),
        exists|place: int| #[trigger] graph.goes_from(way[0], place) && graph.way_target(place) as int == way[1],
        rows.len() == round.len() + 1,
        rows[0]@ == step.pending_at(instance, entry),
        forall|at: int| 0 <= at < round.len() ==> (#[trigger] rows[at + 1])@ == step.pending_at(instance, round[at]),
        is_fair(rows),
    ensures
        false,
{
    let number = part_of[way[0]];
    assert(0 <= way[0] < store.held());
    assert(0 <= way[1] < store.held());
    assert((way[0] as u32) as int == way[0]);
    assert((way[1] as u32) as int == way[1]);
    assert(open[way[0]]);
    assert(number != u32::MAX);
    assert(number < parts.len());
    let part = parts[number as int]@;
    assert forall|one: int| 0 <= one < way.len() implies part.contains(#[trigger] way[one] as u32) by {
        assert(0 <= way[one] < part_of.len());
        assert(part_of[way[one]] == number);
        assert(open[way[one]]);
        assert(part_of[way[one]] != u32::MAX);
    }
    assert(goes_round(graph, part)) by {
        if part.len() <= 1 {
            assert(part.contains(way[0] as u32));
            assert(part.contains(way[1] as u32));
            assert(part.len() == 1);
            assert(part[0] == way[0] as u32);
            assert(part[0] == way[1] as u32);
            let place = choose|place: int| #[trigger] graph.goes_from(way[0], place) && graph.way_target(place) as int == way[1];
            assert(graph.goes_from(part[0] as int, place));
        }
    }
    assert(owes_all_round(step, instance, store, part));
    let (part_rows, row) = choose|part_rows: Seq<Vec<PendingRow<S::Move>>>, row: PendingRow<S::Move>|
        #[trigger] rows_of_part(step, instance, store, part, part_rows) && #[trigger] stays_owed(row, part_rows);
    reads_its_bytes(step, renamings, entry);
    let at_entry = owed_at_each_member(step, instance, store, part, part_rows, row, way[0] as u32, entry);
    assert(rows[0]@.contains(at_entry));
    assert(stays_not_owed(at_entry, rows));
    let at = choose|at: int| 1 <= at < rows.len() && delivered_by_none(at_entry, #[trigger] rows[at]);
    let later = round[at - 1];
    assert(rows[(at - 1) + 1] == rows[at]);
    assert(rows[at]@ == step.pending_at(instance, later));
    reads_its_bytes(step, renamings, later);
    assert(store.state_at(way[(at - 1) + 1]) == canonical(step, renamings, round[at - 1]));
    assert(part.contains(way[at] as u32));
    assert(0 <= way[at] < store.held());
    assert((way[at] as u32) as int == way[at]);
    assert(store.state_at((way[at] as u32) as int) == canonical(step, renamings, later));
    assert(step.decoded(store.state_at((way[at] as u32) as int)) == Some(later));
    let there = owed_at_each_member(step, instance, store, part, part_rows, row, way[at] as u32, later);
    assert(rows[at]@.contains(there));
    assert(call_ensures(S::Move::eq, (&there.delivers, &at_entry.delivers), false));
    assert(there.delivers == at_entry.delivers);
}

/// However many times a run goes round, it has to stay in one part at some point, since parts are numbers.
proof fn going_round_is_not_fair<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    store: StateStore,
    graph: Graph,
    renamings: Seq<Renaming>,
    open: Seq<bool>,
    answered: Seq<bool>,
    part_of: Seq<u32>,
    parts: Seq<Vec<u32>>,
    entry: S::State,
    cycle: Seq<S::Move>,
    round: Seq<S::State>,
    rows: Seq<Vec<PendingRow<S::Move>>>,
    from: int,
)
    requires
        region_shows(step, instance, rule, store, graph, renamings, open, answered, part_of, parts),
        round.len() > 0,
        is_chain(step, instance, seq![entry] + round, cycle),
        step.says_of(rule, entry) != RuleAt::Answered,
        forall|at: int| 0 <= at < round.len() ==> step.says_of(rule, #[trigger] round[at]) != RuleAt::Answered,
        round.last() == entry,
        0 <= from < store.held(),
        store.state_at(from) == canonical(step, renamings, entry),
        open[from],
        rows.len() == round.len() + 1,
        rows[0]@ == step.pending_at(instance, entry),
        forall|at: int| 0 <= at < round.len() ==> (#[trigger] rows[at + 1])@ == step.pending_at(instance, round[at]),
        is_fair(rows),
    ensures
        false,
    decreases part_of[from],
{
    let states = seq![entry] + round;
    assert(states[0] == entry);
    assert forall|one: int| 0 < one < states.len() implies step.says_of(rule, #[trigger] states[one]) != RuleAt::Answered by {
        assert(states[one] == round[one - 1]);
    }
    let way = way_round(step, instance, rule, store, graph, renamings, open, answered, part_of, parts, states, cycle, from, round.len() as int);
    let last = way.last();
    assert(way[round.len() as int] == last);
    assert(states[round.len() as int] == round.last());
    assert(store.state_at(last) == canonical(step, renamings, entry));
    assert(open[last]);
    if part_of[last] == part_of[from] {
        assert forall|one: int| 0 <= one < way.len() implies {
            &&& 0 <= #[trigger] way[one] < store.held()
            &&& open[way[one]]
            &&& part_of[way[one]] == part_of[way[0]]
        } by {
            way_is_one_part(part_of, way, one);
        }
        assert forall|one: int| 0 <= one < round.len() implies store.state_at(way[one + 1]) == canonical(step, renamings, #[trigger] round[one]) by {
            assert(states[one + 1] == round[one]);
        }
        no_way_round_is_fair(step, instance, rule, store, graph, renamings, open, answered, part_of, parts, entry, round, rows, way);
    } else {
        assert(part_of[last] < part_of[from]);
        going_round_is_not_fair(step, instance, rule, store, graph, renamings, open, answered, part_of, parts, entry, cycle, round, rows, last);
    }
}

/// What the region shows: no real, fair run leaves the rule asked and never answered.
proof fn no_run_is_missed<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    store: StateStore,
    graph: Graph,
    renamings: Seq<Renaming>,
    open: Seq<bool>,
    answered: Seq<bool>,
    part_of: Seq<u32>,
    parts: Seq<Vec<u32>>,
)
    requires
        region_shows(step, instance, rule, store, graph, renamings, open, answered, part_of, parts),
    ensures
        no_run_never_answers(step, instance, rule),
{
    assert forall|start: S::State, to_cycle: Seq<S::Move>, cycle: Seq<S::Move>|
        !#[trigger] is_a_liveness_bug(step, instance, rule, start, to_cycle, cycle) by {
        if is_a_liveness_bug(step, instance, rule, start, to_cycle, cycle) {
            let (before, round, rows) = choose|before: Seq<S::State>, round: Seq<S::State>, rows: Seq<Vec<PendingRow<S::Move>>>|
                #[trigger] never_answers_along(step, instance, rule, start, to_cycle, cycle, before, round, rows);
            let entry = if before.len() == 0 { start } else { before.last() };
            let all = seq![start] + before;
            real_run_is_a_chain(step, instance, start, to_cycle, before);
            assert(all[0] == start);
            let from = left_waiting_is_open(step, instance, rule, store, graph, renamings, open, answered, part_of, parts, all, to_cycle);
            assert(all.last() == entry);
            reads_its_bytes(step, renamings, entry);
            assert(step.decoded(store.state_at(from)) == Some(entry));
            if round.len() == 0 {
                let row = choose|row: PendingRow<S::Move>| #[trigger] step.pending_at(instance, entry).contains(row)
                    && may_go(step.pending_at(instance, entry), row);
                assert(rows[0]@.contains(row));
                assert(stays_not_owed(row, rows));
            } else {
                real_run_is_a_chain(step, instance, entry, cycle, round);
                let (renaming, slots) = choose|renaming: Renaming, slots: nat| {
                    &&& #[trigger] renaming.renames_nothing(slots)
                    &&& step.encoded(round.last(), renaming) == step.encoded(entry, renaming)
                };
                assert(step.encoded(entry, renaming) == step.encoded(entry, renaming));
                assert(step.encoded(round.last(), renaming) == step.encoded(round.last(), renaming));
                assert(round.last() == entry);
                assert(round[round.len() - 1] == entry);
                assert(step.says_of(rule, round[round.len() - 1]) != RuleAt::Answered);
                going_round_is_not_fair(step, instance, rule, store, graph, renamings, open, answered, part_of, parts, entry, cycle, round, rows, from);
            }
        }
    }
}
@*/

/// Is this flag set? One past the end of them is not.
fn is_set(flags: &[bool], index: u32) -> bool /*@ named set @*/
/*@ ensures set == (index < flags@.len() && flags@[index as int]), @*/
{
    flags.get(place_of(index)).copied().unwrap_or(false)
}

/// Does a way round lie in this part: more than one state, or one with a move to itself?
fn has_a_way_round(graph: &Graph, part: &[u32], finished: u32) -> bool /*@ named round @*/
/*@
    requires
        graph.well(),
        finished == graph.finished(),
    ensures
        !round ==> !goes_round(*graph, part@),
@*/
{
    if part.len() > 1 {
        return true;
    }
    let Some(first) = part.first() else {
        return false;
    };
    if *first >= finished {
        /*@
        proof {
            assert forall|place: int| !#[trigger] graph.goes_from(part@[0] as int, place) by {
                if graph.goes_from(part@[0] as int, place) {
                    graph.only_finished_states_go(part@[0] as int, place);
                }
            }
        }
        @*/
        return false;
    }
    let (start, end) = graph.ways_from(*first);
    let mut place = start;
    while place < end
    /*@
        invariant
            forall|earlier: int| start <= earlier < place ==> graph.way_target(earlier) != *first,
            start <= place,
            part@.len() == 1,
            part@[0] == *first,
            end <= graph.ways_held(),
            forall|one: int| start <= one < end <==> #[trigger] graph.goes_from(*first as int, one),
        decreases end - place,
    @*/
    {
        if graph.target_at(place) == *first {
            return true;
        }
        place = place.wrapping_add(1);
    }
    false
}

/// The pending rows of these stored states, or why one does not read.
fn rows_of_members<S: ExploreStep>(walk: &Walk<'_, S>, part: &[u32]) -> Result<Vec<Vec<PendingRow<S::Move>>>, Defect> /*@ named rows @*/
/*@
    ensures
        rows matches Ok(rows) ==> rows_of_part(*walk.step, *walk.instance, walk.store, part@, rows@),
@*/
{
    let mut rows: Vec<Vec<PendingRow<S::Move>>> = Vec::new();
    let mut at = 0_usize;
    while at < part.len()
    /*@
        invariant
            at <= part@.len(),
            rows@.len() == at,
            forall|one: int| 0 <= one < at ==> #[trigger] rows_of_member(*walk.step, *walk.instance, walk.store, part@[one], rows@[one]),
        decreases part@.len() - at,
    @*/
    {
        let Some(member) = part.get(at) else {
            return Err(Defect::StateNotStored);
        };
        /*@ let ghost before = rows@; @*/
        let state = walk.decode(*member)?;
        let mut these = Vec::new();
        walk.step.pending(walk.instance, &state, &mut these);
        /*@ proof { assert(these@ =~= walk.step.pending_at(*walk.instance, state)); assert(part@[at as int] == *member); } @*/
        /*@ let ghost at_it = these; @*/
        rows.push(these);
        /*@
        proof {
            assert forall|one: int| 0 <= one < at + 1 implies #[trigger] rows_of_member(*walk.step, *walk.instance, walk.store, part@[one], rows@[one]) by {
                if one < at {
                    assert(rows@[one] == before[one]);
                    assert(rows_of_member(*walk.step, *walk.instance, walk.store, part@[one], before[one]));
                } else {
                    assert(rows@[one] == at_it);
                }
            }
        }
        @*/
        at = at.wrapping_add(1);
    }
    Ok(rows)
}

/// Checks all that says a search has missed no run, from the region and the parts it went by, none of which is taken
/// on trust. So how they were found needs no proof: what comes out of this holds however they were.
fn misses_none<S: ExploreStep>(
    walk: &Walk<'_, S>,
    rule: usize,
    open: &[bool],
    parts: &[Vec<u32>],
) -> Result<bool, Defect> /*@ named shown @*/
/*@
    requires
        walk.store.well(),
        walk.graph is Some,
        walk.graph_holds_all_of(walk.store.held() as int),
        renamings_are_lawful(*walk.step, *walk.instance, walk.renamings.all@) ==> covers_all(*walk.step, *walk.instance, walk.renamings.all@, walk.store),
    ensures
        shown == Ok::<bool, Defect>(true)
            && renamings_are_lawful(*walk.step, *walk.instance, walk.renamings.all@)
            && moves_and_bytes_are_as_they_are(*walk.step)
            ==> no_run_never_answers(*walk.step, *walk.instance, rule),
@*/
{
    let Some(graph) = &walk.graph else {
        return Ok(false);
    };
    /*@
    proof {
        walk.store.index_names_each();
        graph.all_held_is_well(*walk.step, *walk.instance, walk.renamings.all@, walk.store, walk.store.held() as int);
    }
    @*/
    let held = walk.store.len();
    let count = place_of(held);
    if open.len() != count || walk.renamings.all.len() != 1 {
        return Ok(false);
    }
    let Some(only) = walk.renamings.all.first() else {
        return Ok(false);
    };
    if !only.leaves_every_slot() {
        return Ok(false);
    }
    let mut answered = Vec::new();
    for index in 0..held
    /*@
        invariant
            answered@.len() == index,
            open@.len() == count,
            count == held,
            held == walk.store.held(),
            walk.store.well(),
            region_reads(*walk.step, *walk.instance, rule, walk.store, open@, answered@, index as int),
    @*/
    {
        /*@ let ghost before = answered@; @*/
        let state = walk.decode(index)?;
        let says = walk.step.rule_at(rule, &state);
        let is_open = is_set(open, index);
        if matches!(says, RuleAt::Waiting) && !is_open {
            return Ok(false);
        }
        if is_open {
            let mut rows = Vec::new();
            walk.step.pending(walk.instance, &state, &mut rows);
            /*@ proof { assert(rows@ =~= walk.step.pending_at(*walk.instance, state)); } @*/
            /*@ let ghost at_state = rows; @*/
            let cycle = [rows];
            if run_is_fair(&cycle) {
                return Ok(false);
            }
            /*@
            proof {
                let row = choose|row: PendingRow<S::Move>| stays_owed(row, cycle@);
                assert(cycle@.len() == 1);
                assert(cycle@[0] == at_state);
                assert(walk.step.pending_at(*walk.instance, state).contains(row));
            }
            @*/
        }
        answered.push(matches!(says, RuleAt::Answered));
        /*@
        proof {
            assert forall|at: int| 0 <= at < index + 1 implies match walk.step.decoded(#[trigger] walk.store.state_at(at)) {
                Some(one) => {
                    &&& walk.step.says_of(rule, one) == RuleAt::Waiting ==> open@[at]
                    &&& answered@[at] == (walk.step.says_of(rule, one) == RuleAt::Answered)
                    &&& open@[at] ==> exists|row: PendingRow<S::Move>| #[trigger] walk.step.pending_at(*walk.instance, one).contains(row)
                        && may_go(walk.step.pending_at(*walk.instance, one), row)
                },
                None => false,
            } by {
                if at < index {
                    assert(answered@[at] == before[at]);
                    assert(match walk.step.decoded(walk.store.state_at(at)) {
                        Some(one) => {
                            &&& walk.step.says_of(rule, one) == RuleAt::Waiting ==> open@[at]
                            &&& before[at] == (walk.step.says_of(rule, one) == RuleAt::Answered)
                            &&& open@[at] ==> exists|row: PendingRow<S::Move>| #[trigger] walk.step.pending_at(*walk.instance, one).contains(row)
                                && may_go(walk.step.pending_at(*walk.instance, one), row)
                        },
                        None => false,
                    });
                }
            }
        }
        @*/
    }
    if parts.len() > count {
        return Ok(false);
    }
    let mut part_of: Vec<Option<u32>> = Vec::new();
    while part_of.len() < count
    /*@
        invariant
            forall|at: int| 0 <= at < part_of@.len() ==> #[trigger] part_of@[at] == None::<u32>,
            part_of@.len() <= count,
        decreases count - part_of@.len(),
    @*/
    {
        part_of.push(None);
    }
    /*@
    proof {
        assert forall|at: int| 0 <= at < numbers_of(part_of@).len() && #[trigger] numbers_of(part_of@)[at] != u32::MAX implies {
            &&& numbers_of(part_of@)[at] < 0
            &&& parts@[numbers_of(part_of@)[at] as int]@.contains(at as u32)
        } by {
            assert(part_of@[at] == None::<u32>);
        }
    }
    @*/
    for number in 0..parts.len()
    /*@
        invariant
            part_of@.len() == count,
            count == held,
            held == walk.store.held(),
            parts@.len() <= count,
            held <= u32::MAX,
            parts_hold(parts@, numbers_of(part_of@), number as int),
            forall|at: int| 0 <= at < part_of@.len() ==> #[trigger] numbers_of(part_of@)[at] != u32::MAX || part_of@[at] is None,
    @*/
    {
        let Some(name) = u32::try_from(number).ok() else {
            return Ok(false);
        };
        let Some(part) = parts.get(number) else {
            return Ok(false);
        };
        /*@ proof { assert(parts@[number as int] == *part); } @*/
        for member in /*@ it: @*/ part.iter()
        /*@
            invariant
                part_of@.len() == count,
                count == held,
                held == walk.store.held(),
                name == number,
                name < u32::MAX,
                number < parts@.len(),
                parts@[number as int] == *part,
                parts_hold(parts@, numbers_of(part_of@), number + 1),
                forall|at: int| 0 <= at < part_of@.len() ==> #[trigger] numbers_of(part_of@)[at] != u32::MAX || part_of@[at] is None,
        @*/
        {
            /*@ let ghost before = part_of@; @*/
            /*@ proof { assert(part@[it.index@ as int] == *member); } @*/
            if let Some(slot) = part_of.get_mut(place_of(*member)) {
                *slot = Some(name);
            }
            /*@
            proof {
                assert forall|at: int| 0 <= at < numbers_of(part_of@).len() && #[trigger] numbers_of(part_of@)[at] != u32::MAX implies {
                    &&& numbers_of(part_of@)[at] < number + 1
                    &&& parts@[numbers_of(part_of@)[at] as int]@.contains(at as u32)
                } by {
                    if at == *member as int {
                        assert((at as u32) == *member);
                        assert(part@.contains(*member));
                    } else {
                        assert(part_of@[at] == before[at]);
                        assert(numbers_of(part_of@)[at] == numbers_of(before)[at]);
                    }
                }
                assert forall|at: int| 0 <= at < part_of@.len() implies #[trigger] numbers_of(part_of@)[at] != u32::MAX || part_of@[at] is None by {
                    if at != *member as int {
                        assert(part_of@[at] == before[at]);
                        assert(numbers_of(before)[at] != u32::MAX || before[at] is None);
                    }
                }
            }
            @*/
        }
    }
    for index in 0..held
    /*@
        invariant
            walk.graph == Some(*graph),
            graph.well(),
            graph.finished() == walk.store.held(),
            part_of@.len() == count,
            answered@.len() == count,
            open@.len() == count,
            count == held,
            held == walk.store.held(),
            ways_stay(*graph, open@, answered@, numbers_of(part_of@), index as int),
            forall|at: int| 0 <= at < part_of@.len() ==> #[trigger] numbers_of(part_of@)[at] != u32::MAX || part_of@[at] is None,
    @*/
    {
        if is_set(open, index) {
            let Some(Some(here)) = part_of.get(place_of(index)).copied() else {
                return Ok(false);
            };
            /*@ proof { assert(numbers_of(part_of@)[index as int] == here); assert(here != u32::MAX); } @*/
            let (start, end) = graph.ways_from(index);
            let mut place = start;
            while place < end
            /*@
                invariant
                    start as int == graph.start_of(index as int),
                    start <= place,
                    end <= graph.ways_held(),
                    forall|one: int| start <= one < end <==> #[trigger] graph.goes_from(index as int, one),
                    here == numbers_of(part_of@)[index as int],
                    open@[index as int],
                    forall|earlier: int| start <= earlier < place ==> way_stays(*graph, open@, answered@, numbers_of(part_of@), index as int, earlier),
                    part_of@.len() == count,
                    answered@.len() == count,
                    open@.len() == count,
                    count == held,
                    held == walk.store.held(),
                    index < held,
                decreases end - place,
            @*/
            {
                let target = graph.target_at(place);
                if target >= held {
                    return Ok(false);
                }
                if is_set(open, target) {
                    let Some(Some(there)) = part_of.get(place_of(target)).copied() else {
                        return Ok(false);
                    };
                    /*@ proof { assert(numbers_of(part_of@)[target as int] == there); } @*/
                    if there > here {
                        return Ok(false);
                    }
                } else if !is_set(answered.as_slice(), target) {
                    return Ok(false);
                }
                place = place.wrapping_add(1);
            }
        }
        /*@
        proof {
            assert forall|at: int| 0 <= at < index + 1 && #[trigger] open@[at] implies {
                &&& numbers_of(part_of@)[at] != u32::MAX
                &&& forall|one: int| #[trigger] graph.goes_from(at, one) ==> way_stays(*graph, open@, answered@, numbers_of(part_of@), at, one)
            } by {}
        }
        @*/
    }
    for part in /*@ it: @*/ parts.iter()
    /*@
        invariant
            walk.graph == Some(*graph),
            graph.well(),
            graph.finished() == walk.store.held(),
            held == walk.store.held(),
            walk.store.well(),
            forall|one: int| 0 <= one < it.index@ && #[trigger] goes_round(*graph, parts@[one]@)
                ==> owes_all_round(*walk.step, *walk.instance, walk.store, parts@[one]@),
    @*/
    {
        /*@ proof { assert(parts@[it.index@ as int] == *part); } @*/
        if has_a_way_round(graph, part.as_slice(), held) {
            let rows = rows_of_members(walk, part.as_slice())?;
            if run_is_fair(rows.as_slice()) {
                return Ok(false);
            }
            /*@
            proof {
                let row = choose|row: PendingRow<S::Move>| stays_owed(row, rows@);
                assert(rows_of_part(*walk.step, *walk.instance, walk.store, part@, rows@));
                assert(owes_all_round(*walk.step, *walk.instance, walk.store, part@));
            }
            @*/
        }
        /*@
        proof {
            assert forall|one: int| 0 <= one < it.index@ + 1 && #[trigger] goes_round(*graph, parts@[one]@)
                implies owes_all_round(*walk.step, *walk.instance, walk.store, parts@[one]@) by {
            }
        }
        @*/
    }
    /*@
    proof {
        let renamings = walk.renamings.all@;
        if renamings_are_lawful(*walk.step, *walk.instance, renamings) && moves_and_bytes_are_as_they_are(*walk.step) {
            assert(renamings[0] == *only);
            no_run_is_missed(*walk.step, *walk.instance, rule, walk.store, *graph, renamings, open@, answered@, numbers_of(part_of@), parts@);
        }
    }
    @*/
    Ok(true)
}

/// How a search with nothing new left ends: a run that never answers, replayed, or nothing to say there is one, shown.
fn ending_with_nothing_left<S: ExploreStep, F: FindsRuns<S>>(
    walk: &Walk<'_, S>,
    rule: usize,
    finder: &F,
) -> Ending<S::Move> /*@ named ending @*/
/*@
    requires
        walk.store.well(),
        walk.graph is Some,
        walk.graph_holds_all_of(walk.store.held() as int),
        renamings_are_lawful(*walk.step, *walk.instance, walk.renamings.all@) ==> covers_all(*walk.step, *walk.instance, walk.renamings.all@, walk.store),
    ensures
        ending is Exhausted || ending is NeverAnswered || ending is CheckerDefect,
        ending matches Ending::NeverAnswered(run)
            ==> never_answers_from_some_start(*walk.step, *walk.instance, rule, run.to_cycle@, run.cycle@),
        ending is Exhausted && renamings_are_lawful(*walk.step, *walk.instance, walk.renamings.all@) && moves_and_bytes_are_as_they_are(*walk.step)
            ==> no_run_never_answers(*walk.step, *walk.instance, rule),
@*/
{
    match finder.find_for(walk, rule) {
        Err(defect) => Ending::CheckerDefect(defect),
        Ok(Found::Run {
            start_at,
            to_cycle,
            cycle,
        }) => {
            let mut taken = Taken::none_of(walk.facts.branches.len());
            match run_that_never_answers(
                walk.step,
                walk.instance,
                rule,
                start_at,
                to_cycle.as_slice(),
                cycle.as_slice(),
                &mut taken,
            ) {
                Ok(start) => {
                    let run = NeverAnsweredRun {
                        start: walk.plain_bytes(&start),
                        to_cycle,
                        cycle,
                    };
                    /*@ proof { assert(is_a_liveness_bug(*walk.step, *walk.instance, rule, start, run.to_cycle@, run.cycle@)); } @*/
                    Ending::NeverAnswered(run)
                }
                Err(defect) => Ending::CheckerDefect(defect),
            }
        }
        Ok(Found::NoRun { open, parts }) => match misses_none(walk, rule, open.as_slice(), parts.as_slice()) {
            Ok(true) => Ending::Exhausted,
            Ok(false) => Ending::CheckerDefect(Defect::NoRunNotShown),
            Err(defect) => Ending::CheckerDefect(defect),
        },
    }
}

/// S-VERIFY-04's search for one liveness rule, from what it is given.
pub(super) fn liveness_with<S: ExploreStep, F: FindsRuns<S>>(
    step: &S,
    instance: &Instance<S::Value>,
    rule: usize,
    setting: Setting<S::Value>,
    limits: &SearchLimits,
    finder: &F,
) -> Searched<S::Move> /*@ named searched @*/
/*@
    ensures
        liveness_report_is_so(*step, *instance, setting.renamings.all@, setting.facts.actions@, setting.facts.branches@, *limits, rule, searched),
        report_names_its_bounds(setting.bound_names, searched.report),
@*/
{
    let mut walk = Walk::new(step, instance, setting, limits, Some(Graph::empty()), true);
    let end = walk.run_levels(None);
    let ending = match end {
        LevelsEnd::Exhausted => ending_with_nothing_left(&walk, rule, finder),
        end @ (LevelsEnd::Broken(_)
        | LevelsEnd::HitDepthBound
        | LevelsEnd::RanOutOfBudget(_)
        | LevelsEnd::AssignmentsPastBudget { .. }
        | LevelsEnd::Defect(_)) => walk.ending_of(end),
    };
    /*@
    proof {
        assert(ending_is_so(*walk.step, *walk.instance, walk.renamings.all@, Some(rule), ending, walk.store, walk.depth, walk.level_end));
    }
    @*/
    walk.into_searched(Some(rule), ending)
}

/*@ } @*/
