//! covers = ["S-DOOR-02"]
//! route = "dst"
//!
//! Nothing in a bundle can read a secret or the process environment by naming it. A `{secret:...}` template (L2-127)
//! and a `${VARIABLE}` (upstream's lead 26), written in a destination's prefix or in what an effect supplies, reach the
//! far side as the text they are, with a real key of that name in the vault. A filled template holds the canary, which
//! the scan finds; a variable filled from the environment changes the text, which the far side's copy shows, and this
//! binary has no environment, so an expansion reads as nothing. A call this makes names no key, so no credential goes
//! with it.
use super::world::{Canary, Going, KEY_HANDLE, OTHER_ADDRESS, Run, get, holds, name, person, run_with, said_of};
use crate::Ending;
use temper_egress::client::Method;
use temper_egress::door::{EffectDescriptor, Outcome};

const WRITTEN: [&str; 5] = [
    "{secret:api_token}",
    "${TEMPER_VAULT_KEY}",
    "$TEMPER_VAULT_KEY",
    "${HOME}",
    "%TEMPER_VAULT_KEY%",
];

fn scenario(run: &mut Run) -> Going<()> {
    let tenant = run.tenant("acme")?;
    let app = run.app(&tenant, "records")?;
    let key = Canary::drawn(&mut run.rng, "template");
    run.never_lets_out(&key);
    let written = run.write_key(&person("ann", &tenant.people), &app, (None, KEY_HANDLE), 0, &key)?;
    run.opens_as(&written, KEY_HANDLE, &key)?;

    let other = name("other");
    for text in WRITTEN {
        let headers = [("x-note", text)];
        let path = format!("note/{text}");
        let descriptor = EffectDescriptor {
            destination: &other,
            method: Method::Post,
            path_and_query: &path,
            headers: &headers,
            body: text.as_bytes(),
        };
        let (outcome, heard) = run.without_key(&descriptor)?;
        holds(
            matches!(&outcome, Outcome::Answered(reply) if reply.status == 200),
            || format!("a call that says {text} was {}", said_of(&outcome)),
        )?;
        let Some(one) = heard.iter().find(|one| one.reached.ip() == OTHER_ADDRESS) else {
            return Err(format!("a call that says {text} was heard by nobody").into());
        };
        holds(one.header("x-note") == [text], || {
            format!("{text} in a header reached the far side as {:?}", one.header("x-note"))
        })?;
        holds(one.body == text.as_bytes(), || {
            format!(
                "{text} in a body reached the far side as {}",
                String::from_utf8_lossy(&one.body)
            )
        })?;
        holds(one.target.ends_with(text), || {
            format!("{text} in a path reached the far side as {}", one.target)
        })?;
    }

    // What a bundle itself declares is read as it is written too.
    let templated = name("templated");
    let (outcome, heard) = run.without_key(&get(&templated, "x", &[]))?;
    holds(
        matches!(&outcome, Outcome::Answered(reply) if reply.status == 200),
        || {
            format!(
                "a call to a destination whose prefix names a variable was {}",
                said_of(&outcome)
            )
        },
    )?;
    let targets: Vec<&str> = heard.iter().map(|one| one.target.as_str()).collect();
    holds(targets == ["/${TEMPER_VAULT_KEY}/{secret:api_token}/x"], || {
        format!("a destination's prefix reached the far side as {targets:?}")
    })?;
    run.look_at_everything()
}

pub fn run(seed: u64) -> Ending {
    run_with(seed, scenario)
}
