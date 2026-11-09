//! covers = ["S-POLICY-09"]
//! route = "dst"
//!
//! No kernel rule keys on a role an app happens to call owner. A person who holds a role named owner and a group named
//! owners, each a real grant the app's bundle declares, accepts no diff and changes no owner, however the app names
//! them. A current owner who holds neither does both. The role stays what it is: a grant a door reads, and no owner.
use super::owners::{Control, Installed, OWNER_ROLE, OWNERS_GROUP, called, install, scenario};
use crate::Ending;
use crate::auth_caller_identity::Stop;
use temper_ir::kinds::policy::{Grantable, GroupRef, RoleRef};
use temper_kernel::control::authority_in;

fn owners(run: &mut Control, installed: &Installed) -> Result<(), Stop> {
    let people = &installed.people;
    let (ann, bob, mallory) = (&people.ann.principal, &people.bob.principal, &people.mallory.principal);
    run.hears(&installed.app)?;
    run.owners_are(&[ann])?;
    let diff = run.a_diff(ann)?;

    let role = Grantable::Role(RoleRef(called(OWNER_ROLE)));
    let group = Grantable::Group(GroupRef(called(OWNERS_GROUP)));
    let give_role = run.give(mallory, role.clone(), ann);
    run.committed(&give_role, "an owner giving a role the app declares")?;
    let give_group = run.give(mallory, group.clone(), ann);
    run.committed(&give_group, "an owner giving a group the app declares")?;
    let held = authority_in(&run.log()?).grants;
    let holds = |gives: &Grantable| {
        held.iter()
            .any(|one| one.holder == *mallory.id() && one.gives == *gives)
    };
    if !holds(&role) || !holds(&group) {
        return Err(format!("the log gives a role and a group, and its grants read {held:?}").into());
    }
    if holds(&Grantable::Ownership) {
        return Err("a role called owner reads as ownership".into());
    }

    // The defect: a principal with the role, and no owner grant, says yes to a widening diff.
    run.may_do_nothing(mallory, &diff, "the holder of a role called owner")?;
    let give = run.give_owner(bob, mallory);
    run.refused(&give, "the holder of a role called owner making an owner")?;
    let remove = run.take_owner(ann, mallory);
    run.refused(&remove, "the holder of a role called owner removing the owner")?;
    run.owners_are(&[ann])?;

    // Ownership is the grant alone, whatever else its holder holds.
    let accept = run.accept(&diff, ann);
    run.committed(&accept, "an owner with no such role saying yes")?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scenario(seed, |world, door, seed| install(world, door, seed), owners)
}
