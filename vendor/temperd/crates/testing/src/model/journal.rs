//! A journal of typed facts from a real run with no model in it, for `models/actor_requests_observations.qnt` to judge, on the
//! pattern of `crates/dst/src/execution_observations.rs`.
//!
//! A step's kind says what this code asked for. Everything else in a fact is read back from the cluster afterwards: the bucket's
//! image, the local database, what handlers said, and what the client heard. So a step that did less or more than it says shows
//! up as a value the model does not expect.
use super::{Real, Rig};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;

type Result<T = ()> = std::result::Result<T, String>;

/// How far apart a transfer's timers come due, in turns of the two transfers.
const FIRE_TURNS: u64 = 64;
/// Limits the model is checked under. A journal outside them would say nothing about the model's reach.
const CRASH_LIMIT: u64 = 2;
const MOVE_LIMIT: u64 = 1;
const RESEND_LIMIT: u64 = 1;
const HELD_LIMIT: usize = 2;

/// One thing that happened. See the module's description for where its values come from. In every fact, `t` is a transfer,
/// `origin` is the run of the first account behind it, `work` is the model's name for what a handler did, `word` is what a
/// `Response` said, and `client` is what its client has heard.
#[allow(missing_docs)]
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Fact {
    /// A client's message left.
    Send { t: u64, client: String },
    /// It was refused before a handler ran.
    Refuse { t: u64, client: String },
    /// The client's connection broke.
    ClientBreak { t: u64, client: String },
    /// `Transfer`'s handler committed.
    HandleTransfer {
        t: u64,
        balance: i64,
        pending: Vec<u64>,
        timers: Vec<u64>,
    },
    /// Account 1's oldest work reached the bucket and passed its check.
    Save1 {
        t: u64,
        work: String,
        balance: i64,
        pending: Vec<u64>,
        timers: Vec<u64>,
        client: String,
    },
    /// Account 1's node died and came back.
    Crash1 {
        balance: i64,
        pending: Vec<u64>,
        timers: Vec<u64>,
    },
    /// A planned handoff.
    Move1 {
        balance: i64,
        pending: Vec<u64>,
        timers: Vec<u64>,
    },
    /// Account 1 was taken from a live owner, who found out.
    Fence1 {
        balance: i64,
        pending: Vec<u64>,
        timers: Vec<u64>,
    },
    /// A firing committed.
    Fire {
        t: u64,
        balance: i64,
        pending: Vec<u64>,
        timers: Vec<u64>,
    },
    /// A firing failed, and that reached the bucket.
    FireFails { t: u64, row: bool, retries: u64 },
    /// `Credit`'s handler committed.
    Arrive {
        t: u64,
        origin: u64,
        work: String,
        balance: i64,
        applied: Vec<u64>,
    },
    /// Account 2's oldest work reached the bucket and passed its check.
    Save2 {
        t: u64,
        origin: u64,
        work: String,
        balance: i64,
        applied: Vec<u64>,
    },
    /// Account 2's node died and came back.
    Crash2 { balance: i64, applied: Vec<u64> },
    /// `Credit`'s handler failed.
    CreditFails { t: u64, origin: u64 },
    /// A credit arrived at a full mailbox.
    CreditRefused { t: u64, origin: u64 },
    /// A connection broke, and the credit on it never arrived.
    BreakLost { t: u64, origin: u64 },
    /// A connection broke, and the credit on it may still arrive.
    BreakStillRuns { t: u64, origin: u64 },
    /// A connection broke with a reply on it.
    BreakReply { t: u64, origin: u64 },
    /// A `Response`'s handler ran.
    Response {
        t: u64,
        origin: u64,
        word: String,
        cleared: bool,
        balance: i64,
        pending: Vec<u64>,
    },
    /// A `Response` ended with no effect.
    ResponseLost { t: u64, origin: u64, word: String },
    /// A request whose connection broke ran and saved, and its reply reached nobody.
    NoAnswer { t: u64, origin: u64 },
}

/// A fact, and how far the simulator had got.
#[derive(Serialize, Debug)]
struct Record {
    step: usize,
    #[serde(flatten)]
    fact: Fact,
}

/// What a journal holds.
#[derive(Serialize, Debug)]
pub struct Journal {
    format: &'static str,
    steps: usize,
    observations: Vec<Record>,
}

/// One step a run can ask for, as (transfer, run) or (label, run, kind).
#[derive(Clone, Debug)]
pub enum Op {
    /// See [`Fact::Send`].
    Send(u64),
    /// See [`Fact::Refuse`].
    Refuse(u64),
    /// See [`Fact::ClientBreak`].
    ClientBreak(u64),
    /// See [`Fact::HandleTransfer`].
    Handle(u64),
    /// See [`Fact::Save1`].
    Save1,
    /// See [`Fact::Crash1`].
    Crash1,
    /// See [`Fact::Move1`].
    Move1,
    /// See [`Fact::Fence1`].
    Fence1,
    /// See [`Fact::Fire`].
    Fire(u64),
    /// See [`Fact::FireFails`].
    FireFails(u64),
    /// See [`Fact::Arrive`].
    Arrive(u64, u64),
    /// See [`Fact::Save2`].
    Save2,
    /// See [`Fact::Crash2`].
    Crash2,
    /// See [`Fact::CreditFails`].
    CreditFails(u64, u64),
    /// See [`Fact::CreditRefused`].
    CreditRefused(u64, u64),
    /// See [`Fact::BreakLost`].
    BreakLost(u64, u64),
    /// See [`Fact::BreakStillRuns`].
    BreakStillRuns(u64, u64),
    /// See [`Fact::BreakReply`].
    BreakReply(u64, u64),
    /// See [`Fact::Response`].
    Response(u64, u64, &'static str),
    /// See [`Fact::ResponseLost`].
    ResponseLost(u64, u64, &'static str),
}

fn list(set: &BTreeSet<u64>) -> Vec<u64> {
    set.iter().copied().collect()
}

/// A run being written down.
#[derive(Debug)]
pub struct Tour {
    rig: Rig,
    records: Vec<Record>,
    /// What a request whose connection broke cannot answer.
    gone: BTreeSet<(u64, u64)>,
    /// Timers whose failed firing waits for its retry.
    failing: BTreeSet<u64>,
    /// Timers a crash left overdue.
    overdue: BTreeSet<u64>,
    crashes: u64,
    moves: u64,
}

impl Tour {
    /// A cluster whose timers each come due on their own turn.
    ///
    /// # Errors
    /// The cluster did not start.
    pub fn start(seed: u64) -> Result<Self> {
        let rig = Rig::start(seed, BTreeMap::new())?;
        let start = rig.now_ms();
        let turns = |offset: u64| -> Vec<u64> {
            (0..FIRE_TURNS)
                .map(|turn| start + (turn * 2 + offset) * super::SLOT_MS)
                .collect()
        };
        rig.script
            .set_fires(BTreeMap::from([(1, turns(1)), (2, turns(2))]));
        Ok(Self {
            rig,
            records: vec![],
            gone: BTreeSet::new(),
            failing: BTreeSet::new(),
            overdue: BTreeSet::new(),
            crashes: 0,
            moves: 0,
        })
    }
    /// The script its handlers read, for planting a bug.
    #[must_use]
    pub const fn rig(&self) -> &Rig {
        &self.rig
    }
    fn say(&mut self, fact: Fact) {
        self.records.push(Record {
            step: self.rig.steps(),
            fact,
        });
    }
    fn word(real: &Real, t: u64) -> String {
        real.client.get(&t).cloned().unwrap_or_default()
    }
    /// Run one step, and write down what is true now.
    ///
    /// # Errors
    /// The cluster refused it, or it did not do what it should.
    pub fn run(&mut self, op: &Op) -> Result {
        match *op {
            Op::Send(t) => {
                self.rig.send(t)?;
                let client = Self::word(&self.rig.real()?, t);
                self.say(Fact::Send { t, client });
            }
            Op::Refuse(t) => {
                self.rig.refuse(t)?;
                let client = Self::word(&self.rig.real()?, t);
                self.say(Fact::Refuse { t, client });
            }
            Op::ClientBreak(t) => {
                self.rig.client_break(t)?;
                let client = Self::word(&self.rig.real()?, t);
                self.say(Fact::ClientBreak { t, client });
            }
            Op::Handle(t) => {
                self.rig.handle_transfer(t)?;
                let r = self.rig.real()?;
                self.say(Fact::HandleTransfer {
                    t,
                    balance: r.local1.balance,
                    pending: list(&r.local1.pending),
                    timers: list(&r.local1.timers),
                });
            }
            Op::Save1 => {
                let head = self.rig.save1()?;
                let r = self.rig.real()?;
                self.say(Fact::Save1 {
                    t: head.t,
                    work: head.kind.to_owned(),
                    balance: r.saved1.balance,
                    pending: list(&r.saved1.pending),
                    timers: list(&r.saved1.timers),
                    client: Self::word(&r, head.t),
                });
            }
            Op::Crash1 => {
                let undone = self.resends_held();
                self.rig.crash1()?;
                self.crashes += 1;
                let r = self.rig.real()?;
                self.overdue = undone.intersection(&r.saved1.timers).copied().collect();
                self.say(Fact::Crash1 {
                    balance: r.local1.balance,
                    pending: list(&r.local1.pending),
                    timers: list(&r.local1.timers),
                });
            }
            Op::Move1 => {
                self.rig.move1()?;
                self.moves += 1;
                let r = self.rig.real()?;
                self.say(Fact::Move1 {
                    balance: r.local1.balance,
                    pending: list(&r.local1.pending),
                    timers: list(&r.local1.timers),
                });
            }
            Op::Fence1 => {
                self.rig.fence1()?;
                self.moves += 1;
                let r = self.rig.real()?;
                self.say(Fact::Fence1 {
                    balance: r.local1.balance,
                    pending: list(&r.local1.pending),
                    timers: list(&r.local1.timers),
                });
            }
            Op::Fire(t) => {
                self.rig.script.set_floor(self.rig.now_ms());
                self.rig.fire(t)?;
                self.failing.remove(&t);
                self.overdue.remove(&t);
                let r = self.rig.real()?;
                self.say(Fact::Fire {
                    t,
                    balance: r.local1.balance,
                    pending: list(&r.local1.pending),
                    timers: list(&r.local1.timers),
                });
            }
            Op::FireFails(t) => {
                self.rig.fire_fails(t)?;
                let r = self.rig.real()?;
                let row = r.saved1.timers.contains(&t);
                if row {
                    self.failing.insert(t);
                } else {
                    self.failing.remove(&t);
                }
                let retries = r.retries.get(&t).copied().map_or(0, u64::from);
                self.say(Fact::FireFails { t, row, retries });
            }
            Op::Arrive(t, origin) => {
                self.rig.arrive(t, origin)?;
                let work = self.rig.held2.last().map_or("", |w| w.kind).to_owned();
                let r = self.rig.real()?;
                self.say(Fact::Arrive {
                    t,
                    origin,
                    work,
                    balance: r.local2.balance,
                    applied: list(&r.local2.applied),
                });
            }
            Op::Save2 => self.save2()?,
            Op::Crash2 => {
                self.rig.crash2()?;
                self.crashes += 1;
                let r = self.rig.real()?;
                self.say(Fact::Crash2 {
                    balance: r.local2.balance,
                    applied: list(&r.local2.applied),
                });
            }
            Op::CreditFails(t, origin) => {
                self.rig.credit_fails(t, origin)?;
                self.say(Fact::CreditFails { t, origin });
            }
            Op::CreditRefused(t, origin) => {
                self.rig.credit_refused(t, origin)?;
                self.say(Fact::CreditRefused { t, origin });
            }
            Op::BreakLost(t, origin) => {
                self.rig.break_lost(t, origin)?;
                self.say(Fact::BreakLost { t, origin });
            }
            Op::BreakStillRuns(t, origin) => {
                self.rig.break_still_runs(t, origin)?;
                self.gone.insert((t, origin));
                self.say(Fact::BreakStillRuns { t, origin });
            }
            Op::BreakReply(t, origin) => {
                self.rig.break_reply(origin)?;
                self.say(Fact::BreakReply { t, origin });
            }
            Op::Response(t, origin, word) => {
                let said = self.rig.response(t, origin, word)?;
                let r = self.rig.real()?;
                self.say(Fact::Response {
                    t,
                    origin,
                    word: word.to_owned(),
                    cleared: said.iter().any(|ran| ran.kind == "clear" && ran.t == t),
                    balance: r.local1.balance,
                    pending: list(&r.local1.pending),
                });
            }
            Op::ResponseLost(t, origin, word) => {
                self.rig.response_lost(t, origin, word)?;
                self.say(Fact::ResponseLost {
                    t,
                    origin,
                    word: word.to_owned(),
                });
            }
        }
        Ok(())
    }
    /// A reply's check covers every repeat behind it, so those are saved too.
    fn save2(&mut self) -> Result {
        loop {
            let head = self.rig.save2()?;
            let r = self.rig.real()?;
            self.say(Fact::Save2 {
                t: head.t,
                origin: head.origin,
                work: head.kind.to_owned(),
                balance: r.saved2.balance,
                applied: list(&r.saved2.applied),
            });
            if self.gone.remove(&(head.t, head.origin)) && !self.rig.dead.contains(&head.origin) {
                self.say(Fact::NoAnswer {
                    t: head.t,
                    origin: head.origin,
                });
            }
            if !self.rig.held2.first().is_some_and(|w| w.kind == "repeat") {
                return Ok(());
            }
        }
    }
    fn resends_held(&self) -> BTreeSet<u64> {
        self.rig
            .held1
            .iter()
            .filter(|w| w.kind == "resend")
            .map(|w| w.t)
            .collect()
    }
    fn on_link(&self, r: &Real, origin: u64) -> usize {
        r.wire.iter().filter(|(_, o)| *o == origin).count()
            + self.rig.held2.iter().filter(|w| w.origin == origin).count()
            + r.answers
                .iter()
                .filter(|(_, o, kind)| *o == origin && kind != "unknown")
                .count()
    }
    /// Every step the real cluster can take now, and the model's bounds allow. The reason for each rule is in
    /// `models/actor_requests_mbt.qnt`.
    ///
    /// # Errors
    /// The cluster could not be read.
    pub fn options(&self) -> Result<Vec<Op>> {
        let r = self.rig.real()?;
        if let Some(t) = self.overdue.first() {
            return Ok(vec![Op::Fire(*t)]);
        }
        let mut ops = vec![];
        let (held1, held2) = (self.rig.held1.len(), self.rig.held2.len());
        let attempts = r.attempts.is_empty();
        let resends = self.resends_held();
        for t in [1, 2] {
            let word = Self::word(&r, t);
            if word == "idle" || word == "neverRan" {
                ops.push(Op::Send(t));
            }
            if word == "sending" && r.attempts.contains(&t) {
                ops.push(Op::Refuse(t));
            }
            if word == "sending" || word == "waiting" {
                ops.push(Op::ClientBreak(t));
            }
            if r.attempts.contains(&t) && held1 < HELD_LIMIT {
                ops.push(Op::Handle(t));
            }
            let clock_free = self.failing.iter().all(|f| *f == t);
            let saved_row = r.saved1.timers.contains(&t);
            let local_row = r.local1.timers.contains(&t);
            if clock_free
                && local_row
                && r.local1.pending.contains(&t)
                && r.resends.get(&t).copied().unwrap_or(0) < RESEND_LIMIT
                && held1 < HELD_LIMIT
                && !resends.contains(&t)
                && self
                    .rig
                    .soonest_timer()?
                    .is_some_and(|(soonest, _)| soonest == t)
            {
                ops.push(Op::Fire(t));
            }
            if clock_free
                && saved_row
                && local_row
                && r.saved1.pending.contains(&t)
                && held1 == 0
                && self
                    .rig
                    .soonest_timer()?
                    .is_some_and(|(soonest, _)| soonest == t)
            {
                ops.push(Op::FireFails(t));
            }
        }
        if let Some(head) = self.rig.held1.first() {
            let x = (head.t, self.rig.run);
            if head.kind == "clear" || !(r.wire.contains(&x) || self.gone.contains(&x)) {
                ops.push(Op::Save1);
            }
        }
        if self.crashes < CRASH_LIMIT && attempts && resends.len() <= 1 {
            ops.push(Op::Crash1);
        }
        if self.moves < MOVE_LIMIT && attempts && held1 == 0 {
            ops.push(Op::Move1);
        }
        if self.moves < MOVE_LIMIT && attempts && resends.is_empty() {
            ops.push(Op::Fence1);
        }
        if held2 > 0 {
            ops.push(Op::Save2);
        }
        let gone_held = self
            .rig
            .held2
            .iter()
            .any(|w| self.gone.contains(&(w.t, w.origin)));
        if self.crashes < CRASH_LIMIT
            && held2 > 0
            && r.wire.is_empty()
            && r.answers.iter().all(|(_, _, kind)| kind == "unknown")
            && !gone_held
        {
            ops.push(Op::Crash2);
        }
        for (t, origin) in self.rig.next_credits()? {
            let gone = self.gone.contains(&(t, origin));
            let dead = self.rig.dead.contains(&origin);
            if held2 < HELD_LIMIT {
                ops.push(Op::Arrive(t, origin));
            }
            if held2 == 0 && !gone {
                ops.push(Op::CreditFails(t, origin));
                ops.push(Op::CreditRefused(t, origin));
            }
            if !gone && (dead || self.on_link(&r, origin) == 1) {
                ops.push(Op::BreakLost(t, origin));
            }
        }
        for (t, origin) in &r.wire {
            if !self.gone.contains(&(*t, *origin))
                && !self.rig.dead.contains(origin)
                && !r.answers.contains(&(*t, *origin, "unknown".to_owned()))
                && self.on_link(&r, *origin) == 1
            {
                ops.push(Op::BreakStillRuns(*t, *origin));
            }
        }
        for (t, origin, kind) in &r.answers {
            let word = static_word(kind)?;
            if word == "reply" && self.on_link(&r, *origin) == 1 {
                ops.push(Op::BreakReply(*t, *origin));
            }
            ops.push(Op::ResponseLost(*t, *origin, word));
            if held1 < HELD_LIMIT {
                ops.push(Op::Response(*t, *origin, word));
            }
        }
        Ok(ops)
    }
    /// What it wrote down.
    #[must_use]
    pub fn finish(self) -> Journal {
        Journal {
            format: "temperd-requests-observations-v1",
            steps: self.rig.steps(),
            observations: self.records,
        }
    }
}

fn static_word(kind: &str) -> Result<&'static str> {
    match kind {
        "reply" => Ok("reply"),
        "handler" => Ok("handler"),
        "neverRan" => Ok("neverRan"),
        "unknown" => Ok("unknown"),
        other => Err(format!("no answer says {other}")),
    }
}

/// A seeded walk through what the cluster can do. No model chooses.
///
/// # Errors
/// A step failed.
pub fn tour(seed: u64, steps: usize, plant: Option<&str>) -> Result<Journal> {
    let mut tour = Tour::start(seed)?;
    let mut rng = temperd_dst::Schedule::stream(seed, "journal");
    match plant {
        Some("error-clears") => tour.rig.script.error_clears.store(true, Ordering::Relaxed),
        Some("no-dedup") => tour.rig.script.no_dedup.store(true, Ordering::Relaxed),
        Some(other) => return Err(format!("no planted bug is called {other}")),
        None => {}
    }
    for _ in 0..steps {
        let ops = tour.options()?;
        if ops.is_empty() {
            break;
        }
        let op = ops[rng.choose(ops.len())].clone();
        tour.run(&op)
            .map_err(|e| format!("seed {seed}, {op:?}: {e}"))?;
    }
    Ok(tour.finish())
}

/// The written runs, one for each failure the plan's model is about.
#[must_use]
pub fn curated() -> Vec<(&'static str, Vec<Op>)> {
    use Op::{
        Arrive as A, BreakLost as Bl, BreakReply as Br, BreakStillRuns as Bs, ClientBreak as Cb,
        Crash1 as C1, Crash2 as C2, CreditFails as Cf, CreditRefused as Cr, Fence1 as F1,
        Fire as Fi, FireFails as Ff, Handle as H, Move1 as M, Refuse as Rf, Response as R,
        ResponseLost as Rl, Save1 as S1, Save2 as S2, Send as Se,
    };
    let begin = |t| vec![Se(t), H(t), S1];
    let path = |parts: &[&[Op]]| -> Vec<Op> { parts.iter().flat_map(|p| p.to_vec()).collect() };
    let b1 = begin(1);
    let b2 = begin(2);
    vec![
        ("happy", path(&[&b1, &[A(1, 1), S2, R(1, 1, "reply"), S1]])),
        (
            "two_labels",
            path(&[
                &b1,
                &b2,
                &[
                    A(1, 1),
                    S2,
                    R(1, 1, "reply"),
                    S1,
                    A(2, 1),
                    S2,
                    R(2, 1, "reply"),
                    S1,
                ],
            ]),
        ),
        (
            "unsaved_read_then_crash",
            vec![Se(1), H(1), Se(2), H(2), S1, C1],
        ),
        (
            "repeat_behind_unsaved",
            path(&[
                &b1,
                &[A(1, 1), Fi(1), S1, A(1, 1), S2, R(1, 1, "reply"), S1],
            ]),
        ),
        (
            "lost_request",
            path(&[
                &b1,
                &[
                    Bl(1, 1),
                    R(1, 1, "unknown"),
                    Fi(1),
                    S1,
                    A(1, 1),
                    S2,
                    R(1, 1, "reply"),
                    S1,
                ],
            ]),
        ),
        (
            "lost_reply",
            path(&[
                &b1,
                &[
                    A(1, 1),
                    S2,
                    Br(1, 1),
                    R(1, 1, "unknown"),
                    Fi(1),
                    S1,
                    A(1, 1),
                    S2,
                    R(1, 1, "reply"),
                    S1,
                ],
            ]),
        ),
        (
            "broken_still_runs",
            path(&[&b1, &[Bs(1, 1), R(1, 1, "unknown"), A(1, 1), S2]]),
        ),
        (
            "credit_fails",
            path(&[
                &b1,
                &[
                    Cf(1, 1),
                    R(1, 1, "handler"),
                    Fi(1),
                    S1,
                    A(1, 1),
                    S2,
                    R(1, 1, "reply"),
                    S1,
                ],
            ]),
        ),
        (
            "credit_refused",
            path(&[
                &b1,
                &[
                    Cr(1, 1),
                    R(1, 1, "neverRan"),
                    Fi(1),
                    S1,
                    A(1, 1),
                    S2,
                    R(1, 1, "reply"),
                    S1,
                ],
            ]),
        ),
        (
            "receiver_crash",
            path(&[
                &b1,
                &[
                    A(1, 1),
                    C2,
                    R(1, 1, "unknown"),
                    Fi(1),
                    S1,
                    A(1, 1),
                    S2,
                    R(1, 1, "reply"),
                    S1,
                ],
            ]),
        ),
        (
            "requester_crash",
            path(&[
                &b1,
                &[
                    A(1, 1),
                    S2,
                    C1,
                    Fi(1),
                    S1,
                    A(1, 2),
                    S2,
                    R(1, 2, "reply"),
                    S1,
                ],
            ]),
        ),
        ("answer_to_a_dead_run", path(&[&b1, &[C1, A(1, 1), S2]])),
        (
            "response_follows_a_move",
            path(&[&b1, &[A(1, 1), S2, M, R(1, 1, "reply"), S1]]),
        ),
        ("fence_drops_unsaved", vec![Se(1), H(1), F1, Se(2)]),
        (
            "response_after_a_fence",
            path(&[&b1, &[A(1, 1), S2, F1, R(1, 1, "reply"), S1]]),
        ),
        ("unknown_but_saved", vec![Se(1), H(1), Cb(1), S1]),
        (
            "client_retries_never_ran",
            vec![Se(1), Rf(1), Se(1), H(1), S1],
        ),
        (
            "clear_lost",
            path(&[
                &b1,
                &[
                    A(1, 1),
                    S2,
                    R(1, 1, "reply"),
                    C1,
                    Fi(1),
                    S1,
                    A(1, 2),
                    S2,
                    R(1, 2, "reply"),
                    S1,
                ],
            ]),
        ),
        (
            "crash_undoes_a_firing",
            path(&[&b1, &[Fi(1), C1, Fi(1), S1]]),
        ),
        ("stranded", path(&[&b1, &[Bl(1, 1), Ff(1), Ff(1)]])),
        (
            "lost_response",
            path(&[
                &b1,
                &[
                    A(1, 1),
                    S2,
                    Rl(1, 1, "reply"),
                    Fi(1),
                    S1,
                    A(1, 1),
                    S2,
                    R(1, 1, "reply"),
                    S1,
                ],
            ]),
        ),
        (
            "late_response",
            path(&[
                &b1,
                &[
                    A(1, 1),
                    S2,
                    Fi(1),
                    S1,
                    R(1, 1, "reply"),
                    A(1, 1),
                    S2,
                    R(1, 1, "reply"),
                    S1,
                ],
            ]),
        ),
    ]
}

/// Run one written run.
///
/// # Errors
/// A step failed, or no run has that name.
pub fn curated_run(name: &str, seed: u64) -> Result<Journal> {
    let (_, ops) = curated()
        .into_iter()
        .find(|(n, _)| *n == name)
        .ok_or_else(|| format!("no written run is called {name}"))?;
    let mut tour = Tour::start(seed)?;
    for op in &ops {
        tour.run(op).map_err(|e| format!("{name}, {op:?}: {e}"))?;
    }
    Ok(tour.finish())
}
