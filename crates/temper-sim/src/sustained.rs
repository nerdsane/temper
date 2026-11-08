//! The faults that last: a partition and a full disk. Each comes from the seed, stays on while nodes
//! die and restart, and ends only when its time is up.
//!
//! A partition hands the code under test nothing. What would cross the cut is simply not offered to
//! the scheduler, so requests and frames sit where they are and connections stop answering pings.
//! The real code finds out from its own timers, as it would behind a real partition: storage and
//! ownership give up on a request, Messaging on an open, keepalive on a connection.
//!
//! A full disk is the simulated disk's: see `Step::FillDisk`. Here is only when it starts and ends.
use super::{BTreeSet, FaultKind, Process, Sim, Step, Window};
use temper_kernel::ActorMachine;

/// Who is cut off from what, until when.
#[derive(Debug)]
pub(super) struct Partition {
    /// One side of the cut between nodes, if `peers` says there is one.
    side: BTreeSet<u64>,
    peers: bool,
    from_bucket: BTreeSet<u64>,
    from_ms: u64,
    until_ms: u64,
    /// Open connections across the cut whose pings have not stopped being answered yet.
    to_stall: BTreeSet<(u64, u64)>,
    /// Nodes it cuts off that have booted since it began.
    booted_inside: BTreeSet<u64>,
}

impl Partition {
    pub(super) fn cuts(&self, a: u64, b: u64) -> bool {
        self.peers && self.side.contains(&a) != self.side.contains(&b)
    }
    fn cuts_off(&self, node: u64) -> bool {
        (self.peers && self.side.contains(&node)) || self.from_bucket.contains(&node)
    }
}

impl<M: ActorMachine + Default + Send + 'static> Sim<M> {
    /// The seed picks a side and what it loses: the other nodes, the bucket, or both, or the whole
    /// cluster loses the bucket. It always outlasts a lease, and on a long lease it outlasts keepalive.
    pub(super) fn begin_partition(&mut self) {
        if self.partition.is_some() {
            return;
        }
        let nodes = self.options.nodes.clone();
        let mut left = nodes.clone();
        let mut side = BTreeSet::new();
        for _ in 0..=self.fault.choose(nodes.len().saturating_sub(1).max(1)) {
            side.insert(left.remove(self.fault.choose(left.len())));
        }
        let (peers, from_bucket) = match self.fault.choose(4) {
            0 => (true, BTreeSet::new()),
            1 => (true, side.clone()),
            2 => (false, side.clone()),
            _ => (false, nodes.iter().copied().collect()),
        };
        let lease_ms = self.cluster.timing().lease_ms;
        let span = usize::try_from(2 * lease_ms).unwrap_or(usize::MAX);
        let from_ms = self.cluster.elapsed_ms();
        let mut cut = Partition {
            side,
            peers,
            from_bucket,
            from_ms,
            until_ms: from_ms + lease_ms + 1 + self.fault.choose(span) as u64,
            to_stall: BTreeSet::new(),
            booted_inside: BTreeSet::new(),
        };
        for &from in &nodes {
            for &to in &nodes {
                if cut.cuts(from, to) && self.cluster.net.peer_of((from, to)).is_some() {
                    cut.to_stall.insert((from, to));
                }
            }
        }
        self.trace.absorb(&cut);
        self.partition = Some(cut);
        self.fire(FaultKind::Partition);
    }

    fn heal(&mut self) {
        if let Some(cut) = self.partition.take() {
            self.trace.absorb(&("healed", &cut.side));
            self.sustained.partitions_healed += 1;
            let held_ms = self.cluster.elapsed_ms().saturating_sub(cut.from_ms);
            if held_ms > self.cluster.timing().lease_ms {
                self.sustained.partitions_past_a_lease += 1;
            }
        }
    }

    /// This step would cross the partition in force.
    pub(super) fn crosses(&self, step: &Step) -> bool {
        let Some(cut) = &self.partition else {
            return false;
        };
        let net = &self.cluster.net;
        match step {
            Step::Apply(id) | Step::Deliver(id) | Step::Lose(id) | Step::Drop(id) | Step::Timeout(id) => {
                cut.from_bucket.contains(&id.process().node)
            }
            Step::NetOpen(from, to) | Step::NetRefuseOpen(from, to) => cut.cuts(*from, *to),
            Step::NetCarry(frame) | Step::NetPass(frame) | Step::NetCopy(frame) => {
                net.frames.get(frame).is_some_and(|f| cut.cuts(f.from.node, f.to.node))
            }
            Step::NetAnswer(stream) => net.answers.get(stream).is_some_and(|a| cut.cuts(a.by, a.to.node)),
            _ => false,
        }
    }

    /// What may happen of these, counting what a partition keeps from a process that booted inside it.
    pub(super) fn hold_back(&mut self, mut steps: Vec<Step>) -> Vec<Step> {
        let late = steps
            .iter()
            .filter(|step| self.crosses(step) && self.of_a_later_boot(step));
        self.sustained.held_after_boot += late.count() as u64;
        steps.retain(|step| !self.crosses(step));
        steps
    }

    fn of_a_later_boot(&self, step: &Step) -> bool {
        let Some(cut) = &self.partition else {
            return false;
        };
        let now_running = |process: Process| {
            let engine = self.cluster.engine(process.node);
            cut.booted_inside.contains(&process.node) && engine.is_some_and(|e| e.node().process() == process)
        };
        match step {
            Step::Apply(id) | Step::Deliver(id) => now_running(id.process()),
            Step::NetOpen(from, _) => cut.booted_inside.contains(from),
            _ => false,
        }
    }

    /// A partition or a full disk is on, so time should get to its end soon.
    pub(super) fn pressing(&self) -> bool {
        self.partition.is_some() || !self.full.is_empty()
    }

    /// A plant has switched the faults that last off for now.
    pub(super) fn sustained_off(&self) -> bool {
        let options = &self.options;
        let down = |n: &u64| !self.cluster.booted(*n) && !self.gone.contains(n) && !options.stay_dead.contains(n);
        (options.plant_faults_off_before_restart && self.deaths > 0)
            || (options.plant_sustained_faults_off_while_a_node_is_down && options.nodes.iter().any(down))
    }

    /// What the faults that last need done before anything else: ending, and pings stopping.
    pub(super) fn sustained_step(&mut self) -> Option<Step> {
        let off = self.sustained_off();
        let now_ms = self.cluster.elapsed_ms();
        if self.partition.as_ref().is_some_and(|cut| off || now_ms >= cut.until_ms) {
            self.heal();
        }
        let freed = self.full.iter().find(|(_, until_ms)| off || now_ms >= **until_ms);
        if let Some((node, _)) = freed {
            return Some(Step::FillDisk(*node, None));
        }
        let cut = self.partition.as_mut()?;
        while let Some((from, to)) = cut.to_stall.pop_first() {
            if self.cluster.net.peer_of((from, to)).is_some() && self.cluster.booted(from) {
                return Some(Step::NetStall(from, to));
            }
        }
        None
    }

    /// A disk fills until a time the seed picks, or gets its room back.
    pub(super) fn note_fill(&mut self, node: u64, room: Option<u64>) {
        if room.is_some() {
            let lease_ms = self.cluster.timing().lease_ms;
            let span = usize::try_from(3 * lease_ms).unwrap_or(usize::MAX);
            let until_ms = self.cluster.elapsed_ms() + lease_ms + 1 + self.fault.choose(span) as u64;
            self.full.insert(node, until_ms);
            self.freed.remove(&node);
        } else if self.full.remove(&node).is_some() {
            self.sustained.disks_freed += 1;
            self.booted_full.remove(&node);
            self.freed.insert(node);
        }
    }

    /// A node is booting again, into whatever is still on.
    pub(super) fn note_restart(&mut self, node: u64) {
        if let Some(cut) = self.partition.as_mut().filter(|cut| cut.cuts_off(node)) {
            cut.booted_inside.insert(node);
            self.sustained.boots_inside_partition += 1;
        }
        if self.full.contains_key(&node) {
            self.booted_full.insert(node);
            self.sustained.boots_on_full_disk += 1;
        }
        // It counts only if the disk really is gone: the next boot makes a new one.
        if self.blank.remove(&node) && !self.cluster.disk_hashes().contains_key(&node) {
            self.sustained.blank_boots += 1;
        }
    }

    /// Writes the full disks refused in this step. Only a refused write makes a full disk a fault
    /// that landed.
    pub(super) fn note_refusals(&mut self) {
        for at in 0..self.options.nodes.len() {
            let node = self.options.nodes[at];
            let refused = self.cluster.take_disk_refusals(node);
            if refused > 0 {
                self.sustained.refused_writes += refused;
                if self.booted_full.contains(&node) {
                    self.sustained.refused_after_boot += refused;
                }
                self.fire(FaultKind::DiskFull);
            }
        }
    }

    /// A partition is on through whatever window is open.
    pub(super) fn note_partition_on(&mut self) {
        if self.partition.is_some() {
            for window in self.open_windows() {
                *self.during.entry((window, FaultKind::Partition)).or_default() += 1;
            }
        }
    }

    pub(super) fn open_windows(&self) -> Vec<Window> {
        let recovering = self.recovering_until.values().any(|until| *until > self.transitions);
        let open = [
            (Window::Recovery, recovering),
            (Window::Install, self.installing),
            (Window::RollingUpgrade, self.roll.is_some()),
        ];
        open.into_iter()
            .filter(|(_, on)| *on)
            .map(|(window, _)| window)
            .collect()
    }
}
