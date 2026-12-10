//! What an older life's late write can do once a deploy is answered, with and without the settling of the older life
//! (`temper_host::pointers`, its header's "The older life"): the premise test of task t-v2-evolve-never-scans-actors
//! (Rita's cue a Forum post, a Forum post), which decides between deleting the settling (Option A)
//! and a fence bounded by the provider (Option B).
//!
//! The settling claims to keep this: "A process that died may have left a write on its way to the bucket. So before
//! this life gives its first answer for an app, each actor an older life still names has been claimed and its first
//! snapshot stored, which puts that write where no restore reads it." So what an older life could do wrong without it
//! is land a write, decided under the rules before the deploy, where a restore after the deploy's answer reads it.
//!
//! The run's first tenant installs the suite's apps through the front with the seed's faults held, and the faults then
//! stop (`Sim::quiet`): the one fault is the scenario's own crash. The tenant's person makes an app, deploys its first
//! version (held-first.qnt's counter, with a statement that lets its person read it), and starts one counter at the
//! front of the node holding the app's control actor.
//! That node's uploads of the counter are then held on their way (`Sim::hold_uploads`), and a bump of it is sent there:
//! the node decides it onto its own disk under the first deploy, its upload stays on the wire, and its caller hears no
//! answer. Every other node goes down and stays down, as on a production node the app is one node's, and that node dies and boots,
//! its older life's upload of the bump still on the wire. Two leases later the person deploys a second version, and
//! asks it again under its key until it says `nodes_confirmed: true`, the older life's upload held all the while. Then,
//! after the answer:
//!
//! - `an_older_lifes_late_write_lands_in_no_restore_after_the_answer`, the header's own claim. The older life's upload
//!   lands, and the counter is read at the front, which loads it. No log of the counter a node serves then holds the
//!   bump. Without the settling this is red by construction: nothing loaded the counter before the answer, so the
//!   load after it restores the late bump (the board model's `no_move_lands_under_old_rules_after_the_answer`).
//! - `no_read_after_the_answer_misses_an_older_lifes_write_a_later_one_shows`, what a client of the app can see. The
//!   counter is read at the front first, with this life's snapshot uploads of it held for one ask, so a read served before
//!   this life's first snapshot of it is stored is served so; then the older life's upload lands, the node dies and
//!   boots again, and the counter is read once more. The second read says the count the first said: no client reads
//!   the counter under the answered deploy without the older life's bump and later reads it with it. That is what the
//!   first-snapshot fence keeps (SPEC section 0: no restore after a later holder's first snapshot holds what a replaced
//!   holder wrote after it, and no handler runs before that snapshot), whether or not anything settled the older life.
//!
//! Option B's bound, with no deploy: once the node has booted again, the older life's uploads land
//!
//! - `an_older_lifes_upload_past_its_signing_is_refused`: a second past `UPLOAD_VALID` after the latest stamp they
//!   were signed with (their X-Amz-Date, the sending node's clock), which is when the store refuses an upload signed
//!   to expire `UPLOAD_VALID` after it. None of them lands. So a node that signs its writes to expire later than the
//!   number its fence waits out fails here.
//! - `an_older_lifes_upload_inside_its_signing_lands`, the control: a second short of `UPLOAD_VALID` after the
//!   earliest stamp. The store takes them, so the store's refusal above is the signature's and not every late
//!   upload's, and a node that signs its writes to expire sooner than `UPLOAD_VALID` fails here.
//!
//! What each said is on stderr (`note:`), and a race not placed says "nothing tested" and fails.
//!
//! check = "an_older_lifes_upload_past_its_signing_is_refused"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! check = "an_older_lifes_upload_inside_its_signing_lands"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! check = "an_older_lifes_late_write_lands_in_no_restore_after_the_answer"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! check = "no_read_after_the_answer_misses_an_older_lifes_write_a_later_one_shows"
//! covers = ["S-CLUSTER-01"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_ir::limits::{UPLOAD_VALID, older_life_uploads_land_within_ms};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::platform::PlatformMachine;
use temper_sim::{Failure, IoId, NodeView, Sim, Step, StoreKind};

use crate::Ending;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// The first version's text, which the second edits by a comment alone, so it serves the same IR under a new bundle.
const HELD_FIRST: &str = include_str!("../suite/apps/held-first.qnt");
const FIRST_LINE: &str = "// The first version of a person's own app";
const SECOND_LINE: &str = "// The second version of a person's own app, over the first";
/// The counter the race is placed on.
const COUNTER: &str = "late";
/// How long the deploy has to be confirmed once it is answered, on the run's clock, asked again every `ASK_EVERY_MS`:
/// the bound the older-life barrier holds `nodes_confirmed` back for (`older_life_uploads_land_within_ms`, the same
/// function, so the two can't drift apart) and one ask more (v2-kernel a Forum post).
const CONFIRM_WITHIN_MS: u64 = older_life_uploads_land_within_ms() + ASK_EVERY_MS;
const ASK_EVERY_MS: u64 = 2_000;
/// How a snapshot's key ends in the bucket: the read-first ending holds this life's snapshot uploads of the counter, and
/// only those, so its claim and restore go on.
const SNAPSHOT: &str = ".snapshot";
/// How many times a request is asked again a lease later while no try was told an end.
const ASKS: usize = 8;
/// How many turns of the fronts the bump has to be decided and its uploads sent in, and its caller to be over in.
const BUMP_TURNS: usize = 100_000;

/// Which ending a run takes once the deploy is answered.
#[derive(Clone, Copy, PartialEq, Eq)]
enum After {
    /// The older life's upload lands, then the counter is read.
    LateLandsFirst,
    /// The counter is read, the older life's upload lands, the node restarts, and it is read again.
    ReadFirst,
    /// With no deploy, the older life's upload lands a second short of its signing's validity.
    InsideItsSigning,
    /// With no deploy, the older life's upload lands a second past its signing's validity.
    PastItsSigning,
}

pub fn an_older_lifes_upload_past_its_signing_is_refused(seed: u64) -> Ending {
    ending(seed, After::PastItsSigning)
}

pub fn an_older_lifes_upload_inside_its_signing_lands(seed: u64) -> Ending {
    ending(seed, After::InsideItsSigning)
}

pub fn an_older_lifes_late_write_lands_in_no_restore_after_the_answer(seed: u64) -> Ending {
    ending(seed, After::LateLandsFirst)
}

pub fn no_read_after_the_answer_misses_an_older_lifes_write_a_later_one_shows(seed: u64) -> Ending {
    ending(seed, After::ReadFirst)
}

fn ending(seed: u64, after: After) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = placed(&mut run, after).err();
    run.ended(failure)
}

/// The race up to the node's restart: the older life's uploads of the bump held on their way.
struct Restarted {
    person: (Issuer, String),
    app_id: String,
    place: Place,
    second: Loaded,
    node: u64,
    record: String,
    /// The older life, by node and boot, whose uploads of the counter the run holds, and those uploads.
    older: (u64, u64),
    late: Vec<IoId>,
    /// The epoch the counter's owner record named once the bump was decided: the older life's.
    older_epoch: u64,
    /// The run's clock just before the bump was sent and just after its uploads were on their way.
    signed_ms: (u64, u64),
    /// The bump's caller at the front, still waiting.
    caller: u64,
}

/// Where the race is: the person, the app, its one node and the counter.
struct Race {
    person: (Issuer, String),
    app_id: String,
    node: u64,
    record: String,
    /// The older life, by node and boot, whose uploads of the counter the run holds, and those uploads.
    older: (u64, u64),
    late: Vec<IoId>,
    /// The second deploy's position.
    position: u64,
}

/// The race's verdict stands only if every node but its own stayed down to it (`super::others_up`).
fn stayed_down(run: &Run, node: u64) -> Result<(), Failure> {
    super::others_up(run, node).map_or(Ok(()), |said| Err(failed(run, said)))
}

fn placed(run: &mut Run, after: After) -> Result<(), Failure> {
    let restarted = restarted(run)?;
    match after {
        After::InsideItsSigning => lands_against_its_signing(run, &restarted, false),
        After::PastItsSigning => lands_against_its_signing(run, &restarted, true),
        After::LateLandsFirst => {
            let race = race(run, restarted)?;
            late_lands_first(run, &race)?;
            stayed_down(run, race.node)
        }
        After::ReadFirst => {
            let race = race(run, restarted)?;
            read_first(run, &race)?;
            stayed_down(run, race.node)
        }
    }
}

fn restarted(run: &mut Run) -> Result<Restarted, Failure> {
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let (first, second) = versions().map_err(|why| failed(run, why))?;
    for version in [&first, &second] {
        run.judge.apps.push((version.hash.clone(), version.app.clone()));
    }
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let app = to_an_end(
        run,
        None,
        &person,
        ("/apps", "late-write-app"),
        r#"{"readable_name":"late-write"}"#,
    )?;
    let Some(app_id) = app
        .as_ref()
        .filter(|app| front::done(app))
        .and_then(|app| front::said(app, "app"))
    else {
        return Err(failed(
            run,
            format!("nothing tested: its app was told {}", told(app.as_ref())),
        ));
    };
    let (Ok(tenant), Ok(app)) = (
        u128::from_str_radix(&made.tenant, 16),
        u128::from_str_radix(&app_id, 16),
    ) else {
        return Err(failed(
            run,
            format!("a made tenant's or app's id is no hex: {}, {app_id}", made.tenant),
        ));
    };
    let place = Place { tenant, app };
    let bundles = format!("/apps/{app_id}/bundles");
    apps::admit(&run.front.store, &place.actor(""), &first);
    let deployed = to_an_end(run, None, &person, (&bundles, "late-write-first"), &first.written)?;
    if !deployed.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!("nothing tested: its first deploy was told {}", told(deployed.as_ref())),
        ));
    }
    run.judge.served.push((place.control(), first.hash.clone()));
    let every = run.swarm.nodes.clone();
    let holder = run.sim.world().owner(&place.control()).and_then(|(node, _)| node);
    let Some(node) = holder.or_else(|| every.first().copied()) else {
        return Err(failed(run, "nothing tested: the run has no node".to_owned()));
    };
    let start = apps::move_path(&app_id, "Counter", COUNTER, "start");
    let started = to_an_end(run, Some(node), &person, (&start, "late-start"), r#"{"from_count":0}"#)?;
    if !started.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "nothing tested: the counter's start was told {}",
                told(started.as_ref())
            ),
        ));
    }
    let record = place.record("Counter", COUNTER);
    let prefix = Sim::<PlatformMachine>::bucket_prefix(&record);

    // The bump, decided onto the node's own disk under the first deploy, its upload held on the wire.
    let Some(older) = run.sim.hold_uploads(node, (&prefix, "")) else {
        return Err(failed(
            run,
            format!("nothing tested: node {node} is not up to hold its uploads"),
        ));
    };
    // Sent and left in flight at the node's front, and the run goes on only until the node has decided it and its
    // uploads are on their way, so the older life dies with its caller still waiting and its uploads just signed.
    let bump = apps::move_path(&app_id, "Counter", COUNTER, "bump");
    let sent_ms = run.sim.world().elapsed_ms();
    let credential = person
        .0
        .signed(&Claims::of(AUDIENCE, &person.1, run.sim.world().elapsed_ms()));
    let caller = run.front.once_at(
        node,
        None,
        front::post(&bump, "late-bump", Some(&credential), r#"{"amount":1}"#),
    );
    let (mut late, mut decided) = (vec![], vec![]);
    for _ in 0..BUMP_TURNS {
        let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
        if let Some(over) = driven.over.iter().find(|over| over.caller == caller) {
            let said = format!(
                "nothing tested: the bump was told {} before node {node} died",
                told(over.answer.as_ref())
            );
            return Err(failed(run, said));
        }
        (late, decided) = (uploads(run, node, &prefix), bumps_in(run, &record));
        if !late.is_empty() && !decided.is_empty() {
            break;
        }
    }
    let signed_ms = (sent_ms, run.sim.world().elapsed_ms());
    let older_epoch = run.sim.world().owner(&record).map_or(0, |(_, epoch)| epoch);
    if late.is_empty() || decided.is_empty() {
        let said = format!(
            "nothing tested: within {BUMP_TURNS} turns, node {node} has {} uploads of the counter on their way, and \
             the logs served hold bumps at {decided:?}",
            late.len()
        );
        return Err(failed(run, said));
    }
    eprintln!(
        "note: the bump decided under the first deploy at {decided:?}, {} uploads held",
        late.len()
    );

    // The older life dies with its upload on the wire; the node boots again, alone.
    for other in every.iter().copied().filter(|other| *other != node) {
        run.apply(Step::Crash(other))?;
    }
    run.apply(Step::Crash(node))?;
    run.apply(Step::Boot(node))?;
    Ok(Restarted {
        person,
        app_id,
        place,
        second,
        node,
        record,
        older,
        late,
        older_epoch,
        signed_ms,
        caller,
    })
}

/// The bump's caller, left in flight at the dead life's front, waited out to its end: what it was told, if anything.
fn bump_over(run: &mut Run, caller: u64) -> Result<Option<ApiAnswer>, Failure> {
    for _ in 0..BUMP_TURNS {
        let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
        if let Some(over) = driven.over.into_iter().find(|over| over.caller == caller) {
            return Ok(over.answer);
        }
    }
    Err(failed(
        run,
        format!("the bump's caller was not over within {BUMP_TURNS} turns"),
    ))
}

/// The deploy after the restart, answered and confirmed with the older life's uploads still held.
fn race(run: &mut Run, restarted: Restarted) -> Result<Race, Failure> {
    let Restarted {
        person,
        app_id,
        place,
        second,
        node,
        record,
        older,
        late,
        caller,
        ..
    } = restarted;
    let bumped = bump_over(run, caller)?;
    if bumped.as_ref().is_some_and(front::done) {
        let said = format!("nothing tested: the bump was told {}", told(bumped.as_ref()));
        return Err(failed(run, said));
    }
    let every = run.swarm.nodes.clone();
    let prefix = Sim::<PlatformMachine>::bucket_prefix(&record);
    let bundles = format!("/apps/{app_id}/bundles");
    let before = run.sim.world().owner(&record);
    run.sim
        .pass(run.sim.lease_ms().saturating_mul(2), &every, &mut run.judge)?;

    apps::admit(&run.front.store, &place.actor(""), &second);
    let key = "late-write-second";
    let answer = to_an_end(run, None, &person, (&bundles, key), &second.written)?;
    let Some(position) = answer
        .as_ref()
        .filter(|a| front::done(a))
        .and_then(|a| front::number(a, "position"))
    else {
        return Err(failed(
            run,
            format!("nothing tested: its second deploy was told {}", told(answer.as_ref())),
        ));
    };
    run.judge.served.push((place.control(), second.hash.clone()));
    let asked_ms = run.sim.world().elapsed_ms();
    let mut said = told(answer.as_ref());
    while !said.contains(r#""nodes_confirmed":true"#) {
        if run.sim.world().elapsed_ms().saturating_sub(asked_ms) >= CONFIRM_WITHIN_MS {
            let said = format!(
                "nothing tested: the second deploy at {position} was not confirmed within {CONFIRM_WITHIN_MS} ms: {said}"
            );
            return Err(failed(run, said));
        }
        run.sim.pass(ASK_EVERY_MS, &every, &mut run.judge)?;
        said = told(to_an_end(run, None, &person, (&bundles, key), &second.written)?.as_ref());
    }
    let late_now = uploads(run, node, &prefix);
    let still = late.iter().filter(|id| late_now.contains(id)).count();
    if still != late.len() {
        let said = format!(
            "nothing tested: {still} of the older life's {} uploads were still on their way",
            late.len()
        );
        return Err(failed(run, said));
    }
    eprintln!(
        "note: deploy {position} confirmed; the counter's owner record said {before:?} after the restart and says {:?} \
         now; its stored files {:?}",
        run.sim.world().owner(&record),
        run.sim.world().stored_files(&record)
    );
    Ok(Race {
        person,
        app_id,
        node,
        record,
        older,
        late,
        position,
    })
}

/// The older life's uploads land, with no deploy, at a time against the stamps they were signed with: a second past
/// `UPLOAD_VALID` after the latest none lands, and a second short of it after the earliest each does.
fn lands_against_its_signing(run: &mut Run, restarted: &Restarted, past: bool) -> Result<(), Failure> {
    let valid_ms = UPLOAD_VALID.value().0;
    let (sent_ms, on_its_way_ms) = restarted.signed_ms;
    let pending = run.sim.pending_store_ops().into_iter();
    let stamps: Vec<u64> = pending
        .filter(|op| restarted.late.contains(&op.id))
        .map(|op| op.signed_ms)
        .collect();
    let (Some(first_ms), Some(last_ms)) = (stamps.iter().min().copied(), stamps.iter().max().copied()) else {
        let said = "nothing tested: no upload of the older life was on its way".to_owned();
        return Err(failed(run, said));
    };
    let at_ms = if past {
        last_ms.saturating_add(valid_ms).saturating_add(1_000)
    } else {
        first_ms.saturating_add(valid_ms).saturating_sub(1_000)
    };
    let now_ms = run.sim.world().elapsed_ms();
    if now_ms >= at_ms {
        let said = format!("nothing tested: the node booted again at {now_ms} ms, past {at_ms} ms");
        return Err(failed(run, said));
    }
    let every = run.swarm.nodes.clone();
    run.sim.pass(at_ms.saturating_sub(now_ms), &every, &mut run.judge)?;
    let node = restarted.node;
    let prefix = Sim::<PlatformMachine>::bucket_prefix(&restarted.record);
    let late_now = uploads(run, node, &prefix);
    if !restarted.late.iter().all(|id| late_now.contains(id)) {
        return Err(failed(
            run,
            "nothing tested: an older life's upload was no longer on its way".to_owned(),
        ));
    }
    let older_files = |run: &Run| {
        let files = run.sim.world().stored_files(&restarted.record);
        files.iter().filter(|file| file.epoch == restarted.older_epoch).count()
    };
    let before = older_files(run);
    run.sim.let_uploads_go(restarted.older);
    for id in &restarted.late {
        run.apply(Step::Apply(*id))?;
    }
    let after = older_files(run);
    bump_over(run, restarted.caller)?;
    eprintln!(
        "note: the older life's {} uploads, sent between {sent_ms} and {on_its_way_ms} ms, were let go at {} ms; \
         its epoch {} held {before} files before and {after} after; the counter's files {:?}",
        restarted.late.len(),
        run.sim.world().elapsed_ms(),
        restarted.older_epoch,
        run.sim.world().stored_files(&restarted.record)
    );
    if past && after > before {
        let said = format!(
            "an upload the older life signed by {last_ms} ms landed at {at_ms} ms, past {valid_ms} ms after its \
             signing: {} of its files landed, so the store took a write the node signed to expire later than the \
             fence a later life waits out counts",
            after.saturating_sub(before)
        );
        return Err(failed(run, said));
    }
    if !past && after == before {
        let said = format!(
            "the older life's uploads, signed from {first_ms} ms and let go at {at_ms} ms, short of {valid_ms} ms \
             after their signing, all were refused"
        );
        return Err(failed(run, said));
    }
    Ok(())
}

/// The older life's upload lands after the answer, and then the counter is read, which loads it: no log a node serves
/// holds the bump.
fn late_lands_first(run: &mut Run, race: &Race) -> Result<(), Failure> {
    land_the_late_upload(run, race)?;
    let read = read(run, race)?;
    let restored = bumps_in(run, &race.record);
    eprintln!(
        "note: after the late upload landed, a read said {}; the logs served hold bumps at {restored:?}",
        told(read.as_ref())
    );
    if !restored.is_empty() {
        let said = format!(
            "the older life's bump, decided under the first deploy and on its way when that life died, landed after \
             the second deploy at {} was answered, and a restore after the answer holds it at {restored:?} (the read \
             said {}): the settling's claim, that no restore after the answer reads an older life's write",
            race.position,
            told(read.as_ref())
        );
        return Err(failed(run, said));
    }
    Ok(())
}

/// The counter is read first, the older life's upload lands, the node restarts and it is read again: both say one count.
fn read_first(run: &mut Run, race: &Race) -> Result<(), Failure> {
    let prefix = Sim::<PlatformMachine>::bucket_prefix(&race.record);
    let this_life = run.sim.hold_uploads(race.node, (&prefix, SNAPSHOT));
    let credential = race
        .person
        .0
        .signed(&Claims::of(AUDIENCE, &race.person.1, run.sim.world().elapsed_ms()));
    let held_read = run.once_at_a_front(race.node, front::get(&record_path(race), Some(&credential)))?;
    let served_held = held_read.as_ref().is_some_and(front::done);
    // A read served while this life's snapshot uploads are held keeps them held through the restart, so a first
    // snapshot it was served before never lands; one not served is asked again with them let go.
    if let (false, Some(life)) = (served_held, this_life) {
        run.sim.let_uploads_go(life);
    }
    let before_its_snapshot = served_held && !stored_in_this_life(run, &race.record);
    let first = if served_held { held_read } else { read(run, race)? };
    let Some(first_count) = first
        .as_ref()
        .filter(|read| front::done(read))
        .and_then(|read| front::number(read, "count"))
    else {
        return Err(failed(
            run,
            format!("nothing tested: the first read was told {}", told(first.as_ref())),
        ));
    };
    eprintln!(
        "note: the first read, {} this life's snapshot uploads of the counter were held, said {first_count}; before \
         this life's first snapshot of it was stored: {before_its_snapshot}; its owner record {:?}, its stored files {:?}",
        if served_held { "while" } else { "after" },
        run.sim.world().owner(&race.record),
        run.sim.world().stored_files(&race.record)
    );
    land_the_late_upload(run, race)?;
    let every = run.swarm.nodes.clone();
    run.apply(Step::Crash(race.node))?;
    run.apply(Step::Boot(race.node))?;
    run.sim
        .pass(run.sim.lease_ms().saturating_mul(2), &every, &mut run.judge)?;
    let second = read(run, race)?;
    let Some(second_count) = second
        .as_ref()
        .filter(|read| front::done(read))
        .and_then(|read| front::number(read, "count"))
    else {
        return Err(failed(
            run,
            format!("nothing tested: the second read was told {}", told(second.as_ref())),
        ));
    };
    eprintln!(
        "note: the second read, after the late upload landed and the node restarted, said {second_count}; the logs \
         served hold bumps at {:?}",
        bumps_in(run, &race.record)
    );
    if second_count != first_count {
        let said = format!(
            "a read of the counter after the second deploy at {} was answered said {first_count}{}, the older life's \
             bump then landed, the node restarted, and a read said {second_count}: a client saw an older life's write \
             appear after a read under the answered deploy missed it",
            race.position,
            if before_its_snapshot {
                ", served before this life's first snapshot of it was stored"
            } else {
                ""
            }
        );
        return Err(failed(run, said));
    }
    Ok(())
}

/// The older life's uploads land now, as a request on the wire when its process died lands when it lands: the run lets
/// them go and takes each at once, so no other step comes between.
fn land_the_late_upload(run: &mut Run, race: &Race) -> Result<(), Failure> {
    run.sim.let_uploads_go(race.older);
    for id in &race.late {
        run.apply(Step::Apply(*id))?;
    }
    Ok(())
}

/// The counter read at its node's front, asked again a lease later while no try was told an end.
fn read(run: &mut Run, race: &Race) -> Result<Option<ApiAnswer>, Failure> {
    let path = record_path(race);
    for at in 0..ASKS {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let credential = race
            .person
            .0
            .signed(&Claims::of(AUDIENCE, &race.person.1, run.sim.world().elapsed_ms()));
        let answer = run.once_at_a_front(race.node, front::get(&path, Some(&credential)))?;
        if let Some(answer) = answer.filter(|answer| !front::unavailable(answer) && !front::under_way(answer)) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// Whether a snapshot is stored under the epoch the counter's owner record names now.
fn stored_in_this_life(run: &Run, record: &str) -> bool {
    let world = run.sim.world();
    world.owner(record).is_some_and(|(_, epoch)| {
        world
            .stored_files(record)
            .iter()
            .any(|file| file.snapshot && file.epoch == epoch)
    })
}

fn record_path(race: &Race) -> String {
    format!("/apps/{}/tdata/Counter('{COUNTER}')", race.app_id)
}

/// This node's puts under this prefix still on their way, whichever life sent them.
fn uploads(run: &Run, node: u64, prefix: &str) -> Vec<IoId> {
    let pending = run.sim.pending_store_ops().into_iter();
    let ours = pending.filter(|op| op.node == node && op.kind == StoreKind::Put && op.key.starts_with(prefix));
    ours.map(|op| op.id).collect()
}

/// The positions of the bumps in each log of the counter a node serves now.
fn bumps_in(run: &Run, record: &str) -> Vec<(u64, u64, u64)> {
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(NodeView::id).collect();
    run.observed(|seen| {
        let mut bumps = vec![];
        for node in nodes {
            if let Ok(Some(log)) = seen.log(node, record) {
                let of = log.iter().filter(|(_, commit)| commit.action.as_str() == "bump");
                bumps.extend(of.map(|(_, commit)| (node, commit.position, commit.control_position)));
            }
        }
        bumps
    })
}

/// The first version, held-first.qnt's counter with a statement that lets its person read it, and the second over it,
/// edited by a comment as well, its verdict compared with the first's.
fn versions() -> Result<(Loaded, Loaded), String> {
    let base = apps::held_first()?;
    let first = apps::held_first_read()?;
    let mut second = apps::edited(("held-first.qnt", HELD_FIRST, &base), |text| {
        let text = apps::held_first_with_reads(text)?;
        text.contains(FIRST_LINE)
            .then(|| text.replacen(FIRST_LINE, SECOND_LINE, 1))
    })?;
    let mut record = VerdictRecord::read(&second.journaled.1).ok_or("the second version's verdict is no record")?;
    record.compared_with = Some(first.hash.clone());
    let text = record
        .text()
        .map_err(|why| format!("the second version's verdict has no text: {why:?}"))?;
    second.journaled = (record.key.file_name(), text);
    Ok((first, second))
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// A POST of this body at this path, signed as this person, under this key, asked again a lease later while no try was
/// told an end, at most `ASKS` times, once at that node's front if one is named.
fn to_an_end(
    run: &mut Run,
    node: Option<u64>,
    (issuer, subject): &(Issuer, String),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..ASKS {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let answer = if let Some(node) = node {
            let credential = issuer.signed(&Claims::of(AUDIENCE, subject, run.sim.world().elapsed_ms()));
            run.once_at_a_front(node, front::post(path, key, Some(&credential), body))?
        } else {
            let (issuer, subject) = (issuer.clone(), subject.clone());
            let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
            let signed = move |now_ms: u64| {
                let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
                front::post(&path, &key, Some(&credential), &body)
            };
            run.at_a_front(crate::client::To::Any, None, Box::new(signed))?
        };
        if let Some(answer) = answer.filter(|answer| !front::unavailable(answer) && !front::under_way(answer)) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
