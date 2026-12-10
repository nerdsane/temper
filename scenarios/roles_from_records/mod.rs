//! A role a record gives follows that record (S-POLICY-03's follow-on, S-WORK-09, S-POLICY-04). V1 gives some roles from
//! records: Automaton Concept's founder is held by whoever a Founder record names while it is active, and Australia's
//! family and friend the same way (Forum r_v2migr_roles_gap). On V2 such a record's moves give and take the role by the
//! library's follow-on (`GiveGrant`, `TakeGrant`), each going on by the path its outcome takes, so a role added, removed
//! or given back after the app moved over follows its record as it did on V1 (t-v2-b6-roles-from-records, focus-temper-v2,
//! a Forum post).
//!
//! The run installs the founders (`apps::founders`) with the seed's faults held, and the faults then begin. The platform
//! gives the tenant's person the role `owner`, which may write papers, make Founder records and give and take the app's
//! grants. The owner writes a paper, which only an owner or a founder reads. A second person of the tenant, who holds no
//! grant the client asked for, then:
//! - is refused the paper (no founder record names them);
//! - is named by a Founder record the owner adds, whose give of the role founder must end by its applied path, the
//!   record then holding (it must not stay giving, nor turn);
//! - then reads the paper;
//! - is taken the role by the owner's remove of that record, whose take must end by its applied path, the record gone;
//! - then is refused the paper again;
//! - is given the role back by the owner's restore, whose give must end applied, the record holding again;
//! - and reads the paper again: the grant the control actor's log holds at the end matches the record's last place.
//!
//! Each change's outcome is waited on by reading the record's place, never by a fixed wait. A node may decide a read under
//! the grants it last heard for 10 s since it asked (S-POLICY-04, decisions 178 and 200), so once the record says how its
//! change ended, the second person's read is asked again after each such window, under the faults while they are on, until
//! it says what the record says, and once the faults stop it must within `ATTEMPTS` windows. Each request is sent again
//! while it is told 503 or nothing, as app_scope's are.
//!
//! check = "a_role_follows_its_record"
//! covers = ["S-WORK-09", "S-POLICY-04"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_sim::{Failure, WIDEST_SKEW_MS};

use crate::client::To;
use crate::suite::apps::{self, Place, move_path};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_role_follows_its_record",
    run: a_role_follows_its_record,
}];

/// How many times a request is sent, or a place waited on, while it is not what it should come to: under the faults,
/// and again once they stop.
const ATTEMPTS: usize = 8;
/// What the owner's paper says, which a read that lets its reader see the paper holds.
const WORDS: &str = "only founders read this";
/// The paper's id and the Founder record's, in the founders the run installs.
const PAPER: &str = "plan";
const FOUNDER: &str = "second-person";

pub fn a_role_follows_its_record(seed: u64) -> Ending {
    let mut run = match apps::founders()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|founders| Run::start_set_up_before_the_faults(seed, vec![("founders", founders)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = followed(&mut run);
    run.ended(judged.err())
}

fn followed(run: &mut Run) -> Result<(), Failure> {
    let Some((app, made)) = run.more.first().copied().flatten().and_then(|place| app_at(run, place)) else {
        return Err(failed(
            run,
            "nothing tested: the first tenant does not have the founders installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let mut asking = Asking { quiet: false };
    let owner = By::Person(Box::new(made.issuer.clone()), person_of(0, &made.tenant));
    let second = person_of(1, &made.tenant);
    let holder = By::Person(Box::new(made.issuer.clone()), second.clone());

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

    let paper = format!("/apps/{app}/tdata/Paper('{PAPER}')");
    reads(
        run,
        &mut asking,
        (&holder, &paper),
        false,
        "before any Founder record names them",
    )?;

    let add = move_path(&app, "Founder", FOUNDER, "add");
    let named = format!(r#"{{"holder":{{"subject":"{second}"}}}}"#);
    let answer = until(
        run,
        &mut asking,
        (&owner, &add, &format!("add-{seed}")),
        &named,
        answered,
    )?;
    expect_done(
        run,
        answer.as_ref(),
        "the owner adding a Founder record naming the second person",
    )?;
    stands(
        run,
        &mut asking,
        (&owner, &app),
        "Holding",
        "the give of the role founder its add asked",
    )?;
    reads(
        run,
        &mut asking,
        (&holder, &paper),
        true,
        "once their Founder record holds",
    )?;

    let remove = move_path(&app, "Founder", FOUNDER, "remove");
    let answer = until(
        run,
        &mut asking,
        (&owner, &remove, &format!("remove-{seed}")),
        "{}",
        answered,
    )?;
    expect_done(run, answer.as_ref(), "the owner removing the Founder record")?;
    stands(
        run,
        &mut asking,
        (&owner, &app),
        "Gone",
        "the take of the role founder its remove asked",
    )?;
    reads(
        run,
        &mut asking,
        (&holder, &paper),
        false,
        "once their Founder record is gone",
    )?;

    let restore = move_path(&app, "Founder", FOUNDER, "restore");
    let answer = until(
        run,
        &mut asking,
        (&owner, &restore, &format!("restore-{seed}")),
        "{}",
        answered,
    )?;
    expect_done(run, answer.as_ref(), "the owner restoring the Founder record")?;
    stands(
        run,
        &mut asking,
        (&owner, &app),
        "Holding",
        "the give of the role founder its restore asked",
    )?;
    reads(
        run,
        &mut asking,
        (&holder, &paper),
        true,
        "once their Founder record holds again",
    )
}

/// That the Founder record comes to stand in this place, read by the owner after each window: how the grant's change it
/// asked ended, by the path that end takes. It must never turn, and it must get there.
fn stands(
    run: &mut Run,
    asking: &mut Asking,
    (owner, app): (&By, &str),
    place: &str,
    what: &str,
) -> Result<(), Failure> {
    let founder = format!("/apps/{app}/tdata/Founder('{FOUNDER}')");
    let there = format!(r#""phase":"{place}""#);
    let came = |answer: &ApiAnswer| {
        front::done(answer)
            && (String::from_utf8_lossy(&answer.body).contains(&there)
                || String::from_utf8_lossy(&answer.body).contains(r#""phase":"Turned""#))
    };
    let answer = until(run, asking, (owner, &founder, ""), "", came)?;
    if answer
        .as_ref()
        .is_some_and(|answer| front::done(answer) && String::from_utf8_lossy(&answer.body).contains(&there))
    {
        return Ok(());
    }
    Err(failed(
        run,
        format!(
            "{what} never ended applied: the Founder record was read as {} after the faults stopped and {ATTEMPTS} \
             windows, where it should stand {place}",
            said(answer.as_ref())
        ),
    ))
}

/// That the second person's read of the paper comes to show its words, or comes to be refused them, asked again after
/// each window a node may decide under the grants it last heard.
fn reads(
    run: &mut Run,
    asking: &mut Asking,
    (holder, paper): (&By, &str),
    shown: bool,
    when: &str,
) -> Result<(), Failure> {
    let came = |answer: &ApiAnswer| !front::unavailable(answer) && shows(answer) == shown;
    let answer = until(run, asking, (holder, paper, ""), "", came)?;
    if answer.as_ref().is_some_and(came) {
        return Ok(());
    }
    let should = if shown { "show its words" } else { "be refused" };
    Err(failed(
        run,
        format!(
            "the second person's read of the owner's paper, {when}, was told {} after the faults stopped and \
             {ATTEMPTS} windows, where it should {should}",
            said(answer.as_ref())
        ),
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

/// The window a node's door may decide under the grants it last heard: `GRANTS_ASK_AGAIN` and twice the widest skew, let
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
