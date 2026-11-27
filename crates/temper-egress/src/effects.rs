//! A committed effect's call through the door (S-WORK-07, S-DOOR-12).
//!
//! An `OutsideCall`'s request is a record of `method`, `path` and `body`, each text: the path goes below its
//! destination's prefix, as an [`EffectDescriptor`]'s does. A status query is a GET of the destination's declared
//! path, under its prefix. Any 2xx says the effect was done, with what the effect's own answer would hold if it holds
//! anything, and any other answer says it was not. Whichever it is, a call holds to its destination's deadline: a body
//! still unread at the deadline is unknown, and an attempt with no time left is not sent.
//!
//! A call is a [`DoorCall`], which owns all it says, because the OS network holds its thread while a step is under
//! way: a node runs one where its deadline can still end the wait for it.
//!
//! A call goes with a key only when it asks for one, by its handle (decision 173): an `OutsideCall`'s request by a
//! `key_handle` field, of text, beside the other three, and a calling module's door call by its request's `key`. Its node
//! reads that key's value from the app's vault and hands it to the call, and the door attaches it only where the bundle
//! binds that handle to the call's destination (S-DOOR-10). A call that asks for a key and is handed none sends nothing:
//! the door's `no_key`. One that asks for none goes out with none, even to a destination a key is bound to.

use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::Poll;

use temper_ir::errors::InputError;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::values::{Name, Value};
use temper_kernel::effects::AttemptHeard;
use temper_kernel::module_call::{DoorHeard, DoorRequest};

use crate::client::{ClientError, Method};
use crate::door::{EffectDescriptor, EgressDoor, Outcome, RefusedFor, refused};
use crate::secret::Secret;

/// The header that carries an effect's stored key, on every attempt and every status query, whether or not
/// its destination honours keys.
pub const KEY_HEADER: &str = "idempotency-key";
/// The header a call carries the W3C trace context of the request behind it in (S-OBSERVE-04).
pub const TRACEPARENT_HEADER: &str = "traceparent";

/// The work done, or nothing if the deadline came first. The deadline is read first, so what has no time left never
/// starts.
async fn within<T>(work: impl Future<Output = T>, deadline: impl Future<Output = ()>) -> Option<T> {
    let (mut work, mut deadline) = (pin!(work), pin!(deadline));
    poll_fn(|turn| {
        if deadline.as_mut().poll(turn).is_ready() {
            return Poll::Ready(None);
        }
        work.as_mut().poll(turn).map(Some)
    })
    .await
}

/// The method this word names, as HTTP says it.
fn method_of(word: &str) -> Option<Method> {
    Method::ALL.into_iter().find(|method| method.word() == word)
}

/// One text field of a request.
fn field<'a>(request: &'a Value, name: &str) -> Option<&'a str> {
    let Value::Record(fields) = request else {
        return None;
    };
    match fields.iter().find(|(held, _)| held.as_str() == name) {
        Some((_, Value::Text(text))) => Some(text.as_str()),
        Some(_) | None => None,
    }
}

/// How the far side's answer reads: a 2xx is its body undecoded, a 429 or a 503 means nothing was performed, another
/// 5xx is not known, and any other is a typed failure.
fn heard_of_status(status: u16, body: Vec<u8>) -> AttemptHeard {
    match status {
        429 | 503 => AttemptHeard::Transient,
        _ => match status / 100 {
            2 => AttemptHeard::Answered(body),
            5 => AttemptHeard::Unknown,
            _ => AttemptHeard::Failed,
        },
    }
}

/// How a call through the door reads. Nothing left the kernel when no connection could be made, which is what a
/// transient failure means. A reply over its bound is refused before any of it is kept, as a typed failure.
fn heard_of_door(outcome: Outcome, refused_path: Option<&Name>) -> AttemptHeard {
    match outcome {
        Outcome::Answered(reply) => heard_of_status(reply.status, reply.body),
        Outcome::Refused(refused) => {
            let paths = OutcomePaths {
                refused: refused_path.cloned(),
                ..OutcomePaths::default()
            };
            let input = refused.next_move(&paths).map_or_else(Vec::new, |next| next.input);
            AttemptHeard::Refused(input)
        }
        Outcome::Failed(_) => AttemptHeard::Transient,
        Outcome::Unknown(ClientError::Reply(InputError::Limit(_))) => AttemptHeard::Failed,
        Outcome::Unknown(_) => AttemptHeard::Unknown,
    }
}

/// One call of the door, which owns all it says, so a node can run it wherever a deadline can end the wait for it.
pub struct DoorCall {
    destination: Name,
    method: Method,
    path: String,
    key: String,
    /// What a calling module's call adds to the key's header. An effect's attempt and a status query add nothing.
    headers: Vec<(String, String)>,
    body: String,
    /// The keys this call asks to go with, by their handles, none if it asks for none (decision 173), each with its
    /// value once its node has read it from the app's vault.
    keys_asked: Vec<(Name, Option<Secret>)>,
}

/// A call of the door still under way.
pub type DoorCalling<'a> = Pin<Box<dyn Future<Output = Outcome> + Send + 'a>>;

impl DoorCall {
    /// One attempt of an effect its node has the go-ahead for, under its stored key. A request a commit stored in a form
    /// no door can send has no call, and is a typed failure that leaves nothing.
    pub fn of_attempt((destination, request): (&Name, &Value), key: &str) -> Option<Self> {
        // The key it goes with, by the handle its `key_handle` field names: a handle that is no handle's name is no request
        // a door can send, and a field of no text names none.
        let handle = field(request, "key_handle").map(Name::parse).transpose().ok()?;
        Some(Self {
            destination: destination.clone(),
            method: field(request, "method").and_then(method_of)?,
            path: field(request, "path")?.to_owned(),
            key: key.to_owned(),
            headers: Vec::new(),
            body: field(request, "body")?.to_owned(),
            keys_asked: handle.into_iter().map(|handle| (handle, None)).collect(),
        })
    }

    /// One door call of a calling module's run, which its node has the go-ahead for, under the key the kernel gave it: the
    /// run's stored key and the call's place (S-MODULE-11). A request that names the key's own header, which only the
    /// kernel writes, has no call, and is refused with nothing sent.
    pub fn of_module_call(request: &DoorRequest, key: &str) -> Option<Self> {
        let names_the_key = request
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(KEY_HEADER));
        if names_the_key {
            return None;
        }
        Some(Self {
            destination: request.destination.clone(),
            method: request.method,
            path: request.path.clone(),
            key: key.to_owned(),
            headers: request.headers.clone(),
            body: request.body.clone(),
            keys_asked: request.keys.iter().map(|handle| (handle.clone(), None)).collect(),
        })
    }

    /// How a calling module's door call ended, held to `deadline`, as the kernel journals it for the module: a 2xx with its
    /// body, undecoded, and any other answer as a failure under its status, but a 5xx that is not a 503, which says
    /// nothing of what was done there, and so is unknown, as an attempt's is. A refusal sent nothing on the hop it names,
    /// and a call that made no connection sent nothing at all, a failure with no status. A reply past the door's bound is
    /// a failure too, and what may still be on the way when the deadline comes is unknown.
    pub async fn heard_by_a_module(call: DoorCalling<'_>, deadline: impl Future<Output = ()>) -> DoorHeard {
        match within(call, deadline).await {
            Some(Outcome::Answered(reply)) => match heard_of_status(reply.status, reply.body) {
                AttemptHeard::Answered(body) => DoorHeard::Answered {
                    status: reply.status,
                    body,
                },
                AttemptHeard::Unknown => DoorHeard::Unknown,
                AttemptHeard::Transient | AttemptHeard::Failed | AttemptHeard::Refused(_) => {
                    DoorHeard::Failed { status: reply.status }
                }
            },
            Some(Outcome::Refused(_)) => DoorHeard::Refused,
            Some(Outcome::Failed(_) | Outcome::Unknown(ClientError::Reply(InputError::Limit(_)))) => {
                DoorHeard::Failed { status: 0 }
            }
            Some(Outcome::Unknown(_)) | None => DoorHeard::Unknown,
        }
    }

    /// A status query, under the effect's stored key.
    pub fn of_status(destination: &Name, (path, key): (&str, &str)) -> Self {
        Self {
            destination: destination.clone(),
            method: Method::Get,
            path: path.to_owned(),
            key: key.to_owned(),
            headers: Vec::new(),
            body: String::new(),
            keys_asked: Vec::new(),
        }
    }

    /// This call in a trace: it carries this traceparent in place of any its module named, so what it reaches joins the
    /// trace of the request behind it (S-OBSERVE-04).
    #[must_use]
    pub fn in_trace(mut self, traceparent: String) -> Self {
        self.headers
            .retain(|(name, _)| !name.eq_ignore_ascii_case(TRACEPARENT_HEADER));
        self.headers.push((TRACEPARENT_HEADER.to_owned(), traceparent));
        self
    }

    /// The keys this call asks to go with, by their handles, in the order it asks for them.
    pub fn handles(&self) -> impl Iterator<Item = &Name> {
        self.keys_asked.iter().map(|(handle, _)| handle)
    }

    /// This call, handed the value of one key it asks for. A value under a handle it does not ask for is not this
    /// call's, and it goes as it was.
    #[must_use]
    pub fn with_key(mut self, secret: Secret) -> Self {
        if let Some(asked) = self.keys_asked.iter_mut().find(|(handle, _)| handle == secret.handle()) {
            asked.1 = Some(secret);
        }
        self
    }

    /// This call, through this door: with the keys it asks for, where the door attaches each, or with none if it asks
    /// for none. A call that asks for a key it was not handed sends nothing (decision 173).
    pub async fn through(&self, door: &EgressDoor) -> Outcome {
        let added = self.headers.iter().map(|(name, value)| (name.as_str(), value.as_str()));
        let headers: Vec<(&str, &str)> = core::iter::once((KEY_HEADER, self.key.as_str())).chain(added).collect();
        let descriptor = EffectDescriptor {
            destination: &self.destination,
            method: self.method,
            path_and_query: &self.path,
            headers: &headers,
            body: self.body.as_bytes(),
        };
        if self.keys_asked.is_empty() {
            return door.call(&descriptor).await;
        }
        // One key twice is two keys in one place, refused as the door refuses any two, before any is missed.
        let twice = self
            .keys_asked
            .iter()
            .enumerate()
            .any(|(at, (handle, _))| self.keys_asked.iter().take(at).any(|(earlier, _)| earlier == handle));
        if twice {
            return refused(0, RefusedFor::KeysSharePlace);
        }
        let handed: Option<Vec<&Secret>> = self.keys_asked.iter().map(|(_, secret)| secret.as_ref()).collect();
        match handed {
            Some(keys) => door.call_with_keys(&descriptor, &keys).await,
            None => refused(0, RefusedFor::NoKey),
        }
    }
}

/// How an attempt's call ended, held to `deadline`.
pub async fn attempt_heard(
    call: DoorCalling<'_>,
    refused_path: Option<&Name>,
    deadline: impl Future<Output = ()>,
) -> AttemptHeard {
    match within(call, deadline).await {
        Some(outcome) => heard_of_door(outcome, refused_path),
        None => AttemptHeard::Unknown,
    }
}

/// How a status query's call ended, held to `deadline`: with a 2xx's body, which says the effect was done. Any other
/// ending says it was not.
pub async fn status_heard(call: DoorCalling<'_>, deadline: impl Future<Output = ()>) -> Option<Vec<u8>> {
    let Some(Outcome::Answered(reply)) = within(call, deadline).await else {
        return None;
    };
    match heard_of_status(reply.status, reply.body) {
        AttemptHeard::Answered(body) => Some(body),
        AttemptHeard::Transient | AttemptHeard::Unknown | AttemptHeard::Failed | AttemptHeard::Refused(_) => None,
    }
}
