//! What one search runs over: S-VERIFY-04's bounds, worked out from a rule and shared with the
//! reference checkers.

use alloc::string::String;
use alloc::vec::Vec;

use core::cmp::Ordering;

use temper_ir::limits::{
    Count, Limit, RECORDS_A_RULE_COMPARES, RECORDS_A_RULE_MENTIONS, RECORDS_MESSAGES_CONNECT, RENAMINGS_PER_STATE,
};
use temper_step::explore::{
    AppFacts, InputKind, InputValue, InputValues, Instance, RecordSlots, Renaming, RuleFacts, RuleKind,
};
use temper_step::value_side::{are_equal, copy_of};
/*@ use temper_step::explore::{are_a_renaming, are_their_own, slots_are}; @*/
/*@ use temper_step::value_side::{comparing_is_being_one, copies_are_the_term, terms_behave}; @*/
/*@ use vstd::prelude::*; @*/

/*@ verus! { @*/

/*@
/// One of these lists names it.
pub open spec fn named_in(starts: Seq<usize>, also: Seq<usize>, record_type: usize) -> bool {
    starts.contains(record_type) || also.contains(record_type)
}

/// A message goes from it or to it.
pub open spec fn touched_by(messages: Seq<(usize, usize)>, record_type: usize) -> bool {
    exists|at: int| 0 <= at < messages.len() && ((#[trigger] messages[at]).0 == record_type || messages[at].1 == record_type)
}

/// No message connects one of these to a type that isn't, either way.
pub open spec fn messages_stay_in(messages: Seq<(usize, usize)>, types: Seq<usize>) -> bool {
    forall|at: int| 0 <= at < messages.len() ==> (types.contains((#[trigger] messages[at]).0) <==> types.contains(messages[at].1))
}

/// Each of these is below the next.
pub open spec fn ascend(list: Seq<usize>) -> bool {
    forall|one: int, two: int| 0 <= one < two < list.len() ==> list[one] < list[two]
}

/// These are the types a search holds that starts from these lists: every type they name and every type messages
/// connect to one of those, followed both ways, each once, in order. S-VERIFY-04's reach.
pub open spec fn is_reach_of(messages: Seq<(usize, usize)>, starts: Seq<usize>, also: Seq<usize>, types: Seq<usize>) -> bool {
    &&& ascend(types)
    &&& forall|record_type: usize| #[trigger] named_in(starts, also, record_type) ==> types.contains(record_type)
    &&& messages_stay_in(messages, types)
    &&& forall|record_type: usize| #[trigger] types.contains(record_type) ==> named_in(starts, also, record_type) || touched_by(messages, record_type)
}

/// None of these twice.
spec fn no_repeats(list: Seq<usize>) -> bool {
    forall|one: int, two: int| 0 <= one < two < list.len() ==> list[one] != list[two]
}

/// How many ends of these messages aren't among these types, each counted as often as it is an end.
spec fn ends_left(messages: Seq<(usize, usize)>, types: Seq<usize>) -> nat
    decreases messages.len(),
{
    if messages.len() == 0 {
        0
    } else {
        let last = messages.last();
        let from_left: nat = if types.contains(last.0) { 0 } else { 1 };
        let to_left: nat = if types.contains(last.1) { 0 } else { 1 };
        ends_left(messages.drop_last(), types) + from_left + to_left
    }
}

/// One more type leaves no more ends, and fewer if it is an end.
proof fn lemma_ends_left_shrink(messages: Seq<(usize, usize)>, types: Seq<usize>, more: usize)
    ensures
        ends_left(messages, types.push(more)) <= ends_left(messages, types),
        touched_by(messages, more) && !types.contains(more) ==> ends_left(messages, types.push(more)) < ends_left(messages, types),
    decreases messages.len(),
{
    assert forall|one: usize| types.contains(one) implies types.push(more).contains(one) by {
        let at = choose|at: int| 0 <= at < types.len() && types[at] == one;
        assert(types.push(more)[at] == one);
    }
    assert(types.push(more).contains(more)) by {
        assert(types.push(more)[types.len() as int] == more);
    }
    if messages.len() > 0 {
        let shorter = messages.drop_last();
        lemma_ends_left_shrink(shorter, types, more);
        if touched_by(messages, more) && !types.contains(more) {
            let at = choose|at: int| 0 <= at < messages.len() && ((#[trigger] messages[at]).0 == more || messages[at].1 == more);
            if at < shorter.len() {
                assert(shorter[at] == messages[at]);
                assert(touched_by(shorter, more));
            }
        }
    }
}
@*/

fn is_among(list: &[usize], one: usize) -> bool /*@ named found @*/
/*@ ensures found == list@.contains(one), @*/
{
    let mut at: usize = 0;
    while at < list.len()
    /*@
        invariant
            at <= list@.len(),
            forall|before: int| 0 <= before < at ==> list@[before] != one,
        decreases list@.len() - at,
    @*/
    {
        if let Some(held) = list.get(at) {
            /*@ proof { assert(list@[at as int] == *held); } @*/
            if *held == one {
                return true;
            }
        }
        at = at.saturating_add(1);
    }
    false
}

/*@
/// The first this many of these are all held, and all that is held is one of them.
spec fn holds_just_those(held: Seq<usize>, list: Seq<usize>, count: int) -> bool {
    &&& forall|at: int| 0 <= at < count ==> held.contains(#[trigger] list[at])
    &&& forall|place: int| 0 <= place < held.len() ==> exists|at: int| 0 <= at < count && list[at] == #[trigger] held[place]
}
@*/

/// Where the first of these that isn't below this is.
fn first_not_below(sorted: &[usize], item: usize) -> usize /*@ named place @*/
/*@
    ensures
        place <= sorted@.len(),
        forall|below: int| 0 <= below < place ==> #[trigger] sorted@[below] < item,
        place < sorted@.len() ==> sorted@[place as int] >= item,
@*/
{
    let mut at: usize = 0;
    while at < sorted.len()
    /*@
        invariant
            at <= sorted@.len(),
            forall|below: int| 0 <= below < at ==> #[trigger] sorted@[below] < item,
        decreases sorted@.len() - at,
    @*/
    {
        if let Some(held) = sorted.get(at) {
            /*@ proof { assert(sorted@[at as int] == *held); } @*/
            if *held >= item {
                return at;
            }
        }
        at = at.saturating_add(1);
    }
    at
}

/// These, each once, in order.
fn in_order(list: &[usize]) -> Vec<usize> /*@ named sorted @*/
/*@
    ensures
        ascend(sorted@),
        forall|one: usize| #[trigger] sorted@.contains(one) <==> list@.contains(one),
@*/
{
    let mut sorted: Vec<usize> = Vec::new();
    for item in /*@ it: @*/ list.iter()
    /*@
        invariant
            ascend(sorted@),
            holds_just_those(sorted@, list@, it.index@ as int),
    @*/
    {
        /*@ let ghost before = sorted@; let ghost at_item = it.index@ as int; @*/
        /*@ proof { assert(list@[at_item] == *item); } @*/
        let at = first_not_below(sorted.as_slice(), *item);
        /*@ proof { assert(sorted@ == before); } @*/
        let there = match sorted.get(at) {
            Some(held) => *held == *item,
            None => false,
        };
        /*@
        proof {
            if there {
                assert(sorted@[at as int] == *item);
                assert(sorted@.contains(*item));
            } else if at < sorted@.len() {
                assert(before[at as int] > *item);
            }
        }
        @*/
        if !there {
            sorted.insert(at, *item);
            /*@
            proof {
                before.insert_ensures(at as int, *item);
                assert forall|one: int, two: int| 0 <= one < two < sorted@.len() implies sorted@[one] < sorted@[two] by {
                    if two == at as int {
                        assert(sorted@[one] == before[one]);
                    } else if one == at as int {
                        assert(sorted@[two] == before[two - 1]);
                        if two - 1 > at {
                            assert(before[at as int] < before[two - 1]);
                        }
                    } else if one < at {
                        assert(sorted@[one] == before[one]);
                        if two < at {
                            assert(sorted@[two] == before[two]);
                        } else {
                            assert(sorted@[two] == before[two - 1]);
                        }
                    } else {
                        assert(sorted@[one] == before[one - 1]);
                        assert(sorted@[two] == before[two - 1]);
                    }
                }
                assert(sorted@[at as int] == *item);
                assert forall|place: int| 0 <= place < at_item + 1 implies sorted@.contains(#[trigger] list@[place]) by {
                    if place < at_item {
                        assert(before.contains(list@[place]));
                        let found = choose|found: int| 0 <= found < before.len() && before[found] == list@[place];
                        if found < at {
                            assert(sorted@[found] == list@[place]);
                        } else {
                            assert(sorted@[found + 1] == list@[place]);
                        }
                    }
                }
                assert forall|place: int| 0 <= place < sorted@.len() implies exists|there: int| 0 <= there < at_item + 1 && list@[there] == #[trigger] sorted@[place] by {
                    if place == at as int {
                        assert(list@[at_item] == sorted@[place]);
                    } else if place < at {
                        assert(sorted@[place] == before[place]);
                        let there = choose|there: int| 0 <= there < at_item && list@[there] == #[trigger] before[place];
                        assert(list@[there] == sorted@[place]);
                    } else {
                        assert(sorted@[place] == before[place - 1]);
                        let there = choose|there: int| 0 <= there < at_item && list@[there] == #[trigger] before[place - 1];
                        assert(list@[there] == sorted@[place]);
                    }
                }
            }
            @*/
        } else {
            /*@
            proof {
                assert forall|place: int| 0 <= place < at_item + 1 implies sorted@.contains(#[trigger] list@[place]) by {
                }
                assert forall|place: int| 0 <= place < sorted@.len() implies exists|there: int| 0 <= there < at_item + 1 && list@[there] == #[trigger] sorted@[place] by {
                    let there = choose|there: int| 0 <= there < at_item && list@[there] == #[trigger] before[place];
                    assert(list@[there] == sorted@[place]);
                }
            }
            @*/
        }
    }
    /*@
    proof {
        assert forall|one: usize| #[trigger] sorted@.contains(one) <==> list@.contains(one) by {
            if sorted@.contains(one) {
                let place = choose|place: int| 0 <= place < sorted@.len() && sorted@[place] == one;
                let there = choose|there: int| 0 <= there < list@.len() && list@[there] == #[trigger] sorted@[place];
                assert(list@[there] == one);
            }
            if list@.contains(one) {
                let there = choose|there: int| 0 <= there < list@.len() && list@[there] == one;
                assert(sorted@.contains(list@[there]));
            }
        }
    }
    @*/
    sorted
}

/// Adds each of these that isn't there.
fn add_missing(types: &mut Vec<usize>, list: &[usize])
/*@
    ensures
        forall|one: usize| #[trigger] final(types)@.contains(one) <==> old(types)@.contains(one) || list@.contains(one),
@*/
{
    for item in /*@ it: @*/ list.iter()
    /*@
        invariant
            forall|one: usize| #[trigger] types@.contains(one) ==> old(types)@.contains(one) || list@.contains(one),
            forall|one: usize| #[trigger] old(types)@.contains(one) ==> types@.contains(one),
            forall|at: int| 0 <= at < it.index@ ==> types@.contains(#[trigger] list@[at]),
    @*/
    {
        /*@ let ghost held = types@; let ghost at_item = it.index@ as int; @*/
        /*@ proof { assert(list@[at_item] == *item); assert(list@.contains(*item)); } @*/
        if !is_among(types.as_slice(), *item) {
            types.push(*item);
            /*@
            proof {
                assert(types@ =~= held.push(*item));
                assert forall|one: usize| held.contains(one) implies types@.contains(one) by {
                    let at = choose|at: int| 0 <= at < held.len() && held[at] == one;
                    assert(types@[at] == one);
                }
                assert(types@[held.len() as int] == *item);
                assert forall|one: usize| #[trigger] types@.contains(one) implies old(types)@.contains(one) || list@.contains(one) by {
                    let at = choose|at: int| 0 <= at < types@.len() && types@[at] == one;
                    if at < held.len() {
                        assert(held[at] == one);
                        assert(held.contains(one));
                    }
                }
            }
            @*/
        }
    }
    /*@
    proof {
        assert forall|one: usize| list@.contains(one) implies types@.contains(one) by {
            let at = choose|at: int| 0 <= at < list@.len() && list@[at] == one;
            assert(types@.contains(list@[at]));
        }
    }
    @*/
}

/*@
/// This is what a message connects this type to, if it connects it to anything.
spec fn other_end(message: (usize, usize), record_type: usize) -> Option<usize> {
    if message.0 == record_type {
        Some(message.1)
    } else if message.1 == record_type {
        Some(message.0)
    } else {
        None
    }
}

/// Every message up to here connects this type to nothing outside these.
spec fn connected_up_to(messages: Seq<(usize, usize)>, count: int, record_type: usize, types: Seq<usize>) -> bool {
    forall|at: int| 0 <= at < count ==> ((#[trigger] messages[at]).0 == record_type ==> types.contains(messages[at].1))
        && (messages[at].1 == record_type ==> types.contains(messages[at].0))
}

/// All these messages connect the first `done` of these types to nothing outside them.
spec fn followed(messages: Seq<(usize, usize)>, types: Seq<usize>, done: int) -> bool {
    forall|place: int| 0 <= place < done ==> connected_up_to(messages, messages.len() as int, #[trigger] types[place], types)
}

/// These grew from those by adding on the end, so all those held stay held.
proof fn lemma_more_on_the_end_holds_more(types: Seq<usize>, more: usize, one: usize)
    ensures
        types.contains(one) ==> types.push(more).contains(one),
{
    if types.contains(one) {
        let at = choose|at: int| 0 <= at < types.len() && types[at] == one;
        assert(types.push(more)[at] == one);
    }
}
@*/

/// Follows every message from each of these types, both ways, adding what it reaches to them.
fn follow_messages(messages: &[(usize, usize)], types: &mut Vec<usize>)
/*@
    ensures
        forall|one: usize| #[trigger] old(types)@.contains(one) ==> final(types)@.contains(one),
        forall|one: usize| #[trigger] final(types)@.contains(one) ==> old(types)@.contains(one) || touched_by(messages@, one),
        messages_stay_in(messages@, final(types)@),
@*/
{
    let mut next: usize = 0;
    while next < types.len()
    /*@
        invariant
            next <= types@.len(),
            forall|one: usize| #[trigger] old(types)@.contains(one) ==> types@.contains(one),
            forall|one: usize| #[trigger] types@.contains(one) ==> old(types)@.contains(one) || touched_by(messages@, one),
            followed(messages@, types@, next as int),
        decreases ends_left(messages@, types@), types@.len() - next,
    @*/
    {
        /*@ let ghost start = types@; let ghost at_next = next as int; @*/
        let record_type = match types.get(next) {
            Some(held) => *held,
            None => next,
        };
        /*@ proof { assert(start[at_next] == record_type); } @*/
        for message in /*@ it: @*/ messages.iter()
        /*@
            invariant
                start.len() <= types@.len(),
                types@.subrange(0, start.len() as int) =~= start,
                forall|one: usize| #[trigger] start.contains(one) ==> types@.contains(one),
                forall|one: usize| #[trigger] types@.contains(one) ==> start.contains(one) || touched_by(messages@, one),
                types@ == start || ends_left(messages@, types@) < ends_left(messages@, start),
                connected_up_to(messages@, it.index@ as int, record_type, types@),
                record_type == start[at_next],
                at_next < start.len(),
        @*/
        {
            /*@ let ghost held = types@; let ghost at_message = it.index@ as int; @*/
            /*@ proof { assert(messages@[at_message] == *message); } @*/
            let other = if message.0 == record_type {
                Some(message.1)
            } else if message.1 == record_type {
                Some(message.0)
            } else {
                None
            };
            if let Some(other) = other {
                let held_already = is_among(types.as_slice(), other);
                if !held_already {
                    /*@
                    proof {
                        assert(touched_by(messages@, other));
                        lemma_ends_left_shrink(messages@, held, other);
                    }
                    @*/
                    types.push(other);
                    /*@
                    proof {
                        assert(types@ =~= held.push(other));
                        assert(types@.subrange(0, start.len() as int) =~= start);
                        assert forall|one: usize| start.contains(one) implies types@.contains(one) by {
                            lemma_more_on_the_end_holds_more(held, other, one);
                        }
                        assert forall|one: usize| #[trigger] types@.contains(one) implies start.contains(one) || touched_by(messages@, one) by {
                            let at = choose|at: int| 0 <= at < types@.len() && types@[at] == one;
                            if at < held.len() {
                                assert(held[at] == one);
                                assert(held.contains(one));
                            }
                        }
                        assert forall|at: int| 0 <= at < at_message implies ((#[trigger] messages@[at]).0 == record_type ==> types@.contains(messages@[at].1))
                            && (messages@[at].1 == record_type ==> types@.contains(messages@[at].0)) by {
                            lemma_more_on_the_end_holds_more(held, other, messages@[at].1);
                            lemma_more_on_the_end_holds_more(held, other, messages@[at].0);
                        }
                    }
                    @*/
                }
            }
            /*@
            proof {
                assert(start[at_next] == start[at_next]);
                if other is Some {
                    let wanted = other->0;
                    if !held.contains(wanted) {
                        assert(types@[held.len() as int] == wanted);
                    } else {
                        lemma_more_on_the_end_holds_more(held, wanted, wanted);
                    }
                    assert(types@.contains(wanted));
                }
                assert forall|at: int| 0 <= at < at_message + 1 implies ((#[trigger] messages@[at]).0 == record_type ==> types@.contains(messages@[at].1))
                    && (messages@[at].1 == record_type ==> types@.contains(messages@[at].0)) by {
                    if at == at_message {
                        assert(messages@[at] == *message);
                    }
                }
            }
            @*/
        }
        /*@
        proof {
            assert(types@[at_next] == record_type) by {
                assert(types@.subrange(0, start.len() as int)[at_next] == start[at_next]);
            }
            assert forall|place: int| 0 <= place < at_next + 1 implies connected_up_to(messages@, messages@.len() as int, #[trigger] types@[place], types@) by {
                if place < at_next {
                    assert(types@[place] == start[place]) by {
                        assert(types@.subrange(0, start.len() as int)[place] == start[place]);
                    }
                    let record = start[place];
                    assert(connected_up_to(messages@, messages@.len() as int, start[place], start));
                    assert forall|at: int| 0 <= at < messages@.len() implies ((#[trigger] messages@[at]).0 == record ==> types@.contains(messages@[at].1))
                        && (messages@[at].1 == record ==> types@.contains(messages@[at].0)) by {
                        if messages@[at].0 == record {
                            assert(start.contains(messages@[at].1));
                        }
                        if messages@[at].1 == record {
                            assert(start.contains(messages@[at].0));
                        }
                    }
                }
            }
            assert forall|one: usize| #[trigger] old(types)@.contains(one) implies types@.contains(one) by {
                assert(start.contains(one));
            }
            assert forall|one: usize| #[trigger] types@.contains(one) implies old(types)@.contains(one) || touched_by(messages@, one) by {
                if start.contains(one) {
                }
            }
        }
        @*/
        next = next.saturating_add(1);
    }
    /*@
    proof {
        assert forall|at: int| 0 <= at < messages@.len() implies (types@.contains((#[trigger] messages@[at]).0) <==> types@.contains(messages@[at].1)) by {
            if types@.contains(messages@[at].0) {
                let place = choose|place: int| 0 <= place < types@.len() && types@[place] == messages@[at].0;
                assert(connected_up_to(messages@, messages@.len() as int, types@[place], types@));
            }
            if types@.contains(messages@[at].1) {
                let place = choose|place: int| 0 <= place < types@.len() && types@[place] == messages@[at].1;
                assert(connected_up_to(messages@, messages@.len() as int, types@[place], types@));
            }
        }
    }
    @*/
}

/// The types a search holds that starts from these two lists: what they name, and every other type messages connect
/// to those, followed both ways.
fn reach_from(messages: &[(usize, usize)], starts: &[usize], also: &[usize]) -> Vec<usize> /*@ named types @*/
/*@ ensures is_reach_of(messages@, starts@, also@, types@), @*/
{
    let mut types: Vec<usize> = Vec::new();
    add_missing(&mut types, starts);
    add_missing(&mut types, also);
    /*@ let ghost named = types@; @*/
    follow_messages(messages, &mut types);
    let sorted = in_order(types.as_slice());
    /*@
    proof {
        assert forall|one: usize| #[trigger] named_in(starts@, also@, one) implies sorted@.contains(one) by {
            assert(named.contains(one));
            assert(types@.contains(one));
        }
        assert forall|one: usize| #[trigger] sorted@.contains(one) implies named_in(starts@, also@, one) || touched_by(messages@, one) by {
            assert(types@.contains(one));
            if named.contains(one) {
                assert(!Seq::<usize>::empty().contains(one));
            }
        }
        assert forall|at: int| 0 <= at < messages@.len() implies (sorted@.contains((#[trigger] messages@[at]).0) <==> sorted@.contains(messages@[at].1)) by {
            assert(types@.contains(messages@[at].0) <==> types@.contains(messages@[at].1));
        }
    }
    @*/
    sorted
}

/// The types a rule names, and every other type messages connect to them, followed both ways.
fn types_of<V>(facts: &AppFacts<V>, rule: &RuleFacts) -> Vec<usize> /*@ named types @*/
/*@ ensures is_reach_of(facts.messages@, rule.mentions@, rule.compares@, types@), @*/
{
    reach_from(
        facts.messages.as_slice(),
        rule.mentions.as_slice(),
        rule.compares.as_slice(),
    )
}

/*@
/// This list holds each of these constants, the value one below it and the one above it where there is one, and only
/// those.
pub open spec fn steps_around<V: InputValue>(constants: Seq<V>, count: int, values: Seq<V>) -> bool {
    &&& forall|at: int| 0 <= at < count ==> {
        &&& values.contains(#[trigger] constants[at])
        &&& (constants[at].one_below() matches Some(below) ==> values.contains(below))
        &&& (constants[at].one_above() matches Some(above) ==> values.contains(above))
    }
    &&& forall|place: int| 0 <= place < values.len() ==> exists|at: int| {
        &&& 0 <= at < count
        &&& (#[trigger] values[place] == constants[at]
            || Some(values[place]) == constants[at].one_below()
            || Some(values[place]) == constants[at].one_above())
    }
}

/// The value nothing compares an input with: one past the last of these, or one before the first if there is none past
/// it, or the first value of all if there are none of these.
pub open spec fn fresh_after<V: InputValue>(values: Seq<V>) -> Option<V> {
    if values.len() == 0 {
        Some(V::first_value())
    } else if values.last().one_above() is Some {
        values.last().one_above()
    } else {
        values[0].one_below()
    }
}

/// For an unbounded input: the constants that guards and rules compare it with, each plus and minus one, and one fresh
/// value.
pub open spec fn candidates_are<V: InputValue>(constants: Seq<V>, values: Seq<V>) -> bool {
    exists|around: Seq<V>| {
        &&& #[trigger] steps_around(constants, constants.len() as int, around)
        &&& forall|one: V| #[trigger] values.contains(one) <==> around.contains(one) || fresh_after(around) == Some(one)
    }
}

/// Every id an input may name: one for each of these slots, one no record has and, for a first move, one more that no
/// record has yet.
pub open spec fn ids_are<V: InputValue>(values: Seq<V>, first: usize, past: usize, slot_count: usize, first_move: bool) -> bool {
    let count = if past >= first { past - first } else { 0int };
    &&& values.len() == count + if first_move { 2int } else { 1int }
    &&& forall|at: int| 0 <= at < count ==> #[trigger] values[at] == V::of_slot((first + at) as usize)
    &&& values[count] == V::of_slot(slot_count)
    &&& first_move ==> values[count + 1] == V::of_slot(
        if slot_count + 1 > usize::MAX { usize::MAX } else { (slot_count + 1) as usize },
    )
}
@*/

/// Puts this among these, unless one of them is it, at the place its order gives it.
fn place_in_order<V: Ord>(values: &mut Vec<V>, item: V)
/*@
    ensures
        comparing_is_being_one::<V>() ==> forall|one: V| #[trigger] final(values)@.contains(one) <==> old(values)@.contains(one) || one == item,
@*/
{
    let mut at: usize = 0;
    while at < values.len()
    /*@
        invariant
            at <= values@.len(),
            values@ == old(values)@,
        decreases values@.len() - at,
    @*/
    {
        if let Some(held) = values.get(at) {
            /*@ proof { assert(values@[at as int] == *held); } @*/
            if are_equal(held, &item) {
                /*@ proof { if comparing_is_being_one::<V>() { assert(values@[at as int] == item); } } @*/
                return;
            }
            if matches!(item.cmp(held), Ordering::Less) {
                break;
            }
        }
        at = at.saturating_add(1);
    }
    /*@ let ghost before = values@; let ghost kept = item; @*/
    values.insert(at, item);
    /*@
    proof {
        before.insert_ensures(at as int, kept);
        assert(values@[at as int] == kept);
        assert forall|one: V| #[trigger] values@.contains(one) <==> old(values)@.contains(one) || one == kept by {
            if values@.contains(one) {
                let place = choose|place: int| 0 <= place < values@.len() && values@[place] == one;
                if place < at {
                    assert(before[place] == one);
                } else if place > at {
                    assert(before[place - 1] == one);
                }
            }
            if old(values)@.contains(one) {
                let place = choose|place: int| 0 <= place < before.len() && before[place] == one;
                if place < at {
                    assert(values@[place] == one);
                } else {
                    assert(values@[place + 1] == one);
                }
            }
        }
    }
    @*/
}

/// For an unbounded input: the constants that guards and rules compare it with, each plus and minus one, and one fresh
/// value, in order. The fresh value is one that nothing compares it with.
pub fn input_candidates<V: InputValue>(constants: &[V]) -> Vec<V> /*@ named values @*/
/*@
    ensures
        terms_behave::<V>() ==> candidates_are(constants@, values@),
@*/
{
    let mut values: Vec<V> = Vec::new();
    for constant in /*@ it: @*/ constants.iter()
    /*@
        invariant
            terms_behave::<V>() ==> steps_around(constants@, it.index@ as int, values@),
    @*/
    {
        /*@ let ghost held = values@; let ghost at_constant = it.index@ as int; @*/
        /*@ proof { assert(constants@[at_constant] == *constant); } @*/
        let below = constant.minus_one();
        if let Some(below) = below {
            place_in_order(&mut values, below);
        }
        /*@ let ghost with_below = values@; @*/
        let copy = copy_of(constant);
        place_in_order(&mut values, copy);
        /*@ let ghost with_copy = values@; @*/
        let above = constant.plus_one();
        if let Some(above) = above {
            place_in_order(&mut values, above);
        }
        /*@
        proof {
            if terms_behave::<V>() {
                assert(with_below.contains(*constant) || true);
                assert(values@.contains(*constant)) by {
                    assert(with_copy.contains(*constant));
                }
                let stays = |one: V| held.contains(one) ==> values@.contains(one);
                assert forall|one: V| held.contains(one) implies values@.contains(one) by {
                    assert(with_below.contains(one));
                    assert(with_copy.contains(one));
                }
                assert forall|one: V| #[trigger] values@.contains(one) implies held.contains(one) || one == *constant
                    || Some(one) == (*constant).one_below() || Some(one) == (*constant).one_above() by {
                    if !(one == *constant || Some(one) == (*constant).one_above()) {
                        assert(with_copy.contains(one));
                        assert(with_below.contains(one));
                    }
                }
                assert forall|at: int| 0 <= at < at_constant + 1 implies {
                    &&& values@.contains(#[trigger] constants@[at])
                    &&& (constants@[at].one_below() matches Some(below) ==> values@.contains(below))
                    &&& (constants@[at].one_above() matches Some(above) ==> values@.contains(above))
                } by {
                    if at == at_constant {
                        if let Some(below) = (*constant).one_below() {
                            assert(with_below.contains(below));
                            assert(with_copy.contains(below));
                        }
                    }
                }
                assert forall|place: int| 0 <= place < values@.len() implies exists|at: int| {
                    &&& 0 <= at < at_constant + 1
                    &&& (#[trigger] values@[place] == constants@[at]
                        || Some(values@[place]) == constants@[at].one_below()
                        || Some(values@[place]) == constants@[at].one_above())
                } by {
                    let one = values@[place];
                    assert(values@.contains(one));
                    if held.contains(one) {
                        let found = choose|found: int| 0 <= found < held.len() && held[found] == one;
                        let at = choose|at: int| {
                            &&& 0 <= at < at_constant
                            &&& (#[trigger] held[found] == constants@[at]
                                || Some(held[found]) == constants@[at].one_below()
                                || Some(held[found]) == constants@[at].one_above())
                        };
                        assert(values@[place] == held[found]);
                    } else {
                        assert(values@[place] == constants@[at_constant] || Some(values@[place]) == constants@[at_constant].one_below() || Some(values@[place]) == constants@[at_constant].one_above());
                    }
                }
            }
        }
        @*/
    }
    /*@ let ghost around = values@; @*/
    let fresh = match (values.first(), values.last()) {
        (Some(smallest), Some(largest)) => match largest.plus_one() {
            Some(above) => Some(above),
            None => smallest.minus_one(),
        },
        _ => Some(V::first()),
    };
    /*@
    proof {
        if around.len() > 0 {
            assert(values@.first() == around[0]);
        }
        assert(fresh == fresh_after(around));
    }
    @*/
    if let Some(fresh) = fresh {
        place_in_order(&mut values, fresh);
    }
    /*@
    proof {
        if terms_behave::<V>() {
            assert(steps_around(constants@, constants@.len() as int, around));
            assert forall|one: V| #[trigger] values@.contains(one) <==> around.contains(one) || fresh_after(around) == Some(one) by {
            }
            assert(candidates_are(constants@, values@));
        }
    }
    @*/
    values
}

/// Every id an input may name: each of the type's records here, one id no record has and, for a first move, one more
/// that no record has yet.
fn id_candidates<V: InputValue>(slots: core::ops::Range<usize>, slot_count: usize, first_move: bool) -> Vec<V> /*@ named values @*/
/*@ ensures ids_are(values@, slots.start, slots.end, slot_count, first_move), @*/
{
    let mut values: Vec<V> = Vec::new();
    let mut slot = slots.start;
    while slot < slots.end
    /*@
        invariant
            slots.start <= slot,
            slot == slots.start || slot <= slots.end,
            values@.len() == slot - slots.start,
            forall|at: int| 0 <= at < slot - slots.start ==> #[trigger] values@[at] == V::of_slot((slots.start + at) as usize),
        decreases slots.end - slot,
    @*/
    {
        /*@ let ghost held = values@; @*/
        values.push(V::id(slot));
        /*@
        proof {
            assert forall|at: int| 0 <= at < slot + 1 - slots.start implies #[trigger] values@[at] == V::of_slot((slots.start + at) as usize) by {
                if at < held.len() {
                    assert(values@[at] == held[at]);
                }
            }
        }
        @*/
        slot = slot.saturating_add(1);
    }
    /*@ let ghost held = values@; @*/
    values.push(V::id(slot_count));
    /*@ let ghost with_one = values@; @*/
    if first_move {
        let past = slot_count.saturating_add(1);
        /*@ proof { assert(past == (if slot_count + 1 > usize::MAX { usize::MAX } else { (slot_count + 1) as usize })); } @*/
        values.push(V::id(past));
    }
    /*@
    proof {
        let count = held.len() as int;
        assert(count == (if slots.end >= slots.start { slots.end - slots.start } else { 0int }));
        assert(values@[count] == with_one[count]);
        assert forall|at: int| 0 <= at < count implies #[trigger] values@[at] == V::of_slot((slots.start + at) as usize) by {
            assert(values@[at] == with_one[at]);
            assert(with_one[at] == held[at]);
        }
    }
    @*/
    values
}

/*@
/// The search of one of these rules holds this type.
pub open spec fn a_rule_reaches<V>(facts: AppFacts<V>, count: int, one: usize) -> bool {
    exists|rule: int, types: Seq<usize>| {
        &&& 0 <= rule < count
        &&& #[trigger] is_reach_of(facts.messages@, facts.rules@[rule].mentions@, facts.rules@[rule].compares@, types)
        &&& types.contains(one)
    }
}

/// One of these sets holds this type.
pub open spec fn a_set_holds(sets: Seq<Vec<usize>>, one: usize) -> bool {
    exists|set: int| 0 <= set < sets.len() && (#[trigger] sets[set])@.contains(one)
}

/// Each of these sets is what a search holds that starts from a type that sends.
pub open spec fn are_reaches_of_senders<V>(facts: AppFacts<V>, sets: Seq<Vec<usize>>) -> bool {
    forall|set: int| 0 <= set < sets.len() ==> exists|at: int| {
        &&& 0 <= at < facts.messages@.len()
        &&& is_reach_of(facts.messages@, seq![(#[trigger] facts.messages@[at]).0], Seq::<usize>::empty(), (#[trigger] sets[set])@)
    }
}
@*/

/// Each set of types that messages connect and that no rule's search holds.
fn sends_left_over<V>(facts: &AppFacts<V>) -> Vec<Vec<usize>> /*@ named sets @*/
/*@
    ensures
        are_reaches_of_senders(*facts, sets@),
        forall|at: int| 0 <= at < facts.messages@.len() ==> a_rule_reaches(*facts, facts.rules@.len() as int, (#[trigger] facts.messages@[at]).0)
            || a_set_holds(sets@, facts.messages@[at].0),
@*/
{
    let mut reached: Vec<usize> = Vec::new();
    for rule in /*@ it: @*/ facts.rules.iter()
    /*@
        invariant
            forall|one: usize| #[trigger] reached@.contains(one) ==> a_rule_reaches(*facts, it.index@ as int, one),
    @*/
    {
        /*@ let ghost held = reached@; let ghost at_rule = it.index@ as int; @*/
        /*@ proof { assert(facts.rules@[at_rule] == *rule); } @*/
        let types = types_of(facts, rule);
        add_missing(&mut reached, types.as_slice());
        /*@
        proof {
            assert forall|one: usize| #[trigger] reached@.contains(one) implies a_rule_reaches(*facts, at_rule + 1, one) by {
                if types@.contains(one) {
                    assert(is_reach_of(facts.messages@, facts.rules@[at_rule].mentions@, facts.rules@[at_rule].compares@, types@));
                } else {
                    assert(a_rule_reaches(*facts, at_rule, one));
                    let (r, t) = choose|r: int, t: Seq<usize>| {
                        &&& 0 <= r < at_rule
                        &&& #[trigger] is_reach_of(facts.messages@, facts.rules@[r].mentions@, facts.rules@[r].compares@, t)
                        &&& t.contains(one)
                    };
                    assert(is_reach_of(facts.messages@, facts.rules@[r].mentions@, facts.rules@[r].compares@, t));
                }
            }
        }
        @*/
    }
    let mut sets: Vec<Vec<usize>> = Vec::new();
    for message in /*@ it: @*/ facts.messages.iter()
    /*@
        invariant
            are_reaches_of_senders(*facts, sets@),
            forall|one: usize| #[trigger] reached@.contains(one) ==> a_rule_reaches(*facts, facts.rules@.len() as int, one) || a_set_holds(sets@, one),
            forall|at: int| 0 <= at < it.index@ ==> reached@.contains((#[trigger] facts.messages@[at]).0),
    @*/
    {
        /*@ let ghost held = reached@; let ghost at_message = it.index@ as int; let ghost before = sets@; @*/
        /*@ proof { assert(facts.messages@[at_message] == *message); } @*/
        let from = message.0;
        if !is_among(reached.as_slice(), from) {
            let starts = [from];
            let starts = starts.as_slice();
            let nothing: Vec<usize> = Vec::new();
            /*@ proof { assert(starts@ =~= seq![from]); assert(nothing@ =~= Seq::<usize>::empty()); } @*/
            let set = reach_from(facts.messages.as_slice(), starts, nothing.as_slice());
            add_missing(&mut reached, set.as_slice());
            /*@ let ghost kept = set@; @*/
            sets.push(set);
            /*@
            proof {
                let at_set = before.len() as int;
                assert(sets@[at_set]@ == kept);
                assert(starts@.contains(from)) by { assert(starts@[0] == from); }
                assert(named_in(starts@, nothing@, from));
                assert(kept.contains(from));
                assert forall|set: int| 0 <= set < sets@.len() implies exists|at: int| {
                    &&& 0 <= at < facts.messages@.len()
                    &&& is_reach_of(facts.messages@, seq![(#[trigger] facts.messages@[at]).0], Seq::<usize>::empty(), (#[trigger] sets@[set])@)
                } by {
                    if set < at_set {
                        assert(sets@[set] == before[set]);
                        let at = choose|at: int| {
                            &&& 0 <= at < facts.messages@.len()
                            &&& is_reach_of(facts.messages@, seq![(#[trigger] facts.messages@[at]).0], Seq::<usize>::empty(), (#[trigger] before[set])@)
                        };
                        assert(is_reach_of(facts.messages@, seq![facts.messages@[at].0], Seq::<usize>::empty(), sets@[set]@));
                    } else {
                        assert(is_reach_of(facts.messages@, seq![facts.messages@[at_message].0], Seq::<usize>::empty(), sets@[set]@));
                    }
                }
                assert forall|one: usize| #[trigger] reached@.contains(one) implies a_rule_reaches(*facts, facts.rules@.len() as int, one) || a_set_holds(sets@, one) by {
                    if kept.contains(one) {
                        assert(sets@[at_set]@.contains(one));
                    } else {
                        assert(held.contains(one));
                        if a_set_holds(before, one) {
                            let set = choose|set: int| 0 <= set < before.len() && (#[trigger] before[set])@.contains(one);
                            assert(sets@[set] == before[set]);
                        }
                    }
                }
            }
            @*/
        }
        /*@
        proof {
            assert forall|at: int| 0 <= at < at_message + 1 implies reached@.contains((#[trigger] facts.messages@[at]).0) by {
                if at < at_message {
                    assert(held.contains(facts.messages@[at].0));
                }
            }
        }
        @*/
    }
    /*@
    proof {
        assert forall|at: int| 0 <= at < facts.messages@.len() implies a_rule_reaches(*facts, facts.rules@.len() as int, (#[trigger] facts.messages@[at]).0)
            || a_set_holds(sets@, facts.messages@[at].0) by {
            assert(reached@.contains(facts.messages@[at].0));
        }
    }
    @*/
    sets
}

/*@ } @*/

/// A send with no path claims its receiver never refuses it, whether or not any rule's search gets to it
/// (S-WORK-12). So each set of types that messages connect and that no rule's search holds is searched
/// as a rule naming them all would be, named for them.
pub fn sends_no_rule_reaches<V>(facts: &AppFacts<V>) -> Vec<RuleFacts> {
    let mut unreached = Vec::new();
    for mentions in sends_left_over(facts) {
        let names = mentions
            .iter()
            .filter_map(|record_type| facts.record_types.get(*record_type));
        let names: Vec<&str> = names.map(String::as_str).collect();
        unreached.push(RuleFacts {
            name: alloc::format!("the sends of {}", names.join(", ")),
            kind: RuleKind::Safety,
            mentions,
            compares: Vec::new(),
            at_least: 0,
        });
    }
    unreached
}

/*@ data { @*/

/// How many records of a type one search holds, by what its rule says of that type.
pub struct RecordsEach {
    pub compares: usize,
    pub mentions: usize,
    pub connected: usize,
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// How many records of this type this rule's search holds.
pub open spec fn count_for(rule: RuleFacts, each: RecordsEach, record_type: usize) -> usize {
    if rule.compares@.contains(record_type) {
        each.compares
    } else if rule.mentions@.contains(record_type) {
        each.mentions
    } else {
        each.connected
    }
}

/// These slots hold each of these types in turn, as many of each as this rule's search does.
pub open spec fn slots_hold(rule: RuleFacts, each: RecordsEach, types: Seq<usize>, records: Seq<RecordSlots>, count: int, next: usize) -> bool {
    &&& records.len() == count
    &&& forall|at: int| 0 <= at < count ==> {
        &&& (#[trigger] records[at]).record_type == types[at]
        &&& records[at].count == count_for(rule, each, types[at])
    }
    &&& count > 0 ==> records[0].first_slot == 0
    &&& forall|at: int| 0 <= at < count - 1 ==> (#[trigger] records[at + 1]).first_slot as int == most_of_a_usize(records[at].first_slot + records[at].count)
    &&& next as int == if count == 0 { 0 } else { most_of_a_usize(records[count - 1].first_slot + records[count - 1].count) }
}

pub open spec fn most_of_a_usize(total: int) -> int {
    if total > usize::MAX { usize::MAX as int } else { total }
}

/// The types these slots hold.
pub open spec fn types_in(records: Seq<RecordSlots>) -> Seq<usize> {
    Seq::new(records.len(), |at: int| records[at].record_type)
}

/// The values a search tries for an input of this kind, over these slots.
pub open spec fn values_are<V: InputValue>(kind: InputKind<V>, records: Seq<RecordSlots>, slot_count: usize, values: Seq<V>) -> bool {
    match kind {
        InputKind::Unbounded { constants } => candidates_are(constants@, values),
        InputKind::Wide { small_set } => values == small_set@,
        InputKind::Id { record_type, first_move } => exists|first: usize, past: usize| {
            &&& #[trigger] slots_are(records, record_type, first, past)
            &&& ids_are(values, first, past, slot_count, first_move)
        },
    }
}

/// What one rule's search runs over: S-VERIFY-04's records, of every type it reaches, and for each input the values it
/// tries.
pub open spec fn instance_is<V: InputValue>(facts: AppFacts<V>, rule: RuleFacts, each: RecordsEach, instance: Instance<V>) -> bool {
    let records = instance.records@;
    let types = types_in(records);
    &&& is_reach_of(facts.messages@, rule.mentions@, rule.compares@, types)
    &&& instance.inputs@.len() == facts.inputs@.len()
    &&& exists|next: usize| {
        &&& #[trigger] slots_hold(rule, each, types, records, records.len() as int, next)
        &&& forall|at: int| 0 <= at < facts.inputs@.len() ==> {
            &&& (#[trigger] instance.inputs@[at]).input == at
            &&& terms_behave::<V>() ==> values_are(facts.inputs@[at].kind, records, next, instance.inputs@[at].values@)
        }
    }
}
@*/

/// A copy of each of these.
fn copies_of<V: Clone>(items: &[V]) -> Vec<V> /*@ named made @*/
/*@ ensures copies_are_the_term::<V>() ==> made@ == items@, @*/
{
    let mut made: Vec<V> = Vec::new();
    for item in /*@ it: @*/ items.iter()
    /*@
        invariant
            copies_are_the_term::<V>() ==> made@ =~= items@.take(it.index@ as int),
    @*/
    {
        /*@ let ghost at = it.index@ as int; let ghost held = made@; @*/
        /*@ proof { assert(items@[at] == *item); } @*/
        made.push(copy_of(item));
        /*@
        proof {
            if copies_are_the_term::<V>() {
                assert(items@.take(at + 1) =~= items@.take(at).push(*item));
            }
        }
        @*/
    }
    /*@ proof { assert(items@.take(items@.len() as int) =~= items@); } @*/
    made
}

/// The records of one rule's search.
fn slots_for(rule: &RuleFacts, each: &RecordsEach, types: &[usize]) -> (Vec<RecordSlots>, usize) /*@ named made @*/
/*@
    ensures
        slots_hold(*rule, *each, types@, made.0@, types@.len() as int, made.1),
@*/
{
    let mut first_slot: usize = 0;
    let mut records: Vec<RecordSlots> = Vec::new();
    for record_type in /*@ it: @*/ types.iter()
    /*@
        invariant
            slots_hold(*rule, *each, types@, records@, it.index@ as int, first_slot),
    @*/
    {
        /*@ let ghost held = records@; let ghost at = it.index@ as int; let ghost next_was = first_slot; @*/
        /*@ proof { assert(types@[at] == *record_type); } @*/
        let count = if is_among(rule.compares.as_slice(), *record_type) {
            each.compares
        } else if is_among(rule.mentions.as_slice(), *record_type) {
            each.mentions
        } else {
            each.connected
        };
        records.push(RecordSlots {
            record_type: *record_type,
            first_slot,
            count,
        });
        first_slot = first_slot.saturating_add(count);
        /*@
        proof {
            assert forall|place: int| 0 <= place < at + 1 implies {
                &&& (#[trigger] records@[place]).record_type == types@[place]
                &&& records@[place].count == count_for(*rule, *each, types@[place])
            } by {
                if place < at {
                    assert(records@[place] == held[place]);
                }
            }
            assert forall|place: int| 0 <= place < at + 1 - 1 implies (#[trigger] records@[place + 1]).first_slot as int == most_of_a_usize(records@[place].first_slot + records@[place].count) by {
                assert(records@[place] == held[place]);
                if place + 1 < at {
                    assert(records@[place + 1] == held[place + 1]);
                }
            }
            if at > 0 {
                assert(records@[0] == held[0]);
            }
        }
        @*/
    }
    (records, first_slot)
}

/// The records and input values of one rule's search: at least 2 records of each type it mentions, 3
/// when it compares records of that type and 1 of every other type connected by messages, and for each
/// input the values it tries.
fn instance_with<V: InputValue>(facts: &AppFacts<V>, rule: &RuleFacts, each: &RecordsEach) -> Instance<V> /*@ named instance @*/
/*@ ensures instance_is(*facts, *rule, *each, instance), @*/
{
    let types = types_of(facts, rule);
    let (records, first_slot) = slots_for(rule, each, types.as_slice());
    let mut instance = Instance {
        records,
        inputs: Vec::new(),
    };
    /*@
    let ghost kept = instance.records@;
    proof {
        assert(types_in(kept) =~= types@);
        assert(slots_hold(*rule, *each, types_in(kept), kept, kept.len() as int, first_slot));
    }
    @*/
    let mut input: usize = 0;
    while input < facts.inputs.len()
    /*@
        invariant
            instance.records@ == kept,
            input <= facts.inputs@.len(),
            instance.inputs@.len() == input,
            slots_hold(*rule, *each, types_in(kept), kept, kept.len() as int, first_slot),
            forall|at: int| 0 <= at < input ==> (#[trigger] instance.inputs@[at]).input == at
                && (terms_behave::<V>() ==> values_are(facts.inputs@[at].kind, kept, first_slot, instance.inputs@[at].values@)),
        decreases facts.inputs@.len() - input,
    @*/
    {
        /*@ let ghost held = instance.inputs@; @*/
        let Some(asked) = facts.inputs.as_slice().get(input) else {
            return instance;
        };
        /*@ proof { assert(facts.inputs@[input as int] == *asked); } @*/
        let values = match &asked.kind {
            InputKind::Unbounded { constants } => input_candidates(constants.as_slice()),
            InputKind::Wide { small_set } => copies_of(small_set.as_slice()),
            InputKind::Id {
                record_type,
                first_move,
            } => id_candidates(instance.slots_of(*record_type), first_slot, *first_move),
        };
        instance.inputs.push(InputValues { input, values });
        /*@
        proof {
            assert forall|at: int| 0 <= at < input + 1 implies (#[trigger] instance.inputs@[at]).input == at
                && (terms_behave::<V>() ==> values_are(facts.inputs@[at].kind, kept, first_slot, instance.inputs@[at].values@)) by {
                if at < input {
                    assert(instance.inputs@[at] == held[at]);
                }
            }
        }
        @*/
        input = input.saturating_add(1);
    }
    /*@
    proof {
        assert(input == facts.inputs@.len());
        assert(slots_hold(*rule, *each, types_in(kept), kept, kept.len() as int, first_slot));
    }
    @*/
    instance
}

/*@ } @*/

/// The records and input values of one rule's search, by what S-VERIFY-04's limits say of its records.
pub fn instance_for<V: InputValue>(facts: &AppFacts<V>, rule: &RuleFacts) -> Instance<V> {
    let each = |limit: Limit<Count>| usize::try_from(limit.value().0).unwrap_or(usize::MAX);
    instance_with(
        facts,
        rule,
        // A rule that compares a count with a number takes more than that number to break, of what it names.
        &RecordsEach {
            compares: each(RECORDS_A_RULE_COMPARES).max(rule.at_least),
            mentions: each(RECORDS_A_RULE_MENTIONS).max(rule.at_least),
            connected: each(RECORDS_MESSAGES_CONNECT),
        },
    )
}

/*@ data { @*/

/// The renamings a search tries on each state, and the record types it had to leave out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamings {
    /// The identity comes first.
    pub all: Vec<Renaming>,
    pub not_renamed: Vec<usize>,
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// These are orders of this many slots from this one on: each holds as many, and only those.
pub open spec fn are_orders_of(orders: Seq<Vec<usize>>, first: int, count: int) -> bool {
    forall|at: int| 0 <= at < orders.len() ==> {
        &&& (#[trigger] orders[at])@.len() == count
        &&& forall|place: int| 0 <= place < count ==> first <= #[trigger] orders[at]@[place] < first + count
    }
}
@*/

/// Every order of one type's slots, with their own order first.
fn orders_of(records: &RecordSlots) -> Vec<Vec<usize>> /*@ named orders @*/
/*@
    ensures
        records.first_slot + records.count <= usize::MAX ==> are_orders_of(orders@, records.first_slot as int, records.count as int),
@*/
{
    let mut orders: Vec<Vec<usize>> = Vec::new();
    orders.insert(0, Vec::new());
    /*@ let ghost first = records.first_slot as int; @*/
    let mut slot = records.first_slot;
    let past = records.first_slot.saturating_add(records.count);
    while slot < past
    /*@
        invariant
            first <= slot,
            first == records.first_slot,
            past == if first + records.count > usize::MAX { usize::MAX as int } else { first + records.count },
            slot == first || slot <= past,
            are_orders_of(orders@, first, slot - first),
        decreases past - slot,
    @*/
    {
        let mut longer: Vec<Vec<usize>> = Vec::new();
        for order in /*@ it: @*/ orders.iter()
        /*@
            invariant
                first <= slot < past,
                are_orders_of(longer@, first, slot + 1 - first),
                are_orders_of(orders@, first, slot - first),
        @*/
        {
            /*@ proof { assert(orders@[it.index@ as int] == *order); } @*/
            let mut left = order.len();
            let mut more = true;
            while more
            /*@
                invariant
                    left <= order@.len(),
                    order@.len() == slot - first,
                    forall|place: int| 0 <= place < slot - first ==> first <= #[trigger] order@[place] < first + (slot - first),
                    first <= slot < past,
                    are_orders_of(longer@, first, slot + 1 - first),
                decreases left, if more { 1int } else { 0int },
            @*/
            {
                /*@ let ghost held = longer@; @*/
                let next = with_slot_at(order.as_slice(), left, slot);
                /*@ let ghost made = next@; @*/
                longer.push(next);
                /*@
                proof {
                    assert forall|at: int| 0 <= at < longer@.len() implies {
                        &&& (#[trigger] longer@[at])@.len() == slot + 1 - first
                        &&& forall|place: int| 0 <= place < slot + 1 - first ==> first <= #[trigger] longer@[at]@[place] < first + (slot + 1 - first)
                    } by {
                        if at < held.len() {
                            assert(longer@[at] == held[at]);
                        } else {
                            assert(longer@[at]@ == made);
                            order@.insert_ensures(left as int, slot);
                            assert forall|place: int| 0 <= place < slot + 1 - first implies first <= #[trigger] made[place] < first + (slot + 1 - first) by {
                                if place > left {
                                    assert(made[place] == order@[place - 1]);
                                } else if place < left {
                                    assert(made[place] == order@[place]);
                                }
                            }
                        }
                    }
                }
                @*/
                if left == 0 {
                    more = false;
                } else {
                    left = left.saturating_sub(1);
                }
            }
        }
        orders = longer;
        slot = slot.saturating_add(1);
    }
    orders
}

/// This order with this slot put in at this place.
fn with_slot_at(order: &[usize], at: usize, slot: usize) -> Vec<usize> /*@ named made @*/
/*@
    requires
        at <= order@.len(),
    ensures
        made@ == order@.insert(at as int, slot),
@*/
{
    let mut made: Vec<usize> = Vec::new();
    let mut place: usize = 0;
    while place < order.len()
    /*@
        invariant
            place <= order@.len(),
            at <= order@.len(),
            made@ =~= order@.take(place as int),
        decreases order@.len() - place,
    @*/
    {
        if let Some(item) = order.get(place) {
            made.push(*item);
            /*@ proof { assert(order@.take(place + 1) =~= order@.take(place as int).push(*item)); assert(order@[place as int] == *item); } @*/
        }
        place = place.saturating_add(1);
    }
    /*@ proof { assert(order@.take(order@.len() as int) =~= order@); } @*/
    made.insert(at, slot);
    made
}

/// This goes as `forward` does, but for one type's slots, which go as `order` says.
fn with_order(forward: &[usize], first: usize, order: &[usize]) -> Vec<usize> /*@ named made @*/
/*@
    requires
        first + order@.len() <= forward@.len(),
    ensures
        made@.len() == forward@.len(),
        forall|slot: int| 0 <= slot < forward@.len() ==> #[trigger] made@[slot] == if first <= slot < first + order@.len() { order@[slot - first] } else { forward@[slot] },
@*/
{
    let mut made: Vec<usize> = Vec::new();
    let mut slot: usize = 0;
    let length = forward.len();
    let past = first.saturating_add(order.len());
    /*@ proof { assert(length as int == forward@.len()); assert(past == first + order@.len()); } @*/
    while slot < length
    /*@
        invariant
            slot <= forward@.len(),
            first + order@.len() <= forward@.len(),
            past == first + order@.len(),
            length == forward@.len(),
            made@.len() == slot,
            forall|at: int| 0 <= at < slot ==> #[trigger] made@[at] == if first <= at < first + order@.len() { order@[at - first] } else { forward@[at] },
        decreases forward@.len() - slot,
    @*/
    {
        /*@ let ghost held = made@; @*/
        let from_order = if first <= slot && slot < past {
            order.get(slot.saturating_sub(first))
        } else {
            forward.get(slot)
        };
        made.push(match from_order {
            Some(target) => *target,
            None => slot,
        });
        /*@
        proof {
            assert forall|at: int| 0 <= at < slot + 1 implies #[trigger] made@[at] == if first <= at < first + order@.len() { order@[at - first] } else { forward@[at] } by {
                if at < slot {
                    assert(made@[at] == held[at]);
                }
            }
        }
        @*/
        slot = slot.saturating_add(1);
    }
    made
}

/// The slots of an instance, each where it is.
fn own_slots(count: usize) -> Vec<usize> /*@ named slots @*/
/*@
    ensures
        slots@.len() == count,
        are_their_own(slots@),
@*/
{
    let mut slots: Vec<usize> = Vec::new();
    let mut slot: usize = 0;
    while slot < count
    /*@
        invariant
            slot <= count,
            slots@.len() == slot,
            are_their_own(slots@),
        decreases count - slot,
    @*/
    {
        /*@ let ghost held = slots@; @*/
        slots.push(slot);
        /*@
        proof {
            assert forall|at: int| 0 <= at < slot + 1 implies #[trigger] slots@[at] == at by {
                if at < slot {
                    assert(slots@[at] == held[at]);
                }
            }
        }
        @*/
        slot = slot.saturating_add(1);
    }
    slots
}

/// A copy of these numbers, which are their own copies.
fn numbers_again(numbers: &[usize]) -> Vec<usize> /*@ named made @*/
/*@ ensures made@ == numbers@, @*/
{
    let mut made: Vec<usize> = Vec::new();
    for number in /*@ it: @*/ numbers.iter()
    /*@ invariant made@ =~= numbers@.take(it.index@ as int), @*/
    {
        /*@ proof { assert(numbers@[it.index@ as int] == *number); assert(numbers@.take(it.index@ + 1) =~= numbers@.take(it.index@ as int).push(*number)); } @*/
        made.push(*number);
    }
    /*@ proof { assert(numbers@.take(numbers@.len() as int) =~= numbers@); } @*/
    made
}

/// How many orders this many records have, times how many renamings there are so far, if that fits under this most.
fn fits_with(count: usize, so_far: usize, most: usize) -> bool {
    let mut total = so_far;
    let mut n: usize = 1;
    while n <= count
    /*@ decreases count - n, @*/
    {
        total = match total.checked_mul(n) {
            Some(more) if more <= most => more,
            _ => return false,
        };
        if n == count {
            return true;
        }
        n = n.saturating_add(1);
    }
    total <= most
}

/// Every renaming of records within their types, as far as this most allows. Renaming fewer types is as sound as
/// renaming them all and only costs states, so the types past it stay as they are.
fn renamings_up_to<V>(instance: &Instance<V>, most: usize) -> Renamings /*@ named made @*/
/*@
    ensures
        forall|at: int| 0 <= at < made.all@.len() ==> are_a_renaming(#[trigger] made.all@[at].sends()),
@*/
{
    let mut forwards: Vec<Vec<usize>> = Vec::new();
    forwards.insert(0, own_slots(instance.slot_count()));
    let mut not_renamed: Vec<usize> = Vec::new();
    for records in /*@ it: @*/ instance.records.iter() {
        if !fits_with(records.count, forwards.len(), most)
            || records.first_slot.saturating_add(records.count) > instance.slot_count()
        {
            not_renamed.push(records.record_type);
        } else {
            let orders = orders_of(records);
            let mut grown: Vec<Vec<usize>> = Vec::new();
            for forward in /*@ one: @*/ forwards.iter() {
                for order in /*@ two: @*/ orders.iter() {
                    let room = forward.len().saturating_sub(order.len());
                    if records.first_slot <= room && order.len() <= forward.len() {
                        grown.push(with_order(forward.as_slice(), records.first_slot, order.as_slice()));
                    }
                }
            }
            forwards = grown;
        }
    }
    let mut all: Vec<Renaming> = Vec::new();
    for forward in /*@ it: @*/ forwards.iter()
    /*@ invariant forall|at: int| 0 <= at < all@.len() ==> are_a_renaming(#[trigger] all@[at].sends()), @*/
    {
        if let Some(renaming) = Renaming::sending(numbers_again(forward.as_slice())) {
            /*@ let ghost held = all@; @*/
            all.push(renaming);
            /*@
            proof {
                assert forall|at: int| 0 <= at < all@.len() implies are_a_renaming(#[trigger] all@[at].sends()) by {
                    if at < held.len() {
                        assert(all@[at] == held[at]);
                    }
                }
            }
            @*/
        }
    }
    Renamings { all, not_renamed }
}

/*@ } @*/

/// Every renaming of records within their types, as far as `RENAMINGS_PER_STATE` allows.
pub fn renamings<V>(instance: &Instance<V>) -> Renamings {
    renamings_up_to(
        instance,
        usize::try_from(RENAMINGS_PER_STATE.value().0).unwrap_or(usize::MAX),
    )
}
