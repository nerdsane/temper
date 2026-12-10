//! A start that fails on its app's bundle costs nothing per ask (S-TENANT-05, DST-FINDINGS 281). A node whose bundle of
//! an app reads as no bundle fails that app's actors alone, each with a typed status; what it must not do is claim the
//! actor and restore it on every ask only to fail it again. On the staging node, 23 November, an app admitted under IR
//! 17 on a node reading IR 18: 120 asks wrote 240 snapshots, 423 MB, its actors' epochs went from e9 to e70, and each
//! next ask claimed again, since nothing remembered the failure (a start claims an epoch, restores and writes its first
//! snapshot, fails in its hook, and its close forces a second).
//!
//! The run is the storm's, its suite's apps installed before the seed's faults and those faults then begun
//! (`Run::start_set_up_before_the_faults`). Under them, the first tenant's person makes an app of their own at a node's
//! front. As soon as the tenant's log has said it made the app and the app's data key is on the store, the make carried
//! out, before the API asks the app's control actor anything, every node up is restarted holding bytes for that app
//! that don't read as a bundle, as a node reading a newer IR holds an app admitted under an older one
//! (`Sim::stored_from_now`, which each node reads as it boots, as it reads `Options::stored_apps`); a node down boots
//! so later. So the control actor was never claimed, and it fails whatever it is asked, as every actor of an app whose
//! bundle its node can't read does. The person proposes a bundle to it, a lease apart, once through each node's front
//! in turn, each proposal driven to its end, until `TOLD` of the API's asks of the control actor were answered at a
//! node's request handler or `ASKS` proposals were made; at least one must be. No ask may claim it: from the restart to a lease
//! after the last ask its owner record names no epoch and the bucket holds none of its files. An ask the request handler answered
//! ends as its handler's failure, in the view the request handler tells of the app (`INTERCEPTED`, with its tenant and app),
//! which is the sign it was told the bundle is none; an ask a fault ended is told what the fault said. If no ask ended
//! in the request handler's view, nothing was tested, and the run fails.
//!
//! A node that follows its apps' pointers answers so only where the actor would fail anyway: the bundle the node holds
//! is the one it would serve under. An actor whose node's pointer names another bundle goes on to it, since that bundle
//! may read; a node in a later life holding a readable bundle serves the app again (W-ir17-upgrade-red's hook, held for
//! Sesh, would let a run show that).
//!
//! check = "a_failed_start_costs_nothing_per_ask"
//! covers = ["S-TENANT-05"]
//! route = "dst"

use temper_check::gate::bundle_hash;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::{Name, Value};
use temper_ir::views::{Shown, View};
use temper_kernel::commit::Serving;
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::keys::{KeyId, KeyTable, RootKey};
use temper_kernel::platform::{PlatformReply, field};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::seal::KeyMaterial;
use temper_sim::{Event, Failure, NodeView, SendError, Step};

use super::apps;
use super::caller::{Claims, Issuer};
use super::front;
use super::storm::{AUDIENCE, Run, person_of};
use crate::Ending;
use crate::client::To;

/// How many of the API's asks of the control actor answered at a node's request handler stop the run: enough that a claim per ask
/// shows as a count, not a fault. At least one must be.
const TOLD: usize = 4;
/// How many times the person asks for the app at most, and how many proposals they make at most, a lease apart, for
/// `TOLD` asks to reach a request handler under the faults.
const ASKS: usize = 200;
/// What each node holds of the app: bytes the IR's one decoder reads as no bundle.
const NOT_A_BUNDLE: &[u8] = b"not a bundle";
/// What a node's request handler tells of an actor's app when it answers an ask because the actor's start fails on the bundle the
/// node holds (temper-host's intercept.rs).
const INTERCEPTED: &str = "intercept: an actor's start fails on this node's bundle, so its intercept answered";

/// The run, its suite's apps installed before the seed's faults and those faults then begun.
pub fn run_of(seed: u64) -> Result<Run, Ending> {
    Run::start_set_up_before_the_faults(seed, vec![])
}

pub fn asked_and_never_claimed(run: &mut Run) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(wrong(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let Some((app, control)) = made_unread(run, &person)? else {
        return Err(wrong(
            run,
            format!("nothing tested: the tenant's log said it made the app in none of {ASKS} asks under the faults"),
        ));
    };
    never_claimed(run, &control, "the app's making")?;
    let path = format!("/apps/{app}/bundles");
    for ask in 0..ASKS {
        if intercepted(run, &control) >= TOLD {
            return last_ask_held(run, &control);
        }
        lease_passes(run)?;
        let up = up_nodes(run);
        let Some(node) = ask.checked_rem(up.len()).and_then(|at| up.get(at)).copied() else {
            continue;
        };
        let (key, body) = (format!("propose-{ask}"), format!("proposed-{ask}"));
        let proposal = front::post(&path, &key, Some(&signed(run, &person)), &body);
        run.once_at_a_front(node, proposal)?;
        never_claimed(run, &control, &format!("ask {} of {ASKS}", ask.saturating_add(1)))?;
    }
    if intercepted(run, &control) > 0 {
        return last_ask_held(run, &control);
    }
    let ended: Vec<String> = asks_of(run, &control)
        .map(|ended| match ended {
            Some(Event::NotAnswered { error, .. }) => error.clone(),
            Some(_) => "answered".to_owned(),
            None => "with no end".to_owned(),
        })
        .collect();
    Err(wrong(
        run,
        format!(
            "nothing tested: none of the API's asks of the control actor of an app no node can read, in {ASKS} \
             proposals, was answered at a node's request handler; they ended {ended:?}"
        ),
    ))
}

/// A lease after the last ask, so a claim that lands after its front answered is caught, and then the counter's move.
fn last_ask_held(run: &mut Run, control: &str) -> Result<(), Failure> {
    lease_passes(run)?;
    never_claimed(run, control, "a lease after the last ask")?;
    the_counter_moves(run)
}

/// A start of a fresh record of the first tenant's counter, under the seed's faults, whatever they make of it, so the
/// suite's one quiet phase (quiet.rs), which follows, holds a move of the run's to its end, as verdict_end.rs does.
fn the_counter_moves(run: &mut Run) -> Result<(), Failure> {
    let Some(place) = run.places.first().and_then(|tenant| tenant.counter) else {
        return Err(wrong(
            run,
            "nothing tested: the first tenant's counter was not installed".to_owned(),
        ));
    };
    let input = vec![("from_count".to_owned(), apps::int(0))];
    let start = apps::a_move(
        place,
        ("Counter", "after-the-failed-starts"),
        ("start", input),
        apps::caller(place.tenant, CallerKind::Person),
        "after-the-failed-starts-start",
    )
    .map_err(|why| wrong(run, why))?;
    run.wrote(&start.actor, (place, "Counter", "after-the-failed-starts"));
    run.ask(To::Any, &start)?;
    Ok(())
}

/// The person's app, asked for once at a time at a node's front under one key, a lease apart, until the tenant's log
/// says it made it and its data key is on the store: then, before the asking shell's next turn, every node up restarted
/// holding what reads as no bundle of it, and the request driven to its end. The app's id and its control actor's name.
fn made_unread(run: &mut Run, person: &(Issuer, String)) -> Result<Option<(String, String)>, Failure> {
    for at in 0..ASKS {
        if at > 0 {
            lease_passes(run)?;
        }
        let up = up_nodes(run);
        let Some(node) = at.checked_rem(up.len()).and_then(|one| up.get(one)).copied() else {
            continue;
        };
        let request = front::post(
            "/apps",
            "unread-app",
            Some(&signed(run, person)),
            r#"{"readable_name":"unread"}"#,
        );
        let caller = run.front.once_at(node, None, request);
        let mut made = None;
        loop {
            let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
            // A front's shell takes what it heard only at its next turn, so the restart comes before its next ask.
            // A restart before the key is stored would leave the make undone, which is not this check's.
            if made.is_none()
                && let Some((app, actors)) = told_made(run, caller)
                && key_stored(run, &actors)
            {
                let control = format!("{actors}{CONTROL_ACTOR}");
                held_unread_on_every_node(run, &control)?;
                made = Some((app, control));
            }
            if !driven.over.is_empty() || run.front.in_flight() == 0 {
                break;
            }
        }
        if made.is_some() {
            return Ok(made);
        }
    }
    Ok(None)
}

/// What this caller's ask of its tenant's log was answered, if it said it made an app: the app's id and its actors'
/// prefix.
fn told_made(run: &Run, caller: u64) -> Option<(String, String)> {
    run.judge.heard.as_slice().iter().find_map(|heard| {
        (heard.front_request == Some(caller)).then_some(())?;
        let replied = heard.ended.as_ref()?.call_ended()?.1.reply()?;
        let PlatformReply::Applied { made, .. } = PlatformReply::from_bytes(replied).ok()? else {
            return None;
        };
        let text = |word: &str| match made.get(&Name::parse(word).ok()?)? {
            Value::Text(text) => Some(text.to_string()),
            _ => None,
        };
        Some((text(field::APP)?, text(field::ACTORS)?))
    })
}

/// The app's data key is on the store under the object production's key table names for it, or the run keeps no vault.
fn key_stored(run: &Run, actors: &str) -> bool {
    let world = run.sim.world();
    let Some((cluster, root)) = world.vault_configured() else {
        return true;
    };
    let control = format!("{actors}{CONTROL_ACTOR}");
    let (Ok(table), Ok(RunningScope::Actor(actor))) = (
        KeyTable::new(cluster, RootKey::from_configuration(KeyMaterial::from_bytes(root))),
        mint_running(&control),
    ) else {
        return false;
    };
    let object = format!("/{}", table.object_of(&KeyId::of_app(&actor.app())));
    world.store_objects().keys().any(|target| target.ends_with(&object))
}

/// Every node finds bytes that read as no bundle of this actor's app from now on, and each node up is restarted to hold
/// them; one down holds them when it boots.
fn held_unread_on_every_node(run: &mut Run, control: &str) -> Result<(), Failure> {
    let serving = Serving {
        bundle: bundle_hash(NOT_A_BUNDLE),
        control_position: 0,
    };
    run.sim
        .stored_from_now(control, NOT_A_BUNDLE, serving)
        .map_err(|why| wrong(run, why))?;
    for node in up_nodes(run) {
        run.apply(Step::Crash(node))?;
        // The seed's schedule may bring it back first, as a supervisor does.
        if !up_nodes(run).contains(&node) {
            run.apply(Step::Boot(node))?;
        }
    }
    Ok(())
}

/// The control actor was never claimed: its owner record names no epoch, and the bucket holds none of its files.
fn never_claimed(run: &Run, control: &str, after: &str) -> Result<(), Failure> {
    let world = run.sim.world();
    let epoch = world.owner_epoch(control);
    let files = world.stored_files(control);
    if epoch.is_none() && files.is_empty() {
        return Ok(());
    }
    let snapshots = files.iter().filter(|file| file.snapshot).count();
    Err(wrong(
        run,
        format!(
            "after {after}, the control actor of an app whose bundle no node can read was claimed: its owner record \
             names epoch {epoch:?}, and the bucket holds {} of its files, {snapshots} of them snapshots, for a start \
             that could only fail",
            files.len()
        ),
    ))
}

/// How many of the API's asks of the control actor ended as their handler's failure in the view the request handler tells of its
/// app, as `tell_of` writes it: its tenant and its app.
fn intercepted(run: &Run, control: &str) -> usize {
    let mut parts = control.split('-');
    let names = (parts.next().map(Name::parse), parts.next().map(Name::parse));
    let (Some(Ok(tenant)), Some(Ok(app))) = names else {
        return 0;
    };
    let fields = [("tenant", Shown::Name(&tenant)), ("app", Shown::Name(&app))];
    let view = View {
        what: INTERCEPTED,
        fields: &fields,
    }
    .to_string();
    asks_of(run, control)
        .filter(
            |ended| matches!(ended, Some(Event::NotAnswered { told: SendError::Handler(said), .. }) if *said == view),
        )
        .count()
}

/// How each ask of this actor the client made ended, or that it has not.
fn asks_of<'a>(run: &'a Run, actor: &'a str) -> impl Iterator<Item = Option<&'a Event>> {
    let judge = &run.judge;
    judge
        .heard
        .as_slice()
        .iter()
        .chain(&judge.asking)
        .filter(move |heard| heard.actor == actor)
        .map(|heard| heard.ended.as_ref())
}

/// The person's credential, signed now.
fn signed(run: &Run, (issuer, subject): &(Issuer, String)) -> String {
    issuer.signed(&Claims::of(AUDIENCE, subject, run.sim.world().elapsed_ms()))
}

/// A lease passes on every node, as a client asks again a lease later.
fn lease_passes(run: &mut Run) -> Result<(), Failure> {
    let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
    run.sim.pass(lease_ms, &every, &mut run.judge)
}

/// The nodes up now.
fn up_nodes(run: &Run) -> Vec<u64> {
    run.sim.world().nodes().iter().map(NodeView::id).collect()
}

fn wrong(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
