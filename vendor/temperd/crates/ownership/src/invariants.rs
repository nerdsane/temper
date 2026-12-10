//! What holds after every step. [`Ownership::validate`] checks it, so a simulator can
//! stop a run at the first state that breaks a rule, before any audit sees the damage.
use super::*;

impl Ownership {
    /// Check the rules that hold after every [`Ownership::step`]. Reads only.
    ///
    /// # Errors
    /// The first rule the state breaks.
    pub fn validate(&self) -> Result<(), String> {
        self.validate_mode()?;
        self.validate_pending()?;
        for (actor, slot) in &self.actors {
            self.validate_slot(actor, slot)?;
        }
        Ok(())
    }

    fn validate_mode(&self) -> Result<(), String> {
        // A retry of the startup check waits only while the node starts, with no request of the check out.
        if self.check_again_at.is_some() {
            let check_out = self
                .pending
                .values()
                .any(|(_, p)| matches!(p, Pending::Probe(_) | Pending::LeaseRead));
            if self.mode != Mode::Starting || check_out {
                return Err(format!(
                    "a startup check retry waits in mode {:?}, a check request out: {check_out}",
                    self.mode
                ));
            }
        }
        let live = self.mode == Mode::Live;
        if live != self.lease.is_some() {
            return Err(format!(
                "mode {:?} with lease {}",
                self.mode,
                self.lease.is_some()
            ));
        }
        if !live && !self.actors.is_empty() {
            return Err(format!("mode {:?} holds actors", self.mode));
        }
        match self.mode {
            Mode::New | Mode::Stopped if !self.pending.is_empty() => {
                return Err(format!("mode {:?} has requests pending", self.mode));
            }
            // A stop leaves the flag as it was, and nothing reads it again.
            Mode::Stopped => return Ok(()),
            _ => {}
        }
        let lease_requests = self
            .pending
            .values()
            .filter(|(_, p)| matches!(p, Pending::LeaseWrite(_) | Pending::LeaseResolve(..)))
            .count();
        if lease_requests > 1 {
            return Err(format!("{lease_requests} lease writes pending"));
        }
        if self.lease_busy != (lease_requests == 1) {
            return Err(format!(
                "lease busy is {} with {lease_requests} lease writes pending",
                self.lease_busy
            ));
        }
        Ok(())
    }

    fn validate_pending(&self) -> Result<(), String> {
        for (id, (_, p)) in &self.pending {
            if id.process != self.process || id.sequence > self.next {
                return Err(format!("request {id:?} was not sent by this process"));
            }
            let slot = |actor: &str| self.actors.get(actor);
            let ok = match p {
                Pending::Probe(_) => self.mode == Mode::Starting,
                Pending::LeaseRead => {
                    self.mode == Mode::Starting || (self.seam && self.mode == Mode::Live)
                }
                Pending::LeaseWrite(_) | Pending::LeaseResolve(..) => {
                    matches!(self.mode, Mode::Starting | Mode::Live)
                }
                Pending::OwnerRead(actor) | Pending::PeerRead { actor, .. } => {
                    matches!(slot(actor), Some(Slot::Claiming))
                }
                Pending::OwnerWrite(c) | Pending::OwnerResolve(c, _) => match c.target.holder {
                    Some(_) => matches!(slot(&c.actor), Some(Slot::Claiming)),
                    // A handoff gives up the record of the activation it drains.
                    None => matches!(slot(&c.actor), Some(Slot::Held(a))
                        if a.draining && a.checking && a.activation.epoch == c.target.epoch),
                },
                // A give-up asks nothing of a slot. A claim racing it loses on the etag.
                Pending::GiveUpWrite { target, .. } => {
                    self.mode == Mode::Live && target.holder.is_none()
                }
                Pending::GiveUpResolve { target, tries, .. } => {
                    self.mode == Mode::Live && target.holder.is_none() && *tries > 0
                }
                Pending::Check {
                    activation, batch, ..
                }
                | Pending::CheckLease {
                    activation, batch, ..
                } => {
                    !batch.is_empty()
                        && matches!(slot(&activation.actor), Some(Slot::Held(a))
                            if a.activation == *activation && a.checking)
                }
                Pending::Recheck(activation) | Pending::ControlRead { activation, .. } => {
                    matches!(slot(&activation.actor), Some(Slot::Held(a))
                        if a.activation == *activation && a.checking && a.rechecking)
                }
                Pending::RevokeRead { .. }
                | Pending::RevokeWrite { .. }
                | Pending::AdoptWrite { .. }
                | Pending::SweepList(_)
                | Pending::SweepAdopted { .. }
                | Pending::SweepLease { .. } => self.seam_request_ok(),
            };
            if !ok {
                return Err(format!(
                    "request {id:?} ({p:?}) does not match its actor's state"
                ));
            }
        }
        Ok(())
    }

    fn validate_slot(&self, actor: &str, slot: &Slot) -> Result<(), String> {
        let requests = self
            .pending
            .values()
            .filter(|(_, p)| match p {
                Pending::OwnerRead(a) | Pending::PeerRead { actor: a, .. } => a == actor,
                Pending::OwnerWrite(c) | Pending::OwnerResolve(c, _) => c.actor == actor,
                Pending::Check { activation, .. }
                | Pending::CheckLease { activation, .. }
                | Pending::Recheck(activation)
                | Pending::ControlRead { activation, .. } => activation.actor == actor,
                _ => false,
            })
            .count();
        let a = match slot {
            Slot::Claiming if requests == 1 => return Ok(()),
            Slot::Claiming => {
                return Err(format!("claiming {actor} with {requests} requests pending"));
            }
            Slot::Held(a) => a,
        };
        if a.activation.actor != actor || a.activation.holder != self.process {
            return Err(format!("{actor} holds {:?}", a.activation));
        }
        let restored_only = !a.waiting.is_empty()
            || a.durable.is_some()
            || a.checking
            || a.draining
            || a.retry_at.is_some();
        if !a.restored && restored_only {
            return Err(format!("{actor} has replies or checks before its restore"));
        }
        if a.checking && a.durable.is_none() && !a.rechecking {
            return Err(format!("{actor} checks with nothing durable"));
        }
        if a.checking && a.retry_at.is_some() {
            return Err(format!("{actor} checks while a retry waits"));
        }
        if requests != usize::from(a.checking) {
            return Err(format!(
                "{actor}: checking is {} with {requests} requests pending",
                a.checking
            ));
        }
        Ok(())
    }
}
