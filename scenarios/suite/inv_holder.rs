//! At most one holder's work is visible at any position of an actor's log: what the callers of one actor were told of
//! one position names one commit there. That is part of S-CLUSTER-05 and S-LOG-01. The commits storm shows it failing:
//! a plant in which each new holder's first write reads its actor's log one row short, so it is checked one row back and
//! commits over the last row's position (plantwriter-7d's, kept in the records as
//! run/logs/storms/plants-7d/a-new-holders-first-write-reads-its-log-one-row-short.patch), breaks this first on 18 of
//! that storm's 61 clean seeds 0-63 at main bbbf169cc's code, and other judges first on 25 more
//! (run/logs/storms/plants-7d-holder-v1-commits-*.log). It names nothing in `covers` all the same: both IDs are routed
//! `proven` (promises/routes.txt), so their program parts are checks of their own, and no suite covers line, which is
//! `dst`'s, can name them (docs/DST-CLAIMS.md). Before, a reply fence that passes any owner record
//! (vendor/temperd/crates/ownership/src/actor.rs, `check_result`) was caught by it at seed 2 of seeds 0 to 9 on the
//! log-chain folder's world and workload, in a run never landed with the simulator's own checks set aside.
//!
//! A receipt, a repeat's receipt and a read each name the chain head of the position they say they reflect (S-LOG-07).
//! So two answers that name two heads at one position are two holders' work made visible at it: a holder that lost the
//! actor answered past the ownership check at the reply, or a takeover served a log that lacked a commit its callers
//! were told of, and committed something else there. What decides each answer is the kernel's own reading of it:
//! `chain_head_named`, `MoveReply` and `read_outcome`. This reads only the answers the one client heard. Each is judged
//! once, at the first look that sees it: an answer is judged by the answers before it alone, and what the client heard
//! is only ever added to (`HeardLog`), so a later look judges only those after the ones it judged. A look carries to
//! the next only how many answers it has judged and the head the first of them to name each position named there.
//!
//! A record actor's log may be taken out before its one checkpoint (S-LOG-10), and a repeat of a key whose commit went
//! that way is still answered from the checkpoint's dedup entry, at its first position, but names an empty head there:
//! the log no longer holds that position, and its chain no longer covers it (S-LOG-07). Such an answer names no head,
//! so it is set aside, counted by name, only where some node's store of that actor holds `checkpoint/P` past its
//! position and no other checkpoint row (`taken_out_before`); an empty head anywhere else is compared as any head is.
//! (t-v2-actor-db-cap.)
//!
//! What it judged, for the seed's report (`judged`): each answer at a position an earlier answer named, which is the
//! one it can find two heads at; the first answer at a position is only kept, so it is counted beside, not judged.
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::invariant::{Broken, CHECKPOINT_ROWS, Invariant, Observed, SpecId, checkpoint_key};
use temper_kernel::commit::MoveReply;
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, chain_head_named, read_outcome};
use temper_sim::Event;

#[derive(Debug, Default)]
pub struct OneHolderAtAPosition {
    judged: RefCell<Heads>,
}

/// The answers judged so far, from the first: how many of them are judged, and the head the first of those to name each
/// position of an actor named there; and, for the report, how many named a position, and how many of those named one an
/// earlier answer had named.
#[derive(Debug, Default)]
struct Heads {
    judged: usize,
    heads: BTreeMap<(String, u64), Vec<u8>>,
    named: u64,
    named_again: u64,
    /// How many answers named an empty head at a position their actor's checkpoint took out (t-v2-actor-db-cap).
    taken_out: u64,
}

impl Invariant for OneHolderAtAPosition {
    fn name(&self) -> &'static str {
        "one_holder_at_a_position"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let mut judged = self.judged.try_borrow_mut().map_err(|_| Broken {
            invariant: self.name(),
            what: "this check's state is already in use by another look".to_owned(),
        })?;
        let heard = seen.heard();
        let Heads {
            judged: so_far,
            heads: told,
            named: named_one,
            named_again,
            taken_out,
        } = &mut *judged;
        for heard in heard.get(*so_far..).unwrap_or_default() {
            if let Some(Event::Answered { reply, .. }) = &heard.ended
                && let Some((position, head)) = named(&heard.actor, &heard.body, reply)
            {
                let at = (heard.actor.clone(), position);
                *named_one = named_one.saturating_add(1);
                if head.is_empty() && taken_out_before(seen, &heard.actor, position) {
                    *taken_out = taken_out.saturating_add(1);
                    *so_far = so_far.saturating_add(1);
                    continue;
                }
                match told.get(&at) {
                    Some(before) if *before != head => {
                        return Err(Broken {
                            invariant: self.name(),
                            what: format!(
                                "two answers of {} name two heads at position {position}: two holders' work is \
                                 visible there",
                                heard.actor
                            ),
                        });
                    }
                    Some(_) => *named_again = named_again.saturating_add(1),
                    None => {
                        told.insert(at, head);
                    }
                }
            }
            *so_far = so_far.saturating_add(1);
        }
        Ok(())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(heads) = self.judged.try_borrow() else {
            return vec![];
        };
        vec![("answers at a position an earlier answer named", heads.named_again)]
    }
    fn counted(&self) -> Option<String> {
        let heads = self.judged.try_borrow().ok()?;
        Some(format!(
            "{} answers named a position; set aside: {} naming no head at a position their actor's checkpoint took out",
            heads.named, heads.taken_out
        ))
    }
}

/// Whether some node's store of this actor holds `checkpoint/P` past this position and no other checkpoint row: the
/// commit there was taken out behind its one checkpoint (S-LOG-10), so an answer at it can name no head. A store whose
/// read fails says nothing here. Added for t-v2-actor-db-cap.
fn taken_out_before(seen: &Observed<'_>, actor: &str, position: u64) -> bool {
    seen.nodes().into_iter().any(|node| {
        let Ok(Some(keys)) = seen.checkpoints(node, actor) else {
            return false;
        };
        let [only] = keys.as_slice() else {
            return false;
        };
        checkpoint_position(only).is_some_and(|at| position < at)
    })
}

/// The position a checkpoint row's key names: [`CHECKPOINT_ROWS`] and the digits a log key holds after its prefix.
fn checkpoint_position(key: &[u8]) -> Option<u64> {
    let digits = key.strip_prefix(CHECKPOINT_ROWS)?;
    let position: u64 = core::str::from_utf8(digits).ok()?.parse().ok()?;
    (checkpoint_key(position) == key).then_some(position)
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
