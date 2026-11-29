//! An authorize asks each record's actor once, however many of its moves it asks about (task
//! t-v2-perf-authorize-one-turn). UniKon asks `POST /api/authorize` with every move of a record at once, 33 for Seed's
//! Session, and the route asked the record's actor one ask a move, one after the other, each a whole turn of that actor:
//! its log read whole and converted, then one decision. One turn of the actor can decide every move asked of it.
//!
//! The run installs the counter as `turns` (`apps::counter`, whose policy permits a tenant's person `start`, `bump` and
//! `stop`; the storm's own counter already holds the name `counter`) in the first tenant through the front with the
//! seed's faults held, and the faults then begin. The tenant's person starts a counter `R`, so its actor has a log, as
//! Seed's Session has. Then, under the person's own credential, it asks the
//! front `POST /api/authorize` about one move of `R` at a time (`start`, `bump`, `stop`), and once about six moves of `R`
//! in one request (`start`, `bump`, `stop`, `start`, `bump`, `stop`). Each try of each request carries a traceparent of
//! its own, drawn from the seed and the try's number, so the request's span and the asks its shell made inside it are
//! found among what the nodes said: the `request` line of that trace told 200, and each `actor.ask` or `read` line whose
//! parent is that request's span and whose app is the counter's. What it holds the run to:
//! - each of the six answers is byte for byte the answer the one-move request about that action was told;
//! - the six-move request asked the counter's actors as many times as the one-move request about `start` did: the asks of
//!   one record's actor do not grow with the moves asked of it.
//!
//! Each request is sent again while it is told 503 or nothing, or while any of its answers says its actor's decision is
//! unknown, under the seed's faults, and, if none of those ended it, again once the faults stop, as
//! a_pass_acts_only_in_its_app does. A request answered with an unknown decision is never counted: it is asked again.
//!
//! It claims nothing: it guards the cost of an authorize, which no SPEC entry routed `dst` promises (docs/DST-CLAIMS.md).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use temper_api::ApiAnswer;
use temper_ir::hash::sha256;
use temper_sim::Failure;

use crate::client::To;
use crate::suite::apps::{self, Place, move_path};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "an_authorize_asks_a_record_once",
    run: an_authorize_asks_a_record_once,
}];

/// The record the asks are about.
const RECORD: &str = "Counter";
/// The moves the many-move request asks about, in order, each with its input: every move the counter's policy permits,
/// twice.
const MANY: [(&str, &str); 6] = [
    ("start", r#"{"from_count":0}"#),
    ("bump", r#"{"amount":1}"#),
    ("stop", "{}"),
    ("start", r#"{"from_count":0}"#),
    ("bump", r#"{"amount":1}"#),
    ("stop", "{}"),
];
/// The views a span of a request's ask of an actor is told as: a read of a record or a list, or any other ask.
const ASKS: [&str; 2] = ["actor.ask", "read"];
/// How many times a request is sent while it is not ended, under the faults and again once quiet.
const ATTEMPTS: usize = 8;

pub fn an_authorize_asks_a_record_once(seed: u64) -> Ending {
    let mut run = match apps::counter()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|counter| Run::start_set_up_before_the_faults(seed, vec![("turns", counter)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = asked_once(&mut run);
    run.ended(judged.err())
}

fn asked_once(run: &mut Run) -> Result<(), Failure> {
    let place = run.more.first().copied().flatten();
    let Some((place, app, made)) = place.and_then(|place| app_at(run, place).map(|(app, made)| (place, app, made)))
    else {
        return Err(failed(
            run,
            "nothing tested: the first tenant does not have the counter installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let person = Signer {
        issuer: made.issuer.clone(),
        subject: person_of(0, &made.tenant),
    };
    let mut asking = Asking {
        quiet: false,
        tries: Rc::new(Cell::new(0)),
        last: Rc::new(RefCell::new(None)),
    };
    let record = format!("r-{seed}");

    let started = move_path(&app, RECORD, &record, "start");
    let answer = ended(
        run,
        &mut asking,
        (&person, Ends::Answered),
        (&started, &format!("start-{seed}")),
        r#"{"from_count":0}"#,
    )?;
    if !answer.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "the tenant's person starting the counter {record} was told {}, where it should be done",
                said(answer.as_ref())
            ),
        ));
    }

    let counter = format!("{:032x}", place.app);
    let mut one = BTreeMap::new();
    for (action, input) in MANY.iter().take(3) {
        let told = authorized(
            run,
            &mut asking,
            (&person, &app, &counter),
            (&record, &[(*action, *input)]),
        )?;
        one.insert(*action, told);
    }
    let many = authorized(run, &mut asking, (&person, &app, &counter), (&record, &MANY))?;

    if many.answers.len() != MANY.len() {
        return Err(failed(
            run,
            format!(
                "an authorize of {} moves of {record} was told {} answers: {:?}",
                MANY.len(),
                many.answers.len(),
                many.answers
            ),
        ));
    }
    for (at, ((action, _), answer)) in MANY.iter().zip(&many.answers).enumerate() {
        let alone = one.get(action).and_then(|told| told.answers.first());
        if alone != Some(answer) {
            return Err(failed(
                run,
                format!(
                    "an authorize of {} moves of {record} answered its move {at} ({action}) {answer}, where the \
                     authorize of that move alone answered {alone:?}",
                    MANY.len()
                ),
            ));
        }
    }
    let Some(single) = one.get("start") else {
        return Err(failed(run, "nothing tested: no one-move authorize of start".to_owned()));
    };
    if single.asks == 0 {
        return Err(failed(
            run,
            format!(
                "nothing tested: the one-move authorize of start on {record} has no ask of the counter's actors under \
                 its request's span"
            ),
        ));
    }
    if many.asks != single.asks {
        let each: Vec<String> = one
            .iter()
            .map(|(action, told)| format!("{action} {}", told.asks))
            .collect();
        return Err(failed(
            run,
            format!(
                "an authorize of {} moves of the one record {record} asked the counter's actors {} times, where an \
                 authorize of one move of it asked them {} (one move alone: {}): the turns of a record's actor grow \
                 with the moves asked of it",
                MANY.len(),
                many.asks,
                single.asks,
                each.join(", ")
            ),
        ));
    }
    Ok(())
}

/// What an authorize was told, once every answer of it was known: each answer's object as the body wrote it, and how many
/// asks of the counter's actors its shell made under its request's span.
struct Told {
    answers: Vec<String>,
    asks: usize,
}

/// `POST /api/authorize` about these moves of this record, under the person's credential, sent until it is told 200 with
/// every answer known: what it was told, and how many asks of the counter's actors its answered try made.
fn authorized(
    run: &mut Run,
    asking: &mut Asking,
    (person, app, counter): (&Signer, &str, &str),
    (record, moves): (&str, &[(&str, &str)]),
) -> Result<Told, Failure> {
    let asked: Vec<String> = moves
        .iter()
        .map(|(action, input)| format!(r#"{{"set":"{RECORD}","id":"{record}","action":"{action}","input":{input}}}"#))
        .collect();
    let body = format!(r#"{{"app":"{app}","moves":[{}]}}"#, asked.join(","));
    let actions: Vec<&str> = moves.iter().map(|(action, _)| *action).collect();
    let answer = ended(run, asking, (person, Ends::Known), ("/api/authorize", ""), &body)?;
    let answers = match answer.as_ref() {
        Some(answer) if front::done(answer) && Ends::Known.by(answer) => answers_of(answer),
        _ => None,
    };
    let Some(answers) = answers else {
        return Err(failed(
            run,
            format!(
                "an authorize of {actions:?} on {record} was told {}, where it should be done with every answer known",
                said(answer.as_ref())
            ),
        ));
    };
    let Some((trace, _)) = asking.last.borrow().clone() else {
        return Err(failed(
            run,
            "nothing tested: no try of an authorize was made".to_owned(),
        ));
    };
    let lines: Vec<Line<'_>> = run
        .sim
        .node_said()
        .iter()
        .filter_map(|(_, whole)| line_of(whole))
        .filter(|line| line.fields.get("trace_id").copied() == Some(trace.as_str()))
        .collect();
    let requests: Vec<&str> = lines
        .iter()
        .filter(|line| line.what == "request" && line.fields.get("http.status_code").copied() == Some("200"))
        .filter_map(|line| line.fields.get("span_id").copied())
        .collect();
    let [request] = requests.as_slice() else {
        return Err(failed(
            run,
            format!(
                "nothing tested: an authorize of {actions:?} on {record} answered in the trace {trace} has {} request \
                 lines told 200, not one",
                requests.len()
            ),
        ));
    };
    let asks = lines
        .iter()
        .filter(|line| {
            ASKS.contains(&line.what)
                && line.fields.get("parent_span_id").copied() == Some(*request)
                && line.fields.get("app_id").copied() == Some(counter)
        })
        .count();
    Ok(Told { answers, asks })
}

/// The objects of an answer's `answers` array, each as its body wrote it.
fn answers_of(answer: &ApiAnswer) -> Option<Vec<String>> {
    let body = String::from_utf8_lossy(&answer.body);
    let rest = body.get(body.find(r#""answers":["#)?.saturating_add(r#""answers":["#.len())..)?;
    let mut objects = Vec::new();
    let (mut depth, mut quoted, mut escaped, mut from) = (0_usize, false, false, None);
    for (at, letter) in rest.char_indices() {
        if quoted {
            match letter {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => quoted = false,
                _ => {}
            }
            continue;
        }
        match letter {
            '"' => quoted = true,
            '{' => {
                if depth == 0 {
                    from = Some(at);
                }
                depth = depth.saturating_add(1);
            }
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    objects.push(rest.get(from.take()?..=at)?.to_owned());
                }
            }
            ']' if depth == 0 => return Some(objects),
            _ => {}
        }
    }
    None
}

/// The tenant's person, signed in at the site under the tenant's issuer.
struct Signer {
    issuer: Issuer,
    subject: String,
}

/// Where the requests are: under the faults, or once they stopped; how many tries they have made; and the trace of the
/// last try made, with its caller's span.
struct Asking {
    quiet: bool,
    tries: Rc<Cell<u64>>,
    last: Rc<RefCell<Option<(String, String)>>>,
}

/// What ends a request: an answer not 503, and for an authorize one whose every answer is known.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ends {
    Answered,
    Known,
}

impl Ends {
    fn by(self, answer: &ApiAnswer) -> bool {
        !front::unavailable(answer)
            && (self == Self::Answered || !String::from_utf8_lossy(&answer.body).contains(r#""unknown":true"#))
    }
}

/// A request sent while it is not ended, `ATTEMPTS` times under the faults and, if none of those ended it, `ATTEMPTS`
/// times more once the faults stop: its last answer.
fn ended(
    run: &mut Run,
    asking: &mut Asking,
    (by, ends): (&Signer, Ends),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = told(run, asking, (by, ends), (path, key), body)?;
    if !last.as_ref().is_some_and(|answer| ends.by(answer)) && !asking.quiet {
        run.sim.quiet(&mut run.judge)?;
        run.drain()?;
        asking.quiet = true;
        last = told(run, asking, (by, ends), (path, key), body)?;
    }
    Ok(last)
}

/// A request at whichever front its tries reach, sent again, under its key if it has one, while no try is answered or
/// its answer does not end it, at most `ATTEMPTS` times: its last answer. Each try carries a traceparent of its own,
/// drawn from the seed and how many tries the run made before it, and the last one made is kept (`Asking::last`): the
/// try whose answer ends a caller is its last.
fn told(
    run: &mut Run,
    asking: &Asking,
    (by, ends): (&Signer, Ends),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let seed = run.swarm.seed;
    let mut last = None;
    for _ in 0..ATTEMPTS {
        let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
        let (issuer, subject) = (by.issuer.clone(), by.subject.clone());
        let (tries, kept) = (Rc::clone(&asking.tries), Rc::clone(&asking.last));
        let request = Box::new(move |now_ms: u64| {
            let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
            let mut request = front::post(&path, &key, Some(&credential), &body);
            let (trace, parent) = sent_trace(seed, tries.get());
            tries.set(tries.get().saturating_add(1));
            request
                .headers
                .push(("traceparent".to_owned(), format!("00-{trace}-{parent}-01")));
            *kept.borrow_mut() = Some((trace, parent));
            request
        });
        last = run.at_a_front(To::Any, None, request)?;
        if last.as_ref().is_some_and(|answer| ends.by(answer)) {
            break;
        }
    }
    Ok(last)
}

/// The trace a try is sent in: its id and its caller's span, the first and last bytes of a digest of the seed and the
/// try's number, so a seed's run sends the same and no clock or draw inside a step makes it.
fn sent_trace(seed: u64, tried: u64) -> (String, String) {
    let mut named = b"authorize turns of seed ".to_vec();
    named.extend_from_slice(&seed.to_be_bytes());
    named.extend_from_slice(&tried.to_be_bytes());
    let digest = sha256(&named).0;
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    (
        hex(digest.get(..16).unwrap_or_default()),
        hex(digest.get(24..).unwrap_or_default()),
    )
}

/// One span line: its view and its fields by label.
struct Line<'a> {
    what: &'a str,
    fields: BTreeMap<&'a str, &'a str>,
}

/// This line the node said, if it is a request's span or the span of an ask inside one.
fn line_of(whole: &str) -> Option<Line<'_>> {
    let mut words = whole.split(' ');
    let what = words.next().filter(|what| *what == "request" || ASKS.contains(what))?;
    let fields: BTreeMap<&str, &str> = words.filter_map(|word| word.split_once('=')).collect();
    fields.contains_key("trace_id").then_some(Line { what, fields })
}

/// The counter's id, as the API named it, and the made tenant it is in.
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
