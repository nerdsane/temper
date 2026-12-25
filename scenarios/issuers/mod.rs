//! An agent's kind comes from the list its issuer's binding declares, and that list is the binding's now, not what it
//! was when the pair was first bound (S-AUTH-08: "an agent's kind ... comes from a list the tenant's issuer binding
//! declares, read from a verified claim only if that kind is on the list"; a Permit for a kind "holds only for an agent
//! known to be of that kind"). Until this unit a pair's list was fixed at its first binding: a second `bind_issuer` for
//! the pair is refused `already_recorded`, and no route changed the list, so an operator who gave an app a new kind of
//! agent had to bind a new pair for it (Arni Ops on staging, 24 November).
//!
//! The run installs the storm's apps and a kinds counter (the suite's guarded counter whose `start` is also permitted to
//! an agent of the kind `fixer`, its agent kinds `finder` and `fixer`) through the front, with the seed's faults held,
//! and the faults then begin. The platform binds an issuer of agents to the first tenant for an audience of its own, its
//! list `finder` alone, with no mark that it signs people in, and gives its credentials to a program of its own, so each
//! is an agent acting for its subject. One of its credentials claims the kind `fixer`, for the tenant's person. That agent asks the front whether
//! it may start a counter (`POST /api/authorize`), which the counter's actor decides as it would decide the move, under
//! the agent's principal and its kind, and commits nothing. What it holds the run to, as callers at the fronts see it:
//! - before any change the agent is told it may not: `fixer` is not on the list, so the agent has no kind, and the
//!   counter permits its start to a person and a `fixer` alone;
//! - the platform's `POST /tenants/<id>/issuers/agent-kinds` naming the pair and the list `finder`, `fixer` is done, and
//!   the agent is then told it may;
//! - the platform names the list `finder` alone again, which is done, and the agent is told it may not: the list is
//!   written whole, so it narrows as it widens.
//!
//! The kinds counter commits nothing in the run: inv_policy's tables hold the suite's own apps, and none permits by an
//! agent's kind, so a move committed under the kinds counter's bundle is one no table there could judge.
//!
//! A node's request handler answers a read of a binding from what it last heard for up to `GRANTS_ASK_AGAIN` on its own clock
//! (decision 200's window, the one a key rotation has), and only the node that heard the set answered forgets what it
//! held at once. So after each set is done the run lets `GRANTS_ASK_AGAIN` and twice the widest skew pass on its clock,
//! under the faults while they are on, before the agent asks again, as grants_cut_off.rs waits out the same window.
//!
//! Each request is sent again while it is told 503 or nothing, or, for the agent's ask, while its actor's answer is not
//! known, `ATTEMPTS` times under the faults; one that is still not ended there is sent again `ATTEMPTS` times more once
//! the faults stop (`Sim::quiet`), and must end there: an answer that ends a request is judged at once, faults or not.
//!
//! check = "agent_kinds_follow_the_binding"
//! covers = ["S-AUTH-08"]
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
    name: "agent_kinds_follow_the_binding",
    run: agent_kinds_follow_the_binding,
}];

/// The guarded counter's text, which the kinds counter edits.
const GUARDED: &str = include_str!("../suite/apps/guarded.qnt");
/// The line of the guarded counter's policy that declares its roles, and the line of its statement for the stopper.
const ROLES: &str = r#"pure val roles: List[str] = ["stopper"]"#;
const STOPPER: &str = r#"{ decide: Permit, who: HasRole("stopper"), what: MovesOf({ record: "Counter", moves: ["stop"] }), when: Always },"#;
/// What the kinds counter adds after each: its agent kinds, and its start permitted to an agent of the kind `fixer`.
const KINDS: &str = r#"
  pure val agent_kinds: List[str] = ["finder", "fixer"]"#;
const FIXER_STARTS: &str = r#"
    { decide: Permit, who: CallerAgentOfKind("fixer"), what: MovesOf({ record: "Counter", moves: ["start"] }), when: Always },"#;
/// The kind the binding lists from the start, and the one the agent claims.
const FINDER: &str = "finder";
const FIXER: &str = "fixer";
/// The agents' issuer, and the audience its pair is bound for: a program outside v2 that signs its agents' credentials.
const AGENTS_ISSUER: &str = "https://agents.example/";
const AGENTS_AUDIENCE: &str = "runs";
/// The program its credentials are given to, which makes each holder an agent acting for its subject (S-AUTH-01).
const AGENTS_PROGRAM: &str = "fixer-runner";
/// How many times a request is sent while it is not ended, under the faults and again once quiet.
const ATTEMPTS: usize = 8;
/// How long a credential the agents' issuer signs is good for, in seconds: the issuer's own choice, outside v2.
const CREDENTIAL_LIFE_S: u64 = 3_600;

pub fn agent_kinds_follow_the_binding(seed: u64) -> Ending {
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

/// The guarded counter, its agent kinds declared and its start permitted to a `fixer` too.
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

/// What ends a request: an answer not 503, and for the agent's ask one whose actor's answer is known.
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

fn followed(run: &mut Run) -> Result<(), Failure> {
    let place = run.more.first().copied().flatten();
    let Some((app, made)) = place.and_then(|place| app_at(run, place)) else {
        return Err(failed(
            run,
            "nothing tested: the first tenant has no kinds counter installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let agents = AgentsIssuer::drawn(seed);
    let fixer = By::Agent(agents.clone(), person_of(0, &made.tenant));
    let mut asking = Asking { quiet: false };
    let ask = format!(
        r#"{{"app":"{app}","moves":[{{"set":"Counter","id":"k-{seed}","action":"start","input":{{"from_count":0}}}}]}}"#
    );
    let bind = format!("/tenants/{}/issuers", made.tenant);
    let body = agents.binding(&[FINDER]);
    let sent = (&By::Platform, Ends::Answered);
    let answer = ended(run, &mut asking, sent, (&bind, &format!("bind-{seed}")), &body)?;
    expect(
        run,
        answer.as_ref(),
        "",
        &format!("the platform's binding of {AGENTS_ISSUER} listing {FINDER}"),
    )?;
    let answer = ended(run, &mut asking, (&fixer, Ends::Known), ("/api/authorize", ""), &ask)?;
    expect(
        run,
        answer.as_ref(),
        r#""allowed":false"#,
        &format!("a {FIXER} agent's ask to start a counter, its binding listing {FINDER} alone,"),
    )?;
    let kinds = format!("/tenants/{}/issuers/agent-kinds", made.tenant);
    let widened = agents.kinds(&[FINDER, FIXER]);
    let answer = ended(run, &mut asking, sent, (&kinds, &format!("widen-{seed}")), &widened)?;
    expect(
        run,
        answer.as_ref(),
        "",
        &format!("the platform's set_agent_kinds of {FINDER}, {FIXER}"),
    )?;
    wait_out_the_window(run)?;
    let answer = ended(run, &mut asking, (&fixer, Ends::Known), ("/api/authorize", ""), &ask)?;
    expect(
        run,
        answer.as_ref(),
        r#""allowed":true"#,
        &format!("a {FIXER} agent's ask to start a counter, once its binding lists {FINDER} and {FIXER},"),
    )?;
    let narrowed = agents.kinds(&[FINDER]);
    let answer = ended(run, &mut asking, sent, (&kinds, &format!("narrow-{seed}")), &narrowed)?;
    expect(
        run,
        answer.as_ref(),
        "",
        &format!("the platform's set_agent_kinds of {FINDER} alone"),
    )?;
    wait_out_the_window(run)?;
    let answer = ended(run, &mut asking, (&fixer, Ends::Known), ("/api/authorize", ""), &ask)?;
    expect(
        run,
        answer.as_ref(),
        r#""allowed":false"#,
        &format!("a {FIXER} agent's ask to start a counter, once its binding lists {FINDER} alone again,"),
    )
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

/// Who signs a request: the platform, or an agent of the agents' issuer acting for this subject.
#[derive(Clone)]
enum By {
    Platform,
    Agent(AgentsIssuer, String),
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
                By::Agent(agents, subject) => agents.signed(subject, FIXER, now_ms),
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

/// The issuer of agents: a program outside v2 with a key of its own, whose credentials claim an agent's kind.
#[derive(Clone)]
struct AgentsIssuer {
    signing: SigningKey,
}

impl AgentsIssuer {
    /// Its key, drawn from the seed.
    fn drawn(seed: u64) -> Self {
        let mut draws = Schedule::stream(seed, "agents issuer");
        loop {
            let mut bytes = [0; 32];
            for byte in &mut bytes {
                *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
            }
            if let Ok(signing) = SigningKey::from_slice(&bytes) {
                return Self { signing };
            }
        }
    }

    /// The one key it publishes, as a request says it.
    fn key_json(&self) -> String {
        let point = self.signing.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        format!(r#"{{"kid":"k1","crv":"P-256","x":"{}","y":"{}"}}"#, hex(x), hex(y))
    }

    /// What binds it to a tenant for its audience, its agents of these kinds, with no mark that it signs people in.
    fn binding(&self, kinds: &[&str]) -> String {
        format!(
            r#"{{"issuer":"{AGENTS_ISSUER}","audience":"{AGENTS_AUDIENCE}","keys":[{}],"agent_kinds":{}}}"#,
            self.key_json(),
            listed(kinds)
        )
    }

    /// What sets its pair's agent kinds to these, the whole list.
    fn kinds(&self, kinds: &[&str]) -> String {
        format!(
            r#"{{"issuer":"{AGENTS_ISSUER}","audience":"{AGENTS_AUDIENCE}","agent_kinds":{}}}"#,
            listed(kinds)
        )
    }

    /// A credential given to its program for an agent of this kind acting for this subject, good for the issuer's
    /// credential life.
    fn signed(&self, subject: &str, kind: &str, now_ms: u64) -> String {
        let expires = (now_ms / 1_000).saturating_add(CREDENTIAL_LIFE_S);
        let header = r#"{"alg":"ES256","kid":"k1"}"#;
        let payload = format!(
            r#"{{"iss":"{AGENTS_ISSUER}","aud":"{AGENTS_AUDIENCE}","sub":"{subject}","exp":{expires},"client_id":"{AGENTS_PROGRAM}","agent_kind":"{kind}"}}"#
        );
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.signing.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
}

fn listed(kinds: &[&str]) -> String {
    let each: Vec<String> = kinds.iter().map(|kind| format!(r#""{kind}""#)).collect();
    format!("[{}]", each.join(","))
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
