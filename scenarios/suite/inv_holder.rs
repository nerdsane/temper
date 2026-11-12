//! At most one holder's work is visible at any position of an actor's log: what the callers of one actor were told of
//! one position names one commit there. That is part of S-CLUSTER-05 and S-LOG-01, which it names in `covers` once a
//! plant shows it failing within the gate's seeds (run/unit-notes/new-dst-design.md): a reply fence that passes any owner
//! record (vendor/temperd/crates/ownership/src/actor.rs, `check_result`) was caught by it at seed 2 of seeds 0 to 9 on
//! the log-chain folder's world and workload, in a run never landed with the simulator's own checks set aside, but not
//! yet by the storm, whose one app, short runs and asks of moves alone give it no takeover to race a reply.
//!
//! A receipt, a repeat's receipt and a read each name the chain head of the position they say they reflect (S-LOG-07).
//! So two answers that name two heads at one position are two holders' work made visible at it: a holder that lost the
//! actor answered past the ownership check at the reply, or a takeover served a log that lacked a commit its callers
//! were told of, and committed something else there. What decides each answer is the kernel's own reading of it:
//! `chain_head_named`, `MoveReply` and `read_outcome`. This reads only the answers the one client heard; it keeps
//! nothing between steps.
use std::collections::BTreeMap;

use super::invariant::{Broken, Invariant, Observed, SpecId};
use temper_kernel::commit::MoveReply;
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, chain_head_named, read_outcome};
use temper_sim::Event;

pub struct OneHolderAtAPosition;

impl Invariant for OneHolderAtAPosition {
    fn name(&self) -> &'static str {
        "one_holder_at_a_position"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let mut told: BTreeMap<(&str, u64), Vec<u8>> = BTreeMap::new();
        for heard in seen.heard() {
            let Some(Event::Answered { reply, .. }) = &heard.ended else {
                continue;
            };
            let Some((position, head)) = named(&heard.actor, &heard.body, reply) else {
                continue;
            };
            match told.get(&(heard.actor.as_str(), position)) {
                Some(before) if *before != head => {
                    return Err(Broken {
                        invariant: self.name(),
                        what: format!(
                            "two answers of {} name two heads at position {position}: two holders' work is visible \
                             there",
                            heard.actor
                        ),
                    });
                }
                Some(_) => {}
                None => {
                    told.insert((heard.actor.as_str(), position), head);
                }
            }
        }
        Ok(())
    }
}

/// The position an answer says it reflects and the head it names there, if it names one: a move's receipt or its
/// repeat's, or a read that reflects a position.
fn named(actor: &str, body: &[u8], reply: &[u8]) -> Option<(u64, Vec<u8>)> {
    let head = chain_head_named(CallEnded::Replied(reply))?;
    let position = if ReadRequest::from_bytes(body).is_ok() {
        match read_outcome(actor, CallEnded::Replied(reply)) {
            ReadOutcome::Found { reflects, .. } | ReadOutcome::Absent { reflects } => reflects.position?,
            ReadOutcome::Failed { .. } => return None,
        }
    } else {
        match MoveReply::from_bytes(reply).ok()? {
            MoveReply::Applied { position } | MoveReply::Replayed { position } => position,
            MoveReply::Refused { .. } | MoveReply::BeforeItsKey { .. } => return None,
        }
    };
    Some((position, head))
}
