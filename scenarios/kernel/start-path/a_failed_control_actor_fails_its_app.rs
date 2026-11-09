//! covers = ["S-TENANT-05"]
//! route = "dst"
//!
//! A failure of an app's control actor fails that app, since every decision in it reads that actor. Here one node's
//! holder of a control actor reports ready and then stalls past its lease, and the actor's files rot in the bucket, so
//! the next start, on another node, can't succeed. The stalled node has heard nothing and still says what it last knew.
//! That word is older than the failure, so the app stands failed, typed, and an app beside it goes on serving. A start
//! that came later says how an actor stands, and a node's silence doesn't take that back. Once the seed's faults
//! have had their way with every node, a caller's ask starts it again wherever it is held, and the app stands failed
//! still.
use super::starting::{
    BUNDLE, CONTROL_POSITION, Heard, NODES, PAST_ANY_LEASE_MS, Run, actor_of, app, app_prefix, move_of, on_the_seam,
    scripted,
};
use crate::Ending;
use temper_kernel::commit::Serving;
use temper_kernel::control::{CONTROL_ACTOR, ControlRequest};
use temper_kernel::outcome::ReadOutcome;
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_kernel::start::{AppStatus, StartFailure, StartStatus};
use temper_sim::{Failure, Options, Request, Step};

type Script = Run<ServedMachine>;

const TENANT: u128 = 3;
const APP: u128 = 31;
const BESIDE_APP: u128 = 32;
const HOLDER: u64 = NODES[0];
const NEXT: u64 = NODES[1];
/// How many moves the seed's workload asks for under its faults.
const WORKLOAD: usize = 20;

fn serving() -> Serving {
    Serving {
        bundle: BUNDLE.to_owned(),
        control_position: CONTROL_POSITION,
    }
}

/// This node is told to start this control actor, and what that sets going settles.
fn starts(run: &mut Script, node: u64, control: &str) -> Result<(), Failure> {
    run.sim.apply(Step::Load(node, control.to_owned()), &mut run.heard)?;
    run.sim.drive(&mut run.heard, |_| true, |_| false)?;
    Ok(())
}

fn stands_failed(run: &Script, app: &str, control: &str) -> Result<(), Failure> {
    let got = run.sim.world().app_status(app);
    let wanted = AppStatus::Failed {
        why: StartFailure::CorruptRecord,
    };
    if got != wanted {
        return run.fail(format!(
            "the latest start of {control} failed, and its app stands as {got:?} with the nodes saying {:?}",
            run.statuses(control)
        ));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let app = app_prefix(TENANT, APP);
    let control = format!("{app}{CONTROL_ACTOR}");
    let beside = actor_of(TENANT, BESIDE_APP, "order");
    run.committed(NODES[2], &beside, "Open")?;

    starts(run, HOLDER, &control)?;
    if run.sim.world().app_status(&app) != AppStatus::Ready {
        return run.fail(format!(
            "{control} started with nothing wrong, and the nodes say {:?}: nothing tested",
            run.statuses(&control)
        ));
    }

    // Its holder stalls past its lease with its files going bad behind it, and the next start can't read them.
    run.sim.apply(Step::Pause(HOLDER), &mut run.heard)?;
    run.pass(PAST_ANY_LEASE_MS)?;
    if run.sim.rot_stored_files(&control) == 0 {
        return run.fail(format!("{control} had no files in the bucket to rot: nothing tested"));
    }
    run.heard.damaged(&control, StartFailure::CorruptRecord);
    starts(run, NEXT, &control)?;
    let on_the_next = run.statuses(&control);
    let its_failure = StartStatus::Failed {
        why: StartFailure::CorruptRecord,
    };
    if !on_the_next
        .iter()
        .any(|(node, status)| *node == NEXT && *status == its_failure)
    {
        return run.fail(format!(
            "{control}'s files rotted and node {NEXT} was told to start it: the nodes say {on_the_next:?}: nothing tested"
        ));
    }
    stands_failed(run, &app, &control)?;

    // It stays that way through the seed's faults, as long as the files stay as they are, and the app beside it serves.
    for at in 0..WORKLOAD {
        run.heard.sends(Request {
            actor: beside.clone(),
            body: move_of("Note", &beside, &format!("work-{at}")),
        });
    }
    run.under_the_seeds_faults()?;
    let told = run.read(NODES[2], &beside)?;
    if !matches!(told, ReadOutcome::Found { .. }) {
        return run.fail(format!(
            "{beside} stands beside a failed app, and a read was told {told:?}"
        ));
    }
    // Every life that saw the failure may have gone with the faults, so a caller asks the actor again, as one would,
    // and whichever node holds it now starts it: that start says how it stands, and its app with it.
    run.pass(PAST_ANY_LEASE_MS)?;
    let on = run.a_node_up();
    run.ask_once(on, &control, &pointer_read())?;
    run.pass(PAST_ANY_LEASE_MS)?;
    stands_failed(run, &app, &control)
}

/// A caller's read of a control actor's pointer, which reaches whichever node holds it.
fn pointer_read() -> Vec<u8> {
    ControlRequest::Pointer
        .to_bytes()
        .expect("a control actor's request has a form")
}

pub fn run(seed: u64) -> Ending {
    let held = || HeldBundle::of(app(), serving());
    let options = Options {
        apps: vec![
            (actor_of(TENANT, APP, "any"), held()),
            (actor_of(TENANT, BESIDE_APP, "any"), held()),
        ],
        ..on_the_seam()
    };
    scripted::<ServedMachine>(seed, options, Heard::holding_ready_to_its_word(), script)
}
