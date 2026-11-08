//! covers = ["C-11"]
//! route = "dst"
//!
//! Real runs, each with one step planted in its recording that the design does not allow. The run must
//! fail, by the rule that step breaks. There is one plant for each guard the trace check holds.
//! The plants are steps the program never took, so this shows the rules work. That the recording
//! hears the real program is shown by `every_protocol_step_is_judged`, and by the canaries.
use crate::Ending;
use crate::trace_check::{Plant, every_plant_caught};
use temper_sim::protocol::{EpochRecord, Hold, Holder, ProtocolStep, ReadId};

/// A number no real ticket, read or file reaches in a run.
const NEVER: u64 = 1 << 40;

fn elsewhere(hold: &Hold) -> Hold {
    Hold {
        holder: Holder {
            node: hold.holder.node % 3 + 1,
            boot: hold.holder.boot,
        },
        ..hold.clone()
    }
}
const fn planted_read(hold: &Hold) -> ReadId {
    ReadId {
        reader: hold.holder,
        sequence: NEVER,
    }
}
fn read_finding(hold: &Hold, found: EpochRecord) -> ProtocolStep {
    ProtocolStep::ReadEpochRecord {
        read: planted_read(hold),
        actor: hold.actor.clone(),
        found: Some(found),
    }
}
const fn finds_itself(hold: &Hold) -> EpochRecord {
    EpochRecord {
        owner: Some(hold.holder),
        epoch: hold.epoch,
    }
}

const PLANTS: [Plant; 23] = [
    Plant {
        what: "a second node takes an epoch already granted",
        breaks: "SC-1",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, store_epoch } => vec![ProtocolStep::Acquire {
                hold: elsewhere(hold),
                store_epoch: *store_epoch,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "a node takes an epoch the store never held",
        breaks: "G-BUMP",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, store_epoch } => vec![ProtocolStep::Acquire {
                hold: Hold {
                    epoch: store_epoch + 1,
                    ..hold.clone()
                },
                store_epoch: *store_epoch,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "the store's epoch goes back",
        breaks: "G-BUMP",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, store_epoch } => vec![ProtocolStep::Acquire {
                hold: Hold {
                    epoch: store_epoch - 1,
                    ..hold.clone()
                },
                store_epoch: store_epoch - 1,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "a node recovers an epoch granted to another",
        breaks: "SC-1",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, .. } => vec![ProtocolStep::Recover {
                hold: elsewhere(hold),
                restored_from: None,
                reused: false,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "a request runs before the actor is loaded",
        breaks: "Serving",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, .. } => vec![ProtocolStep::Request { hold: hold.clone() }],
            _ => vec![],
        },
    },
    Plant {
        what: "a timer fires before the actor is loaded",
        breaks: "Serving",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, .. } => vec![ProtocolStep::StartFire { hold: hold.clone() }],
            _ => vec![],
        },
    },
    Plant {
        what: "a request runs on a node that holds nothing",
        breaks: "Serving",
        steps: |step| match step {
            ProtocolStep::Request { hold } => vec![ProtocolStep::Request { hold: elsewhere(hold) }],
            _ => vec![],
        },
    },
    Plant {
        what: "a request runs on what a crash wiped",
        breaks: "Serving",
        steps: |step| match step {
            ProtocolStep::Request { hold } => vec![
                ProtocolStep::Crash { node: hold.holder.node },
                ProtocolStep::Request { hold: hold.clone() },
            ],
            _ => vec![],
        },
    },
    Plant {
        what: "a request runs on an actor the node has let go",
        breaks: "Serving",
        steps: |step| match step {
            ProtocolStep::Request { hold } => vec![
                ProtocolStep::Unload {
                    node: hold.holder.node,
                    actor: hold.actor.clone(),
                },
                ProtocolStep::Request { hold: hold.clone() },
            ],
            _ => vec![],
        },
    },
    Plant {
        what: "an outcome waits with no run behind it",
        breaks: "Serving",
        steps: |step| match step {
            ProtocolStep::Recover { hold, .. } => vec![ProtocolStep::Stage {
                hold: hold.clone(),
                ticket: NEVER,
                message: None,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "a file is named for a ticket that never was",
        breaks: "G-ACK",
        steps: |step| match step {
            ProtocolStep::Recover { hold, .. } => vec![ProtocolStep::Bind {
                hold: hold.clone(),
                ticket: NEVER,
                file: 1,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "the store takes a file from a node no one granted the epoch",
        breaks: "SC-1",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, .. } => vec![ProtocolStep::StoreReceive {
                hold: elsewhere(hold),
                file: 1,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "a new holder restores from behind a stored snapshot",
        breaks: "G-LOAD",
        steps: |step| match step {
            ProtocolStep::StoreReceive { hold, .. } => {
                let later = Hold {
                    epoch: NEVER,
                    ..elsewhere(hold)
                };
                vec![
                    ProtocolStep::Acquire {
                        hold: later.clone(),
                        store_epoch: NEVER,
                    },
                    ProtocolStep::Recover {
                        hold: later,
                        restored_from: None,
                        reused: false,
                    },
                ]
            }
            _ => vec![],
        },
    },
    Plant {
        what: "a holder builds a file in another epoch's area",
        breaks: "stage",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, .. } => vec![ProtocolStep::StageFile {
                hold: hold.clone(),
                file: 1,
                area: hold.epoch + 1,
                snapshot: true,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "a holder skips a position in its area",
        breaks: "G-POS",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, .. } => vec![ProtocolStep::StageFile {
                hold: hold.clone(),
                file: 2,
                area: hold.epoch,
                snapshot: true,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "a new owner's first file is no snapshot",
        breaks: "SNAP-FIRST",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, .. } => vec![ProtocolStep::StageFile {
                hold: hold.clone(),
                file: 1,
                area: hold.epoch,
                snapshot: false,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "the store holds a file no one built",
        breaks: "G-ACK",
        steps: |step| match step {
            ProtocolStep::Acquire { hold, .. } => vec![ProtocolStep::StoreReceive {
                hold: hold.clone(),
                file: 1,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "an answer leaves before its record passes the check",
        breaks: "G-ACK",
        steps: |step| match step {
            ProtocolStep::Stage {
                hold,
                message: Some(message),
                ..
            } => vec![ProtocolStep::Answer {
                node: hold.holder.node,
                message: *message,
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "a message leaves before its record passes the check",
        breaks: "G-CONFIRMED",
        steps: |step| match step {
            ProtocolStep::Stage { hold, .. } => vec![ProtocolStep::SendLeaves {
                node: hold.holder.node,
                actor: hold.actor.clone(),
            }],
            _ => vec![],
        },
    },
    Plant {
        what: "an outcome is let go with no read of the epoch record",
        breaks: "G-RECHECK",
        steps: |step| match step {
            ProtocolStep::Stage { hold, ticket, .. } => vec![ProtocolStep::Recheck {
                hold: hold.clone(),
                read: planted_read(hold),
                tickets: vec![*ticket],
            }],
            _ => vec![],
        },
    },
    // C-11's own plant, in the program: the ownership check is dropped from the reply step.
    Plant {
        what: "a replaced holder's outcome is let go",
        breaks: "G-RECHECK",
        steps: |step| match step {
            ProtocolStep::Stage { hold, ticket, .. } => vec![
                // Its file counts as stored, so only what the read found can catch this.
                ProtocolStep::Bind {
                    hold: hold.clone(),
                    ticket: *ticket,
                    file: 0,
                },
                read_finding(
                    hold,
                    EpochRecord {
                        owner: Some(elsewhere(hold).holder),
                        epoch: hold.epoch + 1,
                    },
                ),
                ProtocolStep::Recheck {
                    hold: hold.clone(),
                    read: planted_read(hold),
                    tickets: vec![*ticket],
                },
            ],
            _ => vec![],
        },
    },
    Plant {
        what: "an outcome is let go before its record is stored",
        breaks: "G-RECHECK",
        steps: |step| match step {
            ProtocolStep::Stage { hold, ticket, .. } => vec![
                ProtocolStep::Bind {
                    hold: hold.clone(),
                    ticket: *ticket,
                    file: NEVER,
                },
                read_finding(hold, finds_itself(hold)),
                ProtocolStep::Recheck {
                    hold: hold.clone(),
                    read: planted_read(hold),
                    tickets: vec![*ticket],
                },
            ],
            _ => vec![],
        },
    },
    Plant {
        what: "an outcome is let go that never waited",
        breaks: "G-ACK",
        steps: |step| match step {
            ProtocolStep::Recheck { hold, .. } => vec![
                read_finding(hold, finds_itself(hold)),
                ProtocolStep::Recheck {
                    hold: hold.clone(),
                    read: planted_read(hold),
                    tickets: vec![NEVER],
                },
            ],
            _ => vec![],
        },
    },
];

pub fn run(seed: u64) -> Ending {
    every_plant_caught(&PLANTS, seed)
}
