//! `adoption-tie walk [rule ...]`, `adoption-tie stalls` and `adoption-tie long-look`: the adoption model against production's
//! `PointerTurns`.
//!
//! The model is `kernel/stateright/adoption-held`'s own source. The code is `temper_host::pointers::PointerTurns`, driven as
//! `keep_the_pointers` drives it (crates/temper-serve/src/bin/temper-serve.rs:806-848): a turn begins on the rows of a real
//! `temperd_execution::actor::NodeBoard`, and its work is taken one item at a time, puts and removes done on that board, each
//! ask answered and handed back with `heard`. What a turn reads of the node (`NodeFacts`) is the model's state. Between the
//! read and the work, the model's other steps write the board as the control actor's handler does: a Wants row naming the
//! head while the board's pointer row is behind it (`run_control`, control.rs:2487, read through `adopted_position`,
//! control.rs:2419), and a Counts row while the barrier row is behind the deploy asked about (`answer_of`, control.rs:2247-2258).
//! Those two tells are written here as the control actor writes them, not run through it.
//!
//! After every step the two must agree on the board's four rows, on whether a turn is still working, and on what the code's
//! `Pointers` keeps for the app (read off its `Debug`): adopted, wants, passed, the drain and the older life.
//!
//! `walk`: seeded walks of the model with its fixes out (the code at main), which must agree everywhere; then, for each
//! fix put back alone and for each rule named taken out, walks that must find the two apart. Exit 1 if either fails.
//! `stalls`: each property's shortest counterexample in the model at main, replayed step by step through the code, which then
//! turns on with time passing; it prints what the code owes at the end. Exit 1 if any is red in the code.
//! `long-look` (and `walk`, after its walks): an older life naming three times the actors a turn may read, and a deploy told
//! while the first look reads. Each turn's store reads must stay within `OLDER_LIFE_READS_PER_TURN`, since every app's swap
//! waits on them (a production node: 24,000 actors, its row 6 minutes behind a deploy), the deploy's ask must come on the next turn,
//! and the looks must still load every actor. Exit 1 if not.
//! `pass-listing` (and `walk`): a conversion pass whose listing never comes back whole lists at most once a
//! `POINTER_ASK_AGAIN`, not on each turn, since each listing pages the store and the turn's asks wait on it. Exit 1 if not.
//! `two-apps` (and `walk`): two apps on one node, X's every pointer ask failing, Y adopted with its answer asked; Y's answer
//! must come within ten `POINTER_ASK_AGAIN`s, since an app backing off after a failed ask holds no other app's look. Exit 1
//! if not.
#[path = "../../kernel/stateright/adoption-held/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/adoption-held/src/props.rs"]
mod props;

use model::{Adoption, Ended, FIXES, RULES, Standing, State, Step, Work};
use small::Small;
use stateright::Model;
use std::process::ExitCode;
use temper_host::pointers::{Asked, BoardApp, NodeFacts, NodeWork, OpenWork, PointerTurns, Standing as Stands, barrier_key, board_key, told_key};
use temper_ir::limits::{CONVERSION_PASS_AFTER, OLDER_LIFE_READS_PER_TURN, POINTER_ASK_AGAIN};
use temper_kernel::NodeRow;
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest, position_on_board};
use temper_kernel::scope::{RunningScope, mint_running};
use temperd_execution::actor::NodeBoard;

const WALKS: u64 = 400;
const LONGEST_WALK: usize = 80;
const SIZES: [&str; 5] = ["default", "restart", "polls", "two-deploys", "fresh"];
const STALL_SIZES: [&str; 3] = ["default", "restart", "two-deploys"];
const TENANT: u128 = 7;
const APP: u128 = 1;
/// How many turns the code takes after a replayed counterexample, with a retry's wait between each.
const TURNS_ON: usize = 200;

fn bundle(position: u8) -> String {
    format!("{:064x}", u64::from(position) + 1)
}

fn small_of(position: u64) -> Result<u8, String> {
    u8::try_from(position).map_err(|_| format!("position {position} is past the model's"))
}

/// What a turn reads of the node: the model's state, by the runtime's names.
struct Facts<'a> {
    s: &'a State,
    names: &'a [String],
    now_ms: u64,
    listing_fails: bool,
    /// The store reads the turn made for the older life: its listing and each owner record.
    reads: core::cell::Cell<usize>,
}

impl Facts<'_> {
    fn at(&self, actor: &str) -> Option<usize> {
        self.names.iter().position(|name| name == actor)
    }
}

impl NodeFacts for Facts<'_> {
    fn now_ms(&self) -> u64 {
        self.now_ms
    }
    fn open_work(&self, actor: &str) -> OpenWork {
        match (self.at(actor), self.s.handler) {
            (Some(1), Some(id)) => OpenWork { messages: [u64::from(id)].into_iter().collect(), no_caller: false },
            _ => OpenWork::default(),
        }
    }
    fn held_under(&self, prefix: &str) -> Vec<String> {
        let held = |at: &usize| matches!(self.s.actors[*at], Standing::Claimed | Standing::Stored);
        (0..self.names.len()).filter(held).map(|at| self.names[at].clone()).filter(|name| name.starts_with(prefix)).collect()
    }
    /// A failed listing is none (`facts::newest_under`).
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>> {
        self.reads.set(self.reads.get() + 1);
        if self.listing_fails {
            return None;
        }
        let named = |at: &usize| self.s.actors[*at] != Standing::Clean;
        Some((0..self.names.len()).filter(named).map(|at| self.names[at].clone()).filter(|name| name.starts_with(prefix)).collect())
    }
    fn standing(&self, actor: &str) -> Stands {
        self.reads.set(self.reads.get() + 1);
        match self.at(actor).map(|at| self.s.actors[at]) {
            Some(Standing::Older) => Stands::Older,
            Some(Standing::Claimed) => Stands::Claimed,
            Some(Standing::Stored) => Stands::Stored,
            Some(Standing::Clean) | None => Stands::Clean,
        }
    }
}

/// The production unit, on one life of one node.
struct Real {
    turns: PointerTurns,
    board: NodeBoard,
    control: RunningScope,
    app: BoardApp,
    names: Vec<String>,
    now_ms: u64,
    /// A wrong-kind reply is handed back for every other `NoReply`, a missing one for the rest.
    wrong_kind: bool,
    /// How many Wants rows the turn begun read, each of which it takes off by its own key.
    wants_read: usize,
    /// The store reads the turn begun made for the older life before handing out any work.
    older_reads: usize,
}

impl Real {
    fn new(actors: usize) -> Result<Self, String> {
        let prefix = format!("t{TENANT:032x}-a{APP:032x}-");
        let control_name = format!("{prefix}{CONTROL_ACTOR}");
        let control = mint_running(&control_name).map_err(|why| format!("{control_name}: {why:?}"))?;
        let RunningScope::Actor(handle) = &control else {
            return Err(String::from("a control actor's name is no actor's"));
        };
        let app = BoardApp::of(&handle.app());
        let mut names = vec![control_name];
        names.extend((1..actors).map(|at| format!("{prefix}member-{at}")));
        Ok(Self { turns: PointerTurns::default(), board: NodeBoard::default(), control, app, names, now_ms: 1_000_000, wrong_kind: false, wants_read: 0, older_reads: 0 })
    }

    fn key(&self, row: NodeRow) -> Result<Vec<u8>, String> {
        board_key(&self.control, row).ok_or_else(|| String::from("the control actor has no board"))
    }

    /// The Wants rows on the board, each keyed by its position (`told_key`).
    fn wants_rows(&self) -> Result<Vec<Vec<u8>>, String> {
        let kind = self.key(NodeRow::Wants)?;
        Ok(self.board.rows().into_iter().map(|(key, _)| key).filter(|key| key.starts_with(&kind)).collect())
    }

    /// The highest position the board's Wants rows name, as a turn reads them.
    fn wants(&self) -> Result<Option<u8>, String> {
        let named = self.wants_rows()?.into_iter().filter_map(|key| self.board.get(&key)).filter_map(|value| position_on_board(&value));
        named.max().map(small_of).transpose()
    }

    fn position_of(&self, row: NodeRow) -> Result<Option<u8>, String> {
        let Some(value) = self.board.get(&self.key(row)?) else {
            return Ok(None);
        };
        match row {
            NodeRow::Pointer => match ControlReply::from_bytes(&value).map_err(|why| format!("{why:?}"))? {
                ControlReply::Pointer { position, .. } => small_of(position).map(Some),
                other => Err(format!("the pointer row says {other:?}")),
            },
            _ => position_on_board(&value).map(small_of).transpose(),
        }
    }

    fn barrier(&self) -> Result<Option<u8>, String> {
        self.board.get(&barrier_key(&self.app)).map(|value| position_on_board(&value).map(small_of).transpose()).transpose().map(Option::flatten)
    }

    /// `run_control`'s tell, as the control actor's handler makes it: Wants names the head while the pointer row is behind.
    fn control_tells(&self, head: u8) -> Result<(), String> {
        if self.position_of(NodeRow::Pointer)? < Some(head) {
            let value = u64::from(head).to_be_bytes();
            self.board.put(&told_key(&self.control, NodeRow::Wants, &value).ok_or("no key for a Wants row")?, &value);
        }
        Ok(())
    }

    /// The code's next work item, in the model's terms, done on the board as `keep_the_pointers` does it, an ask ending as
    /// `ended` says with the control actor at `head`.
    fn work(&mut self, ended: Ended, head: u8) -> Result<Work, String> {
        let one = self.turns.next_work().ok_or("the code's turn has no work left")?;
        let pointer = self.key(NodeRow::Pointer)?;
        let wants = self.key(NodeRow::Wants)?;
        let counts = self.key(NodeRow::Counts)?;
        let barrier = barrier_key(&self.app);
        // The swap waits on no look at the older life: a turn that moves the row or asks for it read nothing for it first.
        // A read is a store round trip, and one for each of an app's 24,000 actors held a production node's row 6 minutes behind.
        let swap = matches!(&one, NodeWork::Ask { .. }) || matches!(&one, NodeWork::Put { key, .. } if *key == pointer);
        if swap && self.older_reads > 0 {
            return Err(format!("the turn that hands out {one:?} made {} store reads for the older life first", self.older_reads));
        }
        Ok(match one {
            NodeWork::Put { key, value } if key == pointer => {
                self.board.put(&key, &value);
                match ControlReply::from_bytes(&value).map_err(|why| format!("{why:?}"))? {
                    ControlReply::Pointer { position, .. } => Work::PutPointer(small_of(position)?),
                    other => return Err(format!("the turn puts a pointer row of {other:?}")),
                }
            }
            NodeWork::Put { key, value } if key == barrier => {
                self.board.put(&key, &value);
                Work::PutBarrier(position_on_board(&value).map(small_of).transpose()?.ok_or("a barrier row of no position")?)
            }
            NodeWork::Put { key, .. } => return Err(format!("the turn puts {}", String::from_utf8_lossy(&key))),
            NodeWork::Remove { key } => {
                self.board.remove(&key);
                if key == counts {
                    Work::RemoveCounts
                } else if key.starts_with(&wants) {
                    // The model's one step: each key the turn read goes, and nothing else, so nothing comes between them.
                    for _ in 1..self.wants_read {
                        match self.turns.next_work() {
                            Some(NodeWork::Remove { key }) if key.starts_with(&wants) => self.board.remove(&key),
                            other => return Err(format!("the turn read {} Wants rows and then does {other:?}", self.wants_read)),
                        }
                    }
                    Work::RemoveWants { read: 0 }
                } else {
                    return Err(format!("the turn takes off {}", String::from_utf8_lossy(&key)));
                }
            }
            NodeWork::Load { actor } => {
                let at = self.names.iter().position(|name| *name == actor).ok_or_else(|| format!("the turn loads {actor}"))?;
                Work::Load(u8::try_from(at).map_err(|_| "too many actors")?)
            }
            NodeWork::Ask { asked, actor, body } => {
                let pointer_ask = ControlRequest::Pointer.to_bytes().map_err(|why| format!("{why:?}"))?;
                if actor != self.names[0] || body != pointer_ask {
                    return Err(format!("the turn asks {actor} something other than the pointer"));
                }
                let Asked::Pointer { wanted, .. } = asked else {
                    return Err(String::from("the turn asks for a conversion"));
                };
                let reply = |position: u8| {
                    ControlReply::Pointer { bundle: bundle(position), position: u64::from(position) }.to_bytes().map_err(|why| format!("{why:?}"))
                };
                match ended {
                    Ended::Done => {
                        self.control_tells(head)?;
                        self.turns.heard(Some(reply(head)?));
                    }
                    Ended::NoReply => {
                        self.control_tells(head)?;
                        self.wrong_kind = !self.wrong_kind;
                        let other = ControlReply::Waiting { position: u64::from(head) }.to_bytes().map_err(|why| format!("{why:?}"))?;
                        self.turns.heard(self.wrong_kind.then_some(other));
                    }
                    Ended::NeverRan => self.turns.heard(None),
                }
                Work::Ask { wanted: wanted.map(small_of).transpose()? }
            }
        })
    }
}

/// What the code's `Pointers` keeps for the app, read off its `Debug`.
#[derive(Debug, PartialEq, Eq)]
struct Kept {
    adopted: Option<u8>,
    wants: Option<u8>,
    passed: Option<u8>,
    drain_unread: bool,
    settled: bool,
}

fn option_after(text: &str, field: &str) -> Result<Option<u8>, String> {
    let at = text.find(&format!(" {field}: ")).ok_or_else(|| format!("the code keeps no {field}: {text}"))?;
    let rest = &text[at + field.len() + 3..];
    if rest.starts_with("None") {
        return Ok(None);
    }
    let inner = rest.strip_prefix("Some(").ok_or_else(|| format!("{field} reads as {rest}"))?;
    let end = inner.find(')').ok_or_else(|| format!("{field} reads as {rest}"))?;
    inner[..end].parse::<u64>().map_err(|_| format!("{field} reads as {rest}")).and_then(small_of).map(Some)
}

fn flag_after(text: &str, field: &str) -> Result<bool, String> {
    let at = text.find(&format!(" {field}: ")).ok_or_else(|| format!("the code keeps no {field}: {text}"))?;
    Ok(text[at + field.len() + 3..].starts_with("true"))
}

fn kept(turns: &PointerTurns) -> Result<Kept, String> {
    let text = format!("{turns:?}");
    if text.contains("apps: {}") {
        return Ok(Kept { adopted: None, wants: None, passed: None, drain_unread: false, settled: false });
    }
    Ok(Kept {
        adopted: option_after(&text, "adopted")?,
        wants: option_after(&text, "wants")?,
        passed: option_after(&text, "passed")?,
        drain_unread: flag_after(&text, "drain_unread")?,
        settled: text.contains("older_life: Some({})"),
    })
}

fn agree(t: &State, real: &Real) -> Result<(), String> {
    let rows = (
        real.position_of(NodeRow::Pointer)?,
        real.barrier()?,
        real.wants()?,
        real.board.get(&real.key(NodeRow::Counts)?).is_some(),
    );
    let model_rows = (t.board.pointer, t.board.barrier, t.board.wants, t.board.counts);
    if rows != model_rows {
        return Err(format!("the board (pointer, barrier, wants, counts): the model's {model_rows:?}, the code's {rows:?}"));
    }
    if real.turns.is_turning() == t.node.work.is_empty() {
        return Err(format!("the model's turn has {:?} left, and the code's is turning {}", t.node.work, real.turns.is_turning()));
    }
    let code = kept(&real.turns)?;
    let model = Kept { adopted: t.node.adopted, wants: t.node.wants, passed: t.node.passed, drain_unread: t.node.drain_unread, settled: t.node.settled };
    if code != model {
        return Err(format!("what the node keeps: the model's {model:?}, the code's {code:?}"));
    }
    Ok(())
}

/// One step of the model's, and the code's same step.
fn step_both(m: &Adoption, s: &State, step: Step, real: &mut Real) -> Result<State, String> {
    let t = m.next_state(s, step).ok_or("the model cannot take it")?;
    match step {
        Step::Turn { listing_fails } => {
            let board = real.board.rows();
            real.wants_read = real.wants_rows()?.len();
            let facts = Facts { s, names: &real.names, now_ms: real.now_ms, listing_fails, reads: 0.into() };
            real.turns.begin(&board, &facts).map_err(|why| format!("the code's turn said {}", why.0))?;
            real.older_reads = facts.reads.get();
        }
        Step::Work(ended) => {
            let done = real.work(ended, s.head)?;
            let front = s.node.work[0];
            let same = match (front, done) {
                (Work::RemoveWants { .. }, Work::RemoveWants { .. }) => true,
                (a, b) => a == b,
            };
            if !same {
                return Err(format!("the model's turn does {front:?} and the code's {done:?}"));
            }
        }
        Step::Tick => real.now_ms += POINTER_ASK_AGAIN.value().0 + 1,
        Step::Deploy | Step::Request => real.control_tells(t.head)?,
        Step::AskAnswer => {
            if real.barrier()? < Some(t.head) {
                real.board.put(&real.key(NodeRow::Counts)?, &[]);
            }
            real.control_tells(t.head)?;
        }
        Step::Restart => {
            real.turns = PointerTurns::default();
            real.board = NodeBoard::default();
        }
        Step::Starts(_) | Step::Stores(_) | Step::Stops(_) | Step::HandlerBegins | Step::HandlerEnds => {}
    }
    agree(&t, real)?;
    Ok(t)
}

/// A seeded walk; the first step where the two differ, with the walk to it.
fn walk(m: &Adoption, seed: u64) -> Result<usize, (usize, String)> {
    let mut s = m.init_states().remove(0);
    let mut real = Real::new(s.actors.len()).map_err(|why| (0, why))?;
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut draw = move |range: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % range.max(1) as u64) as usize
    };
    let mut taken = vec![];
    for _ in 0..LONGEST_WALK {
        let mut steps = vec![];
        m.actions(&s, &mut steps);
        let can_go: Vec<Step> = steps.iter().copied().filter(|step| m.next_state(&s, *step).is_some_and(|t| t != s)).collect();
        if can_go.is_empty() {
            break;
        }
        // Mostly what moves something, and sometimes anything the model can take, so an idle turn is asked of the code too.
        let can_take: Vec<Step> = steps.iter().copied().filter(|step| m.next_state(&s, *step).is_some()).collect();
        let among = if draw(5) == 0 { &can_take } else { &can_go };
        let step = among[draw(among.len())];
        taken.push(step);
        s = step_both(m, &s, step, &mut real).map_err(|why| (taken.len(), format!("seed {seed}: {step:?}: {why}\n  after {taken:?}")))?;
    }
    Ok(taken.len())
}

/// Every walk at every size; the shortest difference found, if any.
fn walks(without: &[&'static str]) -> Result<usize, String> {
    let mut steps = 0;
    let mut shortest: Option<(usize, String)> = None;
    for size in SIZES {
        let Some(mut m) = Adoption::at(size, &[], None) else {
            return Err(format!("no size {size}"));
        };
        m.without = without.to_vec();
        for seed in 1..=WALKS {
            match walk(&m, seed) {
                Ok(n) => steps += n,
                Err((n, why)) => {
                    if shortest.as_ref().is_none_or(|(k, _)| n < *k) {
                        shortest = Some((n, format!("{size} {why}")));
                    }
                }
            }
        }
    }
    match shortest {
        Some((_, why)) => Err(why),
        None => Ok(steps),
    }
}

/// One turn of the code on the model's state, every work item done, the asks answered at `head`: its reads for the older life
/// and its work.
fn turn_through(real: &mut Real, s: &State, head: u8) -> Result<(usize, Vec<Work>), String> {
    let board = real.board.rows();
    real.wants_read = real.wants_rows()?.len();
    let facts = Facts { s, names: &real.names, now_ms: real.now_ms, listing_fails: false, reads: 0.into() };
    real.turns.begin(&board, &facts).map_err(|why| why.0)?;
    real.older_reads = facts.reads.get();
    let mut done = vec![];
    while real.turns.is_turning() {
        done.push(real.work(Ended::Done, head)?);
    }
    Ok((real.older_reads, done))
}

fn long_look() -> Result<String, String> {
    let bound = usize::try_from(OLDER_LIFE_READS_PER_TURN.value().0).map_err(|_| "a bound past usize")?;
    let actors = 3 * bound;
    let m = Adoption::at("default", &[], None).ok_or("no size default")?;
    let mut s = m.init_states().remove(0);
    s.actors = vec![Standing::Older; actors];
    // The control actor answers, so it is stored (`start_control`).
    s.actors[0] = Standing::Stored;
    let mut real = Real::new(actors)?;
    // Position 1 adopted, and then an ask for its answer.
    real.control_tells(1)?;
    turn_through(&mut real, &s, 1)?;
    turn_through(&mut real, &s, 1)?;
    real.board.put(&real.key(NodeRow::Counts)?, &[]);
    let (first, mut done) = turn_through(&mut real, &s, 1)?;
    // A deploy committed while that turn read: its swap waited on each of them.
    real.control_tells(2)?;
    let (_, then) = turn_through(&mut real, &s, 2)?;
    if first > bound {
        return Err(format!("the turn a deploy was told during made {first} store reads for the older life, and its swap waited on each; at most {bound}"));
    }
    if !then.iter().any(|one| matches!(one, Work::Ask { .. })) {
        return Err(format!("the turn after the deploy was told did {then:?}, and no ask for the pointer"));
    }
    done.extend(then);
    let mut turns = 2;
    let loaded = |done: &[Work]| done.iter().filter_map(|one| if let Work::Load(at) = one { Some(*at) } else { None }).collect::<std::collections::BTreeSet<u8>>();
    while loaded(&done).len() + 1 < actors && turns < actors {
        let (reads, work) = turn_through(&mut real, &s, 2)?;
        if reads > bound {
            return Err(format!("a turn made {reads} store reads for the older life; at most {bound}"));
        }
        done.extend(work);
        turns += 1;
    }
    let reached = loaded(&done).len();
    if reached + 1 < actors {
        return Err(format!("the looks loaded {reached} of the {} actors the older life names in {turns} turns", actors - 1));
    }
    Ok(format!("{actors} actors, {first} store reads in the turn a deploy was told during, its ask on the next turn, every actor loaded in {turns} turns of at most {bound} reads each"))
}

/// A pass for a deploy adopted, its listing never whole: the turns over one `POINTER_ASK_AGAIN` list at most once.
fn pass_listing() -> Result<String, String> {
    let m = Adoption::at("default", &[], None).ok_or("no size default")?;
    let s = m.init_states().remove(0);
    let mut real = Real::new(s.actors.len())?;
    let reply = ControlReply::Pointer { bundle: bundle(1), position: 1 }.to_bytes().map_err(|why| format!("{why:?}"))?;
    // One turn of the code, its work done on the board, every ask answered with the pointer at 1: its listings.
    let turn = |real: &mut Real, listing_fails: bool| -> Result<usize, String> {
        let facts = Facts { s: &s, names: &real.names, now_ms: real.now_ms, listing_fails, reads: 0.into() };
        real.turns.begin(&real.board.rows(), &facts).map_err(|why| why.0)?;
        while let Some(one) = real.turns.next_work() {
            match one {
                NodeWork::Put { key, value } => real.board.put(&key, &value),
                NodeWork::Remove { key } => real.board.remove(&key),
                NodeWork::Load { .. } => {}
                NodeWork::Ask { .. } => real.turns.heard(Some(reply.clone())),
            }
        }
        real.now_ms += PointerTurns::every_ms();
        Ok(facts.reads.get())
    };
    real.control_tells(1)?;
    turn(&mut real, false)?;
    turn(&mut real, false)?;
    let deploy = 1_u64.to_be_bytes();
    real.board.put(&told_key(&real.control, NodeRow::Pass, &deploy).ok_or("no key for a Pass row")?, &deploy);
    turn(&mut real, false)?;
    real.now_ms += CONVERSION_PASS_AFTER.value().0;
    let (until, mut listings, mut turns) = (real.now_ms + POINTER_ASK_AGAIN.value().0, 0, 0);
    while real.now_ms < until {
        listings += turn(&mut real, true)?;
        turns += 1;
    }
    let said = format!("{listings} listings in {turns} turns over {} ms, its listing never whole", POINTER_ASK_AGAIN.value().0);
    if listings == 1 { Ok(said) } else { Err(said) }
}

/// What a turn reads of a node holding two apps: each actor named is stored by this life, and nothing is open.
struct TwoApps<'a> {
    names: &'a [String],
    now_ms: u64,
}

impl NodeFacts for TwoApps<'_> {
    fn now_ms(&self) -> u64 {
        self.now_ms
    }
    fn open_work(&self, _: &str) -> OpenWork {
        OpenWork::default()
    }
    fn held_under(&self, _: &str) -> Vec<String> {
        vec![]
    }
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>> {
        Some(self.names.iter().filter(|name| name.starts_with(prefix)).cloned().collect())
    }
    fn standing(&self, _: &str) -> Stands {
        Stands::Stored
    }
}

/// App X's control actor fails every pointer ask, as one that fails for good does (NeverRan each time); app Y is told the
/// same position, adopts it, and has its answer asked with an older life to look at. Y's answer must come within ten
/// `POINTER_ASK_AGAIN`s of 50 ms turns, though X stays behind throughout.
fn two_apps() -> Result<String, String> {
    let control_of = |app: u128| -> Result<(RunningScope, BoardApp, String), String> {
        let name = format!("t{TENANT:032x}-a{app:032x}-{CONTROL_ACTOR}");
        let control = mint_running(&name).map_err(|why| format!("{name}: {why:?}"))?;
        let RunningScope::Actor(handle) = &control else {
            return Err(String::from("a control actor's name is no actor's"));
        };
        let app = BoardApp::of(&handle.app());
        Ok((control, app, name))
    };
    let (x, _, x_name) = control_of(APP)?;
    let (y, y_app, y_name) = control_of(APP + 1)?;
    let mut names = vec![x_name, y_name.clone()];
    names.extend((1..4).map(|at| format!("t{TENANT:032x}-a{:032x}-member-{at}", APP + 1)));
    let board = NodeBoard::default();
    let one = 1_u64.to_be_bytes();
    for control in [&x, &y] {
        board.put(&told_key(control, NodeRow::Wants, &one).ok_or("no key for a Wants row")?, &one);
    }
    board.put(&board_key(&y, NodeRow::Counts).ok_or("no key for a Counts row")?, &[]);
    let reply = ControlReply::Pointer { bundle: bundle(1), position: 1 }.to_bytes().map_err(|why| format!("{why:?}"))?;
    let (mut turns, mut now_ms, every_ms) = (PointerTurns::default(), 1_000_000, PointerTurns::every_ms());
    let bound = 10 * POINTER_ASK_AGAIN.value().0 / every_ms;
    for turn in 0..bound {
        turns.begin(&board.rows(), &TwoApps { names: &names, now_ms }).map_err(|why| why.0)?;
        while let Some(one) = turns.next_work() {
            match one {
                NodeWork::Put { key, value } => board.put(&key, &value),
                NodeWork::Remove { key } => board.remove(&key),
                NodeWork::Load { .. } => {}
                NodeWork::Ask { actor, .. } => turns.heard((actor == y_name).then(|| reply.clone())),
            }
        }
        if board.get(&barrier_key(&y_app)).is_some() {
            return Ok(format!("app Y answered on turn {turn} of {bound} while app X's every pointer ask failed"));
        }
        now_ms += every_ms;
    }
    Err(format!("app Y unanswered after {bound} turns, {} ms, while app X's every pointer ask failed", bound * every_ms))
}

fn holds(name: &str, check: fn() -> Result<String, String>) -> bool {
    let held = check();
    match &held {
        Ok(said) => println!("adoption-tie: {name}: {said}"),
        Err(why) => println!("adoption-tie: {name} RED in the code: {why}"),
    }
    held.is_ok()
}

fn walk_command(named: &[String]) -> ExitCode {
    let looks = holds("long-look", long_look);
    let passes = holds("pass-listing", pass_listing);
    let mut failed = !holds("two-apps", two_apps) || !passes || !looks;
    match walks(&[]) {
        Ok(steps) => println!("adoption-tie: the held model, {} walks at each of {} sizes, agrees with the code on each of {steps} steps", WALKS, SIZES.len()),
        Err(why) => {
            println!("adoption-tie: the held model and the code differ:\n  {why}");
            failed = true;
        }
    }
    for name in named {
        let Some(rule) = RULES.iter().find(|rule| rule.name == name.as_str()) else {
            println!("adoption-tie: {name} is no rule of the model");
            return ExitCode::from(1);
        };
        match walks(&[rule.name]) {
            Ok(_) => {
                println!("adoption-tie: without {name}, the walks agree with the code: they don't hold the code to it");
                failed = true;
            }
            Err(why) => println!("adoption-tie: without {name}, shortest:\n  {}", why.lines().next().unwrap_or_default()),
        }
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

/// A counterexample, step by step through the held model at its size and the code, which must agree at each step the held
/// model can take, and then the code alone, turning with time passing and every work item done, as fair scheduling at rest
/// does. Says what the code owes at the end.
fn replay(size: &str, run: &[Step]) -> Result<(State, String), String> {
    let m = Adoption::at(size, &[], None).ok_or_else(|| format!("no size {size}"))?;
    let mut s = m.init_states().remove(0);
    let mut real = Real::new(s.actors.len())?;
    let mut skipped = 0;
    for (at, step) in run.iter().enumerate() {
        if m.next_state(&s, *step).is_none() {
            skipped += 1;
            continue;
        }
        s = step_both(&m, &s, *step, &mut real).map_err(|why| format!("step {}: {step:?}: {why}", at + 1))?;
    }
    let facts_state = s.clone();
    // The code ends the turn the run left it in, as `keep_the_pointers` does before it begins the next.
    while real.turns.is_turning() {
        real.work(Ended::Done, s.head)?;
    }
    let mut asks = 0;
    for _ in 0..TURNS_ON {
        real.now_ms += POINTER_ASK_AGAIN.value().0 + 1;
        let (_, done) = turn_through(&mut real, &facts_state, s.head)?;
        asks += done.iter().filter(|one| matches!(one, Work::Ask { .. })).count();
    }
    let code = kept(&real.turns)?;
    let said = format!(
        "{skipped} steps the held model can't take left out; after {TURNS_ON} more turns of the code, {} s apart, with every actor as the model left it and {asks} asks for the pointer: the code's board names pointer {:?}, barrier {:?}, wants {:?}, counts {}; it keeps {code:?}; this life was told {:?}, the journal's head is {}, and the answer was asked for {:?}",
        (POINTER_ASK_AGAIN.value().0 + 1) / 1000,
        real.position_of(NodeRow::Pointer)?,
        real.barrier()?,
        real.wants()?,
        real.board.get(&real.key(NodeRow::Counts)?).is_some(),
        s.told,
        s.head,
        s.asked,
    );
    // The answer is owed once nothing may hold it: no older life's actor left unstored, as the actors stay as the run left
    // them, and no handler open.
    let owed = s.handler.is_none() && s.actors.iter().all(|one| matches!(one, Standing::Clean | Standing::Stored));
    let unanswered = owed && real.barrier()? < s.asked;
    let red = real.position_of(NodeRow::Pointer)? < s.told || unanswered || s.answered_unsettled || s.answered_over_drain;
    Ok((s, format!("{}: {said}", if red { "RED in the code" } else { "the code gets there" })))
}

fn stalls_command() -> ExitCode {
    let mut red = false;
    // The two that hold by the check's searches are left to them: a shortest run of one that holds searches the whole size.
    let properties = [
        "every_asked_deploy_is_answered",
        "every_deploy_this_life_heard_of_is_adopted",
        "no_answer_while_an_older_life_can_write",
        "no_answer_while_an_old_handler_is_open",
    ];
    let mut differs = false;
    for size in STALL_SIZES {
        let Some(m) = Adoption::at(size, &[(String::from("AT_MAIN"), 1)], None) else {
            println!("adoption-tie: no size {size}");
            return ExitCode::from(2);
        };
        for property in properties {
            match small::shortest_run(&m, property) {
                Some((states, Some((run, _)))) => {
                    println!("adoption-tie: at main, size {size}: {property} FAILS in {} steps ({states} states):", run.len());
                    for (at, step) in run.iter().enumerate() {
                        println!("    {:>3}. {step:?}", at + 1);
                    }
                    match replay(size, &run) {
                        Ok((_, said)) => {
                            red |= said.starts_with("RED");
                            println!("  through the held model and the code, every step agreed; {said}");
                        }
                        Err(why) => {
                            differs = true;
                            println!("  through the held model and the code, the replay differs: {why}");
                        }
                    }
                }
                Some((states, None)) => println!("adoption-tie: at main, size {size}: {property} holds over {states} states"),
                None => println!("adoption-tie: {property}: no such property"),
            }
        }
    }
    // Each stall on its own: the held model with only this fix out, so its shortest counterexample is this fix's case and no
    // other's. The code lacks every fix, so the replay must still agree with the model at each step to count.
    for rule in RULES.iter().filter(|rule| FIXES.contains(&rule.name)) {
        let Some(m) = Adoption::at(rule.size, &[], Some(rule.name)) else {
            println!("adoption-tie: no size {}", rule.size);
            return ExitCode::from(2);
        };
        let Some(&property) = rule.breaks.first() else {
            continue;
        };
        match small::shortest_run(&m, property) {
            Some((states, Some((run, _)))) => {
                println!("adoption-tie: held but for {}, size {}: {property} FAILS in {} steps ({states} states):", rule.name, rule.size, run.len());
                for (at, step) in run.iter().enumerate() {
                    println!("    {:>3}. {step:?}", at + 1);
                }
                match replay(rule.size, &run) {
                    Ok((_, said)) => {
                        red |= said.starts_with("RED");
                        println!("  through the held model and the code, every step agreed; {said}");
                    }
                    Err(why) => {
                        differs = true;
                        println!("  through the held model and the code, the replay differs: {why}");
                    }
                }
            }
            Some((states, None)) => println!("adoption-tie: held but for {}: {property} holds over {states} states", rule.name),
            None => println!("adoption-tie: {property}: no such property"),
        }
    }
    if red || differs { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("walk") => walk_command(&args[1..]),
        Some("stalls") => stalls_command(),
        Some(name @ "long-look") => ExitCode::from(u8::from(!holds(name, long_look))),
        Some(name @ "pass-listing") => ExitCode::from(u8::from(!holds(name, pass_listing))),
        Some(name @ "two-apps") => ExitCode::from(u8::from(!holds(name, two_apps))),
        _ => {
            eprintln!("usage: adoption-tie walk [rule ...] | adoption-tie stalls | adoption-tie long-look | adoption-tie pass-listing | adoption-tie two-apps");
            ExitCode::from(2)
        }
    }
}
