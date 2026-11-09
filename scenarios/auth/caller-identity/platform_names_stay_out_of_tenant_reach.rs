//! covers = ["S-AUTH-03"]
//! route = "dst"
//!
//! No tenant bundle can declare or invoke a platform name: admission rejects a bundle that names a platform hook
//! (GenerateCedarPolicy, L2-099), declares a platform type (a permit on AgentCredential minted an operator,
//! L2-102), or claims a reserved route prefix (L2-097, L2-L10), wherever in the bundle it does so, and a bundle
//! with none of them is admitted. A tenant's credential can't write its way in either: its own platform log
//! refuses its people what only the platform writes (#73), for that alone and on a request complete in every other
//! way, and the other tenant's policies and log do not move.
use super::world::{
    Claims, Issuer, Marks, Stop, World, door_of, ended, in_a_world, input, name, notes, pair_of, presenting, text,
    user, with_faults,
};
use crate::Ending;
use temper_check::loader_checks::{Ceilings, Problem, check_app};
use temper_ir::kinds::App;
use temper_ir::kinds::door::{
    Door, KeyHandle, KeyPlace, PLATFORM_HOOKS, PLATFORM_TYPES, RESERVED_ROUTE_PREFIXES, Route, Verifier,
};
use temper_ir::limits::Milliseconds;
use temper_kernel::caller::CallerDoor;
use temper_kernel::platform::{PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply, app_value, field};

fn ceilings() -> Ceilings {
    Ceilings {
        destination_deadline: Milliseconds(60_000),
    }
}

fn with_action_called(called: &str) -> App {
    let mut app = notes();
    let mut action = app.actions[4].clone();
    action.name = name(called);
    app.actions.push(action);
    app
}

fn with_record_called(called: &str) -> App {
    let mut app = notes();
    let mut record = app.records[0].clone();
    record.name = name(called);
    app.records.push(record);
    app
}

fn with_timer_called(called: &str) -> App {
    let mut app = notes();
    let mut timer = app.timers[0].clone();
    timer.name = name(called);
    app.timers.push(timer);
    app
}

fn with_route_at(path: &str) -> App {
    let mut app = notes();
    app.doors = vec![
        Door::KeyHandle(KeyHandle {
            name: name("hook_key"),
            place: KeyPlace::Header("X-Key".to_owned()),
        }),
        Door::Route(Route {
            name: name("hook"),
            path: path.to_owned(),
            verifier: Verifier {
                name: name("hmac_sha256"),
                key: name("hook_key"),
            },
            action: name("Write"),
        }),
    ];
    app
}

fn admission(world_said: &str, app: &App) -> Result<(), Stop> {
    check_app(app, &ceilings()).map_err(|why| format!("{world_said} was refused: {why:?}").into())
}

fn refused_as_platform_name(what: &str, app: &App) -> Result<(), Stop> {
    match check_app(app, &ceilings()) {
        Err(refusal) if matches!(refusal.problem, Problem::NamesPlatform(_)) => Ok(()),
        other => Err(format!("{what} should have been refused for naming the platform, and got {other:?}").into()),
    }
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    // Admission.
    admission("a bundle with no platform name", &notes())?;
    admission("a bundle with a route of its own", &with_route_at("/tracker/hook"))?;
    if !PLATFORM_HOOKS.contains(&"GenerateCedarPolicy") {
        return Err("the platform's hooks do not name GenerateCedarPolicy".into());
    }
    for hook in PLATFORM_HOOKS {
        refused_as_platform_name(&format!("an action named {hook}"), &with_action_called(hook))?;
        refused_as_platform_name(&format!("a timer named {hook}"), &with_timer_called(hook))?;
    }
    for platform_type in PLATFORM_TYPES {
        refused_as_platform_name(
            &format!("a record named {platform_type}"),
            &with_record_called(platform_type),
        )?;
    }
    for prefix in RESERVED_ROUTE_PREFIXES {
        let app = with_route_at(&format!("{prefix}hook"));
        match check_app(&app, &ceilings()) {
            Err(refusal) if matches!(refusal.problem, Problem::ClaimsReservedRoute(_)) => {}
            other => return Err(format!("a route under {prefix} should have been refused, and got {other:?}").into()),
        }
    }

    let [ours, theirs] = [world.tenant()?, world.tenant()?];
    let site = Issuer::drawn(seed, "https://ours.example/site", 1);
    let other = Issuer::drawn(seed, "https://theirs.example/site", 1);
    world.bind(&ours, &site, "records", Marks::PEOPLE)?;
    world.bind(&theirs, &other, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = world.verified(
        door,
        &presenting(&site.signed(&Claims::of("records", "subject-ann-1234", now))),
        "ann",
    )?;
    let theirs_before = world.log_of(&theirs.log)?;

    // What each ask below would need, so that all that can stop it is who asks.
    let mine = Issuer::drawn(seed, "https://mine.example/", 1);
    let claim = world.claim(&ours, &pair_of(&mine, "records"))?;
    let bind_mine = world.bind_input(&mine, "records", Marks::PEOPLE, claim);
    let hers = world.app_by(&ours, &ann, "hers")?;

    // A tenant's own credential writes none of what is the platform's, in its own tenant's log.
    let stored = [
        (
            PlatformAction::RecordIdentity,
            input([
                (field::USER, user(ann.principal.id())),
                (field::ISSUER, text(&site.name)),
            ]),
        ),
        (PlatformAction::BindIssuer, bind_mine),
        (
            PlatformAction::RecordVaultEntry,
            input([(field::APP, app_value(hers)), (field::HANDLE, text("stolen"))]),
        ),
        (PlatformAction::DeleteTenant, vec![]),
    ];
    let log_before = world.log_of(&ours.log)?.len();
    for (action, asked) in stored {
        match world.by(&ours.log, &ann, action, asked)? {
            PlatformReply::Refused {
                reason: PlatformRefusal::NotAllowed,
                ..
            } => {}
            other => return Err(format!("{} by a tenant's person got {other:?}", action.word()).into()),
        }
    }
    if world.log_of(&ours.log)?.len() != log_before {
        return Err("a tenant's person wrote to what only the platform writes".into());
    }

    // The other tenant saw none of it.
    if world.log_of(&theirs.log)? != theirs_before {
        return Err("the other tenant's log moved".into());
    }
    world.under_faults_with(&ours, &ann)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
