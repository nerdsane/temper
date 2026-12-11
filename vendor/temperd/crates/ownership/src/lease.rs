//! The startup probe and the node lease.
use super::*;
use crate::probe::Probe as P;
use store::Condition;

#[derive(Debug)]
pub(super) enum Probe {
    Create,
    Duplicate(String),
    Replace(String),
    Stale(String),
}
#[derive(Debug)]
pub(super) struct Proposal {
    record: Lease,
    expires_mono: u64,
    renew_at: u64,
}

impl Ownership {
    pub(super) fn start(&mut self, now: Now) {
        self.mode = Mode::Starting;
        self.probe(now, Probe::Create);
    }
    fn probe(&mut self, now: Now, p: Probe) {
        let key = format!("probes/{}/{}", self.process.node, self.process.boot);
        let (condition, content) = match &p {
            Probe::Create => (Condition::Absent, 1),
            Probe::Duplicate(_) => (Condition::Absent, 2),
            Probe::Replace(tag) => (Condition::Matches(tag.clone()), 3),
            Probe::Stale(first) => (Condition::Matches(first.clone()), 4),
        };
        self.send(
            now,
            Operation::put(key, condition, vec![content]),
            Pending::Probe(p),
        );
    }
    pub(super) fn probe_result(&mut self, now: Now, p: Probe, r: Response) {
        match (p, r) {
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
                let phase = match phase {
                    Probe::Create => "create",
                    Probe::Duplicate(_) => "reject duplicate",
                    Probe::Replace(_) => "replace",
                    Probe::Stale(_) => "reject stale tag",
                };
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
        match r.object::<Lease>() {
            Ok(None) => self.propose_lease(now, Condition::Absent, 1),
            // A restart takes over its own node's lease with no wait. If the
            // previous process still runs, its next renewal is rejected and it stops.
            // A revoked lease stays that way until the machine here has adopted.
            Ok(Some((old, tag))) if old.holder.node == self.process.node => {
                let reacquiring = self.is_live() && old.holder == self.process;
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
