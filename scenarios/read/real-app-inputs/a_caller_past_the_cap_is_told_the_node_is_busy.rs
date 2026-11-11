//! covers = ["S-TENANT-04"]
//! route = "dst"
//!
//! Reaching a limit is a typed refusal that names the limit, given to the caller, and never a silent drop
//! (S-TENANT-04). A node's listener takes at most `REQUESTS_AT_ONCE` connections at once, and one past them hears a
//! 503 `busy` that names that limit and says when to ask again, and is then closed (decision 155). A caller that hears
//! nothing can't tell a full node from a dead one, and a client that leaves its connections open keeps the node from
//! everyone (DST findings 79).
//!
//! This runs the listener a node runs, `temper_io::listen::take_connections`, on the simulator's connections and clock,
//! with real nodes behind it: what a caller sends is read by the API's own framing, and a whole request is answered by
//! the production API, door and nodes, then written back by the listener. With the limit's number of connections open
//! and silent, a caller with a request hears the typed refusal, and its connection closes. The silent ones are let go
//! once their whole-request deadline has passed, having been owed nothing, and the same request is then answered with
//! the note it reads. The doorway resets a connection closed with its caller's bytes unread, as a real stack does, so
//! the refusal is heard only because the listener reads what has already come before it closes. What it doesn't cover,
//! by a reading of decision 155: a caller still sending at that moment can still be reset, since waiting on it would
//! cost what the limit is there to bound. Under the seed's faults more notes are written, and each is then read back
//! through the listener.
use std::sync::Arc;

use super::world::{Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, goes, move_path, ran, sample_bundle};
use crate::Ending;
use temper_api::ApiRequest;
use temper_api::http::{Framing, busy, frame, framed};
use temper_ir::limits::REQUESTS_AT_ONCE;
use temper_sim::doorway::{Doorway, Reading};

const ANN: &str = "subject-ann-7979";
const NOTE: &str = "Note";
const WORK: usize = 4;
/// How many turns of answering a caller's request may take before it is owed an answer.
const TURNS: usize = 8;

fn write_of(says: &str) -> String {
    format!(
        r#"{{"says":"{says}","tag":"t0","billed_to":"a","seen_by":"p","urgency":"Low","sizes":[],"maybe_sizes":[],"labels":[],"weights":[],"place":{{"shelf":"s","slot":"None"}},"due":0,"wait":0,"done":false,"total":"0"}}"#
    )
}

/// What a request is on the wire, as a caller writes it.
fn on_the_wire(request: &ApiRequest) -> Vec<u8> {
    let mut head = format!("{} {} HTTP/1.1\r\n", request.method, request.path);
    for (name, value) in &request.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!("content-length: {}\r\n\r\n", request.body.len()));
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(&request.body);
    bytes
}

/// The listener's reading of a request, by the API's framing, as a node's program reads one.
fn reading(held: &[u8]) -> Reading<ApiRequest> {
    match frame(held) {
        Framing::More => Reading::More,
        Framing::Whole(request) => Reading::Whole(request),
        Framing::Refused(answer) => Reading::Answer(framed(&answer)),
    }
}

/// The listener's turns at the run's time, each whole request it read answered through the production API.
fn turns(world: &mut World<SampleNode>, door: &mut Doorway<ApiRequest>) -> Result<(), Stop> {
    for _ in 0..TURNS {
        door.turn(world.now_ms());
        let asked = door.asked();
        if asked.is_empty() {
            return Ok(());
        }
        for (ticket, request) in asked {
            let answer = world.http(&request)?;
            door.answer(ticket, framed(&answer));
        }
    }
    door.turn(world.now_ms());
    Ok(())
}

/// One caller's request through the listener, and what it heard of it.
fn called(
    world: &mut World<SampleNode>,
    door: &mut Doorway<ApiRequest>,
    request: &ApiRequest,
) -> Result<(String, bool), Stop> {
    let caller = door.connect();
    door.send(caller, &on_the_wire(request));
    turns(world, door)?;
    let (heard, closed) = door.heard(caller);
    Ok((String::from_utf8_lossy(&heard).into_owned(), closed))
}

/// That this was the note's answer, which says what it was written with.
fn read_back(heard: &str, says: &str, what: &str) -> Result<(), Stop> {
    if heard.starts_with("HTTP/1.1 200") && heard.contains(&format!("\"{says}\"")) {
        return Ok(());
    }
    Err(format!("{what} should have been answered with the note, and heard {heard:?}").into())
}

fn script(world: &mut World<SampleNode>, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    world.shell.never_kept.extend([ann.clone(), ANN.to_owned()]);
    let app = world.installed(&ann, sample_bundle())?;
    let write = world.post(&move_path(&app, NOTE, "n1", "write"), Some(&ann), &write_of("held"));
    goes(&world.http(&write)?, "a note's first move")?;
    let read = world.get(&format!("/apps/{app}/tdata/{NOTE}('n1')"), Some(&ann));

    let mut door = Doorway::new(seed, busy(), Arc::new(reading));
    let most = usize::try_from(REQUESTS_AT_ONCE.value().0).map_err(|_| "the listener's limit is no count")?;
    let silent: Vec<u64> = (0..most).map(|_| door.connect()).collect();
    turns(world, &mut door)?;

    // Past the limit, a caller hears that the node is busy, in a typed refusal naming the limit, and is closed.
    let (heard, closed) = called(world, &mut door, &read)?;
    let busy = heard.starts_with("HTTP/1.1 503")
        && heard.contains("\"code\":\"busy\"")
        && heard.contains(REQUESTS_AT_ONCE.resource())
        && heard.to_ascii_lowercase().contains("retry-after: ");
    if !busy || !closed {
        return Err(format!(
            "a caller past {most} silent connections should hear a 503 busy naming the limit, with when to ask \
             again, and be closed, and heard {heard:?}, its connection {}",
            if closed { "closed" } else { "open" }
        )
        .into());
    }

    // The silent ones are owed nothing, and are let go once their deadline has passed.
    world.time_passes()?;
    world.time_passes()?;
    turns(world, &mut door)?;
    for caller in &silent {
        let (heard, closed) = door.heard(*caller);
        if !heard.is_empty() || !closed {
            return Err(format!(
                "a connection that sent nothing should be closed with nothing written once its deadline passed, and \
                 heard {} bytes, {}",
                heard.len(),
                if closed { "closed" } else { "still open" }
            )
            .into());
        }
    }
    let (heard, _) = called(world, &mut door, &read)?;
    read_back(&heard, "held", "the same read once the silent connections were let go")?;

    // Under the seed's faults more notes are written, and each is read back through the listener after. Then each write
    // is asked again under its key through the listener, as a caller that heard nothing would, and each note is read back
    // through it again.
    let mut work = Vec::new();
    let mut asked = Vec::new();
    for at in 0..WORK {
        let id = format!("w{at}");
        let says = format!("written {at}");
        let write = world.post(&move_path(&app, NOTE, &id, "write"), Some(&ann), &write_of(&says));
        work.push(Work::good(&write));
        let read = world.get(&format!("/apps/{app}/tdata/{NOTE}('{id}')"), Some(&ann));
        asked.push((write, read, says));
    }
    world.under_faults(work)?;
    for (_, read, says) in &asked {
        let (heard, _) = called(world, &mut door, read)?;
        read_back(
            &heard,
            says,
            "a note written under the seed's faults, read through the listener",
        )?;
    }
    for (write, _, _) in &asked {
        let (heard, _) = called(world, &mut door, write)?;
        if !heard.starts_with("HTTP/1.1 200") {
            return Err(format!(
                "a write asked again under its key through the listener, once the faults were over, should have \
                 gone through, and heard {heard:?}"
            )
            .into());
        }
    }
    for (_, read, says) in &asked {
        let (heard, _) = called(world, &mut door, read)?;
        read_back(
            &heard,
            says,
            "a note written under the seed's faults, read through the listener",
        )?;
    }
    if let Some(stopped) = door.stopped {
        return Err(format!("the listener stopped taking connections: {stopped:?}").into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
