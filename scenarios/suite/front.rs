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
use temper_api::{Admitting, Api, ApiAnswer, ApiRequest, NodeHeard, Route, route_of};
use temper_host::status::{node_report, served_on_board};
use temper_ir::limits::{Milliseconds, STATUS_WAIT_HELD};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::Row;
use temper_kernel::admitted::verdicts_among;
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::platform::PlatformMachine;
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_kernel::status::{ActorReport, AppServed, KernelCommit, NodeReport};
use temper_sim::{ASK_HEAR_ITS_END_MS, ASK_WITHIN_MS, Event, Failure, Schedule, Sim};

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
    /// Each caller with a request in flight, its shell going on or its next try to come.
    callers: Vec<Calling>,
    /// The order in which the callers that can go on go on, the seed's.
    order: Schedule,
    /// The number the next caller takes.
    next_caller: u64,
    /// How many tries the callers have begun, each an HTTP request at a node's front.
    tries_begun: u64,
}

impl Front {
    #[must_use]
    pub fn of(seed: u64, store: &str) -> Self {
        let mut keys = Schedule::stream(seed, "suite cluster root key");
        let mut bytes = [0; 32];
        for byte in &mut bytes {
            *byte = u8::try_from(keys.choose(256)).unwrap_or(0);
        }
        Self {
            api: Rc::new(Api::new(KeyMaterial::from_bytes(bytes))),
            nonces: Schedule::stream(seed, "suite front nonces"),
            store: store.to_owned(),
            book: Rc::new(RefCell::new(Book::default())),
            callers: vec![],
            order: Schedule::stream(seed, "suite front poll order"),
            next_caller: 0,
            tries_begun: 0,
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
            reads_a_status_at: None,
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
            reads_a_status_at: None,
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
        let mut book = self.book.borrow_mut();
        if !moved {
            book.stalls = book.stalls.saturating_add(1);
        }
        // An ask whose end no one heard in the time a node promises it, or in a run that took no step, ended unheard,
        // as the one client's own wait for an end does (`client::ask_to`).
        let now_ms = world.elapsed_ms();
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
        drop(book);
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
                    front_try: Some(ask.try_of),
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

    /// The clocks each shell reads, as the run has them now; and what each node a shell reads a status at says of
    /// itself, as a status reads it there (`OnNode::reports`). Only those nodes are read, since a read of every node
    /// after every transition would read each of its actors for nothing.
    fn read_clocks(&self, sim: &Sim<PlatformMachine>) {
        let world = sim.world();
        let mut book = self.book.borrow_mut();
        book.elapsed_ms = world.elapsed_ms();
        book.clocks = world
            .nodes()
            .iter()
            .map(|view| (view.id(), view.wall_ms().unwrap_or_else(|| world.elapsed_ms())))
            .collect();
        let reading: Vec<u64> = self
            .callers
            .iter()
            .filter_map(|calling| calling.reads_a_status_at)
            .collect();
        let mut said = BTreeMap::new();
        for view in world.nodes().iter().filter(|view| reading.contains(&view.id())) {
            let board = view.board();
            let served = served_on_board(&board);
            // A pointer this node adopted since the front last read it may move a held wait, as serve's pointer turns
            // tell its wait of each app its board newly says it serves.
            if let Some(before) = book.said.get(&view.id()) {
                let adopted: Vec<Moved> = served
                    .iter()
                    .filter(|app| !before.served.contains(app))
                    .map(|app| Moved::Adopted(app.actors.clone()))
                    .collect();
                book.heard_by_nodes(adopted.into_iter().map(|moved| (view.id(), moved)).collect());
            }
            let commit = view.kernel_commit().cloned();
            let actors = view.actor_reports();
            said.insert(
                view.id(),
                Said {
                    commit,
                    actors,
                    board,
                    served,
                },
            );
        }
        book.said = said;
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
                calling.reads_a_status_at = None;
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
            self.tries_begun = self.tries_begun.saturating_add(1);
            let on = OnNode {
                book: Rc::clone(&self.book),
                node,
                caller: calling.id,
                try_of: self.tries_begun,
                moves: calling.moves.clone(),
                nonce: self.nonce(),
                store: self.store.clone(),
            };
            let request = (calling.request)(world.elapsed_ms());
            let reads_a_status = matches!(
                route_of(&request.method, &request.path),
                Some(Route::Status { .. } | Route::AppStatus { .. })
            );
            calling.reads_a_status_at = reads_a_status.then_some(node);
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
    /// The node its try's shell reads a status at, while it goes on.
    reads_a_status_at: Option<u64>,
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
    /// How many transitions the run was asked for and took none, having nothing more to do: a wait ends at one.
    stalls: u64,
    /// The id the last ask took.
    last_ask: u64,
    /// What each node a shell reads a status at says of itself, by its number, as the front last read it.
    said: BTreeMap<u64, Said>,
    /// What the nodes heard that may move a status, in the order they heard it, by the node that heard it, while any
    /// status wait is held: none is kept while none is, so it holds nothing from before the earliest wait held now.
    moves: Vec<(u64, Moved)>,
    /// Each status wait held now, by its number, with where it began in `moves`.
    holds: BTreeMap<u64, usize>,
    /// The number the last status wait took.
    last_hold: u64,
}

impl Book {
    /// That this ask ended so, for its shell to take.
    pub fn ended(&mut self, id: u64, ended: AskEnded) {
        self.ended.insert(id, ended);
    }

    /// What these nodes heard that may move a status, for any status wait held now.
    pub fn heard_by_nodes(&mut self, heard: Vec<(u64, Moved)>) {
        if !self.holds.is_empty() {
            self.moves.extend(heard);
        }
    }
}

/// What a node a shell reads a status at says of itself, as the front read it: the kernel commit it runs, if it names
/// one (`NodeView::kernel_commit`), the simulator's word on each actor it has a place for and each start of this life
/// (`NodeView::actor_reports`), and its board, with each app it says it serves.
#[derive(Debug)]
struct Said {
    commit: Option<KernelCommit>,
    actors: Vec<ActorReport>,
    board: Vec<Row>,
    served: Vec<AppServed>,
}

/// Something a node heard that may move a status (S-CLUSTER-07), as a held status wait hears it on a real node: an
/// actor's start that ended, failed in its store, or was unloaded (`Node::start_hearing`), a commit of an actor its
/// program heard confirmed (`outside::start`'s `hear_commit`), or an app its board newly says it serves, by its app's
/// actors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moved {
    Start(String),
    Commit(String),
    Adopted(String),
}

impl Moved {
    fn as_heard(&self) -> NodeHeard<'_> {
        match self {
            Self::Start(actor) => NodeHeard::Start(actor),
            Self::Commit(actor) => NodeHeard::Commit(actor),
            Self::Adopted(actors) => NodeHeard::Adopted(actors),
        }
    }
}

/// What this event says a node heard that may move a status, if anything: the runtime tells whoever runs a node of
/// each start's end, each store's failure and each unload, and its program hears each commit it confirms, as serve's
/// hear them.
#[must_use]
pub fn moved_by(event: &Event) -> Option<(u64, Moved)> {
    match event {
        Event::StartEnded { node, actor } | Event::StoreFailed { node, actor } | Event::Unloaded { node, actor } => {
            Some((*node, Moved::Start(actor.clone())))
        }
        Event::CommitConfirmed { node, actor } => Some((*node, Moved::Commit(actor.clone()))),
        _ => None,
    }
}

/// An ask a shell made of its node, to be sent.
#[derive(Debug)]
struct Queued {
    id: u64,
    caller: u64,
    /// The try of its caller's request it was asked for.
    try_of: u64,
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
    /// Which try this is, by the front's count of them.
    try_of: u64,
    /// The actor of its caller's own move, if it asks one, and where its caller's first try went.
    moves: Option<(String, To)>,
    nonce: Nonce,
    /// Where admission journals its verdicts.
    store: String,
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
            try_of: self.try_of,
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

/// A status wait a shell holds (`?after=`): until its node hears something that may move what it reads, as `moved`
/// takes it, or the longest a wait is held passes on the run's clock (`STATUS_WAIT_HELD`), or the run, asked for a
/// transition, takes none, as the one client's wait ends then (`client::wait`).
struct Held<'a> {
    book: Rc<RefCell<Book>>,
    node: u64,
    moved: &'a dyn Fn(&NodeHeard<'_>) -> bool,
    /// Its number among the waits held.
    hold: u64,
    until_ms: u64,
    stalls: u64,
}

impl Future for Held<'_> {
    type Output = ();
    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<()> {
        let mut book = self.book.borrow_mut();
        let from = book.holds.get(&self.hold).copied().unwrap_or(book.moves.len());
        let heard = book.moves.get(from..).unwrap_or_default();
        let moved = heard
            .iter()
            .any(|(node, one)| *node == self.node && (self.moved)(&one.as_heard()));
        if !moved && book.elapsed_ms < self.until_ms && book.stalls <= self.stalls {
            return Poll::Pending;
        }
        book.holds.remove(&self.hold);
        if book.holds.is_empty() {
            book.moves.clear();
        }
        Poll::Ready(())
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
        false
    }
    fn carry_out(&self, _change: Journaled, _value: &[u8]) -> impl Future<Output = bool> {
        core::future::ready(false)
    }
    /// What admission journaled on this bundle in this app's place in the storm's store, as temper-serve's program
    /// reads the records under its stores' directory.
    fn verdicts_of(&self, asked: &Admitting, hash: &str) -> Option<Vec<VerdictRecord>> {
        Some(verdicts_among(hash, &apps::journaled(&self.store, &asked.store, hash)))
    }
    /// What this node says of itself to a status of these apps, as serve's does (`temper_host::status::node_report`):
    /// the simulated node's own word on its actors and its board, as the front read them once the run last moved, under
    /// the kernel commit it says it runs. One that names none says nothing, so the status answers that it can't (`503`).
    fn reports(&self, apps: &[String]) -> Option<Vec<NodeReport>> {
        let book = self.book.borrow();
        let said = book.said.get(&self.node)?;
        let commit = said.commit.clone()?;
        let report = node_report(self.node, commit, said.actors.clone(), (apps, &said.board));
        Some(vec![report])
    }
    /// A status wait, held while the run goes on under the seed's schedule, faults and all, until this node hears what
    /// `moved` takes or its longest hold passes (`Held`).
    fn hold_until(&self, moved: &dyn Fn(&NodeHeard<'_>) -> bool) -> impl Future<Output = ()> {
        let Milliseconds(longest) = STATUS_WAIT_HELD.value();
        let mut book = self.book.borrow_mut();
        book.last_hold = book.last_hold.saturating_add(1);
        let hold = book.last_hold;
        let from = book.moves.len();
        book.holds.insert(hold, from);
        Held {
            book: Rc::clone(&self.book),
            node: self.node,
            moved,
            hold,
            until_ms: book.elapsed_ms.saturating_add(longest),
            stalls: book.stalls,
        }
    }
    fn say(&self, _said: &str) {}
    fn heard_a_move(&self, _actor: &str, _ended: CallEnded<'_>) {}
}

/// A POST under a key of its own, under this credential if it presents one.
#[must_use]
pub fn post(route: &str, key: &str, credential: Option<&str>, body: &str) -> ApiRequest {
    request("POST", route, key, credential, body)
}

/// A request by this method, under this credential if it presents one: a POST under a key of its own, a read with
/// none, since reading again changes nothing.
#[must_use]
pub fn request(method: &str, route: &str, key: &str, credential: Option<&str>, body: &str) -> ApiRequest {
    let mut headers = vec![];
    if method == "POST" {
        headers.push(("Idempotency-Key".to_owned(), key.to_owned()));
    }
    if let Some(credential) = credential {
        headers.push(("Authorization".to_owned(), format!("Bearer {credential}")));
    }
    ApiRequest {
        method: method.to_owned(),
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
    let rest = value_of(answer, key)?.strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_owned())
}

/// The number an answer's JSON holds under this key, or none where it holds none (`null`).
#[must_use]
pub fn number(answer: &ApiAnswer, key: &str) -> Option<u64> {
    let rest = value_of(answer, key)?;
    let digits = rest.find(|digit: char| !digit.is_ascii_digit()).unwrap_or(rest.len());
    rest[..digits].parse().ok()
}

/// What follows this key's colon in an answer's JSON, from the first time it names the key.
fn value_of<'a>(answer: &'a ApiAnswer, key: &str) -> Option<&'a str> {
    let body = std::str::from_utf8(&answer.body).ok()?;
    let needle = format!(r#""{key}""#);
    let after = &body[body.find(&needle)?.saturating_add(needle.len())..];
    Some(after.trim_start().strip_prefix(':')?.trim_start())
}
