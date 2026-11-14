//! No production handler or start hook panics during a run. The runtime catches a handler's panic at its poll, fails that
//! run alone and goes on (`temperd_execution::run::CatchPanic`), so a run carried on past one and only a later look's
//! consequence, if any, broke it. A panic is a bug whoever sees it, and a real node's operator sees each in its log, so
//! this breaks at the first look after one, naming the node, the actor and what it said; the failure line names the
//! transition (the lead, 11 November). It names no SPEC promise until a plant shows it failing
//! (run/unit-notes/new-dst-design.md).
//!
//! It says how much it held, for the seed's report (`judged`): the commits it heard made while no handler or start hook
//! had panicked, each once, as each transition's commits come to it (`Seen`).
use std::cell::Cell;

use super::invariant::{Broken, Invariant, Observed, Seen, SpecId};

#[derive(Debug, Default)]
pub struct NoHandlerPanicked {
    /// How many commits it has heard made.
    commits: Cell<u64>,
}

impl Invariant for NoHandlerPanicked {
    fn name(&self) -> &'static str {
        "no_handler_panicked"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn saw(&self, new: &Seen<'_>, _now: &Observed<'_>) -> Result<(), Broken> {
        let commits = u64::try_from(new.commits.len()).unwrap_or(u64::MAX);
        self.commits.set(self.commits.get().saturating_add(commits));
        Ok(())
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        match seen.handler_panics().first() {
            Some(panic) => Err(Broken {
                invariant: self.name(),
                what: format!(
                    "{} on node {}: a handler or start hook panicked: {} ({} panic(s) in all)",
                    panic.actor,
                    panic.node,
                    panic.said,
                    seen.handler_panics().len()
                ),
            }),
            None => Ok(()),
        }
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![("commits made while no handler had panicked", self.commits.get())]
    }
}
