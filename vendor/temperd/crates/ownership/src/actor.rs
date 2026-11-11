//! Claims, the ownership check and handoff.
use super::*;
use crate::probe::Probe as P;
use store::Condition;

#[derive(Debug)]
pub(super) struct Change {
    pub(super) actor: String,
    pub(super) target: Owner,
}

impl Ownership {
    pub(super) fn owner_read(&mut self, now: Now, actor: String, r: Response) {
        match r.object::<Owner>() {
            Ok(None) => self.propose_owner(now, actor, 0, Condition::Absent),
            Ok(Some((old, etag))) => match old.holder {
                Some(peer) if peer.node != self.process.node => {
                    self.read_peer(now, actor, peer.node, old, etag);
                }
                holder => {
                    self.hit(if holder.is_none() {
                        P::ClaimAfterHandoff
                    } else {
                        P::ClaimFromOwnNode
                    });
                    self.propose_owner(now, actor, old.epoch, Condition::Matches(etag));
                }
            },
            Err(e) => {
                self.hit(P::OwnerReadFailed);
                self.unload(actor, e);
            }
        }
    }
    fn read_peer(&mut self, now: Now, actor: String, peer: u64, old: Owner, etag: String) {
        self.send(
            now,
            Operation::get(lease_key(peer)),
            Pending::PeerRead { actor, old, etag },
        );
    }
    pub(super) fn peer_read(
        &mut self,
        now: Now,
        actor: String,
        old: Owner,
        etag: String,
        r: Response,
    ) {
        let node = old.holder.expect("a peer read follows a named owner").node;
        match r.object::<Lease>() {
            Ok(Some((lease, _))) if lease.holder.node != node => {
                self.hit(P::PeerLeaseInvalid);
                self.unload(actor, "invalid peer lease");
            }
            Ok(Some((lease, _))) if lease.expires_ms > now.wall_ms => {
                self.hit(P::PeerLeaseLive);
                self.actors.remove(&actor);
                self.out.push(Effect::Route {
                    actor,
                    node,
                    address: lease.address,
                });
            }
            Ok(_) => {
                self.hit(P::PeerLeaseExpired);
                self.propose_owner(now, actor, old.epoch, Condition::Matches(etag));
            }
            Err(e) => {
                self.hit(P::PeerReadFailed);
                self.unload(actor, e);
            }
        }
    }
    fn propose_owner(&mut self, now: Now, actor: String, old_epoch: u64, condition: Condition) {
        let Some(epoch) = old_epoch.checked_add(1) else {
            self.hit(P::EpochExhausted);
            self.unload(actor, "epoch exhausted");
            return;
        };
        self.change_owner(
            now,
            Change {
                actor,
                target: Owner {
                    holder: Some(self.process),
                    epoch,
                },
            },
            condition,
        );
    }
    fn change_owner(&mut self, now: Now, c: Change, condition: Condition) {
        let op = owner_write(&c.actor, condition, &c.target);
        self.send(now, op, Pending::OwnerWrite(c));
    }
    pub(super) fn owner_write(&mut self, now: Now, c: Change, r: Response) {
        match r {
            Response::Stored { etag } => self.confirm_owner(c, etag),
            Response::Conflict | Response::Contended if c.target.holder.is_some() => {
                self.hit(P::ClaimConflict);
                self.send(
                    now,
                    Operation::get(owner_key(&c.actor)),
                    Pending::OwnerRead(c.actor),
                );
            }
            Response::Conflict | Response::Contended => {
                self.hit(P::HandoffSuperseded);
                self.unload(c.actor, "handoff superseded");
            }
            _ => {
                self.hit(P::OwnerWriteUnknown);
                self.send(
                    now,
                    Operation::get(owner_key(&c.actor)),
                    Pending::OwnerResolve(c, 3),
                );
            }
        }
    }
    pub(super) fn owner_resolve(&mut self, now: Now, c: Change, tries: u8, r: Response) {
        match r.object::<Owner>() {
            Ok(Some((actual, tag))) if actual == c.target => {
                self.hit(P::OwnerWriteLandedUnseen);
                self.confirm_owner(c, tag);
            }
            Ok(Some((actual, etag))) if c.target.holder.is_some() => match actual.holder {
                // Another node won. Apply the claim table to what it wrote.
                Some(peer) if peer.node != self.process.node => {
                    self.hit(P::ClaimLostUnseen);
                    self.read_peer(now, c.actor, peer.node, actual, etag);
                }
                _ => {
                    self.hit(P::OwnerWriteUnconfirmed);
                    self.unload(c.actor, "conditional write could not be confirmed");
                }
            },
            Err(_) if tries > 1 => {
                self.hit(P::OwnerResolveRetried);
                self.send(
                    now,
                    Operation::get(owner_key(&c.actor)),
                    Pending::OwnerResolve(c, tries - 1),
                );
            }
            _ => {
                self.hit(P::OwnerWriteUnconfirmed);
                self.unload(c.actor, "conditional write could not be confirmed");
            }
        }
    }
    fn confirm_owner(&mut self, c: Change, etag: String) {
        let a = Activation {
            actor: c.actor.clone(),
            holder: self.process,
            epoch: c.target.epoch,
        };
        if c.target.holder.is_none() {
            self.hit(P::HandoffDone);
            self.actors.remove(&c.actor);
            self.out.push(Effect::HandedOff(a));
        } else {
            self.actors.insert(
                c.actor,
                Slot::Held(Actor {
                    activation: a.clone(),
                    etag,
                    restored: false,
                    durable: None,
                    last_txid: 0,
                    waiting: VecDeque::new(),
                    checking: false,
                    retry_at: None,
                    draining: false,
                    rechecking: false,
                }),
            );
            self.out.push(Effect::Restore(a));
        }
    }
    /// Its own request, because a rejected handoff unloads the actor, and here that could undo a
    /// claim that won a moment before. The epoch stays as it is: only a claim raises it.
    pub(super) fn give_up(&mut self, now: Now, actor: String, etag: String, epoch: u64) {
        if self.stops_at_expiry(now) {
            self.stop("lease expired");
        }
        let result = if !self.is_live() {
            self.reached.hit(P::GiveUpWhileNotLive);
            GiveUpResult::Unknown
        } else if self.actors.contains_key(&actor) {
            self.reached.hit(P::GiveUpWhileHeld);
            GiveUpResult::Changed
        } else {
            let target = Owner {
                holder: None,
                epoch,
            };
            let op = owner_write(&actor, Condition::Matches(etag), &target);
            self.send(now, op, Pending::GiveUpWrite { actor, target });
            return;
        };
        self.out.push(Effect::GaveUp { actor, result });
    }
    pub(super) fn give_up_write(&mut self, now: Now, actor: String, target: Owner, r: Response) {
        let result = match r {
            Response::Stored { .. } => GiveUpResult::Stored,
            Response::Conflict | Response::Contended => {
                self.reached.hit(P::GiveUpConflict);
                GiveUpResult::Changed
            }
            _ => {
                self.reached.hit(P::GiveUpWriteUnknown);
                self.send(
                    now,
                    Operation::get(owner_key(&actor)),
                    Pending::GiveUpResolve {
                        actor,
                        target,
                        tries: 3,
                    },
                );
                return;
            }
        };
        self.out.push(Effect::GaveUp { actor, result });
    }
    pub(super) fn give_up_resolve(
        &mut self,
        now: Now,
        actor: String,
        target: Owner,
        tries: u8,
        r: Response,
    ) {
        let result = match r.object::<Owner>() {
            Ok(Some((actual, _))) if actual == target => {
                self.reached.hit(P::GiveUpLandedUnseen);
                GiveUpResult::Stored
            }
            Ok(_) => GiveUpResult::Changed,
            Err(_) if tries > 1 => {
                self.reached.hit(P::GiveUpResolveRetried);
                self.send(
                    now,
                    Operation::get(owner_key(&actor)),
                    Pending::GiveUpResolve {
                        actor,
                        target,
                        tries: tries - 1,
                    },
                );
                return;
            }
            Err(_) => {
                self.reached.hit(P::GiveUpUnconfirmed);
                GiveUpResult::Unknown
            }
        };
        self.out.push(Effect::GaveUp { actor, result });
    }
    pub(super) fn progress(&mut self, now: Now, activation: &Activation) {
        let seam = self.seam;
        let Some(a) = self.held_mut(activation) else {
            return;
        };
        if a.checking || a.retry_at.is_some_and(|t| t > now.mono_ms) {
            return;
        }
        if a.rechecking {
            a.retry_at = None;
            a.checking = true;
            self.send(
                now,
                Operation::get(owner_key(&activation.actor)),
                Pending::Recheck(activation.clone()),
            );
            return;
        }
        let Some(durable) = a.durable else { return };
        a.retry_at = None;
        // Move the ready prefix into this specific GET. A later read can see the
        // same TXID but cannot join this batch while its GET is in flight.
        let mut batch = Vec::new();
        // A reply bound to the file after the stored one goes with it: that file is on its way.
        while let Some(&(reply, txid)) = a.waiting.front()
            && txid <= durable + 1
        {
            a.waiting.pop_front();
            batch.push(reply);
        }
        if !batch.is_empty() {
            a.checking = true;
            if seam {
                self.check_lease(now, activation, batch, durable);
            } else {
                self.check_owner(now, activation, batch, durable);
            }
        } else if a.draining && a.waiting.is_empty() && durable >= a.last_txid {
            a.checking = true;
            let tag = a.etag.clone();
            let c = Change {
                actor: activation.actor.clone(),
                target: Owner {
                    holder: None,
                    epoch: activation.epoch,
                },
            };
            self.change_owner(now, c, Condition::Matches(tag));
        }
    }
    /// Move this batch into a GET of the owner record. A later read can see the same TXID but cannot
    /// join it while it is in flight.
    pub(super) fn check_owner(
        &mut self,
        now: Now,
        activation: &Activation,
        batch: Vec<u64>,
        ready_txid: u64,
    ) {
        self.send(
            now,
            Operation::get(owner_key(&activation.actor)),
            Pending::Check {
                activation: activation.clone(),
                batch,
                ready_txid,
            },
        );
    }
    /// A read said nothing about ownership. The replies stay ready and wait for a fresh check. The
    /// lease timer bounds how long this can last.
    pub(super) fn check_again(
        &mut self,
        now: Now,
        activation: &Activation,
        batch: Vec<u64>,
        ready_txid: u64,
    ) {
        let retry_ms = self.timing.retry_ms;
        let Some(a) = self.held_mut(activation) else {
            return;
        };
        a.checking = false;
        a.retry_at = Some(now.mono_ms.saturating_add(retry_ms));
        for &reply in batch.iter().rev() {
            a.waiting.push_front((reply, ready_txid));
        }
        self.hit(P::CheckUnknown);
    }
    pub(super) fn check_result(
        &mut self,
        now: Now,
        check: RequestId,
        activation: &Activation,
        batch: Vec<u64>,
        ready_txid: u64,
        r: Response,
    ) {
        if self.held_mut(activation).is_none() {
            return;
        }
        let expected = Owner {
            holder: Some(activation.holder),
            epoch: activation.epoch,
        };
        let failed = matches!(r, Response::Failed(_));
        let parsed = r.object::<Owner>();
        // A record that came back torn says no more about ownership than a read that failed.
        if failed || (self.seam && parsed.is_err()) {
            self.check_again(now, activation, batch, ready_txid);
            return;
        }
        let Some(a) = self.held_mut(activation) else {
            return;
        };
        match parsed {
            Ok(Some((actual, _))) if actual == expected => {
                a.checking = false;
                if batch.len() > 1 {
                    self.hit(P::BatchReleased);
                }
                self.out.push(Effect::Release {
                    check,
                    activation: activation.clone(),
                    replies: batch,
                });
                self.progress(now, activation);
            }
            _ => {
                self.hit(P::CheckFenced);
                self.unload(
                    activation.actor.clone(),
                    "ownership check did not confirm this activation",
                );
            }
        }
    }
}
