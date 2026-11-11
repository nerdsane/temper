//! The HTTP front of a node, as temper-serve runs production's API: production's own shell loop
//! (`temper_api::shell::answer`) on one node, its asks through that node's door by the one client, once each, as a
//! node's shell asks. The verdict it reads of a bundle is the gate's on that bundle's bytes with no tool named, so a
//! rule stops at no solver and a module at no builder, where admission's own program runs its tools: a bundle of the
//! suite's that has neither is decided as admission decides it. Nothing of the route or of the shell's loop is the
//! suite's.
use std::cell::RefCell;

use temper_api::shell::{self, AskEnded, ShellsNode};
use temper_api::{Admitting, Api, ApiAnswer, ApiRequest};
use temper_check::gate::verdict_on;
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_sim::{Event, Failure, Schedule};

use super::invariant::Heard;
use super::storm::{Judge, Run};
use crate::client::{self, Ask, Asks, To, Way};
use temper_kernel::platform::PlatformMachine;
use temper_sim::Sim;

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

/// One node's shell, answering one request: what it meets of its node is the simulated node's.
struct OnNode<'r> {
    sim: RefCell<&'r mut Sim<PlatformMachine>>,
    judge: RefCell<&'r mut Judge>,
    node: u64,
    nonce: Nonce,
    /// What the simulator stopped on, for after the shell's loop.
    stopped: RefCell<Option<Failure>>,
}

impl OnNode<'_> {
    /// One ask, once, by this way in, recorded as every ask the one client makes is.
    fn once(&self, way: Way, actor: &str, body: &[u8]) -> AskEnded {
        if self.stopped.borrow().is_some() {
            return AskEnded::MayHaveRun;
        }
        let mut sim = self.sim.borrow_mut();
        let mut judge = self.judge.borrow_mut();
        let is = Asks::of(body);
        if !judge.actors.iter().any(|one| one == actor) {
            judge.actors.push(actor.to_owned());
        }
        judge.asking = Some(Heard {
            actor: actor.to_owned(),
            body: body.to_vec(),
            is,
            to: To::Prefer(self.node),
            ended: None,
        });
        let ask = Ask { way, is, actor, body };
        let asked = client::ask_once(&mut **sim, &mut **judge, self.node, ask);
        let mut heard = judge.asking.take();
        let ended = match asked {
            Ok(asked) => asked.ended,
            Err(failure) => {
                *self.stopped.borrow_mut() = Some(failure);
                None
            }
        };
        if let Some(heard) = heard.as_mut() {
            heard.ended.clone_from(&ended);
        }
        judge.heard.extend(heard);
        match ended.as_ref().and_then(Event::call_ended).map(|(_, ended)| ended) {
            Some(CallEnded::Replied(reply)) => AskEnded::Replied(reply.to_vec()),
            Some(CallEnded::HandlerFailed) => AskEnded::HandlerFailed,
            Some(CallEnded::NeverRan) => AskEnded::NeverRan,
            Some(CallEnded::MayHaveRun) | None => AskEnded::MayHaveRun,
        }
    }
}

impl ShellsNode for OnNode<'_> {
    fn now_ms(&self) -> u64 {
        let sim = self.sim.borrow();
        let world = sim.world();
        let nodes = world.nodes();
        let own = nodes.iter().find(|view| view.id() == self.node);
        own.and_then(temper_sim::NodeView::wall_ms)
            .unwrap_or_else(|| world.elapsed_ms())
    }
    fn nonce(&self) -> Nonce {
        self.nonce
    }
    fn wait_ms(&self, ms: u64) {
        if self.stopped.borrow().is_some() {
            return;
        }
        let mut sim = self.sim.borrow_mut();
        let mut judge = self.judge.borrow_mut();
        if let Err(failure) = client::wait(&mut **sim, &mut **judge, ms) {
            *self.stopped.borrow_mut() = Some(failure);
        }
    }
    fn ask(&self, actor: &str, body: &[u8]) -> AskEnded {
        self.once(Way::Door, actor, body)
    }
    fn ask_the_log(&self, log: &str, body: &[u8]) -> AskEnded {
        self.once(Way::Shell, log, body)
    }
    fn keeps_a_vault(&self) -> bool {
        false
    }
    fn carry_out(&self, _change: Journaled, _value: &[u8]) -> bool {
        false
    }
    fn verdicts_of(&self, asked: &Admitting, _hash: &str) -> Option<Vec<VerdictRecord>> {
        // What admission writes of a bundle: the gate's verdict on its own bytes, with no tool named.
        Some(vec![verdict_on(&asked.bundle, Vec::new())])
    }
    fn say(&self, _said: &str) {}
    fn heard_a_move(&self, _actor: &str, _ended: CallEnded<'_>) {}
}

/// One request at this node's front, to its answer, by production's shell loop.
pub fn http(run: &mut Run, node: u64, request: &ApiRequest) -> Result<ApiAnswer, Failure> {
    let nonce = run.front.nonce();
    let on = OnNode {
        sim: RefCell::new(&mut run.sim),
        judge: RefCell::new(&mut run.judge),
        node,
        nonce,
        stopped: RefCell::new(None),
    };
    let answer = shell::answer(&run.front.api, &on, request);
    match on.stopped.into_inner() {
        Some(failure) => Err(failure),
        None => Ok(answer),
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

/// That an answer says its node can't answer now (503), which is how the API answers a request a fault kept from its end.
#[must_use]
pub fn unavailable(answer: &ApiAnswer) -> bool {
    answer.status == 503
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
