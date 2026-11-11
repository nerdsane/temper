//! The suite's first invariant, the simplest, which shows the storm's hook runs: on every node that serves an actor's
//! log, its commits sit at positions 0, 1, 2 and on, each under the key of its position, with no gap and none twice. It
//! names no SPEC promise until a plant shows it can fail (run/unit-notes/new-dst-design.md): that is part of what
//! S-LOG-01's one ordered log says, and far from all of it.
use super::invariant::{Broken, Invariant, Observed, SpecId};

pub struct OneOrderedLog;

impl Invariant for OneOrderedLog {
    fn name(&self) -> &'static str {
        "one_ordered_log"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let broken = |what: String| Broken {
            invariant: self.name(),
            what,
        };
        for node in seen.nodes() {
            for actor in seen.actors() {
                let Some(log) = seen.served_log(node, actor).map_err(broken)? else {
                    continue;
                };
                for (at, (key, commit)) in log.iter().enumerate() {
                    let at = u64::try_from(at).unwrap_or(u64::MAX);
                    if commit.position != at || *key != Observed::log_key(at) {
                        return Err(broken(format!(
                            "{actor} on node {node}: its log's row {at} holds position {}",
                            commit.position
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}
