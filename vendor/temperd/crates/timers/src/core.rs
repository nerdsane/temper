//! Timer decisions. [`Timers::step`] takes a clock sample and an event and returns effects. It
//! performs no I/O, reads no clock and spawns nothing, the same form as `Ownership` and `Storage`.
//!
//! The one rule it protects: while an actor has a timer, the bucket holds an entry whose minute is
//! at or before the earliest deadline. A change that needs a new entry stores it before the commit,
//! and an entry is deleted only after a passing ownership check, or at once when a rolled-back run
//! made it, since no saved state names it.
use crate::names::{self, EntryName};
use crate::{Config, TimerChange};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Bound;
use temperd_ownership::{
    Activation, Now, Process, RequestId,
    store::{Condition, Operation, Response},
};
use temperd_probe::Reached;

mod probe;
mod validate;
pub use probe::Probe;

#[derive(Clone, Debug)]
pub enum Event {
    /// This process holds a live lease. The scanner election starts.
    LeaseReady,
    /// This process stopped serving. Everything in memory is dropped.
    Stopped,
    /// A request may have timed out, or something may be due.
    Timer,
    Completed {
        id: RequestId,
        response: Response,
    },
    /// The database is open, after a load or a rebuild. A rebuild keeps the sequence counter.
    Loaded {
        activation: Activation,
        change: TimerChange,
    },
    Unloaded(Activation),
    /// A run finished and its transaction is open. `moving` marks a `Reconcile` run.
    Plan {
        work: u64,
        activation: Activation,
        change: TimerChange,
        moving: bool,
    },
    /// The run's commit reached the database.
    Committed {
        activation: Activation,
        change: TimerChange,
    },
    /// A run ended with no commit, and this is what the table holds. `moving` marks a `Reconcile`
    /// run that found its condition no longer held.
    Observed {
        activation: Activation,
        change: TimerChange,
        moving: bool,
    },
    /// The run rolled back.
    Abandoned {
        activation: Activation,
        work: u64,
    },
    /// A ticket naming these entries passed its ownership check.
    Retire(Vec<String>),
    /// A wake reached the node that should hold this actor.
    WakeArrived {
        actor: String,
        entry: String,
    },
    /// The node refused to load the actor. The entry stays, and a later scan tries again.
    LoadRefused(String),
    /// A wake for this entry never left this node, so it has not failed and owes no backoff. The next
    /// scan sends it as if for the first time. An entry waiting out a backoff beside it does not stand
    /// in its way then, as it would if the two came due together on every scan.
    WakeNotSent {
        entry: String,
    },
    /// Run one scan now, regardless of time.
    ScanNow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Send(RequestId, Operation),
    /// The earliest deadline has passed. The transaction chooses the row, so this is only a hint.
    Due(Activation),
    /// The current entry woke the actor early, so it should move.
    Reconcile(Activation),
    /// What a finished run does about its entry. `current` is the name to write in the commit, if
    /// it changes. With `wait`, the commit waits for [`Effect::EntryStored`].
    Planned {
        work: u64,
        current: Option<Option<String>>,
        retire: Vec<String>,
        wait: bool,
    },
    EntryStored {
        work: u64,
    },
    EntryFailed {
        work: u64,
    },
    /// A due entry names this actor. The wake leaves this core and goes to the node for the actor.
    Wake {
        actor: String,
        entry: String,
    },
    /// Load this actor, because a wake came for it.
    Load(String),
    /// A wake has reached this actor, loaded on this node. It ends here.
    WakeTaken(String),
    /// A wake came before this node had a lease, so nothing here can load the actor.
    WakeDropped(String),
    /// A wake came from an entry the actor's memory does not name. A `Cleanup` run decides.
    Cleanup {
        activation: Activation,
        entry: String,
    },
}

/// `wake/scanner.json`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannerRecord {
    pub holder: Process,
    pub expires_ms: u64,
}

#[derive(Debug)]
struct Loaded {
    activation: Activation,
    earliest_ms: Option<u64>,
    due_told: bool,
    current: Option<EntryName>,
    next_sequence: u64,
    reconcile_queued: bool,
    /// The run holding a new entry's name, until it commits or rolls back.
    open: Option<(u64, String)>,
    /// The earliest deadline a run on its way to its commit leaves, until this core hears of that commit.
    planned_ms: Option<u64>,
}

#[derive(Debug)]
struct EntryPut {
    work: u64,
    actor: String,
    key: String,
    /// Past this monotonic time the run fails.
    limit: u64,
}

#[derive(Debug)]
enum Pending {
    Entry(EntryPut),
    Delete,
    List,
    ScannerRead,
    ScannerWrite(ScannerRecord),
    /// The read of an entry whose actor's segment is shortened, for the name its body holds.
    Named(String),
}

#[derive(Debug, Default)]
struct Scan {
    /// When the current listing began, on this node's monotonic clock.
    started_at: u64,
    /// When the next scan starts, on this node's monotonic clock.
    next_at: u64,
    /// A listing is in progress, and how many wakes it has sent.
    listing: bool,
    sent: usize,
    /// The last key this listing has seen.
    cursor: Option<String>,
}

/// A wake already sent for an entry a later scan may find again.
#[derive(Clone, Copy, Debug)]
struct Rewake {
    at: u64,
    wait: u64,
}

#[derive(Debug)]
pub struct Timers {
    config: Config,
    process: Process,
    live: bool,
    next_request: u64,
    actors: BTreeMap<String, Loaded>,
    /// Wakes that arrived for an actor not yet loaded.
    waiting_wakes: BTreeMap<String, Vec<String>>,
    pending: BTreeMap<RequestId, (u64, Pending)>,
    /// Entry PUTs with an unknown outcome, and when to send each again.
    resends: Vec<(u64, EntryPut)>,
    scan: Scan,
    rewakes: BTreeMap<String, Rewake>,
    /// The time this process's scanner record stops holding, on the wall clock.
    scanner_until: Option<u64>,
    /// When to read the scanner record next.
    elect_at: Option<u64>,
    electing: bool,
    out: Vec<Effect>,
    reached: Reached<Probe>,
}

impl Timers {
    #[must_use]
    pub const fn new(config: Config, process: Process) -> Self {
        Self {
            config,
            process,
            live: false,
            next_request: 0,
            actors: BTreeMap::new(),
            waiting_wakes: BTreeMap::new(),
            pending: BTreeMap::new(),
            resends: Vec::new(),
            scan: Scan {
                started_at: 0,
                next_at: 0,
                listing: false,
                sent: 0,
                cursor: None,
            },
            rewakes: BTreeMap::new(),
            scanner_until: None,
            elect_at: None,
            electing: false,
            out: Vec::new(),
            reached: Reached::new(),
        }
    }
    /// The probes this core has taken.
    pub fn probes(&self) -> impl Iterator<Item = Probe> + '_ {
        self.reached.iter()
    }
    /// The probes taken, one bit each.
    #[must_use]
    pub const fn probe_bits(&self) -> u64 {
        self.reached.bits()
    }
    /// Whether this process's scanner record still holds at this time.
    #[must_use]
    pub fn is_scanner(&self, now: Now) -> bool {
        self.scanner_until.is_some_and(|t| now.wall_ms < t)
    }
    /// The earliest deadline this core knows for a loaded actor.
    #[must_use]
    pub fn earliest_ms(&self, actor: &str) -> Option<u64> {
        self.actors.get(actor).and_then(|a| a.earliest_ms)
    }
    /// The same, or if a run is on its way to its commit, what that commit leaves, which its database may hold
    /// before this core hears of it.
    #[must_use]
    pub fn earliest_known_ms(&self, actor: &str) -> Option<u64> {
        let loaded = self.actors.get(actor)?;
        loaded.planned_ms.or(loaded.earliest_ms)
    }
    /// The current entry this core knows for a loaded actor.
    #[must_use]
    pub fn current(&self, actor: &str) -> Option<&EntryName> {
        self.actors.get(actor).and_then(|a| a.current.as_ref())
    }
    /// Whether a `Reconcile` run should move the current entry. A run tests this again at its
    /// start, because the table can have changed since the effect that queued it.
    #[must_use]
    pub fn needs_reconcile(change: &TimerChange, now: Now) -> bool {
        let Some(earliest) = change.earliest_ms else {
            return false;
        };
        let Some(minute_ms) = change.current.as_deref().and_then(names::entry_minute) else {
            return false;
        };
        minute_ms <= now.wall_ms && minute_ms < names::minute_of(earliest)
    }
    /// Delay until the next [`Event::Timer`] has something to do. Sample both clocks again after
    /// waking or resuming.
    #[must_use]
    pub fn next_wakeup_ms(&self, now: Now) -> Option<u64> {
        let requests = self
            .pending
            .values()
            .map(|(t, _)| t.saturating_sub(now.mono_ms));
        let resends = self
            .resends
            .iter()
            .map(|(t, _)| t.saturating_sub(now.mono_ms));
        let elect = self.elect_at.map(|t| t.saturating_sub(now.mono_ms));
        let scan = (self.is_scanner(now) && !self.scan.listing)
            .then(|| self.scan.next_at.saturating_sub(now.mono_ms));
        // Busy inputs can cross a deadline before a timer turn tells the actor.
        let due = self
            .actors
            .values()
            .filter_map(|a| a.earliest_ms.filter(|t| !a.due_told || *t > now.wall_ms))
            .map(|t| t.saturating_sub(now.wall_ms));
        requests
            .chain(resends)
            .chain(elect)
            .chain(scan)
            .chain(due)
            .min()
    }
    pub fn step(&mut self, now: Now, event: Event) -> Vec<Effect> {
        match event {
            Event::Stopped => self.stop(),
            event if self.live || matches!(event, Event::LeaseReady) => self.live_step(now, event),
            // A sender is waiting to hear how this ended.
            Event::WakeArrived { actor, .. } => {
                self.reached.hit(Probe::WakeBeforeLease);
                self.out.push(Effect::WakeDropped(actor));
            }
            _ => {}
        }
        std::mem::take(&mut self.out)
    }
    fn live_step(&mut self, now: Now, event: Event) {
        match event {
            Event::LeaseReady => {
                self.live = true;
                self.elect_at = self.config.elect.then_some(now.mono_ms);
                self.timer(now);
            }
            Event::Stopped => {}
            Event::Timer => self.timer(now),
            Event::Completed { id, response } => self.completed(now, id, response),
            Event::Loaded { activation, change } => self.loaded(now, activation, change),
            Event::Unloaded(activation) => {
                if self
                    .actors
                    .get(&activation.actor)
                    .is_some_and(|a| a.activation == activation)
                {
                    self.drop_entry_puts(&activation.actor);
                    self.actors.remove(&activation.actor);
                }
            }
            Event::Plan {
                work,
                activation,
                change,
                moving,
            } => self.plan(now, work, &activation, &change, moving),
            Event::Committed { activation, change } => {
                if self.update(&activation, &change) {
                    if let Some(a) = self.actors.get_mut(&activation.actor) {
                        a.open = None;
                    }
                    self.notice(now, &activation.actor);
                }
            }
            Event::Observed {
                activation,
                change,
                moving,
            } => {
                if self.update(&activation, &change) {
                    if moving && let Some(a) = self.actors.get_mut(&activation.actor) {
                        a.reconcile_queued = false;
                    }
                    self.notice(now, &activation.actor);
                }
            }
            Event::Abandoned { activation, work } => self.abandoned(now, &activation, work),
            Event::Retire(entries) => {
                for entry in entries {
                    self.delete(now, entry);
                }
            }
            Event::WakeArrived { actor, entry } => self.wake_arrived(now, actor, entry),
            Event::LoadRefused(actor) => {
                self.reached.hit(Probe::LoadRefused);
                self.waiting_wakes.remove(&actor);
            }
            Event::WakeNotSent { entry } => {
                self.rewakes.remove(&entry);
            }
            Event::ScanNow => self.start_listing(now),
        }
    }
    fn stop(&mut self) {
        self.live = false;
        self.actors.clear();
        self.waiting_wakes.clear();
        self.pending.clear();
        self.resends.clear();
        self.rewakes.clear();
        self.scan = Scan::default();
        self.scanner_until = None;
        self.elect_at = None;
        self.electing = false;
    }

    // ---- Requests ----
    fn send(&mut self, now: Now, operation: Operation, pending: Pending) {
        self.next_request = self
            .next_request
            .checked_add(1)
            .expect("request sequence exhausted");
        let id = RequestId {
            process: self.process,
            sequence: self.next_request,
        };
        let deadline = now.mono_ms.saturating_add(self.config.request_ms);
        self.pending.insert(id, (deadline, pending));
        self.out.push(Effect::Send(id, operation));
    }
    fn delete(&mut self, now: Now, entry: String) {
        self.send(now, Operation::delete(entry), Pending::Delete);
    }
    fn completed(&mut self, now: Now, id: RequestId, response: Response) {
        let response = response.unless_refused();
        let Some((_, pending)) = self.pending.remove(&id) else {
            return;
        };
        match pending {
            Pending::Entry(put) => self.entry_answered(now, put, &response),
            // A lost delete leaves an orphan, and the wake it causes retires it again.
            Pending::Delete => {}
            Pending::List => self.listed(now, response),
            Pending::ScannerRead => self.scanner_read(now, response),
            Pending::ScannerWrite(record) => self.scanner_written(now, record, &response),
            Pending::Named(entry) => self.named(entry, &response),
        }
    }
    fn timer(&mut self, now: Now) {
        let timed_out: Vec<_> = self
            .pending
            .iter()
            .filter(|(_, (t, _))| *t <= now.mono_ms)
            .map(|(id, _)| *id)
            .collect();
        for id in timed_out {
            self.reached.hit(Probe::RequestTimedOut);
            self.completed(now, id, Response::Failed("request timed out".into()));
        }
        let (ready, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.resends)
            .into_iter()
            .partition(|(t, _)| *t <= now.mono_ms);
        self.resends = later;
        for (_, put) in ready {
            self.reached.hit(Probe::EntrySentAgain);
            self.send_entry(now, put);
        }
        if self.elect_at.is_some_and(|t| t <= now.mono_ms) && !self.electing {
            if let Some(until) = self.scanner_write_out() {
                // A read answered now would send a second scanner write beside the one still out, and `validate`
                // holds one at a time. A read's answer can be heard after its deadline and before the timer turn
                // that would have ended it, as after a stall, so its write can still be out when the next read falls
                // due. The read waits for that write's end, which this turn's time-outs reach first.
                self.elect_at = Some(until);
            } else {
                self.electing = true;
                self.elect_at = Some(now.mono_ms.saturating_add(self.config.scanner_renew_ms));
                self.send(
                    now,
                    Operation::get(names::SCANNER_KEY),
                    Pending::ScannerRead,
                );
            }
        }
        if self.is_scanner(now) && self.scan.next_at <= now.mono_ms && !self.scan.listing {
            self.start_listing(now);
        }
        let due: Vec<_> = self
            .actors
            .values_mut()
            .filter(|a| a.earliest_ms.is_some_and(|t| t <= now.wall_ms))
            .map(|a| {
                a.due_told = true;
                a.activation.clone()
            })
            .collect();
        self.out.extend(due.into_iter().map(Effect::Due));
    }

    // ---- Each loaded actor ----
    fn loaded(&mut self, now: Now, activation: Activation, change: TimerChange) {
        let actor = activation.actor.clone();
        let current = change
            .current
            .as_deref()
            .and_then(|key| names::parse_entry_key_of(key, &actor));
        match self.actors.get_mut(&actor) {
            // A rebuild of this activation keeps the counter, because names must not repeat.
            Some(a) if a.activation == activation => {
                self.reached.hit(Probe::RebuildKeptSequence);
                a.earliest_ms = change.earliest_ms;
                a.due_told = false;
                a.planned_ms = None;
                a.current = current;
                a.open = None;
                // A rebuild drops anything queued, so a queued reconcile would never run.
                a.reconcile_queued = false;
            }
            _ => {
                self.drop_entry_puts(&actor);
                self.actors.insert(
                    actor.clone(),
                    Loaded {
                        activation,
                        earliest_ms: change.earliest_ms,
                        due_told: false,
                        current,
                        next_sequence: 1,
                        reconcile_queued: false,
                        open: None,
                        planned_ms: None,
                    },
                );
            }
        }
        self.notice(now, &actor);
        for entry in self.waiting_wakes.remove(&actor).unwrap_or_default() {
            self.wake_arrived(now, actor.clone(), entry);
        }
    }
    /// True if this activation is the loaded one, after recording what its table holds.
    fn update(&mut self, activation: &Activation, change: &TimerChange) -> bool {
        match self.actors.get_mut(&activation.actor) {
            Some(a) if a.activation == *activation => {
                a.earliest_ms = change.earliest_ms;
                a.due_told = false;
                a.planned_ms = None;
                a.current = change
                    .current
                    .as_deref()
                    .and_then(|key| names::parse_entry_key_of(key, &activation.actor));
                true
            }
            _ => false,
        }
    }
    /// The Due and Reconcile rules, run after a load, a commit or a run that found nothing due.
    fn notice(&mut self, now: Now, actor: &str) {
        let Some(a) = self.actors.get_mut(actor) else {
            return;
        };
        if a.earliest_ms.is_some_and(|t| t <= now.wall_ms) {
            a.due_told = true;
            self.out.push(Effect::Due(a.activation.clone()));
        }
        let moves = match (&a.current, a.earliest_ms) {
            (Some(current), Some(earliest)) => {
                current.minute_ms <= now.wall_ms && current.minute_ms < names::minute_of(earliest)
            }
            _ => false,
        };
        if moves && !a.reconcile_queued {
            self.reached.hit(Probe::ReconcileQueued);
            a.reconcile_queued = true;
            self.out.push(Effect::Reconcile(a.activation.clone()));
        }
    }
    fn plan(
        &mut self,
        now: Now,
        work: u64,
        activation: &Activation,
        change: &TimerChange,
        moving: bool,
    ) {
        let Some(a) = self
            .actors
            .get_mut(&activation.actor)
            .filter(|a| a.activation == *activation)
        else {
            // The actor left this node during the run, so the run cannot keep the rule.
            self.reached.hit(Probe::PlannedAfterLeaving);
            self.out.push(Effect::EntryFailed { work });
            return;
        };
        if moving {
            a.reconcile_queued = false;
        }
        a.planned_ms = change.earliest_ms;
        let old = change.current.clone();
        let old_minute = old
            .as_deref()
            .and_then(|key| names::parse_entry_key_of(key, &activation.actor))
            .map(|name| name.minute_ms);
        let Some(earliest) = change.earliest_ms else {
            // No timers remain, so the commit clears the current entry and the check retires it.
            let (current, retire) = match old {
                Some(name) => {
                    self.reached.hit(Probe::EntryCleared);
                    (Some(None), vec![name])
                }
                None => (None, vec![]),
            };
            self.out.push(Effect::Planned {
                work,
                current,
                retire,
                wait: false,
            });
            return;
        };
        let covered = old_minute.is_some_and(|m| names::covers(m, earliest));
        if covered && !moving {
            self.out.push(Effect::Planned {
                work,
                current: None,
                retire: vec![],
                wait: false,
            });
            return;
        }
        if moving {
            self.reached.hit(Probe::EntryMoved);
        } else if old.is_some() {
            self.reached.hit(Probe::EarlierEntry);
        }
        let name = EntryName {
            minute_ms: names::minute_of(earliest.min(names::MAX_DEADLINE_MS)),
            actor: activation.actor.clone(),
            epoch: activation.epoch,
            sequence: a.next_sequence,
        };
        a.next_sequence += 1;
        let key = names::entry_key(&name);
        a.open = Some((work, key.clone()));
        self.out.push(Effect::Planned {
            work,
            current: Some(Some(key.clone())),
            retire: old.into_iter().collect(),
            wait: true,
        });
        let limit = now.mono_ms.saturating_add(self.config.entry_limit_ms);
        self.send_entry(
            now,
            EntryPut {
                work,
                actor: activation.actor.clone(),
                key,
                limit,
            },
        );
    }
    fn send_entry(&mut self, now: Now, put: EntryPut) {
        let operation = Operation::put(
            put.key.clone(),
            Condition::Absent,
            names::entry_body(&put.actor),
        );
        self.send(now, operation, Pending::Entry(put));
    }
    fn entry_answered(&mut self, now: Now, put: EntryPut, response: &Response) {
        if matches!(response, Response::Conflict) {
            self.reached.hit(Probe::EntryConflict);
        }
        match response {
            // Names do not repeat, so a conflict means an earlier send of this PUT reached the
            // bucket. A `Contended` (S3's 409) does not say that, so it is sent again, as an unknown
            // outcome is.
            Response::Stored { .. } | Response::Conflict => {
                self.out.push(Effect::EntryStored { work: put.work });
            }
            _ if now.mono_ms >= put.limit => {
                self.reached.hit(Probe::EntryLimit);
                self.out.push(Effect::EntryFailed { work: put.work });
            }
            _ => {
                let at = now
                    .mono_ms
                    .saturating_add(self.config.entry_retry_ms)
                    .min(put.limit);
                self.resends.push((at, put));
            }
        }
    }
    fn drop_entry_puts(&mut self, actor: &str) {
        self.pending
            .retain(|_, (_, p)| !matches!(p, Pending::Entry(put) if put.actor == actor));
        self.resends.retain(|(_, put)| put.actor != actor);
    }
    fn abandoned(&mut self, now: Now, activation: &Activation, work: u64) {
        let Some(a) = self
            .actors
            .get_mut(&activation.actor)
            .filter(|a| a.activation == *activation)
        else {
            return;
        };
        a.planned_ms = None;
        let taken = a.open.take_if(|(open, _)| *open == work);
        if let Some((_, key)) = taken {
            self.reached.hit(Probe::RollbackDeletedEntry);
            self.pending
                .retain(|_, (_, p)| !matches!(p, Pending::Entry(put) if put.work == work && put.actor == activation.actor));
            self.resends
                .retain(|(_, put)| !(put.work == work && put.actor == activation.actor));
            // No saved state names this entry, so it can go at once. A PUT that arrives later
            // leaves an orphan, which a later wake retires.
            self.delete(now, key);
        }
    }
    fn wake_arrived(&mut self, now: Now, actor: String, entry: String) {
        let Some(a) = self.actors.get(&actor) else {
            self.reached.hit(Probe::WakeLoaded);
            let waiting = self.waiting_wakes.entry(actor.clone()).or_default();
            if !waiting.is_empty() {
                self.reached.hit(Probe::WakeJoinedWaiting);
            }
            if !waiting.contains(&entry) {
                waiting.push(entry);
            }
            self.out.push(Effect::Load(actor));
            return;
        };
        let is_current = a
            .current
            .as_ref()
            .is_some_and(|c| names::entry_key(c) == entry);
        if is_current {
            self.reached.hit(Probe::WakeFromCurrent);
            self.notice(now, &actor);
        } else {
            self.reached.hit(Probe::WakeFromOther);
            // The run decides from the database, because a commit naming this entry may be open.
            self.out.push(Effect::Cleanup {
                activation: a.activation.clone(),
                entry,
            });
        }
        self.out.push(Effect::WakeTaken(actor));
    }

    // ---- The scan ----
    fn start_listing(&mut self, now: Now) {
        if self.scan.listing {
            return;
        }
        self.scan.listing = true;
        self.scan.sent = 0;
        self.scan.cursor = None;
        self.scan.started_at = now.mono_ms;
        self.scan.next_at = now.mono_ms.saturating_add(self.config.scan_ms);
        self.send(now, Operation::list(names::PREFIX, None), Pending::List);
    }
    /// A wake of this entry's actor, once its name is known.
    fn wake(&mut self, now: Now, actor: Option<String>, entry: String) {
        match actor {
            Some(actor) => self.out.push(Effect::Wake { actor, entry }),
            None => self.send(now, Operation::get(entry.clone()), Pending::Named(entry)),
        }
    }
    /// An entry's body, read for the name of its actor. A read that said nothing wakes nobody, and the
    /// next scan finds the entry again.
    fn named(&mut self, entry: String, response: &Response) {
        let Response::Found { bytes, .. } = response else {
            return;
        };
        let actor = String::from_utf8(bytes.clone()).ok();
        if let Some(actor) =
            actor.filter(|actor| names::parse_entry_key_of(&entry, actor).is_some())
        {
            self.out.push(Effect::Wake { actor, entry });
        }
    }
    fn listed(&mut self, now: Now, response: Response) {
        let Response::Listed { keys, next } = response else {
            // The next scan tries again from the oldest key.
            self.reached.hit(Probe::ListingFailed);
            self.scan.listing = false;
            return;
        };
        // Measure rewakes from when this scan began (while still inside its scan period), so a
        // retry lands on the scan `wait` later rather than slipping an extra scan whenever that
        // listing answers faster than this one did. If a slow listing ran past `next_at`, measure
        // from now so the immediately following scan does not re-wake an entry just sent.
        // A listing that answers just before `next_at` can send a retry the next scan re-sends at
        // once, spending one doubling step; that is extra traffic, never a second fire, since
        // `waiting_wakes` and `WakeFromCurrent` absorb the repeat (focus ruling, 23 Nov, finding 280).
        let rewake_from = if now.mono_ms < self.scan.next_at {
            self.scan.started_at
        } else {
            now.mono_ms
        };
        for key in keys {
            self.forget_before(&key);
            self.scan.cursor = Some(key.clone());
            // An entry whose actor's segment is shortened names its actor in its body, which is read before the wake.
            let (minute_ms, actor) = match names::parse_entry_key(&key) {
                Some(name) => (name.minute_ms, Some(name.actor)),
                None => match names::shortened_entry_minute(&key) {
                    Some(minute_ms) => (minute_ms, None),
                    None => {
                        self.reached.hit(Probe::SkippedKey);
                        continue;
                    }
                },
            };
            if minute_ms > now.wall_ms {
                self.reached.hit(Probe::StoppedAtNotDue);
                self.scan.listing = false;
                return;
            }
            match self.rewakes.get(&key).copied() {
                Some(r) if r.at > now.mono_ms => self.reached.hit(Probe::WakeBackedOff),
                Some(r) => {
                    self.reached.hit(Probe::WakeAgain);
                    let wait = r.wait.saturating_mul(2).min(self.config.rewake_cap_ms);
                    self.rewakes.insert(
                        key.clone(),
                        Rewake {
                            at: rewake_from.saturating_add(wait),
                            wait,
                        },
                    );
                    self.wake(now, actor, key);
                }
                None => {
                    if self.scan.sent >= self.config.wake_limit {
                        self.reached.hit(Probe::WakeLimit);
                        self.scan.listing = false;
                        return;
                    }
                    self.scan.sent += 1;
                    let wait = self.config.rewake_ms;
                    self.rewakes.insert(
                        key.clone(),
                        Rewake {
                            at: rewake_from.saturating_add(wait),
                            wait,
                        },
                    );
                    self.wake(now, actor, key);
                }
            }
        }
        if let Some(token) = next {
            self.reached.hit(Probe::ListingPaged);
            self.send(
                now,
                Operation::list(names::PREFIX, Some(token)),
                Pending::List,
            );
        } else {
            // The listing ended, so a remembered entry after its last key is gone from the bucket.
            match self.scan.cursor.take() {
                Some(last) => self.rewakes.retain(|key, _| *key <= last),
                None => self.rewakes.clear(),
            }
            self.scan.listing = false;
        }
    }

    /// Keys arrive in order, so a remembered entry between the last key and this one is gone from
    /// the bucket.
    fn forget_before(&mut self, key: &str) {
        let from = match &self.scan.cursor {
            Some(cursor) => Bound::Excluded(cursor.as_str()),
            None => Bound::Unbounded,
        };
        let gone: Vec<String> = self
            .rewakes
            .range::<str, _>((from, Bound::Excluded(key)))
            .map(|(k, _)| k.clone())
            .collect();
        for k in gone {
            self.reached.hit(Probe::GoneEntryForgotten);
            self.rewakes.remove(&k);
        }
    }

    // ---- The election ----
    fn scanner_read(&mut self, now: Now, response: Response) {
        self.electing = false;
        let (condition, holds) = match response {
            Response::Missing => {
                self.reached.hit(Probe::ScannerCreated);
                (Condition::Absent, false)
            }
            Response::Found { etag, bytes } => {
                match serde_json::from_slice::<ScannerRecord>(&bytes) {
                    Ok(record) if record.holder == self.process => (Condition::Matches(etag), true),
                    Ok(record) if record.expires_ms > now.wall_ms => {
                        self.reached.hit(Probe::ScannerSeen);
                        self.lose_scanner();
                        return;
                    }
                    Ok(_) => {
                        self.reached.hit(Probe::ScannerExpired);
                        (Condition::Matches(etag), false)
                    }
                    Err(_) => {
                        self.reached.hit(Probe::ScannerUnreadable);
                        (Condition::Matches(etag), false)
                    }
                }
            }
            // Unknown. The next read tries again, and a holder keeps its time until then.
            _ => {
                self.reached.hit(Probe::ScannerReadUnknown);
                return;
            }
        };
        if !holds && self.is_scanner(now) {
            self.lose_scanner();
        }
        let record = ScannerRecord {
            holder: self.process,
            expires_ms: now.wall_ms.saturating_add(self.config.scanner_expiry_ms),
        };
        let bytes = serde_json::to_vec(&record).expect("a scanner record serializes");
        self.send(
            now,
            Operation::put(names::SCANNER_KEY, condition, bytes),
            Pending::ScannerWrite(record),
        );
    }
    /// The deadline of the scanner write out now, if one is.
    fn scanner_write_out(&self) -> Option<u64> {
        self.pending
            .values()
            .filter(|(_, pending)| matches!(pending, Pending::ScannerWrite(_)))
            .map(|(deadline, _)| *deadline)
            .max()
    }
    fn scanner_written(&mut self, now: Now, record: ScannerRecord, response: &Response) {
        if !matches!(response, Response::Stored { .. }) {
            self.reached.hit(Probe::ScannerWriteLost);
            return;
        }
        let won = !self.is_scanner(now);
        self.scanner_until = Some(record.expires_ms);
        if won {
            self.reached.hit(Probe::ScannerWon);
            // A new scanner holds no state from the last one, and its first scan starts at the
            // oldest key.
            self.rewakes.clear();
            self.start_listing(now);
        }
    }
    fn lose_scanner(&mut self) {
        if self.scanner_until.is_some() {
            self.reached.hit(Probe::ScannerLost);
        }
        self.scanner_until = None;
        self.rewakes.clear();
        self.scan.listing = false;
        self.pending.retain(|_, (_, p)| !matches!(p, Pending::List));
    }
}
