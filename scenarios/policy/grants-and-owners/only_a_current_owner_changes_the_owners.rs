//! covers = ["S-POLICY-09"]
//! route = "dst"
//!
//! The owners change only by a journaled move a current owner makes, and any one owner is enough. Another person, an
//! agent for an owner, an app, the anonymous caller and the platform, while an owner lives, each change nothing and
//! add no row. An owner who is removed can do nothing from then on, and a repeat of a move under its key is one move.
//! Owners are no policy text: changing them is no deploy, and the pointer stays where it was (v1 wrote owner ids into
//! policy text, a commit each).
use super::owners::{Control, Installed, an_app, anonymous, install, scenario, the_platform};
use crate::Ending;
use crate::auth_caller_identity::Stop;
use temper_kernel::control::{ControlRefusal, ControlReply, ControlRequest};

/// What the pointer names, and where.
fn pointer(run: &mut Control) -> Result<(String, u64), Stop> {
    match run.ask(&ControlRequest::Pointer)? {
        ControlReply::Pointer { bundle, position } => Ok((bundle, position)),
        other => Err(format!("the pointer was asked for, and it answered {other:?}").into()),
    }
}

fn owners(run: &mut Control, installed: &Installed) -> Result<(), Stop> {
    let people = &installed.people;
    let (ann, bob, cara) = (&people.ann.principal, &people.bob.principal, &people.cara.principal);
    let for_ann = &people.for_ann.principal;
    run.hears(&installed.app)?;
    run.owners_are(&[ann])?;
    let diff = run.a_diff(ann)?;
    let served = pointer(run)?;

    // No one else changes them, or says yes for them.
    let (app, nobody, platform) = (an_app(), anonymous(), the_platform());
    let others = [
        (bob, "another person"),
        (for_ann, "an agent for the owner"),
        (&app, "an app"),
        (&nobody, "the anonymous caller"),
        (&platform, "the platform"),
    ];
    for (who, what) in others {
        run.may_do_nothing(who, &diff, what)?;
    }
    for (who, what) in others {
        let give = run.give_owner(cara, who);
        run.refused(&give, &format!("{what} making another an owner"))?;
    }
    run.owners_are(&[ann])?;

    // The platform names no owner while an app has one.
    let record = run.record_owner(cara, &platform);
    let reason = run.refused(&record, "the platform recording an owner for an app with one")?;
    if reason != ControlRefusal::HasOwners {
        return Err(format!("the platform was refused for {reason:?}, and the app has an owner").into());
    }

    // A current owner adds one, once however often it is asked, and either one is enough from then on.
    let add = run.give_owner(bob, ann);
    run.committed_once(&add, "an owner adding an owner")?;
    run.owners_are(&[ann, bob])?;
    let by_bob = run.accept(&diff, bob);
    run.committed(&by_bob, "the second owner's yes, alone")?;
    let remove = run.take_owner(ann, bob);
    run.committed_once(&remove, "an owner removing another")?;
    run.owners_are(&[bob])?;

    // Who was removed can do nothing, and can't come back by their own move.
    let diff = run.a_diff(bob)?;
    run.may_do_nothing(ann, &diff, "a removed owner")?;
    let back = run.give_owner(ann, bob);
    run.committed(&back, "an owner adding back one removed")?;
    run.owners_are(&[ann, bob])?;

    let now = pointer(run)?;
    if now != served {
        return Err(format!("changing the owners moved the pointer from {served:?} to {now:?}").into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scenario(seed, install, owners)
}
