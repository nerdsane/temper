//! A credential verified under a binding bound to one app acts only in that app (S-AUTH-02, its default until Sesh
//! answers: "an issuer and audience pair may be bound to one app, and such a credential is refused elsewhere with a typed
//! reason"). A run's pass is an agent's credential acting for its person, so verified under the tenant's site binding it
//! acts in every app of the tenant that lets that person's agents in: on Rita's node the pass Axia's agent holds could
//! move Steerflow's records. Under a pair of its own bound to Axia it can't (t-v2-run-pass-one-app, focus-temper-v2, 25
//! November). Until this unit the platform's binding route took no app, so no binding made through the front was bound to
//! one, and a credential bound to one went through on a route that names no app.
//!
//! The run installs two kinds counters in the first tenant through the front with the seed's faults held, `here` and
//! `there`, each of whose `start` is permitted to an agent of the kind `fixer`, and the faults then begin. The platform
//! binds the tenant's own issuer, the one that signs its people in, to that tenant again for an audience of its own,
//! under a key of the runs' own (a program outside v2 holds it), its list `fixer`, bound to `here`: the pair a node's
//! control plane binds for an app's runs. Its credentials are each an agent of the kind `fixer` acting for a subject of
//! the runs' own, never the tenant's person, so no permit that names the owner applies to them (t-v2-run-pass-one-app).
//! What it holds the run to, as callers at the fronts see it:
//! - the binding is done;
//! - a pass starts a counter in `here`, which is done, and asking the front whether it may start another in `here` is
//!   allowed;
//! - the pass starting a counter in `there`, asking the front whether it may start one there (`POST /api/authorize`),
//!   reading a counter there, and reading the kernel's routes (`GET /api/routes`, a route that names no app) are each
//!   refused 403 `bound_to_another_app`, the one answer for them all;
//! - the tenant's person's own credential, under the site's pair of the same issuer, reads the kernel's routes, which is
//!   done: only the pair bound to `here` is held to it.
//!
//! A pair bound to one app can't change an app either, its grants among them (S-AUTH-02; t-v2-run-pass-grants, Opus
//! review of v2-runs-master, focus-temper-v2, 28 November). `here` declares the role `owner`, which may give its grants,
//! and the platform gives it to the tenant's person. The platform binds the same issuer for a third audience, its agents
//! managing apps (`manages_apps`), bound to no app. Then the role `owner`, an approver and a key's use are each given in
//! `here` (`POST /apps/<app>/grants`), to a holder of its own:
//! - by the tenant's person, and by an agent managing apps acting for that person: each done;
//! - by a pass bound to `here` acting for that person, which holds the person's grants as an agent for them does:
//!   refused 403, since a pass taken from a run's sandbox would otherwise make anyone an owner of its app.
//!
//! After the binding the run lets the window a node's door may answer a binding from what it last heard pass, under the
//! faults while they are on, as keys_follow_the_binding does. Each request is sent again while it is told 503 or nothing,
//! or, for an ask, while its actor's answer is not known, as there.
//!
//! check = "a_pass_acts_only_in_its_app"
//! covers = ["S-AUTH-02"]
//! route = "dst"

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use temper_api::ApiAnswer;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_sim::{Failure, Schedule, WIDEST_SKEW_MS};

use crate::client::To;
use crate::suite::apps::{self, Loaded, Place, move_path};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_pass_acts_only_in_its_app",
    run: a_pass_acts_only_in_its_app,
}];

/// The audience the runs' pair is bound for: its issuer is the tenant's own.
const RUNS_AUDIENCE: &str = "app-scoped-runs";
/// The audience of the same issuer's agents that manage apps, bound to no app.
const MANAGING_AUDIENCE: &str = "app-managing-agents";
/// The kind its credentials claim, which its binding lists and both counters permit to start.
const FIXER: &str = "fixer";
/// The one refusal of a credential bound to one app, on any route that does not name that app.
const ANOTHER_APP: &str = "bound_to_another_app";
/// How long a credential the issuer signs is good for, in seconds: the issuer's own choice, outside v2.
const CREDENTIAL_LIFE_S: u64 = 3_600;
/// How many times a request is sent while it is not ended, under the faults and again once quiet.
const ATTEMPTS: usize = 8;
/// The guarded counter's text, which the kinds counter edits, as keys_follow_the_binding's does.
const GUARDED: &str = include_str!("../suite/apps/guarded.qnt");
const ROLES: &str = r#"pure val roles: List[str] = ["stopper"]"#;
const OWNED_ROLES: &str = r#"pure val roles: List[str] = ["stopper", "owner"]"#;
const STOPPER: &str = r#"{ decide: Permit, who: HasRole("stopper"), what: MovesOf({ record: "Counter", moves: ["stop"] }), when: Always },"#;
const KINDS: &str = r#"
  pure val agent_kinds: List[str] = ["fixer"]"#;
const FIXER_STARTS: &str = r#"
    { decide: Permit, who: CallerAgentOfKind("fixer"), what: MovesOf({ record: "Counter", moves: ["start"] }), when: Always },
    { decide: Permit, who: HasRole("owner"), what: ChangesOfApp(AppGiveGrant), when: Always },"#;

pub fn a_pass_acts_only_in_its_app(seed: u64) -> Ending {
    let mut run = match kinds_counter()
        .and_then(|here| Ok((here, kinds_counter()?)))
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|(here, there)| Run::start_set_up_before_the_faults(seed, vec![("here", here), ("there", there)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = scoped(&mut run);
    run.ended(judged.err())
}

fn scoped(run: &mut Run) -> Result<(), Failure> {
    let place = |at: usize| run.more.get(at).copied().flatten();
    let (Some((here, made)), Some((there, _))) = (
        place(0).and_then(|place| app_at(run, place)),
        place(1).and_then(|place| app_at(run, place)),
    ) else {
        return Err(failed(
            run,
            "nothing tested: the first tenant does not have both kinds counters installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let issuer = RunsIssuer::drawn(seed, &made.issuer.name, RUNS_AUDIENCE);
    let manager = RunsIssuer::drawn(seed, &made.issuer.name, MANAGING_AUDIENCE);
    let person = person_of(0, &made.tenant);
    let mut asking = Asking { quiet: false };
    let platform = (&By::Platform, Ends::Answered);
    let site = By::Person(Box::new(made.issuer.clone()), person);
    let pass = By::Agent(Box::new(issuer.clone()), here.clone(), format!("runs-of-{here}"));
    let start = r#"{"from_count":0}"#;

    let bind = format!("/tenants/{}/issuers", made.tenant);
    let answer = ended(
        run,
        &mut asking,
        platform,
        (&bind, &format!("bind-runs-{seed}")),
        &issuer.binding(&format!(r#""app":"{here}""#)),
    )?;
    expect(
        run,
        answer.as_ref(),
        "",
        &format!("the platform's binding of the tenant's issuer for {RUNS_AUDIENCE}"),
    )?;
    let answer = ended(
        run,
        &mut asking,
        platform,
        (&bind, &format!("bind-managing-{seed}")),
        &manager.binding(r#""manages_apps":true"#),
    )?;
    expect(
        run,
        answer.as_ref(),
        "",
        &format!("the platform's binding of the tenant's issuer for {MANAGING_AUDIENCE}"),
    )?;
    wait_out_the_window(run)?;

    let in_here = move_path(&here, "Counter", &format!("pass-here-{seed}"), "start");
    let answer = ended(
        run,
        &mut asking,
        (&pass, Ends::Answered),
        (&in_here, &format!("here-{seed}")),
        start,
    )?;
    expect(
        run,
        answer.as_ref(),
        "",
        "a pass bound to here, starting a counter in here,",
    )?;
    let ask_here = format!(
        r#"{{"app":"{here}","moves":[{{"set":"Counter","id":"ask-here-{seed}","action":"start","input":{{"from_count":0}}}}]}}"#
    );
    let answer = ended(
        run,
        &mut asking,
        (&pass, Ends::Known),
        ("/api/authorize", ""),
        &ask_here,
    )?;
    expect(
        run,
        answer.as_ref(),
        r#""allowed":true"#,
        "a pass bound to here, asking whether it may start a counter in here,",
    )?;

    let in_there = move_path(&there, "Counter", &format!("pass-there-{seed}"), "start");
    let answer = ended(
        run,
        &mut asking,
        (&pass, Ends::Answered),
        (&in_there, &format!("there-{seed}")),
        start,
    )?;
    another_app(
        run,
        answer.as_ref(),
        "a pass bound to here, starting a counter in there,",
    )?;

    let ask = format!(
        r#"{{"app":"{there}","moves":[{{"set":"Counter","id":"ask-{seed}","action":"start","input":{{"from_count":0}}}}]}}"#
    );
    let answer = ended(run, &mut asking, (&pass, Ends::Known), ("/api/authorize", ""), &ask)?;
    another_app(
        run,
        answer.as_ref(),
        "a pass bound to here, asking whether it may start a counter in there,",
    )?;

    let read = format!("/apps/{there}/tdata/Counter('pass-here-{seed}')");
    let answer = ended(run, &mut asking, (&pass, Ends::Answered), (&read, ""), "")?;
    another_app(
        run,
        answer.as_ref(),
        "a pass bound to here, reading a counter in there,",
    )?;

    let answer = ended(run, &mut asking, (&pass, Ends::Answered), ("/api/routes", ""), "")?;
    another_app(
        run,
        answer.as_ref(),
        "a pass bound to here, reading the kernel's routes, which name no app,",
    )?;

    let answer = ended(run, &mut asking, (&site, Ends::Answered), ("/api/routes", ""), "")?;
    expect(
        run,
        answer.as_ref(),
        "",
        "the tenant's person, under the site's pair, reading the kernel's routes,",
    )?;
    grants(run, &mut asking, (&made, &here), (&site, &issuer, &manager))
}

/// The role `owner`, an approver and a key's use, each given in `here` by the tenant's person and by an agent managing
/// apps for them, which is done, and by a pass bound to `here` acting for them, which is refused 403.
fn grants(
    run: &mut Run,
    asking: &mut Asking,
    (made, here): (&Made, &str),
    (site, issuer, manager): (&By, &RunsIssuer, &RunsIssuer),
) -> Result<(), Failure> {
    let (seed, person) = (run.swarm.seed, person_of(0, &made.tenant));
    let owner = format!(
        r#"{{"issuer":"{}","subject":"{person}","role":"owner"}}"#,
        made.issuer.name
    );
    let given = format!("/tenants/{}/apps/{here}/grants", made.tenant);
    let answer = ended(
        run,
        asking,
        (&By::Platform, Ends::Answered),
        (&given, &format!("owner-{seed}")),
        &owner,
    )?;
    expect(
        run,
        answer.as_ref(),
        "",
        "the platform giving the tenant's person the role owner in here,",
    )?;
    let managing = By::Agent(Box::new(manager.clone()), here.to_owned(), person.clone());
    let pass = By::Agent(Box::new(issuer.clone()), here.to_owned(), person);
    let path = format!("/apps/{here}/grants");
    let mut at = 0;
    for (what, gives) in [
        ("the role owner", r#""role":"owner""#),
        ("an approver", r#""approver":true"#),
        (
            "a key's use",
            r#""key_of_module":"relay","key_for_destination":"outside""#,
        ),
    ] {
        for (who, by, bound) in [
            ("the tenant's person", site, false),
            (
                "an agent managing apps, acting for the tenant's person,",
                &managing,
                false,
            ),
            ("a pass bound to here, acting for the tenant's person,", &pass, true),
        ] {
            at += 1;
            let body = format!(r#"{{"subject":"holder-{at}-of-{}",{gives}}}"#, made.tenant);
            let key = format!("grant-{at}-{seed}");
            let answer = ended(run, asking, (by, Ends::Answered), (&path, &key), &body)?;
            let what = format!("{who} giving {what} in here,");
            if !bound {
                expect(run, answer.as_ref(), "", &what)?;
            } else if !answer.as_ref().is_some_and(|answer| answer.status == 403) {
                return Err(failed(
                    run,
                    format!(
                        "{what} was told {}, where it should be refused 403",
                        said(answer.as_ref())
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// That an answer came and is the one refusal of a credential bound to one app elsewhere: 403 `bound_to_another_app`.
fn another_app(run: &Run, answer: Option<&ApiAnswer>, what: &str) -> Result<(), Failure> {
    if answer.is_some_and(|answer| answer.status == 403 && String::from_utf8_lossy(&answer.body).contains(ANOTHER_APP))
    {
        return Ok(());
    }
    Err(failed(
        run,
        format!(
            "{what} was told {}, where it should be refused 403 {ANOTHER_APP}",
            said(answer)
        ),
    ))
}

/// Who signs a request: the platform, the runs' issuer for its agent running for this app acting for this subject, or
/// the tenant's issuer for this subject signed in at the site.
#[derive(Clone)]
enum By {
    Platform,
    Agent(Box<RunsIssuer>, String, String),
    Person(Box<Issuer>, String),
}

/// A request sent while it is not ended, `ATTEMPTS` times under the faults and, if none of those ended it, `ATTEMPTS`
/// times more once the faults stop: its last answer. An empty body is a read.
fn ended(
    run: &mut Run,
    asking: &mut Asking,
    (by, ends): (&By, Ends),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = told(run, (by, ends), (path, key), body)?;
    if !last.as_ref().is_some_and(|answer| ends.by(answer)) && !asking.quiet {
        run.sim.quiet(&mut run.judge)?;
        run.drain()?;
        asking.quiet = true;
        last = told(run, (by, ends), (path, key), body)?;
    }
    Ok(last)
}

/// A request at whichever front its tries reach, sent again, under its key if it has one, while no try is answered or
/// its answer does not end it, at most `ATTEMPTS` times: its last answer.
fn told(
    run: &mut Run,
    (by, ends): (&By, Ends),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = None;
    for _ in 0..ATTEMPTS {
        let (path, key, body, by, platform) = (
            path.to_owned(),
            key.to_owned(),
            body.to_owned(),
            by.clone(),
            run.platform.clone(),
        );
        let request = Box::new(move |now_ms: u64| {
            let credential = match &by {
                By::Platform => platform.signed(&Claims::of("platform", "operator", now_ms)),
                By::Agent(issuer, app, subject) => issuer.signed(app, subject, now_ms),
                By::Person(issuer, subject) => issuer.signed(&Claims::of(AUDIENCE, subject, now_ms)),
            };
            if body.is_empty() {
                front::get(&path, Some(&credential))
            } else {
                front::post(&path, &key, Some(&credential), &body)
            }
        });
        last = run.at_a_front(To::Any, None, request)?;
        if last.as_ref().is_some_and(|answer| ends.by(answer)) {
            break;
        }
    }
    Ok(last)
}

/// The issuer of run passes, under the tenant's issuer's name: a program outside v2 with a key of its own, whose
/// credentials claim an agent's kind.
#[derive(Clone)]
struct RunsIssuer {
    name: String,
    audience: &'static str,
    key: SigningKey,
}

impl RunsIssuer {
    /// Its key, drawn from the seed, for this audience.
    fn drawn(seed: u64, name: &str, audience: &'static str) -> Self {
        let mut draws = Schedule::stream(seed, "runs issuer");
        loop {
            let mut bytes = [0; 32];
            for byte in &mut bytes {
                *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
            }
            if let Ok(key) = SigningKey::from_slice(&bytes) {
                return Self {
                    name: name.to_owned(),
                    audience,
                    key,
                };
            }
        }
    }

    /// What binds it to a tenant for its audience with its key, its agents of the kind `fixer`, and this field: the app
    /// it is bound to, or its mark.
    fn binding(&self, field: &str) -> String {
        let point = self.key.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        format!(
            r#"{{"issuer":"{}","audience":"{}","keys":[{{"kid":"r","crv":"P-256","x":"{}","y":"{}"}}],"agent_kinds":["{FIXER}"],{field}}}"#,
            self.name,
            self.audience,
            hex(x),
            hex(y)
        )
    }

    /// A credential given to the program running for this app, for an agent of the kind `fixer` acting for this subject.
    fn signed(&self, app: &str, subject: &str, now_ms: u64) -> String {
        let expires = (now_ms / 1_000).saturating_add(CREDENTIAL_LIFE_S);
        let header = r#"{"alg":"ES256","kid":"r"}"#;
        let payload = format!(
            r#"{{"iss":"{}","aud":"{}","sub":"{subject}","exp":{expires},"client_id":"run:{app}:{FIXER}","agent_kind":"{FIXER}"}}"#,
            self.name, self.audience
        );
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.key.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
}

/// The guarded counter, its agent kind declared and its start permitted to a `fixer` too, and its role `owner` declared,
/// which may give its grants. The policy judge holds its moves to this bundle (inv_policy.rs, `OWNED`).
pub fn kinds_counter() -> Result<Loaded, String> {
    apps::edited(("guarded.qnt", GUARDED, &apps::guarded()?), |text| {
        (text.contains(ROLES) && text.contains(STOPPER)).then(|| {
            text.replacen(ROLES, &format!("{OWNED_ROLES}{KINDS}"), 1).replacen(
                STOPPER,
                &format!("{STOPPER}{FIXER_STARTS}"),
                1,
            )
        })
    })
}

/// Where a request is: under the faults, or once they stopped.
struct Asking {
    quiet: bool,
}

/// What ends a request: an answer not 503, and for an ask one whose actor's answer is known.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ends {
    Answered,
    Known,
}

impl Ends {
    fn by(self, answer: &ApiAnswer) -> bool {
        !front::unavailable(answer)
            && (self == Self::Answered || !String::from_utf8_lossy(&answer.body).contains(r#""unknown":true"#))
    }
}

/// The window a node's door may answer a binding's read from what it last heard, on any node's clock: `GRANTS_ASK_AGAIN`
/// and twice the widest skew, let pass on the run's clock with every node taking steps.
fn wait_out_the_window(run: &mut Run) -> Result<(), Failure> {
    let window = GRANTS_ASK_AGAIN
        .value()
        .0
        .saturating_add(WIDEST_SKEW_MS)
        .saturating_add(WIDEST_SKEW_MS);
    let every = run.swarm.nodes.clone();
    run.sim.pass(window, &every, &mut run.judge)
}

/// That an answer is done (200), and says this.
fn expect(run: &Run, answer: Option<&ApiAnswer>, says: &str, what: &str) -> Result<(), Failure> {
    if answer.is_some_and(|answer| front::done(answer) && String::from_utf8_lossy(&answer.body).contains(says)) {
        return Ok(());
    }
    Err(failed(
        run,
        format!("{what} was told {}, where it should be done", said(answer)),
    ))
}

fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().fold(0_u32, |total, byte| (total << 8) | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            let index = (bits >> (18 - 6 * at)) & 63;
            out.push(char::from(LETTERS[usize::try_from(index).unwrap_or(0)]));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A counter's id, as the API named it, and the made tenant it is in.
fn app_at(run: &Run, place: Place) -> Option<(String, Made)> {
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
    let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
    Some((app.1.clone(), made.clone()))
}

fn said(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
