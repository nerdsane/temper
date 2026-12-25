//! The conditions S-LOG-06's kit asks the same answers under, at the I/O boundary and nowhere else:
//! a read that comes back torn, a disk with no room, a slow store and a slow network.
//!
//! A seed's schedule holds an upload back until its price has passed on the run's clock. A scripted
//! stretch that moves work along with no time passing still gets it done, and the clock pays what is
//! owed at its next moves, each at most twice its length, so that a node's timers stay in step with it.
use super::{Cluster, IoId, Outcome, Schedule, Step};
use crate::exec::SimActor;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use temperd_ownership::Lease;
use temperd_ownership::store::{Operation, Response};

/// What a commit's trip to a slow store costs, on the run's clock.
const STORE_TRIP_MS: (u64, u64) = (170, 300);
/// What any request's trip to a store as slow as R2 under load costs, on the run's clock: one R2 request from a production node
/// took 83 to 257 ms, 120 ms at the median (temper-v2-factory's measure, 1 December; v2's own patch).
const ANY_TRIP_MS: (u64, u64) = (83, 257);
/// What a frame or an answer costs on a slow network. A healthy one costs nothing here.
const FRAME_MS: (u64, u64) = (40, 240);

/// With the seam on, a wall clock stays within this share of a lease of the run's clock.
const SKEWS_IN_A_LEASE: u64 = 6;

/// How often each condition has bitten, and what a run's store trips cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bitten {
    pub torn_reads: u64,
    pub refused_writes: u64,
    pub slow_frames: u64,
    pub store_trips_ms: Option<(u64, u64)>,
}

/// The conditions a run is under.
#[derive(Debug, Default)]
pub(super) struct Conditions {
    slow_store: Option<Schedule>,
    /// Every request to the store, of any kind, from any of a node's parts, costs `ANY_TRIP_MS`, and waits that long.
    every_request: Option<Schedule>,
    /// How many requests have reached the store since every one was slow.
    slow_trips: u64,
    slow_network: Option<Schedule>,
    /// Reads of the bucket that came back torn.
    torn_reads: u64,
    slow_frames: u64,
    store_trips_ms: Option<(u64, u64)>,
    /// When each disk filled for a while has room again, on the run's clock.
    filled_until: BTreeMap<u64, u64>,
    /// Simulated time a slow trip cost that has not passed yet.
    owed_ms: u64,
}

fn drawn(rng: &mut Schedule, (least, most): (u64, u64)) -> u64 {
    let span = usize::try_from(most - least + 1).unwrap_or(1);
    least + rng.choose(span) as u64
}

impl<A: SimActor> Cluster<A> {
    /// Time passes everywhere, as `Step::Advance` says. A disk filled for a while may have room again.
    pub(super) fn advance(&mut self, ms: u64) {
        let paid = self.conditions.owed_ms.min(ms);
        self.conditions.owed_ms -= paid;
        let ms = ms + paid;
        self.wall = self.wall.saturating_add(ms);
        for h in self.nodes.values() {
            h.clock.wall_ms.fetch_add(ms, Ordering::Relaxed);
            if !h.paused {
                h.clock.mono_ms.fetch_add(ms, Ordering::Relaxed);
            }
        }
        let wall = self.wall;
        let freed: Vec<u64> = self
            .conditions
            .filled_until
            .iter()
            .filter(|(_, until)| **until <= wall)
            .map(|(node, _)| *node)
            .collect();
        for node in freed {
            self.conditions.filled_until.remove(&node);
            if let Some(disk) = self.disks.get(&node) {
                disk.set_full(false);
            }
        }
    }
    /// From now on each commit's trip to the store costs 170 to 300 ms, drawn from this seed.
    pub(super) fn make_store_slow(&mut self, seed: u64) {
        self.conditions.slow_store = Some(Schedule::stream(seed, "slow store"));
    }
    /// From now on each frame costs far more simulated time than a healthy network's.
    pub(super) fn make_network_slow(&mut self, seed: u64) {
        self.conditions.slow_network = Some(Schedule::stream(seed, "slow network"));
    }
    /// From now on every request to the store costs 83 to 257 ms, drawn from this seed: loads, owner records, listings,
    /// commits and every other, as R2 was on a production node. A scheduler that keeps work at the store's pace holds each until
    /// its price has passed ([`Self::waits_for_the_store`], [`Self::store_waits`]).
    pub fn make_every_store_request_slow(&mut self, seed: u64) {
        self.conditions.every_request = Some(Schedule::stream(seed, "every store request slow"));
    }
    /// How many requests have reached the store, each after its slow trip, since every request was slow.
    #[must_use]
    pub fn slow_trips(&self) -> u64 {
        self.conditions.slow_trips
    }
    /// Whether every request to the store is slow ([`Self::make_every_store_request_slow`]).
    #[must_use]
    pub fn every_store_request_is_slow(&self) -> bool {
        self.conditions.every_request.is_some()
    }
    /// Each request on its way to the store whose price has not passed: its node, and how much longer it waits on the
    /// run's clock.
    #[must_use]
    pub fn store_waits(&self) -> Vec<(u64, u64)> {
        self.io
            .iter()
            .filter(|(_, f)| f.result.is_none())
            .filter_map(|(id, f)| {
                let left = f
                    .sent_wall
                    .saturating_add(f.store_price)
                    .checked_sub(self.wall)?;
                (left > 0).then_some((id.process().node, left))
            })
            .collect()
    }
    /// What this request's trip to the store costs: any request's when every one is slow, else a commit's file's.
    pub(super) fn store_price(&mut self, id: IoId, op: &Operation) -> u64 {
        if let Some(rng) = self.conditions.every_request.as_mut() {
            return drawn(rng, ANY_TRIP_MS);
        }
        if !matches!((id, op), (IoId::Storage(_), Operation::Put { .. })) {
            return 0;
        }
        self.conditions
            .slow_store
            .as_mut()
            .map_or(0, |rng| drawn(rng, STORE_TRIP_MS))
    }
    /// This step is an upload whose price has not passed on the run's clock.
    #[must_use]
    pub fn waits_for_the_store(&self, step: &Step) -> bool {
        let Step::Apply(id) = step else {
            return false;
        };
        self.io
            .get(id)
            .is_some_and(|f| f.result.is_none() && self.wall < f.sent_wall + f.store_price)
    }
    /// A commit's file reaches the store. What is left of its price is owed, and what it took is noted.
    pub(super) fn pay_for_store(&mut self, id: IoId) {
        let Some(flight) = self.io.get(&id) else {
            return;
        };
        let priced = self.conditions.every_request.is_some();
        if !priced && !matches!((id, &flight.op), (IoId::Storage(_), Operation::Put { .. })) {
            return;
        }
        if priced {
            self.conditions.slow_trips = self.conditions.slow_trips.saturating_add(1);
        }
        let took = self.wall.saturating_sub(flight.sent_wall);
        let price = flight.store_price;
        self.conditions.owed_ms += price.saturating_sub(took);
        let trip = took.max(price);
        self.conditions.store_trips_ms = Some(match self.conditions.store_trips_ms {
            Some((fastest, slowest)) => (fastest.min(trip), slowest.max(trip)),
            None => (trip, trip),
        });
    }
    /// A frame or an answer crosses the network.
    pub(super) fn pay_for_network(&mut self) {
        if let Some(rng) = self.conditions.slow_network.as_mut() {
            self.conditions.owed_ms += drawn(rng, FRAME_MS);
            self.conditions.slow_frames += 1;
        }
    }
    /// This node's disk has no room, until this time on the run's clock if it says one.
    pub(super) fn fill_disk(&mut self, node: u64, for_ms: Option<u64>) -> Result<(), String> {
        self.disks
            .get(&node)
            .ok_or("node never booted")?
            .set_full(true);
        match for_ms {
            Some(ms) => {
                self.conditions
                    .filled_until
                    .insert(node, self.wall.saturating_add(ms));
            }
            None => {
                self.conditions.filled_until.remove(&node);
            }
        }
        Ok(())
    }
    /// This node's disk has room again, whatever filled it: what `Step::NoRoom` took and what
    /// `Step::FillDisk` left it. One step that says a disk has room means that alone (DST finding 96: a
    /// scenario that filled with one and freed with the other kept every disk full).
    pub(super) fn free_disk(&mut self, node: u64) -> Result<(), String> {
        self.conditions.filled_until.remove(&node);
        let disk = self.disks.get(&node).ok_or("node never booted")?;
        disk.set_full(false);
        disk.fill(None);
        Ok(())
    }
    /// One piece of disk work, whose reads fail part way through while it runs.
    pub(super) fn run_job_tearing_reads(&mut self, node: u64, work: u64) -> Result<(), String> {
        let disk = self.disks.get(&node).ok_or("node never booted")?.clone();
        disk.tear_reads(true);
        let ran = self.run_job(node, work);
        disk.tear_reads(false);
        ran
    }
    /// A read of the bucket reaches its process with only the first part of what it holds.
    pub(super) fn deliver_torn(&mut self, id: IoId) -> Result<(), String> {
        let f = self.io.get_mut(&id).ok_or("unknown request")?;
        let Some(Response::Found { bytes, .. }) = &mut f.result else {
            return Err("only a read that found something can come back torn".into());
        };
        bytes.truncate(bytes.len() / 2);
        self.conditions.torn_reads += 1;
        self.deliver(id, Outcome::Delivered)
    }
    /// These operations reach the bucket from outside any node, as a tool with access to it does.
    pub(super) fn run_outside(&mut self, operations: &[Operation]) -> Result<(), String> {
        for op in operations {
            match self.bucket.execute(op) {
                Response::Stored { .. } => {
                    self.landed_at.insert(op.key().to_owned(), self.trace.len());
                    self.landed_ms.insert(op.key().to_owned(), self.wall);
                }
                other => return Err(format!("{} from outside: {other:?}", op.key())),
            }
        }
        Ok(())
    }

    // ---- What a schedule can look at ----

    /// Every read of the bucket that can come back torn now.
    #[must_use]
    pub fn tear_steps(&self) -> Vec<Step> {
        self.io
            .iter()
            .filter(|(id, _)| self.deliverable(**id))
            .filter(|(_, f)| {
                matches!(&f.result, Some(Response::Found { bytes, .. }) if !bytes.is_empty())
            })
            .map(|(id, _)| Step::TearRead(*id))
            .collect()
    }
    /// Every piece of disk work on a node up, whose reads can come back torn now.
    #[must_use]
    pub fn tear_disk_steps(&self) -> Vec<Step> {
        self.nodes
            .iter()
            .filter(|(_, h)| !h.paused)
            .flat_map(|(n, h)| {
                h.exec
                    .job_ids()
                    .map(|work| Step::TearDiskWork(*n, work))
                    .collect::<Vec<_>>()
            })
            .collect()
    }
    /// Whether some disk has been filled for a while and has no room yet.
    #[must_use]
    pub fn a_disk_is_filled_for_a_while(&self) -> bool {
        !self.conditions.filled_until.is_empty()
    }
    /// Whether this node runs a process that has not stopped for good.
    #[must_use]
    pub fn up(&self, node: u64) -> bool {
        self.nodes
            .get(&node)
            .is_some_and(|h| !h.node.ownership().has_stopped())
    }
    /// How far from the run's clock a node's wall clock may be, if the run states it: far enough for a
    /// wrong clock to matter, and short of making a healthy node's lease look lapsed to another.
    pub(super) fn skew_limit_ms(&self) -> Option<u64> {
        self.exec_tuning
            .filter(|tuning| tuning.seam)
            .map(|_| self.config.timing.lease_ms / SKEWS_IN_A_LEASE)
    }
    /// This process can take a request and see it through: its lease stands, and its disk has room.
    #[must_use]
    pub fn can_serve(&self, node: u64) -> bool {
        self.nodes.get(&node).is_some_and(|h| {
            h.node.ownership().lease_state(h.now()) == temperd_ownership::LeaseState::Held
        }) && !self.conditions.filled_until.contains_key(&node)
            && !self.disks.get(&node).is_some_and(|disk| disk.is_filled())
    }
    /// How often each condition has bitten.
    #[must_use]
    pub fn bitten(&self) -> Bitten {
        let disks = self.disks.values();
        let (mut torn, mut refused) = (self.conditions.torn_reads, 0);
        for disk in disks {
            torn += disk.torn_reads();
            refused += disk.refused_writes();
        }
        Bitten {
            torn_reads: torn,
            refused_writes: refused,
            slow_frames: self.conditions.slow_frames,
            store_trips_ms: self.conditions.store_trips_ms,
        }
    }
    /// How many reads this node's disk has served since it booted.
    #[must_use]
    pub fn disk_reads(&self, node: u64) -> u64 {
        match (self.disks.get(&node), self.nodes.get(&node)) {
            (Some(disk), Some(h)) => disk.reads().saturating_sub(h.disk_reads_at_boot),
            _ => 0,
        }
    }
    /// Each node's lease record, as the bucket holds it now.
    #[must_use]
    pub fn leases(&self) -> Vec<Lease> {
        self.bucket
            .under("nodes/")
            .filter_map(|(_, bytes)| serde_json::from_slice(bytes).ok())
            .collect()
    }
    /// Whether the bucket holds this object now.
    #[must_use]
    pub fn holds_object(&self, key: &str) -> bool {
        self.bucket.under(key).any(|(found, _)| found == key)
    }
    /// One page of a list, read on this node. `None` while a handler has the database open or the
    /// database is not here.
    pub fn read_page(
        &self,
        node: u64,
        actor: &str,
        prefix: &[u8],
        start: &[u8],
        limit: usize,
    ) -> Result<Option<temperd_storage::db::Page>, String> {
        let Some(h) = self.nodes.get(&node) else {
            return Ok(None);
        };
        if !h.local.has(actor) || h.local.in_handler(actor) {
            return Ok(None);
        }
        let slot = h.local.slot(actor)?;
        Ok(Some(
            slot.call(true, |txn| txn.list_page(prefix, start, limit))?,
        ))
    }
    /// This node's clocks now.
    #[must_use]
    pub fn now_on(&self, node: u64) -> Option<temperd_ownership::Now> {
        self.nodes.get(&node).map(super::Host::now)
    }
}
