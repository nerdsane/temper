//! covers = ["S-POLICY-09"]
//! route = "dst"
//!
//! The seed's moves, from anyone, of anything to do with who owns the app, under the seed's crashes, takeovers, lost
//! and repeated messages and disk faults. On every transition every node's copy of the log holds the rule in
//! [`hold`](super::owners::hold), and when the faults end an owner, or for an app with none the platform and then an
//! owner, can still do what only they may.
use super::owners::{Control, Installed, Work, an_app, anonymous, install, scenario, the_platform};
use crate::Ending;
use crate::auth_caller_identity::Stop;
use temper_ir::kinds::principal::Principal;

fn owners(run: &mut Control, installed: &Installed) -> Result<(), Stop> {
    let people = &installed.people;
    let (ann, bob, cara, dan) = (
        &people.ann.principal,
        &people.bob.principal,
        &people.cara.principal,
        &people.dan.principal,
    );
    run.hears(&installed.app)?;
    run.owners_are(&[ann])?;
    let diff = run.a_diff(ann)?;
    let persons = [ann, bob, cara, dan];
    let mut callers: Vec<Principal> = persons.iter().map(|who| (*who).clone()).collect();
    callers.extend([
        people.mallory.principal.clone(),
        people.for_ann.principal.clone(),
        the_platform(),
        an_app(),
        anonymous(),
    ]);
    run.under_faults_with(Work {
        actor: installed.app.control.clone(),
        callers,
        // Never dan, whom the platform can name once the faults end, whoever the seed erased.
        holders: [ann, bob, cara].iter().map(|who| who.id().clone()).collect(),
        diff,
        next: 0,
    })?;

    // Whatever the seed made of it, whoever owns the app can still act as an owner, and no one else can.
    let platform = the_platform();
    let mut owners = run.owners()?;
    if owners.is_empty() {
        let record = run.record_owner(dan, &platform);
        run.committed(&record, "the platform recording an owner for an app with none")?;
        owners = run.owners()?;
    }
    let Some(owner) = persons.into_iter().find(|who| owners.contains(who.id())) else {
        return Err(format!("the owners are {owners:?}, and none of them is a person of this run").into());
    };
    let diff = run.a_diff(owner)?;
    let accept = run.accept(&diff, owner);
    run.committed(&accept, "a current owner's yes, after the faults")?;
    run.may_do_nothing(
        &people.mallory.principal,
        &diff,
        "someone who never held an owner grant",
    )?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scenario(seed, install, owners)
}
