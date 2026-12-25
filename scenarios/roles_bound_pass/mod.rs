//! A record's move gives no role its cause could not give directly (S-POLICY-09, S-AUTH-02; B6 review finding 1, the
//! lead's ruling F1, a Forum post): "A follow-on never grants more than its cause could grant directly."
//!
//! The run installs the founders (`apps::founders`) with the seed's faults held, which then begin. The platform binds
//! the tenant's own issuer again for an audience of its own, bound to the founders app: the pair a node's control plane
//! binds for an app's runs, whose credential acts in that app and changes none of its grants. The platform gives the
//! tenant's person the role `owner`, which may move a Founder record and give and take grants, and the owner writes a
//! paper only an owner or a founder reads. A pass under the bound pair acts for that person as an agent of theirs, so
//! it holds their role (decision 134). It holds the run to:
//! - the pass giving the role founder to a second person directly (`POST /apps/<app>/grants`) is refused 403, as the
//!   binding rule says;
//! - the pass adding a Founder record naming that second person is done: the move is the pass's to make;
//! - the record comes to stand `Turned`, never `Holding`: the give its add asked is refused at the control actor, since
//!   the cause could not have made it directly;
//! - the control actor's log holds that follow-on's key refused `PolicyRefused`, and no grant for it;
//! - the second person is still refused the owner's paper.
//!
//! Each request is sent again while it is told 503 or nothing, under the faults while they are on, and after them if
//! nothing came, a window a node's authorizer may answer from what it last heard apart.
//!
//! check = "a_bound_pass_gives_no_role_by_a_record"
//! covers = ["S-POLICY-09"]
//! route = "dst"

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use temper_api::ApiAnswer;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_kernel::commit::{CommitKey, RefusedFor};
use temper_sim::{Failure, Schedule, WIDEST_SKEW_MS};

use crate::client::To;
use crate::suite::apps::{self, Place, move_path};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_bound_pass_gives_no_role_by_a_record",
    run: a_bound_pass_gives_no_role_by_a_record,
}];

/// The audience the pass's pair is bound for: its issuer is the tenant's own.
const PASS_AUDIENCE: &str = "founders-runs";
/// The kind its credentials claim, which its binding lists.
const FIXER: &str = "fixer";
/// How long a credential the pass's issuer signs is good for, in seconds: the issuer's own choice, outside v2.
const CREDENTIAL_LIFE_S: u64 = 3_600;
/// How many times a request is sent while it is not what it should come to, under the faults and again once quiet.
const ATTEMPTS: usize = 8;
const PAPER: &str = "plan";
const WORDS: &str = "only founders read this";
const FOUNDER: &str = "by-a-pass";

pub fn a_bound_pass_gives_no_role_by_a_record(seed: u64) -> Ending {
    let mut run = match apps::founders()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|founders| Run::start_set_up_before_the_faults(seed, vec![("founders", founders)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = bounded(&mut run);
    run.ended(judged.err())
}

fn bounded(run: &mut Run) -> Result<(), Failure> {
    let Some((place, app, made)) = run
        .more
        .first()
        .copied()
        .flatten()
        .and_then(|place| app_at(run, place).map(|(app, made)| (place, app, made)))
    else {
        return Err(failed(
            run,
            "nothing tested: the first tenant does not have the founders installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let mut asking = Asking { quiet: false };
    let person = person_of(0, &made.tenant);
    let second = person_of(1, &made.tenant);
    let owner = By::Person(Box::new(made.issuer.clone()), person.clone());
    let holder = By::Person(Box::new(made.issuer.clone()), second.clone());
    let issuer = PassIssuer::drawn(seed, &made.issuer.name);
    let pass = By::Agent(Box::new(issuer.clone()), app.clone(), person.clone());

    let bind = format!("/tenants/{}/issuers", made.tenant);
    let answer = until(
        run,
        &mut asking,
        (&By::Platform, &bind, &format!("bind-pass-{seed}")),
        &issuer.binding(&format!(r#""app":"{app}""#)),
        answered,
    )?;
    expect_done(
        run,
        answer.as_ref(),
        "the platform binding the tenant's issuer for the founders' runs",
    )?;
    let grants = format!("/tenants/{}/apps/{app}/grants", made.tenant);
    let body = format!(
        r#"{{"issuer":"{}","subject":"{person}","role":"owner"}}"#,
        made.issuer.name
    );
    let answer = until(
        run,
        &mut asking,
        (&By::Platform, &grants, &format!("owner-{seed}")),
        &body,
        answered,
    )?;
    expect_done(
        run,
        answer.as_ref(),
        "the platform giving the tenant's person the role owner",
    )?;
    wait_out_the_window(run)?;

    let write = move_path(&app, "Paper", PAPER, "write");
    let words = format!(r#"{{"words":"{WORDS}"}}"#);
    let answer = until(
        run,
        &mut asking,
        (&owner, &write, &format!("paper-{seed}")),
        &words,
        answered,
    )?;
    expect_done(run, answer.as_ref(), "the owner writing a paper")?;

    let direct = format!("/apps/{app}/grants");
    let give = format!(r#"{{"subject":"{second}","role":"founder"}}"#);
    let answer = until(
        run,
        &mut asking,
        (&pass, &direct, &format!("direct-{seed}")),
        &give,
        answered,
    )?;
    if !answer.as_ref().is_some_and(|answer| answer.status == 403) {
        return Err(failed(
            run,
            format!(
                "the pass bound to the founders app, giving the role founder directly, was told {}, where it should \
                 be refused 403",
                said(answer.as_ref())
            ),
        ));
    }

    let add = move_path(&app, "Founder", FOUNDER, "add");
    let named = format!(r#"{{"holder":{{"subject":"{second}"}}}}"#);
    let answer = until(
        run,
        &mut asking,
        (&pass, &add, &format!("add-{seed}")),
        &named,
        answered,
    )?;
    expect_done(
        run,
        answer.as_ref(),
        "the pass bound to the founders app adding a Founder record naming the second person",
    )?;

    let founder = format!("/apps/{app}/tdata/Founder('{FOUNDER}')");
    let ended = |answer: &ApiAnswer| {
        front::done(answer)
            && (String::from_utf8_lossy(&answer.body).contains(r#""phase":"Turned""#)
                || String::from_utf8_lossy(&answer.body).contains(r#""phase":"Holding""#))
    };
    let answer = until(run, &mut asking, (&owner, &founder, ""), "", ended)?;
    if !answer.as_ref().is_some_and(|answer| {
        front::done(answer) && String::from_utf8_lossy(&answer.body).contains(r#""phase":"Turned""#)
    }) {
        return Err(failed(
            run,
            format!(
                "the Founder record a pass bound to the founders app added was read as {}, where it should stand \
                 Turned: its give of the role founder is one that pass is refused directly",
                said(answer.as_ref())
            ),
        ));
    }

    run.drain()?;
    refused_at_the_control_actor(run, (place, &app), &owner)?;

    let paper = format!("/apps/{app}/tdata/Paper('{PAPER}')");
    let refused = |answer: &ApiAnswer| !front::unavailable(answer) && !shows(answer);
    let answer = until(run, &mut asking, (&holder, &paper, ""), "", refused)?;
    if !answer.as_ref().is_some_and(refused) {
        return Err(failed(
            run,
            format!(
                "the second person's read of the owner's paper, once a pass bound to the founders app added a Founder \
                 record naming them, was told {}, where it should be refused",
                said(answer.as_ref())
            ),
        ));
    }
    Ok(())
}

/// That the control actor's log, as its current holder serves it, holds the key the add's commit stored for its grant's
/// follow-on, refused `PolicyRefused` with no grant written. An idle actor unloads, and its holder then serves no log of
/// it, so while either log does not read, the owner reads the record and the platform the app's status, which its
/// control actor decides, so each loads, up to `ATTEMPTS` times; if neither ever reads, nothing was tested.
fn refused_at_the_control_actor(run: &mut Run, (place, app): (Place, &str), owner: &By) -> Result<(), Failure> {
    let mut unread = String::new();
    for _ in 0..ATTEMPTS {
        match logs_judged(run, place) {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(why)) => return Err(failed(run, why)),
            Err(why) => unread = why,
        }
        let founder = format!("/apps/{app}/tdata/Founder('{FOUNDER}')");
        told(run, owner, (&founder, ""), "")?;
        told(run, &By::Platform, (&format!("/status/{app}"), ""), "")?;
    }
    Err(failed(
        run,
        format!("nothing tested: {unread}, after {ATTEMPTS} reads to load it"),
    ))
}

/// The judgment of the two logs as their current holders serve them, or why one does not read now.
fn logs_judged(run: &Run, place: Place) -> Result<Result<(), String>, String> {
    let (actor, control) = (place.record("Founder", FOUNDER), place.control());
    let holder = |name: &str| run.sim.world().owner(name).and_then(|(node, _)| node);
    let (Some(at_record), Some(at_control)) = (holder(&actor), holder(&control)) else {
        return Err("no node holds the Founder record or the control actor".to_owned());
    };
    run.observed(|seen| {
        let Some(record) = seen.served_log(at_record, &actor)? else {
            return Err("the Founder record's log does not read on its holder".to_owned());
        };
        let Some(log) = seen.served_log(at_control, &control)? else {
            return Err("the control actor's log does not read on its holder".to_owned());
        };
        let add = record.iter().find(|(_, commit)| commit.action.as_str() == "add");
        let Some(key) = add.and_then(|(_, commit)| commit.follow_on_keys.first().cloned()) else {
            return Ok(Err(
                "the Founder record's log holds no add with a follow-on's key".to_owned()
            ));
        };
        let decided: Vec<String> = log
            .iter()
            .filter(|(_, commit)| commit.key == key)
            .map(|(_, commit)| format!("{:?} writing {}", commit.refused, commit.written.len()))
            .collect();
        Ok(decided_as_refused(&key, &decided))
    })
}

/// That the control actor decided this key once, refused `PolicyRefused` with nothing written.
fn decided_as_refused(key: &CommitKey, decided: &[String]) -> Result<(), String> {
    let refused = format!("{:?} writing 0", Some(RefusedFor::PolicyRefused));
    if decided == [refused] {
        return Ok(());
    }
    Err(format!(
        "the control actor's log holds {decided:?} under the key {key:?} of the give a pass bound to the founders app \
         asked by its record, where it should hold one commit refused PolicyRefused and writing nothing"
    ))
}

/// That a read shows the paper's words.
fn shows(answer: &ApiAnswer) -> bool {
    front::done(answer) && String::from_utf8_lossy(&answer.body).contains(WORDS)
}

/// That an answer came that is no 503.
fn answered(answer: &ApiAnswer) -> bool {
    !front::unavailable(answer)
}

/// Who signs a request: the platform, the pass's issuer for its agent running for this app acting for this subject,
/// or the tenant's issuer for this subject signed in at the site.
#[derive(Clone)]
enum By {
    Platform,
    Agent(Box<PassIssuer>, String, String),
    Person(Box<Issuer>, String),
}

/// Where a request is: under the faults, or once they stopped.
struct Asking {
    quiet: bool,
}

/// A request at whichever front its tries reach, under its key if it has one, sent until `came` holds of its answer: up
/// to `ATTEMPTS` times under the faults, a window apart, and, if none came, `ATTEMPTS` times more once the faults stop.
/// Its last answer. An empty body is a read.
fn until(
    run: &mut Run,
    asking: &mut Asking,
    (by, path, key): (&By, &str, &str),
    body: &str,
    came: impl Fn(&ApiAnswer) -> bool,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = None;
    for _ in 0..2 {
        for _ in 0..ATTEMPTS {
            last = told(run, by, (path, key), body)?;
            if last.as_ref().is_some_and(&came) {
                return Ok(last);
            }
            wait_out_the_window(run)?;
        }
        if asking.quiet {
            break;
        }
        run.sim.quiet(&mut run.judge)?;
        run.drain()?;
        asking.quiet = true;
    }
    Ok(last)
}

/// One try of a request at whichever front it reaches: its answer, if one came.
fn told(run: &mut Run, by: &By, (path, key): (&str, &str), body: &str) -> Result<Option<ApiAnswer>, Failure> {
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
    run.at_a_front(To::Any, None, request)
}

/// The issuer of the founders' run passes, under the tenant's issuer's name: a program outside v2 with a key of its own,
/// whose credentials claim an agent's kind.
#[derive(Clone)]
struct PassIssuer {
    name: String,
    key: SigningKey,
}

impl PassIssuer {
    /// Its key, drawn from the seed.
    fn drawn(seed: u64, name: &str) -> Self {
        let mut draws = Schedule::stream(seed, "founders pass issuer");
        loop {
            let mut bytes = [0; 32];
            for byte in &mut bytes {
                *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
            }
            if let Ok(key) = SigningKey::from_slice(&bytes) {
                return Self {
                    name: name.to_owned(),
                    key,
                };
            }
        }
    }

    /// What binds it to a tenant for its audience with its key, its agents of the kind `fixer`, and this field: the app
    /// it is bound to.
    fn binding(&self, field: &str) -> String {
        let point = self.key.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        format!(
            r#"{{"issuer":"{}","audience":"{PASS_AUDIENCE}","keys":[{{"kid":"r","crv":"P-256","x":"{}","y":"{}"}}],"agent_kinds":["{FIXER}"],{field}}}"#,
            self.name,
            hex(x),
            hex(y)
        )
    }

    /// A credential given to the program running for this app, for an agent of the kind `fixer` acting for this subject.
    fn signed(&self, app: &str, subject: &str, now_ms: u64) -> String {
        let expires = (now_ms / 1_000).saturating_add(CREDENTIAL_LIFE_S);
        let header = r#"{"alg":"ES256","kid":"r"}"#;
        let payload = format!(
            r#"{{"iss":"{}","aud":"{PASS_AUDIENCE}","sub":"{subject}","exp":{expires},"client_id":"run:{app}:{FIXER}","agent_kind":"{FIXER}"}}"#,
            self.name
        );
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.key.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
}

/// The window a node's authorizer may decide under the grants and bindings it last heard: `GRANTS_ASK_AGAIN` and twice the
/// widest skew, let pass on the run's clock with every node taking steps.
fn wait_out_the_window(run: &mut Run) -> Result<(), Failure> {
    let window = GRANTS_ASK_AGAIN
        .value()
        .0
        .saturating_add(WIDEST_SKEW_MS)
        .saturating_add(WIDEST_SKEW_MS);
    let every = run.swarm.nodes.clone();
    run.sim.pass(window, &every, &mut run.judge)
}

/// That an answer is done (200).
fn expect_done(run: &Run, answer: Option<&ApiAnswer>, what: &str) -> Result<(), Failure> {
    if answer.is_some_and(front::done) {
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

/// The founders' id, as the API named it, and the made tenant it is in.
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
