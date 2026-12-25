//! A request at a node's front is answered only by the process of its node it went to. Once that process has ended, so
//! has its connection: its caller hears nothing, and a later process of the node never had the request. It holds the
//! suite's own front (front.rs), which stands where a process's shells are, and no promise of SPEC, so it names none
//! (card t-v2-front-answers-after-its-node-died).
//!
//! It reads no ask's end: a request may be answered with none out, and a node lost for good has its asks sent from
//! another (`Sim::call_in`). It reads which process each try went to and which was up when it ended (`FrontTry`). A
//! shell goes on only between the run's transitions, so a try answered before the transition its node died in was
//! answered by a node still up, and this allows it.
//!
//! It says how much it held, for the seed's report (`judged`): the tries answered.
use std::cell::Cell;

use super::invariant::{Broken, FrontTry, Invariant, Observed, Sees, Snapshot, SpecId};

#[derive(Default)]
pub struct AnsweredInItsLife {
    /// How many of the tries it has begun to read, and those of them that had not ended at its last look.
    read: Cell<usize>,
    open: Cell<Vec<usize>>,
    /// How many tries answered it has judged.
    answered: Cell<u64>,
}

impl AnsweredInItsLife {
    /// Each try begun since the last look, and each that had not ended then.
    fn look(&self, tried: &[FrontTry]) -> Result<(), Broken> {
        let mut open = self.open.take();
        open.extend(self.read.replace(tried.len())..tried.len());
        let mut still_open = vec![];
        for at in open {
            let Some(one) = tried.get(at) else { continue };
            let Some(answer) = one.answer.as_ref() else {
                if one.ended_ms.is_none() {
                    still_open.push(at);
                }
                continue;
            };
            self.answered.set(self.answered.get().saturating_add(1));
            if one.life.is_none() || one.ended_in != one.life {
                return Err(Broken {
                    invariant: self.name(),
                    what: format!(
                        "try {} at node {}'s front, {} {}, was answered {} after its node's process ended: it went to \
                         process {:?} of the node, and {:?} was up when it was answered",
                        one.try_of,
                        one.node,
                        one.request.method,
                        one.request.path,
                        answer.status,
                        one.life,
                        one.ended_in
                    ),
                });
            }
        }
        self.open.set(still_open);
        Ok(())
    }
}

impl Invariant for AnsweredInItsLife {
    fn name(&self) -> &'static str {
        "a_request_is_answered_in_its_nodes_life"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen.tried())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen.tried())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![("requests answered at a node's front", self.answered.get())]
    }
}
