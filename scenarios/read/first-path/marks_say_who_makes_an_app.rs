//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! A binding's two marks say who a credential makes and what it may do, each off unless set, whatever the token
//! claims. Under a binding that signs people in, a token is a person, and with a client id an agent for that person.
//! Under one that does not, it is only an agent. Only a person, or an agent under a binding that manages apps, makes
//! an app, and that person is its first owner. No input names an owner, and no platform credential makes an app with
//! or without naming one. Tenants and bindings are made under the platform's credential alone, and a first start
//! seeds neither. A credential id that looks like the kernel's makes nothing of itself (L2-125).
use super::world::{
    Claims, Expect, Issuer, Marks, Stop, Work, World, bind_body, goes, ran, refused, refused_with_a_reason,
};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::commit::CommitRecord;
use temper_kernel::platform::CLUSTER_LOG;

const ANN: &str = "subject-ann-1111";
const CARA: &str = "subject-cara-2222";
const DAN: &str = "subject-dan-3333";
const LOOKS_LIKE_THE_KERNEL: &str = "service:kernel";
/// How many apps each caller asks for under the seed's faults.
const WORK_EACH: u64 = 6;

fn app_request(world: &mut World, credential: &str, readable: &str) -> temper_api::ApiRequest {
    world.post(
        "/apps",
        Some(credential),
        &format!(r#"{{"readable_name":"{readable}"}}"#),
    )
}

/// The last app a log's commits say was made.
fn last_made(commits: &[CommitRecord]) -> Result<&CommitRecord, Stop> {
    let made = commits
        .iter()
        .rev()
        .find(|commit| commit.action.as_str() == "create_app");
    made.ok_or_else(|| Stop::from("a log that took a create-app holds no commit of one"))
}

/// That this credential makes an app, and is the kind that made it, with a person behind it as asked.
fn makes_an_app_as(
    world: &mut World,
    log: &str,
    credential: &str,
    readable: &str,
    kind: CallerKind,
) -> Result<(), Stop> {
    world.app_by(credential, readable)?;
    let commits = world.commits(log)?;
    let made = last_made(&commits)?;
    if made.principal.kind() != kind {
        return Err(format!(
            "{readable} was made as {:?}, and should have been as {kind:?}",
            made.principal
        )
        .into());
    }
    Ok(())
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    // A first start seeds no tenant and no issuer.
    let at_first = world.commits(CLUSTER_LOG)?;
    let words: Vec<&str> = at_first.iter().map(|commit| commit.action.as_str()).collect();
    if words != ["record_platform_issuer"] {
        return Err(format!("a first start left {words:?} in the cluster's log").into());
    }

    let tenant = world.tenant()?;
    let log = tenant.log.clone();
    let logs = [log.as_str(), CLUSTER_LOG];
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    let control = Issuer::drawn(seed, "https://t.example/control", 1);
    let both = Issuer::drawn(seed, "https://t.example/both", 1);
    let plain = Issuer::drawn(seed, "https://t.example/plain", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    world.bind(&tenant, &control, "apps", Marks::APPS)?;
    world.bind(&tenant, &both, "both", Marks::BOTH)?;
    world.bind(&tenant, &plain, "plain", Marks::NONE)?;
    let platform = world.platform_credential();

    let now = world.now_ms();
    let person = site.signed(&Claims::of("records", ANN, now));
    let agent_under_records = site.signed(&Claims::of("records", ANN, now).by_program("upload-token"));
    let agent_by_mark = control.signed(&Claims::of("apps", CARA, now));
    let agent_by_client = control.signed(&Claims::of("apps", CARA, now).by_program("install-tool"));
    let person_under_both = both.signed(&Claims::of("both", DAN, now));
    let agent_under_both = both.signed(&Claims::of("both", DAN, now).by_program("install-tool"));
    let saying_person = plain.signed(
        &Claims::of("plain", ANN, now)
            .saying("kind", "person")
            .saying("roles", "owner")
            .saying("manages_apps", "true"),
    );
    let by_name = site.signed(&Claims::of("records", LOOKS_LIKE_THE_KERNEL, now));
    let by_client = plain.signed(&Claims::of("plain", DAN, now).by_program(LOOKS_LIKE_THE_KERNEL));
    let credentials = [
        &person,
        &agent_under_records,
        &agent_by_mark,
        &agent_by_client,
        &person_under_both,
        &agent_under_both,
        &saying_person,
        &by_name,
        &by_client,
        &platform,
    ];
    world.shell.never_kept.extend(credentials.into_iter().cloned());
    world
        .shell
        .never_kept
        .extend([ANN, CARA, DAN, LOOKS_LIKE_THE_KERNEL, "never_"].map(str::to_owned));

    // Who may make an app, by the marks of what signed them.
    makes_an_app_as(world, &log, &person, "by-a-person", CallerKind::Person)?;
    makes_an_app_as(
        world,
        &log,
        &agent_by_mark,
        "by-a-marked-agent",
        CallerKind::AgentForPerson,
    )?;
    makes_an_app_as(
        world,
        &log,
        &agent_by_client,
        "by-a-marked-program",
        CallerKind::AgentForPerson,
    )?;
    makes_an_app_as(world, &log, &person_under_both, "by-both-person", CallerKind::Person)?;
    makes_an_app_as(
        world,
        &log,
        &agent_under_both,
        "by-both-agent",
        CallerKind::AgentForPerson,
    )?;
    makes_an_app_as(world, &log, &by_name, "by-a-word", CallerKind::Person)?;

    // Who may not, with nothing made, whatever they claim.
    let before = world.lengths(&logs)?;
    let denied = [
        (
            &agent_under_records,
            "an agent under a binding that does not manage apps",
        ),
        (
            &saying_person,
            "a token saying it is a person, under a binding with no mark",
        ),
        (
            &by_client,
            "a client id that looks like the kernel's, under a binding with no mark",
        ),
        (&platform, "the platform"),
    ];
    for (credential, who) in denied {
        let request = app_request(world, credential, "never_made");
        refused(&world.http(&request)?, "not_allowed", who)?;
    }

    // No input names an owner, for anyone.
    let named = format!(r#"{{"readable_name":"never_named","installing_owner":"{CARA}"}}"#);
    let owner_named = format!(r#"{{"readable_name":"never_named","owner":"{CARA}"}}"#);
    for credential in [&person, &agent_by_mark, &platform] {
        for body in [&named, &owner_named] {
            let request = world.post("/apps", Some(credential), body);
            refused_with_a_reason(&world.http(&request)?, "a body that names an owner")?;
        }
    }
    world.unchanged(&logs, &before, "a request that was refused")?;

    // Tenants and bindings come only from the platform's credential.
    let binds = Issuer::drawn(seed, "https://t.example/never", 1);
    let bind_path = format!("/tenants/{}/issuers", tenant.id);
    let never_bound = bind_body(&binds, "never", Marks::BOTH);
    for (credential, who) in [
        (&person, "a person"),
        (&agent_by_mark, "an agent that manages apps"),
        (&person_under_both, "a person under both marks"),
        (&by_name, "a person whose id looks like the kernel's"),
    ] {
        let request = world.post("/tenants", Some(credential), "{}");
        refused(
            &world.http(&request)?,
            "not_allowed",
            &format!("a new tenant from {who}"),
        )?;
        let request = world.post(&bind_path, Some(credential), &never_bound);
        refused(&world.http(&request)?, "not_allowed", &format!("a binding from {who}"))?;
    }
    let request = world.post("/tenants", None, "{}");
    refused_with_a_reason(&world.http(&request)?, "a new tenant from no one")?;
    let request = world.post(&bind_path, None, &never_bound);
    refused_with_a_reason(&world.http(&request)?, "a binding from no one")?;
    world.unchanged(&logs, &before, "a platform move from another caller")?;

    // The platform makes a tenant, and what it makes it can name.
    let more = world.tenant()?;
    let answer = {
        let request = world.bind_request(&more, &binds, "own", Marks::NONE);
        world.http(&request)?
    };
    goes(&answer, "a binding with neither mark")?;

    // Under the seed's faults, who may and who may not stay as they were, and every create-app on any log was made
    // by a person or for one.
    let mut work = Vec::new();
    for at in 0..WORK_EACH {
        for (credential, may) in [
            (&person, true),
            (&agent_by_mark, true),
            (&agent_under_records, false),
            (&saying_person, false),
            (&platform, false),
        ] {
            let readable = if may {
                format!("work-{at}")
            } else {
                format!("never_work_{at}")
            };
            let request = app_request(world, credential, &readable);
            let expect = if may { Expect::GoodCredential } else { Expect::NeverGoes };
            work.push(Work { request, expect });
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
