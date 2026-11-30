//! A bundle admission refuses never moves its app's pointer, and its refusal says why (S-VERIFY-02: the serving pointer
//! moves only to an admitted hash, and a proposal ends as the control actor's own move, from what the API sends it). The
//! run's first tenant installs the suite's apps through the front, by the storm's own setup with the seed's faults held,
//! and the faults then begin (`Run::start_set_up_before_the_faults`, decision 207).
//!
//! Its person then makes an app of their own and proposes its first bundle, the counter's text with a line of its own,
//! whose verdict in the storm's admission store rejects the counter's one rule, `count_stays_positive`: the store as
//! an operator's run of admission leaves it when a rule is found false. A first bundle is its maker's to propose, as
//! the storm's own deploys are; a second needs the app's policy to permit it, which no app of the suite's does. The API
//! sends the app's control actor the end of that admission, and the request carries what the control actor decides on
//! and nothing else (`VerdictRecord::deciding`): read as a record, it admits nothing, it names the rule it was refused
//! for, and it holds no rule lines, no pinned tools and no bounds, the seed program's lines among them, which no
//! production crate reads by name (checks/85). The whole record stays in the admission store, and the caller is told
//! the whole refusal: `refused_by_admission`, naming the rule. Every invariant judges every step, so no pointer moves
//! to the refused bundle (`a_deploy_flips_from_its_parent`).
//!
//! Each request is asked under the seed's faults, under its one key, by the client's tries, and asked again a lease
//! later while no try was told an end (a 503, or no answer), at most `ASKS` times. A seed that tells one no end, or
//! sends no end of an admission, says "nothing tested" and fails. Last, a fresh record of the tenant's counter is
//! started, whatever the faults make of it, so the suite's one quiet phase (quiet.rs), which follows, holds a move of
//! the run's to its end.
//!
//! check = "a_refused_admission_names_its_refusal"
//! covers = ["S-VERIFY-02"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_check::gate::bundle_hash;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::verdict_record::{RuleOutcome, VerdictRecord};
use temper_kernel::control::ControlRequest;
use temper_sim::Failure;

use super::apps::{self, Loaded, Place};
use super::caller::{Claims, Issuer};
use super::front;
use super::storm::{AUDIENCE, Run, person_of};
use crate::Ending;
use crate::client::To;

/// The rule the refused version's verdict rejects: the counter's one rule.
const RULE: &str = "count_stays_positive";
/// What the API answers a proposal admission refused.
const REFUSED: &str = "refused_by_admission";
/// How many times the proposal is asked under its key, a lease apart, while none was told an end.
const ASKS: usize = 8;

/// The run, its suite's apps installed before the seed's faults and those faults then begun.
pub fn run_of(seed: u64) -> Result<Run, Ending> {
    Run::start_set_up_before_the_faults(seed, vec![])
}

pub fn refused(run: &mut Run) -> Result<(), Failure> {
    let counter = apps::counter().map_err(|why| failed(run, why))?;
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let Some(app) = to_an_end(run, &person, ("/apps", "refused-app"), r#"{"readable_name":"refused"}"#)? else {
        return Err(failed(
            run,
            format!("nothing tested: the app was told no end in {ASKS} asks under the faults"),
        ));
    };
    let Some(id) = front::done(&app).then(|| front::said(&app, "app")).flatten() else {
        return Err(failed(
            run,
            format!(
                "the person's app was not made: {} {}",
                app.status,
                String::from_utf8_lossy(&app.body)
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
    let version = refused_version(&counter).map_err(|why| failed(run, why))?;
    // The operator's run of admission on the bundle left its record in the app's place in the storm's store.
    apps::admit(&run.front.store, &place.actor(""), &version);
    let path = format!("/apps/{id}/bundles");
    let Some(answer) = to_an_end(run, &person, (&path, "refused-version"), &version.written)? else {
        return Err(failed(
            run,
            format!("nothing tested: the refused bundle's proposal was told no end in {ASKS} asks under the faults"),
        ));
    };
    let told = |key: &str| front::said(&answer, key).unwrap_or_default();
    if told("code") != REFUSED || !told("why").contains(RULE) {
        return Err(failed(
            run,
            format!(
                "the caller of a bundle whose verdict rejects {RULE} was told {} {}, not {REFUSED} naming the rule",
                answer.status,
                String::from_utf8_lossy(&answer.body)
            ),
        ));
    }
    ended_on_its_deciding_part(run, place)?;
    // The tenant's counter still takes a move after the refusal: the storm's quiet phase holds what it asked.
    the_counter_moves(run)
}

/// A start of a fresh record of the first tenant's counter, under the seed's faults, whatever they make of it.
fn the_counter_moves(run: &mut Run) -> Result<(), Failure> {
    let Some(place) = run.places.first().and_then(|tenant| tenant.counter) else {
        return Err(failed(
            run,
            "nothing tested: the first tenant's counter was not installed".to_owned(),
        ));
    };
    let input = vec![("from_count".to_owned(), apps::int(0))];
    let start = apps::a_move(
        place,
        ("Counter", "after-the-refusal"),
        ("start", input),
        apps::caller(place.tenant, CallerKind::Person),
        "after-the-refusal-start",
    )
    .map_err(|why| failed(run, why))?;
    run.wrote(&start.actor, (place, "Counter", "after-the-refusal"));
    run.ask(To::Any, &start)?;
    Ok(())
}

/// A POST of this body at this path, signed as this person, under this key, by the client's tries, asked again a lease
/// later while no try was told an end, at most `ASKS` times: the first end it was told.
fn to_an_end(
    run: &mut Run,
    (issuer, subject): &(Issuer, String),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..ASKS {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let (issuer, subject) = (issuer.clone(), subject.clone());
        let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
        let signed = move |now_ms: u64| {
            let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
            front::post(&path, &key, Some(&credential), &body)
        };
        let now_ms = run.sim.world().elapsed_ms();
        let caller = run.front.begin_tries(To::Any, None, Box::new(signed), (now_ms, None));
        if let Some(answer) = over(run, caller)?.filter(told_an_end) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// Each end of an admission the API sent this app's control actor, read as the control actor reads it.
fn ended_on_its_deciding_part(run: &Run, place: Place) -> Result<(), Failure> {
    let control = place.control();
    let ends: Vec<String> = run
        .judge
        .heard
        .as_slice()
        .iter()
        .chain(&run.judge.asking)
        .filter(|heard| heard.actor == control)
        .filter_map(|heard| match ControlRequest::from_bytes(&heard.body) {
            Ok(ControlRequest::EndAdmission { verdict, .. }) => Some(verdict),
            _ => None,
        })
        .collect();
    if ends.is_empty() {
        return Err(failed(
            run,
            "nothing tested: the API sent the control actor no end of an admission".to_owned(),
        ));
    }
    for verdict in &ends {
        let Some(record) = VerdictRecord::read(verdict) else {
            return Err(failed(
                run,
                format!("an end of an admission carried no record: {verdict}"),
            ));
        };
        let mut wrong = vec![];
        if record.is_admitting() {
            wrong.push("it admits".to_owned());
        }
        if !record.refused_at.as_deref().is_some_and(|why| why.contains(RULE)) {
            wrong.push(format!("its refusal, {:?}, does not name {RULE}", record.refused_at));
        }
        if !record.rules.is_empty() {
            wrong.push(format!("it holds {} rule lines", record.rules.len()));
        }
        if !record.basis.pinned_tools.is_empty() {
            wrong.push(format!("it holds {} pinned tools", record.basis.pinned_tools.len()));
        }
        if !record.basis.bounds.is_empty() {
            wrong.push(format!("it holds {} bounds", record.basis.bounds.len()));
        }
        if !wrong.is_empty() {
            return Err(failed(
                run,
                format!(
                    "the end of the refused version's admission carried more or less than it is decided on: {}",
                    wrong.join("; ")
                ),
            ));
        }
    }
    Ok(())
}

/// A first bundle of an app, the counter's text with a line of its own, with the record admission journals when it finds
/// the counter's rule false: the counter's own record, on this bundle, the rule rejected.
fn refused_version(counter: &Loaded) -> Result<Loaded, String> {
    let written = format!("{}// A bundle admission refused.\n", counter.written);
    let hash = bundle_hash(written.as_bytes());
    let mut record = VerdictRecord::read(&counter.journaled.1).ok_or("the counter's verdict is no record")?;
    record.key.bundle = hash.clone();
    for rule in &mut record.rules {
        if rule.rule == RULE {
            rule.outcome = RuleOutcome::RejectedFalse;
        }
    }
    if record.is_admitting() {
        return Err(format!("the counter's verdict has no rule {RULE} to reject"));
    }
    let text = record
        .text()
        .map_err(|why| format!("the refused bundle's record has no text: {why:?}"))?;
    Ok(Loaded {
        app: counter.app.clone(),
        hash,
        written,
        journaled: (record.key.file_name(), text),
        artefacts: vec![],
    })
}

/// Whether an answer ends a request: anything but a 503 or a proposal still under way.
fn told_an_end(answer: &ApiAnswer) -> bool {
    !front::unavailable(answer) && !front::under_way(answer)
}

fn over(run: &mut Run, caller: u64) -> Result<Option<ApiAnswer>, Failure> {
    loop {
        let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
        if let Some(over) = driven.over.into_iter().next() {
            if over.caller == caller {
                return Ok(over.answer);
            }
            return Err(failed(
                run,
                format!("the front's caller {} is over with no one waiting on it", over.caller),
            ));
        }
        if run.front.in_flight() == 0 {
            return Err(failed(run, format!("the front's caller {caller} went with no end")));
        }
    }
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
