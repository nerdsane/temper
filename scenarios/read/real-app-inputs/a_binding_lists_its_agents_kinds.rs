//! covers = ["S-AUTH-08"]
//! route = "dst"
//!
//! An agent's kind, from a binding through its route to a request (S-AUTH-08). `POST /tenants/<id>/issuers` takes the
//! kinds a binding lists, and a list it could never hold claims nothing, so the pair stays free for a good binding. A
//! credential's `agent_kind` claim then counts only if that verified credential is an agent's and its own binding lists
//! the kind. The principal a commit holds says so, a guard reads it, and the real door's statements decide by it, closed:
//! a permit needs a known kind, and a forbid holds of an agent with none too.
use super::world::{
    AGENT_KIND_CLAIM, AGENT_KINDS, AUDITOR, Claims, HELPER, Issuer, REVIEWER, SIGNS_PEOPLE, SampleNode, Stop, Work,
    World, actors_in, goes, move_path, name, ran, refused, sample_bundle, shown, text,
};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::Value;
use temper_kernel::platform::CLUSTER_LOG;

const ANN: &str = "subject-ann-1111";
const NOTE: &str = "Note";
const AUDIENCE: &str = "records";
const WORK: u64 = 6;
const STRANGER: &str = "stranger";

const WRITE: &str = r#"{"says":"a note","tag":"t0","billed_to":"a","seen_by":"p","urgency":"Low","sizes":[],"maybe_sizes":[],"labels":[],"weights":[],"place":{"shelf":"s","slot":"None"},"due":0,"wait":0,"done":false,"total":"0"}"#;

/// What is no list of kinds a binding could hold.
const NO_LIST: &[&str] = &[
    r#""reviewer""#,
    "5",
    "null",
    r#"{"reviewer":true}"#,
    "[5]",
    "[null]",
    r#"[["reviewer"]]"#,
    r#"["not a name"]"#,
    r#"["reviewer","not-a-name"]"#,
    r#"[""]"#,
];

/// How a caller's three moves end: `Ok` when it moves, or the refusal's typed reason.
struct Ends {
    review: Option<&'static str>,
    checked: Option<&'static str>,
    barred: Option<&'static str>,
}

const OF_NO_KIND: Ends = Ends {
    review: Some("not_allowed"),
    checked: Some("guard"),
    barred: Some("not_allowed"),
};

fn moves_as(
    world: &mut World<SampleNode>,
    app: &str,
    who: &str,
    credential: &str,
    note: &str,
    ends: &Ends,
) -> Result<(), Stop> {
    for (action, end) in [
        ("review", ends.review),
        ("checked", ends.checked),
        ("barred", ends.barred),
    ] {
        let request = world.post(&move_path(app, NOTE, note, action), Some(credential), "{}");
        let answer = world.http(&request)?;
        let what = format!("{who}'s {action}");
        match end {
            None => goes(&answer, &what)?,
            Some(code) => refused(&answer, code, &what)?,
        }
    }
    Ok(())
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let log = tenant.log.clone();
    let logs = [log.as_str(), CLUSTER_LOG];
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    let plain = Issuer::drawn(seed, "https://t.example/plain", 1);
    let empty = Issuer::drawn(seed, "https://t.example/empty", 1);
    world.shell.kinds_listed = [REVIEWER, HELPER, AUDITOR].map(str::to_owned).to_vec();

    // What can't be bound claims nothing, so these leave both logs as they were and the pair free.
    let before = world.lengths(&logs)?;
    for list in NO_LIST {
        let request = world.bind_request(&tenant, &site, AUDIENCE, &[SIGNS_PEOPLE, (AGENT_KINDS, list)]);
        refused(
            &world.http(&request)?,
            "malformed_body",
            &format!("a binding listing {list}"),
        )?;
    }
    if world.lengths(&logs)? != before {
        return Err("a binding that lists no kinds a binding could hold changed a log".into());
    }

    // The route takes a list, and the binding keeps it. An empty one, or none, lists nothing.
    let list = format!(r#"["{REVIEWER}","{HELPER}","{AUDITOR}"]"#);
    world.bind(&tenant, &site, AUDIENCE, &[SIGNS_PEOPLE, (AGENT_KINDS, &list)])?;
    world.bind(&tenant, &plain, AUDIENCE, &[SIGNS_PEOPLE])?;
    world.bind(&tenant, &empty, AUDIENCE, &[SIGNS_PEOPLE, (AGENT_KINDS, "[]")])?;
    let commits = world.commits(&log)?;
    let wanted = Value::List(vec![text(REVIEWER), text(HELPER), text(AUDITOR)]);
    let holds_it = commits.iter().any(|commit| {
        commit
            .written
            .iter()
            .any(|written| written.fields.get(&name(AGENT_KINDS)) == Some(&wanted))
    });
    if !holds_it {
        return Err("the tenant's log holds no binding with the list its route was given".into());
    }

    let now = world.now_ms();
    let ann = site.signed(&Claims::of(AUDIENCE, ANN, now));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;
    let write = world.post(&move_path(&app, NOTE, "n1", "write"), Some(&ann), WRITE);
    let answer = world.http(&write)?;
    goes(&answer, "a person's first move")?;
    let note = format!("{}Note-n1", actors_in(&answer, "Note-n1")?);

    let of = |issuer: &Issuer, kind: &str| {
        issuer.signed(
            &Claims::of(AUDIENCE, ANN, now)
                .by_program("a-program")
                .saying(AGENT_KIND_CLAIM, kind),
        )
    };
    let reviewer = of(&site, REVIEWER);
    let helper = of(&site, HELPER);
    let auditor = of(&site, AUDITOR);
    let no_claim = site.signed(&Claims::of(AUDIENCE, ANN, now).by_program("a-program"));
    let off_the_list = of(&site, STRANGER);
    let under_plain = of(&plain, REVIEWER);
    let under_empty = of(&empty, REVIEWER);
    let credentials = [
        &reviewer,
        &helper,
        &auditor,
        &no_claim,
        &off_the_list,
        &under_plain,
        &under_empty,
    ];
    world.shell.never_kept.extend(credentials.into_iter().cloned());

    // A reviewer does all three, and its commit says who it is. A guard and a door each read the same principal.
    moves_as(
        world,
        &app,
        "a reviewer",
        &reviewer,
        "n1",
        &Ends {
            review: None,
            checked: None,
            barred: None,
        },
    )?;
    let commits = world.log_of(&note)?;
    let person = commits
        .iter()
        .find(|commit| commit.action.as_str() == "write")
        .map(|commit| commit.principal.id().clone())
        .ok_or("the person's first move left no commit")?;
    for commit in commits.iter().filter(|commit| commit.action.as_str() != "write") {
        let principal = &commit.principal;
        if principal.kind() != CallerKind::AgentForPerson
            || principal.acting_for() != Some(&person)
            || principal.agent_kind() != Some(&name(REVIEWER))
        {
            return Err(format!("a reviewer's {} ran as {principal:?}", commit.action.as_str()).into());
        }
    }

    // A helper is permitted what a statement permits any agent, and stopped by what names it.
    moves_as(
        world,
        &app,
        "a helper",
        &helper,
        "n1",
        &Ends {
            review: Some("not_allowed"),
            checked: Some("guard"),
            barred: Some("not_allowed"),
        },
    )?;
    // A kind its binding lists and no statement names is a known kind that isn't the one a forbid names.
    moves_as(
        world,
        &app,
        "an auditor",
        &auditor,
        "n1",
        &Ends {
            review: Some("not_allowed"),
            checked: Some("guard"),
            barred: None,
        },
    )?;
    // Each of these is an agent of no known kind, so a permit by kind misses and a forbid by kind holds.
    for (who, credential) in [
        ("a program that claims no kind", &no_claim),
        ("a program that claims a kind off its list", &off_the_list),
        ("a program under a binding that lists none", &under_plain),
        ("a program under a binding with an empty list", &under_empty),
    ] {
        moves_as(world, &app, who, credential, "n1", &OF_NO_KIND)?;
    }
    let commits = world.log_of(&note)?;
    for commit in commits.iter().filter(|commit| commit.action.as_str() != "write") {
        let kind = commit.principal.agent_kind().map(|kind| kind.as_str().to_owned());
        let allowed = match commit.action.as_str() {
            "review" | "checked" => kind.as_deref() == Some(REVIEWER),
            "barred" => kind.as_deref() == Some(REVIEWER) || kind.as_deref() == Some(AUDITOR),
            _ => false,
        };
        if !allowed {
            return Err(format!("{} ran as {:?}", commit.action.as_str(), commit.principal).into());
        }
    }

    // Under the seed's faults, what its list holds is read from the log as it stands, whoever holds it now.
    let mut work = Vec::new();
    let mut each = Vec::new();
    for at in 0..WORK {
        let note = format!("w{at}");
        let write = world.post(&move_path(&app, NOTE, &note, "write"), Some(&ann), WRITE);
        goes(&world.http(&write)?, "a person's first move")?;
        let review = world.post(&move_path(&app, NOTE, &note, "review"), Some(&reviewer), "{}");
        work.push(Work::good(&review));
        each.push(review);
        for credential in [&helper, &no_claim, &off_the_list, &under_plain] {
            let stopped = world.post(&move_path(&app, NOTE, &note, "review"), Some(credential), "{}");
            work.push(Work::never(&stopped));
        }
    }
    world.under_faults(work)?;
    for request in &each {
        let answer = world.http_until_told(request)?;
        goes(
            &answer,
            &format!("a reviewer's review, once the faults are over: {}", shown(&answer)),
        )?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
