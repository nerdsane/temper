//! An authorize's answers are each the single decision of its move, and it asks each record's actor once, however many
//! of its moves it asks about (S-READ-02, task t-v2-perf-authorize-one-turn). UniKon asks `POST /api/authorize` with every move of a record at once, 33 for Seed's
//! Session, and the route asked the record's actor one ask a move, one after the other, each a whole turn of that actor:
//! its log read whole and converted, then one decision. One turn of each actor can decide every move asked of it.
//!
//! The run installs the counter as `turns` (`apps::counter`, whose policy permits a tenant's person `start`, `bump` and
//! `stop`; the storm's own counter already holds the name `counter`) in the first tenant through the front with the
//! seed's faults held, and the faults then begin. The tenant's person starts two counters, `R1` and `R2`, and stops
//! `R2`, so each record's actor has a log, as Seed's Session has: `R1` counts, and `R2` is stopped, which refuses every
//! move (`bump` and `stop` move only a counting counter, and `start` only a record not there yet). Then, under the
//! person's own credential, with no write in between, it asks the front `POST /api/authorize` about each move of
//! [`MANY`] alone, and once about all of them in one request: seven moves on the two records, interleaved, three allowed
//! alone and four refused, `bump` asked twice of each record. `R1`'s `stop` comes before its second `bump`: alone that
//! `bump` is allowed, and decided on a log where the `stop` had applied it would be refused, so a request whose moves
//! were decided one on another's outcome answers otherwise than its moves alone. Each try of each request carries a traceparent of its own,
//! drawn from the seed and the try's number, so the request's span and the asks its shell made inside it are found among
//! what the nodes said: the `request` line of that trace told 200, and each `actor.ask` or `read` line whose parent is
//! that request's span and whose app is the counter's, by the actor the node handed it to. What it holds the run to:
//! - each of the seven answers, in the request's order, is byte for byte the answer the request about that move alone
//!   was told, at the same logs: a batch's offered moves match single decisions (S-READ-02);
//! - the seven-move request asked each record's actor as many times as a request about one move of `R1` asked `R1`'s:
//!   the asks of a record's actor do not grow with the moves asked of it. This is a guard of an authorize's cost, which no
//!   SPEC entry holds yet (S-READ-11, with Rita), so S-READ-02 is all it claims.
//!
//! Each request is sent again while it is told 503 or nothing, under the seed's faults, and, if none of those ended it,
//! again once the faults stop, as a_pass_acts_only_in_its_app does. An authorize told 200 with any answer's decision
//! unknown breaks the run: one whose record's actor was never heard is unavailable (S-READ-02, `front::undecided`).
//!
//! check = "an_authorize_asks_a_record_once"
//! covers = ["S-READ-02"]
//! route = "dst"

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

mod undecided;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "an_authorize_asks_a_record_once",
        run: an_authorize_asks_a_record_once,
    },
    Entry {
        name: "an_authorize_that_decided_nothing_is_unavailable",
        run: undecided::an_authorize_that_decided_nothing_is_unavailable,
    },
];

/// The record type the asks are about.
const RECORD: &str = "Counter";
/// Each move's input.
const START: &str = r#"{"from_count":0}"#;
const BUMP: &str = r#"{"amount":1}"#;
const STOP: &str = "{}";
/// The moves the many-move request asks about, in order, each of a record by its number (0 is `R1`, counting; 1 is
/// `R2`, stopped) with its input. Alone, `R1`'s two `bump`s and its `stop` are allowed, and `R1`'s `start` and every move
/// of `R2` refused; `R1`'s second `bump` comes after its `stop`, which would refuse it had the `stop` applied.
const MANY: [(usize, &str, &str); 7] = [
    (0, "bump", BUMP),
    (1, "bump", BUMP),
    (0, "stop", STOP),
    (1, "stop", STOP),
    (0, "bump", BUMP),
    (0, "start", START),
    (1, "bump", BUMP),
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
    let records = [format!("r1-{seed}"), format!("r2-{seed}")];
    let [first, second] = &records;
    for (record, action, input) in [
        (first, "start", START),
        (second, "start", START),
        (second, "stop", STOP),
    ] {
        let path = move_path(&app, RECORD, record, action);
        let key = format!("{action}-{record}");
        let answer = ended(run, &mut asking, (&person, Ends::Answered), (&path, &key), input)?;
        if !answer.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "the tenant's person moving the counter {record} {action} was told {}, where it should be done",
                    said(answer.as_ref())
                ),
            ));
        }
    }

    let counter = (&person, app.as_str(), format!("{:032x}", place.app));
    let named = |(record, action, input): &(usize, &'static str, &'static str)| {
        (records.get(*record).cloned().unwrap_or_default(), *action, *input)
    };
    let mut alone: Vec<&(usize, &str, &str)> = Vec::new();
    for asked in &MANY {
        if !alone.iter().any(|one| (one.0, one.1) == (asked.0, asked.1)) {
            alone.push(asked);
        }
    }
    let mut one: BTreeMap<(usize, &str), Told> = BTreeMap::new();
    for asked in alone {
        let told = authorized(run, &mut asking, (counter.0, counter.1, &counter.2), &[named(asked)])?;
        one.insert((asked.0, asked.1), told);
    }
    let every: Vec<(String, &str, &str)> = MANY.iter().map(named).collect();
    let many = authorized(run, &mut asking, (counter.0, counter.1, &counter.2), &every)?;

    if many.answers.len() != MANY.len() {
        return Err(failed(
            run,
            format!(
                "an authorize of {} moves was told {} answers: {:?}",
                MANY.len(),
                many.answers.len(),
                many.answers
            ),
        ));
    }
    for (at, ((record, action, _), answer)) in every.iter().zip(&many.answers).enumerate() {
        let alone = MANY
            .get(at)
            .and_then(|(number, action, _)| one.get(&(*number, *action)))
            .and_then(|told| told.answers.first());
        if alone != Some(answer) {
            return Err(failed(
                run,
                format!(
                    "an authorize of {} moves answered its move {at} ({record} {action}) {answer}, where the authorize \
                     of that move alone, at the same log, answered {alone:?}",
                    MANY.len()
                ),
            ));
        }
    }
    for (at, ((record, action, _), answer)) in every.iter().zip(&many.answers).enumerate() {
        eprintln!("note: move {at}, {record} {action}, alone and in the batch: {answer}");
    }
    let actors = records.clone().map(|record| place.record(RECORD, &record));
    let [first_actor, _] = &actors;
    let Some(single) = one
        .get(&(0, "bump"))
        .and_then(|told| told.asks.get(first_actor).copied())
    else {
        return Err(failed(
            run,
            format!(
                "nothing tested: the authorize of {first} bump alone has no ask of {first_actor} under its request's \
                 span, where it asked {:?}",
                one.get(&(0, "bump")).map(|told| &told.asks)
            ),
        ));
    };
    let grown: Vec<String> = records
        .iter()
        .zip(&actors)
        .filter_map(|(record, actor)| {
            let asked = many.asks.get(actor).copied().unwrap_or_default();
            (asked != single).then(|| format!("{record}'s actor {asked} times"))
        })
        .collect();
    if !grown.is_empty() {
        let app_of = place.actor("");
        let short = |asks: &BTreeMap<String, usize>| {
            let each: Vec<String> = asks
                .iter()
                .map(|(actor, asked)| format!("{} {asked}", actor.strip_prefix(&app_of).unwrap_or(actor)))
                .collect();
            each.join(", ")
        };
        let each: Vec<String> = one
            .iter()
            .map(|((record, action), told)| {
                let record = records.get(*record).map_or("?", String::as_str);
                format!("{record} {action}: {}", short(&told.asks))
            })
            .collect();
        return Err(failed(
            run,
            format!(
                "an authorize of {} moves on two records, interleaved, asked {}, where an authorize of one move of \
                 {first} asked its actor {single} (asks by actor: {}; each move alone: {}): the turns of a record's \
                 actor grow with the moves asked of it",
                MANY.len(),
                grown.join(" and "),
                short(&many.asks),
                each.join("; ")
            ),
        ));
    }
    Ok(())
}

/// What an authorize was told, once every answer of it was known: each answer's object as the body wrote it, and how many
/// asks its shell made under its request's span of each of the counter's actors, by the actor's name, `?` for an ask no
/// node handed to an actor.
struct Told {
    answers: Vec<String>,
    asks: BTreeMap<String, usize>,
}

/// `POST /api/authorize` about these moves, each a record's id, an action and its input, under the person's credential,
/// sent until it is told 200 with every answer known: what it was told, and the asks of the counter's actors its answered
/// try made.
fn authorized(
    run: &mut Run,
    asking: &mut Asking,
    (person, app, counter): (&Signer, &str, &str),
    moves: &[(String, &str, &str)],
) -> Result<Told, Failure> {
    let asked: Vec<String> = moves
        .iter()
        .map(|(record, action, input)| {
            format!(r#"{{"set":"{RECORD}","id":"{record}","action":"{action}","input":{input}}}"#)
        })
        .collect();
    let body = format!(r#"{{"app":"{app}","moves":[{}]}}"#, asked.join(","));
    let named: Vec<String> = moves
        .iter()
        .map(|(record, action, _)| format!("{record} {action}"))
        .collect();
    let answer = ended(run, asking, (person, Ends::Known), ("/api/authorize", ""), &body)?;
    let answers = match answer.as_ref() {
        Some(answer) if front::done(answer) && Ends::Known.by(answer) => answers_of(answer),
        _ => None,
    };
    let Some(answers) = answers else {
        return Err(failed(
            run,
            format!(
                "an authorize of {named:?} was told {}, where it should be done with every answer known",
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
    let lines: Vec<(u64, Line<'_>)> = run
        .sim
        .node_said()
        .iter()
        .filter_map(|(node, whole)| line_of(whole).map(|line| (*node, line)))
        .filter(|(_, line)| line.fields.get("trace_id").copied() == Some(trace.as_str()))
        .collect();
    let requests: Vec<&str> = lines
        .iter()
        .filter(|(_, line)| line.what == "request" && line.fields.get("http.status_code").copied() == Some("200"))
        .filter_map(|(_, line)| line.fields.get("span_id").copied())
        .collect();
    let [request] = requests.as_slice() else {
        return Err(failed(
            run,
            format!(
                "nothing tested: an authorize of {named:?} answered in the trace {trace} has {} request lines told \
                 200, not one",
                requests.len()
            ),
        ));
    };
    let mut asks = BTreeMap::new();
    for (node, line) in &lines {
        let of_the_request = ASKS.contains(&line.what)
            && line.fields.get("parent_span_id").copied() == Some(*request)
            && line.fields.get("app_id").copied() == Some(counter);
        if of_the_request {
            let span = line.fields.get("span_id").copied().unwrap_or_default();
            let actor = run.sim.asked_of(*node, span).unwrap_or("?").to_owned();
            *asks.entry(actor).or_insert(0_usize) += 1;
        }
    }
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
        !front::unavailable(answer) && (self == Self::Answered || !front::undecided(answer))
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
