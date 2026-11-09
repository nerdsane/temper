//! Pure request handling for the first routes: what a request is, who is calling, which moves it makes and what its
//! caller hears. Nothing here touches the network, a clock or a process. [`Api::begin`] looks at what arrived and
//! either answers or says what to do next, and whoever runs it moves the bytes and comes back with what happened, by
//! [`Api::heard`] for an actor's reply and [`Api::admitted`] for the install gate's verdict.
//!
//! The routes are `POST /tenants` and `POST /tenants/<id>/issuers`, under the platform's credential alone, and
//! `POST /apps`, `POST /apps/<id>/bundles` and `POST /apps/<id>/tdata/<Set>('<id>')/App.<Action>`, never under it.
//! Anything else is a typed refusal. An answer is a move's receipt or its typed outcome, and holds no record data.
//!
//! Not built yet: every request is refused, by the one answer below.
#![forbid(unsafe_code)]

use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::seal::{KeyMaterial, Nonce};

/// What the shell read off the wire. None of it is trusted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApiRequest {
    pub method: String,
    /// The path as it came, percent-encoding and all.
    pub path: String,
    /// Every header as it came, in any case and any number.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// What the caller hears. A refusal's body is a JSON object with its typed `code`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiAnswer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// One thing to ask of one actor on the way to an answer, sent as these bytes to the actor by this name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    pub actor: String,
    pub body: Vec<u8>,
}

/// A bundle for the install gate, which runs outside this program (C-15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitting {
    pub bundle: Vec<u8>,
}

/// What happens next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    Ask(Asking),
    Admit(Admitting),
    Done(ApiAnswer),
}

/// The API of one cluster. It holds no state between requests.
#[derive(Debug)]
pub struct Api;

impl Api {
    pub const fn new(_root_key: KeyMaterial) -> Self {
        Self
    }

    /// A request arrives, at this time, with a nonce for anything it may seal.
    pub fn begin(&self, _request: &ApiRequest, _now_ms: u64, _nonce: &Nonce) -> Turn {
        not_built()
    }

    /// What the actor answered, or `None` when no answer came.
    pub fn heard(&self, _asked: Asking, _reply: Option<&[u8]>, _now_ms: u64) -> Turn {
        not_built()
    }

    /// What the install gate found, or `None` when it ended without a verdict.
    pub fn admitted(&self, _asked: Admitting, _verdict: Option<&VerdictRecord>, _now_ms: u64) -> Turn {
        not_built()
    }
}

/// The one answer until the routes are built, which names no status yet.
fn not_built() -> Turn {
    Turn::Done(ApiAnswer {
        status: 0,
        headers: Vec::new(),
        body: br#"{"code":"not_built"}"#.to_vec(),
    })
}
