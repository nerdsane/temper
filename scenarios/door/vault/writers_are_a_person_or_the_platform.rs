//! covers = ["S-DOOR-03"]
//! route = "dst"
//!
//! A vault key is written only by a person or by the operator's control plane acting as the platform principal, by a
//! journaled move in the tenant's platform log. No agent, app or module writes one, and a tenant's credential that
//! names itself the platform is not the platform (L2-147). A refused write changes nothing: the log has no new commit,
//! and the store no new object. A move that tries to carry a value is refused for it. A write's commit names the key
//! and its writer and holds none of the value in any encoding, and the value goes in only on that commit's word: what
//! a commit journaled as something else is not a word for it.
use super::world::{
    Caller, Canary, Going, Run, TenantMade, agent_for, an_app, anonymous, holds, name, person, run_with, text,
    the_platform, the_platform_under,
};
use crate::Ending;
use temper_egress::secret::inbound::presented;
use temper_egress::vault::VaultFailed;
use temper_kernel::outside::OutsideChange;
use temper_kernel::platform::{IssuerAudience, PlatformAction, PlatformRefusal};

const BY_A_PERSON: &str = "by_a_person";
const BY_THE_PLATFORM: &str = "by_the_platform";
const NOT_WRITTEN: &str = "not_written";

/// Every caller the table keeps out, each with what it says it is.
fn kept_out(tenant: &TenantMade) -> Vec<(&'static str, Caller)> {
    let unknown = IssuerAudience {
        issuer: "https://nobody.example/none".to_owned(),
        audience: "records".to_owned(),
    };
    vec![
        ("an agent for a person", agent_for("ann", &tenant.managing)),
        (
            "an agent under a binding that signs people in",
            agent_for("ann", &tenant.people),
        ),
        ("an app, or a module acting as it", an_app(&tenant.managing)),
        ("an app under a binding that signs people in", an_app(&tenant.people)),
        (
            "a person under a binding that does not sign people in",
            person("ann", &tenant.managing),
        ),
        ("a person under a binding with no marks", person("ann", &tenant.plain)),
        ("a person under no binding of this tenant's", person("ann", &unknown)),
        (
            "a tenant's credential that names itself the platform",
            the_platform_under(&tenant.people),
        ),
        (
            "a tenant's managing credential that names itself the platform",
            the_platform_under(&tenant.managing),
        ),
        ("anyone", anonymous()),
    ]
}

fn scenario(run: &mut Run) -> Going<()> {
    let tenant = run.tenant("acme")?;
    let app = run.app(&tenant, "records")?;
    let value = Canary::drawn(&mut run.rng, "writer");
    let platforms = Canary::drawn(&mut run.rng, "platforms");
    run.never_lets_out(&value);
    run.never_lets_out(&platforms);

    let ann = person("ann", &tenant.people);
    let by_ann = run.write_key(&ann, &app, (None, BY_A_PERSON), 0, &value)?;
    run.opens_as(&by_ann, BY_A_PERSON, &value)?;
    let by_platform = run.write_key(&the_platform(), &app, (None, BY_THE_PLATFORM), 0, &platforms)?;
    run.opens_as(&by_platform, BY_THE_PLATFORM, &platforms)?;
    for (written, writer) in [(&by_ann, &ann), (&by_platform, &the_platform())] {
        let commit = run.commit_at(&tenant.log, written.version)?;
        holds(commit.principal == writer.principal, || {
            format!("a write by {:?} committed as {:?}", writer.principal, commit.principal)
        })?;
    }

    let stored = run.outside.objects();
    for (who, caller) in kept_out(&tenant) {
        let reason = run.refused(
            &tenant.log,
            &caller,
            PlatformAction::WriteVaultKey,
            app.write_input(None, NOT_WRITTEN, 0),
        )?;
        holds(reason == PlatformRefusal::NotAllowed, || {
            format!("a vault write by {who} was refused as {reason:?}")
        })?;
    }
    holds(run.outside.objects() == stored, || {
        "a refused vault write changed the store".to_owned()
    })?;

    // No move holds a value, by any name. This one value is not under the scan, since the ask itself holds it: what
    // must not hold it is the refusal and the log, and the log has no new commit.
    let carried = Canary::drawn(&mut run.rng, "carried");
    for word in ["value", "secret", "bytes"] {
        let mut carrying = app.write_input(None, NOT_WRITTEN, 0);
        carrying.push((word.to_owned(), text(&carried.as_text())));
        let reason = run.refused(&tenant.log, &ann, PlatformAction::WriteVaultKey, carrying)?;
        holds(matches!(reason, PlatformRefusal::BadInput { .. }), || {
            format!("a vault write that carries {word} was refused as {reason:?}")
        })?;
        holds(carried.found_in(format!("{reason:?}").as_bytes()).is_none(), || {
            format!("the refusal of a vault write that carries {word} repeats it")
        })?;
    }

    // Only a commit that names this change is a word for it. A key's making is not a value's sealing.
    let (made, _) = run.applied(
        &tenant.log,
        &ann,
        PlatformAction::CreateApp,
        super::world::input([(temper_kernel::platform::field::READABLE_NAME, text("another"))]),
    )?;
    let changes = made.outside_changes()?;
    let Some(wrong) = changes
        .iter()
        .find(|one| matches!(one.change(), OutsideChange::KeyMade { .. }))
    else {
        return Err("a new app's commit journals no data key".to_owned().into());
    };
    let vault = run.vault();
    let secret = presented(name(NOT_WRITTEN), value.plain().to_vec());
    let said = run.sim.run_task(vault.write(wrong, &secret), &mut run.checks)?;
    holds(
        said == Some(Err(VaultFailed::NotWhatWasJournaled)) || said.is_none(),
        || format!("a value sealed on the word of another change said {said:?}"),
    )?;
    holds(run.outside.objects().len() >= stored.len(), || {
        "the store lost what it held".to_owned()
    })?;
    run.look_at_everything()
}

pub fn run(seed: u64) -> Ending {
    run_with(seed, scenario)
}
