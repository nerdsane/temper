//! A forecast is what the moves then do (S-READ-10, docs/design/sim-anywhere.md). A caller asks the node to simulate
//! moves of its own (`POST /apps/{app}/simulations`) and sends only the moves: the node reads the bundle, the grants
//! and each actor the run reaches itself, runs the moves through its own decisions off the serving path, and answers
//! only what the read authorizer lets the caller read of the run's end state. The node is the oracle: the same moves, then
//! made for real by the same caller, must come to what the forecast said, record for record and refusal for refusal.
//!
//! Two apps are installed by the storm's own setup with the seed's faults held, which then begin
//! (`Run::start_set_up_before_the_faults`, decision 207), and stay on for the whole run: the guarded counter
//! (apps/guarded.qnt), whose people read every counter and whose stop takes a role no one holds here, and the ledger
//! (apps/ledger.qnt), whose policy lets its people open and amend an entry and read none.
//!
//! On the counter, by the tenant's first person, all through the front under the seed's faults, each asked again a
//! lease later while no try was told an end:
//!
//! - Step 1: A fresh counter is started for real and read: its fields and the position its log stands at.
//! - Step 2: A simulation of three moves of it: two bumps and a stop. It must be answered a forecast.
//! - Step 3: The counter is read again, and its log must stand where it stood: a simulation appends nothing to any log.
//! - Step 4: The same three moves are made for real, under keys of their own. Each must end as the forecast said:
//!   applied, or refused with the status and code the forecast names. The counter is read, and its fields must be the
//!   forecast's, all but `created` and `updated`: those are commit times, which a forecast on its virtual clock can't
//!   know.
//! - Step 5: A simulation of a bump whose amount is drawn, run for three seeds, is asked twice. Each answer must hold
//!   one run per seed in the order asked, each run's drawn amount within the draw's ends, and the two answers must
//!   agree run for run: the same seed on the same snapshot gives the same draw and the same trace.
//! - Step 6: A simulation of a move as another person must be refused `not_your_move`: the counter's policy does not
//!   let the caller read the app's grants, and a caller simulates another person only when it may read them and every
//!   record the run reads. So must one by an agent the person gave a program, of a move as that person: an agent runs
//!   as itself alone, so its own person is another person to it.
//!
//! On the ledger, by the same person: an entry is opened for real, and a simulation of its amend must be answered a
//! forecast whose outcome is what the real amend then hears, and which names no record and no field of the entry, which
//! the person may not read.
//!
//! On the pager (apps/pager.qnt), whose one move asks its calling module's run (pager.rs, two egress calls), by the same
//! person: a simulation of a fresh page's ask, with the two replies its destination is stated to give, must be answered
//! a forecast in which the module ran on what admission compiled of it, as serving runs it, and its answer, the second
//! reply's status, ended the page: `Answered` with that status. A route that hands the program no module, so the run
//! can't load one, answers no forecast.
//!
//! On the belfry (apps/belfry.qnt), by the same person: a simulation that founds a fresh tower, hangs its four bells,
//! its children, so all five are one actor, and arms each bell a second apart, run past their toll, must be answered a
//! forecast in which every bell rang once. Each bell arms the same timer, `toll`, on itself, and a timer fires on the
//! record that armed it (S-WORK-01): a run that keeps one arming per actor and timer name rings only the last bell.
//!
//! A counter or entry whose start, read or real move was told no end in `ASKS` asks is set aside for a fresh one, at
//! most `TRIES`; if none came through, the run says "nothing tested" and fails.
//!
//! Then the run's liveness tail (`Sim::quiet`): the faults stop, so the invariants' look at the run's end can read each
//! log a move changed, which a node the faults left down would never serve. Nothing is asked after it.
//!
//! check = "a_forecast_is_what_the_moves_then_do"
//! covers = ["S-READ-10"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_api::json::parse;
use temper_ir::json::Json;
use temper_sim::Failure;

use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_forecast_is_what_the_moves_then_do",
    run: a_forecast_is_what_the_moves_then_do,
}];

/// How many times a request is asked under its key, a lease apart, while none of its tries was told an end.
const ASKS: usize = 16;
/// How many fresh counters, and then entries, are tried at most for one that comes through the faults.
const TRIES: usize = 12;
/// The counter's record type, the ledger's and the pager's.
const COUNTER: &str = "Counter";
const ENTRY: &str = "Entry";
const PAGE: &str = "Page";
/// What the pager's destination is stated to answer its module's two calls, in order, and the status the second gives,
/// which is the module's answer. The first is the form a live app's file writes (Axia's pass 2, as it stands): no
/// headers, and the body as the text it is. The second gives its body as bytes, in base64.
const PAGE_REPLIES: &str = r#"{"keeper":[{"answered":{"status":200,"body":"{\"answers\":{\"q0\":{\"choice\":\"Rally\",\"probabilities\":{\"Rally\":0.90,\"Flat\":0.10}}}}"}},{"answered":{"status":207,"headers":[],"body_base64":"b2s="}}]}"#;
const PAGE_ANSWER: &str = "207";
/// The belfry's record types, its bells' own parts in the order they are armed, how far apart, and how long the run
/// goes on after the first: past every bell's 30 s toll.
const TOWER: &str = "Tower";
const BELL: &str = "Bell";
const BELLS: [&str; 4] = ["a", "b", "c", "d"];
const BELLS_APART_MS: u64 = 1_000;
const BELLS_RUN_FOR_MS: u64 = 120_000;
/// Who a move is simulated as when its caller names a person other than itself.
const AS_ANOTHER: &str = r#""as":{"person":"someone-else"}"#;
/// Who a move is simulated as when an agent's caller names no person and no program: the agent's own person.
const AS_ITS_PERSON: &str = r#""as":{}"#;
/// The program the person gives the agent that asks for their simulation as them.
const PROGRAM: &str = "sim-helper";
/// The seeds of the many-seed simulation, in the order asked, and the ends of its drawn amount.
const SEEDS: [u64; 3] = [5, 1, 9];
const DRAWN: (u64, u64) = (1, 6);

/// Who asks: the first tenant's first person, as its issuer signs them in, or their agent, given a program.
#[derive(Clone)]
struct Person {
    issuer: Issuer,
    subject: String,
    program: Option<String>,
}

impl Person {
    /// Their credential at this time, as their issuer signs it: given to their program, if they have one.
    fn credential(&self, now_ms: u64) -> String {
        let claims = Claims::of(AUDIENCE, &self.subject, now_ms);
        let claims = match &self.program {
            Some(program) => claims.by_program(program),
            None => claims,
        };
        self.issuer.signed(&claims)
    }
}

/// An installed app as its routes name it.
#[derive(Clone, Copy)]
struct Installed {
    place: Place,
}

impl Installed {
    fn app(self) -> String {
        format!("{:x}", self.place.app)
    }
}

/// What a try came to: judged, or set aside for this reason.
enum Tried {
    Judged,
    Stopped(String),
}

pub fn a_forecast_is_what_the_moves_then_do(seed: u64) -> Ending {
    let started = apps::guarded()
        .and_then(|guarded| apps::ledger().map(|ledger| (guarded, ledger)))
        .and_then(|(guarded, ledger)| apps::pager().map(|pager| (guarded, ledger, pager)))
        .and_then(|(guarded, ledger, pager)| apps::belfry().map(|belfry| (guarded, ledger, pager, belfry)))
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|(guarded, ledger, pager, belfry)| {
            let apps = vec![
                ("guarded", guarded),
                ("entries", ledger),
                ("pages", pager),
                ("bells", belfry),
            ];
            Run::start_set_up_before_the_faults(seed, apps)
        });
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = forecasts(&mut run).err();
    run.ended(failure)
}

fn forecasts(run: &mut Run) -> Result<(), Failure> {
    let installed = |at: usize| run.more.get(at).copied().flatten();
    let (Some(counter), Some(ledger), Some(pager), Some(belfry)) =
        (installed(0), installed(1), installed(2), installed(3))
    else {
        return Err(failed(
            run,
            "nothing tested: the guarded counter, the ledger, the pager or the belfry was not installed".to_owned(),
        ));
    };
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = Person {
        issuer: made.issuer.clone(),
        subject: person_of(0, &made.tenant),
        program: None,
    };
    let (counter, ledger) = (Installed { place: counter }, Installed { place: ledger });
    let (pager, belfry) = (Installed { place: pager }, Installed { place: belfry });
    let mut why_not = vec![];
    let mut judged = false;
    for at in 0..TRIES {
        match counter_try(run, &person, counter, &format!("sim-c-{at}"))? {
            Tried::Judged => {
                judged = true;
                break;
            }
            Tried::Stopped(why) => why_not.push(format!("counter {at}: {why}")),
        }
    }
    if !judged {
        return Err(nothing_tested(run, &why_not));
    }
    judged = false;
    for at in 0..TRIES {
        match entry_try(run, &person, ledger, &format!("sim-e-{at}"))? {
            Tried::Judged => {
                judged = true;
                break;
            }
            Tried::Stopped(why) => why_not.push(format!("entry {at}: {why}")),
        }
    }
    if !judged {
        return Err(nothing_tested(run, &why_not));
    }
    judged = false;
    for at in 0..TRIES {
        match page_try(run, &person, pager, &format!("sim-p-{at}"))? {
            Tried::Judged => {
                judged = true;
                break;
            }
            Tried::Stopped(why) => why_not.push(format!("page {at}: {why}")),
        }
    }
    if !judged {
        return Err(nothing_tested(run, &why_not));
    }
    for at in 0..TRIES {
        match bells_try(run, &person, belfry, &format!("sim-t-{at}"))? {
            Tried::Judged => return run.sim.quiet(&mut run.judge),
            Tried::Stopped(why) => why_not.push(format!("belfry {at}: {why}")),
        }
    }
    Err(nothing_tested(run, &why_not))
}

/// Steps 1 to 5 on one fresh counter.
fn counter_try(run: &mut Run, person: &Person, counter: Installed, id: &str) -> Result<Tried, Failure> {
    let start = r#"{"from_count":2}"#;
    let Some(started) = moved(
        run,
        person,
        counter,
        (COUNTER, id, "start"),
        (start, &format!("{id}-start")),
    )?
    else {
        return Ok(Tried::Stopped("its start was told no end".to_owned()));
    };
    if !front::done(&started) {
        return Ok(Tried::Stopped(format!("its start was told {}", started.status)));
    }
    let Some((before, _)) = read(run, person, counter, (COUNTER, id))? else {
        return Ok(Tried::Stopped("its first read was told no end".to_owned()));
    };
    let record = format!("{COUNTER}('{id}')");
    let asked = [("bump", r#"{"amount":3}"#), ("bump", r#"{"amount":4}"#), ("stop", "{}")];
    let moves: Vec<String> = asked
        .iter()
        .enumerate()
        .map(|(at, (action, input))| {
            format!(r#"{{"record":"{COUNTER}('{id}')","action":"{action}","input":{input},"at_ms":{at}}}"#)
        })
        .collect();
    let body = format!(r#"{{"moves":[{}],"run_for_ms":0}}"#, moves.join(","));
    let Some(answer) = simulated(run, person, counter, &body)? else {
        return Ok(Tried::Stopped("its simulation was told no end".to_owned()));
    };
    let forecast = a_forecast(run, &answer, &record)?;
    let forecast = first_run(&forecast);
    // A simulation appends nothing to any log (S-LOG-04, S-READ-02).
    let Some((after, _)) = read(run, person, counter, (COUNTER, id))? else {
        return Ok(Tried::Stopped(
            "its read after the simulation was told no end".to_owned(),
        ));
    };
    if after != before {
        return Err(failed(
            run,
            format!(
                "{record}'s log stood at {before} before its simulation and at {after} after it, and nothing but the \
                 simulation was asked of it: S-READ-10, a simulation appends nothing to any log"
            ),
        ));
    }
    let outcomes = asked_outcomes(forecast);
    if outcomes.len() != asked.len() {
        return Err(failed(
            run,
            format!(
                "the forecast of {record} names {} outcomes of the {} moves its caller asked: S-READ-10 ({})",
                outcomes.len(),
                asked.len(),
                text_of(&answer)
            ),
        ));
    }
    for (at, ((action, input), outcome)) in asked.iter().zip(&outcomes).enumerate() {
        let key = format!("{id}-real-{at}");
        let Some(real) = moved(run, person, counter, (COUNTER, id, action), (input, &key))? else {
            return Ok(Tried::Stopped(format!("its real {action} {at} was told no end")));
        };
        same_end(run, (&record, action, at), outcome, &real)?;
    }
    let Some((_, fields)) = read(run, person, counter, (COUNTER, id))? else {
        return Ok(Tried::Stopped("its last read was told no end".to_owned()));
    };
    let foreseen = record_in(forecast, &record)
        .and_then(|said| member(said, "fields"))
        .map(without_stamps);
    let fields = fields.as_ref().map(without_stamps);
    if foreseen != fields {
        return Err(failed(
            run,
            format!(
                "the forecast said {record} would hold {foreseen:?}, and the same moves made for real left it holding \
                 {fields:?}: S-READ-10, a simulation decides each move as the node does"
            ),
        ));
    }
    if let Tried::Stopped(why) = many_seeds(run, person, counter, &record)? {
        return Ok(Tried::Stopped(why));
    }
    // A caller simulates another person only when the policy lets it read the app's grants; the counter's does not.
    let as_another = format!(
        r#"{{"moves":[{{"record":"{record}","action":"bump","input":{{"amount":1}},"at_ms":0,{AS_ANOTHER}}}]}}"#
    );
    let Some(refused) = simulated(run, person, counter, &as_another)? else {
        return Ok(Tried::Stopped(
            "its simulation as another person was told no end".to_owned(),
        ));
    };
    if front::said(&refused, "code").as_deref() != Some("not_your_move") {
        return Err(failed(
            run,
            format!(
                "a simulation of a move as another person, by a caller the policy does not let read the app's \
                 grants, was answered {} {}: S-READ-10",
                refused.status,
                text_of(&refused)
            ),
        ));
    }
    let agent = Person {
        program: Some(PROGRAM.to_owned()),
        ..person.clone()
    };
    let as_its_person = format!(
        r#"{{"moves":[{{"record":"{record}","action":"bump","input":{{"amount":1}},"at_ms":0,{AS_ITS_PERSON}}}]}}"#
    );
    let Some(refused) = simulated(run, &agent, counter, &as_its_person)? else {
        return Ok(Tried::Stopped(
            "its simulation by an agent as its person was told no end".to_owned(),
        ));
    };
    if front::said(&refused, "code").as_deref() != Some("not_your_move") {
        return Err(failed(
            run,
            format!(
                "a simulation by the person's agent of a move as that person, which is another person to the agent,                  was answered {} {}: S-READ-10",
                refused.status,
                text_of(&refused)
            ),
        ));
    }
    Ok(Tried::Judged)
}

/// The ledger's entry: opened for real, its amend simulated and then made for real.
fn entry_try(run: &mut Run, person: &Person, ledger: Installed, id: &str) -> Result<Tried, Failure> {
    let Some(opened) = moved(
        run,
        person,
        ledger,
        (ENTRY, id, "open_entry"),
        ("{}", &format!("{id}-open")),
    )?
    else {
        return Ok(Tried::Stopped("its open was told no end".to_owned()));
    };
    if !front::done(&opened) {
        return Ok(Tried::Stopped(format!("its open was told {}", opened.status)));
    }
    let record = format!("{ENTRY}('{id}')");
    let body =
        format!(r#"{{"moves":[{{"record":"{record}","action":"amend","input":{{}},"at_ms":0}}],"run_for_ms":0}}"#);
    let Some(answer) = simulated(run, person, ledger, &body)? else {
        return Ok(Tried::Stopped("its simulation was told no end".to_owned()));
    };
    let whole = a_forecast(run, &answer, &record)?;
    let forecast = first_run(&whole);
    // The person may read no entry: the answer names neither the record nor its field (S-READ-01).
    if record_in(forecast, &record).is_some() || text_of(&answer).contains("\"edits\"") {
        return Err(failed(
            run,
            format!(
                "the forecast of {record}'s amend, whose caller may read no entry, holds the entry: S-READ-10, an \
                 answer holds only what the read authorizer mints for its caller ({})",
                text_of(&answer)
            ),
        ));
    }
    let outcomes = asked_outcomes(forecast);
    let [outcome] = outcomes.as_slice() else {
        return Err(failed(
            run,
            format!(
                "the forecast of {record}'s one amend names {} outcomes of it: S-READ-10 ({})",
                outcomes.len(),
                text_of(&answer)
            ),
        ));
    };
    let Some(real) = moved(
        run,
        person,
        ledger,
        (ENTRY, id, "amend"),
        ("{}", &format!("{id}-amend")),
    )?
    else {
        return Ok(Tried::Stopped("its real amend was told no end".to_owned()));
    };
    same_end(run, (&record, "amend", 0), outcome, &real)?;
    Ok(Tried::Judged)
}

/// The pager's fresh page: its ask simulated with its destination's replies stated. The forecast must show the module
/// ran, as serving runs it on what admission compiled of it, and its answer ended the page.
fn page_try(run: &mut Run, person: &Person, pager: Installed, id: &str) -> Result<Tried, Failure> {
    let record = format!("{PAGE}('{id}')");
    let ask = format!(r#"{{"record":"{record}","action":"ask","input":{{"path":"pages/{id}"}},"at_ms":0}}"#);
    let body = format!(r#"{{"moves":[{ask}],"run_for_ms":0,"replies":{PAGE_REPLIES}}}"#);
    let Some(answer) = simulated(run, person, pager, &body)? else {
        return Ok(Tried::Stopped("its simulation was told no end".to_owned()));
    };
    let whole = a_forecast(run, &answer, &record)?;
    let forecast = first_run(&whole);
    let fields = record_in(forecast, &record).and_then(|said| member(said, "fields"));
    let said = |field: &str| fields.and_then(|fields| member(fields, field)).map(text_json);
    if said("phase").as_deref() != Some("Answered") || said("status").as_deref() != Some(PAGE_ANSWER) {
        return Err(failed(
            run,
            format!(
                "a simulation of {record}'s ask, whose module's destination is stated to answer {PAGE_ANSWER} last,                  forecast the page holding {fields:?}: S-READ-10, a module runs in a simulation as serving runs it, on                  what admission compiled of it ({})",
                text_of(&answer)
            ),
        ));
    }
    Ok(Tried::Judged)
}

/// A fresh tower founded, its bells hung and each armed a second apart, simulated past their toll. The forecast must
/// show every bell rung once: each arming is its own bell's, beside its siblings' of the same timer.
fn bells_try(run: &mut Run, person: &Person, belfry: Installed, id: &str) -> Result<Tried, Failure> {
    let tower = format!("{TOWER}('{id}')");
    let mut moves = vec![
        format!(r#"{{"record":"{tower}","action":"found","input":{{}},"at_ms":0}}"#),
        format!(r#"{{"record":"{tower}","action":"hang","input":{{}},"at_ms":1}}"#),
    ];
    let bells: Vec<String> = BELLS.iter().map(|bell| format!("{BELL}('{id}.{bell}')")).collect();
    for (at, bell) in (1u64..).zip(&bells) {
        let at_ms = at * BELLS_APART_MS;
        moves.push(format!(
            r#"{{"record":"{bell}","action":"arm","input":{{}},"at_ms":{at_ms}}}"#
        ));
    }
    let body = format!(r#"{{"moves":[{}],"run_for_ms":{BELLS_RUN_FOR_MS}}}"#, moves.join(","));
    let Some(answer) = simulated(run, person, belfry, &body)? else {
        return Ok(Tried::Stopped("its simulation was told no end".to_owned()));
    };
    let whole = a_forecast(run, &answer, &tower)?;
    let forecast = first_run(&whole);
    let held: Vec<(String, Option<String>, Option<String>)> = bells
        .iter()
        .map(|bell| {
            let fields = record_in(forecast, bell).and_then(|said| member(said, "fields"));
            let said = |field: &str| fields.and_then(|fields| member(fields, field)).map(text_json);
            (bell.clone(), said("status"), said("rings"))
        })
        .collect();
    if held
        .iter()
        .any(|(_, status, rings)| status.as_deref() != Some("Rung") || rings.as_deref() != Some("1"))
    {
        return Err(failed(
            run,
            format!(
                "a simulation of {tower}'s four bells, each armed toll a second apart and run {BELLS_RUN_FOR_MS} ms, \
                 forecast them holding (bell, status, rings) {held:?}: S-WORK-01, a timer fires on the record that \
                 armed it, beside a sibling's of the same name ({})",
                text_of(&answer)
            ),
        ));
    }
    Ok(Tried::Judged)
}

/// Step 5: a bump with a drawn amount, simulated for `SEEDS` twice. Each answer holds a run per seed in the order
/// asked, each drawn amount within `DRAWN`, and the two answers agree run for run on the draw and the trace.
fn many_seeds(run: &mut Run, person: &Person, counter: Installed, record: &str) -> Result<Tried, Failure> {
    let (lo, hi) = DRAWN;
    let seeds: Vec<String> = SEEDS.iter().map(u64::to_string).collect();
    let drawn = format!(r#"{{"amount":{{"draw":{{"int":[{lo},{hi}]}}}}}}"#);
    let one = format!(r#"{{"record":"{record}","action":"bump","input":{drawn},"at_ms":0}}"#);
    let body = format!(r#"{{"moves":[{one}],"seeds":[{}]}}"#, seeds.join(","));
    let mut answers = vec![];
    for _ in 0..2 {
        let Some(answer) = simulated(run, person, counter, &body)? else {
            return Ok(Tried::Stopped("its many-seed simulation was told no end".to_owned()));
        };
        let forecast = a_forecast(run, &answer, record)?;
        let runs: Vec<(String, String, String)> = match member(&forecast, "runs") {
            Some(Json::Array(runs)) => runs.iter().map(drawn_run).collect(),
            _ => vec![],
        };
        let in_order = runs.iter().map(|(seed, _, _)| seed.clone()).eq(seeds.iter().cloned());
        let within = runs
            .iter()
            .all(|(_, amount, _)| amount.parse::<u64>().is_ok_and(|amount| (lo..=hi).contains(&amount)));
        if !in_order || !within {
            return Err(failed(
                run,
                format!(
                    "a simulation of {record}'s bump with an amount drawn from {lo} to {hi}, for seeds {seeds:?}, was \
                     answered runs (seed, amount, trace) {runs:?}: S-READ-10, one run per seed in the order asked, \
                     each draw within its ends ({})",
                    text_of(&answer)
                ),
            ));
        }
        answers.push(runs);
    }
    if answers[0] != answers[1] {
        return Err(failed(
            run,
            format!(
                "the same many-seed simulation of {record}, asked twice of the same snapshot, was answered runs \
                 (seed, amount, trace) {:?} and then {:?}: S-READ-10, a seed always gives the same run",
                answers[0], answers[1]
            ),
        ));
    }
    Ok(Tried::Judged)
}

/// One run of a forecast as (seed, the drawn amount of its asked move, its trace hash), each as text, empty if absent.
fn drawn_run(one: &Json) -> (String, String, String) {
    let text = |json: Option<&Json>| json.map(text_json).unwrap_or_default();
    let amount = asked_outcomes(one)
        .first()
        .and_then(|outcome| {
            member(outcome, "input")
                .and_then(|input| member(input, "amount"))
                .map(text_json)
        })
        .unwrap_or_default();
    (text(member(one, "seed")), amount, text(member(one, "trace_hash")))
}

/// A forecast's first run, which is its only one when no seeds were asked; null when it holds none.
fn first_run(forecast: &Json) -> &Json {
    match member(forecast, "runs") {
        Some(Json::Array(runs)) => runs.first().unwrap_or(&Json::Null),
        _ => &Json::Null,
    }
}

/// The simulation's answer read as a forecast: 200, `"code": "forecast"`, its JSON whole.
fn a_forecast(run: &Run, answer: &ApiAnswer, record: &str) -> Result<Json, Failure> {
    let forecast = parse(&answer.body).filter(|json| member(json, "code") == Some(&Json::Text("forecast".to_owned())));
    match forecast {
        Some(json) if front::done(answer) => Ok(json),
        Some(_) | None => Err(failed(
            run,
            format!(
                "a simulation of {record}'s own moves by its caller was answered {} {}, not a forecast: S-READ-10",
                answer.status,
                text_of(answer)
            ),
        )),
    }
}

/// That a real move ended as the forecast said it would: applied as a 200, or refused with the forecast's status and
/// code.
fn same_end(
    run: &Run,
    (record, action, at): (&str, &str, usize),
    outcome: &Json,
    real: &ApiAnswer,
) -> Result<(), Failure> {
    let applied = member(outcome, "applied") == Some(&Json::Bool(true));
    let refused = member(outcome, "refused");
    let status = refused.and_then(|said| member(said, "status")).map(text_json);
    let code = refused.and_then(|said| member(said, "code"));
    let agrees = if front::done(real) {
        applied && refused.is_none()
    } else {
        !applied
            && status.as_deref() == Some(real.status.to_string().as_str())
            && code == front::said(real, "code").map(Json::Text).as_ref()
    };
    if agrees {
        return Ok(());
    }
    Err(failed(
        run,
        format!(
            "the forecast said {record}'s {action} {at} would end {}, and made for real it was answered {} {}: \
             S-READ-10, a simulation's outcomes are what its caller would hear",
            text_json(outcome),
            real.status,
            text_of(real)
        ),
    ))
}

/// A run's outcomes of the moves its caller asked, in their order.
fn asked_outcomes(forecast: &Json) -> Vec<Json> {
    let Some(Json::Array(outcomes)) = member(forecast, "outcomes") else {
        return vec![];
    };
    outcomes
        .iter()
        .filter(|outcome| member(outcome, "asked") == Some(&Json::Bool(true)))
        .cloned()
        .collect()
}

/// A run's end of this record, as `{"record": ..., "fields": ...}`.
fn record_in<'a>(forecast: &'a Json, record: &str) -> Option<&'a Json> {
    let Some(Json::Array(records)) = member(forecast, "records") else {
        return None;
    };
    records
        .iter()
        .find(|said| member(said, "record") == Some(&Json::Text(record.to_owned())))
}

/// A record's fields without the stamps of its commits' times, `created` and `updated`.
fn without_stamps(fields: &Json) -> Json {
    match fields {
        Json::Object(fields) => Json::Object(
            fields
                .iter()
                .filter(|(name, _)| name != "created" && name != "updated")
                .cloned()
                .collect(),
        ),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => fields.clone(),
    }
}

fn member<'a>(json: &'a Json, key: &str) -> Option<&'a Json> {
    let Json::Object(fields) = json else {
        return None;
    };
    fields.iter().find(|(name, _)| name == key).map(|(_, value)| value)
}

fn text_json(json: &Json) -> String {
    match json {
        Json::Number(number) => number.to_decimal(),
        Json::Text(text) => text.clone(),
        Json::Null | Json::Bool(_) | Json::Array(_) | Json::Object(_) => format!("{json:?}"),
    }
}

fn text_of(answer: &ApiAnswer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// A real move of one record by the person through the front, with this input, under this key: the first end it was
/// told.
fn moved(
    run: &mut Run,
    person: &Person,
    app: Installed,
    (set, id, action): (&str, &str, &str),
    (input, key): (&str, &str),
) -> Result<Option<ApiAnswer>, Failure> {
    let path = apps::move_path(&app.app(), set, id, action);
    let actor = app.place.record(set, id);
    to_an_end(run, person, (&path, key, Some(&actor)), input)
}

/// A simulation asked of the app by the person: the first end it was told. It changes nothing, so it carries no key.
fn simulated(run: &mut Run, person: &Person, app: Installed, body: &str) -> Result<Option<ApiAnswer>, Failure> {
    let path = format!("/apps/{}/simulations", app.app());
    to_an_end(run, person, (&path, "", None), body)
}

/// A single read of one record by the person: the position its log stands at and its fields, or none if no try was
/// told an end. A read the policy refuses has no fields.
fn read(
    run: &mut Run,
    person: &Person,
    app: Installed,
    (set, id): (&str, &str),
) -> Result<Option<(u64, Option<Json>)>, Failure> {
    let path = format!("/apps/{}/tdata/{set}('{id}')", app.app());
    for at in 0..ASKS {
        if at > 0 {
            pass_a_lease(run)?;
        }
        let (who, path) = (person.clone(), path.clone());
        let signed = move |now_ms: u64| {
            let credential = who.credential(now_ms);
            front::get(&path, Some(&credential))
        };
        let Some(answer) = run.at_a_front(To::Any, None, Box::new(signed))? else {
            continue;
        };
        if !front::done(&answer) {
            continue;
        }
        let Some(position) = front::number(&answer, "position") else {
            continue;
        };
        let fields = parse(&answer.body).and_then(|json| member(&json, "fields").cloned());
        return Ok(Some((position, fields)));
    }
    Ok(None)
}

/// A POST of this body at this path, signed as the person, under this key if it has one, by the client's tries, asked
/// again a lease later while no try was told an end, at most `ASKS` times: the first end it was told.
fn to_an_end(
    run: &mut Run,
    person: &Person,
    (path, key, actor): (&str, &str, Option<&str>),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..ASKS {
        if at > 0 {
            pass_a_lease(run)?;
        }
        let who = person.clone();
        let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
        let signed = move |now_ms: u64| {
            let credential = who.credential(now_ms);
            front::post(&path, &key, Some(&credential), &body)
        };
        let answer = run.at_a_front(To::Any, actor, Box::new(signed))?;
        // A 503 is a fault to ask through, but for a module that did not load: the same request is answered the same
        // until the app is admitted again, so that is its end.
        let an_end = |answer: &ApiAnswer| {
            let unloaded = front::said(answer, "code").as_deref() == Some("modules_not_loaded");
            (unloaded || !front::unavailable(answer)) && !front::under_way(answer)
        };
        if let Some(answer) = answer.filter(an_end) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

fn pass_a_lease(run: &mut Run) -> Result<(), Failure> {
    let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
    run.sim.pass(lease_ms, &every, &mut run.judge)
}

fn nothing_tested(run: &Run, why_not: &[String]) -> Failure {
    failed(
        run,
        format!(
            "nothing tested: in {TRIES} tries no counter, or no entry, came through the faults ({})",
            why_not.join("; ")
        ),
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
