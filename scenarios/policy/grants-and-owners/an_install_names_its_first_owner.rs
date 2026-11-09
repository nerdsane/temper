//! covers = ["S-POLICY-09"]
//! route = "dst"
//!
//! An app's first owner is the person who installed it, or for whom an agent did, the person coming only from the
//! verified credential. So a create-app by an agent for no person, an app, the anonymous caller or the platform is
//! refused and tells no control actor anything, and an input that names an owner is refused as well. What the commit
//! tells the control actor is one move however often it comes, it makes that person an owner and no one else, the
//! agent is not one, and until it comes no one, the coming owner included, can make themselves one.
use super::owners::{Control, Installed, an_app, anonymous, install, one_app, scenario, the_platform};
use crate::Ending;
use crate::auth_caller_identity::{Stop, World, input, pair_of, text};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{OpaqueId, Value};
use temper_kernel::caller::CallerDoor;
use temper_kernel::platform::{PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, field};

fn create_refused(
    world: &mut World<PlatformMachine>,
    installed: &Installed,
    principal: Principal,
    under_apps: bool,
    asked: Vec<(String, Value)>,
    what: &str,
) -> Result<(), Stop> {
    let log = installed.tenant.log.clone();
    let before = world.log_of(&log)?.len();
    let request = PlatformRequest {
        key: world.key(),
        action: PlatformAction::CreateApp,
        input: asked,
        principal,
        verified_under: under_apps.then(|| pair_of(&installed.site, "apps")),
    };
    match world.answer(&log, &request)? {
        PlatformReply::Refused { .. } => {}
        other => return Err(format!("{what} must be refused, and it answered {other:?}").into()),
    }
    let now = world.log_of(&log)?.len();
    if now == before {
        Ok(())
    } else {
        Err(format!("{what} was refused, and took the tenant's log from {before} rows to {now}").into())
    }
}

fn installs(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<Installed, Stop> {
    let mut installed = install(world, door, seed)?;
    let named = |readable: &str| input([(field::READABLE_NAME, text(readable))]);
    let for_nobody = Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-of-nobody".to_owned()),
        None,
    );
    create_refused(
        world,
        &installed,
        for_nobody,
        true,
        named("no_a"),
        "an agent for no person's create-app",
    )?;
    create_refused(world, &installed, an_app(), true, named("no_b"), "an app's create-app")?;
    create_refused(
        world,
        &installed,
        anonymous(),
        false,
        named("no_c"),
        "the anonymous caller's create-app",
    )?;
    create_refused(
        world,
        &installed,
        the_platform(),
        false,
        named("no_d"),
        "the platform's create-app",
    )?;
    let ann = installed.people.ann.principal.clone();
    let bob = Value::User(installed.people.bob.principal.id().clone());
    let naming = input([(field::READABLE_NAME, text("no_e")), ("owner", bob)]);
    let log = installed.tenant.log.clone();
    let key = world.key();
    let under = installed.people.ann.verified_under.clone();
    let asked = PlatformRequest {
        key,
        action: PlatformAction::CreateApp,
        input: naming,
        principal: ann,
        verified_under: under,
    };
    if !matches!(world.answer(&log, &asked)?, PlatformReply::Refused { .. }) {
        return Err("a create-app whose input names an owner must be refused".into());
    }

    // An agent installs for bob, under the binding that manages apps.
    let by_agent = world.app_by(&installed.tenant, &installed.people.for_bob, "bobs")?;
    let tenant = installed.tenant.clone();
    installed.more.push(one_app(world, &tenant, by_agent)?);
    installed.app = one_app(world, &tenant, installed.app.id)?;
    Ok(installed)
}

fn owners(run: &mut Control, installed: &Installed) -> Result<(), Stop> {
    let people = &installed.people;
    let (ann, bob, cara) = (&people.ann.principal, &people.bob.principal, &people.cara.principal);
    let for_ann = &people.for_ann.principal;
    let for_bob = &people.for_bob.principal;

    // Before the commit's news, no caller makes itself the owner.
    run.actor.clone_from(&installed.app.control);
    run.owners_are(&[])?;
    for (who, what) in [(ann, "ann"), (for_ann, "an agent for ann"), (cara, "cara")] {
        let record = run.record_owner(who, who);
        run.refused(&record, &format!("{what} recording itself as an owner"))?;
        let give = run.give_owner(who, who);
        run.refused(&give, &format!("{what} giving itself ownership of an app with none"))?;
    }
    run.owners_are(&[])?;

    // A person's install.
    run.hears(&installed.app)?;
    run.owners_are(&[ann])?;
    let diff = run.a_diff(ann)?;
    let accept = run.accept(&diff, ann);
    run.committed(&accept, "the first owner's yes")?;
    run.may_do_nothing(cara, &diff, "another person")?;
    run.may_do_nothing(for_ann, &diff, "an agent for the owner")?;

    // An agent's install makes the person it acts for the owner, and the agent none.
    let theirs = installed.more.first().ok_or("the agent made no app")?;
    run.hears(theirs)?;
    run.owners_are(&[bob])?;
    let diff = run.a_diff(bob)?;
    run.may_do_nothing(for_bob, &diff, "the agent that installed it")?;
    let accept = run.accept(&diff, bob);
    run.committed(&accept, "the person the agent installed for saying yes")?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scenario(seed, installs, owners)
}
