//! covers = ["S-VERIFY-02"]
//! route = "dst"
//!
//! Every move records the position of its control actor's log it ran under, that position never goes back along
//! its log, it commits under the one admitted hash the pointer named there, and that hash's table is the one that
//! ran. `Watch` holds this on every view of every log. A script deploys once, so there is a second hash to be
//! under. Then a seed's moves and deploys run together under its faults, a crash among them, and a last move
//! once they end must still be under what the pointer names.
use super::deploying::{
    APP, FIRST, Rule, Run, SECOND, THIRD, a_person, control_body, control_of, move_body, on_one_node, order,
    scripted_with, verdict,
};
use crate::Ending;
use temper_kernel::control::{AdmissionOutcome, ControlReply, ControlRequest};
use temper_sim::{Event, Failure, Request, Schedule};

const ORDERS: [&str; 3] = ["o0", "o1", "o2"];
const STEPS_UNDER_FAULTS: usize = 3_000;
/// One request in this many goes to the control actor, when none of its own is out.
const CONTROL_ODDS: usize = 8;
/// How many requests pass before one to the control actor that has not ended counts as lost.
const LOST_AFTER: u64 = 40;

/// Where a seed's deploy has got to.
#[derive(Debug)]
enum Stage {
    ReadPointer,
    Propose { bundle: &'static str, parent: String },
    End { bundle: &'static str, proposal: u64 },
    Deploy { proposal: u64 },
}

/// A seed's moves and deploys.
#[derive(Debug)]
struct Load {
    stage: Stage,
    keys: u64,
    out_for: Option<u64>,
}

impl Load {
    fn control_request(&mut self) -> ControlRequest {
        let key = format!("deploy-{}", self.keys);
        match &self.stage {
            Stage::ReadPointer => ControlRequest::Pointer,
            Stage::Propose { bundle, parent } => ControlRequest::Propose {
                bundle: (*bundle).to_owned(),
                parent: parent.clone(),
                principal: a_person(),
                key,
            },
            Stage::End { bundle, proposal } => ControlRequest::EndAdmission {
                proposal: *proposal,
                verdict: verdict(bundle, true),
            },
            Stage::Deploy { proposal } => ControlRequest::Deploy {
                proposal: *proposal,
                principal: a_person(),
                key,
            },
        }
    }

    /// The next stage, from what the control actor said of this one. Anything but what it hopes for starts over.
    fn advance(&mut self, reply: &ControlReply) {
        let next = match (&self.stage, reply) {
            (Stage::ReadPointer, ControlReply::Pointer { bundle, .. }) => Stage::Propose {
                bundle: if bundle == SECOND { THIRD } else { SECOND },
                parent: bundle.clone(),
            },
            (Stage::Propose { bundle, .. }, ControlReply::Proposed { position }) => Stage::End {
                bundle: *bundle,
                proposal: *position,
            },
            (
                Stage::End { proposal, .. },
                ControlReply::Admission {
                    outcome: AdmissionOutcome::Admitted,
                },
            ) => Stage::Deploy { proposal: *proposal },
            _ => Stage::ReadPointer,
        };
        self.stage = next;
    }
}

impl Rule for Load {
    fn heard(&mut self, event: &Event) -> Result<(), String> {
        let control = control_of(APP);
        match event {
            Event::Answered { actor, reply, .. } if *actor == control => {
                if let Ok(reply) = ControlReply::from_bytes(reply) {
                    self.advance(&reply);
                }
                self.out_for = None;
            }
            Event::NotAnswered { actor, .. } if *actor == control => {
                self.stage = Stage::ReadPointer;
                self.out_for = None;
            }
            _ => {}
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.keys += 1;
        if let Some(since) = self.out_for {
            if self.keys - since > LOST_AFTER {
                self.out_for = None;
                self.stage = Stage::ReadPointer;
            }
        } else if rng.choose(CONTROL_ODDS) == 0 {
            self.out_for = Some(self.keys);
            return Some(Request {
                actor: control_of(APP),
                body: control_body(&self.control_request()),
            });
        }
        let actor = order(ORDERS[rng.choose(ORDERS.len())]);
        let action = ["Open", "Touch"][rng.choose(2)];
        let key = format!("work-{}", self.keys);
        Some(Request {
            body: move_body(action, &actor, &key),
            actor,
        })
    }
}

fn script(run: &mut Run<Load>) -> Result<(), Failure> {
    let first = run.commits("Open", &order("first"))?;
    if first.bundle != FIRST {
        return run.fail(format!("before any deploy a move ran under {}", first.bundle));
    }
    run.deployed(APP, SECOND, FIRST)?;
    run.runs_under(&order("first"), SECOND)?;

    run.sim.run(&mut run.checks)?;
    run.sim.quiet(&mut run.checks)?;
    run.settle()?;
    let (head, _) = run.pointer(APP)?;
    run.runs_under(&order("first"), &head).map(|_| ())
}

pub fn run(seed: u64) -> Ending {
    let load = Load {
        stage: Stage::ReadPointer,
        keys: 0,
        out_for: None,
    };
    scripted_with(seed, on_one_node(STEPS_UNDER_FAULTS), load, script)
}
