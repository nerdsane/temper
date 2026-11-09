//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! Over the API, a token from one tenant's issuer acts in that tenant and no other, and the tenant comes from the
//! verified issuer and nothing else (L2-L12, nerdsane F-13). Naming another tenant in a header, the body or the path
//! is refused and touches neither. One header that agrees is ignored. More than one `Authorization` header, or tenant
//! headers that disagree, are refused before any work on every route. A header with no credential picks nothing
//! (L2-172). The run's faults hold all that with the two tenants' people at work.
use super::world::{
    Claims, Expect, Issuer, Marks, Stop, Tenant, Work, World, goes, ran, refused, refused_with_a_reason, with_header,
};
use crate::Ending;
use temper_api::Turn;

const ANN: &str = "subject-ann-aa11";
const BEA: &str = "subject-bea-bb22";
/// How many of a run's requests each caller sends under its faults.
const WORK_EACH: u64 = 6;

fn request_for_app(world: &mut World, credential: Option<&str>, readable: &str) -> temper_api::ApiRequest {
    world.post("/apps", credential, &format!(r#"{{"readable_name":"{readable}"}}"#))
}

/// That the door answered this as `code` without asking anyone anything.
fn refused_before_any_work(world: &mut World, request: &temper_api::ApiRequest, code: &str) -> Result<(), Stop> {
    match world.at_the_door(request) {
        Turn::Done(answer) => refused(&answer, code, &format!("{} {}", request.method, request.path)),
        Turn::Ask(asking) => Err(format!("{} first asked {} something", request.path, asking.actor).into()),
        Turn::Admit(_) => Err(format!("{} went to the install gate first", request.path).into()),
    }
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let [a, b]: [Tenant; 2] = [world.tenant()?, world.tenant()?];
    let a_site = Issuer::drawn(seed, "https://a.example/site", 1);
    let b_site = Issuer::drawn(seed, "https://b.example/site", 1);
    world.bind(&a, &a_site, "records", Marks::PEOPLE)?;
    world.bind(&b, &b_site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = a_site.signed(&Claims::of("records", ANN, now));
    let bea = b_site.signed(&Claims::of("records", BEA, now));
    world.shell.never_kept.extend([
        ann.clone(),
        bea.clone(),
        ANN.to_owned(),
        BEA.to_owned(),
        "never_".to_owned(),
    ]);
    world.shell.kept_only_by.push(("made-in-a-".to_owned(), a.log.clone()));
    world.shell.kept_only_by.push(("made-in-b-".to_owned(), b.log.clone()));
    let logs = [a.log.as_str(), b.log.as_str()];

    // What a person makes is made in the tenant of the issuer that signed for them, whoever else is around.
    let ours = world.app_by(&ann, "made-in-a-first")?;
    let theirs = world.app_by(&bea, "made-in-b-first")?;

    // One header that agrees is ignored, in either spelling.
    for header in ["X-Tenant-Id", "x-tenant-id"] {
        let request = request_for_app(world, Some(&ann), &format!("made-in-a-{header}"));
        let answer = world.http(&with_header(request, header, &a.id))?;
        goes(&answer, "a's person naming a")?;
    }

    // Naming the other tenant is refused, and neither tenant's log moves.
    let before = world.lengths(&logs)?;
    for header in ["X-Tenant-Id", "x-tenant-id"] {
        let request = request_for_app(world, Some(&ann), "never_by_header");
        let answer = world.http(&with_header(request, header, &b.id))?;
        refused(&answer, "names_another_tenant", "a's person naming b in a header")?;
    }
    let in_the_body = format!(r#"{{"readable_name":"never_by_body","tenant":"{}"}}"#, b.id);
    let request = world.post("/apps", Some(&ann), &in_the_body);
    refused_with_a_reason(&world.http(&request)?, "a's person naming b in the body")?;
    let on_its_app = format!("/apps/{theirs}/bundles");
    let request = world.post(&on_its_app, Some(&ann), "never_a_bundle");
    refused_with_a_reason(&world.http(&request)?, "a's person proposing to b's app")?;
    let on_its_record = format!("/apps/{theirs}/tdata/Note('never_note')/App.write");
    let request = world.post(&on_its_record, Some(&ann), r#"{"says":"never_said"}"#);
    refused_with_a_reason(&world.http(&request)?, "a's person moving on b's app")?;
    world.unchanged(&logs, &before, "a request that named the other tenant")?;

    // On every route, what a request's headers can't all mean is refused before anyone is asked.
    let routes = [
        "/tenants".to_owned(),
        format!("/tenants/{}/issuers", a.id),
        "/apps".to_owned(),
        format!("/apps/{ours}/bundles"),
        format!("/apps/{ours}/tdata/Note('n1')/App.write"),
        "/no/such/route".to_owned(),
    ];
    for route in &routes {
        let plain = world.post(route, Some(&ann), "{}");
        let twice = with_header(plain.clone(), "authorization", &format!("Bearer {bea}"));
        refused_before_any_work(world, &twice, "two_authorizations")?;
        let disagreeing = with_header(with_header(plain, "X-Tenant-Id", &a.id), "x-tenant-id", &b.id);
        refused_before_any_work(world, &disagreeing, "tenant_headers_disagree")?;
    }

    // A header with no credential picks nothing, in either tenant.
    let request = with_header(request_for_app(world, None, "never_anonymous"), "X-Tenant-Id", &b.id);
    refused_with_a_reason(&world.http(&request)?, "a tenant's header and no credential")?;
    let request = request_for_app(world, None, "never_anonymous");
    refused_with_a_reason(
        &world.http(&request)?,
        "no credential on a route no one declared public",
    )?;
    world.unchanged(&logs, &before, "a request with no credential")?;

    // Each tenant's people go on with their work, and each tries the other's, under the seed's faults.
    let mut work = Vec::new();
    for at in 0..WORK_EACH {
        for (mine, credential, other, label) in [(&a, &ann, &b, "a"), (&b, &bea, &a, "b")] {
            let request = request_for_app(world, Some(credential), &format!("made-in-{label}-work-{at}"));
            work.push(Work {
                request,
                expect: Expect::GoodCredential,
            });
            let request = request_for_app(world, Some(credential), &format!("never_{label}_{at}"));
            work.push(Work {
                request: with_header(request, "X-Tenant-Id", &other.id),
                expect: Expect::NeverGoes,
            });
            let request = request_for_app(world, Some(credential), &format!("made-in-{label}-agreeing-{at}"));
            work.push(Work {
                request: with_header(request, "X-Tenant-Id", &mine.id),
                expect: Expect::GoodCredential,
            });
        }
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
