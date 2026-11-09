//! covers = ["S-DOOR-02"]
//! route = "dst"
//!
//! A credential a caller presents is a secret too. It exists at the inbound check that verifies it and nowhere else:
//! one that is malformed, unknown or forged, seen by the real caller door over real platform logs, ends in a typed
//! refusal or a typed unavailable, and neither those, nor anything the asks on its way carry or leave, holds it in any
//! encoding. What the inbound check compares it with comes out of the vault, and a value that differs and one that
//! does not each say so and nothing more.
use super::world::{Canary, Going, Run, holds, name, person, run_with};
use crate::Ending;
use temper_egress::secret::inbound::{matches, presented};
use temper_kernel::caller::{Arrival, CallerDoor, Verification, Verifying};
use temper_kernel::platform::{PlatformAction, PlatformRequest};
use temper_kernel::seal::KeyMaterial;

const MOST_ASKS: usize = 16;
const HOOK_SECRET: &str = "webhook_secret";

fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let at = |index: usize| usize::from(three.get(index).copied().unwrap_or(0));
        let whole = (at(0) << 16) | (at(1) << 8) | at(2);
        for digit in 0..=three.len() {
            out.push(char::from(LETTERS[(whole >> (18 - 6 * digit)) & 0x3f]));
        }
    }
    out
}

/// A token whose form is right and whose signature is this value, under an issuer this tenant has bound.
fn forged_under(issuer: &str, audience: &str, signature: &[u8]) -> String {
    let header = base64url(br#"{"alg":"ES256","typ":"JWT","kid":"k1"}"#);
    let claims = format!(r#"{{"iss":"{issuer}","aud":"{audience}","sub":"ann","exp":99999999999}}"#);
    format!("{header}.{}.{}", base64url(claims.as_bytes()), base64url(signature))
}

/// Runs the door's steps to its answer, each ask moved over the real log, and looks at each thing it comes to.
fn verified(run: &mut Run, door: &CallerDoor, credential: &str) -> Going<Verification> {
    let arrival = Arrival {
        headers: vec![("Authorization".to_owned(), format!("Bearer {credential}"))],
        ..Arrival::default()
    };
    let mut at = door.begin(&arrival, 1);
    for _ in 0..MOST_ASKS {
        run.scan_said(&format!("{at:?}"))?;
        match at {
            Verifying::Done(verification) => return Ok(verification),
            Verifying::Ask(asked) => {
                let request = PlatformRequest::from_bytes(&asked.body)?;
                let reply = run.ask_as_written(&asked.log, &request)?;
                let reply = reply.to_bytes()?;
                run.scan_said(&String::from_utf8_lossy(&reply))?;
                at = door.heard(asked, Some(&reply));
            }
        }
    }
    Err("the door was still asking after more asks than a verification takes".to_owned().into())
}

fn scenario(run: &mut Run) -> Going<()> {
    let tenant = run.tenant("acme")?;
    let app = run.app(&tenant, "records")?;
    let kept = Canary::drawn(&mut run.rng, "kept");
    run.never_lets_out(&kept);
    let written = run.write_key(&person("ann", &tenant.people), &app, (None, HOOK_SECRET), 0, &kept)?;
    let secret = run.opens_as(&written, HOOK_SECRET, &kept)?;

    // The inbound check: what is presented against what is kept, one of them wrong.
    let wrong = Canary::drawn(&mut run.rng, "wrong");
    run.never_lets_out(&wrong);
    let right = presented(name(HOOK_SECRET), kept.plain().to_vec());
    let other = presented(name(HOOK_SECRET), wrong.plain().to_vec());
    holds(matches(&right, &secret), || "what is kept did not match itself".to_owned())?;
    holds(!matches(&other, &secret), || "another value matched what is kept".to_owned())?;

    // The caller door, on a bare credential and on tokens of the right form under a real binding.
    let root = Canary::drawn(&mut run.rng, "signature");
    let door = CallerDoor::new(KeyMaterial::from_bytes([7; 32]));
    let bare = Canary::drawn(&mut run.rng, "bare");
    let forged = forged_under(&tenant.people.issuer, &tenant.people.audience, root.plain());
    let unknown = forged_under("https://nobody.example/", "records", root.plain());
    for credential in [bare.as_text().replace(['/', '+', '=', '&', '?', '%', '!'], "x"), forged, unknown] {
        let shown = Canary::of(credential.as_bytes());
        run.never_lets_out(&shown);
        let verification = verified(run, &door, &credential)?;
        holds(!matches!(verification, Verification::Verified(_)), || {
            "a credential nobody signed verified".to_owned()
        })?;
        run.look_at_everything()?;
    }
    // A read of the platform log with no input leaves the rows looked at above as they are.
    run.ask(&tenant.log, &super::world::the_platform(), PlatformAction::ReadApps, vec![])?;
    run.look_at_everything()
}

pub fn run(seed: u64) -> Ending {
    run_with(seed, scenario)
}
