//! The startup probe and the node lease.
use super::*;
use crate::probe::Probe as P;
use store::Condition;

#[derive(Clone, Debug)]
pub(super) enum Probe {
    Create,
    Duplicate(String),
    Replace(String),
    Stale(String),
    /// A read of the probe after this write's answer was lost: it may have landed.
    ReadBack(Box<Probe>),
}

impl Probe {
    /// The step's name, for the log.
    fn name(&self) -> &'static str {
        match self {
            Probe::Create => "probe create",
            Probe::Duplicate(_) => "probe duplicate",
            Probe::Replace(_) => "probe replace",
            Probe::Stale(_) => "probe stale replace",
            Probe::ReadBack(_) => "probe read-back",
        }
    }
}

/// What a start asks again, `retry_ms` after a store request of its check was told it failed.
#[derive(Debug)]
pub(super) enum Again {
    Probe(Probe),
    LeaseRead,
}
#[derive(Debug)]
pub(super) struct Proposal {
    record: Lease,
    expires_mono: u64,
    renew_at: u64,
}

impl Ownership {
    pub(super) fn start(&mut self, now: Now, nonce: u128) {
        self.mode = Mode::Starting;
        // Each write of the check carries this start's nonce, so a read after a lost answer tells this start's own
        // write from another start's under the same number (models/startup_probe.qnt).
        self.probe_mark = nonce;
        self.probe(now, Probe::Create);
    }
    fn probe_key(&self) -> String {
        format!("probes/{}/{}", self.process.node, self.process.boot)
    }
    /// What this start's write of this step holds: its mark, then the step.
    fn probe_bytes(&self, step: u8) -> Vec<u8> {
        let mut bytes = self.probe_mark.to_be_bytes().to_vec();
        bytes.push(step);
        bytes
    }
    fn probe(&mut self, now: Now, p: Probe) {
        let key = self.probe_key();
        let (condition, step) = match &p {
            Probe::Create => (Condition::Absent, 1),
            Probe::Duplicate(_) => (Condition::Absent, 2),
            Probe::Replace(tag) => (Condition::Matches(tag.clone()), 3),
            Probe::Stale(first) => (Condition::Matches(first.clone()), 4),
            Probe::ReadBack(_) => {
                self.send(now, Operation::get(key), Pending::Probe(p));
                return;
            }
        };
        let bytes = self.probe_bytes(step);
        self.send(
            now,
            Operation::put(key, condition, bytes),
            Pending::Probe(p),
        );
    }
    /// A store request of the check failed, and may have landed: it is asked again `retry_ms` from now, a Create or a
    /// Replace by a read of the probe first. The node holds no lease while it checks, so it may wait as long as the
    /// store does.
    fn retry_check(&mut self, now: Now, again: Again, failure: String) {
        self.hit(P::StartupCheckRetried);
        let step = match &again {
            Again::Probe(p) => p.name(),
            Again::LeaseRead => "lease read",
        };
        self.out.push(Effect::CheckAskedAgain { step, failure });
        self.probe_lost = true;
        let again = match again {
            Again::Probe(p @ (Probe::Create | Probe::Replace(_))) => {
                Again::Probe(Probe::ReadBack(Box::new(p)))
            }
            other => other,
        };
        self.check_again_at = Some((now.mono_ms.saturating_add(self.timing.retry_ms), again));
    }
    /// The check's request asked again, now that its `retry_ms` has passed.
    pub(super) fn check_again_now(&mut self, now: Now) {
        let Some((at, _)) = &self.check_again_at else {
            return;
        };
        if *at > now.mono_ms || self.mode != Mode::Starting {
            return;
        }
        match self.check_again_at.take().map(|(_, again)| again) {
            Some(Again::Probe(p)) => self.probe(now, p),
            Some(Again::LeaseRead) => self.send(
                now,
                Operation::get(lease_key(self.process.node)),
                Pending::LeaseRead,
            ),
            None => {}
        }
    }
    /// A read of the probe after the answer to this write was lost: the start goes on only from its own write.
    fn probe_read_back(&mut self, now: Now, lost: Probe, r: Response) {
        let (created, replaced) = (self.probe_bytes(1), self.probe_bytes(3));
        match (lost, r) {
            (lost, Response::Failed(e)) => {
                self.retry_check(now, Again::Probe(lost), format!("read-back: {e}"));
            }
            (Probe::Create, Response::Missing) => self.probe(now, Probe::Create),
            (Probe::Create, Response::Found { etag, bytes }) if bytes == created => {
                self.hit(P::StartupCheckOwnWriteLanded);
                self.probe(now, Probe::Duplicate(etag));
            }
            (Probe::Replace(first), Response::Found { etag, bytes })
                if bytes == created && etag == first =>
            {
                self.probe(now, Probe::Replace(first));
            }
            (Probe::Replace(first), Response::Found { etag, bytes })
                if bytes == replaced && etag != first =>
            {
                self.hit(P::StartupCheckOwnWriteLanded);
                self.probe(now, Probe::Stale(first));
            }
            _ => {
                self.hit(P::StartupProbeFailed);
                self.stop("S3 startup conditional-write probe failed");
            }
        }
    }
    pub(super) fn probe_result(&mut self, now: Now, p: Probe, r: Response) {
        match (p, r) {
            (Probe::ReadBack(lost), r) => self.probe_read_back(now, *lost, r),
            (p, Response::Failed(e)) => self.retry_check(now, Again::Probe(p), e.to_string()),
            // Refused after a lost answer, perhaps for this start's own earlier write landing late: read what is there.
            (p @ (Probe::Create | Probe::Replace(_)), Response::Conflict | Response::Contended)
                if self.probe_lost =>
            {
                self.retry_check(now, Again::Probe(p), "refused after a lost answer".into());
            }
            (Probe::Create, Response::Stored { etag }) => self.probe(now, Probe::Duplicate(etag)),
            (Probe::Duplicate(first), Response::Conflict | Response::Contended) => {
                self.probe(now, Probe::Replace(first));
            }
            (Probe::Replace(first), Response::Stored { etag }) if etag != first => {
                self.probe(now, Probe::Stale(first));
            }
            (Probe::Stale(_), Response::Conflict | Response::Contended) => {
                self.send(
                    now,
                    Operation::get(lease_key(self.process.node)),
                    Pending::LeaseRead,
                );
            }
            (phase, response) => {
                self.hit(P::StartupProbeFailed);
                let phase = phase.name();
                let why = match response {
                    Response::Failed(why) => why,
                    Response::Conflict | Response::Contended => "conflict".into(),
                    Response::Stored { .. } => {
                        "unexpected successful write or unchanged tag".into()
                    }
                    _ => "unexpected store response".into(),
                };
                self.stop(format!(
                    "startup conditional-write probe failed ({phase}): {why}"
                ));
            }
        }
    }
    pub(super) fn lease_read(&mut self, now: Now, r: Response) {
        if self.mode == Mode::Starting
            && let Response::Failed(e) = &r
        {
            let failure = e.to_string();
            self.retry_check(now, Again::LeaseRead, failure);
            return;
        }
        match r.object::<Lease>() {
            Ok(None) => self.propose_lease(now, Condition::Absent, 1),
            // A restart takes over its own node's lease with no wait. If the
            // previous process still runs, its next renewal is rejected and it stops.
            // A revoked lease stays that way until the machine here has adopted.
            Ok(Some((old, tag))) if old.holder.node == self.process.node => {
                // Its own: a live holder adopting, or a start whose write of it landed with its answer lost.
                let reacquiring = old.holder == self.process
                    && (self.is_live() || (self.lease_write_lost && old.address == self.address));
                if old.holder.boot >= self.process.boot && !reacquiring {
                    self.hit(P::LeaseNotEstablished);
                    self.stop(format!(
                        "boot {} cannot replace lease of boot {}",
                        self.process.boot, old.holder.boot
                    ));
                    return;
                }
                let revision = if reacquiring {
                    let Some(next) = old.revision.checked_add(1) else {
                        self.stop("lease revision exhausted");
                        return;
                    };
                    next
                } else {
                    1
                };
                self.revoked = self.seam && old.revoked && !self.has_adopted;
                self.propose_lease(now, Condition::Matches(tag), revision);
            }
            Ok(Some(_)) => {
                self.hit(P::LeaseNamesAnotherNode);
                self.stop("the lease record names another node");
            }
            Err(e) => {
                self.hit(P::LeaseReadFailed);
                self.stop(e);
            }
        }
    }
    fn propose_lease(&mut self, now: Now, condition: Condition, revision: u64) {
        let p = Proposal {
            record: Lease {
                address: self.address.clone(),
                loaded_actors: self
                    .actors
                    .values()
                    .filter(|s| matches!(s, Slot::Held(a) if a.restored))
                    .count(),
                holder: self.process,
                revision,
                expires_ms: if self.revoked {
                    0
                } else {
                    now.wall_ms.saturating_add(self.timing.lease_ms)
                },
                revoked: self.revoked,
                actor_types: self.actor_types.clone(),
            },
            expires_mono: now.mono_ms.saturating_add(self.timing.lease_ms),
            renew_at: now.mono_ms.saturating_add(self.timing.renew_ms),
        };
        self.lease_busy = true;
        self.send(
            now,
            Operation::json(lease_key(self.process.node), condition, &p.record),
            Pending::LeaseWrite(p),
        );
    }
    /// A revoked lease has nothing left to run out: it serves nothing until it is taken up again.
    pub(super) fn lease_expired(&self, now: Now) -> bool {
        !self.revoked
            && self.lease.as_ref().is_some_and(|l| {
                now.wall_ms >= l.record.expires_ms || now.mono_ms >= l.expires_mono
            })
    }
    /// Without the seam a lapsed lease ends the process. With it the fence at the reply keeps a
    /// lapsed holder out, whatever it holds, so the node renews and goes on.
    pub(super) fn stops_at_expiry(&self, now: Now) -> bool {
        self.is_live() && self.lease_expired(now) && !self.seam
    }
    fn accept_lease(&mut self, now: Now, p: Proposal, etag: String) {
        let too_late =
            !self.revoked && (now.wall_ms >= p.record.expires_ms || now.mono_ms >= p.expires_mono);
        if self.seam && self.is_live() && too_late {
            // The record is this write, and the time it asked for has gone by. Try again from it.
            self.lease_busy = false;
            if let Some(l) = &mut self.lease {
                l.etag = etag;
                l.renew_at = now.mono_ms;
            }
            return;
        }
        if self.stops_at_expiry(now) || too_late {
            self.hit(P::LeaseAnswerTooLate);
            self.stop("lease response arrived after expiry");
            return;
        }
        self.lease = Some(LiveLease {
            record: p.record,
            etag,
            expires_mono: p.expires_mono,
            renew_at: p.renew_at,
        });
        self.lease_busy = false;
        if self.mode == Mode::Starting {
            self.mode = Mode::Live;
            self.out.push(Effect::LeaseReady);
            self.adopt_what_waited(now);
        }
    }
    pub(super) fn lease_write(&mut self, now: Now, p: Proposal, r: Response) {
        // A start's lease write whose answer was lost is asked again from a fresh read of the lease, as the check's
        // requests are: the write that follows is conditional on what that read finds, whether this one landed or
        // not. A refusal (the lease changed) still goes to the read-back below, which stops the start.
        if self.mode == Mode::Starting
            && let Response::Failed(e) = &r
        {
            let failure = format!("lease write: {e}");
            self.lease_busy = false;
            self.lease_write_lost = true;
            self.retry_check(now, Again::LeaseRead, failure);
            return;
        }
        if let Response::Stored { etag } = r {
            self.accept_lease(now, p, etag);
        } else {
            self.hit(P::LeaseWriteUnknown);
            self.send(
                now,
                Operation::get(lease_key(self.process.node)),
                Pending::LeaseResolve(p, 3),
            );
        }
    }
    pub(super) fn lease_resolve(&mut self, now: Now, p: Proposal, tries: u8, r: Response) {
        let held = self.lease.is_some() && (self.seam || !self.lease_expired(now));
        match r.object::<Lease>() {
            // Someone took the lease away while this renewal was on its way.
            Ok(Some((record, tag)))
                if held && self.seam && record.holder == self.process && record.revoked =>
            {
                self.revoked = true;
                self.lease_busy = false;
                if let Some(l) = &mut self.lease {
                    l.etag = tag;
                }
            }
            Ok(Some((record, tag))) if record == p.record => {
                self.hit(P::LeaseWriteLandedUnseen);
                self.accept_lease(now, p, tag);
            }
            // The record holds this process's own write: the last confirmed one,
            // or an abandoned proposal that landed late. Keep the confirmed
            // deadlines, which can only be earlier, and renew against its tag.
            Ok(Some((record, tag))) if held && record.holder == self.process => {
                self.hit(P::LeaseResolvedToOwnWrite);
                if let Some(l) = &mut self.lease {
                    l.etag = tag;
                    l.record.revision = l.record.revision.max(record.revision);
                }
                self.renew_soon(now);
            }
            Err(_) if tries > 1 => {
                self.hit(P::LeaseResolveRetried);
                self.send(
                    now,
                    Operation::get(lease_key(self.process.node)),
                    Pending::LeaseResolve(p, tries - 1),
                );
            }
            // The store is unreachable. The lease timer bounds how long this can last.
            Err(_) if held => {
                self.hit(P::LeaseStoreUnreachable);
                self.renew_soon(now);
            }
            _ => {
                self.hit(P::LeaseNotEstablished);
                self.stop("could not establish the node lease");
            }
        }
    }
    fn renew_soon(&mut self, now: Now) {
        self.lease_busy = false;
        if let Some(l) = &mut self.lease {
            l.renew_at = now.mono_ms.saturating_add(self.timing.retry_ms);
        }
    }
    pub(super) fn timer(&mut self, now: Now) {
        if self.lease_expired(now) && !self.seam {
            self.hit(P::LeaseExpiredOnTimer);
            self.stop("lease expired");
            return;
        }
        let due: Vec<_> = self
            .pending
            .iter()
            .filter(|(_, (t, _))| *t <= now.mono_ms)
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            self.complete(now, id, Response::Failed("deadline elapsed".into()));
        }
        self.check_again_now(now);
        let retries: Vec<_> = self
            .actors
            .values()
            .filter_map(|slot| match slot {
                Slot::Held(a) if a.retry_at.is_some_and(|t| t <= now.mono_ms) => {
                    Some(a.activation.clone())
                }
                _ => None,
            })
            .collect();
        for activation in retries {
            self.hit(P::CheckRetried);
            self.progress(now, &activation);
        }
        if let Some(l) = &self.lease
            && !self.lease_busy
            && !self.revoked
            && (l.renew_at <= now.mono_ms || self.lease_expired(now))
        {
            let Some(revision) = l.record.revision.checked_add(1) else {
                self.stop("lease revision exhausted");
                return;
            };
            self.propose_lease(now, Condition::Matches(l.etag.clone()), revision);
        }
        self.adopt_what_waited(now);
        self.sweeps(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a lease looked like before it listed actor types, on the wire.
    #[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
    struct EarlierLease {
        address: String,
        loaded_actors: usize,
        holder: Process,
        revision: u64,
        expires_ms: u64,
        revoked: bool,
    }

    fn earlier() -> EarlierLease {
        EarlierLease {
            address: "a".into(),
            loaded_actors: 2,
            holder: Process { node: 3, boot: 4 },
            revision: 5,
            expires_ms: 6,
            revoked: false,
        }
    }
    fn this(actor_types: Vec<String>) -> Lease {
        Lease {
            address: "a".into(),
            loaded_actors: 2,
            holder: Process { node: 3, boot: 4 },
            revision: 5,
            expires_ms: 6,
            revoked: false,
            actor_types,
        }
    }

    #[test]
    fn a_lease_from_an_older_library_reads_as_listing_nothing() {
        let bytes = serde_json::to_vec(&earlier()).unwrap();
        assert_eq!(
            serde_json::from_slice::<Lease>(&bytes).unwrap(),
            this(vec![])
        );
    }

    #[test]
    fn a_lease_listing_nothing_is_the_same_bytes_as_before() {
        assert_eq!(
            serde_json::to_vec(&this(vec![])).unwrap(),
            serde_json::to_vec(&earlier()).unwrap()
        );
    }

    #[test]
    fn an_older_library_reads_a_lease_with_a_list() {
        let bytes = serde_json::to_vec(&this(vec!["account".into()])).unwrap();
        assert_eq!(
            serde_json::from_slice::<EarlierLease>(&bytes).unwrap(),
            earlier()
        );
    }

    #[test]
    fn a_list_comes_back_as_it_went() {
        let lease = this(vec!["account".into(), "order".into()]);
        let bytes = serde_json::to_vec(&lease).unwrap();
        assert_eq!(serde_json::from_slice::<Lease>(&bytes).unwrap(), lease);
    }
}
