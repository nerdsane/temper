//! What a node's door does with a caller's request for an actor it does not hold, before anything claims it
//! (S-CLUSTER-02): it lists that actor's files, read-only. An actor with files loads as ever. On an actor with none, a
//! read, a move that is not a first move, or a first move the policy or the step refuses gets its answer here, under the
//! door its actor would ask, with no claim, activation or snapshot. A listing that failed says nothing of what is there,
//! so what a caller hears of it is a typed failure and never absent.
//!
//! That listing is `temperd_storage::names::Listing`, which does no I/O: a node asks the bucket what it says and tells it
//! what came, on a real bucket or on the simulator's, so what a node makes of the answer is one piece of code.

use temper_kernel::scope::{InputError, RunningScope};
use temper_kernel::served::NodeBundles;
use temper_kernel::{ActorMachine, MachineError, MakesMachine};

use crate::told_what_it_serves;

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
/// say, under the bundle this node holds of its app, on no rows.
pub fn at_the_door<M: MakesMachine>(
    given: &NodeBundles,
    running: Result<RunningScope, InputError>,
    has_files: Option<bool>,
    request: &[u8],
    now_ms: u64,
) -> AtTheDoor {
    match has_files {
        None => AtTheDoor::ListingFailed,
        Some(true) => AtTheDoor::ToTheActor,
        Some(false) => {
            let mut machine = M::machine();
            let told = machine.runs_in(running.clone()).and_then(|()| {
                told_what_it_serves(&mut machine, given, &running);
                if let Ok(running) = &running {
                    machine.answers_through(&temper_policy::CedarDoors, running);
                }
                machine.told_on_nothing(running.as_ref().ok(), request, now_ms)
            });
            match told {
                Ok(Some(reply)) => AtTheDoor::Answered(reply),
                Ok(None) => AtTheDoor::ToTheActor,
                Err(why) => AtTheDoor::Unreadable(why),
            }
        }
    }
}
