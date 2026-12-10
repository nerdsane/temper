//! A record the version before wrote reaches a new version through the converter that version's Quint declares
//! (S-COMMIT-05: "stored records ... reach a new version only through its checked default, proven converter or
//! Quarantine"). DST-FINDINGS 196: the one loader reads a converter's `from_version` as the hash's own 32 bytes, and
//! the kernel's fold compared it with the bytes of the hash's hex text, so no converter a spec declares ever matched,
//! and a record it should have taken was read under the new version unconverted (L2-167's silent strand). The kernel's
//! own scenario that converted built its IR in Rust with the text's bytes, so it never saw what the loader makes.
//!
//! The run's first tenant installs the suite's apps through the front, by the storm's own setup with the seed's faults
//! held, and the faults then begin (`Run::start_set_up_before_the_faults`, decision 207). Its person makes an app of
//! their own and deploys its first version, held-first.qnt's counter, and starts `COUNTERS` counters, counter `k` at a
//! count of `k + 1`. Then they deploy the second version over it (`apps::held_converted`): held-first's text, as an
//! author edits it, with a field `doubled` that starts at 0 and a converter from the first version's bundle hash that
//! sets it to twice the count, through the one generator and the one loader. Each counter is then bumped by 1 under the
//! second version, which converts it first (the kernel's conversion commit, before the bump's), and read by its id.
//!
//! It holds the run to: each version deploys and is adopted through its deploy, as the app's status says, before the
//! person uses it; every counter starts, is bumped and is read; and each read shows a count of `k + 2` and `doubled` of
//! `2 * (k + 1)`, the converter's, never 0, the field's start, which is what a counter the converter never took shows.
//! Each request is asked under its one key, a lease apart while no try was told an end, `ASKS` times under the faults
//! and `ASKS` more once quiet. It reads a counter only after its bump, which commits the conversion: a read of a
//! counter no commit has converted yet is converted only in the read's answer, which inv_reads holds to the record's
//! last commit, so that read is not this scenario's.
//!
//! check = "a_record_the_version_before_wrote_takes_its_quint_converter"
//! covers = ["S-COMMIT-05"]
//! route = "dst"
//!
//! A list of records no commit has converted yet shows each as its converter maps it (S-EVOLVE-03: "every read before
//! then sees the record as the converters map it and writes nothing"; S-LOG-03: an index holds "a record not yet
//! converted after a deploy held as its converters map it"). The app's index holds a copy of each record as its actor
//! last sent it, and a deploy sends nothing, so after the second version is deployed each counter's copy holds what the
//! first version wrote until a move on the counter converts it. The same setup as above, and then no move: the counters
//! are listed round after round, `READS` under the faults and `READS` more once quiet, until the list holds all of them,
//! and every row of every round must show `doubled` twice its count, never missing and never 0, the field's start. Only
//! lists are read: a single read of a counter no commit has converted is converted in its answer, which inv_reads holds
//! to the record's last commit, as above.
//!
//! check = "a_list_shows_a_record_as_its_converter_maps_it"
//! covers = ["S-EVOLVE-03", "S-LOG-03"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_sim::Failure;

use crate::client::To;
use crate::lists::{objects_in, value_after};
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_record_the_version_before_wrote_takes_its_quint_converter",
        run: a_record_the_version_before_wrote_takes_its_quint_converter,
    },
    Entry {
        name: "a_list_shows_a_record_as_its_converter_maps_it",
        run: a_list_shows_a_record_as_its_converter_maps_it,
    },
];

/// How many times a request is asked under its key, a lease apart, while none was told an end: so many under the
/// faults, and so many again once the run is quiet.
const ASKS: usize = 8;
/// How many times the app's status is read, a lease apart, while it waits for a deploy's adoption: so many under the
/// faults, and so many again once the run is quiet.
const READS: usize = 16;
/// How many counters the first version starts: so many that their actors are on most of the run's nodes, whatever the
/// seed places where.
const COUNTERS: usize = 8;
/// The most counters one page of the list holds: more than the run starts.
const TOP: usize = 16;

pub fn a_record_the_version_before_wrote_takes_its_quint_converter(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = converted(&mut run).err();
    run.ended(failure)
}

pub fn a_list_shows_a_record_as_its_converter_maps_it(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = listed_converted(&mut run).err();
    run.ended(failure)
}

/// Who signs a request: the issuer, the audience and the subject.
pub(crate) type Signer = (Issuer, String, String);

/// What the two scenarios share once the second version is deployed: who asks, the person's app's id, and the first
/// version's bundle hash, which the converter converts from.
struct Deployed {
    person: Signer,
    id: String,
    from_version: String,
}

/// The person's app made, its first version deployed and adopted, `COUNTERS` counters started under it, counter `k` at a
/// count of `k + 1`, and its second version, which converts them, deployed and adopted over it.
fn set_up(run: &mut Run) -> Result<Deployed, Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person: Signer = (made.issuer.clone(), AUDIENCE.to_owned(), person_of(0, &made.tenant));
    let platform: Signer = (run.platform.clone(), "platform".to_owned(), "operator".to_owned());
    let made_app = to_an_end(
        run,
        &person,
        ("POST", "/apps", "converted-app"),
        r#"{"readable_name":"converted"}"#,
    )?;
    let Some(id) = made_app
        .as_ref()
        .filter(|answer| front::done(answer))
        .and_then(|answer| front::said(answer, "app"))
    else {
        return Err(failed(
            run,
            format!(
                "nothing tested: the person's app was not made: {}",
                told(made_app.as_ref())
            ),
        ));
    };
    let (Ok(tenant), Ok(app)) = (u128::from_str_radix(&made.tenant, 16), u128::from_str_radix(&id, 16)) else {
        return Err(failed(
            run,
            format!("a made tenant's or app's id is no hex: {}, {id}", made.tenant),
        ));
    };
    let place = Place { tenant, app };
    let first = apps::held_first().map_err(|why| failed(run, why))?;
    let second = apps::held_converted().map_err(|why| failed(run, why))?;
    // The operator's runs of admission on both left their records in the app's place in the storm's store, and the
    // judge holds every commit to the app its bundle is.
    for version in [&first, &second] {
        apps::admit(&run.front.store, &place.actor(""), version);
        run.judge.apps.push((version.hash.clone(), version.app.clone()));
    }
    let bundles = format!("/apps/{id}/bundles");
    deploy(
        run,
        (&person, &platform),
        (&id, &bundles, place),
        (&first, "converted-first"),
    )?;
    for counter in 0..COUNTERS {
        let start = apps::move_path(&id, "Counter", &format!("converted-{counter}"), "start");
        let from = counter.saturating_add(1);
        let started = to_an_end(
            run,
            &person,
            ("POST", &start, &format!("converted-start-{counter}")),
            &format!(r#"{{"from_count":{from}}}"#),
        )?;
        if !started.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "nothing tested: counter {counter} was not started under the first version: {}",
                    told(started.as_ref())
                ),
            ));
        }
    }
    deploy(
        run,
        (&person, &platform),
        (&id, &bundles, place),
        (&second, "converted-second"),
    )?;
    Ok(Deployed {
        person,
        id,
        from_version: first.hash,
    })
}

fn converted(run: &mut Run) -> Result<(), Failure> {
    let Deployed {
        person,
        id,
        from_version,
    } = set_up(run)?;
    let mut wrong = Vec::new();
    for counter in 0..COUNTERS {
        let bump = apps::move_path(&id, "Counter", &format!("converted-{counter}"), "bump");
        let bumped = to_an_end(
            run,
            &person,
            ("POST", &bump, &format!("converted-bump-{counter}")),
            r#"{"amount":1}"#,
        )?;
        if !bumped.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "nothing tested: counter {counter} was not bumped under the second version: {}",
                    told(bumped.as_ref())
                ),
            ));
        }
        let path = format!("/apps/{id}/tdata/Counter('converted-{counter}')");
        let read = to_an_end(run, &person, ("GET", &path, ""), "")?;
        let Some(text) = read
            .as_ref()
            .filter(|answer| front::done(answer))
            .map(|answer| String::from_utf8_lossy(&answer.body).into_owned())
        else {
            return Err(failed(
                run,
                format!(
                    "nothing tested: counter {counter} was not read: {}",
                    told(read.as_ref())
                ),
            ));
        };
        let from = i128::try_from(counter.saturating_add(1)).unwrap_or(i128::MAX);
        let (count, doubled) = (number_in(&text, "count"), number_in(&text, "doubled"));
        if count != Some(from.saturating_add(1)) || doubled != Some(from.saturating_add(from)) {
            wrong.push(format!(
                "counter {counter} reads count {count:?} and doubled {doubled:?}, where the converter makes doubled {} \
                 and the bump count {}",
                from.saturating_add(from),
                from.saturating_add(1)
            ));
        }
    }
    if !wrong.is_empty() {
        return Err(failed(
            run,
            format!(
                "a counter the first version wrote did not reach the second through the converter its Quint declares \
                 (from_version {from_version}): {}",
                wrong.join("; ")
            ),
        ));
    }
    Ok(())
}

/// A list of the counters, read after the second version is deployed and before any move touches one: each row shows
/// the counter as the converter maps it, `doubled` twice its count, as a read of the counter would (S-LOG-03, S-READ-04,
/// S-EVOLVE-03). No commit has converted a counter yet, so the index's copy of each holds what the first version wrote.
fn listed_converted(run: &mut Run) -> Result<(), Failure> {
    let Deployed {
        person,
        id,
        from_version,
    } = set_up(run)?;
    let path = format!("/apps/{id}/tdata/Counter?$orderby=id&$top={TOP}");
    let mut last = String::new();
    for round in 0..2 * READS {
        if round == READS {
            run.sim.quiet(&mut run.judge)?;
        }
        let rows = match listed(run, &person, &path, round)? {
            Ok(rows) => rows,
            Err(why) => {
                last = why;
                continue;
            }
        };
        let mut wrong = Vec::new();
        for (counter, count, doubled) in &rows {
            let Some(from) = (0..COUNTERS)
                .find(|k| *counter == format!("converted-{k}"))
                .and_then(|k| i128::try_from(k.saturating_add(1)).ok())
            else {
                wrong.push(format!("a row names {counter}, which the run never started"));
                continue;
            };
            if *count != Some(from) || *doubled != Some(from.saturating_add(from)) {
                wrong.push(format!(
                    "{counter} lists count {count:?} and doubled {doubled:?}, where the converter makes count {from} \
                     and doubled {}",
                    from.saturating_add(from)
                ));
            }
        }
        if !wrong.is_empty() {
            return Err(failed(
                run,
                format!(
                    "a list shows a counter the first version wrote, which no commit has converted yet, other than as \
                     the converter its Quint declares (from_version {from_version}) maps it: {}",
                    wrong.join("; ")
                ),
            ));
        }
        if rows.len() == COUNTERS {
            return Ok(());
        }
        last = format!("{} of {COUNTERS} counters listed", rows.len());
    }
    Err(failed(
        run,
        format!(
            "nothing tested: the list never held every counter, read {READS} rounds under the faults and {READS} once \
             quiet: {last}"
        ),
    ))
}

/// One row of the counters' list: its id, and the count and doubled it shows.
type Row = (String, Option<i128>, Option<i128>);

/// One page of the counters' list, asked once: each row's id, count and doubled; or why it is no such page now.
fn listed(run: &mut Run, person: &Signer, path: &str, round: usize) -> Result<Result<Vec<Row>, String>, Failure> {
    let Some(answer) = once(run, person, ("GET", path, ""), "", round)? else {
        return Ok(Err(format!("the list {path} was not answered")));
    };
    let text = String::from_utf8_lossy(&answer.body).into_owned();
    if !front::done(&answer) {
        return Ok(Err(format!("the list {path} answered {}: {text}", answer.status)));
    }
    let Some(listed) = value_after(&text, "rows") else {
        return Ok(Err(format!("the list {path} holds no rows: {text}")));
    };
    let mut rows = Vec::new();
    for row in objects_in(&listed) {
        let Some(counter) = value_after(&row, "id") else {
            return Ok(Err(format!("a row of the list {path} names no id: {row}")));
        };
        let fields = value_after(&row, "fields").unwrap_or_default();
        rows.push((
            counter.trim_matches('"').to_owned(),
            number_in(&fields, "count"),
            number_in(&fields, "doubled"),
        ));
    }
    Ok(Ok(rows))
}

/// This version deployed under this key, answered with its bundle's hash, and adopted through its deploy's position;
/// the judge then reads the app's moves as this version's.
pub(crate) fn deploy(
    run: &mut Run,
    (person, platform): (&Signer, &Signer),
    (id, bundles, place): (&str, &str, Place),
    (version, key): (&Loaded, &str),
) -> Result<(), Failure> {
    let answer = to_an_end(run, person, ("POST", bundles, key), &version.written)?;
    let its = |answer: &&ApiAnswer| {
        front::done(answer) && front::said(answer, "bundle").as_deref() == Some(version.hash.as_str())
    };
    let position = match answer
        .as_ref()
        .filter(its)
        .map(|answer| front::number(answer, "position"))
    {
        Some(Some(position)) => position,
        Some(None) => return Err(failed(run, format!("the version {key}'s deploy names no position"))),
        None => {
            return Err(failed(
                run,
                format!(
                    "nothing tested: the version {key} was not deployed: {}",
                    told(answer.as_ref())
                ),
            ));
        }
    };
    adopted(run, platform, (id, key), position)?;
    let control = place.control();
    run.judge.served.retain(|(served, _)| *served != control);
    run.judge.served.push((control, version.hash.clone()));
    Ok(())
}

/// The app's status, read by the platform a lease apart, says it is adopted through this deploy's position
/// (`adopted_through`, S-CLUSTER-07), as the storm's install path waits for a deploy to be served before its people use
/// it. The first read is of the status as it is; each after it waits on the status's change from the version last read
/// (`?after=`, S-WORK-04). Read `READS` times under the faults and `READS` more once quiet.
fn adopted(run: &mut Run, platform: &Signer, (id, key): (&str, &str), position: u64) -> Result<(), Failure> {
    let (mut last, mut version): (Option<ApiAnswer>, Option<String>) = (None, None);
    for round in 0..2 * READS {
        if round == READS {
            run.sim.quiet(&mut run.judge)?;
        }
        let status = match &version {
            Some(version) => format!("/status/{id}?after={version}"),
            None => format!("/status/{id}"),
        };
        let answer = once(run, platform, ("GET", &status, ""), "", round)?;
        if answer
            .as_ref()
            .filter(|answer| front::done(answer))
            .and_then(|answer| front::number(answer, "adopted_through"))
            .is_some_and(|through| through >= position)
        {
            return Ok(());
        }
        if let Some(read) = answer.as_ref().filter(|answer| front::done(answer)) {
            version = front::said(read, "version").or(version);
        }
        last = answer.or(last);
    }
    Err(failed(
        run,
        format!(
            "the app's status never said the version {key} adopted through its deploy's position {position}, read \
             {READS} times under the faults and {READS} once quiet: {}",
            told(last.as_ref())
        ),
    ))
}

/// The number this key holds in a JSON text, if it holds one.
fn number_in(text: &str, key: &str) -> Option<i128> {
    let at = text.find(&format!("\"{key}\":"))?;
    let rest = text.get(at.saturating_add(key.len()).saturating_add(3)..)?;
    let digits: String = rest
        .chars()
        .take_while(|letter| letter.is_ascii_digit() || *letter == '-')
        .collect();
    digits.parse().ok()
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || format!("told no end at any front, asked {ASKS} times under the faults and {ASKS} once quiet"),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// The first answer that is no 503 and is not under way, asked `ASKS` times under the faults and `ASKS` more once
/// quiet.
fn to_an_end(
    run: &mut Run,
    signer: &Signer,
    ask: (&str, &str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..2 * ASKS {
        if at == ASKS {
            run.sim.quiet(&mut run.judge)?;
        }
        let answer = once(run, signer, ask, body, at)?;
        if let Some(answer) = answer.filter(|answer| !front::unavailable(answer) && !front::under_way(answer)) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// One ask of this request at any node, signed as `signer` at each try, after a lease of the run if it is not the
/// first.
fn once(
    run: &mut Run,
    (issuer, audience, subject): &Signer,
    (method, path, key): (&str, &str, &str),
    body: &str,
    at: usize,
) -> Result<Option<ApiAnswer>, Failure> {
    if at > 0 {
        let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
        run.sim.pass(lease_ms, &every, &mut run.judge)?;
    }
    let (issuer, audience, subject) = (issuer.clone(), audience.clone(), subject.clone());
    let (method, path, key, body) = (method.to_owned(), path.to_owned(), key.to_owned(), body.to_owned());
    let signed = move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(&audience, &subject, now_ms));
        if method == "GET" {
            front::get(&path, Some(&credential))
        } else {
            front::post(&path, &key, Some(&credential), &body)
        }
    };
    run.at_a_front(To::Any, None, Box::new(signed))
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
