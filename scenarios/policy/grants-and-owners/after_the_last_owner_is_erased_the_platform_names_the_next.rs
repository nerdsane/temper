//! covers = ["S-POLICY-09"]
//! route = "dst"
//!
//! Once the last owner is erased, their grant stays on the log under a pseudonym no one can act as, no owner-only step
//! can be taken, and only the platform, at the tenant's request, records a new owner, as a grant move in the app's
//! control actor. Another's move to record one, or to give ownership, is refused, however it is asked: the erased id,
//! the person coming back under a new one, a holder of a role, an agent, an app and the anonymous caller. The platform
//! itself names no one while an owner lives, and no one but the platform says who was erased.
use super::owners::{
    Control, Installed, OWNER_ROLE, an_app, anonymous, called, install, news_of, scenario, the_platform,
};
use crate::Ending;
use crate::auth_caller_identity::{Claims, Stop, World, input, presenting};
use temper_ir::kinds::policy::{Grantable, RoleRef};
use temper_ir::kinds::principal::Principal;
use temper_ir::values::Value;
use temper_kernel::caller::CallerDoor;
use temper_kernel::platform::{PlatformAction, PlatformMachine, field};

fn erases(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<Installed, Stop> {
    let mut installed = install(world, door, seed)?;
    let ann = installed.people.ann.principal.id().clone();
    let log = installed.tenant.log.clone();
    world.platform(
        &log,
        PlatformAction::EraseUser,
        input([(field::USER, Value::User(ann.clone()))]),
    )?;
    installed.app.news = news_of(world, &installed.tenant, installed.app.id)?;

    // The same credential now yields another id, which is no one's owner.
    let now = world.now_ms();
    let claims = Claims::of("records", "subject-ann-oo01", now);
    let again = world.verified(door, &presenting(&installed.site.signed(&claims)), "ann, back")?;
    if *again.principal.id() == ann {
        return Err("an erased person's credential yields the id erased".into());
    }
    installed.ann_again = Some(again.principal);
    Ok(installed)
}

fn owners(run: &mut Control, installed: &Installed) -> Result<(), Stop> {
    let people = &installed.people;
    let ann_again = installed.ann_again.as_ref().ok_or("ann never came back")?;
    let (ann, bob, cara, dan) = (
        &people.ann.principal,
        &people.bob.principal,
        &people.cara.principal,
        &people.dan.principal,
    );
    let (mallory, for_ann) = (&people.mallory.principal, &people.for_ann.principal);
    let platform = the_platform();
    let (app, nobody) = (an_app(), anonymous());

    // The first thing the log told the actor makes ann the owner. She is still an owner until the second.
    let mut news = installed.app.news.iter();
    run.actor.clone_from(&installed.app.control);
    let first = news
        .next()
        .ok_or("the tenant's log told the control actor nothing of its first owner")?;
    let granted_at = run.committed_once(first, "the first owner")?;
    run.owners_are(&[ann])?;
    let diff = run.a_diff(ann)?;
    let role = Grantable::Role(RoleRef(called(OWNER_ROLE)));
    let give_role = run.give(mallory, role, ann);
    run.committed(&give_role, "an owner giving a role")?;

    // No one but the platform says who was erased.
    for (who, what) in [(bob, "a person"), (&nobody, "the anonymous caller")] {
        let erased = run.erased(ann, who);
        run.refused(&erased, &format!("{what} saying the owner was erased"))?;
    }
    run.owners_are(&[ann])?;

    // The erasure leaves no owner, and the grant where it was.
    let told = news.next().ok_or("an owner's erasure told the control actor nothing")?;
    run.committed_once(told, "an owner's erasure")?;
    run.owners_are(&[])?;
    let log = run.log()?;
    if !log.iter().any(|commit| commit.position == granted_at) {
        return Err(format!("the erased owner's grant at position {granted_at} is no longer on the log").into());
    }

    // No owner-only step, for anyone, and no one but the platform names the next.
    let others = [
        (ann, "the erased id"),
        (ann_again, "the erased person under a new id"),
        (cara, "another person"),
        (mallory, "the holder of a role called owner"),
        (for_ann, "an agent for the erased person"),
        (&app, "an app"),
        (&nobody, "the anonymous caller"),
    ];
    for (who, what) in others {
        run.may_do_nothing(who, &diff, what)?;
        let record = run.record_owner(cara, who);
        run.refused(&record, &format!("{what} recording a new owner"))?;
        let record = run.record_owner(who, who);
        run.refused(&record, &format!("{what} recording itself the owner"))?;
    }
    let accept = run.accept(&diff, &platform);
    run.refused(&accept, "the platform accepting a diff")?;
    let give = run.give_owner(cara, &platform);
    run.refused(&give, "the platform giving ownership by an owner's move")?;
    run.owners_are(&[])?;

    // The platform records the next, once, and she is what ann was.
    let record = run.record_owner(cara, &platform);
    run.committed_once(&record, "the platform recording a new owner")?;
    run.owners_are(&[cara])?;
    let accept = run.accept(&diff, cara);
    run.committed(&accept, "the new owner's yes")?;
    let diff = run.a_diff(cara)?;
    run.may_do_nothing(ann, &diff, "the erased id")?;
    run.may_do_nothing(ann_again, &diff, "the erased person under a new id")?;

    // It names no one while she lives, and one erased of two leaves the other.
    let record = run.record_owner(dan, &platform);
    run.refused(&record, "the platform recording an owner for an app with one")?;
    let add = run.give_owner(dan, cara);
    run.committed(&add, "an owner adding an owner")?;
    let erased = run.erased(cara, &platform);
    run.committed(&erased, "the platform saying one of two owners was erased")?;
    run.owners_are(&[dan])?;
    let record = run.record_owner(cara, &platform);
    run.refused(&record, "the platform recording an owner for an app with one left")?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scenario(seed, erases, owners)
}
