//! A grant a record's move asks is decided where it lands, under the app's policy, as the principal of the move that
//! asked it (S-POLICY-09, S-AUTH-07): one who may move the record but may not change the app's grants gets the record's
//! refused path, a refusal journaled under the follow-on's key in the control actor's log and no grant (S-WORK-05,
//! S-WORK-09). The B6 review's finding 2 (t-v2-b6-roles-from-records): every Founder move roles_from_records and
//! roles_crash make is an owner's, whom the policy lets give grants, so neither reaches a refused grant.
//!
//! The run installs the founders (`apps::founders`) with the seed's faults held, and the faults then begin. The platform
//! gives the tenant's person the role `owner`. The owner writes a paper, which only an owner, a founder or a nominator
//! reads, and gives a second person, A, the role `nominator` directly: a nominator may add a Founder record (and take
//! the paths its give's end takes) and holds no change of the app's grants. A then adds a Founder record naming a third
//! person, X. It holds the run to:
//! - the record comes to stand `Turned`, the path founders.qnt declares for a refused give, never `Holding`;
//! - the control actor's log, as the node that holds it serves it, holds one commit under the key the add's commit stored
//!   for its grant's follow-on, refused `PolicyRefused` and writing nothing, and no grant to X is in force there;
//! - X is still refused the owner's paper, a window after the record turned.
//!
//! Each line says what it saw, so a plant that breaks the delivery's check fails on its own line. It should catch:
//! - `Control::receive_grant` skipping `refuses_change` (or its policy half, `may_change`): the give applies, and the
//!   record stands `Holding` ("ended with the Founder record read as ... where it should be refused");
//! - the give judged as another principal than the move's, one the policy lets give grants, such as the app's maker
//!   (here the owner): the same. A swap to the control actor's own principal, the platform, refuses every give, A's as
//!   this run wants it, so this run passes it; roles_from_records' first give, an owner's, catches that one.
//! - a refusal journaled under another key, or not at all: "holds 0 commits under the key".
//!
//! Each request is sent again while it is told 503 or nothing, and each place waited on is read again a window apart,
//! under the faults and then once they stop, as roles_from_records' are.
//!
//! check = "a_grant_its_cause_may_not_give_is_refused"
//! covers = ["S-POLICY-09", "S-WORK-09"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_ir::kinds::policy::{Grantable, RoleRef};
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_ir::values::Value;
use temper_kernel::commit::{CommitKey, CommitRecord, RefusedFor};
use temper_kernel::control::grants_in;
use temper_sim::{Failure, WIDEST_SKEW_MS};
use temper_step::Planned;

use crate::client::To;
use crate::suite::apps::{self, Place, move_path};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_grant_its_cause_may_not_give_is_refused",
    run: a_grant_its_cause_may_not_give_is_refused,
}];

/// How many times a request is sent, or a place waited on, while it is not what it should come to: under the faults,
/// and again once they stop.
const ATTEMPTS: usize = 8;
/// How many single steps a log is read again over while the node that holds it serves none (a handler has it open).
const READS: usize = 400;
/// What the owner's paper says, which a read that lets its reader see the paper holds.
const WORDS: &str = "only founders read this";
/// The paper's id and the Founder record's, in the founders the run installs.
const PAPER: &str = "plan";
const FOUNDER: &str = "nominated";

pub fn a_grant_its_cause_may_not_give_is_refused(seed: u64) -> Ending {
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
    let mut asking = Asking { quiet: false };
    let owner = By::Person(Box::new(made.issuer.clone()), person_of(0, &made.tenant));
    let nominator = By::Person(Box::new(made.issuer.clone()), person_of(1, &made.tenant));
    let named = person_of(2, &made.tenant);
    let person_x = By::Person(Box::new(made.issuer.clone()), named.clone());

    let grants = format!("/tenants/{}/apps/{app}/grants", made.tenant);
    let body = format!(
        r#"{{"issuer":"{}","subject":"{}","role":"owner"}}"#,
        made.issuer.name,
        person_of(0, &made.tenant)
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

    // The owner's own give, at the app's grants (`POST /apps/<app>/grants`, its subject read under the owner's issuer),
    // which the app's policy decides for them, as app_scope's person gives one.
    let in_the_app = format!("/apps/{app}/grants");
    let body = format!(r#"{{"subject":"{}","role":"nominator"}}"#, person_of(1, &made.tenant));
    let answer = until(
        run,
        &mut asking,
        (&owner, &in_the_app, &format!("nominator-{seed}")),
        &body,
        answered,
    )?;
    expect_done(
        run,
        answer.as_ref(),
        "the owner giving person A the role nominator directly",
    )?;
    wait_out_the_window(run)?;

    // Who X is, as the front tells them when they sign in: the id a grant to them names.
    let ask = format!(r#"{{"app":"{app}","moves":[]}}"#);
    let told = until(
        run,
        &mut asking,
        (&person_x, "/api/authorize", &format!("who-{seed}")),
        &ask,
        answered,
    )?;
    let Some(x_id) = told
        .as_ref()
        .filter(|told| front::done(told))
        .and_then(|told| front::said(told, "caller"))
    else {
        return Err(failed(
            run,
            format!(
                "nothing tested: person X asking who they are was told {}",
                said(told.as_ref())
            ),
        ));
    };

    let add = move_path(&app, "Founder", FOUNDER, "add");
    let naming = format!(r#"{{"holder":{{"subject":"{named}"}}}}"#);
    let answer = until(
        run,
        &mut asking,
        (&nominator, &add, &format!("add-{seed}")),
        &naming,
        answered,
    )?;
    expect_done(
        run,
        answer.as_ref(),
        "person A, a nominator, adding a Founder record naming person X",
    )?;

    turned(run, &mut asking, (&owner, &app))?;

    let record = place.record("Founder", FOUNDER);
    let key = match holders_log(run, &record)? {
        Ok(log) => grant_key(&log).ok_or_else(|| {
            failed(
                run,
                format!(
                    "Founder {FOUNDER}'s log, as its holder serves it, holds no add whose commit asks a grant: {:?}",
                    log.iter().map(|commit| commit.action.as_str()).collect::<Vec<_>>()
                ),
            )
        })?,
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
    if let Some(grant) = grants_in(&log).into_iter().find(|grant| grant.holder.as_str() == x_id) {
        return Err(failed(
            run,
            format!(
                "the control actor's log holds a grant to person X ({x_id}) of {:?}, given by {:?} at {}, where A's \
                 add, whose give its policy refuses A, should leave X none",
                grant.gives, grant.given_by, grant.given_at
            ),
        ));
    }

    wait_out_the_window(run)?;
    let paper = format!("/apps/{app}/tdata/Paper('{PAPER}')");
    let read = until(run, &mut asking, (&person_x, &paper, ""), "", answered)?;
    if read.as_ref().is_none_or(|read| front::unavailable(read) || shows(read)) {
        return Err(failed(
            run,
            format!(
                "person X's read of the owner's paper, a window after the Founder record A's add made turned, was \
                 told {}, where X holds no founder role and it should be refused",
                said(read.as_ref())
            ),
        ));
    }
    Ok(())
}

/// That the Founder record comes to stand `Turned`, read by the owner after each window: its give was refused, and the
/// record took the path founders.qnt declares for that. It must never hold, and it must get there.
fn turned(run: &mut Run, asking: &mut Asking, (owner, app): (&By, &str)) -> Result<(), Failure> {
    let founder = format!("/apps/{app}/tdata/Founder('{FOUNDER}')");
    let in_place = |answer: &ApiAnswer, place: &str| {
        front::done(answer) && String::from_utf8_lossy(&answer.body).contains(&format!(r#""phase":"{place}""#))
    };
    let ended = |answer: &ApiAnswer| in_place(answer, "Turned") || in_place(answer, "Holding");
    let answer = until(run, asking, (owner, &founder, ""), "", ended)?;
    if answer.as_ref().is_some_and(|answer| in_place(answer, "Turned")) {
        return Ok(());
    }
    Err(failed(
        run,
        format!(
            "the give of the role founder that person A's add asked, A holding the role nominator and no change of the \
             app's grants, ended with the Founder record read as {}, where it should be refused and the record \
             stand Turned",
            said(answer.as_ref())
        ),
    ))
}

/// The key the add's commit stored for its grant's follow-on, at its step (S-COMMIT-03).
fn grant_key(log: &[CommitRecord]) -> Option<CommitKey> {
    let add = log.iter().find(|commit| commit.action.as_str() == "add")?;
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
                 policy refuses A that give: it should be refused PolicyRefused and write nothing",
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

/// That a read shows the paper's words.
fn shows(answer: &ApiAnswer) -> bool {
    front::done(answer) && String::from_utf8_lossy(&answer.body).contains(WORDS)
}

/// That an answer came that is no 503.
fn answered(answer: &ApiAnswer) -> bool {
    !front::unavailable(answer)
}

/// Who signs a request: the platform, or the tenant's issuer for this subject signed in at the site.
#[derive(Clone)]
enum By {
    Platform,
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

/// The window a node's authorizer may decide under the grants it last heard: `GRANTS_ASK_AGAIN` and twice the widest skew, let
/// pass on the run's clock with every node taking steps.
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
