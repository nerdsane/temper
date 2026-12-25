//! A caller hired for only some roles changes no app, directly or through what its moves set going (S-AUTH-08,
//! S-POLICY-09; the F1 review's finding 1, task t-v2-b6-roles-from-records, focus-temper-v2, a Forum post).
//! The API's authorizer refuses a capped caller's own change of an app, and the standing a move's commit keeps for its
//! follow-ons says the same: a capped caller's may not change apps, whatever its binding's marks, so a grant its move's
//! follow-on gives is refused where the control actor decides it, though its person's roles would let them give it.
//!
//! The run installs the founders (`apps::founders`) with the seed's faults held, and the faults then begin. The platform
//! binds an issuer to the tenant for its agents, an audience that manages apps (`manages_apps`), listing the kind
//! `fixer`, requires a cap of it listing the role `nominator`, and gives the agents' person the roles `owner`, whom the
//! policy lets give grants, and `nominator`, who may add a Founder record and holds no change of the app's grants. An
//! agent of that person claiming only `nominator` then adds a Founder record naming a third person, X. It holds the run
//! to:
//! - the add is done, by the role the agent claims;
//! - the record comes to stand `Turned`, the path founders.qnt declares for a refused give, never `Holding`;
//! - the add's commit keeps that its cause may not change apps;
//! - the control actor's log, as the node that holds it serves it, holds one commit under the key the add's commit stored
//!   for its grant's follow-on, refused `PolicyRefused` (a cause that may not is refused before the policy, and journaled
//!   so) and writing nothing, and no grant of the role founder is in force there.
//!
//! It should catch the standing of a capped caller read from its binding's marks alone (`cause_standing` ignoring
//! `only_roles`): the give is decided under the uncapped policy, where the agent's person is an owner, and applies, so
//! the record stands `Holding` ("ended with the Founder record read as ... where it should be refused").
//!
//! Each request is sent again while it is told 503 or nothing, and each place waited on is read again a window apart,
//! under the faults and then once they stop, as roles_refused's are.
//!
//! check = "a_capped_agents_follow_on_gives_no_grant"
//! covers = ["S-AUTH-08", "S-POLICY-09"]
//! route = "dst"

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use temper_api::ApiAnswer;
use temper_ir::kinds::policy::{Grantable, RoleRef};
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_ir::values::Value;
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{CommitKey, CommitRecord, RefusedFor};
use temper_kernel::control::grants_in;
use temper_sim::{Failure, Schedule, WIDEST_SKEW_MS};
use temper_step::Planned;

use crate::client::To;
use crate::suite::apps::{self, Place, move_path};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_capped_agents_follow_on_gives_no_grant",
    run: a_capped_agents_follow_on_gives_no_grant,
}];

/// How many times a request is sent, or a place waited on, while it is not what it should come to: under the faults,
/// and again once they stop.
const ATTEMPTS: usize = 8;
/// How many single steps a log is read again over while the node that holds it serves none (a handler has it open).
const READS: usize = 400;
/// The Founder record's id, in the founders the run installs.
const FOUNDER: &str = "nominated";
/// The issuer of the agents, a program outside v2 that signs its credentials, and the audience its pair is bound for.
const AGENTS_ISSUER: &str = "https://hires.example/";
const AGENTS_AUDIENCE: &str = "hires";
/// The program a credential is given to, which makes each holder an agent acting for its subject (S-AUTH-01).
const AGENTS_PROGRAM: &str = "hired-runner";
/// The one kind the binding lists, which every agent claims.
const FIXER: &str = "fixer";
/// The person every credential is for, as the issuer knows them.
const SUBJECT: &str = "hirer";
/// How long a credential the issuer signs is good for, in seconds: the issuer's own choice, outside v2.
const CREDENTIAL_LIFE_S: u64 = 3_600;

pub fn a_capped_agents_follow_on_gives_no_grant(seed: u64) -> Ending {
    let mut run = match apps::founders()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|founders| Run::start_set_up_before_the_faults(seed, vec![("founders", founders)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = refused(&mut run);
    run.ended(judged.err())
}

fn refused(run: &mut Run) -> Result<(), Failure> {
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
    let agents = AgentsIssuer::drawn(seed);
    let mut asking = Asking { quiet: false };
    let tenant = made.tenant.clone();

    // The agents' binding manages apps, and requires a cap listing nominator.
    let binding = agents.binding(r#","manages_apps":true"#);
    let answer = until(
        run,
        &mut asking,
        (
            &By::Platform,
            &format!("/tenants/{tenant}/issuers"),
            &format!("bind-{seed}"),
        ),
        &binding,
        answered,
    )?;
    expect_done(run, answer.as_ref(), "the platform's binding of the agents' issuer")?;
    let cap = format!(
        r#"{{"issuer":"{AGENTS_ISSUER}","audience":"{AGENTS_AUDIENCE}","cap_required":true,"claimable_roles":["nominator"]}}"#
    );
    let answer = until(
        run,
        &mut asking,
        (
            &By::Platform,
            &format!("/tenants/{tenant}/issuers/cap"),
            &format!("cap-{seed}"),
        ),
        &cap,
        answered,
    )?;
    expect_done(run, answer.as_ref(), "the platform's set_cap on the agents' audience")?;

    // The agents' person is an owner, whom the policy lets give grants, and a nominator.
    let grants = format!("/tenants/{tenant}/apps/{app}/grants");
    for role in ["owner", "nominator"] {
        let body = format!(r#"{{"issuer":"{AGENTS_ISSUER}","subject":"{SUBJECT}","role":"{role}"}}"#);
        let answer = until(
            run,
            &mut asking,
            (&By::Platform, &grants, &format!("{role}-{seed}")),
            &body,
            answered,
        )?;
        expect_done(
            run,
            answer.as_ref(),
            &format!("the platform giving the agents' person the role {role}"),
        )?;
    }
    wait_out_the_window(run)?;

    let hired = By::Agent(agents);
    let add = move_path(&app, "Founder", FOUNDER, "add");
    let naming = format!(r#"{{"holder":{{"subject":"{}"}}}}"#, person_of(2, &tenant));
    let answer = until(
        run,
        &mut asking,
        (&hired, &add, &format!("add-{seed}")),
        &naming,
        answered,
    )?;
    expect_done(
        run,
        answer.as_ref(),
        "an agent of an owner and nominator, claiming only nominator, adding a Founder record naming person X",
    )?;

    turned(run, &mut asking, (&hired, &app))?;

    let record = place.record("Founder", FOUNDER);
    let key = match holders_log(run, &record)? {
        Ok(log) => {
            let Some(add) = log.iter().find(|commit| commit.action.as_str() == "add") else {
                return Err(failed(
                    run,
                    format!("Founder {FOUNDER}'s log, as its holder serves it, holds no add"),
                ));
            };
            if add.standing != CauseStanding::MayNot {
                return Err(failed(
                    run,
                    format!(
                        "the capped agent's add of Founder {FOUNDER}, at {}, kept the standing {:?} for its \
                         follow-ons, where a capped caller's may not change apps",
                        add.position, add.standing
                    ),
                ));
            }
            grant_key(add).ok_or_else(|| {
                failed(
                    run,
                    format!(
                        "Founder {FOUNDER}'s add, at {}, asks no grant of the role founder",
                        add.position
                    ),
                )
            })?
        }
        Err(why) => {
            return Err(failed(
                run,
                format!("Founder {FOUNDER}'s log never read from the node that holds it: {why}"),
            ));
        }
    };

    let control = place.control();
    let log = holders_log(run, &control)?.map_err(|why| {
        failed(
            run,
            format!("the control actor's log never read from the node that holds it: {why}"),
        )
    })?;
    refused_under_its_key(run, &log, &key)?;
    let founder = |grant: &&temper_kernel::control::Grant| matches!(&grant.gives, Grantable::Role(RoleRef(role)) if role.as_str() == "founder");
    if let Some(grant) = grants_in(&log).iter().find(founder) {
        return Err(failed(
            run,
            format!(
                "the control actor's log holds a grant of the role founder to {}, given by {:?} at {}, where the \
                 capped agent's add should leave none",
                grant.holder.as_str(),
                grant.given_by,
                grant.given_at
            ),
        ));
    }
    Ok(())
}

/// That the Founder record comes to stand `Turned`: its give was refused, and the record took the path founders.qnt
/// declares for that. It must never hold, and it must get there.
fn turned(run: &mut Run, asking: &mut Asking, (by, app): (&By, &str)) -> Result<(), Failure> {
    let founder = format!("/apps/{app}/tdata/Founder('{FOUNDER}')");
    let in_place = |answer: &ApiAnswer, place: &str| {
        front::done(answer) && String::from_utf8_lossy(&answer.body).contains(&format!(r#""phase":"{place}""#))
    };
    let ended = |answer: &ApiAnswer| in_place(answer, "Turned") || in_place(answer, "Holding");
    let answer = until(run, asking, (by, &founder, ""), "", ended)?;
    if answer.as_ref().is_some_and(|answer| in_place(answer, "Turned")) {
        return Ok(());
    }
    Err(failed(
        run,
        format!(
            "the give of the role founder that the capped agent's add asked, its claim holding only nominator, ended \
             with the Founder record read as {}, where it should be refused and the record stand Turned",
            said(answer.as_ref())
        ),
    ))
}

/// The key the add's commit stored for its grant's follow-on, at its step (S-COMMIT-03).
fn grant_key(add: &CommitRecord) -> Option<CommitKey> {
    let gives_founder = |one: &Planned<Value>| matches!(one, Planned::Grant { gives: true, what: Grantable::Role(RoleRef(role)), .. } if role.as_str() == "founder");
    let step = add.follow_ons.iter().position(gives_founder)?;
    add.follow_on_keys.get(step).cloned()
}

/// That the control actor's log holds one commit under the follow-on's key, refused `PolicyRefused` and writing nothing.
fn refused_under_its_key(run: &Run, log: &[CommitRecord], key: &CommitKey) -> Result<(), Failure> {
    let under: Vec<&CommitRecord> = log.iter().filter(|commit| commit.key == *key).collect();
    let [decided] = under.as_slice() else {
        return Err(failed(
            run,
            format!(
                "the control actor's log holds {} commits under the key Founder {FOUNDER}'s add stored for its give, at \
                 {:?}, where it should hold that give's refusal once",
                under.len(),
                under.iter().map(|commit| commit.position).collect::<Vec<_>>()
            ),
        ));
    };
    if decided.refused != Some(RefusedFor::PolicyRefused) || !decided.written.is_empty() {
        return Err(failed(
            run,
            format!(
                "the control actor's log decided Founder {FOUNDER}'s give at {} as {:?}, writing {} rows, where its \
                 cause, a capped agent, may not change apps: it should be refused PolicyRefused and write nothing",
                decided.position,
                decided.refused,
                decided.written.len()
            ),
        ));
    }
    Ok(())
}

/// This actor's log as the node its owner record names serves it, read again a step later while that node serves none
/// (a log a handler has open reads as none) or the read fails: why it never read, if it didn't.
fn holders_log(run: &mut Run, actor: &str) -> Result<Result<Vec<CommitRecord>, String>, Failure> {
    let mut why = String::from("it was never read");
    for _ in 0..READS {
        match run.sim.world().owner(actor).and_then(|(node, _)| node) {
            Some(node) => match run.observed(|seen| seen.served_log(node, actor)) {
                Ok(Some(log)) => return Ok(Ok(log.into_iter().map(|(_, commit)| commit).collect())),
                Ok(None) => why = format!("node {node}, whose owner record holds it, served none"),
                Err(error) => why = format!("node {node}'s read of it failed: {error}"),
            },
            None => why = "no owner record names a node holding it".to_owned(),
        }
        run.steps(1)?;
    }
    Ok(Err(why))
}

/// That an answer came that is no 503.
fn answered(answer: &ApiAnswer) -> bool {
    !front::unavailable(answer)
}

/// Who signs a request: the platform, or the agents' issuer for an agent of its subject claiming only `nominator`.
#[derive(Clone)]
enum By {
    Platform,
    Agent(AgentsIssuer),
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
            By::Agent(agents) => agents.signed(now_ms),
        };
        if body.is_empty() {
            front::get(&path, Some(&credential))
        } else {
            front::post(&path, &key, Some(&credential), &body)
        }
    });
    run.at_a_front(To::Any, None, request)
}

/// The window a node's authorizer may decide under the grants and binding it last heard: `GRANTS_ASK_AGAIN` and twice the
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

/// The issuer: a program outside v2 with a key of its own, whose credentials are for its one subject.
#[derive(Clone)]
struct AgentsIssuer {
    signing: SigningKey,
}

impl AgentsIssuer {
    /// Its key, drawn from the seed.
    fn drawn(seed: u64) -> Self {
        let mut draws = Schedule::stream(seed, "hires issuer");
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

    /// What binds it to a tenant for its audience, listing the kind `fixer`, with these marks (each with the comma
    /// before it): no cap is required until the platform sets one.
    fn binding(&self, marks: &str) -> String {
        let point = self.signing.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        format!(
            r#"{{"issuer":"{AGENTS_ISSUER}","audience":"{AGENTS_AUDIENCE}","keys":[{{"kid":"k1","crv":"P-256","x":"{}","y":"{}"}}],"agent_kinds":["{FIXER}"]{marks}}}"#,
            hex(x),
            hex(y)
        )
    }

    /// A credential for its subject, given to a program, of the kind `fixer`, claiming only the role `nominator`.
    fn signed(&self, now_ms: u64) -> String {
        let expires = (now_ms / 1_000).saturating_add(CREDENTIAL_LIFE_S);
        let header = r#"{"alg":"ES256","kid":"k1"}"#;
        let payload = format!(
            r#"{{"iss":"{AGENTS_ISSUER}","aud":"{AGENTS_AUDIENCE}","sub":"{SUBJECT}","exp":{expires},"client_id":"{AGENTS_PROGRAM}","agent_kind":"{FIXER}","only_roles":["nominator"]}}"#
        );
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.signing.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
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
