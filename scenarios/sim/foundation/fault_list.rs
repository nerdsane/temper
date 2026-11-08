//! What the scenarios for the rest of C-09's list share: the seed's workload, the rules that hold on
//! every transition whatever the faults are, and what a look over a few seeds found.
use crate::Ending;
use crate::sample::{DOOMED_ACTOR, DOOMED_TIMER, Sample, ids, request, request_id};
use crate::workload::{Writes, folded, run_seed};
use std::collections::{BTreeMap, BTreeSet};
use temper_sim::{
    CutSeen, CutShape, Event, FaultKind, FullSeen, InstallSeen, NodeView, Options, Request, RollSeen, Scenario,
    Schedule, Step, Sustained, Window, World,
};

/// A failure a caller hears in SQLite's own words, which nothing in the simulator says.
const SQLITE_FULL: &str = "database or disk is full";
/// Far above any write a run's workload makes, so an install's rows are its own.
const FIRST_INSTALL: u64 = 1_000_000;
/// Whether a kind of partition can make the real code do something.
pub type BehindShape = fn(CutShape) -> bool;
/// What the real code does on its own when a partition goes silent, by the names the runtime knows,
/// and which kind of partition makes it. Each is looked for behind a partition of that kind, not
/// anywhere in the run.
pub const WHAT_SILENCE_REACHES: [(&str, BehindShape); 5] = [
    ("storage: request timed out", CutShape::cuts_bucket),
    ("ownership: lease expired at a timer", CutShape::cuts_bucket),
    ("messaging: open ran past its limit", CutShape::cuts_peers),
    ("a peer stopped answering pings", CutShape::cuts_peers),
    ("a connection broke", CutShape::cuts_peers),
];
const UPLOAD_RETRIED: &str = "failed upload retried";
/// The real code found, at a reply's ownership check, that its holder had been replaced.
const CHECK_FENCED: &str = "ownership: check fenced the activation";
/// A write of the workload is drawn out of this many: two relays, two timers and one that fails, and
/// the rest plain writes.
const KINDS_OF_WRITE: usize = 16;
/// The latest a timer of the workload is due, against a run of a few simulated minutes.
const LATEST_TIMER_MS: usize = 30_000;

/// A run's workload and its checks. An install here is one write standing in for the real thing, so
/// the seam has a user until the install unit lands: it shows that faults land while a real request
/// runs, and nothing about what an install does.
///
/// These hold on every transition, under whatever faults the run has, and any that breaks ends the run:
/// - a restore holds every write answered before its epoch, and nothing no handler ran;
/// - a commit is all or nothing, and nothing a failed handler wrote, set or sent ever shows;
/// - a timer runs only if a commit set it;
/// - an actor has one holder at each epoch, and never one the bucket's owner record has not named, and
///   that record never goes back;
/// - no caller gets a reply that only a replaced holder finished, and no target a message that only a
///   replaced holder sent, unless a restore holds its write. Beside these, the harness's audit fails a
///   run where a reply leaves on a check whose read did not name its holder.
#[derive(Debug)]
pub struct Rules {
    writes: Writes,
    /// So many actors for each the workload names. More of them means a node that has just restarted
    /// soon claims one. Fewer means each sees more restores with answered writes to look for.
    actors_each: usize,
    /// The epoch each write committed under, by actor and write.
    committed: BTreeMap<(String, u64), u64>,
    /// What reached a caller, by actor: each write and that epoch.
    answered: BTreeMap<String, BTreeMap<u64, u64>>,
    /// Nodes that came back on a blank disk.
    blank: BTreeSet<u64>,
    gone: BTreeSet<u64>,
    /// Actors with a commit or a restore on this node since a check last read them.
    unread: BTreeSet<(u64, String)>,
    next_install: u64,
    install: Option<Vec<u8>>,
    /// Runs that finished on the holder the bucket still named, by actor and body. A reply needs one.
    finished_current: BTreeSet<(String, Vec<u8>)>,
    /// Writes each actor's restores have held, which may send what a replaced holder could not.
    restored_rows: BTreeSet<(String, u64)>,
    /// Which actor ran each relay, and its body, by its write. Read from the run, because the simulator
    /// can send a request to another actor than the one it was drawn for.
    relays: BTreeMap<u64, (String, Vec<u8>)>,
    /// Requests that always fail. Nothing they wrote may ever show.
    failing: BTreeSet<u64>,
    /// What a handler has started on, by actor and write. A restore holds nothing else.
    started: BTreeSet<(String, u64)>,
    /// Timers the workload set.
    timers: BTreeSet<String>,
    /// The epoch the bucket last named for each actor seen.
    owners: BTreeMap<String, u64>,
    /// Who held each actor at each epoch.
    holders: BTreeMap<(String, u64), u64>,
    /// Actors whose holder was lost with answered writes, which a restore has not yet looked for.
    orphaned: BTreeSet<String>,
    /// Restores that had an answered write to look for.
    pub restores_checked: u64,
    /// Those on a node that came back on a blank disk.
    pub blank_restores: u64,
    /// Those after a node left for good.
    pub restores_after_gone: u64,
    /// Those of an actor whose holder was lost, disk and all, with answered writes on it.
    pub orphans_restored: u64,
    /// Losses of a node that held an actor with answered writes.
    pub holders_lost: u64,
    /// Restores that looked for an install's answered write.
    pub install_writes_checked: u64,
    pub not_answered: u64,
    pub disk_full_heard: u64,
    /// Handlers that finished on a holder the bucket had replaced.
    pub replaced_runs: u64,
    /// Handlers that ran a relay's message at its target.
    pub relays_landed: u64,
    /// Timers whose run left a row.
    pub timers_fired: BTreeSet<String>,
    /// The nodes each roll of this run brought back, by the roll's version.
    pub upgraded: BTreeMap<u64, BTreeSet<u64>>,
}

impl Rules {
    pub fn new(actors_each: usize) -> Self {
        Self {
            writes: Writes::new(),
            actors_each,
            committed: BTreeMap::new(),
            answered: BTreeMap::new(),
            blank: BTreeSet::new(),
            gone: BTreeSet::new(),
            unread: BTreeSet::new(),
            next_install: FIRST_INSTALL,
            install: None,
            finished_current: BTreeSet::new(),
            restored_rows: BTreeSet::new(),
            relays: BTreeMap::new(),
            failing: BTreeSet::new(),
            started: BTreeSet::new(),
            timers: BTreeSet::new(),
            owners: BTreeMap::new(),
            holders: BTreeMap::new(),
            orphaned: BTreeSet::new(),
            restores_checked: 0,
            blank_restores: 0,
            restores_after_gone: 0,
            orphans_restored: 0,
            holders_lost: 0,
            install_writes_checked: 0,
            not_answered: 0,
            disk_full_heard: 0,
            replaced_runs: 0,
            relays_landed: 0,
            timers_fired: BTreeSet::new(),
            upgraded: BTreeMap::new(),
        }
    }
    fn restored(&mut self, node: u64, actor: &str, epoch: u64, world: &World<'_>) -> Result<(), String> {
        let Some(view) = world.nodes().into_iter().find(|n| n.id() == node) else {
            return Ok(());
        };
        let Some(rows) = view.rows(actor, b"row/")? else {
            return Ok(());
        };
        let held = ids(&rows);
        if let Some(id) = held.iter().find(|id| !self.started.contains(&(actor.to_owned(), **id))) {
            return Err(format!(
                "{actor} restored on node {node} with write {id}, which no handler ran"
            ));
        }
        self.restored_rows.extend(held.iter().map(|id| (actor.to_owned(), *id)));
        let owed = self.answered.get(actor).into_iter().flatten();
        let (mut any, mut install) = (false, false);
        for (id, answered_in) in owed.filter(|(_, answered_in)| *answered_in < &epoch) {
            any = true;
            install |= *id > FIRST_INSTALL;
            if !held.contains(id) {
                return Err(format!(
                    "{actor} restored on node {node} at epoch {epoch} without write {id}, answered in epoch {answered_in}"
                ));
            }
        }
        if any {
            self.restores_checked += 1;
            self.blank_restores += u64::from(self.blank.contains(&node));
            self.restores_after_gone += u64::from(!self.gone.is_empty());
            self.orphans_restored += u64::from(self.orphaned.remove(actor));
            self.install_writes_checked += u64::from(install);
        }
        Ok(())
    }
    /// One holder for each actor at each epoch, never one the bucket has not named.
    fn holder_seen(&mut self, node: u64, actor: &str, epoch: u64, world: &World<'_>) -> Result<(), String> {
        if let Some(other) = self.holders.insert((actor.to_owned(), epoch), node)
            && other != node
        {
            return Err(format!(
                "{actor} had two holders at epoch {epoch}: nodes {other} and {node}"
            ));
        }
        if world.owner_epoch(actor).is_none_or(|owner| owner < epoch) {
            return Err(format!(
                "{actor} ran at epoch {epoch} on node {node} ahead of the bucket's owner record"
            ));
        }
        self.owners.entry(actor.to_owned()).or_default();
        Ok(())
    }
    /// A body the workload drew, recording what checks must know of it.
    fn drawn(&mut self, id: u64, rng: &mut Schedule) -> Vec<u8> {
        match rng.choose(KINDS_OF_WRITE) {
            0 | 1 => {
                let to = format!("{}{}", ["a", "b", "c"][rng.choose(3)], rng.choose(self.actors_each));
                format!("relay {id} {to}").into_bytes()
            }
            2 | 3 => {
                let name = format!("t{id}");
                let due_ms = 500 + rng.choose(LATEST_TIMER_MS);
                self.timers.insert(name.clone());
                format!("timer {name} {due_ms} 2 {}", rng.choose(2)).into_bytes()
            }
            4 => {
                self.failing.insert(id);
                request("fail", id)
            }
            _ => request("add", id),
        }
    }
    /// What this actor's rows on this node say, where nothing may show that should not.
    fn read_rows(&mut self, node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let id = node.id();
        let (Some(rows), Some(pairs), Some(fired)) = (
            node.rows(actor, b"row/")?,
            node.rows(actor, b"pair/")?,
            node.rows(actor, b"fired/")?,
        ) else {
            return Ok(false);
        };
        if ids(&rows) != ids(&pairs) {
            return Err(format!(
                "{actor} on node {id} holds half a commit: rows {:?} and pairs {:?}",
                ids(&rows),
                ids(&pairs)
            ));
        }
        if let Some(failed) = ids(&rows).iter().find(|row| self.failing.contains(row)) {
            return Err(format!(
                "{actor} on node {id} shows write {failed}, whose handler failed"
            ));
        }
        for (key, _) in &fired {
            let name = String::from_utf8_lossy(key);
            let name = name.trim_start_matches("fired/");
            if name == DOOMED_TIMER || !self.timers.contains(name) {
                return Err(format!("{actor} on node {id} ran timer {name}, which no commit set"));
            }
            self.timers_fired.insert(name.to_owned());
        }
        Ok(true)
    }
}

impl Scenario for Rules {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let request = self.writes.next(rng)?;
        let actor = format!("{}{}", request.actor, rng.choose(self.actors_each));
        let body = match request_id(&request.body) {
            Some(id) if request.body.starts_with(b"add") => self.drawn(id, rng),
            _ => request.body,
        };
        Some(Request { actor, body })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Started {
                node,
                actor,
                epoch,
                body,
            } => {
                self.holder_seen(*node, actor, *epoch, world)?;
                if actor == DOOMED_ACTOR {
                    return Err("a message from a failed handler reached its target".to_owned());
                }
                self.started.extend(request_id(body).map(|id| (actor.clone(), id)));
                if body.starts_with(b"relay") {
                    self.relays
                        .extend(request_id(body).map(|id| (id, (actor.clone(), body.clone()))));
                }
                let relay = request_id(body).and_then(|id| self.relays.get(&id).map(|r| (id, r.clone())));
                if body.starts_with(b"add")
                    && let Some((id, (from, relay))) = relay
                    && *actor != from
                {
                    self.relays_landed += 1;
                    let sent_by_a_holder = self.finished_current.contains(&(from.clone(), relay));
                    if !sent_by_a_holder && !self.restored_rows.contains(&(from.clone(), id)) {
                        return Err(format!(
                            "relay {id}'s message reached {actor} though no current holder of {from} finished it and no restore holds it"
                        ));
                    }
                }
            }
            Event::Finished {
                node,
                actor,
                epoch,
                body,
                replaced,
            } => {
                self.holder_seen(*node, actor, *epoch, world)?;
                self.unread.insert((*node, actor.clone()));
                if let Some(body) = body {
                    if *replaced {
                        self.replaced_runs += 1;
                    } else {
                        self.finished_current.insert((actor.clone(), body.clone()));
                    }
                    if (body.starts_with(b"add") || body.starts_with(b"relay"))
                        && let Some(id) = request_id(body)
                    {
                        self.committed.insert((actor.clone(), id), *epoch);
                    }
                }
            }
            Event::Answered { actor, body, .. } => {
                if !self.finished_current.contains(&(actor.clone(), body.clone())) {
                    return Err(format!(
                        "a caller of {actor} got a reply to {:?}, which only a replaced holder finished",
                        String::from_utf8_lossy(body)
                    ));
                }
                if (body.starts_with(b"add") || body.starts_with(b"relay"))
                    && let Some(id) = request_id(body)
                    && let Some(epoch) = self.committed.get(&(actor.clone(), id))
                {
                    self.answered.entry(actor.clone()).or_default().insert(id, *epoch);
                }
                if self.install.as_ref() == Some(body) {
                    self.install = None;
                }
            }
            Event::NotAnswered { body, error, .. } => {
                self.not_answered += u64::from(!body.starts_with(b"fail"));
                self.disk_full_heard += u64::from(error.contains(SQLITE_FULL));
                if self.install.as_ref() == Some(body) {
                    self.install = None;
                }
            }
            Event::Restored { node, actor, epoch, .. } => {
                self.holder_seen(*node, actor, *epoch, world)?;
                self.unread.insert((*node, actor.clone()));
                self.restored(*node, actor, *epoch, world)?;
            }
            Event::NodeLost { node, returns, holding } => {
                if *returns {
                    self.blank.insert(*node);
                } else {
                    self.gone.insert(*node);
                }
                let owed = |actor: &&String| self.answered.get(*actor).is_some_and(|writes| !writes.is_empty());
                let orphans: Vec<String> = holding.iter().filter(owed).cloned().collect();
                self.holders_lost += u64::from(!orphans.is_empty());
                self.orphaned.extend(orphans);
            }
            Event::Upgraded { node, version } => {
                self.upgraded.entry(*version).or_default().insert(*node);
            }
            _ => {}
        }
        Ok(())
    }
    /// A commit is all or nothing, whatever a disk does to it. Committed rows change only at a commit
    /// or a restore, so each transition reads what those two have touched on this node.
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        let id = node.id();
        for actor in node.actors() {
            if !self.unread.contains(&(id, actor.clone())) {
                continue;
            }
            if self.read_rows(node, &actor)? {
                self.unread.remove(&(id, actor));
            }
        }
        Ok(())
    }
    /// The bucket's owner record never goes back.
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        for (actor, last) in &mut self.owners {
            if let Some(now) = world.owner_epoch(actor) {
                if now < *last {
                    return Err(format!("{actor}'s owner record went back from epoch {last} to {now}"));
                }
                *last = now;
            }
        }
        Ok(())
    }
    fn begin_install(&mut self, _: &mut Schedule) -> Option<Request> {
        self.next_install += 1;
        let body = request("add", self.next_install);
        self.install = Some(body.clone());
        Some(Request {
            actor: "a0".to_owned(),
            body,
        })
    }
    fn installing(&self, _: &World<'_>) -> bool {
        self.install.is_some()
    }
}

/// What a look over a few seeds found.
#[derive(Debug, Default)]
pub struct Look {
    pub hashes: Vec<String>,
    pub answered: u64,
    pub sustained: Sustained,
    pub fired: BTreeMap<FaultKind, u64>,
    pub during: BTreeMap<Window, BTreeMap<FaultKind, u64>>,
    /// The longest any lasting fault stayed on inside a window, of any run here.
    pub longest: BTreeMap<(Window, FaultKind), u64>,
    /// Steps that hand the code under test a failure on the spot, none of which a partition may need.
    pub plain_errors: usize,
    /// Paths of the real code some run here reached, of those these scenarios ask about.
    pub reached: BTreeSet<&'static str>,
    /// One record for each partition, full disk, roll, install and lost machine of every run here.
    pub cuts: Vec<CutSeen>,
    pub fulls: Vec<FullSeen>,
    pub rolls: Vec<RollSeen>,
    pub installs: Vec<InstallSeen>,
    pub restores_checked: u64,
    pub blank_restores: u64,
    pub restores_after_gone: u64,
    pub orphans_restored: u64,
    pub holders_lost: u64,
    pub install_writes_checked: u64,
    pub not_answered: u64,
    pub disk_full_heard: u64,
    pub replaced_runs: u64,
    pub relays_landed: u64,
    pub timers_fired: u64,
    /// The most nodes any one roll here brought back.
    pub most_upgraded: usize,
}

impl Look {
    pub fn trace(&self) -> String {
        folded(&self.hashes)
    }
    /// This look's ending under these checks.
    pub fn ending(&self, checked: Result<(), String>) -> Ending {
        match checked {
            Ok(()) => Ending::passed(self.trace()),
            Err(message) => Ending::failed(self.trace(), message),
        }
    }
    pub fn landed(&self, kind: FaultKind, window: Window) -> bool {
        self.during.get(&window).is_some_and(|fired| fired.contains_key(&kind))
    }
    pub fn fired(&self, kind: FaultKind) -> bool {
        self.fired.contains_key(&kind)
    }
    pub fn upload_retried(&self) -> bool {
        self.reached.contains(UPLOAD_RETRIED)
    }
    pub fn check_fenced(&self) -> bool {
        self.reached.contains(CHECK_FENCED)
    }
    pub fn longest_during(&self, window: Window, kind: FaultKind) -> u64 {
        self.longest.get(&(window, kind)).copied().unwrap_or(0)
    }
}

/// Run these seeds under these options. A rule broken on the way ends the scenario there.
pub fn look(seed: u64, seeds: u64, actors_each: usize, options: &Options) -> Result<Look, Ending> {
    let mut seen = Look::default();
    for s in seed..seed.saturating_add(seeds) {
        let mut rules = Rules::new(actors_each);
        let (sim, failure) = run_seed::<Sample>(s, options.clone(), &mut rules);
        seen.hashes.push(sim.trace_hash());
        if let Some(failure) = failure {
            let at = format!("seed {s} transition {}: {}", failure.transition, failure.message);
            return Err(Ending::failed(seen.trace(), at));
        }
        if let Err(message) = sim.self_check() {
            return Err(Ending::failed(seen.trace(), format!("seed {s}: {message}")));
        }
        seen.sustained.absorb(sim.sustained());
        for (kind, count) in sim.fired() {
            *seen.fired.entry(kind).or_default() += count;
        }
        for window in [Window::Recovery, Window::Install, Window::RollingUpgrade] {
            for (kind, count) in sim.fired_during(window) {
                *seen.during.entry(window).or_default().entry(kind).or_default() += count;
            }
            for kind in [FaultKind::Partition, FaultKind::DiskFull] {
                let longest = seen.longest.entry((window, kind)).or_default();
                *longest = (*longest).max(sim.longest_during(window, kind));
            }
        }
        let watch = sim.watch();
        seen.plain_errors += sim.took(|step| {
            matches!(
                step,
                Step::Drop(_) | Step::Lose(_) | Step::Timeout(_) | Step::NetRefuseOpen(..)
            )
        }) + watch.plain_breaks as usize;
        seen.cuts.extend(watch.cuts.iter().cloned());
        seen.fulls.extend(watch.fulls.iter().cloned());
        seen.rolls.extend(watch.rolls.iter().cloned());
        seen.installs.extend(watch.installs.iter().cloned());
        let asked = [UPLOAD_RETRIED, CHECK_FENCED].into_iter();
        seen.reached.extend(asked.filter(|path| sim.reached(path)));
        seen.answered += rules.answered.values().map(|writes| writes.len() as u64).sum::<u64>();
        seen.restores_checked += rules.restores_checked;
        seen.blank_restores += rules.blank_restores;
        seen.restores_after_gone += rules.restores_after_gone;
        seen.orphans_restored += rules.orphans_restored;
        seen.holders_lost += rules.holders_lost;
        seen.install_writes_checked += rules.install_writes_checked;
        seen.not_answered += rules.not_answered;
        seen.disk_full_heard += rules.disk_full_heard;
        seen.replaced_runs += rules.replaced_runs;
        seen.relays_landed += rules.relays_landed;
        seen.timers_fired += rules.timers_fired.len() as u64;
        let upgraded = rules.upgraded.values().map(BTreeSet::len);
        seen.most_upgraded = seen.most_upgraded.max(upgraded.max().unwrap_or(0));
    }
    Ok(seen)
}
