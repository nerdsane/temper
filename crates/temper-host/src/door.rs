//! What a node's door does with a caller's request for an actor it does not hold, before anything claims it
//! (S-CLUSTER-02): it lists that actor's files, read-only. An actor with files loads as ever. On an actor with none, a
//! read, a move that is not a first move, or a first move the policy or the step refuses gets its answer here, under the
//! door its actor would ask, with no claim, activation or snapshot. A listing that failed says nothing of what is there,
//! so what a caller hears of it is a typed failure and never absent.
//!
//! That listing is `temperd_storage::names::Listing`, which does no I/O: a node asks the bucket what it says and tells it
//! what came, on a real bucket or on the simulator's, so what a node makes of the answer is one piece of code.

use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::scope::{ActorScope, InputError, RunningScope, ScopeHandle};
use temper_kernel::served::FindsTables;
use temper_kernel::{ActorMachine, MachineError, MakesMachine, NodeRow};

use crate::pointers::board_key;
use crate::{AtItsTime, Given, told_what_it_serves};

/// What the door does with a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtTheDoor {
    /// It goes to the actor, which starts if it has to.
    ToTheActor,
    /// This is its reply, in the form the actor would have given it.
    Answered(Vec<u8>),
    /// The listing failed, so nothing can be said.
    ListingFailed,
    /// It does not read as anything an actor takes.
    Unreadable(MachineError),
}

/// What the door makes of this request for an actor of this scope, given what a listing of its files said: whether it
/// has any, or `None` if the listing failed. What it says of an actor with no files is that actor's own machine's to
/// say, under the bundle this node has adopted of its app's pointer, on no rows. Before it has read that pointer it has
/// nothing to say, so what is asked goes to the actor, whose start waits for the read. It is decided at this time on the
/// node's wall clock and this reading of its monotonic one, which the window of its app's grants counts on.
pub fn at_the_door<M: MakesMachine>(
    given: &Given,
    running: Result<RunningScope, InputError>,
    (has_files, on_board): (Option<bool>, impl Fn(&[u8]) -> Option<Vec<u8>>),
    request: &[u8],
    (now_ms, mono_ms): (u64, u64),
) -> AtTheDoor {
    match has_files {
        None => AtTheDoor::ListingFailed,
        Some(true) => AtTheDoor::ToTheActor,
        Some(false) => {
            let given = &AtItsTime(given, mono_ms);
            let held = running.as_ref().ok();
            let pointer = held.and_then(|one| on_board(&board_key(one, NodeRow::Pointer)?));
            // A control actor says what its own log says, so it waits for no read of it.
            let waits = |actor: &ScopeHandle<ActorScope>| {
                actor.scope().actor().as_str() != CONTROL_ACTOR && given.follows(&actor.app())
            };
            if matches!(held, Some(RunningScope::Actor(actor)) if waits(actor)) && pointer.is_none() {
                return AtTheDoor::ToTheActor;
            }
            let mut machine = M::machine();
            let told = machine.runs_in(running.clone()).and_then(|()| {
                told_what_it_serves(&mut machine, given, &running);
                machine.follow_the_pointer(pointer.as_deref(), given, &temper_policy::CedarDoors, held)?;
                if let Ok(running) = &running {
                    machine.answers_through(&temper_policy::CedarDoors, running);
                }
                machine.told_on_nothing(held, request, now_ms)
            });
            match told {
                Ok(Some(reply)) => AtTheDoor::Answered(reply),
                Ok(None) => AtTheDoor::ToTheActor,
                Err(why) => AtTheDoor::Unreadable(why),
            }
        }
    }
}
