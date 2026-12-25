//! A committed effect's call through the egress adapter (S-WORK-07, S-DOOR-12).
//!
//! An `OutsideCall`'s request is a record of `method`, `path` and `body`, each text: the path goes below its
//! destination's prefix, as an [`EffectDescriptor`]'s does. A status query is a GET of the destination's declared
//! path, under its prefix. Any 2xx says the effect was done, with what the effect's own answer would hold if it holds
//! anything, and any other answer says it was not. Whichever it is, a call holds to its destination's deadline: a body
//! still unread at the deadline is unknown, and an attempt with no time left is not sent.
//!
//! A call is a [`EgressCall`], which owns all it says, because the OS network holds its thread while a step is under
//! way: a node runs one where its deadline can still end the wait for it.
//!
//! A call to a destination that names a signing module goes signed by it at send time, with that destination's keys
//! (S-DOOR-10): its node hands the call the module, reads each key's value from the app's vault and hands it on, and
//! takes the time and fresh random bytes just before it sends, none of which is journaled, so each attempt is signed
//! anew under the same stored key. A call missing any of its destination's keys sends nothing: the egress adapter's `no_key`. A
//! call to a destination that names none goes as it was made.

use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::Poll;

use temper_io::net::NetError;
use temper_ir::errors::InputError;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::values::{Name, Value};
use temper_kernel::effects::AttemptHeard;
use temper_kernel::module_call::{EgressHeard, EgressRequest};
use temper_wasm::Signer;

use crate::client::{ClientError, Method};
use crate::egress::{EffectDescriptor, Egress, Outcome, SignedBy};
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

/// How a call ended, held to `deadline`: `None` is a call its deadline ended first.
pub async fn ended(call: EgressCalling<'_>, deadline: impl Future<Output = ()>) -> Option<Outcome> {
    within(call, deadline).await
}

/// How an egress call ended, as its span and its node's log show it (S-OBSERVE-04): its status if anything answered, the
/// size of the answer's body, and for any ending but a 2xx, a word the code writes for its kind. A call the egress adapter refused
/// also shows why, as the refused path's `cause` input names it, and at which hop, so a trace says which rule stopped
/// it without the module's say. No byte of what came back is in it, as a view holds none (S-DOOR-09).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EgressSeen {
    pub status: Option<u16>,
    pub body_bytes: Option<u64>,
    /// `None` for a 2xx answer.
    pub error: Option<&'static str>,
    /// For a call the egress adapter refused, its cause's word (`RefusedFor::word`) and the hop it was refused at.
    pub refused: Option<(&'static str, u32)>,
}

impl EgressSeen {
    /// What this ending shows. `None` is a call its deadline ended.
    pub fn of(ended: Option<&Outcome>) -> Self {
        match ended {
            Some(Outcome::Answered(reply)) => Self {
                status: Some(reply.status),
                body_bytes: u64::try_from(reply.body.len()).ok(),
                error: (!(200..300).contains(&reply.status)).then_some("non_2xx"),
                refused: None,
            },
            Some(Outcome::Refused(refused)) => Self {
                refused: Some((refused.cause.word(), refused.hop)),
                ..Self::not_sent("node_refused")
            },
            Some(Outcome::Failed(failed) | Outcome::Unknown(failed)) => Self::not_sent(failed_kind(failed)),
            None => Self::not_sent("timeout"),
        }
    }

    /// A call that ended with no answer, for this reason.
    pub const fn not_sent(why: &'static str) -> Self {
        Self {
            status: None,
            body_bytes: None,
            error: Some(why),
            refused: None,
        }
    }
}

/// The kind of a call's failure, in the words its span shows: the node's own connect check refused it, its TLS
/// handshake or certificate failed, its connection timed out, none could be made, the one made was lost, or what came back
/// was past its bound or not HTTP.
fn failed_kind(failed: &ClientError) -> &'static str {
    match failed {
        ClientError::Header | ClientError::Connect(_) => "node_refused",
        ClientError::NotConnected(NetError::Certificate(_) | NetError::Handshake)
        | ClientError::Lost(NetError::Certificate(_) | NetError::Handshake) => "tls",
        ClientError::NotConnected(NetError::TimedOut) | ClientError::Lost(NetError::TimedOut) => "timeout",
        ClientError::NotConnected(
            NetError::NoSuchName | NetError::Refused | NetError::Closed | NetError::Failed(_),
        ) => "connect",
        ClientError::Lost(NetError::NoSuchName | NetError::Refused | NetError::Closed | NetError::Failed(_)) => "lost",
        ClientError::Reply(_) => "bad_reply",
    }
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

/// How a call through the egress adapter reads. Nothing left the kernel when no connection could be made, which is what a
/// transient failure means. A reply over its bound is refused before any of it is kept, as a typed failure.
fn heard_of_egress(outcome: Outcome, refused_path: Option<&Name>) -> AttemptHeard {
    match outcome {
        Outcome::Answered(reply) => AttemptHeard::of_status(reply.status, reply.body),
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

/// One call of the egress adapter, which owns all it says, so a node can run it wherever a deadline can end the wait for it.
pub struct EgressCall {
    destination: Name,
    method: Method,
    path: String,
    key: String,
    /// What a calling module's call adds to the key's header. An effect's attempt and a status query add nothing.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// What signs it, if its destination names a signing module.
    signing: Option<SigningAsked>,
}

/// What a call's node hands it to be signed with: its destination's signing module, that destination's keys by their
/// handles, each with its value once the node has read it from the app's vault, and the time and random bytes of the
/// send, taken just before it goes.
struct SigningAsked {
    signer: Signer,
    keys: Vec<(Name, Option<Secret>)>,
    now: i128,
    random: Vec<u8>,
}

/// A call of the egress adapter still under way.
pub type EgressCalling<'a> = Pin<Box<dyn Future<Output = Outcome> + Send + 'a>>;

impl EgressCall {
    /// One attempt of an effect its node has the go-ahead for, under its stored key. A request a commit stored in a form
    /// no egress can send has no call, and is a typed failure that leaves nothing. So is one an app of IR 18 stored with a
    /// `key_handle`: a key now goes only through its destination's signing module, and sending the call without it would
    /// spend an attempt on what the far side refuses.
    pub fn of_attempt((destination, request): (&Name, &Value), key: &str) -> Option<Self> {
        let Value::Record(fields) = request else {
            return None;
        };
        if fields.iter().any(|(name, _)| name.as_str() == "key_handle") {
            return None;
        }
        Some(Self {
            destination: destination.clone(),
            method: field(request, "method").and_then(method_of)?,
            path: field(request, "path")?.to_owned(),
            key: key.to_owned(),
            headers: Vec::new(),
            body: field(request, "body")?.as_bytes().to_vec(),
            signing: None,
        })
    }

    /// One egress call of a calling module's run, which its node has the go-ahead for, under the key the kernel gave it: the
    /// run's stored key and the call's place (S-MODULE-11). A request that names the key's own header, which only the
    /// kernel writes, has no call, and is refused with nothing sent.
    pub fn of_module_call(request: &EgressRequest, key: &str) -> Option<Self> {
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
            signing: None,
        })
    }

    /// How a calling module's egress call ended (`ended`), as the kernel journals it for the module: any answer,
    /// whatever its status, with its headers and body undecoded, as the egress adapter scrubbed them. A refusal sent nothing on the
    /// hop it names, and a call that made no connection sent nothing at all, a failure with no status. A reply past the
    /// egress's bound is a failure too, and what may still be on the way when the deadline comes is unknown.
    pub fn module_hears(ended: Option<Outcome>) -> EgressHeard {
        match ended {
            Some(Outcome::Answered(reply)) => EgressHeard::Answered {
                status: reply.status,
                headers: reply.headers,
                body: reply.body,
            },
            Some(Outcome::Refused(_)) => EgressHeard::Refused,
            Some(Outcome::Failed(_) | Outcome::Unknown(ClientError::Reply(InputError::Limit(_)))) => {
                EgressHeard::Failed { status: 0 }
            }
            Some(Outcome::Unknown(_)) | None => EgressHeard::Unknown,
        }
    }

    /// The method this call goes with.
    pub const fn method(&self) -> Method {
        self.method
    }

    /// A status query, under the effect's stored key.
    pub fn of_status(destination: &Name, (path, key): (&str, &str)) -> Self {
        Self {
            destination: destination.clone(),
            method: Method::Get,
            path: path.to_owned(),
            key: key.to_owned(),
            headers: Vec::new(),
            body: Vec::new(),
            signing: None,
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

    /// The destination this call goes to.
    pub fn destination(&self) -> &Name {
        &self.destination
    }

    /// This call, to be signed by its destination's signing module with that destination's keys, by their handles.
    #[must_use]
    pub fn signed_by(mut self, signer: Signer, keys: &[Name]) -> Self {
        self.signing = Some(SigningAsked {
            signer,
            keys: keys.iter().map(|handle| (handle.clone(), None)).collect(),
            now: 0,
            random: Vec::new(),
        });
        self
    }

    /// This call, at the time and with the random bytes of its send, which nothing journals. A call nothing signs takes
    /// neither.
    #[must_use]
    pub fn sent_at(mut self, now_ms: u64, random: &[u8]) -> Self {
        if let Some(signing) = self.signing.as_mut() {
            signing.now = i128::from(now_ms);
            signing.random = random.to_vec();
        }
        self
    }

    /// The keys this call is signed with, by their handles, in the order its destination lists them.
    pub fn handles(&self) -> impl Iterator<Item = &Name> {
        self.signing
            .iter()
            .flat_map(|signing| signing.keys.iter().map(|(handle, _)| handle))
    }

    /// This call, handed the value of one key it asks for. A value under a handle it does not ask for is not this
    /// call's, and it goes as it was.
    #[must_use]
    pub fn with_key(mut self, secret: Secret) -> Self {
        let asked = self
            .signing
            .as_mut()
            .and_then(|signing| signing.keys.iter_mut().find(|(handle, _)| handle == secret.handle()));
        if let Some(asked) = asked {
            asked.1 = Some(secret);
        }
        self
    }

    /// This call, through this egress, signed if it is to be. A call missing a value of any key it is signed with sends
    /// nothing.
    pub async fn through(&self, egress: &Egress) -> Outcome {
        let added = self.headers.iter().map(|(name, value)| (name.as_str(), value.as_str()));
        let headers: Vec<(&str, &str)> = core::iter::once((KEY_HEADER, self.key.as_str())).chain(added).collect();
        let descriptor = EffectDescriptor {
            destination: &self.destination,
            method: self.method,
            path_and_query: &self.path,
            headers: &headers,
            body: &self.body,
        };
        let Some(signing) = &self.signing else {
            return egress.call(&descriptor).await;
        };
        let handed: Vec<&Secret> = signing.keys.iter().filter_map(|(_, secret)| secret.as_ref()).collect();
        let signed_by = SignedBy {
            signer: &signing.signer,
            keys: &handed,
            now: signing.now,
            random: &signing.random,
        };
        egress.call_signed(&descriptor, Some(&signed_by)).await
    }
}

/// How an attempt's call ended (`ended`): `None` is one its deadline ended first.
pub fn attempt_hears(ended: Option<Outcome>, refused_path: Option<&Name>) -> AttemptHeard {
    match ended {
        Some(outcome) => heard_of_egress(outcome, refused_path),
        None => AttemptHeard::Unknown,
    }
}

/// How a status query's call ended (`ended`): with a 2xx's body, which says the effect was done. Any other
/// ending says it was not.
pub fn status_hears(ended: Option<Outcome>) -> Option<Vec<u8>> {
    let Some(Outcome::Answered(reply)) = ended else {
        return None;
    };
    match AttemptHeard::of_status(reply.status, reply.body) {
        AttemptHeard::Answered(body) => Some(body),
        AttemptHeard::Transient | AttemptHeard::Unknown | AttemptHeard::Failed | AttemptHeard::Refused(_) => None,
    }
}
