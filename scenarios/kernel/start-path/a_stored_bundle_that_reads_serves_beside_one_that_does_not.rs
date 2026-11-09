//! covers = ["S-TENANT-05"]
//! route = "dst"
//!
//! What a node's store holds of a bundle is bytes, and they are read through the IR's one decoder. So what it makes of
//! them has to tell a good bundle from a bad one, one byte apart. Here one app is held as the true bytes of its bundle,
//! one as bytes that were never a bundle, and one as those same true bytes with one byte changed. The first serves as
//! its own bytes say, which is not what the others' table holds, and goes on serving after a restart and the seed's
//! faults. The other two fail alone, typed, along with their control actors, and neither holds the first one up.
use super::starting::{
    BUNDLE, CONTROL_POSITION, Heard, NODES, PAST_ANY_LEASE_MS, Run, actor_of, app, app_prefix, move_of, name,
    on_the_seam, read_of, scripted,
};
use crate::Ending;
use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::limits::{DepthLeft, FORM_DEPTH};
use temper_kernel::commit::Serving;
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_kernel::served::ServedMachine;
use temper_kernel::start::{AppStatus, StartFailure, StartStatus};
use temper_sim::{Failure, Options, Request, Step};

type Script = Run<ServedMachine>;

const TENANT: u128 = 3;
const GOOD_APP: u128 = 61;
const NOT_A_BUNDLE_APP: u128 = 62;
const ONE_BYTE_OFF_APP: u128 = 63;
const NOT_A_BUNDLE: &[u8] = b"these bytes were never a bundle";
/// How many moves the seed's workload asks for under its faults.
const WORKLOAD: usize = 20;

fn serving() -> Serving {
    Serving {
        bundle: BUNDLE.to_owned(),
        control_position: CONTROL_POSITION,
    }
}

/// The app these scenarios run, with `Hold` taken out: a table only its own bytes can have given it.
fn with_no_hold() -> App {
    let mut stored = app();
    stored.actions.retain(|one| one.name != name("Hold"));
    stored
}

/// The true bytes of a bundle, as IR is stored.
fn bytes_of(bundle: &App) -> Vec<u8> {
    let depth = || DepthLeft::of(FORM_DEPTH);
    value_to_ir_bytes(bundle, depth(), depth())
        .expect("this app has a form")
        .as_slice()
        .to_vec()
}

/// A bad bundle's actors and control actor can say why, and only that.
fn will_fail(run: &mut Script, app_id: u128) -> (String, String) {
    let order = actor_of(TENANT, app_id, "order");
    let control = format!("{}{CONTROL_ACTOR}", app_prefix(TENANT, app_id));
    run.heard.damaged(&order, StartFailure::MalformedBundle);
    run.heard.damaged(&control, StartFailure::MalformedBundle);
    (order, control)
}

/// Asked for, this actor's start fails as its bundle says, and its app stands so.
fn fails_alone(run: &mut Script, app_id: u128, order: &str, control: &str) -> Result<(), Failure> {
    run.ask_once(NODES[0], order, &read_of(order))?;
    let outcome = run.ask(NODES[0], order, &read_of(order))?.read_outcome();
    if !matches!(outcome, Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!(
            "{order}'s bundle can't be read, and a read of it was told {outcome:?}"
        ));
    }
    let failed = StartStatus::Failed {
        why: StartFailure::MalformedBundle,
    };
    if !run.statuses(order).iter().any(|(_, status)| *status == failed) {
        return run.fail(format!(
            "{order}'s bundle can't be read, and the nodes say {:?}",
            run.statuses(order)
        ));
    }
    stands_as(
        run,
        app_id,
        control,
        AppStatus::Failed {
            why: StartFailure::MalformedBundle,
        },
    )
}

fn stands_as(run: &mut Script, app_id: u128, control: &str, wanted: AppStatus) -> Result<(), Failure> {
    let on = run.a_node_up();
    run.sim.apply(Step::Load(on, control.to_owned()), &mut run.heard)?;
    run.sim.drive(&mut run.heard, |_| true, |_| false)?;
    run.pass(2 * PAST_ANY_LEASE_MS)?;
    let got = run.sim.world().app_status(&app_prefix(TENANT, app_id));
    if got != wanted {
        return run.fail(format!(
            "app {app_id} stands as {got:?}, and should stand as {wanted:?}, with its control actor's nodes saying {:?}",
            run.statuses(control)
        ));
    }
    Ok(())
}

/// The good app serves what its own bytes say: `Open` and not `Hold`.
fn serves_as_its_bytes_say(run: &mut Script, order: &str) -> Result<(), Failure> {
    let told = run.read(NODES[0], order)?;
    if !matches!(told, ReadOutcome::Found { .. }) {
        return run.fail(format!("{order}'s bundle reads, and a read of it was told {told:?}"));
    }
    if !run.is_ready(order) {
        return run.fail(format!(
            "{order}'s bundle reads, and no node reports it ready: {:?}",
            run.statuses(order)
        ));
    }
    let key = run.next_key();
    let fresh = format!("{order}-{key}");
    let hold = move_of("Hold", &fresh, &key);
    let ended = run.ask(NODES[1], &fresh, &hold)?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Refused { .. })) {
        return run.fail(format!(
            "{fresh}'s stored bundle has no Hold, and a Hold was told {:?}",
            ended.write_outcome()
        ));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let (not_a_bundle, not_a_bundle_control) = will_fail(run, NOT_A_BUNDLE_APP);
    let (one_byte_off, one_byte_off_control) = will_fail(run, ONE_BYTE_OFF_APP);

    let good = actor_of(TENANT, GOOD_APP, "order");
    let good_control = format!("{}{CONTROL_ACTOR}", app_prefix(TENANT, GOOD_APP));
    run.committed(NODES[0], &good, "Open")?;
    serves_as_its_bytes_say(run, &good)?;
    stands_as(run, GOOD_APP, &good_control, AppStatus::Ready)?;
    fails_alone(run, NOT_A_BUNDLE_APP, &not_a_bundle, &not_a_bundle_control)?;
    fails_alone(run, ONE_BYTE_OFF_APP, &one_byte_off, &one_byte_off_control)?;

    // A later start reads the same bytes the same way.
    run.every_node_restarts()?;
    for at in 0..WORKLOAD {
        run.heard.sends(Request {
            actor: good.clone(),
            body: move_of("Note", &good, &format!("work-{at}")),
        });
    }
    run.under_the_seeds_faults()?;
    serves_as_its_bytes_say(run, &good)?;
    stands_as(run, GOOD_APP, &good_control, AppStatus::Ready)?;
    fails_alone(run, NOT_A_BUNDLE_APP, &not_a_bundle, &not_a_bundle_control)?;
    fails_alone(run, ONE_BYTE_OFF_APP, &one_byte_off, &one_byte_off_control)
}

pub fn run(seed: u64) -> Ending {
    let true_bytes = bytes_of(&with_no_hold());
    let mut changed = true_bytes.clone();
    let middle = changed.len() / 2;
    changed[middle] ^= 0xff;
    let options = Options {
        stored_apps: vec![
            (actor_of(TENANT, GOOD_APP, "any"), true_bytes, serving()),
            (
                actor_of(TENANT, NOT_A_BUNDLE_APP, "any"),
                NOT_A_BUNDLE.to_vec(),
                serving(),
            ),
            (actor_of(TENANT, ONE_BYTE_OFF_APP, "any"), changed, serving()),
        ],
        ..on_the_seam()
    };
    scripted::<ServedMachine>(seed, options, Heard::holding_ready_to_its_word(), script)
}
