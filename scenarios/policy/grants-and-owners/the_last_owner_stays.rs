//! covers = ["S-POLICY-09"]
//! route = "dst"
//!
//! No move removes the last owner. The last owner taking their own grant is refused with a typed reason and adds no
//! row, however often it is asked, with two owners either can remove the other but not then themselves, and an erased
//! owner's grant counts for nothing here, so the one owner left is the last.
use super::owners::{Control, Installed, install, scenario, the_platform};
use crate::Ending;
use crate::auth_caller_identity::Stop;
use temper_ir::kinds::principal::Principal;
use temper_kernel::control::ControlRefusal;

fn last_stays(run: &mut Control, who: &Principal, what: &str) -> Result<(), Stop> {
    for _ in 0..2 {
        let remove = run.take_owner(who, who);
        let reason = run.refused(&remove, &format!("{what} removing the last owner grant"))?;
        if reason != ControlRefusal::LastOwner {
            return Err(format!("{what} removing the last owner was refused for {reason:?}").into());
        }
    }
    run.owners_are(&[who])
}

fn owners(run: &mut Control, installed: &Installed) -> Result<(), Stop> {
    let people = &installed.people;
    let (ann, bob, cara) = (&people.ann.principal, &people.bob.principal, &people.cara.principal);
    run.hears(&installed.app)?;
    run.owners_are(&[ann])?;
    last_stays(run, ann, "the only owner")?;

    let add = run.give_owner(bob, ann);
    run.committed(&add, "an owner adding an owner")?;
    let remove = run.take_owner(bob, ann);
    run.committed(&remove, "an owner removing the other")?;
    last_stays(run, ann, "the owner left")?;

    let add = run.give_owner(bob, ann);
    run.committed(&add, "an owner adding an owner")?;
    let remove = run.take_owner(ann, bob);
    run.committed(&remove, "the other owner removing the first")?;
    last_stays(run, bob, "the owner left")?;

    // An erased owner leaves one fewer, so the owner left is the last.
    let add = run.give_owner(cara, bob);
    run.committed(&add, "an owner adding an owner")?;
    let erased = run.erased(cara, &the_platform());
    run.committed(&erased, "the platform saying an owner was erased")?;
    run.owners_are(&[bob])?;
    last_stays(run, bob, "the one owner not erased")
}

pub fn run(seed: u64) -> Ending {
    scenario(seed, |world, door, seed| install(world, door, seed), owners)
}
