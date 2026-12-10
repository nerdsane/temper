//! The audit's rules for durable timers. It reads the bucket's keys and rebuilt images, and what
//! each handler start sees, with its own parsers. It reads no state of `Timers`.
//!
//! Most rules follow a property in `models/timer_firing.qnt` or `models/timer_entries.qnt`.
use super::exec::{Op, SimActor, TimerPayload};
use super::replay::{self, TimerImage};
use super::{Activation, BTreeMap, BTreeSet, Cluster, IoId, Operation, Response};
use temperd_execution::core::{Chosen, Stage, Turn, View};
use temperd_ownership::{Effect, Process, bucket_segment};
use temperd_storage::db::TimerRow;

const MINUTE_MS: u64 = 60_000;

/// One restorable state, as rebuilt from the bucket.
#[derive(Debug, Default)]
struct Restorable {
    epoch: u64,
    image: TimerImage,
    /// The whole image, for a type that writes no programs, whose rows only its owner can read.
    bytes: Vec<u8>,
}

/// How far a key's fixed-width date is from the epoch, read without the crate's own calendar.
/// Years are counted one at a time, which is slow and hard to get wrong.
fn parse_minute(day: &str, hour: &str, minute: &str) -> Option<u64> {
    let mut parts = day.split('-');
    let year: u64 = parts.next()?.parse().ok()?;
    let month: u64 = parts.next()?.parse().ok()?;
    let date: u64 = parts.next()?.parse().ok()?;
    let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let mut days: u64 = (1970..year).map(|y| if leap(y) { 366 } else { 365 }).sum();
    for m in 1..month {
        days += match m {
            2 if leap(year) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
    }
    days += date.checked_sub(1)?;
    let hour: u64 = hour.parse().ok()?;
    let minute: u64 = minute.parse().ok()?;
    Some(days * 1_440 * MINUTE_MS + (hour * 60 + minute) * MINUTE_MS)
}

/// An entry's actor segment and minute.
#[must_use]
pub fn parse_wake_key(key: &str) -> Option<(String, u64)> {
    let parts: Vec<&str> = key.strip_prefix("wake/")?.split('/').collect();
    let [day, hour, minute, actor, _id] = parts.as_slice() else {
        return None;
    };
    Some(((*actor).to_owned(), parse_minute(day, hour, minute)?))
}

/// What each kind of run did last on one activation, for the turns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LastTurn {
    #[default]
    None,
    Message,
    Timer,
}

/// An actor whose run failed at its size cap, until a commit writes, a restore takes it to before that run's commit,
/// or its process loses it. It outlives an activation. The core gives messages turns with all the actor owes itself,
/// which counts here as a timer's.
#[derive(Debug)]
struct AtItsCap {
    epoch: u64,
    /// The commit its run failed at. Only a commit past it wrote anything.
    seq: u64,
    /// Whose run ended last with no write. The core's own choice is judged from its report (`Execution::cap_choice`).
    last: LastTurn,
    seen: Seen,
    /// Ownership unloaded or routed the actor on this process since the mark was set. The core drops its own mark at
    /// most unloads and at a route while claiming (core.rs `fence`, `route`), which the audit can't tell apart from the
    /// unloads where it keeps it (RED.md), so only a mark with neither since is one the core must hold too.
    left: bool,
}

/// What an actor's core said of its load after the last step.
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    stage: Option<Stage>,
    held: bool,
}

impl Seen {
    fn of(v: &View) -> Self {
        Self {
            stage: Some(v.stage),
            held: v.activation.is_some(),
        }
    }
}

impl LastTurn {
    const fn of(message: bool) -> Self {
        if message { Self::Message } else { Self::Timer }
    }
}

#[derive(Debug, Default)]
pub struct TimerAudit {
    /// Wake entries the bucket holds, by key.
    stored: BTreeSet<String>,
    /// Entries a passed ticket named. Deleting one of these is allowed.
    retirable: BTreeSet<String>,
    /// Who last wrote the scanner's record.
    scanner_holder: Option<temperd_ownership::Process>,
    /// Entries deleted because the run that took them rolled back.
    retirable_after_taken: BTreeSet<String>,
    /// What a restore of each actor would return now, by actor segment.
    restorable: BTreeMap<String, Restorable>,
    /// How many times any of those has changed.
    restorable_changes: u64,
    /// Failed firings whose retry run has not committed, by activation.
    awaiting_retry: BTreeMap<(String, u64), BTreeSet<String>>,
    /// Each setting's retries, as its setter asked.
    settings: BTreeMap<u64, u32>,
    /// Who set each setting, so the last check knows which reached a caller.
    setters: BTreeMap<u64, u64>,
    /// How many firings of each setting have failed, and when each attempt first did.
    failures: BTreeMap<u64, (u32, BTreeMap<u32, u64>)>,
    last_turn: BTreeMap<(String, u64), LastTurn>,
    at_its_cap: BTreeMap<(Process, String), AtItsCap>,
    /// What each actor's core said before the step now running: a due timer, waiting messages.
    before_step: BTreeMap<(u64, String), (bool, bool)>,
    /// A wall clock was moved, so differences between two clock reads say nothing.
    pub skewed: bool,
    /// Violations seen in record-only mode go to the main audit.
    pending: Vec<String>,
    /// Entries a node put in the bucket, counting each key once.
    written: u64,
    /// Handler starts for each setting and attempt.
    started: BTreeSet<(u64, u32)>,
    fired_count: u64,
    last_fired_at: u64,
    /// The activation each setting last failed under.
    failed_under: BTreeMap<u64, (String, u64)>,
    /// The setting and order of each firing, for tests.
    pub fired_log: Vec<(String, String, u64, u32, u64)>,
}

impl TimerAudit {
    fn reject(&mut self, violation: String) {
        self.pending.push(violation);
    }
    /// This actor is at its size cap, and its last turn was its own.
    fn owes_a_message_its_turn(&self, a: &Activation) -> bool {
        self.at_its_cap
            .get(&(a.holder, a.actor.clone()))
            .is_some_and(|mark| mark.last == LastTurn::Timer)
    }
    /// A program names the settings it may make.
    pub(super) fn note_program(&mut self, message: u64, program: &[Op]) {
        for op in program {
            if let Op::SetTimer {
                setting,
                retries,
                then,
                ..
            } = op
            {
                self.settings.insert(*setting, *retries);
                self.setters.insert(*setting, message);
                self.note_chained(then);
            }
        }
    }
    fn note_chained(&mut self, program: &[Op]) {
        for op in program {
            if let Op::SetTimer {
                setting,
                retries,
                then,
                ..
            } = op
            {
                self.settings.insert(*setting, *retries);
                self.note_chained(then);
            }
        }
    }
    /// A restore of this actor would return a timer.
    pub(super) fn holds_rows(&self, actor: &str) -> bool {
        self.restorable
            .get(&bucket_segment(actor))
            .is_some_and(|r| !r.image.rows.is_empty())
    }
    /// What a restore would return now, by actor segment.
    #[must_use]
    pub(super) fn restorable_rows(&self, segment: &str) -> &[TimerRow] {
        self.restorable.get(segment).map_or(&[], |r| &r.image.rows)
    }
    /// The rule behind `DELETE_WHEN_SAVED` and `CLEANUP_ON_ARRIVAL`.
    pub(super) fn tickets_retire(&mut self, entries: Vec<String>) {
        self.retirable.extend(entries);
    }
    fn check_actor(&mut self, segment: &str) {
        let Some(r) = self.restorable.get(segment) else {
            return;
        };
        let earliest = r.image.rows.iter().map(|t| t.deadline_ms).min();
        let current = r.image.current.clone();
        let undone = r.image.undone.clone();
        let epoch = r.epoch;
        if let Some(setting) = undone.first() {
            self.reject(format!(
                "epoch {epoch} of {segment} holds a write from failed setting {setting}"
            ));
        }
        if let Some(earliest) = earliest {
            let minute = earliest - earliest % MINUTE_MS;
            let covered = self
                .stored
                .iter()
                .any(|key| parse_wake_key(key).is_some_and(|(a, m)| a == segment && m <= minute));
            if !covered {
                self.reject(format!(
                    "{segment} has a restorable timer at {earliest} and no stored entry covers it"
                ));
            }
            let named = current.as_deref().and_then(parse_wake_key);
            if !named.is_some_and(|(_, m)| m <= minute) {
                self.reject(format!(
                    "{segment} has a restorable timer at {earliest}, and its named entry \
                     {current:?} does not cover it"
                ));
            }
        }
        if let Some(name) = &current
            && !self.stored.contains(name)
        {
            self.reject(format!(
                "{segment}'s restorable state names {name}, which the bucket does not hold"
            ));
        }
    }
}

impl<A: SimActor> Cluster<A> {
    /// A wake entry an earlier run of the cluster left in the bucket before any node boots is stored, as one this run
    /// put is, so a restorable timer it covers is covered.
    pub(super) fn timers_preloaded(&mut self, key: &str) {
        if parse_wake_key(key).is_some() {
            self.audit.timers.stored.insert(key.to_owned());
        }
    }
    /// Run every rule that one applied bucket request can break.
    pub(super) fn timers_applied(
        &mut self,
        op: &Operation,
        response: &Response,
    ) -> Result<(), String> {
        let mut touched = None;
        match (op, response) {
            (Operation::Put { key, bytes, .. }, Response::Stored { .. })
                if key == temperd_timers::names::SCANNER_KEY =>
            {
                let record: Option<temperd_timers::core::ScannerRecord> =
                    serde_json::from_slice(bytes).ok();
                if let Some(holder) = record.map(|r| r.holder) {
                    let last = self.audit.timers.scanner_holder.replace(holder);
                    if last.is_some_and(|last| last != holder) {
                        self.coverage.insert("an elected scanner was replaced");
                    }
                }
            }
            (Operation::Put { key, .. }, Response::Stored { .. }) if key.starts_with("wake/") => {
                if parse_wake_key(key).is_some() {
                    if self.audit.timers.stored.insert(key.clone()) {
                        self.audit.timers.written += 1;
                    }
                    self.coverage.insert("an entry reached the bucket");
                    if self.audit.timers.retirable_after_taken.contains(key) {
                        self.coverage.insert("a late PUT left an orphan");
                    }
                }
            }
            (Operation::Delete { key }, Response::Deleted) if key.starts_with("wake/") => {
                if self.audit.timers.stored.remove(key) {
                    self.coverage.insert("an entry was deleted");
                }
                if let Some((segment, _)) = parse_wake_key(key) {
                    touched = Some(segment);
                }
            }
            (Operation::Put { key, .. }, Response::Stored { .. }) => {
                if let Some(file) = replay::parse_file_key(key)
                    && let Some(segment) = file.actor_prefix.strip_prefix("actors/")
                {
                    let segment = segment.to_owned();
                    if let Some((epoch, image)) = self.audit.restorable_image(&file.actor_prefix)? {
                        let bytes = if A::WRITES_PROGRAMS {
                            vec![]
                        } else {
                            image.clone()
                        };
                        let read = replay::read_timers(image)?;
                        self.audit.timers.restorable.insert(
                            segment.clone(),
                            Restorable {
                                epoch,
                                image: read,
                                bytes,
                            },
                        );
                        self.audit.timers.restorable_changes += 1;
                    }
                    touched = Some(segment);
                }
            }
            _ => {}
        }
        if let Some(segment) = touched {
            self.audit.timers.check_actor(&segment);
        }
        self.audit_timer_violations()
    }
    pub(super) fn audit_timer_violations(&mut self) -> Result<(), String> {
        for violation in std::mem::take(&mut self.audit.timers.pending) {
            self.audit.violation(violation)?;
        }
        Ok(())
    }
    /// A delete of an entry follows a passed check of a ticket naming it, or the rollback of the
    /// run that made it. This looks at the request as it leaves the node.
    pub(super) fn timers_sent(
        &mut self,
        node: u64,
        id: IoId,
        op: &Operation,
    ) -> Result<(), String> {
        if let (IoId::Timers(_), Operation::Delete { key }) = (id, op) {
            let taken = self
                .nodes
                .get(&node)
                .is_some_and(|h| h.exec.taken_uncommitted(key));
            if !taken && !self.audit.timers.retirable.contains(key) {
                self.audit.violation(format!(
                    "entry {key} was deleted with no passed ticket naming it and no rollback"
                ))?;
            }
            if taken {
                self.coverage.insert("a rollback deleted the entry it took");
                self.audit.timers.retirable_after_taken.insert(key.clone());
            }
        }
        Ok(())
    }
    /// An entry in the bucket has come due.
    pub(super) fn timers_entry_due(&self, now_ms: u64) -> bool {
        self.audit
            .timers
            .stored
            .iter()
            .any(|key| parse_wake_key(key).is_some_and(|(_, minute)| minute <= now_ms))
    }
    /// A check failed, and the entry the actor relied on stays for its new owner.
    pub(super) fn timers_fenced(&mut self, actor: &str) {
        let segment = bucket_segment(actor);
        let holds = self
            .audit
            .timers
            .stored
            .iter()
            .any(|key| parse_wake_key(key).is_some_and(|(a, _)| a == segment));
        if holds {
            self.coverage
                .insert("a fenced owner left its entry in place");
        }
    }
    /// What this actor's core said at the end of the last step.
    pub(super) fn timers_step_done(&mut self, node: u64) {
        let scanners = self
            .nodes
            .values()
            .filter(|h| {
                h.node
                    .engine()
                    .is_some_and(|e| e.timers().is_scanner(h.now()))
            })
            .count();
        if scanners > 1 {
            self.coverage.insert("two scanners at once");
        }
        let Some(core) = self
            .nodes
            .get(&node)
            .and_then(|h| h.node.engine())
            .map(temperd_execution::engine::Engine::execution)
        else {
            return;
        };
        let mut seen = vec![];
        for actor in core.actors() {
            if let Some(v) = core.view(actor) {
                seen.push((actor.to_owned(), v.timer_due, !v.mailbox.is_empty()));
                if v.holding_entry {
                    self.coverage.insert("a commit waited for its entry");
                }
                if v.retry_pending {
                    self.coverage.insert("a retry run was waiting");
                }
            }
        }
        if let Some(process) = self.nodes.get(&node).map(|h| h.node.process()) {
            for ((holder, actor), mark) in &mut self.audit.timers.at_its_cap {
                if *holder == process {
                    mark.seen = core.view(actor).as_ref().map(Seen::of).unwrap_or_default();
                }
            }
        }
        for (actor, due, mail) in seen {
            self.audit
                .timers
                .before_step
                .insert((node, actor), (due, mail));
        }
    }
    fn turns(&mut self, node: u64, activation: &Activation, turn: LastTurn) {
        let key = (activation.actor.clone(), activation.epoch);
        let last = self.audit.timers.last_turn.get(&key).copied();
        let before = self
            .audit
            .timers
            .before_step
            .get(&(node, activation.actor.clone()))
            .copied();
        let (due, mail) = before.unwrap_or_default();
        if last == Some(LastTurn::Timer) && turn == LastTurn::Timer && mail {
            self.audit.timers.reject(format!(
                "two timers ran in a row on {} while a message waited",
                activation.actor
            ));
        }
        if last == Some(LastTurn::Message) && turn == LastTurn::Message && due {
            // The core says for itself when an overdue timer's pace turned it away and let this message by.
            let let_by_pace = self
                .nodes
                .get(&node)
                .and_then(|h| h.node.engine())
                .and_then(|e| e.execution().view(&activation.actor))
                .is_some_and(|v| v.let_by_pace);
            if let_by_pace {
                self.coverage.insert("a timer's pace let a message by");
            } else if self.audit.timers.owes_a_message_its_turn(activation) {
                self.coverage
                    .insert("a message took its turn at the size cap before a due timer");
            } else {
                self.audit.timers.reject(format!(
                    "two messages ran in a row on {} while a timer was due",
                    activation.actor
                ));
            }
        }
        if (turn == LastTurn::Timer && mail) || (turn == LastTurn::Message && due) {
            self.coverage.insert("a message and a timer took turns");
        }
        self.audit.timers.last_turn.insert(key, turn);
    }
    /// A message starts. No retry run may be waiting, unless the actor is at its size cap and its last turn there was
    /// its own, and it has to be a message's turn.
    pub(super) fn audit_turns_message(&mut self, node: u64, actor: &str) -> Result<(), String> {
        let activation = self
            .nodes
            .get(&node)
            .and_then(|h| h.node.activation(actor))
            .cloned();
        if let Some(a) = activation {
            let key = (a.actor.clone(), a.epoch);
            if self
                .audit
                .timers
                .awaiting_retry
                .get(&key)
                .is_some_and(|set| !set.is_empty())
            {
                if self.audit.timers.owes_a_message_its_turn(&a) {
                    self.coverage
                        .insert("a message took its turn at the size cap before a retry run");
                } else {
                    self.audit
                        .timers
                        .reject(format!("a message started on {actor} ahead of a retry run"));
                }
            }
            self.turns(node, &a, LastTurn::Message);
        }
        self.audit_timer_violations()
    }
    /// A timer run took the timer's turn, whatever it delivered.
    pub(super) fn timer_turn(&mut self, node: u64, activation: &Activation) {
        self.turns(node, activation, LastTurn::Timer);
    }
    /// A timer handler starts, with this row, and these are the node's committed rows.
    pub(super) fn timer_started(
        &mut self,
        node: u64,
        activation: &Activation,
        row: &TimerRow,
        saved: &[TimerRow],
        now_ms: u64,
    ) -> Result<(), String> {
        self.turns(node, activation, LastTurn::Timer);
        self.coverage.insert("a timer fired");
        if saved.iter().filter(|r| r.deadline_ms <= now_ms).count() > 1 {
            self.coverage.insert("several timers were due at once");
        }
        if row.attempt > 0 {
            self.coverage.insert("a retry fired");
        }
        let earlier_owner = self
            .audit
            .timers
            .restorable
            .get(&bucket_segment(&activation.actor))
            .and_then(|r| r.image.current.as_deref())
            .and_then(|key| key.rsplit('/').next())
            .and_then(|id| id.split('-').next())
            .and_then(|epoch| epoch.parse::<u64>().ok())
            .is_some_and(|epoch| epoch < activation.epoch);
        if earlier_owner {
            self.coverage
                .insert("a timer fired on an entry from an earlier owner");
        }
        let actor = activation.actor.clone();
        let payload: Option<TimerPayload> = serde_json::from_slice(&row.payload).ok();
        let t = &mut self.audit.timers;
        if row.deadline_ms > now_ms {
            t.reject(format!(
                "{} started at {now_ms}, before its deadline {}",
                row.name, row.deadline_ms
            ));
        }
        if !saved
            .iter()
            .any(|r| r.name == row.name && r.generation == row.generation)
        {
            t.reject(format!(
                "{} started under a setting no saved row holds",
                row.name
            ));
        }
        if let Some(earlier) = saved.iter().find(|r| {
            r.deadline_ms <= now_ms && (r.deadline_ms, &r.name) < (row.deadline_ms, &row.name)
        }) {
            t.reject(format!(
                "{} started while {} was due earlier",
                row.name, earlier.name
            ));
        }
        let key = (actor.clone(), activation.epoch);
        if t.awaiting_retry
            .get(&key)
            .is_some_and(|set| !set.is_empty())
        {
            t.reject(format!(
                "{} started on {actor} ahead of a retry run",
                row.name
            ));
        }
        let Some(payload) = payload.filter(|_| A::WRITES_PROGRAMS) else {
            if A::WRITES_PROGRAMS {
                t.reject(format!(
                    "{} has a payload the test actor did not write",
                    row.name
                ));
            } else {
                // Its payload is its own, so the rules about a program's settings say nothing here.
                t.fired_count += 1;
                t.last_fired_at = t.last_fired_at.max(now_ms);
            }
            return self.audit_timer_violations();
        };
        t.fired_count += 1;
        t.last_fired_at = t.last_fired_at.max(now_ms);
        t.fired_log.push((
            actor.clone(),
            row.name.clone(),
            payload.setting,
            row.attempt,
            now_ms,
        ));
        let repeated = !t.started.insert((payload.setting, row.attempt));
        let moved = row.attempt > 0
            && t.failed_under
                .get(&payload.setting)
                .is_some_and(|(_, epoch)| *epoch != activation.epoch);
        let sets_itself = payload
            .then
            .iter()
            .any(|op| matches!(op, Op::SetTimer { name, .. } if *name == row.name));
        if let Some(given) = t.settings.get(&payload.setting).copied()
            && row.retries_left + row.attempt != given
        {
            t.reject(format!(
                "setting {}: {} retries left and {} failures, of {given} retries",
                payload.setting, row.retries_left, row.attempt
            ));
        }
        if !t.skewed
            && row.attempt > 0
            && let Some(failed_at) = t
                .failures
                .get(&payload.setting)
                .and_then(|(_, at)| at.get(&(row.attempt - 1)))
                .copied()
        {
            let wait = 2_000_u64
                .checked_shl(row.attempt - 1)
                .unwrap_or(u64::MAX)
                .min(120_000);
            if row.deadline_ms < failed_at.saturating_add(wait) {
                t.reject(format!(
                    "setting {}: a retry's deadline {} is under {wait} after its failure at {failed_at}",
                    payload.setting, row.deadline_ms
                ));
            }
        }
        // A firing already in what a restore returns must not start again, on the owner whose
        // own files those are. An owner of another epoch may lawfully repeat it: at least once.
        let segment = bucket_segment(&actor);
        if let Some(r) = t.restorable.get(&segment)
            && r.epoch == activation.epoch
            && r.image.fired.contains(&payload.setting)
            && r.image.rows.iter().all(|x| x.generation != row.generation)
        {
            let setting = payload.setting;
            t.reject(format!(
                "setting {setting} fired again after its firing was stored"
            ));
        }
        if repeated {
            self.coverage.insert("a firing repeated after a crash");
        }
        if moved {
            self.coverage
                .insert("a retry fired after a takeover, with its attempt kept");
        }
        if sets_itself {
            self.coverage.insert("a timer handler set its own name");
        }
        self.audit_timer_violations()
    }
    /// A firing failed. Its retry run is the next thing to run.
    pub(super) fn timer_failed(
        &mut self,
        activation: &Activation,
        name: &str,
        setting: Option<(u64, u32)>,
        now_ms: u64,
    ) {
        self.coverage.insert("a firing failed");
        let t = &mut self.audit.timers;
        t.awaiting_retry
            .entry((activation.actor.clone(), activation.epoch))
            .or_default()
            .insert(name.to_owned());
        if let Some((setting, attempt)) = setting {
            let failures = t.failures.entry(setting).or_default();
            failures.0 += 1;
            failures.1.entry(attempt).or_insert(now_ms);
            t.failed_under
                .insert(setting, (activation.actor.clone(), activation.epoch));
        }
    }
    /// A run started on an actor at its size cap. The core's report of its choice says what waited before it chose:
    /// after the actor's own turn, a waiting message goes ahead of a retry, reconcile or cleanup run. `started` is the
    /// run the harness saw start, so a report naming another run, or one that wasn't waiting, fails on its own.
    /// With no report, a run that started on an actor whose mark the core must hold too, and which the core still has
    /// open, fails: the core reports a choice for every run it starts while marked (core.rs `try_start`).
    pub(super) fn audit_cap_choice(&mut self, node: u64, actor: &str, started: Chosen) {
        let Some(h) = self.nodes.get(&node) else {
            return;
        };
        let core = h.node.engine().map(|engine| engine.execution());
        let Some(choice) = core.and_then(|c| c.cap_choice(actor)) else {
            let open = core.and_then(|c| c.view(actor)).is_some_and(|v| v.run_open);
            let key = (h.node.process(), actor.to_owned());
            let marked = self
                .audit
                .timers
                .at_its_cap
                .get(&key)
                .is_some_and(|mark| !mark.left);
            if open && marked {
                self.audit.timers.reject(format!(
                    "a run started on {actor} at its size cap and the core reported no choice"
                ));
            }
            return;
        };
        self.coverage
            .insert("a run started at the size cap with the core's report of its choice");
        let was_waiting = match choice.chosen {
            Chosen::Message => choice.waiting > 0,
            Chosen::Timer => choice.timer_due,
            Chosen::Retry => choice.retry,
            Chosen::Reconcile => choice.reconcile,
            Chosen::Cleanup => choice.cleanup,
        };
        if choice.chosen != started || !was_waiting {
            self.audit.timers.reject(format!(
                "the core reported choosing a run it could not have taken at the size cap: {started:?} started on \
                 {actor}, and the report says {choice:?}"
            ));
            return;
        }
        let waited = choice.waiting > 0;
        let library = match choice.chosen {
            Chosen::Retry => Some("retry"),
            Chosen::Reconcile => Some("reconcile"),
            Chosen::Cleanup => Some("cleanup"),
            Chosen::Message | Chosen::Timer => None,
        };
        if choice.last == Turn::Timer && waited {
            if let Some(kind) = library {
                self.audit.timers.reject(format!(
                    "a {kind} run started on {actor} at its size cap ahead of a waiting message"
                ));
            } else if choice.chosen == Chosen::Message {
                let owed = [
                    (
                        choice.retry,
                        "a waiting message was chosen at the size cap ahead of a retry run",
                    ),
                    (
                        choice.reconcile,
                        "a waiting message was chosen at the size cap ahead of a reconcile run",
                    ),
                    (
                        choice.cleanup,
                        "a waiting message was chosen at the size cap ahead of a cleanup run",
                    ),
                ];
                for &(waits, label) in &owed {
                    if waits {
                        self.coverage.insert(label);
                    }
                }
                if choice.accepted_rebuilding
                    && (choice.retry || choice.reconcile || choice.cleanup)
                {
                    self.coverage.insert(
                        "a message accepted while rebuilding was chosen at the size cap ahead of a library run",
                    );
                }
            }
        }
        if choice.last == Turn::Message && waited {
            match choice.chosen {
                Chosen::Retry => {
                    self.coverage
                        .insert("a retry run went ahead of a second message at the size cap");
                }
                Chosen::Timer => {
                    self.coverage
                        .insert("a due timer went ahead of a second message at the size cap");
                }
                _ => {}
            }
        }
    }
    /// The run an actor had open committed or rolled back. `seq` is its newest commit, and storage said whether the
    /// run was rolled back at its size cap.
    pub(super) fn cap_turn_ended(
        &mut self,
        a: &Activation,
        message: bool,
        seq: u64,
        at_its_cap: bool,
    ) {
        let key = (a.holder, a.actor.clone());
        let marks = &mut self.audit.timers.at_its_cap;
        if at_its_cap {
            let mark = AtItsCap {
                epoch: a.epoch,
                seq,
                last: LastTurn::of(message),
                seen: Seen {
                    held: true,
                    ..Seen::default()
                },
                left: false,
            };
            marks.insert(key, mark);
        } else if marks.get(&key).is_some_and(|mark| seq > mark.seq) {
            marks.remove(&key);
        } else if let Some(mark) = marks.get_mut(&key) {
            mark.last = LastTurn::of(message);
        }
    }
    /// A restore took this actor's database on this node to the commit storage says it holds. A mark belongs to the
    /// commit its run failed at, so a restore to before that commit ends it, as it does in the core.
    pub(super) fn cap_restored(&mut self, node: u64, actor: &str) {
        let Some(h) = self.nodes.get(&node) else {
            return;
        };
        let seq = h.node.status(actor).committed_seq;
        let key = (h.node.process(), actor.to_owned());
        let marks = &mut self.audit.timers.at_its_cap;
        if marks.get(&key).is_some_and(|mark| seq < mark.seq) {
            marks.remove(&key);
        }
    }
    /// Ownership decided this. A mark goes with the actor, unless its storage failed or a claim of it did.
    pub(super) fn cap_owner(&mut self, process: Process, effect: &Effect) {
        let marks = &mut self.audit.timers.at_its_cap;
        let mut lost = None;
        match effect {
            Effect::Restore(a) => {
                let key = (process, a.actor.clone());
                if let Some(mark) = marks.get_mut(&key) {
                    mark.seen.held = true;
                    // Each claim takes the next epoch, so past that one another claim came between.
                    let next = a.epoch <= mark.epoch.saturating_add(1);
                    mark.epoch = a.epoch;
                    lost = (!next).then_some(key);
                }
            }
            Effect::Route { actor, .. } => {
                let key = (process, actor.clone());
                if let Some(mark) = marks.get_mut(&key) {
                    mark.left = true;
                }
                let claiming = |mark: &AtItsCap| mark.seen.stage == Some(Stage::Claiming);
                lost = marks.get(&key).is_some_and(claiming).then_some(key);
            }
            Effect::Unload { actor, reason } => {
                let key = (process, actor.clone());
                if let Some(mark) = marks.get_mut(&key) {
                    mark.left = true;
                }
                if let Some(mark) = marks.get_mut(&key)
                    && std::mem::take(&mut mark.seen.held)
                    && reason != "storage failed"
                {
                    lost = Some(key);
                }
            }
            Effect::Stopped(_) => marks.retain(|(holder, _), _| *holder != process),
            _ => {}
        }
        if let Some(key) = lost {
            marks.remove(&key);
        }
    }
    /// A retry run started, so it is no longer waiting.
    pub(super) fn retry_started(&mut self, activation: &Activation, name: &str) {
        if let Some(set) = self
            .audit
            .timers
            .awaiting_retry
            .get_mut(&(activation.actor.clone(), activation.epoch))
        {
            set.remove(name);
        }
        self.coverage.insert("a retry run ran");
    }
    /// After recovery every restorable timer has fired or given up, and every setting a caller
    /// heard about has ended in a way the saved state can show.
    pub fn timers_settled(&self, actors: &[&str]) -> Result<(), String> {
        let t = &self.audit.timers;
        for actor in actors {
            let segment = bucket_segment(actor);
            let Some(r) = t.restorable.get(&segment) else {
                continue;
            };
            if let Some(row) = r.image.rows.first() {
                return Err(format!(
                    "{actor} still has a timer after recovery: {} at {}",
                    row.name, row.deadline_ms
                ));
            }
            for (setting, message) in &t.setters {
                let Some(call) = self.audit.call(*message) else {
                    continue;
                };
                if call.actor != *actor || call.reply().is_none() {
                    continue;
                }
                let fired = r.image.fired.contains(setting);
                let ended = r.image.ended.contains(setting);
                let given = t.settings.get(setting).copied().unwrap_or(0);
                let gave_up = t.failures.get(setting).is_some_and(|f| f.0 > given);
                if !fired && !ended && !gave_up {
                    return Err(format!(
                        "setting {setting} of {actor} reached its caller, and it never fired, \
                         ended or gave up"
                    ));
                }
            }
        }
        Ok(())
    }
    /// The wall clock the cluster's global time has reached.
    #[must_use]
    pub const fn wall_now(&self) -> u64 {
        self.wall
    }
    /// When the newest firing started.
    #[must_use]
    pub const fn last_fired_at(&self) -> u64 {
        self.audit.timers.last_fired_at
    }
    /// How many entries have reached the bucket.
    #[must_use]
    pub const fn entries_written(&self) -> u64 {
        self.audit.timers.written
    }
    /// How many firings have started.
    #[must_use]
    pub const fn timers_fired(&self) -> u64 {
        self.audit.timers.fired_count
    }
    /// What a node's cores hold about an actor, for a failure's message.
    #[must_use]
    pub fn timer_debug(&self, node: u64, actor: &str) -> String {
        let Some(h) = self.nodes.get(&node) else {
            return "down".into();
        };
        let Some(engine) = h.node.engine() else {
            return "no engine".into();
        };
        format!(
            "view {:?}, earliest {:?}, current {:?}, activation {:?}, status {:?}, wall {}",
            engine.execution().view(actor),
            engine.timers().earliest_ms(actor),
            engine.timers().current(actor),
            h.node.activation(actor),
            h.node.status(actor),
            h.now().wall_ms,
        )
    }
    /// Whether this node believes it is the scanner, and when it next wakes.
    #[must_use]
    pub fn scanner_view(&self, node: u64) -> (bool, Option<u64>) {
        let Some(h) = self.nodes.get(&node) else {
            return (false, None);
        };
        (
            h.node
                .engine()
                .is_some_and(|e| e.timers().is_scanner(h.now())),
            self.next_wakeup_ms(node),
        )
    }
    /// Entries still in the bucket, for tests.
    #[must_use]
    pub fn wake_entries(&self) -> Vec<String> {
        self.audit.timers.stored.iter().cloned().collect()
    }
    /// A row a restore of this actor would return, read from the image by plain SQL. Only for a type
    /// that writes no programs.
    pub fn restorable_value(&self, actor: &str, key: &[u8]) -> Result<Option<Vec<u8>>, String> {
        match self.audit.timers.restorable.get(&bucket_segment(actor)) {
            Some(r) => replay::read_value(r.bytes.clone(), key),
            None => Ok(None),
        }
    }
    /// What a handler on this node would read under this key now, saved or not. `None` if the node has no database for it.
    pub fn local_value(
        &self,
        node: u64,
        actor: &str,
        key: &[u8],
    ) -> Result<Option<Option<Vec<u8>>>, String> {
        let Some(slot) = self.nodes.get(&node).and_then(|h| h.local.slot(actor).ok()) else {
            return Ok(None);
        };
        slot.observe(|txn| txn.get(key))
            .map(Some)
            .map_err(String::from)
    }
    /// The timer rows a handler on this node would read now, saved or not. `None` if the node has no database for it.
    pub fn local_timers(
        &self,
        node: u64,
        actor: &str,
    ) -> Result<Option<Vec<temperd_storage::db::TimerRow>>, String> {
        let Some(slot) = self.nodes.get(&node).and_then(|h| h.local.slot(actor).ok()) else {
            return Ok(None);
        };
        slot.observe(|txn| txn.timers())
            .map(Some)
            .map_err(String::from)
    }
    /// How many times what a restore would return has changed, on any actor.
    #[must_use]
    pub const fn restorable_changes(&self) -> u64 {
        self.audit.timers.restorable_changes
    }
    /// What a restore of this actor would return, for tests.
    #[must_use]
    pub fn restorable_timers(&self, actor: &str) -> Option<&TimerImage> {
        self.audit
            .timers
            .restorable
            .get(&bucket_segment(actor))
            .map(|r| &r.image)
    }
}

#[cfg(test)]
mod tests {
    use super::super::exec::Op;
    use super::super::timers_scenarios::{send, set_timer, settle, start};
    use super::super::{Cluster, Ended, Step};
    use temperd_execution::engine::Input as EngineInput;

    const A: &str = "account-42";

    /// The actor's first message runs `first`, and its second fails at a size cap small enough for a test.
    fn at_its_cap(first: Op) -> Result<Cluster, String> {
        let mut c = Cluster::new();
        c.config.max_db_bytes = 256 << 10;
        c.config.sqlite_max_db_bytes = 4 << 20;
        start(&mut c, &[1])?;
        send(&mut c, 1, A, 1, vec![first])?;
        settle(&mut c)?;
        send(&mut c, 1, A, 2, vec![Op::Spill])?;
        settle(&mut c)?;
        assert!(c.coverage.contains("an actor waited at its size cap"));
        Ok(c)
    }
    fn wall(c: &Cluster) -> u64 {
        c.nodes.get(&1).map_or(0, |h| h.now().wall_ms)
    }
    fn pass(c: &mut Cluster, look: bool) -> Result<(), String> {
        c.step(Step::Advance(500))?;
        if look {
            c.step(Step::Timer(1))?;
        }
        settle(c)
    }
    fn until(c: &mut Cluster, reached: &str) -> Result<(), String> {
        for _ in 0..60 {
            if c.coverage.contains(reached) {
                return Ok(());
            }
            pass(c, true)?;
        }
        Err(format!("30 s went by without {reached}"))
    }
    /// Asks the same read again after each refusal, as a caller does, until one is accepted, and returns its ID.
    fn read(c: &mut Cluster, from: u64, look: bool) -> Result<u64, String> {
        for id in from..from + 60 {
            send(c, 1, A, id, vec![Op::Read])?;
            if c.audit.call(id).and_then(crate::Call::ended) != Some(Ended::Refused) {
                settle(c)?;
                return Ok(id);
            }
            pass(c, look)?;
        }
        Err("30 s of reads were all refused".into())
    }
    fn replied(c: &Cluster, id: u64) -> bool {
        c.audit.call(id).and_then(crate::Call::ended) == Some(Ended::Reply)
    }
    fn retry_waits(c: &Cluster) -> bool {
        let engine = c.nodes.get(&1).and_then(|h| h.node.engine());
        engine
            .and_then(|e| e.execution().view(A))
            .is_some_and(|v| v.retry_pending)
    }
    /// A timer's firing fails while its actor is at the cap, and a read refused in the wait after it goes first.
    fn a_read_before_the_retry_run() -> Result<(Cluster, u64), String> {
        let mut c = at_its_cap(Op::SetTimer {
            name: "t".into(),
            deadline_ms: 10_000,
            retries: 3,
            setting: 11,
            fail: 1,
            then: vec![],
        })?;
        assert!(wall(&c) < 10_000, "the timer is due later");
        until(&mut c, "a firing failed")?;
        assert!(retry_waits(&c));
        let id = read(&mut c, 100, true)?;
        assert!(id > 100, "a read was refused first");
        Ok((c, id))
    }
    /// A read, a cleanup and then a read again take the turns of an actor at its cap, with a timer due at the last.
    fn a_read_before_the_due_timer() -> Result<(Cluster, u64), String> {
        let mut c = at_its_cap(set_timer("t", 10_000, 3, 11))?;
        let first = read(&mut c, 100, true)?;
        assert!(replied(&c, first));
        assert!(wall(&c) < 10_000, "the timer is due later");
        let entry = format!("wake/1970-01-01/00/00/{A}/9-9");
        c.engine_step(
            1,
            EngineInput::Wake {
                actor: A.into(),
                entry,
            },
        )?;
        until(&mut c, "a cleanup ended in a read-only ticket")?;
        assert!(
            wall(&c) < 10_000,
            "the timer is due in the wait after the cleanup"
        );
        let id = read(&mut c, 200, true)?;
        assert!(wall(&c) > 10_000, "the timer is due");
        Ok((c, id))
    }

    #[test]
    fn a_message_takes_its_turn_at_the_cap_before_a_retry_run() {
        let (mut c, id) = a_read_before_the_retry_run().unwrap();
        assert!(replied(&c, id));
        assert!(retry_waits(&c), "the retry run is still to come");
        until(&mut c, "a retry run ran").unwrap();
    }

    #[test]
    fn a_message_takes_its_turn_at_the_cap_before_a_due_timer() {
        let (mut c, id) = a_read_before_the_due_timer().unwrap();
        assert!(replied(&c, id));
        assert!(!c.coverage.contains("a timer fired"));
        until(&mut c, "a timer fired").unwrap();
    }

    /// The core never starts this second message, so this says it did, as the harness does when one starts.
    #[test]
    fn two_messages_at_the_cap_ahead_of_a_retry_run_are_rejected() {
        let (mut c, _) = a_read_before_the_retry_run().unwrap();
        assert!(
            c.coverage
                .contains("a message took its turn at the size cap before a retry run")
        );
        let said = c.audit_turns_message(1, A).unwrap_err();
        assert_eq!(
            said,
            format!("a message started on {A} ahead of a retry run")
        );
    }

    #[test]
    fn two_messages_at_the_cap_ahead_of_a_due_timer_are_rejected() {
        let (mut c, _) = a_read_before_the_due_timer().unwrap();
        assert!(
            c.coverage
                .contains("a message took its turn at the size cap before a due timer")
        );
        let said = c.audit_turns_message(1, A).unwrap_err();
        assert_eq!(
            said,
            format!("two messages ran in a row on {A} while a timer was due")
        );
    }

    /// A message comes as the wait after another message's turn ends, with a retry run still to come. The node's
    /// timers aren't looked at first, so the message is there when the core chooses.
    #[test]
    fn a_retry_run_goes_before_a_second_message_at_the_cap() {
        let (mut c, _) = a_read_before_the_retry_run().unwrap();
        for _ in 0..14 {
            pass(&mut c, true).unwrap();
        }
        assert!(retry_waits(&c));
        let id = read(&mut c, 300, false).unwrap();
        assert!(c.coverage.contains("a retry run ran"));
        assert!(replied(&c, id));
    }
}
