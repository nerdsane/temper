//! A caller the policy refuses, asking about a move whose input is bad, is told its input is bad and nothing of the
//! record (S-POLICY-06: a refusal carries only what its caller may read; Sesh, decision 99; models/policy-first's
//! `BadInput`, told before the policy with a position only a caller who may read hears). A move's input is checked
//! against its action's closed schema before the policy is asked, which reads nothing of any record, so what could say
//! something of one is the position beside the refusal: how far its record's log has come, which says that it has one.
//!
//! The run's first tenant with a pager (apps/pager.qnt) has its person ask one page, with the seed's faults on, so that
//! page's actor has a log. Then its person, whom the policy lets read a page and make every move of it, and an agent
//! acting for that person, whom it permits nothing, each ask `POST /api/authorize` about `took`, which only a module's
//! answer makes and which takes a number: of that page with no input and with a text for the number, of a page nobody
//! asked with no input, and of that page with a number, each in a request of its own. What it holds the answers to:
//! - the agent, with a good input, is refused by the policy, so it is a caller the policy refuses;
//! - each bad input is refused as a bad input, whoever asks;
//! - the person is told a position beside the refusal about the page that is there, so there was one to say;
//! - the agent is told none, and what it is told of the page that is there is, but for the page's id, byte for byte what
//!   it is told of the one that is not.
//!
//! Each request is sent again while it is told 503 or nothing, `ATTEMPTS` times under the seed's faults and, if none of
//! those ended it, `ATTEMPTS` more once they stop. An authorize told 200 with a move's decision unknown breaks the run:
//! one whose record's actor was never heard is unavailable (S-READ-02, `front::undecided`).
//!
//! It claims nothing (docs/DST-CLAIMS.md): it was written over code that already answers so, and S-POLICY-06's route is
//! qa, so no scenario counts for it.

use temper_api::ApiAnswer;
use temper_sim::Failure;

use crate::client::To;
use crate::suite::apps::{Place, move_path};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_refused_caller_s_bad_input_says_no_position",
    run: a_refused_caller_s_bad_input_says_no_position,
}];

/// The record type the asks are about, and the move of it they ask about.
const PAGE: &str = "Page";
const TOOK: &str = "took";
/// The program the person gives the agent that acts for them.
const PROGRAM: &str = "bad-input-helper";
/// The inputs asked: none, a text where the move takes a number, and a number.
const NONE: &str = "{}";
const TEXT: &str = r#"{"answer":"two hundred"}"#;
const NUMBER: &str = r#"{"answer":200}"#;
/// What an authorize's answer says where it says no position.
const NO_POSITION: &str = r#""position":null"#;
/// How many times a request is sent under the faults, and how many more once they stop.
const ATTEMPTS: usize = 8;

pub fn a_refused_caller_s_bad_input_says_no_position(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = told_nothing_of_the_page(&mut run).err();
    run.ended(judged)
}

/// Who asks: the tenant's person, as its issuer signs them in, or the program they gave their credential to.
struct Caller {
    issuer: Issuer,
    subject: String,
    program: Option<&'static str>,
}

fn told_nothing_of_the_page(run: &mut Run) -> Result<(), Failure> {
    let place = run.places.iter().find_map(|tenant| tenant.pager);
    let Some((app, made)) = place.and_then(|place| app_at(run, place)) else {
        return Err(failed(
            run,
            "nothing tested: no tenant has the pager installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let caller = |program| Caller {
        issuer: made.issuer.clone(),
        subject: person_of(0, &made.tenant),
        program,
    };
    let (person, agent) = (caller(None), caller(Some(PROGRAM)));
    // The two ids are as long as each other, so an answer's length says nothing of which it is about.
    let (there, absent) = (format!("bi-{seed}-there"), format!("bi-{seed}-never"));
    let mut quiet = false;

    let ask = move_path(&app, PAGE, &there, "ask");
    let asked = until_ended(run, &mut quiet, &person, (&ask, &there), r#"{"path":"bad-input"}"#)?;
    if !asked.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "nothing tested: the tenant's person asking the page {there} was told {}",
                said(asked.as_ref())
            ),
        ));
    }

    let moves = [(&there, NONE), (&there, TEXT), (&absent, NONE), (&there, NUMBER)];
    let mut told = Vec::new();
    for (who, caller) in [("the person", &person), ("the agent", &agent)] {
        let mut answers = Vec::new();
        for (id, input) in moves {
            let body = format!(
                r#"{{"app":"{app}","moves":[{{"set":"{PAGE}","id":"{id}","action":"{TOOK}","input":{input}}}]}}"#
            );
            let answer = until_ended(run, &mut quiet, caller, ("/api/authorize", ""), &body)?;
            let whole = said(answer.as_ref());
            eprintln!("note: {who}, of {id} with {input}, was told {whole}");
            if !answer
                .as_ref()
                .is_some_and(|answer| front::done(answer) && ended(answer))
            {
                return Err(failed(
                    run,
                    format!("{who}'s authorize of {TOOK} of the page {id} was told {whole}, not a decision"),
                ));
            }
            let bad = whole.contains(r#""allowed":false"#) && whole.contains(r#""code":"bad_input""#);
            if input != NUMBER && !bad {
                return Err(failed(
                    run,
                    format!(
                        "{who}, asking about {TOOK} of the page {id} with the input {input}, was told {whole}, not \
                         that its input is bad"
                    ),
                ));
            }
            answers.push(whole);
        }
        told.push(answers);
    }
    let [persons, agents] = told.as_slice() else {
        return Err(failed(run, "nothing tested: two callers did not ask".to_owned()));
    };
    let ([of_there, _, _, _], [agent_there, agent_text, agent_absent, agent_good]) =
        (persons.as_slice(), agents.as_slice())
    else {
        return Err(failed(run, "nothing tested: four moves were not answered".to_owned()));
    };
    if !agent_good.contains(r#""code":"not_allowed""#) {
        return Err(failed(
            run,
            format!(
                "nothing tested: the agent, asking about {TOOK} of the page {there} with a good input, was told \
                 {agent_good}, where the policy permits an agent nothing"
            ),
        ));
    }
    if of_there.contains(NO_POSITION) {
        return Err(failed(
            run,
            format!(
                "the person, who may read the page {there}, was told no position of its log beside their bad input: \
                 {of_there}"
            ),
        ));
    }
    if let Some(answer) = [agent_there, agent_text, agent_absent]
        .into_iter()
        .find(|answer| !answer.contains(NO_POSITION))
    {
        return Err(failed(
            run,
            format!(
                "the agent, whom the policy permits neither {TOOK} nor a read of a page, was told how far a page's log \
                 has come beside its bad input: {answer} (S-POLICY-06: a refusal carries only what its caller may read)"
            ),
        ));
    }
    if agent_there.replace(there.as_str(), &absent) != *agent_absent {
        return Err(failed(
            run,
            format!(
                "the agent was told {agent_there} of the page that is there and {agent_absent} of the one that is \
                 not: but for the id, its bad input should be told it in the same words"
            ),
        ));
    }
    Ok(())
}

/// A request sent until it is ended: `ATTEMPTS` times under the faults, and, if none of those ended it, `ATTEMPTS` more
/// once they stop: its last answer.
fn until_ended(
    run: &mut Run,
    quiet: &mut bool,
    by: &Caller,
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = None;
    for attempt in 0..2 * ATTEMPTS {
        if attempt >= ATTEMPTS && !*quiet {
            run.sim.quiet(&mut run.judge)?;
            run.drain()?;
            *quiet = true;
        }
        let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
        let (issuer, subject, program) = (by.issuer.clone(), by.subject.clone(), by.program);
        let request = Box::new(move |now_ms: u64| {
            let claims = Claims::of(AUDIENCE, &subject, now_ms);
            let claims = match program {
                Some(program) => claims.by_program(program),
                None => claims,
            };
            front::post(&path, &key, Some(&issuer.signed(&claims)), &body)
        });
        last = run.at_a_front(To::Any, None, request)?;
        if last.as_ref().is_some_and(front::undecided) {
            return Err(failed(
                run,
                format!(
                    "an authorize was told {}, a move of it decided at no position",
                    said(last.as_ref())
                ),
            ));
        }
        if last.as_ref().is_some_and(ended) {
            break;
        }
    }
    Ok(last)
}

/// Whether an answer ends its request: a 503 does not. An authorize told 200 with a move unknown never gets here: it
/// breaks the run (`front::undecided`).
fn ended(answer: &ApiAnswer) -> bool {
    !front::unavailable(answer)
}

/// The app's id and its tenant, as the front made them.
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
