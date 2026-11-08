//! What the scenarios for the rest of C-09's list share: the seed's workload, the rules that hold on
//! every transition whatever the faults are, and what a look over a few seeds found.
use crate::Ending;
use crate::sample::{Sample, ids, request, request_id};
use crate::workload::{Writes, folded, run_seed};
use std::collections::{BTreeMap, BTreeSet};
use temper_sim::{Event, FaultKind, NodeView, Options, Request, Scenario, Schedule, Step, Sustained, Window, World};

/// A failure a caller hears in SQLite's own words, which nothing in the simulator says.
const SQLITE_FULL: &str = "database or disk is full";
/// Far above any write a run's workload makes, so an install's rows are its own.
const FIRST_INSTALL: u64 = 1_000_000;
/// What the real code does on its own when a partition goes silent, by the names the runtime knows.
pub const WHAT_SILENCE_REACHES: [&str; 5] = [
    "storage: request timed out",
    "ownership: lease expired at a timer",
    "messaging: open ran past its limit",
    "a peer stopped answering pings",
    "a connection broke",
];
const UPLOAD_RETRIED: &str = "failed upload retried";

/// A run's workload and its checks. An install here is one write standing in for the real thing, so
/// the seam has a user until the install unit lands: it shows only that faults land while one runs.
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
    /// Restores that had an answered write to look for.
    pub restores_checked: u64,
    /// Those on a node that came back on a blank disk.
    pub blank_restores: u64,
    /// Those after a node left for good.
    pub restores_after_gone: u64,
    pub not_answered: u64,
    pub disk_full_heard: u64,
    pub upgraded: BTreeSet<u64>,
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
            restores_checked: 0,
            blank_restores: 0,
            restores_after_gone: 0,
            not_answered: 0,
            disk_full_heard: 0,
            upgraded: BTreeSet::new(),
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
        let owed = self.answered.get(actor).into_iter().flatten();
        let mut any = false;
        for (id, answered_in) in owed.filter(|(_, answered_in)| *answered_in < &epoch) {
            any = true;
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
        }
        Ok(())
    }
}

impl Scenario for Rules {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let request = self.writes.next(rng)?;
        Some(Request {
            actor: format!("{}{}", request.actor, rng.choose(self.actors_each)),
            ..request
        })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished {
                node,
                actor,
                epoch,
                body,
            } => {
                self.unread.insert((*node, actor.clone()));
                if let Some(body) = body.as_ref().filter(|body| body.starts_with(b"add"))
                    && let Some(id) = request_id(body)
                {
                    self.committed.insert((actor.clone(), id), *epoch);
                }
            }
            Event::Answered { actor, body, .. } => {
                if body.starts_with(b"add")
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
                self.not_answered += 1;
                self.disk_full_heard += u64::from(error.contains(SQLITE_FULL));
                if self.install.as_ref() == Some(body) {
                    self.install = None;
                }
            }
            Event::Restored { node, actor, epoch } => {
                self.unread.insert((*node, actor.clone()));
                self.restored(*node, actor, *epoch, world)?;
            }
            Event::NodeLost { node, returns } => {
                if *returns {
                    self.blank.insert(*node);
                } else {
                    self.gone.insert(*node);
                }
            }
            Event::Upgraded { node, .. } => {
                self.upgraded.insert(*node);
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
            let (Some(rows), Some(pairs)) = (node.rows(&actor, b"row/")?, node.rows(&actor, b"pair/")?) else {
                continue;
            };
            if ids(&rows) != ids(&pairs) {
                return Err(format!(
                    "{actor} on node {id} holds half a commit: rows {:?} and pairs {:?}",
                    ids(&rows),
                    ids(&pairs)
                ));
            }
            self.unread.remove(&(id, actor));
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
    /// Steps that hand the code under test a failure on the spot, none of which a partition may need.
    pub plain_errors: usize,
    /// Paths of the real code some run here reached, of those these scenarios ask about.
    pub reached: BTreeSet<&'static str>,
    pub restores_checked: u64,
    pub blank_restores: u64,
    pub restores_after_gone: u64,
    pub not_answered: u64,
    pub disk_full_heard: u64,
    pub upgraded: BTreeSet<u64>,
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
        }
        seen.plain_errors += sim.took(|step| {
            matches!(
                step,
                Step::Drop(_) | Step::Lose(_) | Step::Timeout(_) | Step::NetRefuseOpen(..)
            )
        });
        let asked = WHAT_SILENCE_REACHES.into_iter().chain([UPLOAD_RETRIED]);
        seen.reached.extend(asked.filter(|path| sim.reached(path)));
        seen.answered += rules.answered.values().map(|writes| writes.len() as u64).sum::<u64>();
        seen.restores_checked += rules.restores_checked;
        seen.blank_restores += rules.blank_restores;
        seen.restores_after_gone += rules.restores_after_gone;
        seen.not_answered += rules.not_answered;
        seen.disk_full_heard += rules.disk_full_heard;
        seen.upgraded.extend(rules.upgraded.iter().copied());
    }
    Ok(seen)
}
