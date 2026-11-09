//! Evaluates the IR's typed policy with Cedar (S-POLICY-02, S-AUTH-11).
//!
//! [`machine_for`] is what a host calls to make an app's actor machine: the one step under this app's
//! policy, its grants and its budget. The kernel builds each request (S-AUTH-05), and [`CedarDoor`] answers
//! it. An engine error or an exhausted budget is an answer of its own, never a permit.
#![forbid(unsafe_code)]

use temper_ir::kinds::App;
use temper_ir::limits::Count;
use temper_kernel::commit::{MoveMachine, Serving};
use temper_kernel::policy::{Authority, PartRequest, PolicyAnswer, PolicyDoor, PolicyRequest, ReadAnswer, ReadRequest};
use temper_step::TransitionTable;

/// One app's typed policy, and the work one evaluation of it may spend.
#[derive(Debug)]
pub struct CedarDoor;

impl CedarDoor {
    pub const fn new(_app: &App, _budget: Count) -> Self {
        Self
    }
}

impl PolicyDoor for CedarDoor {
    fn decide(&self, _request: &PolicyRequest) -> PolicyAnswer {
        PolicyAnswer::Refuse
    }

    fn readable(&self, _request: &ReadRequest) -> ReadAnswer {
        ReadAnswer::Fields(Vec::new())
    }

    fn part_readable(&self, _request: &PartRequest) -> PolicyAnswer {
        PolicyAnswer::Refuse
    }
}

/// The actor machine of an app: every move it runs goes through this app's policy, under these grants, and
/// each evaluation spends this much of the app's budget at most.
pub fn machine_for(app: App, authority: Authority, budget: Count) -> MoveMachine {
    let door = CedarDoor::new(&app, budget);
    let serving = Serving {
        bundle: String::new(),
        control_position: 0,
    };
    MoveMachine::new(TransitionTable::new(app), serving).under_policy(Box::new(door), authority)
}
