//! What the known-failing chain scenarios share: `chained.rs` as it stood before e1ffdf71d, 56a3ae8f6 and d831c113b
//! (history rows 38, 40 and 87), on today's code. A run is 2,400 steps with every fault kind at its usual weight and the
//! seed's rate and a draw on every transition, then its floors, with no more runs to meet them; and every node's view of a
//! log, a former holder's too, is walked against every head a caller was told, where `chained.rs` holds a former
//! holder's copy to the chain alone. The rest is `chained.rs`'s, as it stands.
//!
//! What the scenarios of a log's chain share: a small real app under the real door with one owner, the seed's workload of
//! moves, repeats, reads and an owner's ranges, and what is held of the chain wherever it shows.
//!
//! What a log holds is read from each node's own rows and from what a restore gave its holder, and what an answer named is
//! held against those by [`verify`], the function an owner's tool runs. A receipt and a read are kept only once their caller
//! has heard them, so what a holder's lost tail takes with it is no answer at all: only a head somebody was told has to hold.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Grantable, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::InputSchema;
use temper_ir::values::{Name, OpaqueId, Type};
use temper_kernel::MakesMachine;
use temper_kernel::chain::{CommitRange, Link, Verdict, chain_head, links_from_reply, verify};
use temper_kernel::commit::{CommitRecord, MoveMachine, MoveReply, MoveRequest};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, chain_head_named, read_outcome};
use temper_kernel::policy::{Authority, HeldGrant};
use temper_policy::machine_for;
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};

use crate::Ending;

/// A seed's run: enough moves for its faults to land among them, and through a recovery of what they left.
pub const STEPS: usize = 2_400;
/// The items of a run, each an actor of its own, so a takeover has a log of each to find.
pub const ITEMS: [&str; 3] = ["one", "two", "three"];
/// Who may read a range, by the app's one grant.
const OWNER: &str = "the-owner";
const SOMEONE: &str = "someone";
/// How long a caller of a last look waits for its answer: past any lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;
/// How many pages a last look reads of one log.
const MOST_PAGES: usize = 64;
/// How many times a last look asks.
const LAST_LOOK_ASKS: usize = 6;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn opaque(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, opaque(called), Some(opaque(called)))
}

fn sets_status(called: &str, sources: Sources, variant: &str) -> Action {
    Action {
        name: name(called),
        record: name("Item"),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: Expr::Variant {
                name: name(variant),
                payload: None,
            },
        }],
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn app() -> App {
    let either = || Sources::Statuses(vec![name("A"), name("B")]);
    let moves = ["Open", "Flip", "Back"]
        .iter()
        .map(|one| ActionRef(name(one)))
        .collect();
    App {
        records: vec![Record {
            name: name("Item"),
            fields: vec![Field {
                name: name("status"),
                ty: Type::Sum(["A", "B"].iter().map(|one| (name(one), None)).collect()),
                index: false,
                server_derived: false,
                personal_to: None,
                initial: None,
                elements_owned_by: None,
                third_party: None,
                short_lived: None,
                sentence: None,
            }],
            status: name("status"),
            status_sentences: BTreeMap::new().into(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![
                Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(CallerKind::Person),
                    what: What::Moves {
                        record: RecordRef(name("Item")),
                        actions: moves,
                    },
                    condition: None,
                },
                Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(CallerKind::Person),
                    what: What::Reads {
                        record: RecordRef(name("Item")),
                        fields: ReadFields::All,
                    },
                    condition: None,
                },
            ],
        },
        actions: vec![
            sets_status("Open", Sources::Absent, "A"),
            sets_status("Flip", either(), "B"),
            sets_status("Back", either(), "A"),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// The real machine under the real door, with its one owner's grant, as a host makes one.
#[derive(Debug)]
pub struct Items;
impl MakesMachine for Items {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        let owner = HeldGrant {
            holder: opaque(OWNER),
            gives: Grantable::Ownership,
        };
        machine_for(app(), Authority::of(vec![owner]), POLICY_WORK.value())
    }
}

/// What a run's chain has come to, for a scenario to hold its run to.
#[derive(Debug, Default)]
pub struct Reached {
    pub receipts: u64,
    pub repeats: u64,
    pub reads: u64,
    /// Ranges an owner read, walked as they came.
    pub ranges: u64,
    /// Views of a log walked against every head kept of it.
    pub walks: u64,
    /// Holders that came up from a restore on a log with a head kept.
    pub restores_with_a_head: u64,
    /// Times a log's position came to hold another entry than a view had shown, as a takeover over a lost tail leaves.
    pub tails_replaced: u64,
}

/// Which log a walk is of, which says what it can be held to.
#[derive(Clone, Copy, Debug)]
enum Seen {
    /// The log of the holder its owner record names, or a whole read with the faults over. All that any caller was told
    /// has to be there, since nothing was told until it was safe in the bucket.
    OfItsOwner,
    /// A node's own copy, once another holder has taken the actor. It may have stopped short of what a later holder told,
    /// but every head a caller was told that it reaches has to be there; once a restore has just given it its rows, it may
    /// not come up short of one either.
    OfAFormerHolder { restored: bool },
    /// What a holder gave a caller while others were being answered: a head told since may be past its end.
    InAnAnswer,
}

/// The rules of a log's chain, wherever it shows, and the workload that gives it something to hold.
#[derive(Debug, Default)]
pub struct Chained {
    /// Each log's heads, by position, as answers named them. Each was heard by its caller, so each has to hold.
    kept: BTreeMap<String, BTreeMap<u64, Vec<u8>>>,
    /// The bodies of ranges an owner asked for, and those of a caller who owns nothing.
    owners_ranges: BTreeSet<Vec<u8>>,
    strangers_ranges: BTreeSet<Vec<u8>>,
    /// Moves sent, to send one again.
    sent: Vec<(String, Vec<u8>)>,
    next_key: u64,
    /// Views to read again, at the next chance, which of those a holder's restore has just given it, and the epoch each
    /// node last held each actor under.
    unread: BTreeSet<(u64, String)>,
    restored: BTreeSet<(u64, String)>,
    held_under: BTreeMap<(u64, String), u64>,
    /// What each log's last view showed at each position, by node, to see a tail replaced.
    shown: BTreeMap<(String, u64), Vec<u8>>,
    /// The reply to a last look's ask.
    told: BTreeMap<Vec<u8>, Vec<u8>>,
    pub reached: Reached,
}

/// Each entry of these rows of a log, as the owner-only read would give it.
fn links_of(rows: &[(Vec<u8>, Vec<u8>)]) -> Result<Vec<Link>, String> {
    rows.iter()
        .map(|(key, row)| {
            let commit =
                CommitRecord::from_row(row).map_err(|why| format!("a row of the log does not read: {why:?}"))?;
            if *key != log_key(commit.position) {
                return Err(format!("position {} sits under another's key", commit.position));
            }
            Ok(Link {
                position: commit.position,
                previous: commit.previous_hash,
                sealed: row.clone(),
            })
        })
        .collect()
}

impl Chained {
    fn keep(&mut self, actor: &str, position: u64, head: Vec<u8>, what: &str) -> Result<(), String> {
        if head.is_empty() {
            return Err(format!("{what} of {actor} at position {position} names an empty head"));
        }
        let heads = self.kept.entry(actor.to_owned()).or_default();
        match heads.insert(position, head.clone()) {
            Some(earlier) if earlier != head => Err(format!(
                "{what} of {actor} names another head at position {position} than an answer named before it"
            )),
            _ => Ok(()),
        }
    }

    fn kept_of(&self, actor: &str) -> Vec<(u64, Vec<u8>)> {
        let heads = self.kept.get(actor).into_iter().flatten();
        heads.map(|(at, head)| (*at, head.clone())).collect()
    }

    /// What a walk of a log against every head kept of it comes to, on any view at all: every entry names the head of the
    /// one before it, and every head a caller was told is there. Which views may stop short of one: see [`Seen`].
    fn walked(&self, actor: &str, links: &[Link], seen: Seen, seen_as: &str) -> Result<(), String> {
        if let Some(first) = links.first()
            && first.position == 0
            && !first.previous.is_empty()
        {
            return Err(format!("{seen_as}: {actor}'s first entry names a previous hash"));
        }
        match verify(links, &self.kept_of(actor)) {
            Verdict::Holds => Ok(()),
            Verdict::Shorter(_) if matches!(seen, Seen::InAnAnswer | Seen::OfAFormerHolder { restored: false }) => {
                Ok(())
            }
            verdict => Err(format!("{seen_as}: {actor}'s log came to {verdict:?}")),
        }
    }

    /// What an answer to a move names.
    fn heard_a_move(&mut self, actor: &str, reply: &[u8]) -> Result<(), String> {
        let named = chain_head_named(CallEnded::Replied(reply));
        let position = match MoveReply::from_bytes(reply) {
            Ok(MoveReply::Applied { position }) => {
                self.reached.receipts += 1;
                position
            }
            Ok(MoveReply::Replayed { position }) => {
                self.reached.repeats += 1;
                position
            }
            Ok(MoveReply::Refused { .. }) | Err(_) => {
                return match named {
                    Some(head) => Err(format!(
                        "an answer that commits nothing on {actor} names the head {head:?}"
                    )),
                    None => Ok(()),
                };
            }
        };
        let Some(head) = named else {
            return Err(format!("the receipt of {actor} at position {position} names no head"));
        };
        self.keep(actor, position, head, "a receipt")
    }

    /// What an answer to a read names, at the position it says it reflects.
    fn heard_a_read(&mut self, actor: &str, reply: &[u8]) -> Result<(), String> {
        let named = chain_head_named(CallEnded::Replied(reply));
        let reflects = match read_outcome(actor, CallEnded::Replied(reply)) {
            ReadOutcome::Found { reflects, .. } | ReadOutcome::Absent { reflects } => reflects.position,
            ReadOutcome::Failed { .. } => None,
        };
        match (reflects, named) {
            (Some(position), Some(head)) => {
                self.reached.reads += 1;
                self.keep(actor, position, head, "a read")
            }
            (Some(position), None) => Err(format!(
                "a read of {actor} reflects position {position} and names no head"
            )),
            (None, Some(head)) => Err(format!(
                "a read of {actor} reflects no position and names the head {head:?}"
            )),
            (None, None) => Ok(()),
        }
    }

    /// What a range's answer holds, as a tool walks it.
    fn heard_a_range(&mut self, actor: &str, body: &[u8], reply: &[u8]) -> Result<(), String> {
        let links = links_from_reply(reply).map_err(|why| format!("a range of {actor} does not read: {why:?}"))?;
        match (self.owners_ranges.contains(body), links) {
            (true, Some(links)) => {
                self.reached.ranges += 1;
                self.walked(actor, &links, Seen::InAnAnswer, "a range an owner read")
            }
            (true, None) => Err(format!("a range of {actor} refused its owner")),
            (false, Some(_)) => Err(format!("a range of {actor} answered someone who owns nothing")),
            (false, None) => Ok(()),
        }
    }

    fn heard_an_answer(&mut self, actor: &str, body: &[u8], reply: &[u8]) -> Result<(), String> {
        self.told.insert(body.to_vec(), reply.to_vec());
        if self.owners_ranges.contains(body) || self.strangers_ranges.contains(body) {
            self.heard_a_range(actor, body, reply)
        } else if ReadRequest::from_bytes(body).is_ok() {
            self.heard_a_read(actor, reply)
        } else {
            self.heard_a_move(actor, reply)
        }
    }

    /// One of the seed's moves on one of the items.
    fn a_move(&mut self, rng: &mut Schedule) -> Request {
        self.next_key += 1;
        let item = ITEMS[rng.choose(ITEMS.len())];
        // An item nobody has been told of is opened, as often as that takes, and an opened one takes the rest.
        let action = if self.kept.contains_key(item) {
            ["Flip", "Back"][rng.choose(2)]
        } else {
            "Open"
        };
        let request = MoveRequest {
            action: name(action),
            record: opaque(item),
            input: vec![],
            principal: person(SOMEONE),
            key: format!("key-{}", self.next_key),
            trace_context: vec![],
            platform_positions: vec![],
        };
        let body = request.to_bytes().expect("a request of this app has a form");
        self.sent.push((item.to_owned(), body.clone()));
        Request {
            actor: item.to_owned(),
            body,
        }
    }

    /// The range of this log from here, for this caller.
    fn a_range(&mut self, actor: &str, who: &str, from: u64) -> Request {
        let range = CommitRange {
            principal: person(who),
            from,
        };
        let body = range.to_bytes().expect("a range has a form");
        if who == OWNER {
            self.owners_ranges.insert(body.clone());
        } else {
            self.strangers_ranges.insert(body.clone());
        }
        Request {
            actor: actor.to_owned(),
            body,
        }
    }

    /// One of the seed's asks: mostly a move, and else a repeat, a read, or a range for an owner or someone else.
    fn an_ask(&mut self, rng: &mut Schedule) -> Request {
        let item = ITEMS[rng.choose(ITEMS.len())];
        match rng.choose(10) {
            0 | 1 if !self.sent.is_empty() => {
                let (actor, body) = self.sent[rng.choose(self.sent.len())].clone();
                Request { actor, body }
            }
            2 => {
                let read = ReadRequest {
                    record: name("Item"),
                    id: opaque(item),
                    principal: person(SOMEONE),
                };
                Request {
                    actor: item.to_owned(),
                    body: read.to_bytes().expect("a read has a form"),
                }
            }
            3 => self.a_range(item, OWNER, 0),
            4 => self.a_range(item, SOMEONE, 0),
            _ => self.a_move(rng),
        }
    }
}

impl Scenario for Chained {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.an_ask(rng))
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, reply, .. } => self.heard_an_answer(actor, body, reply)?,
            Event::Finished { node, actor, epoch, .. } => {
                self.unread.insert((*node, actor.clone()));
                self.held_under.insert((*node, actor.clone()), *epoch);
            }
            Event::Restored { node, actor, epoch, .. } => {
                self.unread.insert((*node, actor.clone()));
                self.restored.insert((*node, actor.clone()));
                self.held_under.insert((*node, actor.clone()), *epoch);
                if self.kept.contains_key(actor) {
                    self.reached.restores_with_a_head += 1;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        for node in world.nodes() {
            for actor in node.actors() {
                let here = (node.id(), actor.clone());
                if !self.unread.contains(&here) {
                    continue;
                }
                let Some(rows) = node.rows(&actor, LOG_PREFIX)? else {
                    continue;
                };
                self.unread.remove(&here);
                let restored = self.restored.remove(&here);
                let seen_as = format!("node {}", node.id());
                let links = links_of(&rows).map_err(|why| format!("{seen_as}, {actor}: {why}"))?;
                let owner = world.owner_epoch(&actor);
                let seen = if owner.is_some() && owner == self.held_under.get(&here).copied() {
                    Seen::OfItsOwner
                } else {
                    Seen::OfAFormerHolder { restored }
                };
                self.walked(&actor, &links, seen, &seen_as)?;
                self.reached.walks += 1;
                for link in &links {
                    let shows = chain_head(&link.previous, &link.sealed);
                    let at = (actor.clone(), link.position);
                    if self.shown.get(&at).is_some_and(|before| *before != shows) {
                        self.reached.tails_replaced += 1;
                    }
                    self.shown.insert(at, shows);
                }
            }
        }
        Ok(())
    }
}

/// How a run under these rules goes: as a node runs, with the seed's faults on from its first step to its last, each kind
/// at its usual weight and the seed's rate, with a draw on every transition.
pub fn under_faults() -> Options {
    Options {
        steps: STEPS,
        ..Options::as_a_node_runs()
    }
}

/// A run's script stopped on this.
fn stopped(sim: &Sim<Items>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

impl Chained {
    /// With the faults over: what this read asks of this actor, from a node that is up. A last look goes this way, and asks
    /// again what a node that has just come back did not answer, as a read may.
    fn asked(&mut self, sim: &mut Sim<Items>, seed: u64, request: &Request) -> Result<Vec<u8>, Failure> {
        for _ in 0..LAST_LOOK_ASKS {
            let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
            let Some(from) = up.first().copied() else {
                return Err(stopped(sim, seed, "no node is up for a last look".to_owned()));
            };
            self.told.remove(&request.body);
            sim.send(from, &request.actor, &request.body, self)?;
            sim.drive(self, |_| true, |_| false)?;
            if !self.told.contains_key(&request.body) {
                sim.pass(PAST_ANY_LEASE_MS, &up, self)?;
            }
            if let Some(reply) = self.told.remove(&request.body) {
                return Ok(reply);
            }
        }
        let says = format!(
            "{} was asked {LAST_LOOK_ASKS} times with the faults over and said nothing",
            request.actor
        );
        Err(stopped(sim, seed, says))
    }

    /// What an owner's tool does at the end of a run: read each log whole, page by page, and walk it against every head
    /// anyone was told of it. Each entry the log's holder gives has to be there, and each head kept has to be reached.
    fn an_owner_walks_every_log(&mut self, sim: &mut Sim<Items>, seed: u64) -> Result<(), Failure> {
        for actor in ITEMS {
            let mut links = Vec::new();
            for _ in 0..MOST_PAGES {
                let from = links.last().map_or(0, |link: &Link| link.position + 1);
                let asked = self.a_range(actor, OWNER, from);
                let reply = self.asked(sim, seed, &asked)?;
                let page = links_from_reply(&reply).ok().flatten();
                let Some(page) = page.filter(|page| !page.is_empty()) else {
                    break;
                };
                links.extend(page);
            }
            self.walked(actor, &links, Seen::OfItsOwner, "an owner's tool, after the faults")
                .map_err(|why| stopped(sim, seed, why))?;
        }
        Ok(())
    }

    /// A last read of each log, so that what the walk below reaches is held against what a read names at its end.
    fn a_last_read_names_the_end(&mut self, sim: &mut Sim<Items>, seed: u64) -> Result<(), Failure> {
        for actor in ITEMS {
            let read = ReadRequest {
                record: name("Item"),
                id: opaque(actor),
                principal: person(SOMEONE),
            };
            let request = Request {
                actor: actor.to_owned(),
                body: read.to_bytes().expect("a read has a form"),
            };
            self.asked(sim, seed, &request)?;
        }
        Ok(())
    }
}

/// A seed's run of [`STEPS`] under its faults, and what a scenario holds of what it reached.
pub fn a_run(seed: u64, holds: fn(&Sim<Items>, &Reached) -> Result<(), String>) -> Ending {
    let mut checks = Chained::default();
    let mut sim = match Sim::<Items>::start(seed, under_faults(), &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = sim
        .run(&mut checks)
        .and_then(|()| sim.quiet(&mut checks))
        .and_then(|()| checks.a_last_read_names_the_end(&mut sim, seed))
        .and_then(|()| checks.an_owner_walks_every_log(&mut sim, seed))
        .and_then(|()| holds(&sim, &checks.reached).map_err(|why| stopped(&sim, seed, why)));
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
