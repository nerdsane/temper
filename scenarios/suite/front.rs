//! The HTTP front of a node, as temper-serve runs production's API: production's own shell loop
//! (`temper_api::shell::answer`) on one node, its asks through that node's door by the one client, once each, as a
//! node's shell asks. The verdicts it reads of a bundle are what the real admission program journaled on it in that
//! app's place in the storm's store (apps.rs), as temper-serve's program reads its store: nothing of the route, of the
//! shell's loop or of admission's verdict is the suite's.
use std::cell::RefCell;

use temper_api::shell::{self, AskEnded, ShellsNode};
use temper_api::{Admitting, Api, ApiAnswer, ApiRequest, NodeHeard};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::admitted::verdicts_among;
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::seal::{KeyBytes, KeyMaterial, Nonce};
use temper_kernel::status::NodeReport;
use temper_sim::{Event, Failure, NodeVault, Schedule};

use super::apps;
use super::invariant::Heard;
use super::storm::Judge;
use crate::client::{self, Ask, Asks, To, Way};
use temper_kernel::platform::PlatformMachine;
use temper_sim::Sim;

/// The routes, as one cluster's program runs them, with the cluster's root key the seed draws, and where admission
/// journals what its operator admits.
pub struct Front {
    api: Api,
    nonces: Schedule,
    /// The name of the storm's store of admission's verdicts, which its nodes also read (`temper_sim::BundleStore::at`).
    pub store: String,
}

/// The cluster's root key the seed draws, which every node of its run is configured with, as each of serve's reads its
/// `--root-key`: its routes, its key table and its vault all read the one key.
#[must_use]
pub fn cluster_root(seed: u64) -> KeyBytes {
    let mut keys = Schedule::stream(seed, "suite cluster root key");
    let mut bytes = KeyBytes::default();
    for byte in &mut bytes {
        *byte = u8::try_from(keys.choose(256)).unwrap_or(0);
    }
    bytes
}

impl Front {
    #[must_use]
    pub fn of(seed: u64, root: KeyBytes, store: &str) -> Self {
        Self {
            api: Api::new(KeyMaterial::from_bytes(root)),
            nonces: Schedule::stream(seed, "suite front nonces"),
            store: store.to_owned(),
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
    /// Where admission journals its verdicts.
    store: &'r str,
    /// Whether the node was told of a vault, and the vault its life kept when the request came, which dies with that
    /// life as serve's dies with its process.
    keeps_a_vault: bool,
    vault: Option<NodeVault>,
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
        if heard.is_some() {
            let at = judge.heard.len();
            judge.by_a_shell.push(at);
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
        self.keeps_a_vault
    }
    /// As serve's shell runs its vault's `carry_out` to its end: on the vault this node's life kept when the request
    /// came, while the seed's schedule runs, faults and all (`Sim::carry_out`).
    fn carry_out(&self, change: Journaled, value: &[u8]) -> bool {
        let Some(vault) = &self.vault else {
            return false;
        };
        if self.stopped.borrow().is_some() {
            return false;
        }
        let mut sim = self.sim.borrow_mut();
        let mut judge = self.judge.borrow_mut();
        match sim.carry_out((self.node, vault), (&change, value), &mut **judge) {
            Ok(carried) => carried,
            Err(failure) => {
                *self.stopped.borrow_mut() = Some(failure);
                false
            }
        }
    }
    /// What admission journaled on this bundle in this app's place in the storm's store, as temper-serve's program
    /// reads the records under its stores' directory.
    fn verdicts_of(&self, asked: &Admitting, hash: &str) -> Option<Vec<VerdictRecord>> {
        Some(verdicts_among(hash, &apps::journaled(self.store, &asked.store, hash)))
    }
    /// Not judged yet: a node of the suite says nothing of itself, as serve's says nothing when it can't name the kernel
    /// commit it runs, so a status read here answers that this node can't say (`503`). No storm step reads a status
    /// today; when one does, this reads the simulated node's own reports (`NodeView::actor_reports`) through
    /// temper-host's `status::placed` and `served_on_board`, as serve's does (run/unit-notes/suite-coverage.md).
    fn reports(&self, _apps: &[String]) -> Option<Vec<NodeReport>> {
        None
    }
    /// Not judged yet: a status wait reads again at once, where serve's holds it until its node hears something move or
    /// its longest hold passes. With `reports` saying nothing, no wait here reads anything that could move. When a storm
    /// step reads a status, this steps the seed's schedule, faults and all, until the node hears what `moved` takes or
    /// that hold passes, as `wait_ms` does (run/unit-notes/suite-coverage.md).
    fn hold_until(&self, _moved: &dyn Fn(&NodeHeard<'_>) -> bool) {}
    fn say(&self, _said: &str) {}
    fn heard_a_move(&self, _actor: &str, _ended: CallEnded<'_>) {}
}

/// One request at this node's front, to its answer, by production's shell loop.
pub fn http(
    (sim, judge): (&mut Sim<PlatformMachine>, &mut Judge),
    front: &mut Front,
    node: u64,
    request: &ApiRequest,
) -> Result<ApiAnswer, Failure> {
    let nonce = front.nonce();
    let keeps_a_vault = sim.keeps_vaults();
    let vault = sim.vault(node);
    let on = OnNode {
        sim: RefCell::new(sim),
        judge: RefCell::new(judge),
        node,
        nonce,
        store: &front.store,
        keeps_a_vault,
        vault,
        stopped: RefCell::new(None),
    };
    let answer = shell::answer(&front.api, &on, request);
    match on.stopped.into_inner() {
        Some(failure) => Err(failure),
        None => Ok(answer),
    }
}

/// A POST under a key of its own, under this credential if it presents one.
#[must_use]
pub fn post(route: &str, key: &str, credential: Option<&str>, body: &str) -> ApiRequest {
    // A request that changes nothing carries no key.
    let mut headers = vec![];
    if !key.is_empty() {
        headers.push(("Idempotency-Key".to_owned(), key.to_owned()));
    }
    if let Some(credential) = credential {
        headers.push(("Authorization".to_owned(), format!("Bearer {credential}")));
    }
    ApiRequest {
        method: "POST".to_owned(),
        path: route.to_owned(),
        headers,
        body: body.as_bytes().to_vec(),
    }
}

/// That an answer says its request was done (200).
#[must_use]
pub fn done(answer: &ApiAnswer) -> bool {
    answer.status == 200
}

/// That an answer says admission is still under way on the bundle it proposed (202), so its caller asks again later.
#[must_use]
pub fn under_way(answer: &ApiAnswer) -> bool {
    answer.status == 202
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
