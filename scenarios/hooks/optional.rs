//! A route's move reads each input its delivery carries, and a part the delivery leaves out is left out of the move, for
//! the move's own input schema to judge (S-DOOR-05's input mapping, read by S-IR-06's closed schema): an optional input
//! (the library's `Opt`) left out is `None`, and a required one left out is refused, as a person's request leaving it
//! out is. A provider that sends a field on only some of its deliveries, as one repository's gate verdict carries a
//! manifest and another's does not, is read on every delivery.
//!
//! The app is the waits app (apps/waits.qnt) with one more route, `noted`, carrying the shared token its `token_key`
//! holds, whose move `note` opens a wait settled (so no timer moves it) with its `label`, a required text, and its
//! `tag`, an optional one, read from the body's `/label` and `/tag`; installed by the storm's own setup with the seed's
//! faults held, which then begin (`Run::start_set_up_before_the_faults`, decision 207). Three deliveries, each its own
//! event and its own wait: one carrying both parts, one leaving out `/tag`, one leaving out `/label`.
//!
//! What it holds them to, as a provider sees them at the front:
//! - under the faults, the two that carry `/label` are never answered but recorded, replayed or not now, and the one
//!   that leaves it out never but refused 400 or not now; until `token_key` was answered written, any may be told it
//!   does not verify;
//! - once the faults have ended (`Sim::quiet`, the liveness tail) each is delivered again: the two that carry `/label`
//!   are answered recorded or replayed and their waits read the label they carried and the tag they carried, or
//!   `untagged`, which the move makes of a tag left out; the one that leaves out `/label` is refused 400 and its wait
//!   has no record.
//!
//! check = "an_absent_optional_part_is_none"
//! covers = ["S-DOOR-05"]
//! route = "dst"

use temper_api::kernel_routes::VAULT_EXPECTED_HEADER;
use temper_api::{ApiAnswer, ApiRequest};
use temper_sim::Failure;

use crate::Ending;
use crate::client::To;
use crate::lists::{Read, Waits, failure_of, read_of, value_after};
use crate::suite::apps::{self, Loaded};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::Run;

/// The key handle the `noted` route's token is checked against.
const HANDLE: &str = "token_key";
/// How many times the key's write is asked, under its key and a lease apart, before the scenario takes it as not
/// written under the faults, or, once they have ended, says it could not be written.
const TRIES: usize = 8;
/// What the move makes of a tag left out.
const UNTAGGED: &str = "untagged";

pub fn an_absent_optional_part_is_none(seed: u64) -> Ending {
    let started = noted()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|noted| Run::start_set_up_before_the_faults(seed, vec![("noted", noted)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = delivered_all(&mut run, seed);
    run.ended(judged.err())
}

/// The waits app with a first move, `note`, that its route `noted` makes from a delivery's `/label` and `/tag`.
fn noted() -> Result<Loaded, String> {
    const ROW: &str = "type Row = { status: WaitStatus, pokes: int, lapses: int }";
    const ASKS: &str = "type Ask = NoAsks";
    const OPEN: &str = r#"{ name: "open", from: FirstMove },"#;
    const OPENED: &str = "next: { status: Waiting, pokes: 0, lapses: 0 },";
    const POKE: &str = "pure def poke_guard";
    const HOOKS: &str = r#"who: CallerHook, what: MovesOf({ record: "Wait", moves: ["open", "poke", "settle"] })"#;
    const INTEGRATIONS: &str = "pure val integrations: List[IntegrationDecl] = [";
    apps::waits_edited(|text| {
        if ![ROW, ASKS, OPEN, OPENED, POKE, HOOKS, INTEGRATIONS]
            .iter()
            .all(|line| text.contains(line))
        {
            return None;
        }
        let note = format!(
            "pure def note_guard(i: NoteIn, c: Ctx): bool = true\n  pure def note_apply(i: NoteIn, c: Ctx): Move[Row, \
             Do, Msg, Ask] = {{\n    next: {{ status: Settled, pokes: 0, lapses: 0, label: i.label, tag: \
             or_else(i.tag, \"{UNTAGGED}\") }},\n    follow: [],\n  }}\n  {POKE}"
        );
        let route = format!(
            "{INTEGRATIONS}\n    Route({{\n      name: \"noted\",\n      path: \"/noted\",\n      middleware: \"token_verify\",\n      \
             params: [{{ name: \"header\", value: \"x-hook-token\" }}],\n      keys: [\"{HANDLE}\"],\n      event_id: Some(FromBody(\"/event\")),\n      moves: [{{ when: [], move: \"note\", \
             id: FromBody(\"/id\"), inputs: [{{ field: \"label\", part: FromBody(\"/label\") }}, {{ field: \"tag\", \
             part: FromBody(\"/tag\") }}] }}],\n    }}),"
        );
        Some(
            text.replacen(
                ROW,
                "type Row = { status: WaitStatus, pokes: int, lapses: int, label: str, tag: str }",
                1,
            )
            .replacen(
                ASKS,
                &format!("{ASKS}\n  type NoteIn = {{ label: str, tag: Opt[str] }}"),
                1,
            )
            .replacen(OPEN, &format!("{OPEN}\n    {{ name: \"note\", from: FirstMove }},"), 1)
            .replacen(
                OPENED,
                r#"next: { status: Waiting, pokes: 0, lapses: 0, label: "", tag: "" },"#,
                1,
            )
            .replacen(POKE, &note, 1)
            .replacen(
                HOOKS,
                r#"who: CallerHook, what: MovesOf({ record: "Wait", moves: ["open", "poke", "settle", "note"] })"#,
                1,
            )
            .replacen(INTEGRATIONS, &route, 1),
        )
    })
}

/// The edited app of the first tenant that has one, as the API named it.
fn noted_app(run: &Run) -> Option<Waits> {
    let place = run.more.first().copied().flatten()?;
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
    let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
    Some(Waits {
        place,
        app: app.1.clone(),
        made: made.clone(),
    })
}

/// The value the platform writes under the handle, which the scenario carries as a provider carries its token.
fn token() -> String {
    format!("the value of {HANDLE}")
}

/// The platform's first write of the route's key, at version 0, asked again under its key, a lease apart, until it is
/// answered done: a try whose answer a fault kept is that write again. Whether it was answered done.
fn key_written(run: &mut Run, noted: &Waits) -> Result<bool, Failure> {
    for at in 0..TRIES {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let platform = run.platform.clone();
        let path = format!("/tenants/{}/apps/{}/vault/{HANDLE}", noted.made.tenant, noted.app);
        let request_of = move |now_ms: u64| {
            let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
            let mut request = front::post(&path, HANDLE, Some(&credential), &token());
            request.headers.push((VAULT_EXPECTED_HEADER.to_owned(), "0".to_owned()));
            request
        };
        if run
            .at_a_front(To::Any, None, Box::new(request_of))?
            .as_ref()
            .is_some_and(front::done)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// One of the scenario's deliveries: what it is, its wait, and the label and tag it carries, each `None` when its body
/// leaves that part out.
struct Note {
    what: &'static str,
    id: String,
    label: Option<&'static str>,
    tag: Option<&'static str>,
}

impl Note {
    fn body(&self) -> String {
        let mut parts = vec![format!("\"id\":\"{}\"", self.id), format!("\"event\":\"{}\"", self.id)];
        parts.extend(self.label.map(|label| format!("\"label\":\"{label}\"")));
        parts.extend(self.tag.map(|tag| format!("\"tag\":\"{tag}\"")));
        format!("{{{}}}", parts.join(","))
    }
}

fn notes(seed: u64) -> [Note; 3] {
    [
        Note {
            what: "a delivery carrying both its label and its tag",
            id: format!("hb-{seed}"),
            label: Some("marked"),
            tag: Some("blue"),
        },
        Note {
            what: "a delivery leaving out its optional tag",
            id: format!("ho-{seed}"),
            label: Some("plain"),
            tag: None,
        },
        Note {
            what: "a delivery leaving out its required label",
            id: format!("hr-{seed}"),
            label: None,
            tag: Some("blue"),
        },
    ]
}

/// A delivery to `noted`, carrying the token, its tries driven until it is over: its last try's answer, or none.
fn delivered(run: &mut Run, noted: &Waits, note: &Note) -> Result<Option<ApiAnswer>, Failure> {
    let path = format!("/tenants/{}/apps/{}/hooks/noted", noted.made.tenant, noted.app);
    let body = note.body();
    let request = move |_: u64| ApiRequest {
        method: "POST".to_owned(),
        path: path.clone(),
        headers: vec![("x-hook-token".to_owned(), token())],
        body: body.as_bytes().to_vec(),
    };
    run.at_a_front(To::Any, None, Box::new(request))
}

fn said(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "no answer".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// Whether a delivery was answered as its note says it must be: a move recorded or replayed if it carries its label,
/// refused 400 if it leaves it out.
fn as_it_must_be(note: &Note, answer: &ApiAnswer) -> bool {
    match note.label {
        Some(_) => {
            front::done(answer)
                && front::said(answer, "mark").is_some_and(|mark| matches!(mark.as_str(), "recorded" | "replayed"))
        }
        None => answer.status == 400,
    }
}

fn must_be(note: &Note) -> &'static str {
    match note.label {
        Some(_) => "200 recorded or replayed",
        None => "400",
    }
}

/// A field of a wait's record as its read shows it, a text without its quotes.
fn field(fields: &str, name: &str) -> Option<String> {
    value_after(fields, name).map(|value| value.trim_matches('"').to_owned())
}

fn delivered_all(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(noted) = noted_app(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no noted app through the front".to_owned(),
        ));
    };
    let written = key_written(run, &noted)?;
    for note in &notes(seed) {
        let told = delivered(run, &noted, note)?;
        let fits = match told.as_ref() {
            None => true,
            Some(told) if front::unavailable(told) => true,
            Some(told) if !written && told.status == 401 => true,
            Some(told) => as_it_must_be(note, told),
        };
        if !fits {
            return Err(failure_of(
                run,
                format!(
                    "{}, under the faults, was answered {}, not {}",
                    note.what,
                    said(told.as_ref()),
                    must_be(note)
                ),
            ));
        }
    }
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    if !written && !key_written(run, &noted)? {
        return Err(failure_of(
            run,
            format!("the noted app's {HANDLE} was never written once the faults ended"),
        ));
    }
    for note in &notes(seed) {
        let told = delivered(run, &noted, note)?;
        if !told.as_ref().is_some_and(|told| as_it_must_be(note, told)) {
            return Err(failure_of(
                run,
                format!(
                    "{}, delivered again once the faults ended, was answered {}, not {}",
                    note.what,
                    said(told.as_ref()),
                    must_be(note)
                ),
            ));
        }
        let read = read_of(run, &noted, &note.id)?;
        match (note.label, read) {
            (None, Read::NoRecord) => {}
            (Some(label), Read::Record(seen)) => {
                let tag = note.tag.unwrap_or(UNTAGGED);
                let (read_label, read_tag) = (field(&seen.fields, "label"), field(&seen.fields, "tag"));
                if read_label.as_deref() != Some(label) || read_tag.as_deref() != Some(tag) {
                    return Err(failure_of(
                        run,
                        format!(
                            "{} reads {} after {}: its label is {label} and its tag {tag}",
                            note.id, seen.fields, note.what
                        ),
                    ));
                }
            }
            (None, Read::Record(seen)) => {
                return Err(failure_of(
                    run,
                    format!("{} was opened by {}: {}", note.id, note.what, seen.fields),
                ));
            }
            (Some(_), Read::NoRecord) => {
                return Err(failure_of(
                    run,
                    format!("{} has no record after {} was recorded", note.id, note.what),
                ));
            }
            (_, Read::NotNow) => {
                return Err(failure_of(
                    run,
                    format!("{} could not be read after {}", note.id, note.what),
                ));
            }
        }
    }
    Ok(())
}
