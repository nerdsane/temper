//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! A binding is what it was bound with, and a rotation changes its keys and nothing else: the kinds it lists, the app
//! it is bound to and its marks all stay, on the log and at the door. It can be bound only to an app that stands: one
//! no log made is refused, and so is one that is gone. A credential of a pair bound to one app is good for that app, so
//! it makes, renames and deletes no app, though its binding signs people in and the same person may under another pair.
use super::world::{
    Claims, Issuer, Marks, Stop, Tenant, World, door_of, ended, in_a_world, input, name, pair_input, pair_of,
    presenting, text, the_platform, user, with_faults,
};
use crate::Ending;
use temper_ir::values::Value;
use temper_kernel::caller::{Arrival, CallerDoor, CallerRefusal};
use temper_kernel::platform::{
    AppId, PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply, PlatformRequest, app_value, field,
};

const AUDIENCE: &str = "records";
const ANN: &str = "subject-ann-3141";
const REVIEWER: &str = "reviewer";
/// An app no log made.
const NEVER_MADE: u128 = 271_828;

/// What it answered, which must be this refusal.
fn refused_for(reply: PlatformReply, said: &str, wanted: fn(&PlatformRefusal) -> bool) -> Result<(), Stop> {
    match &reply {
        PlatformReply::Refused { reason, .. } if wanted(reason) => Ok(()),
        other => Err(format!("{said} answered {other:?}").into()),
    }
}

fn is_not_allowed(reason: &PlatformRefusal) -> bool {
    *reason == PlatformRefusal::NotAllowed
}

/// A binding that names this app can't be made, and its claim is left standing for no one.
fn no_binding_to(
    world: &mut World<PlatformMachine>,
    tenant: &Tenant,
    seed: u64,
    (called, app): (&str, AppId),
    wanted: fn(&PlatformRefusal) -> bool,
) -> Result<(), Stop> {
    let issuer = Issuer::drawn(seed, &format!("https://acme.example/{called}"), 1);
    let claim = world.claim(tenant, &pair_of(&issuer, AUDIENCE))?;
    let mut asked = world.bind_input(&issuer, AUDIENCE, Marks::PEOPLE, claim);
    asked.push((field::APP.to_owned(), app_value(app)));
    let request = PlatformRequest {
        key: world.key(),
        action: PlatformAction::BindIssuer,
        input: asked,
        principal: the_platform(),
        verified_under: None,
    };
    let reply = world.answer(&tenant.log, &request)?;
    refused_for(reply, &format!("a binding to {called}"), wanted)
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let open_site = Issuer::drawn(seed, "https://acme.example/open", 1);
    world.bind(&tenant, &open_site, AUDIENCE, Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = world.verified(
        door,
        &presenting(&open_site.signed(&Claims::of(AUDIENCE, ANN, now))),
        "ann",
    )?;
    let ours = world.app_by(&tenant, &ann, "ours")?;
    let theirs = world.app_by(&tenant, &ann, "theirs")?;
    let gone = world.app_by(&tenant, &ann, "gone")?;
    world.platform(
        &tenant.log,
        PlatformAction::DeleteApp,
        input([(field::APP, app_value(gone))]),
    )?;

    // Only to an app that stands.
    no_binding_to(world, &tenant, seed, ("never-made", AppId::new(NEVER_MADE)), |reason| {
        *reason == PlatformRefusal::NoSuch
    })?;
    no_binding_to(world, &tenant, seed, ("gone", gone), |reason| {
        *reason == PlatformRefusal::Gone
    })?;

    // A binding with a list, an app and one mark, and a rotation of it.
    let site = Issuer::drawn(seed, "https://acme.example/bound", 1);
    let claim = world.claim(&tenant, &pair_of(&site, AUDIENCE))?;
    let mut asked = world.bind_input(&site, AUDIENCE, Marks::PEOPLE, claim);
    asked.push((field::APP.to_owned(), app_value(ours)));
    asked.push((field::AGENT_KINDS.to_owned(), Value::List(vec![text(REVIEWER)])));
    world.platform(&tenant.log, PlatformAction::BindIssuer, asked)?;
    let rotated = Issuer::drawn(seed, "https://acme.example/bound", 2);
    let mut rotate = pair_input(&pair_of(&site, AUDIENCE));
    rotate.push((field::KEYS.to_owned(), rotated.keys()));
    world.platform(&tenant.log, PlatformAction::RotateKeys, rotate)?;
    let read_it = PlatformRequest {
        key: world.key(),
        action: PlatformAction::ReadBinding,
        input: pair_input(&pair_of(&site, AUDIENCE)),
        principal: the_platform(),
        verified_under: None,
    };
    let PlatformReply::Found { fact: read, .. } = world.answer(&tenant.log, &read_it)? else {
        return Err("a binding that was made did not read".into());
    };
    let held = |word: &str| read.get(&name(word)).cloned();
    if held(field::KEYS) != Some(rotated.keys()) {
        return Err("a rotation left its binding's keys as they were".into());
    }
    if held(field::AGENT_KINDS) != Some(Value::List(vec![text(REVIEWER)])) {
        return Err(format!("a rotation left a binding's kinds at {:?}", held(field::AGENT_KINDS)).into());
    }
    if held(field::APP) != Some(app_value(ours)) {
        return Err(format!("a rotation left a binding's app at {:?}", held(field::APP)).into());
    }
    if held(field::MANAGES_APPS) != Some(Value::Bool(false)) || held(field::SIGNS_PEOPLE_IN) != Some(Value::Bool(true))
    {
        return Err(format!("a rotation changed a binding's marks: {read:?}").into());
    }

    // And at the door, under the new key: its kinds are read, and its app is the one it is good for.
    let now = world.now_ms();
    let program = rotated.signed(
        &Claims::of(AUDIENCE, ANN, now)
            .by_program("a-program")
            .saying("agent_kind", REVIEWER),
    );
    let at = |app: AppId, credential: &str| Arrival {
        app: Some(app),
        ..presenting(credential)
    };
    let agent = world.verified(door, &at(ours, &program), "a program of the bound pair")?;
    if agent.agent_kind != Some(name(REVIEWER)) {
        return Err(format!("a rotation lost a kind at the door: {:?}", agent.agent_kind).into());
    }
    world.refused(
        door,
        &at(theirs, &program),
        "a program of the bound pair at another app",
        CallerRefusal::BoundToAnotherApp,
    )?;

    // A pair bound to one app makes and changes no app.
    let person = rotated.signed(&Claims::of(AUDIENCE, ANN, now));
    let bound = world.verified(door, &at(ours, &person), "a person of the bound pair")?;
    let tries = [
        (
            PlatformAction::CreateApp,
            input([(field::READABLE_NAME, text("another"))]),
        ),
        (
            PlatformAction::RenameApp,
            input([(field::APP, app_value(ours)), (field::READABLE_NAME, text("renamed"))]),
        ),
        (PlatformAction::DeleteApp, input([(field::APP, app_value(ours))])),
    ];
    for (action, asked) in tries {
        let reply = world.by(&tenant.log, &bound, action, asked)?;
        refused_for(
            reply,
            &format!("{} under a pair bound to one app", action.word()),
            is_not_allowed,
        )?;
    }

    // What the door reads of who a caller is, it reads as the platform, and no one reads it as themselves.
    let standing = input([(field::USER, user(ann.principal.id()))]);
    let reply = world.by(&tenant.log, &ann, PlatformAction::ReadStanding, standing)?;
    refused_for(reply, "a person's own standing", is_not_allowed)?;
    world.under_faults_with(&tenant, &ann)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
