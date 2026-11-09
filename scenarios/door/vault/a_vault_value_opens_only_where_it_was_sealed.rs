//! covers = ["S-DOOR-03"]
//! route = "dst"
//!
//! A value is sealed with its tenant, app, scope and name as associated data, so a row moved on the store does not
//! open (upstream seals with no associated data, so a moved row still opens). The same name holds in two apps, in two
//! tenants and for a user of an app, with its own value in each. A sealed value moved to another name, another app,
//! another tenant, another scope or another version does not open there, and one a byte of which changed does not open
//! at all. Put back, it opens as it was. Two sealings of one value differ, and the store's bytes hold no form of it.
use super::world::{Canary, Going, Run, Written, holds, person, run_with};
use crate::Ending;
use temper_egress::vault::VaultFailed;

const HANDLE: &str = "db_password";
const OTHER_HANDLE: &str = "db_password_too";
const A_USER: &str = "user-one";

fn sealed_bytes(run: &mut Run, written: &Written) -> Going<(String, Vec<u8>)> {
    let target = run.vault().object_of(&written.key, written.version);
    let bytes = run.outside.objects().get(&target).cloned();
    let Some(bytes) = bytes else {
        return Err(format!(
            "the store holds nothing at {target}, where the vault says {} is",
            written.key.text()
        )
        .into());
    };
    Ok((target, bytes))
}

/// `from`'s sealed bytes sit where `to`'s were: `to` does not open and is not `from`'s value, and it opens again once
/// its own are back.
fn moved_does_not_open(
    run: &mut Run,
    (from, to): (&Written, &Written),
    (to_handle, to_value): (&str, &Canary),
) -> Going<()> {
    let (_, moved) = sealed_bytes(run, from)?;
    let (target, own) = sealed_bytes(run, to)?;
    run.outside.place_object(&target, moved);
    let vault = run.vault();
    let why = format!("what it holds was sealed under {}", from.key.text());
    let failed = run.does_not_open(&vault, (&to.key, to.version), &why)?;
    holds(failed == VaultFailed::DoesNotOpen, || {
        format!("{} holding {}'s bytes said {failed:?}", to.key.text(), from.key.text())
    })?;
    run.outside.place_object(&target, own);
    run.opens_as(to, to_handle, to_value)?;
    Ok(())
}

fn scenario(run: &mut Run) -> Going<()> {
    let first = run.tenant("first")?;
    let second = run.tenant("second")?;
    let (here, there) = (run.app(&first, "here")?, run.app(&first, "there")?);
    let abroad = run.app(&second, "abroad")?;
    let ann = person("ann", &first.people);
    let bea = person("bea", &second.people);

    let values: Vec<Canary> = ["here", "too", "user", "there", "abroad"]
        .into_iter()
        .map(|called| Canary::drawn(&mut run.rng, called))
        .collect();
    for value in &values {
        run.never_lets_out(value);
    }
    let [in_here, also_here, for_a_user, in_there, in_abroad] = values.as_slice() else {
        return Err("five values were drawn".to_owned().into());
    };
    let w_here = run.write_key(&ann, &here, (None, HANDLE), 0, in_here)?;
    let w_also = run.write_key(&ann, &here, (None, OTHER_HANDLE), 0, also_here)?;
    let w_user = run.write_key(&ann, &here, (Some(A_USER), HANDLE), 0, for_a_user)?;
    let w_there = run.write_key(&ann, &there, (None, HANDLE), 0, in_there)?;
    let w_abroad = run.write_key(&bea, &abroad, (None, HANDLE), 0, in_abroad)?;
    run.opens_as(&w_here, HANDLE, in_here)?;
    run.opens_as(&w_abroad, HANDLE, in_abroad)?;

    moved_does_not_open(run, (&w_here, &w_also), (OTHER_HANDLE, also_here))?;
    moved_does_not_open(run, (&w_here, &w_user), (HANDLE, for_a_user))?;
    moved_does_not_open(run, (&w_user, &w_here), (HANDLE, in_here))?;
    moved_does_not_open(run, (&w_here, &w_there), (HANDLE, in_there))?;
    moved_does_not_open(run, (&w_here, &w_abroad), (HANDLE, in_abroad))?;

    // A later version of the same key: an old value put in its place does not open there, so a store rolled back by
    // hand can't hand a retired key out as the current one.
    let again = run.write_key(&ann, &here, (None, HANDLE), w_here.version, in_here)?;
    let (_, first_sealing) = sealed_bytes(run, &w_here)?;
    let (target, second_sealing) = sealed_bytes(run, &again)?;
    holds(first_sealing != second_sealing, || {
        "one value sealed twice gave the same bytes, so a nonce came back".to_owned()
    })?;
    moved_does_not_open(run, (&w_here, &again), (HANDLE, in_here))?;

    // Every byte is covered.
    let mut changed = second_sealing.clone();
    let at = run.rng.choose(changed.len().max(1));
    if let Some(byte) = changed.get_mut(at) {
        *byte ^= 0x01;
    }
    run.outside.place_object(&target, changed);
    let vault = run.vault();
    let failed = run.does_not_open(&vault, (&again.key, again.version), "a byte of it changed")?;
    holds(failed == VaultFailed::DoesNotOpen, || {
        format!("a sealed value with a byte changed said {failed:?}")
    })?;
    run.outside.place_object(&target, second_sealing);
    run.opens_as(&again, HANDLE, in_here)?;
    run.look_at_everything()
}

pub fn run(seed: u64) -> Ending {
    run_with(seed, scenario)
}
