//! covers = ["S-WORK-05", "S-COMMIT-03"]
//! route = "dst"
//!
//! One id may name records of several types, each in an actor of its own (decision 164 (s)). Here a runner and a courier
//! share the id `x`, and each sends the desk a message from its first move. Both moves come under one caller's key, which
//! is a key of each actor's own log, and each commit sits at the same place in its log. A message is told apart from any
//! other actor's by its key, so the desk takes each once: two takes, one from each sender and no other, and each
//! sender lands, the seed's faults going on around them. The desk's history and each sender are read as a caller reads
//! them, through the shared client with the faults still on, and asked again while what they are told may change by
//! asking.
use super::running::{Run, STEPS, ask, committed, ended, started_as_a_node_runs, stopped};
use super::table_workload::scripted_on;
use super::texts::MESSENGERS;
use crate::Ending;
use crate::client::{self, Ask, Asks, Way};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::history::{HistoryMove, HistoryOutcome, HistoryRequest};
use temper_kernel::outcome::{ReadOutcome, ReadRequest};
use temper_kernel::served::ServedMachine;
use temper_sim::{Event, Failure, Sim};

const DESK: &str = "d1";
const DESK_ACTOR: &str = "Desk-d1";
/// The id the runner and the courier share.
const SHARED: &str = "x";
/// The one key both first moves come under.
const ONE_KEY: &str = "one-key-for-both";
/// How many times an end read goes to the shared client while what it is told may change by asking again. Each time,
/// the client asks for as long as a node promises its caller.
const TRIES: usize = 4;
/// The most moves one page of the desk's history is asked for: it holds its opening and the takes.
const PAGE: u64 = 16;
/// The most pages of the desk's history read: past them, it holds more than its opening and a take from each sender.
const PAGES: usize = 2;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a script names what its app declares")
}

/// Who reads at the end: a person, whom the app lets read each of its records.
fn reader() -> Principal {
    let person = || OpaqueId::new("reader-1".to_owned());
    Principal::verified(CallerKind::Person, person(), Some(person()))
}

/// How this read ended, asked through the shared client as any caller asks, the seed's schedule and its faults going on.
fn asked(sim: &mut Sim<ServedMachine>, run: &mut Run, actor: &str, body: &[u8]) -> Result<Option<Event>, Failure> {
    let ask = Ask {
        way: Way::Shell,
        is: Asks::of(body),
        actor,
        body,
    };
    Ok(client::ask(sim, run, ask)?.ended)
}

/// How a try ended, in the words of whatever ended it: an answer, or what its caller was told.
fn how_it_ended(ended: Option<&Event>) -> String {
    match ended {
        None => "no end heard".to_owned(),
        Some(Event::Answered { .. }) => "an answer".to_owned(),
        Some(Event::NotAnswered {
            node,
            may_have_run,
            error,
            told,
            ..
        }) => format!("node {node} told {told:?}, {error:?}, may have run: {may_have_run}"),
        Some(other) => format!("{other:?}"),
    }
}

/// The desk's history, each move as it left the desk, page after page, each asked again while it may be served by
/// asking.
fn history_of_the_desk(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<Vec<HistoryMove>, Failure> {
    let mut moves = Vec::new();
    let mut after = None;
    for _ in 0..PAGES {
        let request = HistoryRequest {
            record: name("Desk"),
            id: OpaqueId::new(DESK.to_owned()),
            principal: reader(),
            after,
            most: PAGE,
        };
        let body = request.to_bytes().map_err(|why| {
            stopped(
                sim,
                seed,
                format!("a page of {DESK_ACTOR}'s history has no form: {why:?}"),
            )
        })?;
        let since_ms = sim.world().elapsed_ms();
        let mut told = None;
        let mut last = None;
        for _ in 0..TRIES {
            last = asked(sim, run, DESK_ACTOR, &body)?;
            told = last.as_ref().and_then(Event::history_outcome);
            if told.as_ref().is_some_and(|outcome| !outcome.retryable()) {
                break;
            }
        }
        match told {
            Some(HistoryOutcome::Page(page)) => {
                moves.extend(page.moves);
                match page.next {
                    Some(next) => after = Some(next),
                    None => return Ok(moves),
                }
            }
            other => {
                return Err(stopped(
                    sim,
                    seed,
                    format!(
                        "{DESK_ACTOR}'s history went to the client {TRIES} times under the seed's faults, over {} ms, \
                         and the last it was told is {other:?}, its last try ending in {}",
                        sim.world().elapsed_ms().saturating_sub(since_ms),
                        how_it_ended(last.as_ref())
                    ),
                ));
            }
        }
    }
    Err(stopped(
        sim,
        seed,
        format!(
            "{DESK_ACTOR}'s history runs past {PAGES} pages of {PAGE}: {} moves so far",
            moves.len()
        ),
    ))
}

/// What a sender's record holds now, asked again while it may be read by asking. A read never served is no answer.
fn read_of(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64, record: &str) -> Result<ReadOutcome, Failure> {
    let actor = format!("{record}-{SHARED}");
    let request = ReadRequest {
        record: name(record),
        id: OpaqueId::new(SHARED.to_owned()),
        principal: reader(),
    };
    let body = request
        .to_bytes()
        .map_err(|why| stopped(sim, seed, format!("a read of {actor} has no form: {why:?}")))?;
    let since_ms = sim.world().elapsed_ms();
    let mut last = None;
    for _ in 0..TRIES {
        last = asked(sim, run, &actor, &body)?;
        match last.as_ref().and_then(Event::read_outcome) {
            None | Some(ReadOutcome::Failed { .. }) => {}
            Some(told) => return Ok(told),
        }
    }
    Err(stopped(
        sim,
        seed,
        format!(
            "a read of {actor} went to the client {TRIES} times under the seed's faults, over {} ms, and was told \
             {:?}, its last try ending in {}",
            sim.world().elapsed_ms().saturating_sub(since_ms),
            last.as_ref().and_then(Event::read_outcome),
            how_it_ended(last.as_ref())
        ),
    ))
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let open = scripted_on(DESK_ACTOR, DESK, "Desk", "open_desk", vec![], "script-open");
    let reply = ask(sim, run, seed, &open)?;
    committed(sim, seed, "open_desk", &reply)?;
    let to_desk = Value::Id {
        record: name("Desk"),
        id: OpaqueId::new(DESK.to_owned()),
    };
    let senders = [("Runner", "send_run"), ("Courier", "send_post")];
    let mut at = Vec::new();
    for (record, action) in senders {
        let send = scripted_on(
            &format!("{record}-{SHARED}"),
            SHARED,
            record,
            action,
            vec![("desk".to_owned(), to_desk.clone())],
            ONE_KEY,
        );
        let reply = ask(sim, run, seed, &send)?;
        at.push(committed(sim, seed, action, &reply)?);
    }
    if at.first() != at.last() {
        return Err(stopped(
            sim,
            seed,
            format!("the two first moves came at {at:?} in their logs, so this tests no two commits at one place"),
        ));
    }
    // The seed's run goes on, its faults with it, and both messages are sent again until each lands. Its faults go on
    // while the desk and the senders are read (S-WORK-05).
    sim.run(run)?;

    let history = history_of_the_desk(sim, run, seed)?;
    let last_from = name("last_from");
    let taken: Vec<(u64, Option<Value>)> = history
        .iter()
        .filter(|moved| moved.action.as_str() == "take")
        .map(|moved| (moved.position, moved.fields.get(&last_from).cloned()))
        .collect();
    let takes: Vec<String> = taken.iter().map(|(at, from)| format!("{at}:{from:?}")).collect();
    // One take from each sender, and no other: a message taken twice and another dropped is no pass.
    let from = |who: &str| {
        taken
            .iter()
            .filter(|(_, from)| *from == Some(Value::Text(who.into())))
            .count()
    };
    if taken.len() != 2 || from("a runner") != 1 || from("a courier") != 1 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "a runner and a courier sharing the id {SHARED} each sent {DESK_ACTOR} a message, and it took {takes:?}"
            ),
        ));
    }
    let status = name("status");
    for (record, _) in senders {
        let told = read_of(sim, run, seed, record)?;
        let landed = matches!(
            &told,
            ReadOutcome::Found { fields, .. }
                if matches!(fields.get(&status), Some(Value::Sum { variant, .. }) if variant.as_str() == "Landed")
        );
        if !landed {
            return Err(stopped(
                sim,
                seed,
                format!("{record}-{SHARED}'s message was taken once, and a read of it was told {told:?}, not landed"),
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started_as_a_node_runs(seed, MESSENGERS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed);
    ended(&sim, went.err(), Ok(()))
}
