//! Record facts from a real run of the engine for `models/timer_firing_observations.qnt` and
//! `models/timer_entries_observations.qnt`. Model expectations never enter this path: a fact comes
//! from what the engine put out, what the executor reported, what the bucket did, or what the
//! audit rebuilt from the bucket.
//!
//! The tours at the bottom only choose what happens next. They read nothing of the models.
use super::exec::{ExecTuning, Op};
use temperd_execution::actor::Actor;
use super::{BTreeMap, BTreeSet, Cluster, IoId, Operation, Response, Schedule, Step, Tuning, owns};
use serde::Serialize;
use temperd_ownership::{Owner, OwnerLookup, owner_key};
use temperd_storage::db::TimerRow;

type Result<T = ()> = std::result::Result<T, String>;

/// How many milliseconds each journal counts as one of its model's clock ticks.
pub const FIRING_TICK_MS: u64 = 2_000;
pub const ENTRY_TICK_MS: u64 = 30_000;
/// Reads these names as the models do.
fn name_number(name: &str) -> u64 {
    name.strip_prefix('n')
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Fact {
    // Both models.
    Tick { clock: u64 },
    Crash { n: u64 },
    // Model 1.
    Send { m: u64 },
    StartMessage { m: u64 },
    StartTimer { k: u64, attempt: u32, deadline: u64 },
    HandlerSet { k: u64, d: u64, n: u32 },
    HandlerCancel { k: u64 },
    Succeed,
    Fail,
    Retry { k: u64 },
    Store { rows: Vec<(u64, u64, u32, u32)> },
    Learn { hint: u64 },
    // Model 2.
    Claim { n: u64, epoch: u64 },
    Restore { n: u64, timers: Vec<(u64, u64)> },
    SnapshotLand { n: u64 },
    UploadLand { n: u64 },
    LateLand { epoch: u64 },
    LateLost { epoch: u64 },
    Set { n: u64, k: u64, d: u64, id: u64 },
    Cancel { n: u64, k: u64, id: u64 },
    Fire { n: u64, k: u64, id: u64 },
    Reconcile { n: u64, id: u64 },
    Commit { n: u64 },
    Rollback { n: u64 },
    WakeStale { n: u64, id: u64 },
    Capture { n: u64 },
    CheckStart { n: u64, count: usize },
    CheckRead { n: u64, passed: bool },
    CheckResponse { n: u64, passed: bool },
    PutLand { id: u64 },
    PutLost { id: u64 },
    DelLand { id: u64 },
    DelLost { id: u64 },
}

/// Which model a journal is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JournalKind {
    Firing,
    Entries,
}

#[derive(Debug)]
pub struct TimerJournal {
    pub kind: JournalKind,
    pub facts: Vec<Fact>,
    /// Each entry's number, in the order runs took them, as a model counts them.
    ids: BTreeMap<String, u64>,
    /// What each message's handler does, by its ID.
    programs: BTreeMap<u64, Vec<Op>>,
    /// Runs that opened a change, so that a rollback of any other opens nothing.
    open: BTreeSet<(u64, u64)>,
    /// Files whose landing has been reported.
    landed: BTreeSet<String>,
    /// Which node sent each file, as the sender may have gone by the time it lands.
    last_hint: BTreeMap<u64, u64>,
}

impl TimerJournal {
    #[must_use]
    pub fn new(kind: JournalKind) -> Self {
        Self {
            kind,
            facts: vec![],
            ids: BTreeMap::new(),
            programs: BTreeMap::new(),
            open: BTreeSet::new(),
            landed: BTreeSet::new(),
            last_hint: BTreeMap::new(),
        }
    }
    fn firing(&self) -> bool {
        self.kind == JournalKind::Firing
    }
    fn id_of(&mut self, key: &str) -> u64 {
        if let Some(id) = self.ids.get(key) {
            return *id;
        }
        let id = self.ids.len() as u64 + 1;
        self.ids.insert(key.to_owned(), id);
        id
    }
}

impl<A: Actor> Cluster<A> {
    /// Begin recording. Call on a fresh cluster.
    pub fn record_timer_journal(&mut self, kind: JournalKind) {
        self.timer_journal = Some(TimerJournal::new(kind));
    }
    #[must_use]
    pub const fn timer_journal(&self) -> Option<&TimerJournal> {
        self.timer_journal.as_ref()
    }
    fn journal_add(&mut self, fact: Fact) {
        if let Some(j) = &mut self.timer_journal {
            j.facts.push(fact);
        }
    }
    fn journal_firing(&self) -> bool {
        self.timer_journal
            .as_ref()
            .is_some_and(TimerJournal::firing)
    }
    fn journal_entries(&self) -> bool {
        self.timer_journal.as_ref().is_some_and(|j| !j.firing())
    }
    fn journal_hint(&mut self, node: u64, actor: &str) {
        let hint = self
            .nodes
            .get(&node)
            .and_then(|h| h.node.engine())
            .and_then(|e| e.timers().earliest_ms(actor))
            .unwrap_or(0)
            / FIRING_TICK_MS;
        self.journal_add(Fact::Learn { hint });
    }

    // ---- Hooks, called from the places these things happen ----

    pub(super) fn journal_receive(&mut self, id: u64, program: &[Op]) {
        if let Some(j) = &mut self.timer_journal {
            j.programs.insert(id, program.to_vec());
            if j.firing() {
                j.facts.push(Fact::Send { m: id });
            }
        }
    }
    pub(super) fn journal_start_message(&mut self, id: u64) {
        if self.journal_firing() {
            self.journal_add(Fact::StartMessage { m: id });
        }
    }
    pub(super) fn journal_start_timer(&mut self, node: u64, actor: &str, row: &TimerRow) {
        if self.journal_firing() {
            self.journal_hint(node, actor);
            self.journal_add(Fact::StartTimer {
                k: name_number(&row.name),
                attempt: row.attempt,
                deadline: row.deadline_ms / FIRING_TICK_MS,
            });
        }
    }
    /// What a handler changed, from the program it ran.
    fn journal_program(&mut self, id: u64) {
        let Some(program) = self
            .timer_journal
            .as_ref()
            .and_then(|j| j.programs.get(&id).cloned())
        else {
            return;
        };
        for op in program {
            match op {
                Op::SetTimer {
                    name,
                    deadline_ms,
                    retries,
                    ..
                } => self.journal_add(Fact::HandlerSet {
                    k: name_number(&name),
                    d: deadline_ms / FIRING_TICK_MS,
                    n: retries,
                }),
                Op::CancelTimer { name } => self.journal_add(Fact::HandlerCancel {
                    k: name_number(&name),
                }),
                _ => {}
            }
        }
    }
    /// A run's commit is about to reach the engine.
    pub(super) fn journal_committed(
        &mut self,
        node: u64,
        message: Option<u64>,
        retry: Option<&str>,
        nothing: bool,
        cleanup: Option<&str>,
    ) {
        if nothing {
            return;
        }
        if self.journal_firing() {
            if let Some(name) = retry {
                self.journal_add(Fact::Retry {
                    k: name_number(name),
                });
            } else {
                if let Some(id) = message {
                    self.journal_program(id);
                }
                self.journal_add(Fact::Succeed);
            }
        } else if self.journal_entries() {
            // A commit that lands after a fence belongs to no activation the model knows.
            if self
                .nodes
                .get(&node)
                .and_then(|h| h.node.activation(ACTOR))
                .is_none()
            {
                return;
            }
            if let Some(entry) = cleanup {
                let id = self.journal_id(entry);
                self.journal_add(Fact::WakeStale { n: node, id });
            } else {
                self.journal_add(Fact::Commit { n: node });
            }
        }
    }
    fn journal_id(&mut self, key: &str) -> u64 {
        self.timer_journal.as_mut().map_or(0, |j| j.id_of(key))
    }
    pub(super) fn journal_rolled_back(&mut self, node: u64, work: u64, message: Option<u64>) {
        if self.journal_firing() {
            if let Some(id) = message {
                self.journal_program(id);
            }
            self.journal_add(Fact::Fail);
        } else {
            // A fence ended this change in the model, at its failed check.
            let held = self
                .nodes
                .get(&node)
                .and_then(|h| h.node.activation(ACTOR))
                .is_some();
            if let Some(j) = &mut self.timer_journal
                && j.open.remove(&(node, work))
                && held
            {
                j.facts.push(Fact::Rollback { n: node });
            }
        }
    }
    /// A run returned and its plan has run. This is where Model 2's change opens.
    pub(super) fn journal_change_opened(
        &mut self,
        node: u64,
        work: u64,
        program: Option<Vec<Op>>,
        fired: Option<&str>,
        reconcile: bool,
    ) {
        if !self.journal_entries() {
            return;
        }
        let taken = self
            .nodes
            .get(&node)
            .and_then(|h| h.exec.taken_by(work).map(ToOwned::to_owned));
        let id = taken.map_or(0, |key| self.journal_id(&key));
        let mut opened = true;
        if let Some(name) = fired {
            self.journal_add(Fact::Fire {
                n: node,
                k: name_number(name),
                id,
            });
        } else if reconcile {
            self.journal_add(Fact::Reconcile { n: node, id });
        } else {
            match program.as_deref().and_then(<[Op]>::first) {
                Some(Op::SetTimer {
                    name, deadline_ms, ..
                }) => self.journal_add(Fact::Set {
                    n: node,
                    k: name_number(name),
                    d: deadline_ms / ENTRY_TICK_MS,
                    id,
                }),
                Some(Op::CancelTimer { name }) => self.journal_add(Fact::Cancel {
                    n: node,
                    k: name_number(name),
                    id,
                }),
                _ => opened = false,
            }
        }
        if opened && let Some(j) = &mut self.timer_journal {
            j.open.insert((node, work));
        }
    }
    pub(super) fn journal_program_of(&self, id: u64) -> Option<Vec<Op>> {
        self.timer_journal
            .as_ref()
            .and_then(|j| j.programs.get(&id).cloned())
    }
    pub(super) fn journal_restored(&mut self, node: u64, actor: &str) -> Result {
        if !self.journal_entries() {
            return Ok(());
        }
        let h = self.nodes.get(&node).ok_or("node not booted")?;
        let rows = h.local.slot(actor)?.call(true, |txn| txn.timers())?;
        let timers = rows
            .iter()
            .map(|r| (name_number(&r.name), r.deadline_ms / ENTRY_TICK_MS))
            .collect();
        self.journal_add(Fact::Restore { n: node, timers });
        Ok(())
    }
    pub(super) fn journal_capture(&mut self, node: u64) {
        if self.journal_entries() {
            self.journal_add(Fact::Capture { n: node });
        }
    }
    /// A request reached the bucket.
    pub(super) fn journal_applied(&mut self, id: IoId, op: &Operation, response: &Response) {
        if self.timer_journal.is_none() {
            return;
        }
        let n = id.process().node;
        let current = self.is_current(id);
        match (id, op, response) {
            (IoId::Core(_), Operation::Put { key, bytes, .. }, Response::Stored { .. })
                if key.ends_with("/owner.json") && self.journal_entries() =>
            {
                if let Ok(owner) = serde_json::from_slice::<Owner>(bytes)
                    && owner.holder.is_some()
                {
                    self.journal_add(Fact::Claim {
                        n,
                        epoch: owner.epoch,
                    });
                }
            }
            (IoId::Core(_), Operation::Get { key }, _) if key.ends_with("/owner.json") => {
                let lookup = self
                    .nodes
                    .get(&n)
                    .filter(|h| h.node.process() == id.process())
                    .and_then(|h| match id {
                        IoId::Core(r) => h.node.ownership().owner_lookup(r),
                        _ => None,
                    });
                if let Some(OwnerLookup::Check(a, _)) = lookup
                    && self.journal_entries()
                {
                    let passed = owns(a, response);
                    self.journal_add(Fact::CheckRead { n, passed });
                    if let Some(j) = &mut self.timer_journal {
                        j.last_hint.insert(n, u64::from(passed));
                    }
                }
            }
            (IoId::Timers(_), Operation::Put { key, .. }, _)
                if !key.ends_with("scanner.json") && self.journal_entries() =>
            {
                if matches!(response, Response::Stored { .. }) {
                    let entry = self.journal_id(key);
                    self.journal_add(Fact::PutLand { id: entry });
                }
            }
            (IoId::Timers(_), Operation::Delete { key }, _) if self.journal_entries() => {
                let entry = self.journal_id(key);
                self.journal_add(Fact::DelLand { id: entry });
            }
            (IoId::Storage(_), Operation::Put { key, .. }, Response::Stored { .. }) => {
                let Some(file) = super::replay::parse_file_key(key) else {
                    return;
                };
                let new = self
                    .timer_journal
                    .as_mut()
                    .is_some_and(|j| j.landed.insert(key.clone()));
                if !new {
                    return;
                }
                // A sender that lost its activation is as gone as one that died.
                let held = current
                    && self
                        .nodes
                        .get(&n)
                        .and_then(|h| h.node.activation(ACTOR))
                        .is_some_and(|a| a.epoch == file.epoch);
                if self.journal_firing() {
                    let rows = self.journal_stored_rows(&file.actor_prefix);
                    self.journal_add(Fact::Store { rows });
                } else if !held {
                    self.journal_add(Fact::LateLand { epoch: file.epoch });
                } else if file.txid == 1 {
                    self.journal_add(Fact::SnapshotLand { n });
                } else {
                    self.journal_add(Fact::UploadLand { n });
                }
            }
            _ => {}
        }
    }
    fn journal_stored_rows(&self, prefix: &str) -> Vec<(u64, u64, u32, u32)> {
        let segment = prefix.strip_prefix("actors/").unwrap_or(prefix);
        self.audit
            .timers
            .restorable_rows(segment)
            .iter()
            .map(|r| {
                (
                    name_number(&r.name),
                    r.deadline_ms / FIRING_TICK_MS,
                    r.retries_left,
                    r.attempt,
                )
            })
            .collect()
    }
    /// A request sent by a node, for a check that begins.
    pub(super) fn journal_sent(&mut self, node: u64, id: IoId) {
        if !self.journal_entries() {
            return;
        }
        if let IoId::Core(req) = id
            && let Some(h) = self.nodes.get(&node)
            && let Some(OwnerLookup::Check(_, batch)) = h.node.ownership().owner_lookup(req)
        {
            let count = batch.len();
            self.journal_add(Fact::CheckStart { n: node, count });
        }
    }
    /// An answer is about to reach its sender, or a request was lost on the way.
    pub(super) fn journal_delivered(&mut self, id: IoId, op: &Operation, dropped: bool) {
        if !self.journal_entries() {
            return;
        }
        let n = id.process().node;
        if dropped {
            match op {
                Operation::Put { key, .. } if matches!(id, IoId::Timers(_)) => {
                    let entry = self.journal_id(key);
                    self.journal_add(Fact::PutLost { id: entry });
                }
                Operation::Delete { key } => {
                    let entry = self.journal_id(key);
                    self.journal_add(Fact::DelLost { id: entry });
                }
                Operation::Put { key, .. } if matches!(id, IoId::Storage(_)) => {
                    if let Some(file) = super::replay::parse_file_key(key) {
                        self.journal_add(Fact::LateLost { epoch: file.epoch });
                    }
                }
                _ => {}
            }
            return;
        }
        let key = owner_key(super::timers_mbt::ACTOR);
        if matches!(id, IoId::Core(_))
            && matches!(op, Operation::Get { key: k } if *k == key)
            && let Some(j) = &mut self.timer_journal
            && let Some(passed) = j.last_hint.remove(&n)
        {
            j.facts.push(Fact::CheckResponse {
                n,
                passed: passed == 1,
            });
        }
    }
    pub(super) fn journal_crash(&mut self, node: u64) {
        self.journal_add(Fact::Crash { n: node });
    }
    /// A tour moved its clock by one of the model's ticks.
    pub(super) fn journal_tick(&mut self, clock: u64) {
        self.journal_add(Fact::Tick { clock });
    }
}

// ---- Tours: real runs inside each model's bounds ----

const ACTOR: &str = super::timers_mbt::ACTOR;
const NODE: u64 = 1;

/// A seeded walk over one actor on one node, inside Model 1's bounds.
pub fn firing_tour(c: &mut Cluster, seed: u64) -> Result {
    let mut rng = Schedule::seeded(seed);
    c.record_timer_journal(JournalKind::Firing);
    c.step(Step::Configure(Tuning::MODEL))?;
    c.step(Step::UseEngine(ExecTuning {
        mailbox_limit: 2,
        ..ExecTuning::default()
    }))?;
    c.step(Step::Boot(NODE))?;
    c.firing_background()?;
    c.firing_load()?;
    let (mut clock, mut next_message, mut settings) = (0_u64, 1_u64, 0_u64);
    for _ in 0..120 {
        if c.firing_retry_out() {
            c.firing_retry()?;
            continue;
        }
        if c.firing_run().is_some() {
            c.firing_finish_task()?;
            continue;
        }
        match rng.choose(12) {
            0..=4 if next_message <= 3 => {
                let mut program = vec![];
                for _ in 0..rng.choose(3) {
                    let k = 1 + rng.choose(3) as u64;
                    if rng.choose(4) == 0 {
                        program.push(Op::CancelTimer {
                            name: format!("n{k}"),
                        });
                    } else if settings < 5 {
                        settings += 1;
                        let retries = rng.choose(2) as u32;
                        program.push(Op::SetTimer {
                            name: format!("n{k}"),
                            deadline_ms: (1 + rng.choose(3) as u64) * FIRING_TICK_MS,
                            retries,
                            setting: settings,
                            fail: rng.choose(retries as usize + 2) as u32,
                            then: vec![],
                        });
                    }
                }
                if rng.choose(5) == 0 {
                    program.push(Op::Error);
                }
                // The first handler of a message may have no timers to work on, and that is fine.
                let waiting = c
                    .engine(NODE)
                    .and_then(|e| e.execution().view(ACTOR))
                    .map_or(0, |v| v.mailbox.len());
                if waiting < 2 {
                    c.step(Step::Receive {
                        node: NODE,
                        actor: ACTOR.to_owned(),
                        id: next_message,
                        program,
                        limit_ms: None,
                    })?;
                    next_message += 1;
                }
                c.firing_background()?;
            }
            5..=7 if clock < 5 => {
                clock += 1;
                c.step(Step::Advance(FIRING_TICK_MS))?;
                c.journal_tick(clock);
                c.step(Step::Timer(NODE))?;
                c.firing_background()?;
            }
            8..=10 => c.firing_store()?,
            11 => {
                c.firing_step_crash()?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// A seeded walk over one actor and three nodes, inside Model 2's bounds.
pub fn entries_tour(c: &mut Cluster, seed: u64) -> Result {
    let mut rng = Schedule::seeded(seed);
    c.record_timer_journal(JournalKind::Entries);
    let mut tour = super::timers_mbt::EntryTour::new(c)?;
    for _ in 0..80 {
        tour.step(c, &mut rng)?;
    }
    Ok(())
}
