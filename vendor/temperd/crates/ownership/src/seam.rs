//! What the actor machine's seam asks of a node beyond claims and the ownership check: a lease that
//! can be taken away, a start hook's recheck, and the barrier's adoption records.
//!
//! All of it is off unless [`Ownership::with_seam`] turns it on. With it on, a reply also needs the
//! node's own lease record to stand, so a revocation fences every actor on the node at once, whatever
//! the clocks say, and no record per actor has to change.
use super::*;
use store::Condition;

/// How far apart two nodes' clocks may be, as the barrier's rule states it. A lease counts as lapsed
/// on another node's clock only once it is past by twice this.
pub const STATED_SKEW_MS: u64 = 4_000;
/// How often a read or a write that lost a race is tried again before it gives up.
pub(super) const TRIES: u8 = 3;

/// `adopted/<app>/<change>/<node>.json`. A node stores this once its machine has adopted a change.
#[must_use]
pub fn adoption_key(app: &str, change: u64, node: u64) -> String {
    format!("adopted/{}/{change}/{node}.json", actor_segment(app))
}
/// What sets an app's name apart in the name of one of its actors, from what stays one segment in a key.
pub const APP_MARK: &str = "__";
/// The control actor of the app this actor belongs to, unless it is that actor. An app's actors are
/// the ones named `<app>__...`.
#[must_use]
pub fn control_of(actor: &str) -> Option<String> {
    let (app, rest) = actor.split_once(APP_MARK)?;
    (rest != CONTROL_ACTOR).then(|| format!("{app}{APP_MARK}{CONTROL_ACTOR}"))
}
const CONTROL_ACTOR: &str = "control";
/// Where every node's lease lives.
const LEASE_PREFIX: &str = "nodes/";

/// What a node knows of its own lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseState {
    /// Nothing can say yet.
    Unknown,
    Held,
    /// It ran out with nothing renewing it.
    Lapsed,
    /// It was taken away.
    Revoked,
}

/// One change this node has adopted, and the sweep that revokes the leases of nodes that have not.
#[derive(Debug)]
pub(super) struct Watch {
    next_at: u64,
    busy: bool,
}

/// A sweep through every node's records for one change.
#[derive(Clone, Debug)]
pub(super) struct Sweep {
    app: String,
    change: u64,
    /// The nodes still to look at.
    nodes: Vec<u64>,
    /// Some node has neither adopted nor lost its lease.
    unsettled: bool,
}

impl Ownership {
    /// Turn on what the actor machine's seam asks of a node.
    #[must_use]
    pub const fn with_seam(mut self) -> Self {
        self.seam = true;
        self
    }
    /// What this process knows of its lease.
    #[must_use]
    pub fn lease_state(&self, now: Now) -> LeaseState {
        if self.revoked {
            return LeaseState::Revoked;
        }
        match self.mode {
            Mode::Live if !self.lease_expired(now) => LeaseState::Held,
            Mode::Live | Mode::Stopped => LeaseState::Lapsed,
            Mode::New | Mode::Starting => LeaseState::Unknown,
        }
    }

    // ---- The check at the reply ----

    /// The first half of a check: this node's lease record, begun after the batch froze.
    pub(super) fn check_lease(
        &mut self,
        now: Now,
        activation: &Activation,
        batch: Vec<u64>,
        ready_txid: u64,
    ) {
        self.send(
            now,
            Operation::get(lease_key(self.process.node)),
            Pending::CheckLease {
                activation: activation.clone(),
                batch,
                ready_txid,
            },
        );
    }
    pub(super) fn check_lease_result(
        &mut self,
        now: Now,
        activation: &Activation,
        batch: Vec<u64>,
        ready_txid: u64,
        r: Response,
    ) {
        match r.object::<Lease>() {
            Ok(Some((lease, _))) if lease.holder == self.process && !lease.revoked => {
                self.check_owner(now, activation, batch, ready_txid);
            }
            Ok(found) => {
                let revoked = found.is_some_and(|(lease, _)| {
                    lease.revoked && lease.holder.node == self.process.node
                });
                self.revoked |= revoked;
                self.hit(probe::Probe::CheckFenced);
                self.unload(
                    activation.actor.clone(),
                    "this node's lease is gone, so the ownership check did not confirm this activation",
                );
            }
            // The read says nothing, so the replies stay ready and wait for a fresh check.
            Err(_) => self.check_again(now, activation, batch, ready_txid),
        }
    }

    // ---- The start hook ----

    /// The owner record again, for a holder that has restored and has not served.
    pub(super) fn recheck(&mut self, now: Now, activation: &Activation) {
        if let Some(a) = self.held_mut(activation)
            && a.restored
        {
            a.rechecking = true;
            self.progress(now, activation);
        }
    }
    pub(super) fn recheck_result(&mut self, now: Now, activation: &Activation, r: Response) {
        let retry_ms = self.timing.retry_ms;
        let Some(a) = self.held_mut(activation) else {
            return;
        };
        a.checking = false;
        let expected = Owner {
            holder: Some(activation.holder),
            epoch: activation.epoch,
        };
        match r.object::<Owner>() {
            Ok(Some((actual, _))) if actual == expected => match control_of(&activation.actor) {
                Some(control) => {
                    a.checking = true;
                    self.send(
                        now,
                        Operation::get(owner_key(&control)),
                        Pending::ControlRead {
                            activation: activation.clone(),
                            control,
                        },
                    );
                }
                None => self.rechecked(now, activation, None),
            },
            Ok(_) => {
                self.out.push(Effect::Rechecked {
                    activation: activation.clone(),
                    still_owner: false,
                    control: None,
                });
                self.hit(probe::Probe::CheckFenced);
                self.unload(
                    activation.actor.clone(),
                    "ownership check did not confirm this activation",
                );
            }
            Err(_) => a.retry_at = Some(now.mono_ms.saturating_add(retry_ms)),
        }
    }
    /// Whether the app has a control actor to read a pointer from. Asking one that has no record yet
    /// would bring it into being.
    pub(super) fn control_result(
        &mut self,
        now: Now,
        activation: &Activation,
        control: String,
        r: Response,
    ) {
        let retry_ms = self.timing.retry_ms;
        let Some(a) = self.held_mut(activation) else {
            return;
        };
        a.checking = false;
        match r.object::<Owner>() {
            Ok(Some(_)) => self.rechecked(now, activation, Some(control)),
            Ok(None) => self.rechecked(now, activation, None),
            Err(_) => a.retry_at = Some(now.mono_ms.saturating_add(retry_ms)),
        }
    }
    fn rechecked(&mut self, now: Now, activation: &Activation, control: Option<String>) {
        if let Some(a) = self.held_mut(activation) {
            a.rechecking = false;
        }
        self.out.push(Effect::Rechecked {
            activation: activation.clone(),
            still_owner: true,
            control,
        });
        self.progress(now, activation);
    }

    // ---- Revocation ----

    /// Take a node's lease away, by a conditional write on its record, so that it can reply for
    /// nothing from here on and any node may take its actors over at once.
    pub(super) fn revoke(&mut self, now: Now, node: u64, tries: u8) {
        if self.is_live() {
            self.send(
                now,
                Operation::get(lease_key(node)),
                Pending::RevokeRead { node, tries },
            );
        }
    }
    pub(super) fn revoke_read(&mut self, now: Now, node: u64, tries: u8, r: Response) {
        match r.object::<Lease>() {
            Ok(Some((lease, etag))) if !lease.revoked => {
                self.revoke_write(now, node, lease, etag, tries);
            }
            Ok(_) => {}
            Err(_) if tries > 1 => self.revoke(now, node, tries - 1),
            Err(_) => {}
        }
    }
    fn revoke_write(&mut self, now: Now, node: u64, lease: Lease, etag: String, tries: u8) {
        let record = Lease {
            revoked: true,
            expires_ms: 0,
            ..lease
        };
        self.send(
            now,
            Operation::json(lease_key(node), Condition::Matches(etag), &record),
            Pending::RevokeWrite { node, tries },
        );
    }
    pub(super) fn revoke_written(&mut self, now: Now, node: u64, tries: u8, r: &Response) {
        match r {
            Response::Stored { .. } => self.revoked |= node == self.process.node,
            _ if tries > 1 => self.revoke(now, node, tries - 1),
            _ => {}
        }
    }
    /// Whoever took this node's lease away says so. A node that hears nothing learns at its next check.
    pub(super) fn heard_revoked(&mut self) {
        if self.is_live() {
            self.revoked = true;
        }
    }

    // ---- The barrier ----

    /// The machine here has adopted this change. The record says so to whoever asks, and a revoked
    /// lease may be taken up again, which the machine asks for only once it has adopted every change
    /// committed. A process that is not live yet does this as soon as it is.
    pub(super) fn adopt(&mut self, now: Now, app: String, change: u64) {
        match self.mode {
            Mode::Live => {
                if self.revoked {
                    self.take_lease_up_again(now);
                }
                self.watches.entry((app.clone(), change)).or_insert(Watch {
                    next_at: now.mono_ms,
                    busy: false,
                });
                self.store_adoption(now, app, change);
            }
            Mode::New | Mode::Starting => {
                self.has_adopted = true;
                self.to_adopt.push((app, change));
            }
            Mode::Stopped => {}
        }
    }
    fn take_lease_up_again(&mut self, now: Now) {
        self.revoked = false;
        self.has_adopted = true;
        let (lease_ms, renew_ms) = (self.timing.lease_ms, self.timing.renew_ms);
        if let Some(l) = &mut self.lease {
            l.record.expires_ms = now.wall_ms.saturating_add(lease_ms);
            l.expires_mono = now.mono_ms.saturating_add(lease_ms);
            l.renew_at = now.mono_ms.saturating_add(renew_ms);
        }
        self.send(
            now,
            Operation::get(lease_key(self.process.node)),
            Pending::LeaseRead,
        );
    }
    fn store_adoption(&mut self, now: Now, app: String, change: u64) {
        let key = adoption_key(&app, change, self.process.node);
        self.send(
            now,
            Operation::put(key, Condition::Absent, vec![]),
            Pending::AdoptWrite { app, change },
        );
    }
    pub(super) fn adopt_written(&mut self, app: String, change: u64, r: &Response) {
        // A conflict means an earlier attempt landed. Anything else waits for the next timer.
        if !matches!(r, Response::Stored { .. } | Response::Conflict) {
            self.to_adopt.push((app, change));
        }
    }
    /// What waited for this process to go live, or for a fresh attempt.
    pub(super) fn adopt_what_waited(&mut self, now: Now) {
        for (app, change) in std::mem::take(&mut self.to_adopt) {
            self.adopt(now, app, change);
        }
    }
    /// A sweep is due for each change a node has yet to adopt.
    pub(super) fn sweeps(&mut self, now: Now) {
        let due: Vec<(String, u64)> = self
            .watches
            .iter_mut()
            .filter(|(_, w)| !w.busy && w.next_at <= now.mono_ms)
            .map(|(change, w)| {
                w.busy = true;
                change.clone()
            })
            .collect();
        for (app, change) in due {
            let sweep = Sweep {
                app,
                change,
                nodes: vec![],
                unsettled: false,
            };
            self.send(
                now,
                Operation::list(LEASE_PREFIX, None),
                Pending::SweepList(sweep),
            );
        }
    }
    pub(super) fn next_sweep_ms(&self, now: Now) -> Option<u64> {
        self.watches
            .values()
            .filter(|w| !w.busy)
            .map(|w| w.next_at.saturating_sub(now.mono_ms))
            .min()
    }
    pub(super) fn sweep_listed(&mut self, now: Now, mut sweep: Sweep, r: Response) {
        let Response::Listed { keys, next } = r else {
            sweep.unsettled = true;
            self.sweep_next(now, sweep);
            return;
        };
        sweep.nodes.extend(keys.iter().filter_map(|key| {
            key.strip_prefix(LEASE_PREFIX)?
                .strip_suffix(".json")?
                .parse::<u64>()
                .ok()
        }));
        match next {
            Some(token) => self.send(
                now,
                Operation::list(LEASE_PREFIX, Some(token)),
                Pending::SweepList(sweep),
            ),
            None => self.sweep_next(now, sweep),
        }
    }
    fn sweep_next(&mut self, now: Now, mut sweep: Sweep) {
        let Some(node) = sweep.nodes.pop() else {
            self.sweep_ended(now, &sweep);
            return;
        };
        let key = adoption_key(&sweep.app, sweep.change, node);
        self.send(
            now,
            Operation::get(key),
            Pending::SweepAdopted { sweep, node },
        );
    }
    pub(super) fn sweep_adopted(&mut self, now: Now, mut sweep: Sweep, node: u64, r: &Response) {
        match r {
            Response::Found { .. } => self.sweep_next(now, sweep),
            Response::Missing => self.send(
                now,
                Operation::get(lease_key(node)),
                Pending::SweepLease { sweep, node },
            ),
            _ => {
                sweep.unsettled = true;
                self.sweep_next(now, sweep);
            }
        }
    }
    /// A node that has not adopted, and whose lease is past by twice the stated skew on this clock,
    /// loses it.
    pub(super) fn sweep_lease(&mut self, now: Now, mut sweep: Sweep, node: u64, r: Response) {
        match r.object::<Lease>() {
            Ok(Some((lease, _))) if lease.revoked => {}
            Ok(Some((lease, etag))) => {
                let past = lease.expires_ms.saturating_add(2 * STATED_SKEW_MS) <= now.wall_ms;
                sweep.unsettled = true;
                if past && node != self.process.node {
                    self.revoke_write(now, node, lease, etag, TRIES);
                }
            }
            Ok(None) => {}
            Err(_) => sweep.unsettled = true,
        }
        self.sweep_next(now, sweep);
    }
    fn sweep_ended(&mut self, now: Now, sweep: &Sweep) {
        let change = (sweep.app.clone(), sweep.change);
        if !sweep.unsettled {
            self.watches.remove(&change);
        } else if let Some(w) = self.watches.get_mut(&change) {
            w.busy = false;
            w.next_at = now.mono_ms.saturating_add(self.timing.renew_ms);
        }
    }
    /// What the rules say of a pending request of this file.
    pub(super) const fn seam_request_ok(&self) -> bool {
        self.seam && matches!(self.mode, Mode::Live)
    }
}
