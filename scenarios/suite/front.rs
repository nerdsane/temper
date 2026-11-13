//! The HTTP front of each node, as temper-serve runs production's API: production's own shell loop
//! (`temper_api::shell::answer`) on one node, its asks through that node's door by the one client, once each, as a
//! node's shell asks. The verdicts it reads of a bundle are what the real admission program journaled on it in that
//! app's place in the storm's store (apps.rs), as temper-serve's program reads its store: nothing of the route, of the
//! shell's loop or of admission's verdict is the suite's.
//!
//! Many requests are in flight at the fronts at once, as temper-serve answers each connection on a thread of its own:
//! each request's shell is a future of production's loop, and each caller's tries of its request are the one client's
//! (`client::Tries`). The front sends each ask a shell makes, once, as it makes it, and every shell and caller goes on
//! after each transition of the run, those that can in an order the seed draws (`Front::drive`). Nothing waits for
//! another request's end: two callers' moves of one record can be at their actor at once, from two nodes.
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use temper_api::shell::{self, AskEnded, ShellsNode};
use temper_api::{Admitting, Api, ApiAnswer, ApiRequest, NodeHeard};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::admitted::verdicts_among;
use temper_kernel::caller::NodeClaims;
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::platform::PlatformMachine;
use temper_kernel::seal::{KeyBytes, KeyMaterial, Nonce};
use temper_kernel::status::NodeReport;
use temper_sim::{
    ASK_HEAR_ITS_END_MS, ASK_WITHIN_MS, Event, Failure, NodeVault, Schedule, Sim, heard_within_the_window,
};

use super::apps;
use super::invariant::Heard;
use super::storm::Judge;
use crate::client::{self, Ask, Asks, To, Tries, Turn, Way};

/// The routes, as one cluster's program runs them, with the cluster's root key the seed draws, and where admission
/// journals what its operator admits; and every request in flight at the nodes' fronts.
pub struct Front {
    api: Rc<Api>,
    nonces: Schedule,
    /// The name of the storm's store of admission's verdicts, which its nodes also read (`temper_sim::BundleStore::at`).
    pub store: String,
    /// What the shells in flight ask of their nodes, and what came of it.
    book: Rc<RefCell<Book>>,
    /// What each node's life keeps of the cluster log's claims of pairs, with that life, as serve's process keeps its
    /// own: a node's later life, or a node that is down, keeps none of an earlier one's.
    claims: Rc<RefCell<BTreeMap<u64, LifesClaims>>>,
    /// Each caller with a request in flight, its shell going on or its next try to come.
    callers: Vec<Calling>,
    /// The order in which the callers that can go on go on, the seed's.
    order: Schedule,
    /// The number the next caller takes.
    next_caller: u64,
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
            api: Rc::new(Api::new(KeyMaterial::from_bytes(root))),
            nonces: Schedule::stream(seed, "suite front nonces"),
            store: store.to_owned(),
            book: Rc::new(RefCell::new(Book::default())),
            claims: Rc::default(),
            callers: vec![],
            order: Schedule::stream(seed, "suite front poll order"),
            next_caller: 0,
        }
    }

    fn nonce(&mut self) -> Nonce {
        let mut bytes = [0; 12];
        for byte in &mut bytes {
            *byte = u8::try_from(self.nonces.choose(256)).unwrap_or(0);
        }
        Nonce(bytes)
    }

    /// A caller's request, by the one client's tries (`client::Tries`): its first try at the node `to` names if that
    /// node takes work, sent again under its key after a `503`, each try made by `request` at that moment of the run's
    /// clock, as a caller signs each try then. `moves` names the actor of the caller's own move, if it asks one: the
    /// asks of it are its caller's, and go where its first try went. It is in flight from now, and over once `drive`
    /// says so, by the number this gives.
    pub fn begin_tries(
        &mut self,
        to: To,
        moves: Option<&str>,
        request: Box<dyn Fn(u64) -> ApiRequest>,
        now_ms: u64,
    ) -> u64 {
        self.begin(Calling {
            id: 0,
            tries: Some(Tries::new(to, now_ms)),
            once_at: None,
            request,
            moves: moves.map(|actor| (actor.to_owned(), to)),
            shell: None,
        })
    }

    /// One request at exactly this node's front, once: no try after it, whatever it hears, as a written schedule sends
    /// one into the window its race happens in.
    pub fn once_at(&mut self, node: u64, moves: Option<&str>, request: ApiRequest) -> u64 {
        self.begin(Calling {
            id: 0,
            tries: None,
            once_at: Some(node),
            request: Box::new(move |_| request.clone()),
            moves: moves.map(|actor| (actor.to_owned(), To::Prefer(node))),
            shell: None,
        })
    }

    fn begin(&mut self, mut calling: Calling) -> u64 {
        self.next_caller = self.next_caller.saturating_add(1);
        calling.id = self.next_caller;
        self.callers.push(calling);
        self.next_caller
    }

    /// How many callers have a request in flight.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.callers.len()
    }

    /// One turn of the fronts: each ask a shell made is sent, once, at its node's door (or its shell's own way in), and
    /// kept among what the client is asking (`Judge::asking`) until its end is heard (`Judge::heard`) or the time a
    /// node promises an ask passes; and each caller that can go on goes on, in an order the seed draws, as far as it can
    /// without the run moving. If any caller is over, this says which, with its last try's answer, and the run has not
    /// moved. Otherwise, with any in flight, the run takes one transition under its faults (`stepped`).
    pub fn drive(&mut self, (sim, judge): (&mut Sim<PlatformMachine>, &mut Judge)) -> Result<Driven, Failure> {
        let over = self.go_on((sim, judge))?;
        if !over.is_empty() || self.callers.is_empty() {
            return Ok(Driven { over, stepped: false });
        }
        let before = sim.world().transition();
        sim.run_for(1, judge)?;
        let world = sim.world();
        let moved = world.transition() != before;
        judge.settle(&mut self.book.borrow_mut());
        if !moved {
            let mut book = self.book.borrow_mut();
            book.stalls = book.stalls.saturating_add(1);
        }
        self.unheard(judge, world.elapsed_ms(), moved);
        for calling in &mut self.callers {
            if let Some(tries) = calling.tries.as_mut() {
                tries.stepped(moved);
            }
        }
        Ok(Driven {
            over: vec![],
            stepped: true,
        })
    }

    /// Every ask the shells made is sent, and every caller goes on as far as it can, until none can without the run
    /// moving: which callers are over, with their last try's answer.
    fn go_on(&mut self, (sim, judge): (&mut Sim<PlatformMachine>, &mut Judge)) -> Result<Vec<Over>, Failure> {
        let mut over = vec![];
        loop {
            self.send((sim, judge))?;
            judge.settle(&mut self.book.borrow_mut());
            // A send can take the run on, its node's listener holding it or the node stopped, past an ask's time.
            self.unheard(judge, sim.world().elapsed_ms(), true);
            self.read_clocks(sim);
            let world = sim.world();
            let mut waiting = std::mem::take(&mut self.callers);
            let mut went_on = false;
            while !waiting.is_empty() {
                let next = if waiting.len() > 1 {
                    self.order.choose(waiting.len())
                } else {
                    0
                };
                let mut calling = waiting.remove(next);
                let (moved, ended) = self.turn(&mut calling, &world);
                went_on = went_on || moved;
                match ended {
                    Some(answer) => over.push(Over {
                        caller: calling.id,
                        answer,
                    }),
                    None => self.callers.push(calling),
                }
            }
            if !went_on && self.book.borrow().queued.is_empty() {
                return Ok(over);
            }
        }
    }

    /// Each ask whose end no one heard in the time a node promises it, or, where the run was asked for a transition and
    /// took none (`moved` false), every ask going on, ended unheard, as the one client's own wait for an end ends
    /// (`client::ask_to`): it looks before each transition it would wait on, so an ask whose time ran out while it was
    /// being sent waits on no transition more.
    fn unheard(&self, judge: &mut Judge, now_ms: u64, moved: bool) {
        let mut book = self.book.borrow_mut();
        let unheard: Vec<u64> = book
            .until
            .iter()
            .filter(|(id, until_ms)| (!moved || now_ms >= **until_ms) && judge.is_asking(**id))
            .map(|(id, _)| *id)
            .collect();
        for id in unheard {
            book.until.remove(&id);
            judge.heard_no_end(id);
            book.ended.insert(id, AskEnded::MayHaveRun);
        }
        book.until.retain(|id, _| judge.is_asking(*id));
    }

    /// Each ask the shells made, sent once, in the order they made them.
    fn send(&self, (sim, judge): (&mut Sim<PlatformMachine>, &mut Judge)) -> Result<(), Failure> {
        loop {
            let Some(ask) = ({
                let mut book = self.book.borrow_mut();
                (!book.queued.is_empty()).then(|| book.queued.remove(0))
            }) else {
                return Ok(());
            };
            if !judge.actors.contains(&ask.actor) {
                judge.actors.push(ask.actor.clone());
            }
            let is = Asks::of(&ask.body);
            let until_ms = sim
                .world()
                .elapsed_ms()
                .saturating_add(ASK_WITHIN_MS)
                .saturating_add(ASK_HEAR_ITS_END_MS);
            self.book.borrow_mut().until.insert(ask.id, until_ms);
            judge.sending(
                Heard {
                    actor: ask.actor.clone(),
                    body: ask.body.clone(),
                    is,
                    to: ask.to,
                    ended: None,
                    id: ask.id,
                    sent_at: 0,
                    ended_at: None,
                    front_request: Some(ask.caller),
                },
                ask.node,
            );
            let sent = Ask {
                way: ask.way,
                is,
                actor: &ask.actor,
                body: &ask.body,
            };
            client::send_now(sim, judge, ask.node, sent)?;
        }
    }

    /// The clocks each shell reads, as the run has them now.
    fn read_clocks(&self, sim: &Sim<PlatformMachine>) {
        let world = sim.world();
        let mut book = self.book.borrow_mut();
        book.elapsed_ms = world.elapsed_ms();
        book.clocks = world
            .nodes()
            .iter()
            .map(|view| (view.id(), view.wall_ms().unwrap_or_else(|| world.elapsed_ms())))
            .collect();
        book.vaults = world
            .nodes()
            .iter()
            .filter_map(|view| Some((view.id(), world.vault(view.id())?)))
            .collect();
        book.lives = world
            .nodes()
            .iter()
            .map(|view| Life {
                node: view.id(),
                boots: view.boots(),
                mono_ms: view.mono_ms().unwrap_or_default(),
            })
            .collect();
        let lives = book.lives.clone();
        self.claims
            .borrow_mut()
            .retain(|node, kept| lives.iter().any(|life| life.node == *node && life.boots == kept.boots));
    }

    /// One caller goes on as far as it can without the run moving: whether it did anything, and its last try's answer
    /// if it is over.
    fn turn(&mut self, calling: &mut Calling, world: &temper_sim::World<'_>) -> (bool, Option<Option<ApiAnswer>>) {
        let mut context = Context::from_waker(Waker::noop());
        let mut moved = false;
        loop {
            if let Some(shell) = calling.shell.as_mut() {
                let Poll::Ready(answer) = shell.as_mut().poll(&mut context) else {
                    return (moved, None);
                };
                calling.shell = None;
                moved = true;
                match calling.tries.as_mut() {
                    Some(tries) => tries.heard(answer.clone(), unavailable(&answer), world.elapsed_ms()),
                    None => return (true, Some(Some(answer))),
                }
            }
            let node = match calling.tries.as_mut() {
                None => match calling.once_at.take() {
                    Some(node) => node,
                    None => return (true, Some(None)),
                },
                Some(tries) => match tries.turn(world) {
                    Turn::Step | Turn::Trying => return (moved, None),
                    Turn::Over(answer) => return (true, Some(answer)),
                    Turn::Try(node) => node,
                },
            };
            let on = OnNode {
                book: Rc::clone(&self.book),
                node,
                caller: calling.id,
                moves: calling.moves.clone(),
                nonce: self.nonce(),
                store: self.store.clone(),
                keeps_a_vault: world.keeps_vaults(),
                vault: world.vault(node),
                life: self.book.borrow().life_of(node),
                claims: Rc::clone(&self.claims),
            };
            let request = (calling.request)(world.elapsed_ms());
            let api = Rc::clone(&self.api);
            calling.shell = Some(Box::pin(async move { shell::answer(&api, &on, &request).await }));
            moved = true;
        }
    }
}

/// What one turn of the fronts came to.
#[derive(Debug)]
pub struct Driven {
    /// The callers that are over.
    pub over: Vec<Over>,
    /// The run took a transition.
    pub stepped: bool,
}

/// A caller that is over, by its number, with its last try's answer, or none if no node took work in all its time.
#[derive(Debug)]
pub struct Over {
    pub caller: u64,
    pub answer: Option<ApiAnswer>,
}

/// A caller with a request in flight.
struct Calling {
    id: u64,
    /// Its tries, by the one client's rule, or none for one try at exactly one node (`once_at`).
    tries: Option<Tries<ApiAnswer>>,
    /// The node of its one try, until it is made.
    once_at: Option<u64>,
    /// The request each try sends, made at that moment of the run's clock.
    request: Box<dyn Fn(u64) -> ApiRequest>,
    /// The actor of its own move, if it asks one, and where its first try went.
    moves: Option<(String, To)>,
    /// Its try's shell, while it goes on.
    shell: Option<Pin<Box<dyn Future<Output = ApiAnswer>>>>,
}

/// What the shells in flight ask of their nodes, shared between each shell (`OnNode`), the front that sends their asks
/// and takes each transition (`Front::drive`), and the judge that hears their ends (`Judge::settle`).
#[derive(Debug, Default)]
pub struct Book {
    /// Each ask a shell made and the front has not sent yet, in the order the shells made them.
    queued: Vec<Queued>,
    /// What each ask sent came to, by its id, until its shell takes it.
    ended: BTreeMap<u64, AskEnded>,
    /// When each ask sent stops being awaited, by its id: the time a node promises an ask, and its end's.
    until: BTreeMap<u64, u64>,
    /// The clock of each node, and the run's, as the front last read them.
    clocks: Vec<(u64, u64)>,
    elapsed_ms: u64,
    /// The vault each node's life keeps now, as the front last read them: a node that is down keeps none.
    vaults: Vec<(u64, NodeVault)>,
    /// How many transitions the run was asked for and took none, having nothing more to do: a wait ends at one.
    stalls: u64,
    /// The id the last ask took.
    last_ask: u64,
    /// Each node up and how many processes it has had, as the front last read them, so one life is told from the next.
    lives: Vec<Life>,
}

/// A node up, how many processes it has had, which tells its life from an earlier one's, and its monotonic clock, which
/// the window of what it heard counts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Life {
    node: u64,
    boots: u64,
    mono_ms: u64,
}

/// What one life of a node keeps of the cluster log's claims of pairs, with which of the node's processes it is.
#[derive(Default)]
struct LifesClaims {
    boots: u64,
    claims: NodeClaims,
}

impl Book {
    /// How many processes this node has had, as the front last read it: none while it is down.
    fn life_of(&self, node: u64) -> Option<u64> {
        self.lives.iter().find(|life| life.node == node).map(|life| life.boots)
    }

    /// This node's monotonic clock, as the front last read it: none while it is down.
    fn mono_of(&self, node: u64) -> Option<u64> {
        self.lives
            .iter()
            .find(|life| life.node == node)
            .map(|life| life.mono_ms)
    }

    /// That this ask ended so, for its shell to take.
    pub fn ended(&mut self, id: u64, ended: AskEnded) {
        self.ended.insert(id, ended);
    }
}

/// An ask a shell made of its node, to be sent.
#[derive(Debug)]
struct Queued {
    id: u64,
    caller: u64,
    node: u64,
    way: Way,
    actor: String,
    body: Vec<u8>,
    to: To,
}

/// How an ask's end, as the client heard it, reads to the shell that made it.
#[must_use]
pub fn ask_ended(ended: Option<&Event>) -> AskEnded {
    match ended.and_then(Event::call_ended).map(|(_, ended)| ended) {
        Some(CallEnded::Replied(reply)) => AskEnded::Replied(reply.to_vec()),
        Some(CallEnded::HandlerFailed) => AskEnded::HandlerFailed,
        Some(CallEnded::NeverRan) => AskEnded::NeverRan,
        Some(CallEnded::MayHaveRun) | None => AskEnded::MayHaveRun,
    }
}

/// One node's shell, answering one try of one request: what it meets of its node is the simulated node's, each of its
/// asks sent by the front once, as a node's shell sends it, and awaited while the run goes on, so every other request's
/// shell goes on too.
struct OnNode {
    book: Rc<RefCell<Book>>,
    node: u64,
    /// The caller whose try this is.
    caller: u64,
    /// The actor of its caller's own move, if it asks one, and where its caller's first try went.
    moves: Option<(String, To)>,
    nonce: Nonce,
    /// Where admission journals its verdicts.
    store: String,
    /// Whether the node was told of a vault, and the vault its life kept when the try began, which dies with that life
    /// as serve's dies with its process.
    keeps_a_vault: bool,
    vault: Option<NodeVault>,
    /// The life of the node when the try began, whose claims its shell reads and keeps to: a reply its shell hears after
    /// that life ended is not kept, as serve's shell ends with its process.
    life: Option<u64>,
    /// What each node's life keeps of the cluster log's claims (`Front::claims`).
    claims: Rc<RefCell<BTreeMap<u64, LifesClaims>>>,
}

impl OnNode {
    /// One ask, once, by this way in: the front sends it, and this awaits its end.
    fn once(&self, way: Way, actor: &str, body: &[u8]) -> Awaiting {
        let mut book = self.book.borrow_mut();
        book.last_ask = book.last_ask.saturating_add(1);
        let id = book.last_ask;
        // The asks of its caller's own move are its caller's, and go where its first try went.
        let to = match &self.moves {
            Some((moved, to)) if moved == actor => *to,
            _ => To::Prefer(self.node),
        };
        book.queued.push(Queued {
            id,
            caller: self.caller,
            node: self.node,
            way,
            actor: actor.to_owned(),
            body: body.to_vec(),
            to,
        });
        Awaiting {
            book: Rc::clone(&self.book),
            id,
        }
    }
}

/// An ask's end, which the judge hears and this takes.
struct Awaiting {
    book: Rc<RefCell<Book>>,
    id: u64,
}

impl Future for Awaiting {
    type Output = AskEnded;
    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<AskEnded> {
        match self.book.borrow_mut().ended.remove(&self.id) {
            Some(ended) => Poll::Ready(ended),
            None => Poll::Pending,
        }
    }
}

/// A shell's wait, until the run's clock reaches `until_ms`, or the run, asked for a transition, takes none, as the
/// one client's wait ends then (`client::wait`).
struct Until {
    book: Rc<RefCell<Book>>,
    until_ms: u64,
    stalls: u64,
}

impl Future for Until {
    type Output = ();
    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<()> {
        let book = self.book.borrow();
        if book.elapsed_ms >= self.until_ms || book.stalls > self.stalls {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

/// A vault's carry-out under way, as `NodeVault::carrying` gives it.
type CarriedOut = Pin<Box<dyn Future<Output = bool>>>;

/// A shell's carry-out on its node's vault, under way: over, not carried out, once the node's life that kept that
/// vault has ended, the time a node promises an ask has passed, or the run, asked for a transition, took none.
struct Carrying {
    book: Rc<RefCell<Book>>,
    node: u64,
    carrying: Option<(NodeVault, CarriedOut)>,
    until_ms: u64,
    stalls: u64,
}

impl Future for Carrying {
    type Output = bool;
    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<bool> {
        let this = self.get_mut();
        let Some((kept, carrying)) = this.carrying.as_mut() else {
            return Poll::Ready(false);
        };
        // The life that kept the vault is looked at first: its work dies with it, whatever was under way.
        let book = this.book.borrow();
        let still = book.vaults.iter().any(|(node, now)| *node == this.node && now.is(kept));
        if !still {
            return Poll::Ready(false);
        }
        if let Poll::Ready(carried) = carrying.as_mut().poll(context) {
            return Poll::Ready(carried);
        }
        if book.elapsed_ms >= this.until_ms || book.stalls > this.stalls {
            return Poll::Ready(false);
        }
        Poll::Pending
    }
}

impl ShellsNode for OnNode {
    fn now_ms(&self) -> u64 {
        let book = self.book.borrow();
        let own = book.clocks.iter().find(|(node, _)| *node == self.node);
        own.map_or(book.elapsed_ms, |(_, wall_ms)| *wall_ms)
    }
    fn nonce(&self) -> Nonce {
        self.nonce
    }
    fn wait_ms(&self, ms: u64) -> impl Future<Output = ()> {
        let book = self.book.borrow();
        Until {
            book: Rc::clone(&self.book),
            until_ms: book.elapsed_ms.saturating_add(ms),
            stalls: book.stalls,
        }
    }
    fn ask(&self, actor: &str, body: &[u8]) -> impl Future<Output = AskEnded> {
        self.once(Way::Door, actor, body)
    }
    fn ask_the_log(&self, log: &str, body: &[u8]) -> impl Future<Output = AskEnded> {
        self.once(Way::Shell, log, body)
    }
    fn keeps_a_vault(&self) -> bool {
        self.keeps_a_vault
    }
    /// As serve's shell runs its vault's `carry_out` to its end: on the vault this node's life kept when the try began,
    /// polled while the run goes on, faults and all, for as long as a node promises the caller of an ask (`ASK_WITHIN_MS`,
    /// and `ASK_HEAR_ITS_END_MS` to hear its end), or until the run, asked for a transition, takes none. Not carried out
    /// if that life of the node ends meanwhile, since its vault's work dies with it.
    fn carry_out(&self, change: Journaled, value: &[u8]) -> impl Future<Output = bool> {
        let book = self.book.borrow();
        Carrying {
            book: Rc::clone(&self.book),
            node: self.node,
            carrying: self
                .vault
                .as_ref()
                .map(|vault| (vault.clone(), vault.carrying(change, value.to_vec()))),
            until_ms: book
                .elapsed_ms
                .saturating_add(ASK_WITHIN_MS)
                .saturating_add(ASK_HEAR_ITS_END_MS),
            stalls: book.stalls,
        }
    }
    /// What admission journaled on this bundle in this app's place in the storm's store, as temper-serve's program
    /// reads the records under its stores' directory.
    fn verdicts_of(&self, asked: &Admitting, hash: &str) -> Option<Vec<VerdictRecord>> {
        Some(verdicts_among(hash, &apps::journaled(&self.store, &asked.store, hash)))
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
    /// step reads a status, this awaits the seed's schedule, faults and all, until the node hears what `moved` takes or
    /// that hold passes, as `wait_ms` does (run/unit-notes/suite-coverage.md).
    fn hold_until(&self, _moved: &dyn Fn(&NodeHeard<'_>) -> bool) -> impl Future<Output = ()> {
        core::future::ready(())
    }
    fn heard_no_verdict(&self, _asked: &Admitting, _hash: &str) {}
    fn heard_a_move(&self, _actor: &str, _ended: CallEnded<'_>) {}
    /// As serve's: under the window by this node's own monotonic clock, through the host's one rule.
    fn kept(&self, actor: &str, body: &[u8]) -> Option<Vec<u8>> {
        let mono_ms = self.book.borrow().mono_of(self.node)?;
        let kept = self.claims.borrow();
        let lifes = kept.get(&self.node)?;
        let fresh = |heard_ms| heard_within_the_window(heard_ms, mono_ms);
        (Some(lifes.boots) == self.life)
            .then(|| lifes.claims.reply_to(actor, body, fresh))
            .flatten()
    }
    fn heard_reply(&self, actor: &str, body: &[u8], reply: &[u8]) {
        let (now, mono_ms) = {
            let book = self.book.borrow();
            (book.life_of(self.node), book.mono_of(self.node))
        };
        let (Some(life), Some(mono_ms)) = (self.life.filter(|life| now == Some(*life)), mono_ms) else {
            return;
        };
        let mut kept = self.claims.borrow_mut();
        let lifes = kept.entry(self.node).or_default();
        if lifes.boots != life {
            *lifes = LifesClaims {
                boots: life,
                claims: NodeClaims::default(),
            };
        }
        lifes.claims.heard(actor, body, reply, mono_ms);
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

/// A GET, which changes nothing and so carries no key, under this credential if it presents one: production's read
/// routes, as an HTTP caller asks them.
#[must_use]
pub fn get(route: &str, credential: Option<&str>) -> ApiRequest {
    let mut request = post(route, "", credential, "");
    request.method = "GET".to_owned();
    request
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
