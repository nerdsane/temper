//! A record's grants end in the order its moves asked them, though it asks each before the one before has ended
//! (S-WORK-05's lane, S-WORK-09): every grant one actor asks goes to its app's control actor in one lane, the next only
//! once the earlier one's outcome is in the sender's log, so a give, a take and a give again are decided there in that
//! order and leave the role given. The B6 review's finding 3 (t-v2-b6-roles-from-records): a Founder record can't ask a
//! grant before its last has ended (remove needs Holding, restore needs Gone), and roles_from_records waits for each
//! outcome, so the kernel's queue was never tested; and the suite's order judges skipped grants, which they now hold
//! too (scenarios/suite/inv_timers_messages.rs).
//!
//! The run installs the founders (`apps::founders`) with the seed's faults held, and the faults then begin; the platform
//! gives the tenant's person the role `owner`, who writes a paper only an owner or a founder reads. Then, on a Seat record
//! of its own naming a person of its own, each try begins the owner's seat (a give of the role founder), and, as soon as
//! the shell hears it committed, the owner's unseat (a take), and then the owner's reseat (a give again), driving the run
//! a turn of the fronts at a time and never waiting for a grant's end; a move whose request ends with no commit heard
//! (told nothing, 503 or unknown under the faults) is begun again under its key, up to `BEGINS` times. A try whose take
//! was asked before its first give's outcome came back, as the Seat's log shows it, is the one this run is for; up to
//! `TRIES` fresh Seats are tried for one. It holds every try whose three moves committed to:
//! - the Seat comes to stand `Seated` with `settled` 3 and `missed` 0: each change ended applied;
//! - the Seat's log, as the node that holds it serves it, journals the three outcomes in the order its moves asked them,
//!   each applied.
//!
//! And it holds the try this run is for also to:
//! - the control actor's log, as the node that holds it serves it, decides the three under the keys the Seat's commits
//!   stored for them, once each, applied, in the order asked;
//! - a founder grant to the Seat's person is in force there at its end, and that person reads the owner's paper.
//!
//! Each line says what it saw, so a plant that sends a record's grants out of their order (a lane of their own per
//! grant, or `may_go_next` letting one past the one before it) fails on its own line: the control actor's log decides
//! the take before the give, refused `NoSuchGrant`, and the Seat counts a miss ("ended with it read as ...", "journaled
//! its grants' outcomes as ...", "decided ... at"). Each read is sent again while it is told 503 or nothing, under the
//! faults while they are on, and after them if nothing came, as roles_crash's are.
//!
//! check = "a_records_grants_end_in_their_order"
//! covers = ["S-WORK-09"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_ir::kinds::policy::{Grantable, RoleRef};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_kernel::commit::{CommitKey, CommitRecord, MessageEnded};
use temper_kernel::control::{Grant, grants_in};
use temper_kernel::outcome::WriteOutcome;
use temper_sim::{Failure, WIDEST_SKEW_MS};
use temper_step::Planned;

use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::invariant::plain_move;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_records_grants_end_in_their_order",
    run: a_records_grants_end_in_their_order,
}];

/// How many fresh Seats are tried for one whose take is asked before its first give has ended.
const TRIES: usize = 12;
/// How many times one move of a try is begun, under its one key, while its request ends with no commit heard.
const BEGINS: usize = 8;
/// How many turns of the fronts one move is driven, at most, waiting for the shell to hear it committed.
const STEPS: usize = 20_000;
/// How many times a request is sent, or a place waited on, while it is not what it should come to: under the faults,
/// and again once they stop.
const ATTEMPTS: usize = 8;
/// How many single steps a log is read again over while the node that holds it serves none (a handler has it open).
const READS: usize = 400;
/// The Seat's three moves, in the order a try asks them, each asking one grant of the role founder.
const MOVES: [&str; 3] = ["seat", "unseat", "reseat"];
const PAPER: &str = "plan";
const WORDS: &str = "only founders read this";

pub fn a_records_grants_end_in_their_order(seed: u64) -> Ending {
    let mut run = match apps::founders()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|founders| Run::start_set_up_before_the_faults(seed, vec![("founders", founders)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = in_their_order(&mut run);
    run.ended(judged.err())
}

fn in_their_order(run: &mut Run) -> Result<(), Failure> {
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
    let write = apps::move_path(&app, "Paper", PAPER, "write");
    let words = format!(r#"{{"words":"{WORDS}"}}"#);
    let answer = until(
        run,
        &mut asking,
        (&owner, &write, &format!("paper-{seed}")),
        &words,
        answered,
    )?;
    expect_done(run, answer.as_ref(), "the owner writing a paper")?;

    let mut missed = vec![];
    for at in 0..TRIES {
        let id = format!("seat-{at}");
        let actor = place.record("Seat", &id);
        let holder = By::Person(
            Box::new(made.issuer.clone()),
            person_of(at.saturating_add(1), &made.tenant),
        );
        // The id the Seat's person goes by, as the front tells a person signing in: a move begun at the front carries
        // the holder by id, as the record keeps it.
        let ask = format!(r#"{{"app":"{app}","moves":[]}}"#);
        let told = until(
            run,
            &mut asking,
            (&holder, "/api/authorize", &format!("who-{seed}-{at}")),
            &ask,
            answered,
        )?;
        let Some(holder_id) = told
            .as_ref()
            .filter(|told| front::done(told))
            .and_then(|told| front::said(told, "caller"))
        else {
            missed.push(format!(
                "try {at}: its person asking who they are was told {}",
                said(told.as_ref())
            ));
            continue;
        };
        if let Err(why) = asked_one_after_another(run, (place, &id, &actor), &holder_id)? {
            missed.push(format!("try {at}: {why}"));
            continue;
        }
        all_ended(run, &mut asking, (&owner, &app, &id))?;
        let log = holders_log(run, &actor)?.map_err(|why| {
            failed(
                run,
                format!("Seat {id}'s log never read from the node that holds it: {why}"),
            )
        })?;
        let asked = asked_in(run, &id, &log)?;
        outcomes_in_order(run, &id, &log, &asked)?;
        // The give's outcome, which `outcomes_in_order` found at its log's first outcome, and where the take was asked.
        let first_ended = log
            .iter()
            .find(|commit| commit.message_outcome.is_some())
            .map_or(0, |commit| commit.position);
        let take_asked = asked.get(1).map_or(u64::MAX, |take| take.0);
        if first_ended < take_asked {
            missed.push(format!(
                "try {at}: its give's outcome came back at {first_ended}, before its take was asked at {take_asked}"
            ));
            continue;
        }
        return held_in_order(run, &mut asking, (place, &app, &id), (&holder, &holder_id), &asked);
    }
    Err(failed(
        run,
        format!(
            "nothing tested: no try asked its take before its give had ended ({})",
            missed.join("; ")
        ),
    ))
}

/// The try this run is for, held to the control actor's decisions of its three grants, to the grant in force there at
/// the end, and to its person's read of the paper.
fn held_in_order(
    run: &mut Run,
    asking: &mut Asking,
    (place, app, id): (Place, &str, &str),
    (holder, holder_id): (&By, &str),
    asked: &[(u64, CommitKey)],
) -> Result<(), Failure> {
    let control = place.control();
    let log = holders_log(run, &control)?.map_err(|why| {
        failed(
            run,
            format!("the control actor's log never read from the node that holds it: {why}"),
        )
    })?;
    let mut decided = vec![];
    for (_, key) in asked {
        let under: Vec<&CommitRecord> = log.iter().filter(|commit| commit.key == *key).collect();
        decided.push(
            under
                .iter()
                .map(|commit| (commit.position, commit.refused.clone()))
                .collect::<Vec<_>>(),
        );
    }
    let once_applied = decided.iter().all(|one| matches!(one.as_slice(), [(_, None)]));
    let positions: Vec<u64> = decided
        .iter()
        .filter_map(|one| one.first().map(|(at, _)| *at))
        .collect();
    if !once_applied || !positions.is_sorted() {
        return Err(failed(
            run,
            format!(
                "the control actor's log decided Seat {id}'s give, take and give at {decided:?} (position, refusal), \
                 where it should decide each once, applied, in the order the Seat asked them"
            ),
        ));
    }
    let founder = |grant: &Grant| {
        grant.holder.as_str() == holder_id
            && matches!(&grant.gives, Grantable::Role(RoleRef(role)) if role.as_str() == "founder")
    };
    if !grants_in(&log).iter().any(founder) {
        return Err(failed(
            run,
            format!(
                "the control actor's log holds no founder grant to Seat {id}'s person ({holder_id}) at its end, where \
                 the give the Seat asked last should leave them one"
            ),
        ));
    }
    wait_out_the_window(run)?;
    let paper = format!("/apps/{app}/tdata/Paper('{PAPER}')");
    let shows = |answer: &ApiAnswer| front::done(answer) && String::from_utf8_lossy(&answer.body).contains(WORDS);
    let read = until(run, asking, (holder, &paper, ""), "", shows)?;
    if !read.as_ref().is_some_and(shows) {
        return Err(failed(
            run,
            format!(
                "Seat {id}'s person's read of the owner's paper was told {}, where the Seat's last give should let them \
                 read it",
                said(read.as_ref())
            ),
        ));
    }
    Ok(())
}

/// Begin the Seat's three moves, each as soon as the shell hears the one before committed, driving the run a turn of
/// the fronts at a time: why not, if one never committed.
fn asked_one_after_another(
    run: &mut Run,
    (place, id, actor): (Place, &str, &str),
    holder_id: &str,
) -> Result<Result<(), String>, Failure> {
    let seed = run.swarm.seed;
    for action in MOVES {
        let input = if action == "seat" {
            vec![("holder".to_owned(), apps::text(holder_id))]
        } else {
            vec![]
        };
        let request = apps::a_move(
            place,
            ("Seat", id),
            (action, input),
            apps::caller(place.tenant, CallerKind::Person),
            &format!("{action}-{seed}-{id}"),
        )
        .map_err(|why| failed(run, why))?;
        let mut why = String::new();
        for _ in 0..BEGINS {
            run.begin(To::Any, &request)?;
            match committed(run, actor, action)? {
                Ok(()) => {
                    why.clear();
                    break;
                }
                Err(not) => why = not,
            }
        }
        if !why.is_empty() {
            return Ok(Err(format!("begun {BEGINS} times, {why}")));
        }
    }
    Ok(Ok(()))
}

/// Drive the run a turn of the fronts at a time until the shell hears this move of this actor committed: why not, if
/// it ended otherwise or took too long.
fn committed(run: &mut Run, actor: &str, action: &str) -> Result<Result<(), String>, Failure> {
    for _ in 0..STEPS {
        let in_flight = run.a_turn()?;
        if heard_committed(run, actor, action) {
            return Ok(Ok(()));
        }
        if in_flight == 0 {
            return Ok(Err(format!(
                "its {action} ended with no commit heard ({})",
                heard_of(run, actor)
            )));
        }
    }
    Ok(Err(format!("its {action} had not committed after {STEPS} turns")))
}

/// Whether the shell heard this move of this actor end committed (S-COMMIT-02): its caller was told so.
fn heard_committed(run: &Run, actor: &str, action: &str) -> bool {
    run.judge.heard.iter().any(|heard| {
        heard.actor == actor
            && plain_move(&heard.body).is_some_and(|asked| asked.action.as_str() == action)
            && heard
                .ended
                .as_ref()
                .and_then(|ended| ended.write_outcome())
                .is_some_and(|outcome| matches!(outcome, WriteOutcome::Committed { .. }))
    })
}

/// What the shell heard of asks to this actor, for a try that placed nothing.
fn heard_of(run: &Run, actor: &str) -> String {
    let own: Vec<String> = run
        .judge
        .heard
        .iter()
        .filter(|heard| heard.actor == actor)
        .map(|heard| {
            let action = plain_move(&heard.body).map(|asked| asked.action.as_str().to_owned());
            let outcome = heard.ended.as_ref().and_then(|ended| ended.write_outcome());
            format!("{action:?} {outcome:?}")
        })
        .collect();
    format!("asked {actor}: {own:?}")
}

/// That the Seat comes to have every change it asked ended, read by the owner after each window, and then stands
/// `Seated` with `settled` 3 and `missed` 0, each ended applied. It must get there.
fn all_ended(run: &mut Run, asking: &mut Asking, (owner, app, id): (&By, &str, &str)) -> Result<(), Failure> {
    let seat = format!("/apps/{app}/tdata/Seat('{id}')");
    let counts = |answer: &ApiAnswer| {
        let body = String::from_utf8_lossy(&answer.body).into_owned();
        (count_of(&body, "settled"), count_of(&body, "missed"))
    };
    let ended = |answer: &ApiAnswer| {
        front::done(answer)
            && matches!(counts(answer), (Some(settled), Some(missed)) if settled.saturating_add(missed) >= 3)
    };
    let answer = until(run, asking, (owner, &seat, ""), "", ended)?;
    let Some(answer) = answer.as_ref().filter(|answer| ended(answer)) else {
        return Err(failed(
            run,
            format!(
                "Seat {id}'s give, take and give did not all end: it was read as {} after the faults stopped and \
                 {ATTEMPTS} windows",
                said(answer.as_ref())
            ),
        ));
    };
    let applied =
        counts(answer) == (Some(3), Some(0)) && String::from_utf8_lossy(&answer.body).contains(r#""phase":"Seated""#);
    if !applied {
        return Err(failed(
            run,
            format!(
                "Seat {id}'s give, take and give, asked without waiting, ended with it read as {}, where each should \
                 settle in its order and leave it Seated with settled 3 and missed 0",
                said(Some(answer))
            ),
        ));
    }
    Ok(())
}

/// The number a JSON body gives this field, written as `"field":<digits>`.
fn count_of(body: &str, field: &str) -> Option<u64> {
    let (_, rest) = body.split_once(&format!(r#""{field}":"#))?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Where the Seat's log committed each of its three moves, in the order a try asks them, with the key each commit
/// stored for its grant's follow-on (S-COMMIT-03).
fn asked_in(run: &Run, id: &str, log: &[CommitRecord]) -> Result<Vec<(u64, CommitKey)>, Failure> {
    let mut asked = vec![];
    for action in MOVES {
        let found = log
            .iter()
            .find(|commit| commit.action.as_str() == action)
            .and_then(|commit| {
                let step = commit
                    .follow_ons
                    .iter()
                    .position(|one| matches!(one, Planned::Grant { .. }))?;
                Some((commit.position, commit.follow_on_keys.get(step)?.clone()))
            });
        let Some(found) = found else {
            return Err(failed(
                run,
                format!(
                    "Seat {id}'s log, as its holder serves it, holds no {action} that asks a grant: {:?}",
                    log.iter()
                        .map(|commit| (commit.position, commit.action.as_str()))
                        .collect::<Vec<_>>()
                ),
            ));
        };
        asked.push(found);
    }
    Ok(asked)
}

/// That the Seat's log journals its three grants' outcomes in the order its moves asked them, each applied.
fn outcomes_in_order(run: &Run, id: &str, log: &[CommitRecord], asked: &[(u64, CommitKey)]) -> Result<(), Failure> {
    let ended: Vec<(u64, u64, u64, MessageEnded)> = log
        .iter()
        .filter_map(|commit| {
            let outcome = commit.message_outcome.as_ref()?;
            Some((commit.position, outcome.sent_at, outcome.step, outcome.ended.clone()))
        })
        .collect();
    let in_order = ended.len() == asked.len()
        && ended
            .iter()
            .zip(asked)
            .all(|((_, sent_at, _, end), (at, _))| sent_at == at && *end == MessageEnded::Applied);
    if !in_order {
        return Err(failed(
            run,
            format!(
                "Seat {id}'s log journaled its grants' outcomes as {ended:?} (position, sent at, step, end), where the \
                 give at {}, the take at {} and the give at {} should each end applied, in that order",
                asked.first().map_or(0, |one| one.0),
                asked.get(1).map_or(0, |one| one.0),
                asked.get(2).map_or(0, |one| one.0),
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
