//! The HTTP front of a node, as temper-serve runs production's API (temper_api::Api): a caller's request goes in, each
//! ask the route makes of an actor goes through the one client at a node's door, the install gate runs on the bytes it
//! is given as the program runs it, and the answer comes out. Nothing of the route is the suite's.
use temper_api::{Api, ApiAnswer, ApiRequest, Turn};
use temper_check::gate::verdict_on;
use temper_kernel::outcome::CallEnded;
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_sim::{Event, Failure, Request, Schedule};

use super::storm::Run;
use crate::client::{self, To};

/// The routes, as one cluster's program runs them, with the cluster's root key the seed draws.
pub struct Front {
    api: Api,
    nonces: Schedule,
}

impl Front {
    #[must_use]
    pub fn of(seed: u64) -> Self {
        let mut keys = Schedule::stream(seed, "suite cluster root key");
        let mut bytes = [0; 32];
        for byte in &mut bytes {
            *byte = u8::try_from(keys.choose(256)).unwrap_or(0);
        }
        Self {
            api: Api::new(KeyMaterial::from_bytes(bytes)),
            nonces: Schedule::stream(seed, "suite front nonces"),
        }
    }

    fn nonce(&mut self) -> Nonce {
        let mut bytes = [0; 12];
        for byte in &mut bytes {
            *byte = u8::try_from(self.nonces.choose(256)).unwrap_or(0);
        }
        Nonce(bytes)
    }
}

/// One request through the front, to its answer: each ask its route makes goes by the one client, after the wait the
/// route names, under the seed's faults.
pub fn http(run: &mut Run, request: &ApiRequest) -> Result<ApiAnswer, Failure> {
    let nonce = run.front.nonce();
    let mut turn = run.front.api.begin(request, run.now_ms(), &nonce);
    loop {
        turn = match turn {
            Turn::Done(answer) => return Ok(answer),
            Turn::Admit(asked) => {
                let verdict = verdict_on(&asked.bundle, Vec::new());
                run.front.api.admitted(asked, Some(&verdict), run.now_ms())
            }
            Turn::Ask(asking) => {
                client::wait(&mut run.sim, &mut run.judge, asking.wait_ms)?;
                let asked = Request {
                    actor: asking.actor.clone(),
                    body: asking.body.clone(),
                };
                let ended = run.ask(To::Any, &asked)?.ended;
                let ended = ended
                    .as_ref()
                    .and_then(Event::call_ended)
                    .map_or(CallEnded::MayHaveRun, |(_, ended)| ended);
                run.front.api.heard(asking, ended, run.now_ms())
            }
        };
    }
}

/// A POST under a key of its own, under this credential if it presents one.
#[must_use]
pub fn post(path: &str, key: &str, credential: Option<&str>, body: &str) -> ApiRequest {
    let mut headers = vec![("Idempotency-Key".to_owned(), key.to_owned())];
    if let Some(credential) = credential {
        headers.push(("Authorization".to_owned(), format!("Bearer {credential}")));
    }
    ApiRequest {
        method: "POST".to_owned(),
        path: path.to_owned(),
        headers,
        body: body.as_bytes().to_vec(),
    }
}

/// That an answer went through.
#[must_use]
pub fn goes_through(answer: &ApiAnswer) -> bool {
    (200..300).contains(&answer.status)
}

/// The text an answer's JSON holds under this key.
#[must_use]
pub fn said(answer: &ApiAnswer, key: &str) -> Option<String> {
    let body = std::str::from_utf8(&answer.body).ok()?;
    let needle = format!(r#""{key}""#);
    let after = &body[body.find(&needle)?.saturating_add(needle.len())..];
    let rest = after.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_owned())
}
