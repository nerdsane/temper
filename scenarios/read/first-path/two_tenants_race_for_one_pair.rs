//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! An issuer and audience pair is bound in at most one tenant, a binding first claiming the pair from the cluster's
//! platform log and committing only while holding that claim (upstream #19). Two tenants binding one pair at once get
//! one binding and one typed conflict, in whatever order the seed runs them, and a token under that pair acts only in
//! the tenant that won. A request whose door dies after its claim leaves the pair held, and its retry finishes. A
//! binding refused for what it holds claims nothing that lasts. The same issuer on another audience is a pair of its
//! own. Under the seed's faults, however many race, one tenant at most hears yes for any pair, and every binding on
//! any log names a claim of that pair for that tenant.
use super::world::{
    Claims, Expect, Issuer, Marks, Stop, Tenant, Work, World, bind_body, goes, ran, refused, refused_with_a_reason,
    unavailable,
};
use crate::Ending;
use temper_api::ApiAnswer;
use temper_ir::values::Value;
use temper_kernel::commit::CommitRecord;
use temper_kernel::platform::{CLUSTER_LOG, field};

const ANN: &str = "subject-ann-ff77";
/// How many pairs the run's two tenants race for under its faults.
const PAIRS_UNDER_FAULTS: u64 = 8;

/// The commit that binds this issuer on this audience, in a log's commits, if one does.
fn binding_of<'a>(commits: &'a [CommitRecord], issuer: &Issuer, audience: &str) -> Option<&'a CommitRecord> {
    let holds = |commit: &&CommitRecord| {
        commit.written.iter().any(|written| {
            written.record.as_str() == "binding"
                && says(&written.fields, field::ISSUER, &issuer.name)
                && says(&written.fields, field::AUDIENCE, audience)
        })
    };
    commits.iter().find(holds)
}

fn says(fields: &std::collections::BTreeMap<temper_ir::values::Name, Value>, word: &str, text: &str) -> bool {
    fields
        .iter()
        .any(|(name, value)| name.as_str() == word && *value == Value::Text(text.to_owned()))
}

/// That the cluster's log holds a claim of this pair for this tenant at the position this binding's commit names.
fn holds_its_claim(
    world: &mut World,
    binding: &CommitRecord,
    issuer: &Issuer,
    audience: &str,
    tenant: &Tenant,
) -> Result<(), Stop> {
    let cluster = world.commits(CLUSTER_LOG)?;
    let claimed = binding
        .platform_positions
        .iter()
        .filter(|read| read.log == CLUSTER_LOG)
        .any(|read| {
            cluster
                .iter()
                .filter(|commit| commit.position == read.position)
                .any(|commit| {
                    commit.written.iter().any(|written| {
                        written.record.as_str() == "claim"
                            && says(&written.fields, field::ISSUER, &issuer.name)
                            && says(&written.fields, field::AUDIENCE, audience)
                            && says(&written.fields, field::TENANT, &tenant.id)
                    })
                })
        });
    if claimed {
        return Ok(());
    }
    Err(format!(
        "{}'s binding in {} names no claim of its pair for its tenant: {:?}",
        issuer.name, tenant.log, binding.platform_positions
    )
    .into())
}

/// Of two answers to one pair, the one who won: one went through, and the other is a typed conflict.
fn one_of_two<'a>(
    first: &ApiAnswer,
    second: &ApiAnswer,
    tenants: [&'a Tenant; 2],
    what: &str,
) -> Result<(&'a Tenant, &'a Tenant), Stop> {
    let [one, other] = tenants;
    if goes(first, what).is_ok() {
        refused(second, "pair_claimed", what)?;
        return Ok((one, other));
    }
    goes(second, what)?;
    refused(first, "pair_claimed", what)?;
    Ok((other, one))
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let [left, right]: [Tenant; 2] = [world.tenant()?, world.tenant()?];
    let logs = [left.log.as_str(), right.log.as_str()];
    let site = Issuer::drawn(seed, "https://shared.example/site", 1);
    let credential = world.platform_credential();

    // What can't be bound claims nothing that lasts: the pair is still free after each.
    let good = site.key_json();
    let path = format!("/tenants/{}/issuers", left.id);
    let wrong_keys = [
        format!(
            r#"{{"issuer":"{}","audience":"records","keys":[],"signs_people_in":true}}"#,
            site.name
        ),
        format!(
            r#"{{"issuer":"{}","audience":"records","keys":[{good},{good}],"signs_people_in":true}}"#,
            site.name
        ),
        format!(
            r#"{{"issuer":"{}","audience":"records","keys":[{{"kid":"off","crv":"P-256","x":"{zero}","y":"{zero}"}}],"signs_people_in":true}}"#,
            site.name,
            zero = "00".repeat(32)
        ),
        format!(r#"{{"issuer":"  ","audience":"records","keys":[{good}],"signs_people_in":true}}"#),
        format!(
            r#"{{"issuer":"{}","audience":" ","keys":[{good}],"signs_people_in":true}}"#,
            site.name
        ),
    ];
    let before = world.lengths(&logs)?;
    for body in &wrong_keys {
        let request = world.post(&path, Some(&credential), body);
        refused_with_a_reason(&world.http(&request)?, &format!("a binding of {body}"))?;
    }
    world.unchanged(&logs, &before, "a binding that was refused")?;

    // Two at once, in the order the seed runs their turns: one binding, and one typed conflict.
    let races = [
        world.bind_request(&left, &site, "records", Marks::PEOPLE),
        world.bind_request(&right, &site, "records", Marks::PEOPLE),
    ];
    let answers = world.at_once(&races)?;
    let [first, second] = answers.as_slice() else {
        return Err("two requests came to other than two answers".into());
    };
    let (winner, loser) = one_of_two(first, second, [&left, &right], "two tenants binding one pair at once")?;

    let won = world.commits(&winner.log)?;
    let lost = world.commits(&loser.log)?;
    if binding_of(&lost, &site, "records").is_some() {
        return Err(format!("{} lost the race and its log holds the binding", loser.log).into());
    }
    let binding = binding_of(&won, &site, "records").ok_or("the tenant that won holds no binding of the pair")?;
    holds_its_claim(world, binding, &site, "records", winner)?;

    // A token under that pair acts only in the tenant that won, whoever else tried.
    let now = world.now_ms();
    let ann = site.signed(&Claims::of("records", ANN, now));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    world
        .shell
        .kept_only_by
        .push(("made-in-the-winner-".to_owned(), winner.log.clone()));
    world.app_by(&ann, "made-in-the-winner-first")?;

    // Asked again later, the second is still refused, and its log gains nothing.
    let before_again = world.length(&loser.log)?;
    let again = world.bind_request(loser, &site, "records", Marks::PEOPLE);
    refused(
        &world.http(&again)?,
        "pair_claimed",
        "the second binding of a bound pair",
    )?;
    world.unchanged(&[loser.log.as_str()], &[before_again], "a refused binding")?;

    // The same issuer on another audience is a pair of its own, which the loser can have.
    world.bind(loser, &site, "other", Marks::PEOPLE)?;
    let there = site.signed(&Claims::of("other", ANN, now));
    world.shell.never_kept.push(there.clone());
    world
        .shell
        .kept_only_by
        .push(("made-in-the-loser-".to_owned(), loser.log.clone()));
    world.app_by(&there, "made-in-the-loser-first")?;

    // A door that dies after its claim leaves the pair held: another tenant is refused, and its retry finishes.
    let held = Issuer::drawn(seed, "https://held.example/site", 1);
    let body = bind_body(&held, "records", Marks::PEOPLE);
    let path = format!("/tenants/{}/issuers", left.id);
    let request = world.post(&path, Some(&credential), &body);
    let is_claimed = |commits: &[CommitRecord]| {
        commits.iter().any(|commit| {
            commit
                .written
                .iter()
                .any(|written| written.record.as_str() == "claim" && says(&written.fields, field::ISSUER, &held.name))
        })
    };
    world.abandoned_once(&request, is_claimed)?;
    world.holder_dies(CLUSTER_LOG)?;
    let contested = world.bind_request(&right, &held, "records", Marks::PEOPLE);
    let answer = world.http(&contested)?;
    if unavailable(&answer, "a pair its first door claimed").is_err() {
        refused(&answer, "pair_claimed", "a pair its first door claimed")?;
    }
    let retried = world.http(&request)?;
    goes(&retried, "the retry of a binding that claimed its pair and died")?;
    let held_by = world.commits(&left.log)?;
    let binding = binding_of(&held_by, &held, "records").ok_or("the retry bound nothing")?;
    holds_its_claim(world, binding, &held, "records", &left)?;
    let also = world.commits(&right.log)?;
    if binding_of(&also, &held, "records").is_some() {
        return Err("a tenant holds a pair another tenant had claimed and then bound".into());
    }

    // More races, each its own pair, under the seed's faults.
    let mut work = Vec::new();
    for at in 0..PAIRS_UNDER_FAULTS {
        let raced = Issuer::drawn(seed, &format!("https://raced.example/{at}"), 1);
        for tenant in [&left, &right] {
            let request = world.bind_request(tenant, &raced, "records", Marks::PEOPLE);
            work.push(Work {
                request,
                expect: Expect::OneTenantBinds {
                    pair: raced.name.clone(),
                    tenant: tenant.id.clone(),
                },
            });
        }
    }
    world.under_faults(work)?;

    // With them over, every pair is at most one tenant's, and its binding names its claim.
    for at in 0..PAIRS_UNDER_FAULTS {
        let raced = Issuer::drawn(seed, &format!("https://raced.example/{at}"), 1);
        let in_left = world.commits(&left.log)?;
        let in_right = world.commits(&right.log)?;
        match (
            binding_of(&in_left, &raced, "records"),
            binding_of(&in_right, &raced, "records"),
        ) {
            (Some(_), Some(_)) => return Err(format!("{} is bound in both tenants", raced.name).into()),
            (Some(binding), None) => holds_its_claim(world, binding, &raced, "records", &left)?,
            (None, Some(binding)) => holds_its_claim(world, binding, &raced, "records", &right)?,
            (None, None) => {}
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
