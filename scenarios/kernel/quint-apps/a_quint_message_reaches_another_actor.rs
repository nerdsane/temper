//! covers = ["S-WORK-05"]
//! route = "dst"
//!
//! A real Quint app, as a node's program runs one: a move on one record sends a message to a record of another actor, by
//! the app's own `SendToRecord`, through the one loader and the real machine. The receiver's log decides it once, and how
//! it ended comes back to the sender on the path its text declares. Then the same under the seed's faults, each message
//! ending in its sender's log. A node whose handlers' sends go nowhere leaves every errand at `Sent`, with nothing wrong in
//! any commit, which is what `Event::Deliver` dropped on a node's event loop came to.
use super::running::{Run, STEPS, ask, committed, ended, started_as_a_node_runs, stopped};
use super::table_workload::scripted_on;
use super::texts::ERRANDS;
use crate::Ending;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, NodeView, Sim};

const DESK: &str = "d1";
const DESK_ACTOR: &str = "Desk-d1";
const ERRANDS_SENT: u64 = 3;
/// Past a lease, a scan and a resend, with nothing asking.
const WATCHED_MS: u64 = 5 * 60_000;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a script names an action")
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let open = scripted_on(DESK_ACTOR, DESK, "Desk", "open_desk", vec![], "script-open");
    let reply = ask(sim, run, seed, &open)?;
    committed(sim, seed, "open_desk", &reply)?;
    for at in 0..ERRANDS_SENT {
        let id = format!("e{at}");
        let to_desk = Value::Id {
            record: name("Desk"),
            id: OpaqueId::new(DESK.to_owned()),
        };
        let send = scripted_on(
            &format!("Errand-{id}"),
            &id,
            "Errand",
            "send",
            vec![("desk".to_owned(), to_desk)],
            &format!("script-send-{at}"),
        );
        let reply = ask(sim, run, seed, &send)?;
        committed(sim, seed, "send", &reply)?;
    }
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    sim.pass(WATCHED_MS, &up, run)?;
    let seen = &run.checks.seen;
    if !seen.actions.contains(&name("take")) || !seen.actions.contains(&name("landed")) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{ERRANDS_SENT} errands were sent to {DESK_ACTOR} and no message landed: the logs hold only {:?}",
                seen.actions
            ),
        ));
    }
    if seen.delivered < ERRANDS_SENT {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{ERRANDS_SENT} errands were sent and {} follow-ons committed",
                seen.delivered
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started_as_a_node_runs(seed, ERRANDS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed).and_then(|()| sim.run(&mut run));
    ended(&sim, went.err(), Ok(()))
}
