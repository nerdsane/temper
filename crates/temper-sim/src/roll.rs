//! A rolling upgrade from the seed, and an install's place in the schedule.
//!
//! A roll drains each node through the runtime's real shutdown, lets it exit once it holds nothing or
//! its grace is up, and waits for it to come back and take its lease, one node at a time. Faults stay
//! on throughout, and a node a fault kills on the way is simply back sooner.
//!
//! What stays open: every version is the same program. `Cluster` runs one kind of actor, so nothing
//! here can put an old and a new program side by side. That needs the upgrade unit, and `Event::Upgraded`
//! tells it when a node moves. An install is whatever the scenario's `begin_install` asks for.
use super::{Event, FaultKind, Scenario, Sim, Step};
use temper_kernel::ActorMachine;

/// One ordinary move in this many is the roll's, if it has one to make.
const ROLL_MOVE: usize = 25;
/// One ordinary move in this many begins an install, if the scenario wants one.
const INSTALL_MOVE: usize = 180;
/// How long a draining node may take before it is stopped anyway, at least and at most.
const LEAST_GRACE_MS: u64 = 5_000;
const MOST_GRACE_MS: u64 = 30_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Start,
    Draining {
        until_ms: u64,
    },
    /// It has died, and is on the new version when it boots.
    Down,
    /// It is on the new version, and has not taken its lease.
    Back,
}

/// One roll under way.
#[derive(Debug)]
pub(super) struct Roll {
    version: u64,
    left: Vec<u64>,
    at: Option<(u64, Stage)>,
}

impl<M: ActorMachine + Default + Send + 'static> Sim<M> {
    /// The seed picks the moment and the order.
    pub(super) fn begin_roll(&mut self) {
        if self.roll.is_some() {
            return;
        }
        let mut nodes = self.options.nodes.clone();
        let mut left = vec![];
        while !nodes.is_empty() {
            left.push(nodes.remove(self.fault.choose(nodes.len())));
        }
        self.next_version += 1;
        let roll = Roll {
            version: self.next_version,
            left,
            at: None,
        };
        self.trace.absorb(&roll);
        self.roll = Some(roll);
        self.fire(FaultKind::RollingUpgrade);
    }

    /// A move of the roll, or the start of an install, when the seed says so now.
    pub(super) fn change_step(&mut self, scenario: &mut impl Scenario) -> Option<Step> {
        let step = (self.changes.choose(ROLL_MOVE) == 0)
            .then(|| self.roll_step())
            .flatten();
        let installing = self.changes.choose(INSTALL_MOVE) == 0;
        step.or_else(|| installing.then(|| self.install_step(scenario)).flatten())
    }

    /// What the roll can do next. It waits for a node that has stalled.
    fn roll_step(&self) -> Option<Step> {
        let (node, stage) = self.roll.as_ref()?.at?;
        match stage {
            Stage::Start if self.cluster.booted(node) && !self.cluster.paused(node) => Some(Step::Shutdown(node)),
            Stage::Draining { until_ms } => {
                let drained = self
                    .cluster
                    .engine(node)
                    .is_some_and(|engine| engine.execution().actors().next().is_none());
                (drained || self.cluster.elapsed_ms() >= until_ms).then_some(Step::Crash(node))
            }
            _ => None,
        }
    }

    /// This node is leaving because the roll said so, not by a fault.
    pub(super) fn roll_is_stopping(&self, node: u64) -> bool {
        let at = self.roll.as_ref().and_then(|roll| roll.at);
        matches!(at, Some((n, Stage::Draining { .. })) if n == node)
    }

    pub(super) fn note_shutdown(&mut self, node: u64) {
        let span = usize::try_from(MOST_GRACE_MS - LEAST_GRACE_MS).unwrap_or(usize::MAX);
        let until_ms = self.cluster.elapsed_ms() + LEAST_GRACE_MS + self.fault.choose(span) as u64;
        if let Some(roll) = self.roll.as_mut()
            && matches!(roll.at, Some((n, Stage::Start)) if n == node)
        {
            roll.at = Some((node, Stage::Draining { until_ms }));
        }
    }

    /// Look at where the roll's node stands, and move on as far as that allows.
    pub(super) fn advance_roll(&mut self) {
        loop {
            let Some(roll) = self.roll.as_mut() else {
                return;
            };
            let Some((node, stage)) = roll.at else {
                let next = roll.left.iter().position(|n| {
                    !self.gone.contains(n) && (self.cluster.booted(*n) || !self.options.stay_dead.contains(n))
                });
                let Some(next) = next else {
                    self.roll = None;
                    self.sustained.rolls_finished += 1;
                    return;
                };
                roll.at = Some((roll.left[next], Stage::Start));
                roll.left.drain(..=next);
                continue;
            };
            let booted = self.cluster.booted(node);
            if !booted && (self.gone.contains(&node) || self.options.stay_dead.contains(&node)) {
                roll.at = None;
                continue;
            }
            if !booted {
                roll.at = Some((node, Stage::Down));
                return;
            }
            if stage == Stage::Down {
                roll.at = Some((node, Stage::Back));
                self.news.push(Event::Upgraded {
                    node,
                    version: roll.version,
                });
                continue;
            }
            if stage == Stage::Back && self.cluster.live(node) {
                roll.at = None;
                continue;
            }
            return;
        }
    }

    /// An install begins, if nothing is installing and the scenario wants one.
    fn install_step(&mut self, scenario: &mut impl Scenario) -> Option<Step> {
        let from = self.admitting();
        if self.installing || from.is_empty() {
            return None;
        }
        let request = scenario.begin_install(&mut self.work)?;
        self.installing = true;
        self.sustained.installs_begun += 1;
        let node = from[self.work.choose(from.len())];
        Some(self.send_step(node, self.next_call + 1, request))
    }
}
