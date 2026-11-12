//! What a caller was told is confirmed, every later answer sees: after a receipt at a position of an actor's log, a read
//! asked later reflects that position or a later one, a write asked later and applied is applied past it, and one
//! refused as of no such record was decided on that actor's log at that position or a later one: a refusal says the last
//! position of the log it was decided on, and is true of the log as far as that (S-COMMIT-02's default), so one at none,
//! or before the receipt's, was decided on a log that lacked a confirmed commit (S-COMMIT-02: "every answer names the
//! actor and log position it reflects", and absent is never built from an error).
//!
//! It names S-COMMIT-02 on another hand's plant it catches (run/unit-notes/suite-coverage.md):
//! plants/S-COMMIT-02/a-failed-listing-reads-as-no-files.patch, by the plant writer, where a door takes a failed listing
//! of an actor's files as one that found none, and a write on a record that exists is refused as of no such record at no
//! position. On work/suite-reads-defer-4 with it, seeds 0-63 on ws-8: this broke first at seeds 2, 6, 15, 22, 28, 36, 50,
//! 60 and 62, and on none of the 64 without it.
//! check = "a_storm_holds_every_invariant"
//! invariant = "a_later_answer_sees_a_receipt"
//! covers = ["S-COMMIT-02"] owner = "triage-t1"
//! route = "dst"
//!
//! It reads only the answers the one client heard, which asks one thing at a time, so an ask after another in what it
//! heard began after that one ended. A receipt is an `Applied` or `Replayed` reply to a move of a record, at the position
//! it names.
//! A read told failed claims it read nothing, so it is held to nothing. A read said absent at no position claims its
//! actor's log holds nothing, which after a receipt there breaks this: a request that reads at all names an id a record
//! can have (`ReadRequest::from_bytes` takes no other), so no answer to one is absent at none for any other cause. What
//! others hold already is left to them: that a receipt names a commit the bucket holds (scenarios/suite/audit.rs), and
//! that answers about one position name one commit there (inv_holder).
//!
//! Each answer is judged once, at the first look that sees it: an answer is judged by the receipts heard before it alone,
//! so a later look that finds every answer judged before still there and the same (`HeardSoFar`) would judge each of
//! them the same, and judges only those after them. What a look carries to the next is what judging those needs: how
//! many have been judged, and the furthest position a receipt among them names of each actor. If an answer judged before
//! is not there as it was, every answer is judged again from the first.
use std::collections::BTreeMap;
use std::sync::Mutex;

use temper_kernel::claims::GrantedMove;
use temper_kernel::commit::{AskedOfASet, Conditional, MoveReply, MoveRequest, RefusedFor};
use temper_kernel::outcome::{ReadOutcome, ReadRequest};
use temper_sim::Event;

use super::invariant::{Broken, Heard, HeardSoFar, Invariant, Observed, Sees, Snapshot, SpecId};

#[derive(Debug, Default)]
pub struct LaterAnswersSeeAReceipt {
    judged: Mutex<Furthest>,
}

/// The answers judged so far, from the first: the asks read, how many of them are judged, and the furthest position of
/// each actor a receipt among those names.
#[derive(Debug, Default)]
struct Furthest {
    asks: HeardSoFar,
    judged: usize,
    confirmed: BTreeMap<String, u64>,
}

impl Invariant for LaterAnswersSeeAReceipt {
    fn name(&self) -> &'static str {
        "a_later_answer_sees_a_receipt"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-COMMIT-02"]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.judge(seen)
    }
    /// What the client heard after the storm's last step, through the run's end, is held to the same rules.
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.judge(seen)
    }
}

impl LaterAnswersSeeAReceipt {
    /// Every answer the client has heard, in order, held to every receipt heard before it: each one no look has judged
    /// yet, held to what the answers before it left.
    fn judge(&self, seen: &dyn Sees) -> Result<(), Broken> {
        let broken = |what: String| Broken {
            invariant: self.name(),
            what,
        };
        let mut judged = self
            .judged
            .lock()
            .map_err(|_| broken("a check before this one panicked".to_owned()))?;
        let heard = seen.heard();
        let Furthest {
            asks,
            judged: so_far,
            confirmed,
        } = &mut *judged;
        // An answer judged before that is not there as it was: every answer is judged again.
        if asks.read(heard).is_none() {
            *so_far = 0;
            confirmed.clear();
        }
        for heard in heard.get(*so_far..).unwrap_or_default() {
            let reply = reply_to_a_move(heard).map_err(broken)?;
            if let Some(&past) = confirmed.get(heard.actor.as_str()) {
                match read_reflects(heard) {
                    Some(Some(reflects)) if reflects < past => {
                        return Err(broken(format!(
                            "a read of {} asked after a receipt at position {past} reflects position {reflects}",
                            heard.actor
                        )));
                    }
                    Some(None) => {
                        return Err(broken(format!(
                            "a read of {} asked after a receipt at position {past} was told absent at no position, as \
                             if its log held nothing",
                            heard.actor
                        )));
                    }
                    Some(Some(_)) | None => {}
                }
                match &reply {
                    Some((MoveReply::Applied { position }, _)) if *position <= past => {
                        return Err(broken(format!(
                            "a write on {} asked after a receipt at position {past} was applied at {position}",
                            heard.actor
                        )));
                    }
                    Some((
                        MoveReply::Refused {
                            reason: RefusedFor::NoSuchRecord,
                        },
                        decided_on,
                    )) if decided_on.is_none_or(|position| position < past) => {
                        return Err(broken(format!(
                            "a write on {} asked after a receipt at position {past} was refused as of no such record, \
                             decided on its log at {decided_on:?}",
                            heard.actor
                        )));
                    }
                    Some(_) | None => {}
                }
            }
            if let Some((MoveReply::Applied { position } | MoveReply::Replayed { position }, _)) = reply {
                let furthest = confirmed.entry(heard.actor.clone()).or_insert(position);
                *furthest = position.max(*furthest);
            }
            *so_far = so_far.saturating_add(1);
        }
        Ok(())
    }
}

/// This body asks a move of a record, in one of the kernel's forms for one: a `MoveRequest`, one under If-Match, one
/// with the grants of its claims, or one asked of a set, as a node's shell asks the record's actor (S-COMMIT-04).
fn is_a_move(body: &[u8]) -> bool {
    if MoveRequest::from_bytes(body).is_ok()
        || Conditional::from_bytes(body).is_ok()
        || GrantedMove::from_bytes(body).is_ok()
    {
        return true;
    }
    AskedOfASet::from_bytes(body).is_ok_and(|asked| is_a_move(&asked.asked))
}

/// What a read's answer says it reflects: found, or absent at a position (`Some(Some(position))`), or absent at none,
/// its log holding nothing (`Some(None)`). `None` for a read told failed, which claims nothing, and for what is no read
/// or was not answered.
fn read_reflects(heard: &Heard) -> Option<Option<u64>> {
    if ReadRequest::from_bytes(&heard.body).is_err() {
        return None;
    }
    match heard.ended.as_ref()?.read_outcome()? {
        ReadOutcome::Found { reflects, .. } | ReadOutcome::Absent { reflects } => Some(reflects.position),
        ReadOutcome::Failed { .. } => None,
    }
}

/// The reply a move's ask was answered with, and the last position of the log a refusal says it was decided on, if its
/// ask asked a move of a record and an answer came. Only such an ask's answer is read as a move's reply: a control
/// actor's, a platform log's or any other request's answer is none, whatever bytes it holds, so it names no receipt
/// here. An answer to a move that does not read as a move's reply is `Err`, and breaks this: it is no answer a move's
/// caller can be given.
fn reply_to_a_move(heard: &Heard) -> Result<Option<(MoveReply, Option<u64>)>, String> {
    if !is_a_move(&heard.body) {
        return Ok(None);
    }
    let Some(Event::Answered { reply, .. }) = heard.ended.as_ref() else {
        return Ok(None);
    };
    MoveReply::reflecting(reply).map(Some).map_err(|why| {
        format!(
            "an answer to a move on {} does not read as a move's reply: {why:?}",
            heard.actor
        )
    })
}
