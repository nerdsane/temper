//! The faults that last: a partition and a full disk. Each comes from the seed, stays on while nodes
//! die and restart, and ends only when its time is up.
//!
//! A partition hands the code under test nothing. What would cross the cut is simply not offered to
//! the scheduler, so requests and frames sit where they are and connections stop answering pings.
//! The production code finds out from its own timers, as it would behind an actual partition: storage and
//! ownership give up on a request, Messaging on an open, keepalive on a connection.
//!
//! A full disk is the simulated disk's: see `Step::FillDisk`. Here is only when it starts and ends.
//!
//! A window of failed listings has no step either: while it lasts, the actor listings on its node are dropped on their
//! way to the bucket (`Sim::actor_listings`), and it ends on the run's clock.
use super::{BTreeSet, CutShape, IoId, Operation, Plant, Process, Sim, Step, Window};

use temper_ir::limits::MODULE_CALL_DEADLINE;
use temper_kernel::MakesMachine;
use temperd_dst::messaging::KEEPALIVE_MS;

/// One partition in this many is sure to outlast keepalive, however short the lease.
const OUTLASTS_KEEPALIVE: usize = 2;
/// How long the bucket fails a node's request handler listings: this, and up to this much more, in ms on the run's clock. The
/// least outlasts an actor listing's asks (`temperd_storage::names::Listing`: three, with 100 and 200 ms between them),
/// so a listing begun inside a window ends failed.
const LISTINGS_FAIL_LEAST_MS: u64 = 1_000;
const LISTINGS_FAIL_SPREAD_MS: usize = 9_000;
/// How late a slow destination's answer comes past a module call's deadline: this past it, and up to this much more.
const LATE_PAST_A_MODULE_LEAST_MS: u64 = 1_000;
const LATE_PAST_A_MODULE_SPREAD_MS: usize = 4_000;
/// What one store request costs once a written schedule makes them slow: this, and up to this much more, in ms. One R2
/// request from a production node took 83 to 257 ms (temper-v2-factory's measurement, 1 December 2026).
const STORE_REQUEST_LEAST_MS: u64 = 83;
const STORE_REQUEST_SPREAD_MS: usize = 174;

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
    /// Those whose pings have stopped.
    stalled: BTreeSet<(u64, u64)>,
    /// Nodes it cuts off that have booted since it began.
    booted_inside: BTreeSet<u64>,
}

impl Partition {
    pub(super) fn cuts(&self, a: u64, b: u64) -> bool {
        self.peers && self.side.contains(&a) != self.side.contains(&b)
    }
    /// A cut between nodes cuts off the nodes on both of its sides.
    fn cuts_off(&self, node: u64) -> bool {
        self.peers || self.from_bucket.contains(&node)
    }
}

impl<M: MakesMachine> Sim<M> {
    /// The nodes the partition in force keeps from the bucket, for as long as it lasts.
    #[must_use]
    pub fn cut_off_from_the_bucket(&self) -> BTreeSet<u64> {
        self.partition
            .as_ref()
            .map_or_else(BTreeSet::new, |cut| cut.from_bucket.clone())
    }

    /// The seed picks a side and what it loses: the other nodes, the bucket, or both, or the whole
    /// cluster loses the bucket. It always outlasts a lease, and some outlast keepalive on any lease.
    pub(super) fn begin_partition(&mut self, on: &[u64]) {
        if self.partition.is_some() || on.is_empty() {
            return;
        }
        let nodes = self.options.nodes.clone();
        // A side holds one of the nodes this fault is going for, and any others the seed picks.
        let first = on[self.fault.choose(on.len())];
        let mut left: Vec<u64> = nodes.iter().copied().filter(|n| *n != first).collect();
        let mut side = BTreeSet::from([first]);
        let shape = if self.options.bucket_cuts_take_a_minority {
            // The shape first, since a side that loses the bucket is a minority of the nodes (the lead's ruling, 11
            // November): it is at most half of the others. A cut between peers alone, or of every node from the
            // bucket, takes its side as before.
            let shape = self.next_cut_shape();
            let others = nodes.len().saturating_sub(1);
            let widest = match shape {
                CutShape::PeersAndBucket | CutShape::SideFromBucket => others / 2,
                CutShape::Peers | CutShape::AllFromBucket => others,
            };
            for _ in 0..self.fault.choose(widest.max(1)) {
                side.insert(left.remove(self.fault.choose(left.len())));
            }
            shape
        } else {
            for _ in 0..self.fault.choose(nodes.len().saturating_sub(1).max(1)) {
                side.insert(left.remove(self.fault.choose(left.len())));
            }
            self.next_cut_shape()
        };
        let (peers, from_bucket) = match shape {
            CutShape::Peers => (true, BTreeSet::new()),
            CutShape::PeersAndBucket => (true, side.clone()),
            CutShape::SideFromBucket => (false, side.clone()),
            CutShape::AllFromBucket => (false, nodes.iter().copied().collect()),
        };
        let lease_ms = self.cluster.timing().lease_ms;
        let span = usize::try_from(2 * lease_ms).unwrap_or(usize::MAX);
        let from_ms = self.cluster.elapsed_ms();
        let mut until_ms = from_ms + lease_ms + 1 + self.fault.choose(span) as u64;
        if self.fault.choose(OUTLASTS_KEEPALIVE) == 0 {
            until_ms = until_ms.max(from_ms + KEEPALIVE_MS + 1 + self.fault.choose(span) as u64);
        }
        let mut cut = Partition {
            side,
            peers,
            from_bucket,
            from_ms,
            until_ms,
            to_stall: BTreeSet::new(),
            stalled: BTreeSet::new(),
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
        self.watch_cut_began(&cut.side, cut.peers, &cut.from_bucket, cut.until_ms);
        self.partition = Some(cut);
    }

    /// The bucket fails each actor listing on one of these nodes from now on, for a while the seed draws, unless that
    /// node's listings fail already.
    pub(super) fn begin_failing_listings(&mut self, on: &[u64]) {
        if on.is_empty() {
            return;
        }
        let node = on[self.fault.choose(on.len())];
        if self.listings_failing_on(node) {
            return;
        }
        let until_ms =
            self.cluster.elapsed_ms() + LISTINGS_FAIL_LEAST_MS + self.fault.choose(LISTINGS_FAIL_SPREAD_MS) as u64;
        self.trace.absorb(&("listings fail", node, until_ms));
        self.listings_failing.insert(node, until_ms);
    }

    /// The next answer a destination of the outside world gives comes later than a module call's deadline, by as much
    /// as the seed draws, unless one is to already or the run has no outside world.
    pub(super) fn slow_a_destination(&mut self) {
        let Some(outside) = &self.options.outside else {
            return;
        };
        if outside.world.answers_late() {
            return;
        }
        let late_ms = MODULE_CALL_DEADLINE.value().0
            + LATE_PAST_A_MODULE_LEAST_MS
            + self.fault.choose(LATE_PAST_A_MODULE_SPREAD_MS) as u64;
        outside.world.answer_late(Some(late_ms));
        self.trace.absorb(&("a destination slow", late_ms));
    }

    /// Whether the bucket fails this node's request handler listings now.
    pub(super) fn listings_failing_on(&self, node: u64) -> bool {
        self.listings_failing
            .get(&node)
            .is_some_and(|until_ms| self.cluster.elapsed_ms() < *until_ms)
    }

    /// The next kind of partition: every kind in turn, in the seed's order, so that a run with few partitions does not
    /// miss one.
    fn next_cut_shape(&mut self) -> CutShape {
        if self.cut_shapes_left.is_empty() {
            self.cut_shapes_left.clone_from(&self.options.cut_shapes);
        }
        let at = self.fault.choose(self.cut_shapes_left.len());
        self.cut_shapes_left.remove(at)
    }

    fn heal(&mut self) {
        if let Some(cut) = self.partition.take() {
            self.trace.absorb(&("healed", &cut.side));
            self.pinging_again.extend(cut.stalled);
            self.sustained.partitions_healed += 1;
            let held_ms = self.cluster.elapsed_ms().saturating_sub(cut.from_ms);
            if held_ms > self.cluster.timing().lease_ms {
                self.sustained.partitions_past_a_lease += 1;
            }
        }
    }

    /// A written schedule cuts one node off from opening a connection to another, `(from, to)`, from now until
    /// `until_ms` on the run's clock, as a partition cuts a side off until its time is up, in one direction: what any
    /// life of `from` would send `to` waits on its open, and its own timers give up on each, while its connections to
    /// every other node, and `to`'s connections to it, stay open. A fault the schedule places, as a pause is: the seed's
    /// own faults go on all the while, and the faults' end (`Sim::quiet`) waits it out as it waits out a partition, so
    /// one still on as the faults stop heals inside the quiet phase, which draws no fault.
    pub fn cut_connections(&mut self, (from, to): (u64, u64), until_ms: u64) {
        self.trace.absorb(&("connections cut", from, to, until_ms));
        self.outbound_cut = Some(((from, to), until_ms));
    }

    /// A written schedule holds this node's turns at its apps' pointers from now for one ask's whole wait on the run's
    /// clock (`ASK_HEARD_WITHIN_MS`), as serve's one thread that keeps them is held while a turn's ask of an app's control
    /// actor waits out its time unheard (`keep_the_pointers`, each ask waited out before the next work): a turn already
    /// under way ends as it would, and no next one begins, so what the node is told to adopt meanwhile waits, while its
    /// handlers run on and every other node turns as ever. It is that long, as a turn waits out one ask at a time. A
    /// fault the schedule places, as a cut is: the seed's own faults go on all the while, and the faults' end
    /// (`Sim::quiet`) waits it out.
    pub fn hold_pointer_turns(&mut self, node: u64) {
        let until_ms = self.cluster.elapsed_ms().saturating_add(super::ASK_HEARD_WITHIN_MS);
        self.trace.absorb(&("pointer turns held", node, until_ms));
        self.turns_held = Some((node, until_ms));
    }

    /// A written schedule makes every request to the store slow, as R2 was from a production node (1 December 2026: 83 to 257 ms,
    /// 120 at the median). Each request a node's parts send, loads, owner records, listings and commits alike, waits out
    /// a trip drawn from the seed before it is answered (`Cluster::make_every_store_request_slow`). Each read a node's
    /// pointer reader makes costs a trip of `STORE_REQUEST_LEAST_MS` and up to `STORE_REQUEST_SPREAD_MS` more, and one
    /// more for each request its node already has out, which it waits behind, as on a production node a look's reads waited behind
    /// the node's loads and a turn of them took 150 s. It lasts the run, as the store it stands for does.
    pub fn slow_store_requests(&mut self) {
        self.trace.absorb(&("store requests slow", self.seed));
        self.slow_requests = Some(super::Schedule::stream(self.seed, "slow store requests"));
        self.cluster.make_every_store_request_slow(self.seed);
    }

    /// From here on each node's turns at its pointers say what they do, on the run's clock, for
    /// [`Self::pointer_turns_said`] to hand over: where a deploy's time to serve went.
    pub fn log_pointer_turns(&mut self) {
        self.pointer_log = Some(Vec::new());
    }

    /// What the nodes' turns said since this was last asked.
    pub fn pointer_turns_said(&mut self) -> Vec<String> {
        self.pointer_log.as_mut().map(core::mem::take).unwrap_or_default()
    }

    pub(super) fn log_pointers(&mut self, node: u64, line: impl FnOnce() -> String) {
        let at_ms = self.cluster.elapsed_ms();
        if let Some(log) = &mut self.pointer_log {
            log.push(format!("{at_ms} node {node}: {}", line()));
        }
    }

    /// What this many store trips cost on the run's clock: nothing until a written schedule makes requests slow.
    pub(super) fn store_trips_ms(&mut self, trips: u64) -> u64 {
        let Some(slow) = self.slow_requests.as_mut() else {
            return 0;
        };
        let mut ms: u64 = 0;
        for _ in 0..trips {
            let drawn = slow.choose(STORE_REQUEST_SPREAD_MS.saturating_add(1)) as u64;
            ms = ms.saturating_add(STORE_REQUEST_LEAST_MS.saturating_add(drawn));
        }
        ms
    }

    /// A written schedule keeps this node's present life's uploads whose keys start with `prefix` and end with `suffix` (an
    /// empty one ends every key) on their way, as a process that
    /// dies leaves an upload on the wire: the scheduler takes none of them, and loses, drops or times out none, until the
    /// schedule lands one itself (`Step::Apply`) or lets them go (`Sim::let_uploads_go`). A later life's are no part of
    /// it. Returns the life it holds, by node and boot, or none for a node not up.
    pub fn hold_uploads(&mut self, node: u64, (prefix, suffix): (&str, &str)) -> Option<(u64, u64)> {
        let process = self.cluster.engine(node).map(|engine| engine.node().process())?;
        self.trace.absorb(&("uploads held", node, process.boot, prefix, suffix));
        self.uploads_held.push((process, prefix.to_owned(), suffix.to_owned()));
        Some((process.node, process.boot))
    }

    /// The uploads of this life, by node and boot, that `hold_uploads` held go on as any others do.
    pub fn let_uploads_go(&mut self, (node, boot): (u64, u64)) {
        self.trace.absorb(&("uploads let go", node, boot));
        self.uploads_held
            .retain(|(process, ..)| (process.node, process.boot) != (node, boot));
    }

    /// Whether this request is an upload a written schedule keeps on its way.
    fn upload_held(&self, id: IoId) -> bool {
        let held = |key: &str| {
            let mut held = self.uploads_held.iter();
            held.any(|(process, prefix, suffix)| {
                id.process() == *process && key.starts_with(prefix.as_str()) && key.ends_with(suffix.as_str())
            })
        };
        !self.uploads_held.is_empty()
            && self
                .cluster
                .operations()
                .any(|(of, op, _)| of == id && matches!(op, Operation::Put { key, .. } if held(key)))
    }

    /// Whether a written schedule holds this node's turns at its apps' pointers now.
    pub(super) fn turns_held_on(&self, node: u64) -> bool {
        self.turns_held
            .is_some_and(|(held, until_ms)| held == node && self.cluster.elapsed_ms() < until_ms)
    }

    /// The nodes a written schedule's cut keeps one from opening a connection to the other now, if one does, and when on
    /// the run's clock it ends.
    pub(super) fn cut_now(&self) -> Option<((u64, u64), u64)> {
        self.outbound_cut
            .filter(|(_, until_ms)| self.cluster.elapsed_ms() < *until_ms)
    }

    /// This step would cross the partition in force, or open a connection a written schedule has cut.
    pub(super) fn crosses(&self, step: &Step) -> bool {
        if let Step::Apply(id) | Step::Deliver(id) | Step::Lose(id) | Step::Drop(id) | Step::Timeout(id) = step
            && self.upload_held(*id)
        {
            return true;
        }
        if let (Some((cut, _)), Step::NetOpen(from, to) | Step::NetRefuseOpen(from, to)) = (self.cut_now(), step)
            && (*from, *to) == cut
        {
            return true;
        }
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
            // Across a cut, a sender hears nothing of a death until keepalive has run out.
            Step::NetBreak(from, to) => {
                cut.cuts(*from, *to) && !net.stall_ended((*from, *to), self.cluster.mono_ms(*from))
            }
            _ => false,
        }
    }

    /// What may happen of these, counting what a partition keeps from a process that booted inside it.
    pub(super) fn hold_back(&mut self, mut steps: Vec<Step>) -> Vec<Step> {
        let late = steps
            .iter()
            .filter(|step| self.crosses(step) && self.of_a_later_boot(step));
        self.sustained.held_after_boot += late.count() as u64;
        steps.retain(|step| !self.crosses(step) && !self.held_for_its_drop(step));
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
        match options.plant {
            Some(Plant::FaultsOffOnceANodeDied) => self.deaths > 0,
            Some(Plant::LastingFaultsOffWhileANodeIsDown) => options.nodes.iter().any(down),
            _ => false,
        }
    }

    /// What the faults that last need done before anything else: ending, and pings stopping.
    pub(super) fn sustained_step(&mut self) -> Option<Step> {
        let off = self.sustained_off();
        let now_ms = self.cluster.elapsed_ms();
        if self.partition.as_ref().is_some_and(|cut| off || now_ms >= cut.until_ms) {
            self.heal();
        }
        self.listings_failing.retain(|_, until_ms| !off && now_ms < *until_ms);
        if let Some(outside) = &self.options.outside
            && off
            && outside.world.answers_late()
        {
            outside.world.answer_late(None);
        }
        let freed = self.full.iter().find(|(_, until_ms)| off || now_ms >= **until_ms);
        if let Some((node, _)) = freed {
            return Some(Step::FillDisk(*node, None));
        }
        if let Some(actor) = self.to_load.pop() {
            let others = self.admitting();
            if !others.is_empty() {
                return Some(Step::Load(others[self.fault.choose(others.len())], actor));
            }
        }
        // Across a cut that has healed, pings are answered again, unless keepalive already gave up.
        while let Some(link) = self.pinging_again.pop_first() {
            let (net, mono_ms) = (&self.cluster.net, self.cluster.mono_ms(link.0));
            if net.peer_of(link).is_some() && !net.stall_ended(link, mono_ms) {
                return Some(Step::NetAnswersAgain(link.0, link.1));
            }
        }
        let cut = self.partition.as_mut()?;
        while let Some((from, to)) = cut.to_stall.pop_first() {
            if self.cluster.net.peer_of((from, to)).is_some() && self.cluster.booted(from) {
                cut.stalled.insert((from, to));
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

    /// A stalled holder's lease has run out with a handler open. Whatever next reaches another node for
    /// that actor makes that node take it over, and the handler then finishes on a replaced holder, so
    /// have one come: another node loads the actor, as it would for a timer's wake.
    pub(super) fn note_overdue(&mut self) {
        let now_ms = self.cluster.elapsed_ms();
        let lease_ms = self.cluster.timing().lease_ms;
        let overdue: Vec<u64> = self
            .stalled_since
            .iter()
            .filter(|(_, since)| now_ms.saturating_sub(**since) > lease_ms)
            .map(|(node, _)| *node)
            .collect();
        for node in overdue {
            self.stalled_since.remove(&node);
            if let Some(engine) = self.cluster.engine(node) {
                let core = engine.execution();
                let open = |actor: &&str| core.view(actor).is_some_and(|view| view.run_open);
                self.to_load.extend(core.actors().filter(open).map(str::to_owned));
            }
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
                let refused_files = self.cluster.take_file_refusals(node);
                self.watch_refused(node, refused, refused_files);
                self.sustained.refused_writes += refused;
                if self.booted_full.contains(&node) {
                    self.sustained.refused_after_boot += refused;
                }
            }
        }
    }

    /// When the last of what lasts is due to end, on the run's clock. An answer lost to its asker lasts until that asker
    /// has waited as long as its ask says, on its node's own clock.
    pub(super) fn lasting_until(&self) -> u64 {
        let cut = self.partition.iter().map(|cut| cut.until_ms);
        let now_ms = self.cluster.elapsed_ms();
        // An ask whose handler a fault held past its asker's limit ends by that limit.
        let late = self
            .asks_out
            .iter()
            .filter(|(call, out)| self.asks_held.contains(call) && self.cluster.booted(out.node))
            .map(|(_, out)| out);
        let waits = late.map(|out| {
            let until = out.asked_at_ms.saturating_add(super::ASK_HEARD_WITHIN_MS);
            now_ms.saturating_add(until.saturating_sub(self.cluster.mono_ms(out.node)))
        });
        // A written schedule's cut lasts until its time on the run's clock, as a partition does.
        let placed = self.outbound_cut.map(|(_, until_ms)| until_ms);
        let held = self.turns_held.map(|(_, until_ms)| until_ms);
        cut.chain(self.full.values().copied())
            .chain(self.listings_failing.values().copied())
            .chain(waits)
            .chain(placed)
            .chain(held)
            .max()
            .unwrap_or(0)
    }

    pub(super) fn open_windows(&self) -> Vec<Window> {
        let open = [
            (Window::Recovery, !self.recovering_nodes().is_empty()),
            (Window::Install, self.installing),
            (Window::RollingUpgrade, self.roll.is_some()),
        ];
        open.into_iter()
            .filter(|(_, on)| *on)
            .map(|(window, _)| window)
            .collect()
    }
}
