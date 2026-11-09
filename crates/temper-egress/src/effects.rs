//! A committed effect's call through the door (S-WORK-07, S-DOOR-12).
//!
//! An `OutsideCall`'s request is a record of `method`, `path` and `body`, each text: the path goes below its
//! destination's prefix, as an [`EffectDescriptor`]'s does. A status query is a GET of the destination's declared
//! path, under its prefix. Any 2xx says the effect was done, with what the effect's own answer would hold if it holds
//! anything, and any other answer says it was not. Whichever it is, a call holds to its destination's deadline: a body
//! still unread at the deadline is unknown, and an attempt with no time left is not sent.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

use temper_ir::errors::InputError;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::values::{Name, Value};
use temper_kernel::effects::AttemptHeard;

use crate::client::{ClientError, Method};
use crate::door::{EffectDescriptor, EgressDoor, Outcome};

/// The header that carries an effect's stored key, on every attempt and every status query, whether or not
/// its destination honours keys.
pub const KEY_HEADER: &str = "idempotency-key";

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

fn method_of(word: &str) -> Option<Method> {
    match word {
        "GET" => Some(Method::Get),
        "HEAD" => Some(Method::Head),
        "POST" => Some(Method::Post),
        "PUT" => Some(Method::Put),
        "PATCH" => Some(Method::Patch),
        "DELETE" => Some(Method::Delete),
        _ => None,
    }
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
        429 => AttemptHeard::Transient,
        503 => AttemptHeard::Transient,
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

/// One attempt of an effect its node has the go-ahead for, under its stored key, held to `deadline`. A request a
/// commit stored in a form no door can send is a typed failure and leaves nothing.
pub async fn send_attempt(
    door: &EgressDoor,
    (destination, request): (&Name, &Value),
    (key, refused_path): (&str, Option<&Name>),
    deadline: impl Future<Output = ()>,
) -> AttemptHeard {
    let parts = (
        field(request, "method").and_then(method_of),
        field(request, "path"),
        field(request, "body"),
    );
    let (Some(method), Some(path), Some(body)) = parts else {
        return AttemptHeard::Failed;
    };
    let headers = [(KEY_HEADER, key)];
    let descriptor = EffectDescriptor {
        destination,
        method,
        path_and_query: path,
        headers: &headers,
        body: body.as_bytes(),
    };
    match within(door.call(&descriptor), deadline).await {
        Some(outcome) => heard_of_door(outcome, refused_path),
        None => AttemptHeard::Unknown,
    }
}

/// A status query, under the effect's stored key, held to `deadline`. It comes back with a 2xx's body, which says the
/// effect was done. Any other ending says it was not.
pub async fn ask_status(
    door: &EgressDoor,
    destination: &Name,
    (path, key): (&str, &str),
    deadline: impl Future<Output = ()>,
) -> Option<Vec<u8>> {
    let headers = [(KEY_HEADER, key)];
    let descriptor = EffectDescriptor {
        destination,
        method: Method::Get,
        path_and_query: path,
        headers: &headers,
        body: &[],
    };
    let Some(Outcome::Answered(reply)) = within(door.call(&descriptor), deadline).await else {
        return None;
    };
    match heard_of_status(reply.status, reply.body) {
        AttemptHeard::Answered(body) => Some(body),
        AttemptHeard::Transient | AttemptHeard::Unknown | AttemptHeard::Failed | AttemptHeard::Refused(_) => None,
    }
}
