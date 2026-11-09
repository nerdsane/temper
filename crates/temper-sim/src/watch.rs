//! What a run's faults really did, one record for each, read from the steps the run took, and what
//! ends a run the moment one of them breaks its own terms.
//!
//! The scheduler decides what to hold back and when a fault ends. The watch does not ask it: it copies
//! down what each fault is when it begins, and looks at every step the run really takes. So the two
//! can disagree, and when they do the run fails at that transition: something crossed a cut, a sender
//! heard of a death across one before keepalive ran out, a fault ended before its time, or a node lost
//! for good came back.
//!
//! The records are what scenarios ask about, so a look over a few seeds can ask of one partition, one
//! boot or one roll, where a sum over the seeds would let one held step anywhere stand for all of them.
use super::{Event, FaultKind, IoId, Sim, Step, Window, scenario_name};
use std::collections::{BTreeMap, BTreeSet};
use temper_kernel::MakesMachine;
use temperd_dst::{Harm, ProbeBits};
use temperd_ownership::Process;

/// The words a run fails with when a lasting fault stops before its time.
pub const ENDED_EARLY: &str = "ended before its time";

/// What a partition cuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CutShape {
    /// Two sides, each with the bucket.
    Peers,
    /// Two sides, and one has lost the bucket too.
    PeersAndBucket,
    /// One side has lost the bucket and can still reach the others.
    SideFromBucket,
    /// Every node has lost the bucket and can still reach the others.
    AllFromBucket,
}
impl CutShape {
    pub const ALL: [Self; 4] = [
        Self::Peers,
        Self::PeersAndBucket,
        Self::SideFromBucket,
        Self::AllFromBucket,
    ];
    #[must_use]
    pub const fn cuts_peers(self) -> bool {
        matches!(self, Self::Peers | Self::PeersAndBucket)
    }
    #[must_use]
    pub const fn cuts_bucket(self) -> bool {
        !matches!(self, Self::Peers)
    }
}

/// What a partition kept apart, each thing counted once however long it waited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldBack {
    /// Requests that stayed short of the bucket, and answers that stayed in it.
    pub requests: u64,
    pub frames: u64,
    pub answers: u64,
    /// Connections that stayed opening.
    pub opens: u64,
    /// Wakes on their way while the cut stood between their sender and a node that could take them.
    pub wakes: u64,
}

/// One process that booted behind a partition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootSeen {
    pub node: u64,
    pub boot_ms: u64,
    /// Things of this process's that the partition held back.
    pub held: u64,
    /// The last moment the partition was holding something of this process's.
    pub last_held_ms: Option<u64>,
}
impl BootSeen {
    /// How long after booting this process was still kept apart.
    #[must_use]
    pub fn held_for_ms(&self) -> u64 {
        self.last_held_ms.map_or(0, |at| at.saturating_sub(self.boot_ms))
    }
}

/// One partition, as it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutSeen {
    pub shape: CutShape,
    pub began_ms: u64,
    pub healed_ms: Option<u64>,
    pub lease_ms: u64,
    pub held: HeldBack,
    pub boots: Vec<BootSeen>,
    /// What the real code did on nodes this cut cuts off, while it stood: each newly taken code path
    /// of a process there, and a sender on one side hearing, at keepalive's end, that a connection broke.
    pub heard: BTreeSet<&'static str>,
    /// Callers on nodes this cut cuts off that heard, while it stood, that their send ended.
    pub callers_told: u64,
}
impl CutSeen {
    #[must_use]
    pub fn outlasted_a_lease(&self) -> bool {
        self.healed_ms
            .is_some_and(|healed| healed.saturating_sub(self.began_ms) > self.lease_ms)
    }
}

/// One process that booted on a full disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FullBootSeen {
    pub boot_ms: u64,
    pub refused: u64,
    /// The last moment this disk refused this process a write.
    pub last_refused_ms: Option<u64>,
}
impl FullBootSeen {
    /// How long after booting this process was still being refused.
    #[must_use]
    pub fn refused_for_ms(&self) -> u64 {
        self.last_refused_ms.map_or(0, |at| at.saturating_sub(self.boot_ms))
    }
}

/// One disk being full, as it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FullSeen {
    pub node: u64,
    pub filled_ms: u64,
    pub freed_ms: Option<u64>,
    pub lease_ms: u64,
    /// Every write it refused, those through SQLite and those to plain files.
    pub refused: u64,
    /// The plain file writes among them.
    pub refused_files: u64,
    pub boots: Vec<FullBootSeen>,
}

/// One node's turn in a roll, from the step that drained it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnSeen {
    pub node: u64,
    pub drained_ms: u64,
    pub left_ms: Option<u64>,
    /// How many actors it still had when it left.
    pub left_holding: Option<usize>,
    /// Actors it handed off between the drain and leaving.
    pub handed_off: u64,
    pub back_ms: Option<u64>,
    /// It took its lease again.
    pub live_ms: Option<u64>,
}

/// One roll, as it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RollSeen {
    pub version: u64,
    pub began_ms: u64,
    pub finished_ms: Option<u64>,
    pub nodes: Vec<u64>,
    pub turns: Vec<TurnSeen>,
    /// Nodes that died or booted during the roll with no drain asked of them.
    pub fell: BTreeSet<u64>,
}
impl RollSeen {
    /// Nodes this roll drained that came back and took their lease.
    #[must_use]
    pub fn moved(&self) -> usize {
        let moved = |turn: &&TurnSeen| turn.left_ms.is_some() && turn.back_ms.is_some() && turn.live_ms.is_some();
        self.turns.iter().filter(moved).count()
    }
}

/// One install, from its first request being sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallSeen {
    pub call: u64,
    pub body: Vec<u8>,
    pub began_ms: u64,
    /// When the scenario said it was over.
    pub ended_ms: Option<u64>,
    /// A handler got its body.
    pub ran: bool,
    /// Its caller heard: `Some(true)` for a reply, `Some(false)` for an error.
    pub answered: Option<bool>,
    pub faults: BTreeMap<FaultKind, u64>,
}

/// One machine lost with its disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LossSeen {
    pub node: u64,
    pub returns: bool,
    /// The actors it had a place for when it went.
    pub holding: Vec<String>,
}

/// Everything a run has on record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Watch {
    pub cuts: Vec<CutSeen>,
    pub fulls: Vec<FullSeen>,
    pub rolls: Vec<RollSeen>,
    pub installs: Vec<InstallSeen>,
    pub losses: Vec<LossSeen>,
    /// Connections that broke with their peer alive and keepalive still running: each told its sender
    /// at once. A fault of its own may do that. A partition may not.
    pub plain_breaks: u64,
}

/// One partition as it was when it began. The scheduler's own copy may be changed or dropped: nothing
/// here calls `Sim::crosses` or `Partition::cuts`, so a slip in either meets this and not itself.
#[derive(Debug)]
pub(super) struct Line {
    side: BTreeSet<u64>,
    peers: bool,
    bucket: BTreeSet<u64>,
    until_ms: u64,
    /// What it has held so far, so each thing counts once.
    requests: BTreeSet<IoId>,
    frames: BTreeSet<u64>,
    answers: BTreeSet<u64>,
    opens: BTreeSet<(u64, u64)>,
    wakes: BTreeSet<(String, String)>,
    /// The boot on record for each node that booted behind it.
    booted: BTreeMap<u64, usize>,
    /// The code paths each process had taken when this first saw it.
    taken: BTreeMap<Process, BTreeSet<&'static str>>,
    /// What `taken` has been told of each process, as bits.
    taken_bits: BTreeMap<Process, ProbeBits>,
}
impl Line {
    fn apart(&self, a: u64, b: u64) -> bool {
        self.peers && self.side.contains(&a) != self.side.contains(&b)
    }
    fn off_bucket(&self, node: u64) -> bool {
        self.bucket.contains(&node)
    }
    /// A node on either side of a cut between nodes is cut off from someone.
    fn cuts_off(&self, node: u64) -> bool {
        self.peers || self.off_bucket(node)
    }
}

/// What the watch keeps beside the records.
#[derive(Debug, Default)]
pub(super) struct Lookout {
    line: Option<Line>,
    /// A cut was seen to have ended wrongly, between steps. The next step fails the run with this.
    broken: Option<String>,
    /// When each full disk is due its room back, as it was when it filled.
    full_until: BTreeMap<u64, u64>,
    /// Nodes that lost their disks and have not booted since.
    lost_disks: BTreeSet<u64>,
    last_ms: u64,
    /// How long each lasting fault has been on, unbroken, inside each window.
    lasting: BTreeMap<(Window, FaultKind), u64>,
    pub(super) longest: BTreeMap<(Window, FaultKind), u64>,
}

impl<M: MakesMachine> Sim<M> {
    // ---- Partitions ----

    /// Take this down as the partition is now, before anyone can change it.
    pub(super) fn watch_cut_began(&mut self, side: &BTreeSet<u64>, peers: bool, bucket: &BTreeSet<u64>, until_ms: u64) {
        // A partition can end and another begin between one step and the next.
        self.watch_cut_ended();
        let nodes = self.options.nodes.len();
        let shape = match (peers, bucket.is_empty()) {
            (true, true) => CutShape::Peers,
            (true, false) => CutShape::PeersAndBucket,
            (false, _) if bucket.len() == nodes => CutShape::AllFromBucket,
            (false, _) => CutShape::SideFromBucket,
        };
        let mut taken = BTreeMap::new();
        for &node in &self.options.nodes {
            if let Some(engine) = self.cluster.engine(node) {
                let paths = self.cluster.probes_of(node).into_iter().collect();
                taken.insert(engine.node().process(), paths);
            }
        }
        self.watch.cuts.push(CutSeen {
            shape,
            began_ms: self.cluster.elapsed_ms(),
            healed_ms: None,
            lease_ms: self.cluster.timing().lease_ms,
            held: HeldBack::default(),
            boots: vec![],
            heard: BTreeSet::new(),
            callers_told: 0,
        });
        self.lookout.line = Some(Line {
            side: side.clone(),
            peers,
            bucket: bucket.clone(),
            until_ms,
            requests: BTreeSet::new(),
            frames: BTreeSet::new(),
            answers: BTreeSet::new(),
            opens: BTreeSet::new(),
            wakes: BTreeSet::new(),
            booted: BTreeMap::new(),
            taken,
            taken_bits: BTreeMap::new(),
        });
    }

    /// The scheduler's partition is gone. It must have lasted its time, and past a lease.
    fn watch_cut_ended(&mut self) {
        let Some(line) = self.lookout.line.take() else {
            return;
        };
        let now_ms = self.cluster.elapsed_ms();
        let Some(cut) = self.watch.cuts.last_mut() else {
            return;
        };
        cut.healed_ms = Some(now_ms);
        let lasted_ms = now_ms.saturating_sub(cut.began_ms);
        if now_ms < line.until_ms || lasted_ms <= cut.lease_ms {
            let (until_ms, lease_ms) = (line.until_ms, cut.lease_ms);
            self.lookout.broken = Some(format!(
                "a partition {ENDED_EARLY}: it lasted {lasted_ms} ms, due to last until {until_ms} on a lease of {lease_ms} ms, and it is {now_ms}"
            ));
        }
    }

    /// This step would carry something across the cut, by the watch's own reading of where it goes.
    fn crosses_the_line(&self, line: &Line, step: &Step) -> Option<String> {
        let net = &self.cluster.net;
        let crossed = match step {
            Step::Apply(id) | Step::Deliver(id) | Step::Lose(id) | Step::Drop(id) | Step::Timeout(id) => {
                line.off_bucket(id.process().node)
            }
            Step::NetOpen(from, to) | Step::NetRefuseOpen(from, to) => line.apart(*from, *to),
            Step::NetCarry(frame) | Step::NetPass(frame) | Step::NetCopy(frame) => net
                .frames
                .get(frame)
                .is_some_and(|f| line.apart(f.from.node, f.to.node)),
            Step::NetAnswer(stream) => net.answers.get(stream).is_some_and(|a| line.apart(a.by, a.to.node)),
            Step::DeliverWake { node, actor, entry } => {
                // Two scans on two sides of a cut can each hold a wake of one entry, and each goes back to its own.
                let wakes = self.wakes.iter().filter(|(_, of, named)| of == actor && named == entry);
                let mut origins = wakes.filter_map(|(origin, ..)| *origin).peekable();
                origins.peek().is_some() && origins.all(|from| line.apart(from, *node))
            }
            Step::NetBreak(from, to) => {
                let ran_out = net.stall_ended((*from, *to), self.cluster.mono_ms(*from));
                if line.apart(*from, *to) && !ran_out {
                    return Some(format!(
                        "{step:?} told a sender of a death across a partition, with keepalive still running"
                    ));
                }
                false
            }
            _ => false,
        };
        crossed.then(|| format!("{step:?} crossed a partition"))
    }

    /// What this partition is keeping apart right now, and what the real code has done behind it.
    fn watch_cut_census(&mut self) {
        let Some(mut line) = self.lookout.line.take() else {
            return;
        };
        let now_ms = self.cluster.elapsed_ms();
        let mut held = vec![];
        let requests: Vec<IoId> = self
            .cluster
            .operations()
            .filter(|(id, ..)| line.off_bucket(id.process().node))
            .map(|(id, ..)| id)
            .collect();
        for id in requests {
            let new = line.requests.insert(id);
            held.push((id.process(), new));
        }
        for (id, frame) in &self.cluster.net.frames {
            if line.apart(frame.from.node, frame.to.node) {
                let new = line.frames.insert(*id);
                held.push((frame.from, new));
            }
        }
        for (id, answer) in &self.cluster.net.answers {
            if line.apart(answer.by, answer.to.node) {
                let new = line.answers.insert(*id);
                held.push((answer.to, new));
            }
        }
        for step in self.cluster.net_steps() {
            if let Step::NetOpen(from, to) = step
                && line.apart(from, to)
                && let Some(engine) = self.cluster.engine(from)
            {
                let new = line.opens.insert((from, to));
                held.push((engine.node().process(), new));
            }
        }
        for (origin, actor, entry) in &self.wakes {
            let nodes = &self.options.nodes;
            if origin.is_some_and(|from| nodes.iter().any(|node| line.apart(from, *node))) {
                line.wakes.insert((actor.clone(), entry.clone()));
            }
        }
        let mut harmed = vec![];
        let mut heard = vec![];
        for &node in &self.options.nodes {
            let Some(engine) = self.cluster.engine(node) else {
                continue;
            };
            if line.cuts_off(node) {
                let process = engine.node().process();
                let bits = self.cluster.probe_bits_of(node);
                // Bits this process has shown before hold no path new to it.
                if line.taken_bits.get(&process) != bits.as_ref() {
                    let taken = line.taken.entry(process).or_default();
                    for path in self.cluster.probes_of(node) {
                        if taken.insert(path) {
                            heard.push(path);
                        }
                    }
                    if let Some(bits) = bits {
                        line.taken_bits.insert(process, bits);
                    }
                }
            }
        }
        if let Some(cut) = self.watch.cuts.last_mut() {
            cut.heard.extend(heard);
            cut.held = HeldBack {
                requests: line.requests.len() as u64,
                frames: line.frames.len() as u64,
                answers: line.answers.len() as u64,
                opens: line.opens.len() as u64,
                wakes: line.wakes.len() as u64,
            };
            for (process, new) in held {
                let current = self.cluster.engine(process.node).map(|e| e.node().process());
                if current == Some(process) {
                    if new {
                        harmed.push(process.node);
                    }
                    if let Some(boot) = line.booted.get(&process.node).and_then(|at| cut.boots.get_mut(*at)) {
                        boot.held += u64::from(new);
                        boot.last_held_ms = Some(now_ms);
                    }
                }
            }
        }
        // A cut does harm by what it keeps from a process that is still there to want it.
        for node in harmed {
            self.cluster.harmed(node, Harm::SplitApart);
        }
        self.lookout.line = Some(line);
    }

    /// A caller on this node heard from its own node that its send ended.
    pub(super) fn watch_told(&mut self, node: u64) {
        if self.lookout.line.as_ref().is_some_and(|line| line.cuts_off(node))
            && let Some(cut) = self.watch.cuts.last_mut()
        {
            cut.callers_told += 1;
        }
    }

    // ---- Full disks ----

    fn watch_disk_freed(&mut self, node: u64) -> Result<(), String> {
        let now_ms = self.cluster.elapsed_ms();
        let until = self.lookout.full_until.remove(&node);
        let full = self.watch.fulls.iter_mut().rev().find(|full| full.node == node);
        let (Some(until_ms), Some(full)) = (until, full) else {
            return Ok(());
        };
        full.freed_ms = Some(now_ms);
        let lasted_ms = now_ms.saturating_sub(full.filled_ms);
        if now_ms < until_ms || lasted_ms <= full.lease_ms {
            return Err(format!(
                "node {node}'s full disk {ENDED_EARLY}: it lasted {lasted_ms} ms, due to last until {until_ms} on a lease of {} ms",
                full.lease_ms
            ));
        }
        Ok(())
    }

    /// What this disk refused in the last step.
    pub(super) fn watch_refused(&mut self, node: u64, refused: u64, refused_files: u64) {
        let now_ms = self.cluster.elapsed_ms();
        if let Some(full) = self.watch.fulls.iter_mut().rev().find(|full| full.node == node) {
            full.refused += refused;
            full.refused_files += refused_files;
            if let Some(boot) = full.boots.last_mut() {
                boot.refused += refused;
                boot.last_refused_ms = Some(now_ms);
            }
        }
    }

    // ---- Rolls ----

    fn roll_on_record(&mut self) -> Option<&mut RollSeen> {
        self.watch.rolls.last_mut().filter(|roll| roll.finished_ms.is_none())
    }

    /// This node is leaving, and the roll may be why.
    fn watch_left(&mut self, node: u64) {
        let now_ms = self.cluster.elapsed_ms();
        let holding = self
            .cluster
            .engine(node)
            .map_or(0, |engine| engine.execution().actors().count());
        if let Some(roll) = self.roll_on_record() {
            let draining = roll
                .turns
                .iter_mut()
                .rev()
                .find(|turn| turn.node == node && turn.left_ms.is_none());
            if let Some(turn) = draining {
                turn.left_ms = Some(now_ms);
                turn.left_holding = Some(holding);
            } else {
                roll.fell.insert(node);
            }
        }
    }

    /// This node is coming back, and the roll may be why.
    fn watch_back(&mut self, node: u64) {
        let now_ms = self.cluster.elapsed_ms();
        if let Some(roll) = self.roll_on_record() {
            let on_its_way =
                |turn: &&mut TurnSeen| turn.node == node && turn.left_ms.is_some() && turn.back_ms.is_none();
            if let Some(turn) = roll.turns.iter_mut().rev().find(on_its_way) {
                turn.back_ms = Some(now_ms);
            } else {
                roll.fell.insert(node);
            }
        }
    }

    /// This node handed an actor off, which a drained node does on its way out.
    pub(super) fn watch_handed_off(&mut self, node: u64) {
        if let Some(roll) = self.roll_on_record()
            && let Some(turn) = roll
                .turns
                .iter_mut()
                .rev()
                .find(|turn| turn.node == node && turn.left_ms.is_none())
        {
            turn.handed_off += 1;
        }
    }

    fn lost_for_good(&self) -> BTreeSet<u64> {
        let losses = self.watch.losses.iter().filter(|loss| !loss.returns);
        losses
            .map(|loss| loss.node)
            .chain(self.options.stay_dead.iter().copied())
            .collect()
    }

    /// Who has their lease again, and whether the roll just ended, having moved every node it could.
    fn watch_roll_after(&mut self) -> Result<(), String> {
        let now_ms = self.cluster.elapsed_ms();
        let live: Vec<u64> = self
            .options
            .nodes
            .iter()
            .copied()
            .filter(|n| self.cluster.live(*n))
            .collect();
        let over = self.roll.is_none();
        let lost = self.lost_for_good();
        let Some(roll) = self.roll_on_record() else {
            return Ok(());
        };
        for turn in &mut roll.turns {
            if turn.back_ms.is_some() && turn.live_ms.is_none() && live.contains(&turn.node) {
                turn.live_ms = Some(now_ms);
            }
        }
        if !over {
            return Ok(());
        }
        roll.finished_ms = Some(now_ms);
        let drained = |node: &u64| roll.turns.iter().any(|turn| turn.node == *node);
        let touched = |node: &&u64| drained(node) || roll.fell.contains(*node) || lost.contains(*node);
        let missed: Vec<u64> = roll.nodes.iter().filter(|node| !touched(node)).copied().collect();
        if missed.is_empty() {
            Ok(())
        } else {
            Err(format!("a roll finished and never moved nodes {missed:?}"))
        }
    }

    // ---- Installs ----

    /// An install is under way from its first request being sent, not from its being asked for.
    fn watch_send(&mut self, call: u64) {
        let asked = self.pending_install.as_ref();
        let is_it = |(id, body): &(u64, Vec<u8>)| {
            *id == call && self.calls.get(&call).is_some_and(|request| request.body == *body)
        };
        if let Some((call, body)) = asked.filter(|asked| is_it(asked)).cloned() {
            self.pending_install = None;
            self.watch.installs.push(InstallSeen {
                call,
                body,
                began_ms: self.cluster.elapsed_ms(),
                ended_ms: None,
                ran: false,
                answered: None,
                faults: BTreeMap::new(),
            });
            self.sustained.installs_begun += 1;
            self.installing = true;
        }
    }

    fn watch_install_heard(&mut self, events: &[Event]) {
        let Some(install) = self
            .watch
            .installs
            .last_mut()
            .filter(|install| install.ended_ms.is_none())
        else {
            return;
        };
        for event in events {
            match event {
                Event::Started { body, .. } if *body == install.body => install.ran = true,
                Event::Answered { call, .. } if *call == install.call => install.answered = Some(true),
                Event::NotAnswered { call, .. } if *call == install.call => install.answered = Some(false),
                _ => {}
            }
        }
    }

    /// The scenario says whether its install is still going. Faults count as landing during an install
    /// only once it has ended, so one that never ended lends its window to nothing.
    pub(super) fn watch_install_ended(&mut self, still_going: bool) {
        if !self.installing || still_going {
            return;
        }
        self.installing = false;
        let now_ms = self.cluster.elapsed_ms();
        if let Some(install) = self.watch.installs.last_mut() {
            install.ended_ms = Some(now_ms);
            for (kind, count) in &install.faults {
                *self.during.entry((Window::Install, *kind)).or_default() += count;
            }
        }
    }

    /// One fault landed inside this window.
    pub(super) fn count_during(&mut self, window: Window, kind: FaultKind) {
        if window == Window::Install {
            if let Some(install) = self.watch.installs.last_mut() {
                *install.faults.entry(kind).or_default() += 1;
            }
        } else {
            *self.during.entry((window, kind)).or_default() += 1;
        }
    }

    // ---- Every step ----

    /// Looks at a step just before it runs, against what each lasting fault was when it began.
    pub(super) fn watch_before(&mut self, step: &Step) -> Result<(), String> {
        if let Some(broken) = self.lookout.broken.take() {
            return Err(broken);
        }
        if self.partition.is_none() {
            self.watch_cut_ended();
            if let Some(broken) = self.lookout.broken.take() {
                return Err(broken);
            }
        }
        if let Some(line) = &self.lookout.line
            && let Some(crossed) = self.crosses_the_line(line, step)
        {
            return Err(crossed);
        }
        match step {
            Step::Boot(node) => self.watch_boot(*node)?,
            Step::Crash(node) | Step::CrashInWork(node, ..) | Step::PowerLoss(node, _) | Step::LoseNode(node) => {
                self.watch_left(*node);
                if matches!(step, Step::LoseNode(_)) {
                    self.lookout.full_until.remove(node);
                }
            }
            Step::FillDisk(node, None) => self.watch_disk_freed(*node)?,
            Step::Shutdown(node) => {
                let now_ms = self.cluster.elapsed_ms();
                let lost: Vec<u64> = self.lost_for_good().into_iter().collect();
                if let Some(roll) = self.roll_on_record() {
                    let unfinished = roll
                        .turns
                        .iter()
                        .find(|turn| turn.live_ms.is_none() && !lost.contains(&turn.node));
                    if let Some(turn) = unfinished {
                        let earlier = turn.node;
                        return Err(format!(
                            "a roll drained node {node} before node {earlier} had its lease back"
                        ));
                    }
                    roll.turns.push(TurnSeen {
                        node: *node,
                        drained_ms: now_ms,
                        left_ms: None,
                        left_holding: None,
                        handed_off: 0,
                        back_ms: None,
                        live_ms: None,
                    });
                }
            }
            Step::Send { id, .. } => self.watch_send(*id),
            Step::NetBreak(from, to) => {
                let net = &self.cluster.net;
                let link = (*from, *to);
                let peer = net.peer_of(link);
                let alive = |p: temperd_ownership::Process| {
                    self.cluster.engine(p.node).is_some_and(|e| e.node().process() == p)
                };
                let ran_out = net.stall_ended(link, self.cluster.mono_ms(*from));
                if peer.is_some_and(alive) && !ran_out {
                    self.watch.plain_breaks += 1;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn watch_boot(&mut self, node: u64) -> Result<(), String> {
        let lost_for_good = |loss: &LossSeen| loss.node == node && !loss.returns;
        if self.watch.losses.iter().any(lost_for_good) {
            return Err(format!("node {node} was lost for good, and it booted"));
        }
        if self.lookout.lost_disks.remove(&node) && self.cluster.disk_hashes().contains_key(&node) {
            return Err(format!("node {node} booted on the disk it lost"));
        }
        let now_ms = self.cluster.elapsed_ms();
        if let Some(line) = self.lookout.line.as_mut()
            && line.cuts_off(node)
            && let Some(cut) = self.watch.cuts.last_mut()
        {
            line.booted.insert(node, cut.boots.len());
            cut.boots.push(BootSeen {
                node,
                boot_ms: now_ms,
                held: 0,
                last_held_ms: None,
            });
        }
        if self.lookout.full_until.contains_key(&node)
            && let Some(full) = self.watch.fulls.iter_mut().rev().find(|full| full.node == node)
        {
            full.boots.push(FullBootSeen {
                boot_ms: now_ms,
                refused: 0,
                last_refused_ms: None,
            });
        }
        self.watch_back(node);
        Ok(())
    }

    /// Looks at what a step did, and at what stands now.
    pub(super) fn watch_after(&mut self, step: &Step, events: &[Event]) -> Result<(), String> {
        let now_ms = self.cluster.elapsed_ms();
        match step {
            Step::Shutdown(node)
                if self
                    .cluster
                    .engine(*node)
                    .is_some_and(|engine| engine.execution().admitting()) =>
            {
                return Err(format!("node {node} was told to shut down and still takes work"));
            }
            Step::FillDisk(node, Some(_)) => {
                if let Some(until_ms) = self.full.get(node) {
                    self.lookout.full_until.insert(*node, *until_ms);
                    self.watch.fulls.push(FullSeen {
                        node: *node,
                        filled_ms: now_ms,
                        freed_ms: None,
                        lease_ms: self.cluster.timing().lease_ms,
                        refused: 0,
                        refused_files: 0,
                        boots: vec![],
                    });
                }
            }
            Step::NetStall(from, to) => {
                if let Some(cut) = self.watch.cuts.last_mut()
                    && self.lookout.line.as_ref().is_some_and(|line| line.apart(*from, *to))
                {
                    cut.heard.insert("a peer stopped answering pings");
                }
            }
            Step::NetBreak(from, to) => {
                if let Some(cut) = self.watch.cuts.last_mut()
                    && self.lookout.line.as_ref().is_some_and(|line| line.apart(*from, *to))
                {
                    cut.heard.insert("a connection broke");
                }
            }
            _ => {}
        }
        for node in self.lookout.full_until.keys() {
            if !self.cluster.disk_is_filled(*node) {
                return Err(format!("node {node}'s disk got its room back with no step asking"));
            }
        }
        self.watch_cut_census();
        self.watch_install_heard(events);
        self.watch_roll_after()?;
        self.watch_lasting(now_ms);
        Ok(())
    }

    /// How long each lasting fault has stayed on inside each open window.
    fn watch_lasting(&mut self, now_ms: u64) {
        let passed = now_ms.saturating_sub(self.lookout.last_ms);
        self.lookout.last_ms = now_ms;
        let mut on = BTreeMap::new();
        for window in self.open_windows() {
            let kinds = [
                (FaultKind::Partition, self.partition.is_some()),
                (FaultKind::DiskFull, !self.full.is_empty()),
            ];
            for (kind, _) in kinds.into_iter().filter(|(_, is_on)| *is_on) {
                let lasted = self.lookout.lasting.get(&(window, kind)).copied().unwrap_or(0) + passed;
                on.insert((window, kind), lasted);
                let longest = self.lookout.longest.entry((window, kind)).or_default();
                *longest = (*longest).max(lasted);
            }
        }
        self.lookout.lasting = on;
    }

    /// A machine went, with whatever it held. Called with its process still there to ask.
    pub(super) fn watch_loss(&mut self, node: u64, returns: bool) -> Vec<String> {
        let holding: Vec<String> = self.cluster.engine(node).map_or_else(Vec::new, |engine| {
            engine.execution().actors().map(scenario_name).collect()
        });
        self.watch.losses.push(LossSeen {
            node,
            returns,
            holding: holding.clone(),
        });
        if returns {
            self.lookout.lost_disks.insert(node);
        }
        holding
    }
}
