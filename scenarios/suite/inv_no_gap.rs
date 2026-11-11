//! A log has no gap: on every node that serves an actor's log, its commits are at positions 0, 1, 2 and on, one after
//! another, after every step. The simulator's assertion library holds the other half at each commit and restore, each
//! row under its own position's key (`a_commit_is_all_or_nothing`), and no property of it holds this one. It names no
//! SPEC promise until a plant shows it can fail (run/unit-notes/new-dst-design.md).
use super::invariant::{Broken, Invariant, Observed, SpecId};
use temper_kernel::commit::CommitRecord;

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
            // A disk a fault changed where it lay shows nothing of what a commit left, as the assertion library holds.
            if seen.disk_damaged(node) {
                continue;
            }
            for actor in seen.held(node) {
                // A read the storm's own disk fault failed shows nothing to judge (`Observed::log_rows`); any other
                // failed read, and a row it reads that does not decode, is broken.
                let Some(rows) = seen.log_rows(node, &actor).map_err(broken)? else {
                    continue;
                };
                for (at, (_, row)) in rows.iter().enumerate() {
                    let commit = CommitRecord::from_row(row)
                        .map_err(|why| broken(format!("{actor} on node {node}: row {at} does not decode: {why:?}")))?;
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
