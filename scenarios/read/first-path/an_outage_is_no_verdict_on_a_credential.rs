//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! Over the API, verification answers verified, refused with a typed reason, or unavailable, so a store outage never
//! reads as a good credential or a bad one (L2-092). A forged, expired or unknown credential is refused for what it
//! is, and changes nothing. With every node down, a good credential and a forged one each get the same typed
//! unavailable, and nothing is made. When the nodes are back, the same credential is good. Under the seed's faults a
//! good credential is never told it is bad, and a forged one never goes through.
use super::world::{Claims, Expect, Issuer, Marks, Stop, Work, World, goes, ran, refused, unavailable};
use crate::Ending;

const ANN: &str = "subject-ann-7777";
/// How long the clock runs before a credential is drawn, so that one can already be past its time.
const CLOCK_RUNNING_MS: u64 = 60_000;
/// How many requests each caller sends under the seed's faults.
const WORK_EACH: u64 = 10;

fn app_body(readable: &str) -> String {
    format!(r#"{{"readable_name":"{readable}"}}"#)
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://site.example/", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;

    world.time_passes(CLOCK_RUNNING_MS)?;
    let now = world.now_ms();
    let good = site.signed(&Claims::of("records", ANN, now));
    let another_key = Issuer::drawn(seed, "https://site.example/", 2);
    let mut forger = another_key.clone();
    forger.kid.clone_from(&site.kid);
    let forged = forger.signed(&Claims::of("records", ANN, now));
    let expired = site.signed(&Claims::expired("records", ANN, now));
    let unbound_issuer = Issuer::drawn(seed, "https://nobody.example/", 1);
    let unknown = unbound_issuer.signed(&Claims::of("records", ANN, now));
    let unknown_audience = site.signed(&Claims::of("no-such-audience", ANN, now));
    world.shell.never_kept.extend([
        good.clone(),
        forged.clone(),
        expired.clone(),
        unknown.clone(),
        ANN.to_owned(),
    ]);
    world.shell.never_kept.push("never_".to_owned());

    // A good credential goes through, and a bad one is refused for what it is, with nothing made.
    let request = world.post("/apps", Some(&good), &app_body("first"));
    goes(&world.http(&request)?, "a good credential")?;
    let logs = [tenant.log.as_str()];
    let before = world.lengths(&logs)?;
    for (credential, code, what) in [
        (
            &forged,
            "bad_signature",
            "a credential signed by another key under its issuer's name",
        ),
        (&expired, "expired", "a credential past its time"),
        (
            &unknown,
            "unknown_issuer",
            "a credential from an issuer no tenant bound",
        ),
        (
            &unknown_audience,
            "unknown_issuer",
            "a credential on an audience no tenant bound",
        ),
    ] {
        let request = world.post("/apps", Some(credential), &app_body("never_bad"));
        refused(&world.http(&request)?, code, what)?;
    }
    let junk = world.post("/apps", Some("not.a.credential"), &app_body("never_junk"));
    refused(&world.http(&junk)?, "malformed", "something that is no credential")?;
    world.unchanged(&logs, &before, "a credential that was refused")?;

    // With every node down, nothing can say, and that is what the answer says, for good and bad alike.
    let nodes = world.outage_begins()?;
    for (credential, what) in [
        (&good, "a good credential in an outage"),
        (&forged, "a forged credential in an outage"),
        (&unknown, "an unknown issuer's credential in an outage"),
    ] {
        let request = world.post("/apps", Some(credential), &app_body("never_in_outage"));
        unavailable(&world.http(&request)?, what)?;
    }
    world.outage_ends(&nodes)?;
    world.unchanged(&logs, &before, "a request in an outage")?;

    // Back up, the same credential is good, and no one remembers the outage.
    let request = world.post("/apps", Some(&good), &app_body("after-the-outage"));
    goes(&world.http(&request)?, "a good credential after an outage")?;

    let mut work = Vec::new();
    for at in 0..WORK_EACH {
        work.push(Work {
            request: world.post("/apps", Some(&good), &app_body(&format!("work-{at}"))),
            expect: Expect::GoodCredential,
        });
        work.push(Work {
            request: world.post("/apps", Some(&forged), &app_body(&format!("never_forged_{at}"))),
            expect: Expect::NeverGoes,
        });
        work.push(Work {
            request: world.post("/apps", Some(&unknown), &app_body(&format!("never_unknown_{at}"))),
            expect: Expect::NeverGoes,
        });
    }
    world.under_faults(work)?;
    if world.shell.commits_read == 0 {
        return Err("the run read no commit of any log".into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
