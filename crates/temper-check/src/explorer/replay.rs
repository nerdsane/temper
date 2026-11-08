//! What every reported path goes through before it counts: the step itself, one offered move at a
//! time. A path that does not replay refuses the bundle as a checker defect, so every bug the explorer
//! reports is a real run (S-VERIFY-04). `checks/49-core-proofs` proves this file with Verus (C-12).

use alloc::vec::Vec;

use temper_step::explore::{ExploreStep, Instance, Offers, RuleAt, Taken};

use super::report::Defect;

/*@ verus! { @*/

/*@
/// These states are what these moves give from this start, each move through the step, and each one the
/// state before it offers: the moves are a real run.
pub open spec fn is_real_run<S: Offers>(
    step: S,
    instance: Instance<S::Value>,
    start: S::State,
    moves: Seq<S::Move>,
    states: Seq<S::State>,
) -> bool {
    &&& states.len() == moves.len()
    &&& forall|at: int| 0 <= at < moves.len() ==> {
        let before = if at == 0 { start } else { states[at - 1] };
        &&& temper_step::explore::gives(step, before, moves[at], #[trigger] states[at])
        &&& is_among(step, instance, before, moves[at])
    }
}

/// Some move a state offers is this move, as its own `==` says.
pub open spec fn is_among<S: Offers>(step: S, instance: Instance<S::Value>, state: S::State, one_move: S::Move) -> bool {
    exists|offered: S::Move| {
        &&& temper_step::explore::offers(step, instance, state, offered)
        &&& #[trigger] call_ensures(S::Move::eq, (&offered, &one_move), true)
    }
}
@*/

fn offers_it<M: PartialEq>(offered: &[M], one_move: &M) -> bool /*@ named found @*/
/*@
    ensures
        found ==> exists|at: int| 0 <= at < offered@.len()
            && #[trigger] call_ensures(M::eq, (&offered@[at], one_move), true),
@*/
{
    for candidate in /*@ it: @*/ offered.iter() {
        if candidate.eq(one_move) {
            /*@ proof { assert(call_ensures(M::eq, (&offered@[it.index@ as int], one_move), true)); } @*/
            return true;
        }
    }
    false
}

/*@
/// What the explorer says when it reports a rule false: this run starts where a run may start, every move
/// of it is real, and the rule is broken in the state it ends in (C-12's "every bug it reports is a real
/// run"). It holds whatever the search did to find the run, renamings and all, and of any step function.
pub open spec fn is_a_bug<S: Offers>(
    step: S,
    instance: Instance<S::Value>,
    rule: usize,
    start: S::State,
    moves: Seq<S::Move>,
) -> bool {
    &&& temper_step::explore::starts_at::<S, S::Value, S::State>(step, instance).contains(start)
    &&& exists|states: Seq<S::State>| {
        &&& #[trigger] is_real_run(step, instance, start, moves, states)
        &&& temper_step::explore::says_of(step, rule, if states.len() == 0 { start } else { states.last() })
            == RuleAt::Broken
    }
}
@*/

/// The start of a run the explorer may report as breaking this rule: the start state at this place,
/// which has to be one, the moves replayed through the step from it, and the rule read where they end.
pub(super) fn run_that_breaks_the_rule<S: Offers>(
    step: &S,
    instance: &Instance<S::Value>,
    rule: usize,
    start_at: usize,
    moves: &[S::Move],
    taken: &mut Taken,
) -> Result<S::State, Defect> /*@ named start @*/
/*@
    ensures
        start matches Ok(start) ==> is_a_bug(*step, *instance, rule, start, moves@),
@*/
{
    let mut starts = step.start(instance);
    if start_at >= starts.len() {
        return Err(Defect::StateNotStored);
    }
    let start = starts.swap_remove(start_at);
    let states = match replay_taking(step, instance, &start, moves, taken) {
        Ok(states) => states,
        Err(_) => {
            return Err(Defect::DoesNotReplay { move_number: 0 });
        }
    };
    let at_the_end = match states.last() {
        Some(state) => step.rule_at(rule, state),
        None => step.rule_at(rule, &start),
    };
    if !matches!(at_the_end, RuleAt::Broken) {
        return Err(Defect::RuleNotBroken);
    }
    Ok(start)
}

fn does_not_replay(move_number: usize) -> Defect {
    Defect::DoesNotReplay {
        move_number: match u64::try_from(move_number) {
            Ok(move_number) => move_number,
            Err(_) => u64::MAX,
        },
    }
}

/// The state after each move in order, or why the moves don't run. A move must be one the state offers,
/// as well as one the step takes.
fn replay_taking<S: Offers>(
    step: &S,
    instance: &Instance<S::Value>,
    start: &S::State,
    moves: &[S::Move],
    taken: &mut Taken,
) -> Result<Vec<S::State>, usize> /*@ named replayed @*/
/*@
    ensures
        replayed matches Ok(states) ==> is_real_run(*step, *instance, *start, moves@, states@),
@*/
{
    let mut offered = Vec::new();
    let mut states: Vec<S::State> = Vec::new();
    for one_move in /*@ it: @*/ moves.iter()
    /*@
        invariant
            states@.len() == it.index@,
            forall|at: int| 0 <= at < it.index@ ==> {
                let before = if at == 0 { *start } else { states@[at - 1] };
                &&& temper_step::explore::gives(*step, before, moves@[at], #[trigger] states@[at])
                &&& is_among(*step, *instance, before, moves@[at])
            },
    @*/
    {
        let move_number = states.len();
        /*@ let ghost so_far = states@; @*/
        /*@ let ghost before = if it.index@ == 0 { *start } else { states@[it.index@ - 1] }; @*/
        let next = {
            let state = match states.last() {
                Some(state) => state,
                None => start,
            };
            step.offered(instance, state, &mut offered);
            if !offers_it(offered.as_slice(), one_move) {
                return Err(move_number);
            }
            let Some(next) = step.step(state, one_move, taken) else {
                return Err(move_number);
            };
            /*@
            proof {
                assert(*state == before);
                let at = choose|at: int| 0 <= at < offered@.len()
                    && #[trigger] call_ensures(S::Move::eq, (&offered@[at], one_move), true);
                assert(temper_step::explore::offers(*step, *instance, *state, offered@[at]));
                assert(is_among(*step, *instance, before, *one_move));
            }
            @*/
            next
        };
        states.push(next);
        /*@
        proof {
            assert forall|at: int| 0 <= at < it.index@ + 1 implies {
                let before = if at == 0 { *start } else { states@[at - 1] };
                &&& temper_step::explore::gives(*step, before, moves@[at], #[trigger] states@[at])
                &&& is_among(*step, *instance, before, moves@[at])
            } by {
                if at < it.index@ {
                    assert(states@[at] == so_far[at]);
                    if at > 0 {
                        assert(states@[at - 1] == so_far[at - 1]);
                    }
                }
            }
        }
        @*/
    }
    Ok(states)
}

/*@ } @*/

/// The state after each move in order, or why the moves don't run. A move must be one the state offers,
/// as well as one the step takes.
pub fn replay<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    start: &S::State,
    moves: &[S::Move],
) -> Result<Vec<S::State>, Defect> {
    let mut taken = Taken::none_of(step.facts().branches.len());
    replay_taking(step, instance, start, moves, &mut taken).map_err(does_not_replay)
}
