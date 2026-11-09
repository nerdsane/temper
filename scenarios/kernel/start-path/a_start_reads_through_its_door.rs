//! covers = ["S-CLUSTER-03", "S-READ-01"]
//! route = "dst"
//!
//! A start reads through the read door callers use, as the platform, so its read is decided by what the app's statements
//! say of the platform as any caller's is. An app that names no read for the platform answers its actors' starts with a
//! refusal, and that is a start that worked: the door decided. No node reports such an actor ready on a read that found
//! what no statement lets it find, here or under the seed's faults, and whoever a statement lets read it still does.
use super::starting::{Heard, NODES, Run, app, move_of, on_the_seam, scripted};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{Decision, Policy, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::outcome::ReadOutcome;
use temper_kernel::start::ReadAnswer;
use temper_sim::{Failure, Request};
use temper_step::TransitionTable;

const HELD: [&str; 3] = ["r1", "r2", "r3"];
/// How long every node stays down, which is before anything is due.
const DOWN_MS: u64 = 1_000;
const WORKLOAD: usize = 20;

/// The orders' app, with no statement that lets the platform read an order.
fn no_read_for_the_platform() -> App {
    let whole = app();
    let reads_for_the_platform = |one: &temper_ir::kinds::policy::Statement| {
        one.decision == Decision::Permit
            && one.who == Who::Caller(CallerKind::Platform)
            && matches!(one.what, What::Reads { .. })
    };
    let statements = whole
        .policy
        .statements
        .iter()
        .filter(|one| !reads_for_the_platform(one))
        .cloned()
        .collect();
    App {
        policy: Policy {
            statements,
            ..whole.policy.clone()
        },
        ..whole
    }
}

#[derive(Debug)]
struct Unread;
impl MoveTable for Unread {
    fn table() -> TransitionTable {
        TransitionTable::new(no_read_for_the_platform())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-unread-orders".to_owned(),
            control_position: 0,
        }
    }
}
type Node = MachineFrom<Unread>;
type Script = Run<Node>;

fn script(run: &mut Script) -> Result<(), Failure> {
    for (from, order) in NODES.into_iter().zip(HELD) {
        run.committed(from, order, "Hold")?;
    }
    run.every_node_dies()?;
    for order in HELD {
        run.heard.reads_as(order, ReadAnswer::Refused);
    }
    run.every_node_boots_after(DOWN_MS)?;
    for at in 0..WORKLOAD {
        let order = HELD[at % HELD.len()];
        run.heard.sends(Request {
            actor: order.to_owned(),
            body: move_of("Note", order, &format!("work-{at}")),
        });
    }
    run.under_the_seeds_faults()?;
    for order in HELD {
        // The agent who may read it reads it, and that wakes it if it slept.
        let outcome = run.read(NODES[0], order)?;
        if !matches!(outcome, ReadOutcome::Found { .. }) {
            return run.fail(format!(
                "a statement lets the agent read {order}, and it was told {outcome:?}"
            ));
        }
        if !run.is_ready_on(order, ReadAnswer::Refused) {
            return run.fail(format!(
                "no statement lets the platform read {order}, and no node reports its start refused: {:?}",
                run.statuses(order)
            ));
        }
    }
    if run.heard.ready_seen() < HELD.len() {
        return run.fail(format!(
            "{} starts were seen ready: nothing tested",
            run.heard.ready_seen()
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted::<Node>(seed, on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
