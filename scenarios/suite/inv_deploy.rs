//! A deploy's request asks its app's control actor at most once whether the barrier has answered the deploy, and then
//! answers: Sesh, decision 191 (o), "you can go with recommended claim style answer", as decision 182 did for a claim,
//! since nothing in v2 polls inside a request (S-WORK-04). A caller who wants to know when every node has it waits on
//! the app's status (S-CLUSTER-07), or sends the deploy again under its key, which is another request and asks once
//! more (S-EVOLVE-03).
//!
//! It reads only what the front's shell asked for each try of a caller's request, each an HTTP request, by the number
//! the front gives each try (`Heard::front_try`), and each ask's body as the control actor reads it,
//! `ControlRequest::AnswerOf`. It counts per HTTP request, not per caller's request: a caller's resend under its key is
//! another HTTP request, which asks once more, as SPEC lets it. The storm's install path deploys each app's bundle
//! through a node's front, so every seed that installs asks it, and a storm whose end finds no such ask judged nothing
//! and fails. The seed's report says how many requests it judged (`judged`).
//! check = "a_storm_holds_every_invariant"
//! invariant = "a_deploy_asks_once"
//! covers = ["S-WORK-04", "S-EVOLVE-03"] owner = "kernel-names"
//! route = "dst"
use std::cell::Cell;
use std::collections::BTreeMap;

use temper_kernel::control::ControlRequest;

use super::invariant::{Broken, Invariant, Observed, Sees, Snapshot, SpecId};

#[derive(Debug, Default)]
pub struct ADeployAsksOnce {
    /// How many requests asked whether the barrier had answered a deploy, at the last look.
    judged: Cell<u64>,
}

impl Invariant for ADeployAsksOnce {
    fn name(&self) -> &'static str {
        "a_deploy_asks_once"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-WORK-04", "S-EVOLVE-03"]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.judge(seen).map(|_| ())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        if self.judge(seen)? == 0 {
            return Err(Broken {
                invariant: self.name(),
                what: "no request at a node's front asked a control actor whether the barrier answered a deploy, so \
                       this judged nothing"
                    .to_owned(),
            });
        }
        Ok(())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![(
            "requests that asked whether the barrier answered a deploy",
            self.judged.get(),
        )]
    }
}

impl ADeployAsksOnce {
    /// Each request's asks of whether the barrier has answered a deploy, counted: more than one is a poll. How many
    /// requests asked.
    fn judge(&self, seen: &dyn Sees) -> Result<usize, Broken> {
        let mut asked: BTreeMap<u64, u64> = BTreeMap::new();
        for heard in seen.heard() {
            let Some(request) = heard.front_try else {
                continue;
            };
            if !matches!(
                ControlRequest::from_bytes(&heard.body),
                Ok(ControlRequest::AnswerOf { .. })
            ) {
                continue;
            }
            let count = asked.entry(request).or_insert(0);
            *count = count.saturating_add(1);
            if *count > 1 {
                return Err(Broken {
                    invariant: self.name(),
                    what: format!(
                        "request {request} at a node's front asked {} {count} times whether the barrier had answered \
                         its deploy, where a deploy asks once and answers",
                        heard.actor
                    ),
                });
            }
        }
        self.judged.set(u64::try_from(asked.len()).unwrap_or(u64::MAX));
        Ok(asked.len())
    }
}
