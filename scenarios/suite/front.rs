//! The HTTP front of each node, as temper-serve runs production's API: production's own shell loop
//! (`temper_api::shell::answer`) on one node, its asks through that node's request handler by the one client, once each, as a
//! node's shell asks. Each request begins as serve's does, once: held at its node until the node is ready, then past
//! what the node asks of its grants before a request (`Sim::before_a_request`). Its nonces are serve's derivation
//! (`temper_host::request_nonce`). The listener and the HTTP framing are not run here (AGENTS.md, docs/DST-CLAIMS.md).
//! The verdicts it reads of a bundle are what the admission program journaled on it in that app's place in the
//! storm's store (apps.rs), as temper-serve's program reads its store: nothing of the route, of the shell's loop or of
//! admission's verdict is the suite's.
//!
//! Many requests are in flight at the fronts at once, as temper-serve answers each connection on a thread of its own:
//! each request's shell is a future of production's loop, and each caller's tries of its request are the one client's
//! (`client::Tries`). The front sends each ask a shell makes, once, as it makes it (or, where a scenario says so,
//! once the asks it goes with are made too: `Front::together`), and every shell and caller goes on after each
//! transition of the run, those that can in an order the seed draws (`Front::drive`). Nothing waits for another
//! request's end: two callers' moves of one record can be at their actor at once, from two nodes.
//!
//! While the run's faults are held (decision 207), the fronts send no try of a caller not marked as the install path's
//! (`temper_sim::HeldPass`, which only the storm's `install` makes, handed with its request): `Front::drive` fails the
//! run, naming the request, and each ask of a marked caller enters its node under the mark (`Sim::with_held_pass`), as
//! `Sim::call` and `Sim::send` take no other while the faults are held. Its canaries, run by
//! checks/60-no-phase-without-faults on storm seed 0, are in guard-canaries/runtime/: a move sent through `a_caller`,
//! which the guard's walk allows, and an ask straight through `Sim::call`, past the fronts.
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use temper_api::shell::{self, AskEnded, ShellsNode};
use temper_api::{
    Admitting, Api, ApiAnswer, ApiRequest, AskedFor, HookCheck, NodeHeard, Route, StatusHeard, StatusMoved,
    newly_served, route_of,
};
use temper_egress::secret::inbound::{self, Delivery as HookDelivery};
use temper_host::grants::heard_within_the_window;
use temper_host::modules::ActiveModules;
use temper_host::pointers::{board_key, wanted_by_a_wait};
use temper_host::request_nonce;
use temper_host::status::{node_report, served_on_board};
use temper_host::told::ToldStep;
use temper_ir::limits::{Caps, Milliseconds, STATUS_WAIT_HELD};
use temper_ir::verdict_record::VerdictRecord;
use temper_ir::views::{SpanId, TraceId};
use temper_kernel::admitted::verdicts_among;
use temper_kernel::caller::NodeClaims;
use temper_kernel::keys::KeyId;
use temper_kernel::outcome::CallEnded;
use temper_kernel::outside::Journaled;
use temper_kernel::platform::PlatformMachine;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::seal::{KeyBytes, KeyMaterial, Nonce};
use temper_kernel::status::{ActorReport, AppServed, KernelCommit, NodeReport};
use temper_kernel::{NodeRow, Row};
use temper_sim::{
    ASK_HEAR_ITS_END_MS, ASK_WITHIN_MS, Begun, Event, Failure, HeldPass, NodeVault, OnTheStore, Schedule, Sim,
};
use temper_wasm::ModuleHost;

use super::apps;
use super::invariant::{FrontTry, Heard};
use super::storm::Judge;
use crate::client::{self, Ask, Asks, To, Tries, Turn, Way};

/// The routes, as one cluster's program runs them, with the cluster's root key the seed draws, and where admission
/// journals what its operator admits; and every request in flight at the nodes' fronts.
pub struct Front {
    api: Rc<Api>,
    /// Loaded inbound verifying middleware per active app bundle, as temper-serve's shell caches them (`ActiveModules`).
    verifiers: Option<ActiveModules>,
    /// The cluster's root key, which each node's shell derives its nonces under, as serve's under its `--root-key`.
    root: KeyBytes,
    /// The name of the storm's store of admission's verdicts, which its nodes also read (`temper_sim::BundleStore::at`).
    pub store: String,
    /// What the shells in flight ask of their nodes, and what came of it.
    book: Rc<RefCell<Book>>,
    /// What each node's life keeps of what the cluster's log and its claimed tenants' logs answered, with that life, as
    /// serve's process keeps its own: a node's later life, or a node that is down, keeps none of an earlier one's.
    claims: Rc<RefCell<BTreeMap<u64, LifesClaims>>>,
    /// Each caller with a request in flight, its shell going on or its next try to come.
    callers: Vec<Calling>,
    /// The order in which the callers that can go on go on, the seed's.
    order: Schedule,
    /// The number the next caller takes.
    next_caller: u64,
    /// How many tries the callers have begun, each an HTTP request at a node's front.
    tries_begun: u64,
    /// The run's seed, which a failure of the fronts names.
    seed: u64,
    /// How many faults the run had drawn when the fronts last looked (`Sim::fired`), and the moment on the run's clock
    /// they first saw that many: a try's time to end counts from it (`Front::ends_within_the_bound`).
    faults_seen: (u64, u64),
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
    /// Whether any node's shell keeps an answer to this ask of this actor, fresh or not: what an ask made for its
    /// request alone (`Asking::for_the_request_alone`) never leaves behind.
    #[must_use]
    pub fn keeps(&self, actor: &str, body: &[u8]) -> bool {
        self.claims.borrow().values().any(|lifes| {
            [false, true]
                .into_iter()
                .any(|claim| lifes.claims.reply_to(actor, body, claim, |_| true).is_some())
        })
    }

    #[must_use]
    pub fn of(seed: u64, root: KeyBytes, store: &str, caps: Caps) -> Self {
        Self {
            api: Rc::new({
                let mut api = Api::new(KeyMaterial::from_bytes(root)).under_caps(caps);
                api.find_others_in(Box::new(apps::FoundIn(store.to_owned())));
                api
            }),
            verifiers: ModuleHost::new()
                .ok()
                .map(|host| ActiveModules::ticking_by(host.deadline_clock())),
            root,
            store: store.to_owned(),
            book: Rc::new(RefCell::new(Book::default())),
            claims: Rc::default(),
            callers: vec![],
            order: Schedule::stream(seed, "suite front poll order"),
            next_caller: 0,
            tries_begun: 0,
            seed,
            faults_seen: (0, 0),
        }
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
        (now_ms, pass): (u64, Option<HeldPass>),
    ) -> u64 {
        self.begin(Calling {
            id: 0,
            tries: Some(Tries::new(to, now_ms)),
            once_at: None,
            request,
            moves: moves.map(|actor| (actor.to_owned(), to)),
            shell: None,
            reads_a_status_at: None,
            tried: None,
            install: pass,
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
            tried: None,
            install: None,
        })
    }

    fn begin(&mut self, mut calling: Calling) -> u64 {
        self.next_caller = self.next_caller.saturating_add(1);
        calling.id = self.next_caller;
        self.callers.push(calling);
        self.next_caller
    }

    /// These callers' asks of this actor go to its node's request handler one after the other, in this order, once each has made
    /// one: an ask made sooner waits unsent until the rest are made, as a request's thread at serve's shell may be slow
    /// to reach its request handler. Only each caller's first ask of it waits, and one over before it made it lets the rest go.
    pub fn together(&self, actor: &str, callers: &[u64]) {
        self.book.borrow_mut().together = Some((actor.to_owned(), callers.to_vec()));
    }

    /// How many callers have a request in flight.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.callers.len()
    }

    /// One turn of the fronts: each ask a shell made is sent, once, at its node's request handler (or its shell's own way in), and
    /// kept among what the client is asking (`Judge::asking`) until its end is heard (`Judge::heard`) or the time a
    /// node promises an ask passes; and each caller that can go on goes on, in an order the seed draws, as far as it can
    /// without the run moving. If any caller is over, this says which, with its last try's answer, and the run has not
    /// moved. Otherwise, with any in flight, the run takes one transition under its faults (`stepped`).
    /// While the run's faults are held, only the install path's requests go out (decision 207): a caller begun without
    /// its mark, whatever way the code began it, fails the run here, before any try of it is sent.
    pub fn drive(&mut self, (sim, judge): (&mut Sim<PlatformMachine>, &mut Judge)) -> Result<Driven, Failure> {
        if sim.faults_held()
            && let Some(calling) = self.callers.iter().find(|calling| calling.install.is_none())
        {
            let world = sim.world();
            let request = (calling.request)(world.elapsed_ms());
            return Err(Failure {
                seed: self.seed,
                transition: world.transition(),
                message: format!(
                    "a storm request was sent before the faults began: {} {}, not a request of the install path \
                     (decision 207)",
                    request.method, request.path
                ),
                trace: sim.trace_hash(),
            });
        }
        let over = self.go_on((sim, judge))?;
        if !over.is_empty() || self.callers.is_empty() {
            return Ok(Driven { over, stepped: false });
        }
        self.ends_within_the_bound((&*sim, &*judge))?;
        self.hand_over_takes(judge);
        let before = sim.world().transition();
        sim.a_fronts_turn(judge)?;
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
            self.hand_over_takes(judge);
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
                let (moved, ended) = self.turn(&mut calling, &world, &mut judge.tried);
                went_on = went_on || moved;
                match ended {
                    Some(answer) => {
                        self.book.borrow_mut().over(calling.id);
                        over.push(Over {
                            caller: calling.id,
                            answer,
                        });
                    }
                    None => self.callers.push(calling),
                }
            }
            let told = std::mem::take(&mut self.book.borrow_mut().told);
            sim.said_by_its_front(told);
            let idle = {
                let book = self.book.borrow();
                book.queued.iter().all(|ask| book.held(ask)) && book.beginning.is_empty() && book.marks.is_empty()
            };
            if !went_on && idle {
                return Ok(over);
            }
        }
    }

    /// Every request at a node's front ends (task t-v2-front-request-no-bound): a try whose shell is still going
    /// `storm::wait_bound_of` after it began, and after the last fault the run drew, fails the run, naming the request
    /// and its asks. Each ask a shell makes ends within a node's promise to its caller (`unheard`), a held status wait
    /// is answered within `STATUS_WAIT_HELD`, and a request held for its node is told it never ran within
    /// `REQUEST_READ_WITHIN`, so a try still going after as long as temperd's quiet phase gives each wait on the run's
    /// clock (twelve leases, twice the widest skew and one ask's whole wait) is a shell that asks again without end. In
    /// production it would hold its caller and a thread of its node's listener for good (`REQUESTS_AT_ONCE`), and here
    /// the run would never end, so an ingress bug of that kind would hide as a hang. While the run draws faults, a node's
    /// life may end under a try and take it with it, so the time counts from the last fault drawn as well.
    fn ends_within_the_bound(&mut self, (sim, judge): (&Sim<PlatformMachine>, &Judge)) -> Result<(), Failure> {
        let world = sim.world();
        let now_ms = world.elapsed_ms();
        let drawn: u64 = sim.fired().values().sum();
        if drawn != self.faults_seen.0 {
            self.faults_seen = (drawn, now_ms);
        }
        let bound = super::storm::wait_bound_of(sim);
        for calling in &self.callers {
            let Some(one) = calling
                .shell
                .as_ref()
                .and(calling.tried)
                .and_then(|at| judge.tried.get(at))
            else {
                continue;
            };
            let from_ms = one.began_ms.max(self.faults_seen.1);
            if now_ms.saturating_sub(from_ms) <= bound {
                continue;
            }
            return Err(Failure {
                seed: self.seed,
                transition: world.transition(),
                message: format!(
                    "a request at node {}'s front never ended: try {} of caller {}, {} {}, began at {} ms and was still \
                     going at {now_ms} ms, {bound} ms past its start and the last fault the run drew ({from_ms} ms), \
                     the bound of every wait on the run's clock (storm::wait_bound_ms); its asks: {}",
                    one.node,
                    one.try_of,
                    one.caller,
                    one.request.method,
                    one.request.path,
                    one.began_ms,
                    asks_of_a_try(judge, one.try_of)
                ),
                trace: sim.trace_hash(),
            });
        }
        Ok(())
    }

    /// Each ask whose end no one heard in the time a node promises it, or, where the run was asked for a transition and
    /// took none (`moved` false), every ask going on, ended unheard: it looks before each transition it would wait on,
    /// so an ask whose time ran out while it was being sent waits on no transition more.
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

    /// Each end a shell has taken since the last time, handed to the judge, as it was taken (`Judge::taken`): before each
    /// send, and before each transition, so every look sees each one its shells have taken.
    fn hand_over_takes(&self, judge: &mut Judge) {
        judge.taken.append(&mut self.book.borrow_mut().taken);
    }

    /// Each request whose shell is to begin, begun at its node as serve's begins one, once (`Sim::before_a_request`: its
    /// listener's hold, and the node's asks of its grants before a request); then each ask the shells made, sent once, in
    /// the order they made them.
    fn send(&self, (sim, judge): (&mut Sim<PlatformMachine>, &mut Judge)) -> Result<(), Failure> {
        while let Some((try_of, node, life, caller)) = self.next_beginning() {
            // A try of the install path's caller begins at its node under that caller's mark (decision 207).
            let begun = match self.pass_of(caller) {
                Some(pass) => sim.with_held_pass(pass, |sim| sim.before_a_request(node, life, judge))?,
                None => sim.before_a_request(node, life, judge)?,
            };
            self.book.borrow_mut().begun.insert(try_of, begun);
        }
        let marks = std::mem::take(&mut self.book.borrow_mut().marks);
        for (on, (key, value), caller) in marks {
            sim.put_on_the_board(on, (&key, &value), caller);
        }
        loop {
            let Some(ask) = ({
                let world = sim.world();
                let mut book = self.book.borrow_mut();
                // A process that has ended sends nothing more of what its shells made.
                book.queued.retain(|ask| ask.life == process_up(&world, ask.node));
                book.next_to_send()
            }) else {
                return Ok(());
            };
            if !judge.actors.contains(&ask.actor) {
                judge.actors.push(ask.actor.clone());
            }
            let is = Asks::of(&ask.body);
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
                    made_at: ask.made_at,
                    made_mono: ask.made_mono,
                    asked_for: ask.asked_for,
                    front_request: Some(ask.caller),
                    front_try: Some(ask.try_of),
                },
                ask.node,
            );
            let sent = Ask {
                way: ask.way,
                actor: &ask.actor,
                body: &ask.body,
            };
            // An ask of the install path's caller enters its node under that caller's mark (decision 207), and one in a
            // request's trace enters its request handler in that trace.
            let call = match (self.pass_of(ask.caller), &ask.step) {
                (Some(pass), _) => sim.with_held_pass(pass, |sim| client::send_now(sim, judge, ask.node, sent))?,
                (None, Some(step)) => sim.call_in(ask.node, (&ask.actor, &ask.body), Some(step), judge)?,
                (None, None) => client::send_now(sim, judge, ask.node, sent)?,
            };
            judge.sent_as(call);
            sim.asked_by_a_shell(ask.caller, call, (&ask.actor, &ask.body));
            // Its time runs from here, once the request handler has handed it to its actor: `Sim::call` first asks the node's grants
            // and lists the actor's files, with the schedule going on, as serve's `Shell::ask` does before `Node::ask`,
            // whose own time begins only then.
            let until_ms = sim
                .world()
                .elapsed_ms()
                .saturating_add(ASK_WITHIN_MS)
                .saturating_add(ASK_HEAR_ITS_END_MS);
            self.book.borrow_mut().until.insert(ask.id, until_ms);
        }
    }

    /// The install path's mark of this caller, if it is that path's (`Calling::install`).
    fn pass_of(&self, caller: u64) -> Option<&HeldPass> {
        self.callers
            .iter()
            .find(|calling| calling.id == caller)
            .and_then(|calling| calling.install.as_ref())
    }

    /// The first request whose shell is to begin, taken off the queue: its try's number, its node, the life of the
    /// node it came to, and its caller.
    fn next_beginning(&self) -> Option<(u64, u64, Option<u64>, u64)> {
        let mut book = self.book.borrow_mut();
        (!book.beginning.is_empty()).then(|| book.beginning.remove(0))
    }

    /// The clocks each shell reads, and the vault each node's life keeps, as the run has them now. Once each
    /// transition, each node's board is read as serve's pointer turns read it, so each app it newly says it serves is
    /// told to its status waits. And what each node a shell reads a status at says of itself, as a status reads it
    /// there (`OnNode::reports`): only those nodes, since a read of every node after every transition would read each
    /// of its actors for nothing.
    fn read_clocks(&self, sim: &Sim<PlatformMachine>) {
        let world = sim.world();
        let mut book = self.book.borrow_mut();
        book.elapsed_ms = world.elapsed_ms();
        let nodes = world.nodes();
        book.clocks = nodes
            .iter()
            .map(|view| (view.id(), view.wall_ms().unwrap_or_else(|| world.elapsed_ms())))
            .collect();
        book.vaults = nodes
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
                life: view.life(),
            })
            .collect();
        let lives = book.lives.clone();
        self.claims
            .borrow_mut()
            .retain(|node, kept| lives.iter().any(|life| life.node == *node && life.boots == kept.boots));
        if book.boards_read_at != Some(world.transition()) {
            book.boards_read_at = Some(world.transition());
            for view in &nodes {
                let board = view.board();
                let served = served_on_board(&board);
                let before = book.served.remove(&view.id()).unwrap_or_default();
                let adopted: Vec<StatusMoved> = newly_served(&before, &served).collect();
                book.heard_by_nodes(adopted.into_iter().map(|moved| (view.id(), moved)).collect());
                book.served.insert(view.id(), served);
                book.boards.insert(view.id(), board);
            }
        }
        let reading: Vec<u64> = self
            .callers
            .iter()
            .filter_map(|calling| calling.reads_a_status_at)
            .collect();
        let mut said = BTreeMap::new();
        for view in nodes.iter().filter(|view| reading.contains(&view.id())) {
            let commit = view.kernel_commit().cloned();
            let actors = view.held_reports();
            said.insert(
                view.id(),
                Said {
                    commit,
                    actors,
                    board: view.board(),
                },
            );
        }
        book.said = said;
    }

    /// One caller goes on as far as it can without the run moving: whether it did anything, and its last try's answer
    /// if it is over.
    /// Each try it begins, and the answer each was shown, goes in `tried`, as its caller sees it.
    fn turn(
        &mut self,
        calling: &mut Calling,
        world: &temper_sim::World<'_>,
        tried: &mut Vec<FrontTry>,
    ) -> (bool, Option<Option<ApiAnswer>>) {
        let mut context = Context::from_waker(Waker::noop());
        let mut moved = false;
        loop {
            if let Some(shell) = calling.shell.as_mut() {
                // A process that has ended took its shells and their connections with it, whatever each waited on, so
                // its caller hears nothing, and its shell goes on no more.
                let went_to = calling.tried.and_then(|at| tried.get(at));
                let goes_on = went_to.is_some_and(|one| self.book.borrow().goes_on(one.node, one.life));
                let mut answer = None;
                if goes_on {
                    // What the shell begins in the run's outside world is the front's, and waits for the front's turns.
                    match world.as_the_front(|| shell.as_mut().poll(&mut context)) {
                        Poll::Ready(answered) => answer = Some(answered),
                        Poll::Pending => return (moved, None),
                    }
                }
                calling.shell = None;
                calling.reads_a_status_at = None;
                moved = true;
                if let Some(one) = calling.tried.take().and_then(|at| tried.get_mut(at)) {
                    one.answer.clone_from(&answer);
                    one.ended_in = process_up(world, one.node);
                    one.ended_ms = Some(world.elapsed_ms());
                }
                match (calling.tries.as_mut(), answer) {
                    (Some(tries), Some(answer)) => {
                        let again = unavailable(&answer);
                        tries.heard(answer, again, world.elapsed_ms());
                    }
                    (Some(tries), None) => tries.heard_nothing(world.elapsed_ms()),
                    (None, answer) => return (true, Some(answer)),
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
            let mut request = (calling.request)(world.elapsed_ms());
            // As serve's edge takes it (`Shell::edge`), but only for a request that came in a trace: one that came in
            // none, which serve starts a trace for, is in none here, so what every other run's moves hold is as it was.
            let step = in_its_trace(
                &mut request,
                temper_host::request_trace(&self.root, node, 0, self.tries_begun),
            );
            let on = OnNode {
                api: Rc::clone(&self.api),
                verifiers: self.verifiers.clone(),
                book: Rc::clone(&self.book),
                node,
                caller: calling.id,
                try_of: self.tries_begun,
                moves: calling.moves.clone(),
                root: self.root,
                store: self.store.clone(),
                keeps_a_vault: world.keeps_vaults(),
                vault: world.vault(node),
                life: self.book.borrow().life_of(node),
                claims: Rc::clone(&self.claims),
                began_in: Cell::new((0, 0)),
                step: step.clone(),
            };
            calling.tried = Some(tried.len());
            tried.push(FrontTry {
                caller: calling.id,
                try_of: self.tries_begun,
                node,
                request: request.clone(),
                answer: None,
                began_ms: world.elapsed_ms(),
                ended_ms: None,
                life: self.book.borrow().life_of(node),
                ended_in: None,
            });
            let reads_a_status = matches!(
                route_of(&request.method, &request.path),
                Some(Route::Status { .. } | Route::AppStatus { .. })
            );
            calling.reads_a_status_at = reads_a_status.then_some(node);
            let api = Rc::clone(&self.api);
            // As serve's listener hands a whole request to its shell, which asks its grants before it answers
            // (`Shell::answer`); one its listener held to its deadline is told so (`temper_api::http::not_ready`).
            calling.shell = Some(Box::pin(async move {
                if !on.begun().await {
                    return temper_api::http::not_ready();
                }
                let started = on.now_ms();
                let answer = shell::answer(&api, &on, &request).await;
                if let Some(step) = &step {
                    let at = (started, on.now_ms());
                    let mut book = on.book.borrow_mut();
                    let said = |view: &temper_ir::views::View<'_>| book.told.push((on.node, view.to_string()));
                    step.tell_a_request(at, (&request.method, answer.status), said);
                }
                answer
            }));
            moved = true;
        }
    }
}

/// What a try's shell asked, by actor in the order it first asked each, with how many times and how each ask ended:
/// those finished (`Judge::heard`), and those still going (`Judge::asking`).
fn asks_of_a_try(judge: &Judge, try_of: u64) -> String {
    let mut by_actor: Vec<(&str, [u64; 5])> = vec![];
    let finished = judge.heard.as_slice().iter().map(|heard| (heard, false));
    let going = judge.asking.iter().map(|heard| (heard, true));
    for (heard, still) in finished
        .chain(going)
        .filter(|(heard, _)| heard.front_try == Some(try_of))
    {
        let at = match by_actor.iter().position(|(actor, _)| *actor == heard.actor) {
            Some(at) => at,
            None => {
                by_actor.push((heard.actor.as_str(), [0; 5]));
                by_actor.len().saturating_sub(1)
            }
        };
        let kind = match (&heard.ended, still) {
            (_, true) => 4,
            (Some(Event::Answered { .. }), false) => 0,
            (Some(Event::NotAnswered { may_have_run, .. }), false) => {
                if *may_have_run {
                    1
                } else {
                    2
                }
            }
            (_, false) => 3,
        };
        if let Some((_, counts)) = by_actor.get_mut(at)
            && let Some(count) = counts.get_mut(kind)
        {
            *count = count.saturating_add(1);
        }
    }
    if by_actor.is_empty() {
        return "none".to_owned();
    }
    let words = ["replied", "may have run", "never ran", "no end heard", "going on"];
    by_actor
        .iter()
        .map(|(actor, counts)| {
            let ends: Vec<String> = counts
                .iter()
                .zip(words)
                .filter(|(count, _)| **count > 0)
                .map(|(count, word)| format!("{count} {word}"))
                .collect();
            format!("{actor} {} times ({})", counts.iter().sum::<u64>(), ends.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Which of this node's processes is up now, as the run counts them, not as the front last read them: none while the
/// node is down.
fn process_up(world: &temper_sim::World<'_>, node: u64) -> Option<u64> {
    let nodes = world.nodes();
    nodes
        .iter()
        .find(|view| view.id() == node)
        .map(temper_sim::NodeView::boots)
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
    /// The install path's mark, if it is that path's request (`temper_sim::HeldPass`), handed with the request: while
    /// the run's faults are held, a caller without it fails the run before any try of it is sent (`Front::drive`), and
    /// each ask of one with it enters its node under it (`Sim::with_held_pass`).
    install: Option<HeldPass>,
    /// Where its try going on is in the judge's record of the tries (`Judge::tried`).
    tried: Option<usize>,
}

/// What the shells in flight ask of their nodes, shared between each shell (`OnNode`), the front that sends their asks
/// and takes each transition (`Front::drive`), and the judge that hears their ends (`Judge::settle`).
#[derive(Debug, Default)]
pub struct Book {
    /// Each ask a shell made and the front has not sent yet, in the order the shells made them.
    queued: Vec<Queued>,
    /// Each row a held status wait put on its node's board and the front has not put there yet, with the node and the
    /// life of it the wait began in, and the wait's caller (`OnNode::hold_until`).
    marks: Vec<((u64, u64), Row, u64)>,
    /// What each ask sent came to, by its id, until its shell takes it.
    ended: BTreeMap<u64, AskEnded>,
    /// When each ask sent stops being awaited, by its id: the time a node promises an ask, and its end's, from when the
    /// request handler handed it to its actor.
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
    /// What each node a shell reads a status at says of itself, by its number, as the front last read it.
    said: BTreeMap<u64, Said>,
    /// What each node has heard that may move a status (`temper_api::StatusHeard`, as serve's keeps it: the latest, and
    /// how many), by its number.
    heard: BTreeMap<u64, StatusHeard>,
    /// What each node's board said it serves when the front last read it.
    served: BTreeMap<u64, Vec<AppServed>>,
    /// Each node's board when the front last read it, where a served request reads the pointer its node adopted.
    boards: BTreeMap<u64, Vec<Row>>,
    /// The transition at which the front last read every node's board.
    boards_read_at: Option<usize>,
    /// Each node up and how many processes it has had, as the front last read them, so one life is told from the next.
    lives: Vec<Life>,
    /// Each try whose shell is to begin, by the front's count of tries, at its node and the life of the node it came to,
    /// in the order they came.
    beginning: Vec<(u64, u64, Option<u64>, u64)>,
    /// How each try's beginning ended, by the front's count of tries, until its shell takes it.
    begun: BTreeMap<u64, Begun>,
    /// How many nonces each life of each node has made, by the node and its count of processes, as serve's shell counts
    /// its requests.
    nonces_made: BTreeMap<(u64, u64), u64>,
    /// How many of the shells' moments there have been, each the making of an ask or the taking of an end
    /// (`Heard::made_at`), and each end taken since the judge was last handed them, by its ask's id, with its moment.
    shell_moments: u64,
    taken: Vec<(u64, u64)>,
    /// Each span a shell's request told, by its node, for the front to say as that node's.
    told: Vec<(u64, String)>,
    /// The actor whose asks these callers send together, in this order, once each has made one (`Front::together`).
    together: Option<(String, Vec<u64>)>,
}

/// A node up, how many processes it has had, which tells its life from an earlier one's, and its monotonic clock, which
/// the window of what it heard counts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Life {
    node: u64,
    boots: u64,
    mono_ms: u64,
    /// The number its program drew as it began (`NodeView::life`).
    life: Option<u64>,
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

    /// Whether the process of this node a request came to still goes on, as the front last read them: not one that came
    /// while the node was down.
    fn goes_on(&self, node: u64, came_to: Option<u64>) -> bool {
        came_to.is_some() && self.life_of(node) == came_to
    }

    /// This node's monotonic clock, as the front last read it: none while it is down.
    fn mono_of(&self, node: u64) -> Option<u64> {
        self.lives
            .iter()
            .find(|life| life.node == node)
            .map(|life| life.mono_ms)
    }

    /// This ask is made and waits unsent for the other callers' asks it goes with (`Front::together`).
    fn held(&self, ask: &Queued) -> bool {
        let together = self.together.as_ref();
        together.is_some_and(|(actor, callers)| ask.actor == *actor && callers.contains(&ask.caller))
    }

    /// The first ask made that waits for no other: once every caller sending together has made its ask, those asks go
    /// first, in their order, and the hold is over.
    fn next_to_send(&mut self) -> Option<Queued> {
        if let Some((actor, callers)) = self.together.take() {
            let of = |queued: &[Queued], caller: &u64| {
                queued
                    .iter()
                    .position(|ask| ask.caller == *caller && ask.actor == actor)
            };
            if callers.iter().all(|caller| of(&self.queued, caller).is_some()) {
                let mut first = vec![];
                for caller in &callers {
                    first.extend(of(&self.queued, caller).map(|at| self.queued.remove(at)));
                }
                first.append(&mut self.queued);
                self.queued = first;
            } else {
                self.together = Some((actor, callers));
            }
        }
        let at = (self.queued.iter()).position(|ask| !self.held(ask))?;
        Some(self.queued.remove(at))
    }

    /// This caller is over, so no caller it was to send its asks with waits for it.
    fn over(&mut self, caller: u64) {
        if (self.together.as_ref()).is_some_and(|(_, callers)| callers.contains(&caller)) {
            self.together = None;
        }
    }

    /// That this ask ended so, for its shell to take.
    pub fn ended(&mut self, id: u64, ended: AskEnded) {
        self.ended.insert(id, ended);
    }

    /// What these nodes heard that may move a status, in the order they heard it, each told to its node's status waits.
    pub fn heard_by_nodes(&mut self, heard: Vec<(u64, StatusMoved)>) {
        for (node, moved) in heard {
            self.heard.entry(node).or_default().tell(moved);
        }
    }

    /// The clock this node's shells read, as the front last read it: its own wall clock, skew and all, or the run's for
    /// a node it has not read.
    fn clock_of(&self, node: u64) -> u64 {
        let own = self.clocks.iter().find(|(one, _)| *one == node);
        own.map_or(self.elapsed_ms, |(_, wall_ms)| *wall_ms)
    }
}

/// What a node a shell reads a status at says of itself, as the front read it: the kernel commit it runs, if it names
/// one (`NodeView::kernel_commit`), what its runtime says of each actor it has a place for (`NodeView::held_reports`),
/// and its board.
#[derive(Debug)]
struct Said {
    commit: Option<KernelCommit>,
    actors: Vec<ActorReport>,
    board: Vec<Row>,
}

/// What this event says a node heard that may move a status, if anything (S-CLUSTER-07): the runtime tells whoever runs
/// a node of each start's end, each store's failure and each unload, and its program hears each commit it confirms, as
/// serve's hear them.
#[must_use]
pub fn moved_by(event: &Event) -> Option<(u64, StatusMoved)> {
    match event {
        Event::StartEnded { node, actor } | Event::StoreFailed { node, actor } | Event::Unloaded { node, actor } => {
            Some((*node, StatusMoved::Start(actor.clone())))
        }
        Event::CommitConfirmed { node, actor } => Some((*node, StatusMoved::Commit(actor.clone()))),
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
    /// The life of its node its request came to.
    life: Option<u64>,
    way: Way,
    actor: String,
    body: Vec<u8>,
    to: To,
    /// The shells' moment it was made at, and its node's monotonic clock then (`Heard::made_at`).
    made_at: u64,
    made_mono: Option<u64>,
    /// What its shell made it for (`Heard::asked_for`).
    asked_for: AskedFor,
    /// The step of its shell's request, for an ask through its node's request handler in a request's trace.
    step: Option<ToldStep>,
}

/// This request's step at its node's edge, as serve's edge takes it (`Shell::edge`), if it came with one traceparent
/// that Trace Context reads: it then carries the traceparent of its own span, so all it causes is inside it.
fn in_its_trace(request: &mut ApiRequest, drawn: (TraceId, SpanId)) -> Option<ToldStep> {
    let sent = temper_api::trace_of(&request.headers);
    TraceId::of_traceparent(&sent)?;
    let step = ToldStep::of_a_request(&sent, drawn);
    request
        .headers
        .retain(|(name, _)| !name.eq_ignore_ascii_case("traceparent"));
    request.headers.push(("traceparent".to_owned(), step.traceparent()));
    Some(step)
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
    api: Rc<Api>,
    verifiers: Option<ActiveModules>,
    book: Rc<RefCell<Book>>,
    node: u64,
    /// The caller whose try this is.
    caller: u64,
    /// Which try this is, by the front's count of them.
    try_of: u64,
    /// The actor of its caller's own move, if it asks one, and where its caller's first try went.
    moves: Option<(String, To)>,
    /// The cluster's root key, which its nonces are derived under.
    root: KeyBytes,
    /// Where admission journals its verdicts.
    store: String,
    /// Whether the node was told of a vault, and the vault its life kept when the try began, which dies with that life
    /// as serve's dies with its process.
    keeps_a_vault: bool,
    vault: Option<NodeVault>,
    /// The life of the node when the try began, whose claims its shell reads and keeps to: a reply its shell hears after
    /// that life ended is not kept, as serve's shell ends with its process.
    life: Option<u64>,
    /// What each node's life keeps of what the cluster's log and its claimed tenants' logs answered (`Front::claims`).
    claims: Rc<RefCell<BTreeMap<u64, LifesClaims>>>,
    /// The life of its node its request began in and the number that life drew, once it has begun (`begun`): what its
    /// nonces are derived under, as serve's shell derives them under its own process's.
    began_in: Cell<(u64, u64)>,
    /// Its request's step, if its request came in a trace (`in_its_trace`), which each ask through its node's request handler is in.
    step: Option<ToldStep>,
}

impl OnNode {
    /// This work on the vault this node's life kept when the try began, polled while the run goes on, faults and all, for
    /// as long as a node promises the caller of an ask (`ASK_WITHIN_MS`, and `ASK_HEAR_ITS_END_MS` to hear its end), or
    /// until the run, asked for a transition, takes none. Not done if that life of the node ends meanwhile, since its
    /// vault's work dies with it.
    fn on_the_vault<T: Default>(&self, work: impl FnOnce(&NodeVault) -> OnTheStore<T>) -> Carrying<T> {
        let book = self.book.borrow();
        Carrying {
            book: Rc::clone(&self.book),
            node: self.node,
            carrying: self.vault.as_ref().map(|vault| (vault.clone(), work(vault))),
            until_ms: book
                .elapsed_ms
                .saturating_add(ASK_WITHIN_MS)
                .saturating_add(ASK_HEAR_ITS_END_MS),
            stalls: book.stalls,
        }
    }

    /// Its request begins at its node, once, in the life of the node it came to, as serve's listener hands it on and
    /// its shell asks its grants: the front begins it (`Front::send`), and this awaits how that ended.
    fn begun(&self) -> Beginning<'_> {
        self.book
            .borrow_mut()
            .beginning
            .push((self.try_of, self.node, self.life, self.caller));
        Beginning { on: self }
    }

    /// One ask, once, by this way in, for what its shell made it for: the front sends it, and this awaits its end.
    fn once(&self, way: Way, actor: &str, body: &[u8], asked_for: AskedFor) -> Awaiting {
        let mut book = self.book.borrow_mut();
        book.last_ask = book.last_ask.saturating_add(1);
        let id = book.last_ask;
        book.shell_moments = book.shell_moments.saturating_add(1);
        let (made_at, made_mono) = (book.shell_moments, book.mono_of(self.node));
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
            life: self.life,
            way,
            actor: actor.to_owned(),
            body: body.to_vec(),
            to,
            made_at,
            made_mono,
            asked_for,
            step: self.step.clone().filter(|_| way == Way::Intercept),
        });
        Awaiting {
            book: Rc::clone(&self.book),
            id,
        }
    }
}

/// How a request's beginning at its node ended, which the front tells and this takes. One whose node's life ended
/// first, before or after its node handed it on, is never over, and its caller hears nothing, as a dropped connection
/// tells it nothing.
struct Beginning<'a> {
    on: &'a OnNode,
}

impl Future for Beginning<'_> {
    /// Whether its node's listener handed it on, or else held it to its deadline.
    type Output = bool;
    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<bool> {
        let on = self.on;
        let mut book = on.book.borrow_mut();
        let begun = book.begun.remove(&on.try_of);
        // The life it began in, as the front last read the node: one gone since took the connection with it.
        let life = book
            .lives
            .iter()
            .find(|life| life.node == on.node && Some(life.boots) == on.life)
            .and_then(|life| Some((life.boots, life.life?)));
        match (begun, life) {
            (Some(Begun::Goes), Some(began_in)) => {
                on.began_in.set(began_in);
                Poll::Ready(true)
            }
            (Some(Begun::NotReady), _) => Poll::Ready(false),
            // The front ends it (`Front::turn`).
            (Some(Begun::Goes | Begun::Gone) | None, _) => Poll::Pending,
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
        let mut book = self.book.borrow_mut();
        match book.ended.remove(&self.id) {
            Some(ended) => {
                book.shell_moments = book.shell_moments.saturating_add(1);
                let at = book.shell_moments;
                book.taken.push((self.id, at));
                Poll::Ready(ended)
            }
            None => Poll::Pending,
        }
    }
}

/// A shell's wait, until the run's clock reaches `until_ms`, or the run, asked for a transition, takes none.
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

/// A shell's work on its node's vault, under way: over, not done (what `T::default` says: not carried out, not stored,
/// not read), once the node's life that kept that vault has ended, the time a node promises an ask has passed, or the
/// run, asked for a transition, took none.
struct Carrying<T> {
    book: Rc<RefCell<Book>>,
    node: u64,
    carrying: Option<(NodeVault, OnTheStore<T>)>,
    until_ms: u64,
    stalls: u64,
}

impl<T: Default> Future for Carrying<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<T> {
        let this = self.get_mut();
        let Some((kept, carrying)) = this.carrying.as_mut() else {
            return Poll::Ready(T::default());
        };
        // The life that kept the vault is looked at first: its work dies with it, whatever was under way.
        let book = this.book.borrow();
        let still = book.vaults.iter().any(|(node, now)| *node == this.node && now.is(kept));
        if !still {
            return Poll::Ready(T::default());
        }
        if let Poll::Ready(carried) = carrying.as_mut().poll(context) {
            return Poll::Ready(carried);
        }
        if book.elapsed_ms >= this.until_ms || book.stalls > this.stalls {
            return Poll::Ready(T::default());
        }
        Poll::Pending
    }
}

/// A status wait a shell holds (`?after=`), as serve's holds one: until what its node has heard since the wait last
/// looked may have moved what it reads, by production's rule (`temper_api::StatusHeard::still_holds`), or the longest a
/// wait is held passes on the node's own clock (`STATUS_WAIT_HELD`), or the run, asked for a transition, takes none. It
/// ends with its node's life, as serve's held thread dies with its process (`Front::turn`).
struct HeldWait<'a> {
    book: Rc<RefCell<Book>>,
    node: u64,
    moved: &'a dyn Fn(&NodeHeard<'_>) -> bool,
    /// How many things its node had heard when it last looked.
    looked: u64,
    until_ms: u64,
    stalls: u64,
}

impl Future for HeldWait<'_> {
    type Output = ();
    fn poll(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<()> {
        let held = self.get_mut();
        let book = held.book.borrow();
        let looked = match book.heard.get(&held.node) {
            Some(heard) => heard.still_holds(held.looked, held.moved),
            None => Some(held.looked),
        };
        let Some(looked) = looked else {
            return Poll::Ready(());
        };
        held.looked = looked;
        if book.clock_of(held.node) < held.until_ms && book.stalls <= held.stalls {
            return Poll::Pending;
        }
        Poll::Ready(())
    }
}

impl ShellsNode for OnNode {
    fn now_ms(&self) -> u64 {
        self.book.borrow().clock_of(self.node)
    }
    /// As serve's shell takes each nonce (`temper_host::request_nonce`): under the cluster's root key, for this node,
    /// the number the life its request began in drew, and how many nonces that life made before.
    fn nonce(&self) -> Nonce {
        let (boots, drawn) = self.began_in.get();
        let mut book = self.book.borrow_mut();
        let made = book.nonces_made.entry((self.node, boots)).or_default();
        let count = *made;
        *made = made.saturating_add(1);
        request_nonce(&self.root, self.node, drawn, count)
    }
    fn wait_ms(&self, ms: u64) -> impl Future<Output = ()> {
        let book = self.book.borrow();
        Until {
            book: Rc::clone(&self.book),
            until_ms: book.elapsed_ms.saturating_add(ms),
            stalls: book.stalls,
        }
    }
    fn ask(&self, actor: &str, body: &[u8], asked_for: AskedFor) -> impl Future<Output = AskEnded> {
        self.once(Way::Intercept, actor, body, asked_for)
    }
    fn ask_the_log(&self, log: &str, body: &[u8]) -> impl Future<Output = AskEnded> {
        // The shell asks its log only to carry out what a route's write applied (`shell::carried_out`).
        self.once(Way::Shell, log, body, AskedFor::TheRoute)
    }
    fn keeps_a_vault(&self) -> bool {
        self.keeps_a_vault
    }
    /// As serve's shell runs its vault's `carry_out` to its end (`on_the_vault`).
    fn carry_out(&self, change: Journaled, value: &[u8]) -> impl Future<Output = bool> {
        self.on_the_vault(|vault| vault.carrying(change, value.to_vec()))
    }
    /// As serve's shell runs its vault's `put_file`, polled as a carry-out is.
    fn store_file(&self, object: &str, bytes: &[u8]) -> impl Future<Output = bool> {
        self.on_the_vault(|vault| vault.storing(object.to_owned(), bytes.to_vec()))
    }
    /// As serve's shell runs its vault's `file`, polled as a carry-out is.
    fn file(&self, object: &str, size: u64) -> impl Future<Output = Option<Option<Vec<u8>>>> {
        self.on_the_vault(|vault| vault.fetching(object.to_owned(), size))
    }
    /// As serve's shell runs the simulation program in a process of its own: here the same program's function runs on the
    /// world's one thread, since the process is the I/O boundary, as the module host's is, and what it decides is that
    /// function's alone (S-READ-10).
    fn simulate(&self, request: &[u8]) -> impl Future<Output = Option<Vec<u8>>> {
        core::future::ready(Some(temper_simulate::answer(request)))
    }
    /// As serve's shell checks a delivery to an inbound route: through the route's verifying middleware in a fresh
    /// instance, opening any declared keys on the vault this node's life kept when the try began, as `carry_out` runs
    /// on it, and `None` if that life ends or the time a node promises an ask passes first.
    fn verifies(&self, control: &str, check: &HookCheck) -> impl Future<Output = Option<bool>> {
        let actor = match mint_running(control) {
            Ok(RunningScope::Actor(actor)) => Some(actor),
            Ok(RunningScope::PlatformLog(_)) | Err(_) => None,
        };
        let verifier = actor.as_ref().and_then(|actor| {
            self.verifiers
                .as_ref()?
                .verifier_of(&self.api, &actor.app(), &check.bundle, &check.middleware)
        });
        let keys = actor
            .as_ref()
            .and_then(|actor| check.keys(&KeyId::of_app(&actor.app())));
        let method = check.method.clone();
        let path = check.path.clone();
        let headers = check.headers.clone();
        let body = check.body.clone();
        let params = check.params.clone();
        let now_ms = check.now_ms;
        let carrying =
            match (verifier, keys) {
                (Some(verifier), Some(keys)) if keys.is_empty() => {
                    let delivery = HookDelivery {
                        method: &method,
                        path: &path,
                        headers: &headers,
                        body: &body,
                        params: &params,
                        now_ms,
                    };
                    Ok(inbound::verifies(&verifier, &[], &delivery))
                }
                (Some(verifier), Some(keys)) => Err(Some(self.on_the_vault(|vault| {
                    vault.verifying(verifier, keys, (method, path, headers, body, params, now_ms))
                }))),
                _ => Err(None),
            };
        async move {
            match carrying {
                Ok(verified) => Some(verified),
                Err(Some(carrying)) => carrying.await,
                Err(None) => None,
            }
        }
    }
    /// What admission journaled on this bundle in this app's place in the storm's store, as temper-serve's program
    /// reads the records under its stores' directory.
    fn verdicts_of(&self, asked: &Admitting, hash: &str) -> Option<Vec<VerdictRecord>> {
        Some(verdicts_among(hash, &apps::journaled(&self.store, &asked.store, hash)))
    }
    /// What this node says of itself to a status of these apps, as serve's does (`temper_host::status::node_report`):
    /// what its runtime says of each actor it has a place for, and its board, as the front read them once the run last
    /// moved, under the kernel commit it says it runs. One that names none says nothing, so the status answers that it
    /// can't (`503`).
    fn reports(&self, apps: &[String]) -> Option<Vec<NodeReport>> {
        let book = self.book.borrow();
        let said = book.said.get(&self.node)?;
        let commit = said.commit.clone()?;
        let report = node_report(self.node, commit, said.actors.clone(), (apps, &said.board));
        Some(vec![report])
    }
    fn heard_count(&self) -> u64 {
        self.book.borrow().heard.get(&self.node).map_or(0, StatusHeard::count)
    }
    /// A status wait, held while the run goes on under the seed's schedule, faults and all (`HeldWait`), with each app it
    /// has its node ask of marked on that node's board once it has counted what its node heard before, as serve's is: the
    /// front puts each mark there before it sends the next ask (`Front::send`). A wait on the list marks none.
    fn hold_until(
        &self,
        apps: &[String],
        since: Option<u64>,
        moved: &dyn Fn(&NodeHeard<'_>) -> bool,
    ) -> impl Future<Output = ()> {
        let Milliseconds(longest) = STATUS_WAIT_HELD.value();
        let mut book = self.book.borrow_mut();
        if let Some(life) = self.life {
            let marks = apps
                .iter()
                .map(|app| ((self.node, life), wanted_by_a_wait(app), self.caller));
            book.marks.extend(marks);
        }
        let looked = since.unwrap_or_else(|| book.heard.get(&self.node).map_or(0, StatusHeard::count));
        HeldWait {
            book: Rc::clone(&self.book),
            node: self.node,
            moved,
            looked,
            until_ms: book.clock_of(self.node).saturating_add(longest),
            stalls: book.stalls,
        }
    }
    fn heard_no_verdict(&self, _asked: &Admitting, _hash: &str) {}
    fn heard_a_move(&self, _actor: &str, _ended: CallEnded<'_>) {}
    /// As serve's: the pointer row on this node's board, as the front last read it.
    fn adopted_pointer(&self, control: &str) -> Option<Vec<u8>> {
        let key = board_key(&mint_running(control).ok()?, NodeRow::Pointer)?;
        let book = self.book.borrow();
        let board = book.boards.get(&self.node)?;
        board
            .iter()
            .find(|(at, _)| *at == key)
            .map(|(_, pointer)| pointer.clone())
    }
    /// As serve's: under the window by this node's own monotonic clock, through the host's one rule.
    fn kept(&self, actor: &str, body: &[u8], claim: bool) -> Option<Vec<u8>> {
        let mono_ms = self.book.borrow().mono_of(self.node)?;
        let kept = self.claims.borrow();
        let lifes = kept.get(&self.node)?;
        let fresh = |heard_ms| heard_within_the_window(heard_ms, mono_ms);
        (Some(lifes.boots) == self.life)
            .then(|| lifes.claims.reply_to(actor, body, claim, fresh))
            .flatten()
    }
    /// Stamped with when its ask was sent on this node's monotonic clock, as serve's shell stamps it.
    fn heard_reply(&self, actor: &str, body: &[u8], reply: &[u8], (claim, asked_ms): (bool, u64)) {
        let now = self.book.borrow().life_of(self.node);
        let Some(life) = self.life.filter(|life| now == Some(*life)) else {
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
        lifes.claims.heard(actor, body, reply, claim, asked_ms);
    }
    /// This node's monotonic clock as the simulator keeps it, read as the shell sends an ask.
    fn mono_ms(&self) -> u64 {
        self.book.borrow().mono_of(self.node).unwrap_or_default()
    }
}

/// A POST under a key of its own, under this credential if it presents one.
#[must_use]
pub fn post(route: &str, key: &str, credential: Option<&str>, body: &str) -> ApiRequest {
    request("POST", route, key, credential, body)
}

/// A request by this method, under this credential if it presents one, and under its key if it has one: a request that
/// changes nothing carries none.
#[must_use]
pub fn request(method: &str, route: &str, key: &str, credential: Option<&str>, body: &str) -> ApiRequest {
    let mut headers = vec![];
    if !key.is_empty() {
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

/// That an answer is done (200) and says a move's decision is unknown: `POST /api/authorize` decides each asked move at a
/// named position, and one whose record's actor was never heard is unavailable (S-READ-02), so no judge resends this as a
/// fault's answer: it breaks the run (task t-v2-authorize-200-with-nothing-decided).
#[must_use]
pub fn undecided(answer: &ApiAnswer) -> bool {
    done(answer) && String::from_utf8_lossy(&answer.body).contains(r#""unknown":true"#)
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
