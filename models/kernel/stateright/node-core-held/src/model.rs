//! One actor on the nodes of a cluster, as the node core steps it (decision 125): what the core is told, one input at a
//! time, and what it says to do next. A node's core holds the actor's lease, its instance, its mailbox and the replies it
//! holds; what it asks for is out with a driver until its result comes back, in any order: a load (an install from the
//! bucket, or a rebuild from the node's own database, with its hook), a run's future, its commit on the node's disk, and
//! its ownership check at the bucket. Time moves; a lease lapses; another node takes the actor over; a process crashes and
//! boots again with its disk; a handler fails; a commit fails. `props.rs` reads the bucket's history, the replies and what
//! each run started from.
//!
//! The rules are what the core and what it stands on keep: one run at a time, a failed run rebuilt, an old run's result
//! changing nothing, a closed database taking no commit, a reply held for its check, a check naming its epoch and landing
//! in commit order, serving only within the lease and taking only a lapsed one, a fence refusing only what never ran, and a
//! firing consuming its arming in its own commit, when it is due. Each can be taken out.
//!
//! The held copy (C-11's default: `node-core` retired on 13 November) adds what the second plant round found nothing reads
//! (`../plant-round-2/RESULTS-2.md`, NC-1): that an arming leaves what the bucket holds only with its own firing, read off the
//! bucket's durable database and the history of what its checks made durable, not off a core's memory.

use small::{Rule, Small};
use stateright::{Model, Property};

/// What a run is for.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Msg(u8),
    Fire,
}

/// An actor's database: how many commits it holds, and whether its one timer is still armed.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct Db {
    pub version: u8,
    pub armed: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Unloaded,
    Loading,
    Ready,
    Running(u8),
    Committing(u8),
}

/// How a send ended, as its caller hears it.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reply {
    Ok,
    /// Its handler or its commit failed, and nothing of it was kept.
    Failed,
    /// The node lost sight of it: it may have run.
    Unknown,
    /// It never reached a handler, so its caller may send it again.
    Refused,
}

/// One node's core, and the disk beside it.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Node {
    pub up: bool,
    pub boot: u8,
    /// The epoch this node's process holds the actor under, as its core believes.
    pub holds: Option<u8>,
    /// Until when, on its clock, its lease lasts.
    pub lease_until: u8,
    pub stage: Stage,
    /// The instance in the core, with the database version its memory mirrors. None while a run has it, or none is built.
    pub instance: Option<u8>,
    /// Which opening of the database the core's runs use. A fence closes it, and a load opens the next.
    pub slot: u8,
    /// The node's own database, on its disk: it outlives the process.
    pub local: Db,
    /// Messages taken in and not yet run.
    pub mailbox: Vec<u8>,
    /// What the run out is for, from its start until it commits or fails.
    pub running: Option<Kind>,
    /// Ok replies held for their check: (work, message).
    pub held: Vec<(u8, u8)>,
    pub next_work: u8,
}

/// What is out with a driver, on its way back to a core. A crash takes all but a check already sent.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Out {
    /// An install from the bucket or a rebuild from the node's database, and the hook's build.
    Load { node: u8, boot: u8, slot: u8, db: Db },
    /// A handler's or a firing's future, started from an instance whose memory mirrors this version.
    Run { node: u8, boot: u8, slot: u8, work: u8, kind: Kind, mem: u8 },
    /// Its commit, a disk job.
    Commit { node: u8, boot: u8, slot: u8, work: u8, kind: Kind, mem: u8 },
    /// Its ownership check and its upload, a write to the bucket not yet applied. It may still land after its node crashed.
    Check { node: u8, boot: u8, work: u8, epoch: u8, base: u8, db: Db, kind: Kind },
    /// The bucket's answer, on its way back, for a run under this epoch.
    Checked { node: u8, boot: u8, work: u8, epoch: u8, pass: bool },
}

/// The bucket: the actor's lease record and what it holds of the actor durably.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Bucket {
    pub epoch: u8,
    pub holder: Option<(u8, u8)>,
    pub until: u8,
    pub durable: Db,
    /// Ghost: what each check that passed made durable, in order.
    pub history: Vec<Kind>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub now: u8,
    pub bucket: Bucket,
    pub nodes: Vec<Node>,
    /// What is out, kept sorted: which is first is the schedule's choice, not the vector's.
    pub out: Vec<Out>,
    /// Sends on their way to a node: (message, node), sorted.
    pub net: Vec<(u8, u8)>,
    pub sent: Vec<u8>,
    /// Each message's replies, in order.
    pub replies: Vec<Vec<Reply>>,
    pub crashes: u8,
    pub errors: u8,
    pub commit_fails: u8,
    /// Ghost: a run started from an instance whose memory was not its node's database.
    pub stale_start: bool,
    /// Ghost: a check passed on a base the bucket no longer held, so a durable commit was written over.
    pub lost_update: bool,
    /// Ghost: a firing ran before its time.
    pub early: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Tick,
    Acquire(u8),
    Renew(u8),
    /// The core's own lease timer says its lease is gone, and it fences the actor.
    Lapse(u8),
    Send(u8, u8),
    /// The send at this place of `net` reaches its node.
    Arrive(u8),
    Start(u8, Kind),
    /// The out item at this place comes back: a future's end (ok or failed), a commit's (landed or failed), a load's, or
    /// a check's answer. For a check, the bucket applies it.
    Finish(u8, bool),
    Crash(u8),
    Restart(u8),
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub nodes: u8,
    pub messages: u8,
    pub resends: u8,
    pub crashes: u8,
    pub errors: u8,
    pub commit_fails: u8,
    /// The highest epoch the bucket may reach: the first holder's is 1.
    pub epochs: u8,
    pub lease: u8,
    pub max_time: u8,
    pub due: u8,
    pub timer: bool,
}

#[derive(Clone, Debug)]
pub struct NodeCore {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "one_run_at_a_time",
        entry: "S-LOG-06 (one handler at a time per actor on a node)",
        says: "a core starts a run only when the actor is ready, with its instance in hand and no run out",
        breaks: &["at_most_one_live_run_on_a_node"],
        size: "default",
    },
    Rule {
        name: "a_failed_run_is_rebuilt",
        entry: "S-LOG-06",
        says: "a run whose handler or commit failed loses its instance, and the actor is built again from its database",
        breaks: &["a_run_starts_from_its_database"],
        size: "default",
    },
    Rule {
        name: "an_old_run_s_result_changes_nothing",
        entry: "S-LOG-06",
        says: "a result whose work or opening the core no longer runs gives no instance back",
        breaks: &["a_run_starts_from_its_database"],
        size: "default",
    },
    Rule {
        name: "a_closed_database_takes_no_commit",
        entry: "S-LOG-06",
        says: "a fence closes the database a run opened, so its commit cannot land beneath the next load",
        breaks: &["a_run_starts_from_its_database"],
        size: "default",
    },
    Rule {
        name: "reply_waits_for_the_check",
        entry: "S-LOG-06, S-COMMIT-01",
        says: "an Ok reply is held until its commit's ownership check has passed",
        breaks: &["every_ok_reply_is_durable"],
        size: "default",
    },
    Rule {
        name: "the_check_names_its_epoch",
        entry: "S-LOG-06",
        says: "a commit's check passes only while the bucket's record names its process at its epoch",
        breaks: &["no_durable_commit_is_lost"],
        size: "default",
    },
    Rule {
        name: "checks_land_in_commit_order",
        entry: "S-LOG-06",
        says: "a process's checks of one actor reach the bucket one at a time, in the order of their commits",
        breaks: &["no_durable_commit_is_lost"],
        size: "default",
    },
    Rule {
        name: "serve_only_within_the_lease",
        entry: "S-LOG-06",
        says: "a core takes in and starts nothing once its lease has run out on its clock, and fences the actor",
        breaks: &["at_most_one_node_serves"],
        size: "default",
    },
    Rule {
        name: "take_only_a_lapsed_lease",
        entry: "S-LOG-06",
        says: "a process takes the actor only when no record names a holder or its lease has run out",
        breaks: &["at_most_one_node_serves"],
        size: "default",
    },
    Rule {
        name: "a_fence_refuses_only_what_never_ran",
        entry: "S-LOG-06, S-CLUSTER-03",
        says: "at a fence, what waited in the mailbox is refused, and a run out or a reply held ends unknown",
        breaks: &["each_message_takes_effect_at_most_once"],
        size: "default",
    },
    Rule {
        name: "a_firing_consumes_its_arming_in_its_commit",
        entry: "S-WORK-02",
        says: "a firing's commit takes its arming out of the database in the same transaction as its change",
        breaks: &["each_arming_takes_effect_at_most_once"],
        size: "default",
    },
    Rule {
        name: "fire_only_when_due",
        entry: "S-WORK-02",
        says: "a core starts a firing only once its timer is due on its clock",
        breaks: &["no_timer_fires_before_its_time"],
        size: "default",
    },
];

impl NodeCore {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn serving(&self, s: &State, n: u8) -> bool {
        let x = &s.nodes[n as usize];
        x.up && x.holds.is_some() && (!self.has("serve_only_within_the_lease") || s.now < x.lease_until)
    }

    fn reply(s: &mut State, message: u8, reply: Reply) {
        s.replies[message as usize].push(reply);
    }

    /// The core lets the actor go: what never ran is refused, and what ran or may have ends unknown.
    fn fence(&self, s: &mut State, n: u8) {
        let x = s.nodes[n as usize].clone();
        let ran = if self.has("a_fence_refuses_only_what_never_ran") { Reply::Unknown } else { Reply::Refused };
        for m in &x.mailbox {
            Self::reply(s, *m, Reply::Refused);
        }
        if let Some(Kind::Msg(m)) = x.running {
            Self::reply(s, m, ran);
        }
        for (_, m) in &x.held {
            Self::reply(s, *m, ran);
        }
        let y = &mut s.nodes[n as usize];
        y.holds = None;
        y.stage = Stage::Unloaded;
        y.instance = None;
        y.mailbox.clear();
        y.held.clear();
        y.running = None;
        y.slot += 1;
    }

    /// A run that failed: its caller hears so, and the actor is built again from its database.
    fn failed(&self, s: &mut State, n: u8, mem: u8) {
        let x = s.nodes[n as usize].clone();
        if let Some(Kind::Msg(m)) = x.running {
            Self::reply(s, m, Reply::Failed);
        }
        let y = &mut s.nodes[n as usize];
        y.running = None;
        if self.has("a_failed_run_is_rebuilt") {
            y.stage = Stage::Loading;
            s.out.push(Out::Load { node: n, boot: x.boot, slot: x.slot, db: x.local });
        } else {
            y.stage = Stage::Ready;
            y.instance = Some(mem);
        }
    }

    fn may_send(&self, s: &State, m: u8) -> bool {
        let sent = s.sent[m as usize];
        let replies = &s.replies[m as usize];
        let out = replies.len() < sent as usize;
        !out && (sent == 0 || (replies.last() == Some(&Reply::Refused) && sent <= self.size.resends))
    }

    fn finish(&self, s: &State, i: usize, ok: bool) -> Option<State> {
        let mut t = s.clone();
        let item = t.out.remove(i);
        match item {
            Out::Load { node, boot, slot, db } => {
                if !ok {
                    return None;
                }
                let x = &t.nodes[node as usize];
                let current = x.up && x.boot == boot && x.slot == slot && x.stage == Stage::Loading;
                let y = &mut t.nodes[node as usize];
                if current {
                    y.local = db;
                    y.instance = Some(db.version);
                    y.stage = Stage::Ready;
                } else if !self.has("an_old_run_s_result_changes_nothing") && y.up && y.boot == boot && y.stage == Stage::Ready {
                    y.instance = Some(db.version);
                }
            }
            Out::Run { node, boot, slot, work, kind: _, mem } => {
                if !ok && t.errors >= self.size.errors {
                    return None;
                }
                let x = t.nodes[node as usize].clone();
                let current = x.up && x.boot == boot && x.slot == slot && x.stage == Stage::Running(work);
                if !current {
                    if !ok {
                        return None;
                    }
                    if !self.has("an_old_run_s_result_changes_nothing") && x.up && x.boot == boot && x.stage == Stage::Ready {
                        t.nodes[node as usize].instance = Some(mem + 1);
                    }
                    return Some(t);
                }
                if ok {
                    t.nodes[node as usize].stage = Stage::Committing(work);
                    let kind = x.running?;
                    t.out.push(Out::Commit { node, boot, slot, work, kind, mem: mem + 1 });
                } else {
                    t.errors += 1;
                    // Its handler changed memory before it failed.
                    self.failed(&mut t, node, mem + 1);
                }
            }
            Out::Commit { node, boot, slot, work, kind, mem } => {
                if !ok && t.commit_fails >= self.size.commit_fails {
                    return None;
                }
                let x = t.nodes[node as usize].clone();
                if !x.up || x.boot != boot {
                    return None;
                }
                let open = x.slot == slot || !self.has("a_closed_database_takes_no_commit");
                let current = x.slot == slot && x.stage == Stage::Committing(work);
                if !ok {
                    if !current {
                        return None;
                    }
                    t.commit_fails += 1;
                    self.failed(&mut t, node, mem);
                    return Some(t);
                }
                if !open {
                    return Some(t);
                }
                let base = x.local.version;
                let consumes = kind == Kind::Fire && self.has("a_firing_consumes_its_arming_in_its_commit");
                let db = Db { version: base + 1, armed: x.local.armed && !consumes };
                t.nodes[node as usize].local = db;
                if !current {
                    return Some(t);
                }
                let epoch = x.holds?;
                let y = &mut t.nodes[node as usize];
                y.instance = Some(mem);
                y.stage = Stage::Ready;
                y.running = None;
                if let Kind::Msg(m) = kind {
                    if self.has("reply_waits_for_the_check") {
                        y.held.push((work, m));
                    } else {
                        Self::reply(&mut t, m, Reply::Ok);
                    }
                }
                t.out.push(Out::Check { node, boot, work, epoch, base, db, kind });
            }
            Out::Check { node, boot, work, epoch, base, db, kind } => {
                if !ok {
                    return None;
                }
                if self.has("checks_land_in_commit_order")
                    && t.out.iter().any(|o| matches!(o, Out::Check { node: n, boot: b, work: w, .. } if *n == node && *b == boot && *w < work))
                {
                    return None;
                }
                let pass = !self.has("the_check_names_its_epoch") || (t.bucket.epoch == epoch && t.bucket.holder == Some((node, boot)));
                if pass {
                    t.lost_update |= base != t.bucket.durable.version;
                    t.bucket.durable = db;
                    t.bucket.history.push(kind);
                }
                let x = &t.nodes[node as usize];
                if x.up && x.boot == boot {
                    t.out.push(Out::Checked { node, boot, work, epoch, pass });
                }
            }
            Out::Checked { node, boot, work, epoch, pass } => {
                if !ok {
                    return None;
                }
                let x = t.nodes[node as usize].clone();
                if !x.up || x.boot != boot {
                    return None;
                }
                if pass {
                    let (released, kept): (Vec<_>, Vec<_>) = x.held.iter().partition(|(w, _)| *w == work);
                    t.nodes[node as usize].held = kept;
                    for (_, m) in released {
                        Self::reply(&mut t, m, Reply::Ok);
                    }
                } else if x.holds == Some(epoch) {
                    // The bucket's record names another process: this one has lost the actor. An answer for an epoch it
                    // has already let go of says nothing of the one it holds now.
                    self.fence(&mut t, node);
                }
            }
        }
        Some(t)
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps.into_iter().all(|step| self.next_state(s, step).is_none())
    }
}

impl Model for NodeCore {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        let c = &self.size;
        let db = Db { version: 0, armed: c.timer };
        let node = Node {
            up: true,
            boot: 1,
            holds: None,
            lease_until: 0,
            stage: Stage::Unloaded,
            instance: None,
            slot: 0,
            local: db,
            mailbox: vec![],
            running: None,
            held: vec![],
            next_work: 0,
        };
        vec![State {
            now: 0,
            bucket: Bucket { epoch: 0, holder: None, until: 0, durable: db, history: vec![] },
            nodes: vec![node; c.nodes as usize],
            out: vec![],
            net: vec![],
            sent: vec![0; c.messages as usize],
            replies: vec![vec![]; c.messages as usize],
            crashes: 0,
            errors: 0,
            commit_fails: 0,
            stale_start: false,
            lost_update: false,
            early: false,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        steps.push(Step::Tick);
        for n in 0..self.size.nodes {
            steps.extend([Step::Acquire(n), Step::Renew(n), Step::Lapse(n), Step::Crash(n), Step::Restart(n), Step::Start(n, Kind::Fire)]);
            for m in 0..self.size.messages {
                steps.push(Step::Send(m, n));
                steps.push(Step::Start(n, Kind::Msg(m)));
            }
        }
        for i in 0..s.net.len() {
            steps.push(Step::Arrive(i as u8));
        }
        for i in 0..s.out.len() {
            steps.push(Step::Finish(i as u8, true));
            if matches!(s.out[i], Out::Run { .. } | Out::Commit { .. }) {
                steps.push(Step::Finish(i as u8, false));
            }
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let c = &self.size;
        let mut t = s.clone();
        match step {
            Step::Tick => {
                if s.now >= c.max_time {
                    return None;
                }
                t.now += 1;
            }
            Step::Acquire(n) => {
                let x = &s.nodes[n as usize];
                if !x.up || x.holds.is_some() || x.stage != Stage::Unloaded || s.bucket.epoch >= c.epochs {
                    return None;
                }
                if self.has("take_only_a_lapsed_lease") && s.bucket.holder.is_some() && s.now < s.bucket.until {
                    return None;
                }
                t.bucket.epoch += 1;
                t.bucket.holder = Some((n, x.boot));
                t.bucket.until = s.now + c.lease;
                let y = &mut t.nodes[n as usize];
                y.holds = Some(t.bucket.epoch);
                y.lease_until = s.now + c.lease;
                y.stage = Stage::Loading;
                y.slot += 1;
                t.out.push(Out::Load { node: n, boot: x.boot, slot: y.slot, db: s.bucket.durable });
            }
            Step::Renew(n) => {
                let x = &s.nodes[n as usize];
                let Some(epoch) = x.holds else { return None };
                if !x.up || s.now >= x.lease_until || x.lease_until >= s.now + c.lease {
                    return None;
                }
                if s.bucket.holder != Some((n, x.boot)) || s.bucket.epoch != epoch {
                    return None;
                }
                t.bucket.until = s.now + c.lease;
                t.nodes[n as usize].lease_until = s.now + c.lease;
            }
            Step::Lapse(n) => {
                let x = &s.nodes[n as usize];
                if !self.has("serve_only_within_the_lease") || !x.up || x.holds.is_none() || s.now < x.lease_until {
                    return None;
                }
                self.fence(&mut t, n);
            }
            Step::Send(m, n) => {
                if !self.may_send(s, m) {
                    return None;
                }
                t.sent[m as usize] += 1;
                t.net.push((m, n));
            }
            Step::Arrive(i) => {
                let (m, n) = t.net.remove(i as usize);
                if self.serving(s, n) && s.nodes[n as usize].stage != Stage::Unloaded {
                    t.nodes[n as usize].mailbox.push(m);
                } else {
                    Self::reply(&mut t, m, Reply::Refused);
                }
            }
            Step::Start(n, kind) => {
                if !self.serving(s, n) {
                    return None;
                }
                let x = &s.nodes[n as usize];
                let mem = if self.has("one_run_at_a_time") {
                    if x.stage != Stage::Ready {
                        return None;
                    }
                    x.instance?
                } else {
                    if matches!(x.stage, Stage::Unloaded | Stage::Loading) {
                        return None;
                    }
                    // A second instance, built from the database beside the one a run has.
                    x.instance.unwrap_or(x.local.version)
                };
                let y = &mut t.nodes[n as usize];
                match kind {
                    Kind::Msg(m) => {
                        if y.mailbox.first() != Some(&m) {
                            return None;
                        }
                        y.mailbox.remove(0);
                    }
                    Kind::Fire => {
                        if !y.local.armed || y.running == Some(Kind::Fire) {
                            return None;
                        }
                        if s.now < c.due {
                            if self.has("fire_only_when_due") {
                                return None;
                            }
                            t.early = true;
                        }
                    }
                }
                let y = &mut t.nodes[n as usize];
                t.stale_start |= mem != y.local.version;
                let work = y.next_work;
                y.next_work += 1;
                y.stage = Stage::Running(work);
                y.instance = None;
                y.running = Some(kind);
                t.out.push(Out::Run { node: n, boot: y.boot, slot: y.slot, work, kind, mem });
            }
            Step::Finish(i, ok) => {
                if i as usize >= s.out.len() {
                    return None;
                }
                t = self.finish(s, i as usize, ok)?;
            }
            Step::Crash(n) => {
                let x = &s.nodes[n as usize];
                if !x.up || s.crashes >= c.crashes {
                    return None;
                }
                t.crashes += 1;
                let x = x.clone();
                for m in x.mailbox.iter().chain(x.held.iter().map(|(_, m)| m)) {
                    Self::reply(&mut t, *m, Reply::Unknown);
                }
                if let Some(Kind::Msg(m)) = x.running {
                    Self::reply(&mut t, m, Reply::Unknown);
                }
                // A check already sent is in the network and may still land. Everything else dies with the process.
                t.out.retain(|o| match o {
                    Out::Check { .. } => true,
                    Out::Load { node, .. } | Out::Run { node, .. } | Out::Commit { node, .. } | Out::Checked { node, .. } => *node != n,
                });
                let y = &mut t.nodes[n as usize];
                y.up = false;
                y.holds = None;
                y.stage = Stage::Unloaded;
                y.instance = None;
                y.mailbox.clear();
                y.held.clear();
                y.running = None;
            }
            Step::Restart(n) => {
                let y = &mut t.nodes[n as usize];
                if y.up {
                    return None;
                }
                y.up = true;
                y.boot += 1;
                y.slot += 1;
            }
        }
        t.out.sort();
        t.net.sort();
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for NodeCore {
    fn title() -> &'static str {
        "node-core-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size {
            name: size.into(),
            nodes: 2,
            messages: 1,
            resends: 1,
            crashes: 1,
            errors: 1,
            commit_fails: 1,
            epochs: 2,
            lease: 2,
            max_time: 3,
            due: 1,
            timer: true,
        };
        let mut chosen = match size {
            "default" => base,
            "two-messages" => Size { messages: 2, timer: false, ..base },
            "three-epochs" => Size { epochs: 3, errors: 0, commit_fails: 0, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "NODES" => chosen.nodes = number,
                "MESSAGES" => chosen.messages = number,
                "RESENDS" => chosen.resends = number,
                "CRASHES" => chosen.crashes = number,
                "ERRORS" => chosen.errors = number,
                "COMMIT_FAILS" => chosen.commit_fails = number,
                "EPOCHS" => chosen.epochs = number,
                "LEASE" => chosen.lease = number,
                "MAX_TIME" => chosen.max_time = number,
                "DUE" => chosen.due = number,
                "TIMER" => chosen.timer = number != 0,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one actor's runs on its nodes' cores, size {} (NODES {}, MESSAGES {}, RESENDS {}, CRASHES {}, ERRORS {}, COMMIT_FAILS {}, EPOCHS {}, LEASE {}, MAX_TIME {}, DUE {}, TIMER {}){}",
            c.name,
            c.nodes,
            c.messages,
            c.resends,
            c.crashes,
            c.errors,
            c.commit_fails,
            c.epochs,
            c.lease,
            c.max_time,
            c.due,
            c.timer,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
