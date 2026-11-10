//! covers = ["S-TENANT-04"]
//! route = "dst"
//!
//! Reaching a limit is a typed refusal that names the limit, given to the caller, and never a silent drop
//! (S-TENANT-04). A request whose head declares a body past `REQUEST_BODY` is refused for that as soon as its head is
//! read, with its caller still sending the body. A listener that then closes the connection has it reset, as a real
//! stack resets a close with its caller's bytes unread or arriving after, and the caller loses the refusal it hadn't
//! read yet: on a real socket, `checks/44-listener` heard `000` where it should have heard 413. So once the listener
//! has written a refusal it ends its own writing, and reads and drops what keeps coming, until the caller closes or the
//! request's own deadline passes, and only then closes.
//!
//! This runs the listener a node runs, `temper_io::listen::take_connections`, on the simulator's connections, which
//! reset a connection as a real stack does, with real nodes behind it. A caller declares a body past the cap and goes
//! on sending it, a piece a turn, before it closes, and must hear the 413 whole and not be reset. A request within the
//! limits is answered after it. Under the seed's faults notes are written, and once they are over the same refusal
//! is heard again, and each note is read back through the listener.
use std::sync::Arc;

use super::world::{Claims, Issuer, SIGNS_PEOPLE, SampleNode, Stop, Work, World, goes, move_path, ran, sample_bundle};
use crate::Ending;
use temper_api::ApiRequest;
use temper_api::http::{Framing, busy, frame, framed};
use temper_ir::limits::REQUEST_BODY;
use temper_sim::doorway::{Doorway, Reading};

const ANN: &str = "subject-ann-4130";
const NOTE: &str = "Note";
const WORK: usize = 3;
/// How many turns of answering a caller's request may take before it is owed an answer.
const TURNS: usize = 8;
/// What the caller goes on sending of its body after its head, a piece a turn, before it closes.
const PIECES: usize = 6;
const PIECE: usize = 8_192;

fn write_of(says: &str) -> String {
    format!(
        r#"{{"says":"{says}","tag":"t0","billed_to":"a","seen_by":"p","urgency":"Low","sizes":[],"maybe_sizes":[],"labels":[],"weights":[],"place":{{"shelf":"s","slot":"None"}},"due":0,"wait":0,"done":false,"total":"0"}}"#
    )
}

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

/// A caller that declares a body past the cap and goes on sending it, and what it heard.
fn past_the_cap(
    world: &mut World<SampleNode>,
    door: &mut Doorway<ApiRequest>,
    path: &str,
    ann: &str,
) -> Result<(), Stop> {
    let declared = REQUEST_BODY.value().0.saturating_add(1);
    let head = format!(
        "POST {path} HTTP/1.1\r\nAuthorization: Bearer {ann}\r\nIdempotency-Key: past-the-cap\r\ncontent-length: \
         {declared}\r\n\r\n"
    );
    let caller = door.connect();
    door.send(caller, head.as_bytes());
    for _ in 0..PIECES {
        door.send(caller, &[b'x'; PIECE]);
        turns(world, door)?;
    }
    door.close(caller);
    turns(world, door)?;
    let (heard, closed) = door.heard(caller);
    let heard = String::from_utf8_lossy(&heard).into_owned();
    let reset = door.was_reset(caller);
    if !heard.starts_with("HTTP/1.1 413") || reset || !closed {
        return Err(format!(
            "a caller that declared a body past its cap and went on sending should hear 413 whole, and heard {heard:?}, \
             {}",
            if reset { "its connection reset" } else { "not reset" }
        )
        .into());
    }
    Ok(())
}

/// One request through the listener, and what it heard.
fn called(world: &mut World<SampleNode>, door: &mut Doorway<ApiRequest>, request: &ApiRequest) -> Result<String, Stop> {
    let caller = door.connect();
    door.send(caller, &on_the_wire(request));
    turns(world, door)?;
    let (heard, _) = door.heard(caller);
    Ok(String::from_utf8_lossy(&heard).into_owned())
}

fn served(heard: &str, says: &str, what: &str) -> Result<(), Stop> {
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
    let mut door = Doorway::new(seed, busy(), Arc::new(reading));

    let path = move_path(&app, NOTE, "big", "write");
    past_the_cap(world, &mut door, &path, &ann)?;

    let write = world.post(&move_path(&app, NOTE, "n1", "write"), Some(&ann), &write_of("held"));
    let heard = called(world, &mut door, &write)?;
    goes_on_the_wire(&heard, "a write within the limits after a refused one")?;
    let read = world.get(&format!("/apps/{app}/tdata/{NOTE}('n1')"), Some(&ann));
    served(
        &called(world, &mut door, &read)?,
        "held",
        "a read within the limits after a refused one",
    )?;

    // Under the seed's faults notes are written. Once they are over, the refusal is heard again, each write is asked
    // again under its key through the listener, and each note is read back through it.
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
    past_the_cap(world, &mut door, &path, &ann)?;
    for (write, read, says) in &asked {
        let heard = called(world, &mut door, write)?;
        goes_on_the_wire(
            &heard,
            "a write asked again under its key through the listener after the faults",
        )?;
        served(
            &called(world, &mut door, read)?,
            says,
            "a note written under the seed's faults",
        )?;
    }
    let write = world.post(&move_path(&app, NOTE, "n2", "write"), Some(&ann), &write_of("after"));
    goes(&world.http(&write)?, "a write past the listener, at the end")?;
    Ok(())
}

fn goes_on_the_wire(heard: &str, what: &str) -> Result<(), Stop> {
    if heard.starts_with("HTTP/1.1 200") {
        return Ok(());
    }
    Err(format!("{what} should have gone through, and heard {heard:?}").into())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
