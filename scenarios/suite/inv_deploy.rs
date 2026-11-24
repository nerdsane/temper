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
//! through a node's front, so every seed that installs asks it, and a run that deployed (a front's request asked a
//! control actor for a deploy) whose end finds no such ask judged nothing and fails. A run that deploys nothing, as an
//! upgraded cluster's (scenarios/upgrade), has no deploy for this to judge. The seed's report says how many requests it judged (`judged`).
//!
//! What the client heard is only ever added to (`HeardLog`), so a look while the run goes on judges only the asks heard
//! since the last, against the counts the looks before it kept, as inv_commit and inv_reads read it: each look decoding
//! every ask again cost a third of a passing storm seed's time (run/logs/storm-slowdown/). The end look counts every
//! ask from the first, as before.
//!
//! It names S-WORK-04 alone. It reads only how many times a deploy's request asks, so no defect of S-EVOLVE-03's own,
//! a pointer flipped from the wrong parent or two flips from one, can break it. S-EVOLVE-03 is judged by
//! a_deploy_flips_from_its_parent (inv_pointer.rs), which reads the control log's pointers (taken out here by
//! v2-dst-claims, as kernel-a asked, 21 November).
//! check = "a_storm_holds_every_invariant"
//! invariant = "a_deploy_asks_once"
//! covers = ["S-WORK-04"] owner = "kernel-names"
//! route = "dst"
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use temper_kernel::control::ControlRequest;

use super::invariant::{Broken, Heard, Invariant, Observed, Sees, Snapshot, SpecId};

#[derive(Debug, Default)]
pub struct ADeployAsksOnce {
    /// How many requests asked whether the barrier had answered a deploy, at the last look.
    judged: Cell<u64>,
    /// What the looks while the run goes on have judged so far.
    so_far: RefCell<AskedSoFar>,
}

/// How many of the client's finished asks the looks have judged, from the first, and how many times each request at a
/// node's front asked whether the barrier had answered its deploy, by the number the front gives it.
#[derive(Debug, Default)]
struct AskedSoFar {
    heard: usize,
    asked: BTreeMap<u64, u64>,
}

impl Invariant for ADeployAsksOnce {
    fn name(&self) -> &'static str {
        "a_deploy_asks_once"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-WORK-04"]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let mut so_far = self.so_far.try_borrow_mut().map_err(|_| Broken {
            invariant: self.name(),
            what: "this check's state is already in use by another look".to_owned(),
        })?;
        let AskedSoFar { heard: judged, asked } = &mut *so_far;
        let heard = seen.heard();
        self.judge(heard.get(*judged..).unwrap_or_default(), asked)?;
        *judged = heard.len();
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        if self.judge(seen.heard(), &mut BTreeMap::new())? == 0 && deployed(seen.heard()) {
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
    /// Each request's asks of whether the barrier has answered a deploy among these, counted on to what `asked` holds:
    /// more than one is a poll. How many requests asked.
    fn judge(&self, heard: &[Heard], asked: &mut BTreeMap<u64, u64>) -> Result<usize, Broken> {
        for heard in heard {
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

/// Whether a request at a node's front asked a control actor for a deploy.
fn deployed(heard: &[Heard]) -> bool {
    heard.iter().any(|heard| {
        heard.front_try.is_some()
            && matches!(
                ControlRequest::from_bytes(&heard.body),
                Ok(ControlRequest::Deploy { .. })
            )
    })
}
