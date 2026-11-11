//! A log has no gap: on every node that serves an actor's log, its commits are at positions 0, 1, 2 and on, one after
//! another. The simulator's assertion library holds the other half, each row under its own position's key
//! (`a_commit_is_all_or_nothing`), and no property of it holds this one. It names no SPEC promise until a plant shows it
//! can fail (run/unit-notes/new-dst-design.md).
use super::invariant::{Broken, Invariant, Observed, SpecId};

pub struct NoGap;

impl Invariant for NoGap {
    fn name(&self) -> &'static str {
        "a_log_has_no_gap"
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
            for actor in seen.held(node) {
                // A log its node can't read now, its disk failing under the seed's faults, shows nothing to judge.
                let Ok(Some(log)) = seen.served_log(node, &actor) else {
                    continue;
                };
                for (at, (_, commit)) in log.iter().enumerate() {
                    let at = u64::try_from(at).unwrap_or(u64::MAX);
                    if commit.position != at {
                        return Err(broken(format!(
                            "{actor} on node {node}: the commit after {} others is at position {}",
                            at, commit.position
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}
