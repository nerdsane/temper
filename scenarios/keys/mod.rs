//! A binding's keys are the set the platform last named for it, not the set it was first bound with (S-AUTH-02: "a
//! credential counts only when its signature verifies against an issuer bound to one tenant"). Until this unit the
//! kernel's rotate_keys had no route: a second `bind_issuer` for the pair is refused `already_recorded`, so no key could be
//! added to a bound pair, neither a site's next signing key nor a runs key beside it (t-v2-run-tokens, 25 November).
//!
//! The run installs the kinds counter (agent_kinds_follow_the_binding's, whose `start` is permitted to an agent of the kind
//! `fixer`) through the front with the seed's faults held, and the faults then begin. The platform binds an issuer of
//! agents to the first tenant for an audience of its own, with one key, `a`, its list `fixer`, and no mark that it signs
//! people in. The issuer holds a second key, `b`, it has not published. Its credentials, signed by either key, are each an
//! agent of the kind `fixer` acting for the tenant's person, which asks the front whether it may start a counter
//! (`POST /api/authorize`, decided by the counter's actor, committing nothing). What it holds the run to, as callers at
//! the fronts see it:
//! - before any change, a credential signed by `b` is not verified, so its ask is not done;
//! - the platform's `POST /tenants/<id>/issuers/keys` naming the pair and the keys `a` and `b` is done, and then a
//!   credential signed by `b` is told it may, and one signed by `a` still is;
//! - the platform names the key `b` alone, which is done, and a credential signed by `a` is then not verified: the set is
//!   written whole, so it drops a key as it adds one.
//!
//! After each change the run lets the window a node's request handler may answer a binding from what it last heard pass, under the
//! faults while they are on, as agent_kinds_follow_the_binding does. Each request is sent again while it is told 503 or
//! nothing, or, for an ask, while its actor's answer is not known, as there.
//!
//! check = "keys_follow_the_binding"
//! covers = ["S-AUTH-02"]
//! route = "dst"

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use temper_api::ApiAnswer;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_sim::{Failure, Schedule, WIDEST_SKEW_MS};

use crate::client::To;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "keys_follow_the_binding",
    run: keys_follow_the_binding,
}];

/// The issuer whose keys change, and the audience its pair is bound for: a program outside v2 that signs its agents'
/// credentials.
const KEYED_ISSUER: &str = "https://keyed-agents.example/";
const KEYED_AUDIENCE: &str = "keyed-runs";
/// The program its credentials are given to, which makes each holder an agent acting for its subject (S-AUTH-01).
const KEYED_PROGRAM: &str = "run:keys";
/// The kind its credentials claim, which its binding lists and the kinds counter permits to start.
const FIXER: &str = "fixer";
/// How long a credential the issuer signs is good for, in seconds: the issuer's own choice, outside v2.
const CREDENTIAL_LIFE_S: u64 = 3_600;
/// How many times a request is sent while it is not ended, under the faults and again once quiet.
const ATTEMPTS: usize = 8;
/// The guarded counter's text, which the kinds counter edits, as agent_kinds_follow_the_binding's does.
const GUARDED: &str = include_str!("../suite/apps/guarded.qnt");
const ROLES: &str = r#"pure val roles: List[str] = ["stopper"]"#;
const STOPPER: &str = r#"{ decide: Permit, who: HasRole("stopper"), what: MovesOf({ record: "Counter", moves: ["stop"] }), when: Always },"#;
const KINDS: &str = r#"
  pure val agent_kinds: List[str] = ["fixer"]"#;
const FIXER_STARTS: &str = r#"
    { decide: Permit, who: CallerAgentOfKind("fixer"), what: MovesOf({ record: "Counter", moves: ["start"] }), when: Always },"#;

pub fn keys_follow_the_binding(seed: u64) -> Ending {
    let mut run = match kinds_counter()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|counter| Run::start_set_up_before_the_faults(seed, vec![("kinds", counter)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = followed(&mut run);
    run.ended(judged.err())
}

fn followed(run: &mut Run) -> Result<(), Failure> {
    let place = run.more.first().copied().flatten();
    let Some((app, made)) = place.and_then(|place| app_at(run, place)) else {
        return Err(failed(
            run,
            "nothing tested: the first tenant has no kinds counter installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let issuer = KeyedIssuer::drawn(seed);
    let person = person_of(0, &made.tenant);
    let mut asking = Asking { quiet: false };
    let ask = format!(
        r#"{{"app":"{app}","moves":[{{"set":"Counter","id":"k-{seed}","action":"start","input":{{"from_count":0}}}}]}}"#
    );
    let bind = format!("/tenants/{}/issuers", made.tenant);
    let keys = format!("/tenants/{}/issuers/keys", made.tenant);
    let platform = (&By::Platform, Ends::Answered);
    let by_a = By::Agent(Box::new(issuer.clone()), Key::A, person.clone());
    let by_b = By::Agent(Box::new(issuer.clone()), Key::B, person);

    let answer = ended(
        run,
        &mut asking,
        platform,
        (&bind, &format!("bind-keys-{seed}")),
        &issuer.binding(),
    )?;
    expect(
        run,
        answer.as_ref(),
        "",
        &format!("the platform's binding of {KEYED_ISSUER} with key a"),
    )?;
    let answer = ended(run, &mut asking, (&by_b, Ends::Known), ("/api/authorize", ""), &ask)?;
    refused(
        run,
        answer.as_ref(),
        "an ask signed by key b, which its binding does not hold,",
    )?;

    let both = issuer.keys(&[Key::A, Key::B]);
    let answer = ended(run, &mut asking, platform, (&keys, &format!("keys-ab-{seed}")), &both)?;
    expect(
        run,
        answer.as_ref(),
        "",
        "the platform's rotate_keys naming keys a and b",
    )?;
    wait_out_the_window(run)?;
    let answer = ended(run, &mut asking, (&by_b, Ends::Known), ("/api/authorize", ""), &ask)?;
    expect(
        run,
        answer.as_ref(),
        r#""allowed":true"#,
        "an ask signed by key b, once its binding holds a and b,",
    )?;
    let answer = ended(run, &mut asking, (&by_a, Ends::Known), ("/api/authorize", ""), &ask)?;
    expect(
        run,
        answer.as_ref(),
        r#""allowed":true"#,
        "an ask signed by key a, once its binding holds a and b,",
    )?;

    let only_b = issuer.keys(&[Key::B]);
    let answer = ended(run, &mut asking, platform, (&keys, &format!("keys-b-{seed}")), &only_b)?;
    expect(
        run,
        answer.as_ref(),
        "",
        "the platform's rotate_keys naming key b alone",
    )?;
    wait_out_the_window(run)?;
    let answer = ended(run, &mut asking, (&by_a, Ends::Known), ("/api/authorize", ""), &ask)?;
    refused(
        run,
        answer.as_ref(),
        "an ask signed by key a, once its binding holds b alone,",
    )
}

/// That an answer came and is a refusal of who is calling: not done, and not the 503 a node gives when it cannot say.
fn refused(run: &Run, answer: Option<&ApiAnswer>, what: &str) -> Result<(), Failure> {
    if answer.is_some_and(|answer| !front::done(answer) && !front::unavailable(answer) && answer.status / 100 == 4) {
        return Ok(());
    }
    Err(failed(
        run,
        format!("{what} was told {}, where its caller should be refused", said(answer)),
    ))
}

/// One of the issuer's two keys.
#[derive(Clone, Copy)]
enum Key {
    A,
    B,
}

impl Key {
    fn kid(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::B => "b",
        }
    }
}

/// Who signs a request: the platform, or the issuer's agent acting for this subject, under one of its keys.
#[derive(Clone)]
enum By {
    Platform,
    Agent(Box<KeyedIssuer>, Key, String),
}

/// A request sent while it is not ended, `ATTEMPTS` times under the faults and, if none of those ended it, `ATTEMPTS`
/// times more once the faults stop: its last answer.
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
                By::Agent(issuer, which, subject) => issuer.signed(*which, subject, now_ms),
            };
            front::post(&path, &key, Some(&credential), &body)
        });
        last = run.at_a_front(To::Any, None, request)?;
        if ends == Ends::Known && last.as_ref().is_some_and(front::undecided) {
            return Err(failed(
                run,
                format!(
                    "an authorize was told {}, a move of it decided at no position",
                    said(last.as_ref())
                ),
            ));
        }
        if last.as_ref().is_some_and(|answer| ends.by(answer)) {
            break;
        }
    }
    Ok(last)
}

/// The issuer of agents: a program outside v2 with two keys of its own, whose credentials claim an agent's kind.
#[derive(Clone)]
struct KeyedIssuer {
    a: SigningKey,
    b: SigningKey,
}

impl KeyedIssuer {
    /// Its keys, drawn from the seed.
    fn drawn(seed: u64) -> Self {
        let mut draws = Schedule::stream(seed, "keyed issuer");
        let mut key = || loop {
            let mut bytes = [0; 32];
            for byte in &mut bytes {
                *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
            }
            if let Ok(signing) = SigningKey::from_slice(&bytes) {
                return signing;
            }
        };
        let a = key();
        let b = key();
        Self { a, b }
    }

    fn signing(&self, which: Key) -> &SigningKey {
        match which {
            Key::A => &self.a,
            Key::B => &self.b,
        }
    }

    /// One key as a request names it.
    fn key_json(&self, which: Key) -> String {
        let point = self.signing(which).verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        format!(
            r#"{{"kid":"{}","crv":"P-256","x":"{}","y":"{}"}}"#,
            which.kid(),
            hex(x),
            hex(y)
        )
    }

    /// What binds it to a tenant for its audience with key `a` alone, its agents of the kind `fixer`.
    fn binding(&self) -> String {
        format!(
            r#"{{"issuer":"{KEYED_ISSUER}","audience":"{KEYED_AUDIENCE}","keys":[{}],"agent_kinds":["{FIXER}"]}}"#,
            self.key_json(Key::A)
        )
    }

    /// What sets its pair's keys to these, the whole set.
    fn keys(&self, which: &[Key]) -> String {
        let each: Vec<String> = which.iter().map(|key| self.key_json(*key)).collect();
        format!(
            r#"{{"issuer":"{KEYED_ISSUER}","audience":"{KEYED_AUDIENCE}","keys":[{}]}}"#,
            each.join(",")
        )
    }

    /// A credential given to its program for an agent of the kind `fixer` acting for this subject, signed by this key.
    fn signed(&self, which: Key, subject: &str, now_ms: u64) -> String {
        let expires = (now_ms / 1_000).saturating_add(CREDENTIAL_LIFE_S);
        let header = format!(r#"{{"alg":"ES256","kid":"{}"}}"#, which.kid());
        let payload = format!(
            r#"{{"iss":"{KEYED_ISSUER}","aud":"{KEYED_AUDIENCE}","sub":"{subject}","exp":{expires},"client_id":"{KEYED_PROGRAM}","agent_kind":"{FIXER}"}}"#
        );
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.signing(which).sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
}

/// The guarded counter, its agent kind declared and its start permitted to a `fixer` too.
fn kinds_counter() -> Result<Loaded, String> {
    apps::edited(("guarded.qnt", GUARDED, &apps::guarded()?), |text| {
        (text.contains(ROLES) && text.contains(STOPPER)).then(|| {
            text.replacen(ROLES, &format!("{ROLES}{KINDS}"), 1).replacen(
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
        !front::unavailable(answer) && (self == Self::Answered || !front::undecided(answer))
    }
}

/// The window a node's request handler may answer a binding's read from what it last heard, on any node's clock: `GRANTS_ASK_AGAIN`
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
    let wanted = if says.is_empty() {
        "done".to_owned()
    } else {
        format!("done saying {says}")
    };
    Err(failed(
        run,
        format!("{what} was told {}, where it should be {wanted}", said(answer)),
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

/// The kinds counter's id, as the API named it, and the made tenant it is in.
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
