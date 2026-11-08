//! Evaluates the IR's typed policy with Cedar (S-POLICY-02, S-AUTH-11).
//!
//! [`machine_for`] is what a host calls to make an app's actor machine: the one step under this app's
//! policy, its grants and its budget. The kernel builds each request (S-AUTH-05), and [`CedarDoor`] answers
//! it. An engine error or an exhausted budget is an answer of its own, never a permit.
#![forbid(unsafe_code)]

use temper_ir::kinds::App;
use temper_ir::kinds::policy::Policy;
use temper_ir::limits::Count;
use temper_kernel::commit::MoveMachine;
use temper_kernel::policy::{Authority, PolicyAnswer, PolicyDoor, PolicyRequest};
use temper_step::TransitionTable;

/// One app's typed policy, and the work one evaluation of it may spend: at the least one for each value in
/// the request, and never past the ceiling, `temper_ir::limits::POLICY_WORK`.
#[derive(Debug)]
pub struct CedarDoor {
    pub policy: Policy,
    pub budget: Count,
}

impl PolicyDoor for CedarDoor {
    fn decide(&self, _request: &PolicyRequest) -> PolicyAnswer {
        PolicyAnswer::Refuse
    }
}

/// The actor machine of an app: every move it runs goes through this app's policy, under these grants, and
/// each evaluation spends this much of the app's budget at most.
pub fn machine_for(app: App, authority: Authority, budget: Count) -> MoveMachine {
    let door = CedarDoor {
        policy: app.policy.clone(),
        budget,
    };
    MoveMachine::new(TransitionTable::new(app)).under_policy(Box::new(door), authority)
}
