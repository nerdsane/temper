//! What the harness checks on every node after every step: each core's own rules, and
//! the code probes each core has taken.
use super::{Cluster, Host};
use temperd_execution::actor::Actor;
use temperd_execution::core::Probe as ExecutionProbe;
use temperd_messaging::core::Probe as MessagingProbe;
use temperd_ownership::probe::Probe as OwnershipProbe;
use temperd_storage::core::Probe as StorageProbe;
use temperd_timers::core::Probe as TimersProbe;

/// Every code probe the cores can take: ownership's and storage's, and with `engine`,
/// Execution's too. A sweep reports the ones no run took.
#[must_use]
pub fn all_probes(engine: bool) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = OwnershipProbe::ALL.iter().map(|p| p.name()).collect();
    names.extend(StorageProbe::ALL.iter().map(|p| p.name()));
    if engine {
        names.extend(ExecutionProbe::ALL.iter().map(|p| p.name()));
    }
    names
}

/// The timers core's probes. Only a timer storm can take them, so they have a list of their own.
#[must_use]
pub fn timer_probes() -> Vec<&'static str> {
    TimersProbe::ALL.iter().map(|p| p.name()).collect()
}

/// Messaging's code probes, for a sweep that runs a router.
#[must_use]
pub fn messaging_probes() -> Vec<&'static str> {
    MessagingProbe::ALL.iter().map(|p| p.name()).collect()
}

impl<A: Actor> Cluster<A> {
    /// Add the code probes every core on every node has taken to `coverage`. A process takes a new
    /// probe rarely, and `coverage` only grows, so bits it has seen on a node add no name to it.
    pub(super) fn note_probes(&mut self) {
        for (node, host) in &self.nodes {
            let bits = host.probe_bits();
            if self.probes_noted.get(node) != Some(&bits) {
                self.coverage.extend(host.probes());
                self.probes_noted.insert(*node, bits);
            }
        }
    }
    /// Each core's `validate` on every node, so a broken rule ends the run at the step
    /// that broke it, with the schedule to replay.
    pub(super) fn validate_cores(&self) -> Result<(), String> {
        for (n, h) in &self.nodes {
            let checks = [
                h.node.ownership().validate(),
                h.node.storage().validate(),
                h.node.engine().map_or(Ok(()), |e| e.execution().validate()),
                h.node.engine().map_or(Ok(()), |e| e.timers().validate()),
                h.node.router().map_or(Ok(()), |r| r.messaging().validate()),
            ];
            for check in checks {
                check.map_err(|e| format!("node {n} broke a core rule: {e}"))?;
            }
        }
        Ok(())
    }
}

/// Which code probes a process's cores have taken, one catalogue to a place.
pub type ProbeBits = [u64; 5];

impl<A: Actor> Host<A> {
    /// The code probes this process's cores have taken, as bits: what `probes` names.
    pub(super) fn probe_bits(&self) -> ProbeBits {
        [
            self.node.ownership().probe_bits(),
            self.node.storage().probe_bits(),
            self.node.engine().map_or(0, |e| e.execution().probe_bits()),
            self.node.engine().map_or(0, |e| e.timers().probe_bits()),
            self.node.router().map_or(0, |r| r.messaging().probe_bits()),
        ]
    }
    /// The names of the code probes this process's cores have taken.
    pub(super) fn probes(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> =
            self.node.ownership().probes().map(|p| p.name()).collect();
        names.extend(self.node.storage().probes().map(|p| p.name()));
        if let Some(engine) = self.node.engine() {
            names.extend(engine.execution().probes().map(|p| p.name()));
            names.extend(engine.timers().probes().map(|p| p.name()));
        }
        if let Some(router) = self.node.router() {
            names.extend(router.messaging().probes().map(|p| p.name()));
        }
        names
    }
}
