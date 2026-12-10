//! `adoption-tie walk [rule ...]`, `adoption-tie pass-listing` and `adoption-tie two-apps`: the adoption model against
//! production's `PointerTurns`.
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
//! `Pointers` keeps for the app (read off its `Debug`): adopted, wants, passed and the drain. And a turn reads nothing of the
//! bucket before its work, since every app's swap waits on what it reads (a production node: 24,000 actors read, its row 6 minutes
//! behind a deploy).
//!
//! The older life is not this tie's. The code waits for it on its clock alone, once per life (`older_life_ends_ms`), which
//! `kernel/stateright/board-fence-held` states and `models/board-row-tie` walks. This model's older life is the look the code
//! had before (a listing, loads, a settle), which the code no longer has. So the model is walked with
//! `the_answer_waits_for_the_older_life` taken out, each life of the code begins a whole wait before the walk's next step, and
//! what the model's look does (its loads, its settle) is the model's alone: the code is asked none of it.
//!
//! `walk`: seeded walks of the held model, which must agree everywhere; then, for each rule named taken out, walks that must
//! find the two apart. Exit 1 if either fails.
//! `pass-listing` (and `walk`): a conversion pass whose listing never comes back whole lists at most once a
//! `POINTER_ASK_AGAIN`, not on each turn, since each listing pages the store and the turn's asks wait on it. Exit 1 if not.
//! `two-apps` (and `walk`): two apps on one node, X's every pointer ask failing, Y adopted with its answer asked; Y's answer
//! must come within ten `POINTER_ASK_AGAIN`s, since an app backing off after a failed ask holds no other app's look. Exit 1
//! if not.
#[path = "../../kernel/stateright/adoption-held/src/model.rs"]
mod model;
#[path = "../../kernel/stateright/adoption-held/src/props.rs"]
mod props;

use model::{Adoption, Ended, RULES, Standing, State, Step, WAITS_FOR_OLDER_LIFE, Work};
use small::Small;
use stateright::Model;
use std::collections::BTreeMap;
use std::process::ExitCode;
use temper_host::pointers::{Asked, BoardApp, NodeFacts, NodeWork, OpenWork, PointerTurns, barrier_key, board_key, told_key};
use temper_ir::limits::{CONVERSION_PASS_AFTER, POINTER_ASK_AGAIN, older_life_uploads_land_within_ms};
use temper_kernel::{NodeRow, Row};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest, position_on_board};
use temper_kernel::scope::{RunningScope, mint_running};
use temperd_execution::actor::NodeBoard;

const WALKS: u64 = 400;
const LONGEST_WALK: usize = 80;
const SIZES: [&str; 5] = ["default", "restart", "polls", "two-deploys", "fresh"];
const TENANT: u128 = 7;
const APP: u128 = 1;
/// How many turns one of the model's may take to take up the listings of the store it asked, each one turn on, with room
/// to spare. A turn still asking past them never ends its reads.
const READ_TURNS: usize = 8;

/// What a turn reads of the node, for it and for the turns that take up its reads of the store, which come at the same
/// instant, before the turn's work is done. Once the turn has moved a row of the board, only a look at the execution asked
/// after that row is on the board says what is open (`open_work_is_read_after_the_row_moves`), so a look those turns ask
/// is not answered yet, and the drain waits for a later turn. Otherwise they look at the execution as the turn did.
struct SameInstant<'a, F> {
    facts: &'a F,
    /// The turn moved a row of the board, which its work has yet to put there.
    moved: core::cell::Cell<bool>,
}

impl<'a, F: NodeFacts> SameInstant<'a, F> {
    fn new(facts: &'a F) -> Self {
        Self { facts, moved: false.into() }
    }
}

impl<F: NodeFacts> NodeFacts for SameInstant<'_, F> {
    fn now_ms(&self) -> u64 {
        self.facts.now_ms()
    }
    fn open_under(&self, prefix: &str, issued_after: u64) -> (u64, Option<BTreeMap<String, OpenWork>>) {
        if self.moved.get() {
            return (issued_after, None);
        }
        self.facts.open_under(prefix, issued_after)
    }
    fn held_under(&self, prefix: &str) -> Vec<String> {
        self.facts.held_under(prefix)
    }
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>> {
        self.facts.stored_under(prefix)
    }
}

/// A turn of the code's on `board`, as whoever drives the node takes it with a reader that answers at once. Each listing of
/// the store the turn asks (445637bcc7) is made on `facts` off the turn and handed back, and the turns that take them up, on
/// no new rows and no reply, are this one's. Says how many reads of the store, as `count` counts them, the turns made
/// themselves rather than handing off.
fn begin<F: NodeFacts>(turns: &mut PointerTurns, board: &[Row], facts: &F, count: impl Fn(&F) -> usize) -> Result<usize, String> {
    let instant = SameInstant::new(facts);
    let before = count(facts);
    turns.begin(board, &instant).map_err(|why| format!("the code's turn said {}", why.0))?;
    let mut on_turn = count(facts).saturating_sub(before);
    instant.moved.set(turns.moves_a_row());
    for _ in 0..READ_TURNS {
        let reads = turns.store_reads();
        if reads.is_empty() {
            return Ok(on_turn);
        }
        for read in reads {
            turns.store_read(read.made(&instant));
        }
        let before = count(facts);
        turns.begin(&[], &instant).map_err(|why| format!("the code's turn said {}", why.0))?;
        on_turn += count(facts).saturating_sub(before);
    }
    Err(format!("the turn still asks reads of the store after {READ_TURNS} turns that took up the last"))
}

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
    /// The bucket's listings the turn read.
    reads: core::cell::Cell<usize>,
    /// The looks at the execution asked in this life.
    looks: &'a core::cell::Cell<u64>,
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
    /// The model's execution answers every look at once, and each look asked is a new one, as production's node asks it.
    fn open_under(&self, prefix: &str, issued_after: u64) -> (u64, Option<BTreeMap<String, OpenWork>>) {
        let issued = self.looks.get().max(issued_after) + 1;
        self.looks.set(issued);
        let open = |actor: &str| match (self.at(actor), self.s.handler) {
            (Some(1), Some(id)) => OpenWork { messages: [u64::from(id)].into_iter().collect(), no_caller: false },
            _ => OpenWork::default(),
        };
        (issued, Some(self.held_under(prefix).into_iter().map(|actor| (actor.clone(), open(&actor))).collect()))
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
    /// The bucket's listings the turn begun read before handing out any work.
    older_reads: usize,
    /// The looks at the execution asked in this life.
    looks: core::cell::Cell<u64>,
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
        Ok(Self { turns: PointerTurns::default(), board: NodeBoard::default(), control, app, names, now_ms: 1_000_000, wrong_kind: false, wants_read: 0, older_reads: 0, looks: 0.into() })
    }

    fn key(&self, row: NodeRow) -> Result<Vec<u8>, String> {
        board_key(&self.control, row).ok_or_else(|| String::from("the control actor has no board"))
    }

    /// A life of the node begins: its driver's first turn, on an empty board as the node starts, begins its wait for an older
    /// life, and the walk's next step comes a whole wait later. The wait is board-row-tie's; here it has always ended.
    fn begin_life(&mut self, s: &State) -> Result<(), String> {
        let facts = Facts { s, names: &self.names, now_ms: self.now_ms, listing_fails: false, reads: 0.into(), looks: &self.looks };
        self.turns.begin(&[], &facts).map_err(|why| format!("the code's first turn said {}", why.0))?;
        if self.turns.is_turning() {
            return Err(String::from("the code's first turn, on an empty board, has work"));
        }
        self.now_ms += older_life_uploads_land_within_ms();
        Ok(())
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
            // The model's loads are its look's, which the code no longer has: a load from the code is no step of the walk's.
            NodeWork::LoadToRead { actor } => return Err(format!("the turn loads {actor}")),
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
        return Ok(Kept { adopted: None, wants: None, passed: None, drain_unread: false });
    }
    Ok(Kept {
        adopted: option_after(&text, "adopted")?,
        wants: option_after(&text, "wants")?,
        passed: option_after(&text, "passed")?,
        drain_unread: flag_after(&text, "drain_unread")?,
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
    // The model's loads are its look's alone.
    let model_works = t.node.work.iter().any(|one| !matches!(one, Work::Load(_)));
    if real.turns.is_turning() != model_works {
        return Err(format!("the model's turn has {:?} left, and the code's is turning {}", t.node.work, real.turns.is_turning()));
    }
    let code = kept(&real.turns)?;
    let model = Kept { adopted: t.node.adopted, wants: t.node.wants, passed: t.node.passed, drain_unread: t.node.drain_unread };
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
            let facts = Facts { s, names: &real.names, now_ms: real.now_ms, listing_fails, reads: 0.into(), looks: &real.looks };
            real.older_reads = begin(&mut real.turns, &board, &facts, |facts| facts.reads.get())?;
            // A turn's reads come before its work, so its ask and its swap wait on each of them, and one for each of an app's
            // 24,000 actors held the production node's row 6 minutes behind. With no pass under way, a turn reads nothing of the bucket.
            if real.older_reads > 0 {
                return Err(format!("the turn made {} reads of the bucket before its work", real.older_reads));
            }
        }
        // The model's look loads, or the runtime turns its load away: the model's alone.
        Step::Work(_) if matches!(s.node.work.first(), Some(Work::Load(_))) => {}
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
            real.begin_life(&t)?;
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
    real.begin_life(&s).map_err(|why| (0, why))?;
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
        // The model's older life is its look's, which the code no longer has: board-row-tie walks the code's.
        m.without = [WAITS_FOR_OLDER_LIFE].iter().chain(without).copied().collect();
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

/// A pass for a deploy adopted, its listing never whole: the turns over one `POINTER_ASK_AGAIN` list at most once.
fn pass_listing() -> Result<String, String> {
    let m = Adoption::at("default", &[], None).ok_or("no size default")?;
    let s = m.init_states().remove(0);
    let mut real = Real::new(s.actors.len())?;
    let reply = ControlReply::Pointer { bundle: bundle(1), position: 1 }.to_bytes().map_err(|why| format!("{why:?}"))?;
    // One turn of the code, its work done on the board, every ask answered with the pointer at 1: its listings.
    let turn = |real: &mut Real, listing_fails: bool| -> Result<usize, String> {
        let facts = Facts { s: &s, names: &real.names, now_ms: real.now_ms, listing_fails, reads: 0.into(), looks: &real.looks };
        begin(&mut real.turns, &real.board.rows(), &facts, |facts| facts.reads.get())?;
        while let Some(one) = real.turns.next_work() {
            match one {
                NodeWork::Put { key, value } => real.board.put(&key, &value),
                NodeWork::Remove { key } => real.board.remove(&key),
                NodeWork::LoadToRead { .. } => {}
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
    fn open_under(&self, _: &str, issued_after: u64) -> (u64, Option<BTreeMap<String, OpenWork>>) {
        (issued_after + 1, Some(BTreeMap::new()))
    }
    fn held_under(&self, _: &str) -> Vec<String> {
        vec![]
    }
    fn stored_under(&self, prefix: &str) -> Option<Vec<String>> {
        Some(self.names.iter().filter(|name| name.starts_with(prefix)).cloned().collect())
    }
}

/// App X's control actor fails every pointer ask, as one that fails for good does (NeverRan each time); app Y is told the
/// same position, adopts it, and has its answer asked, the node's wait for an older life over. Y's answer must come within
/// ten `POINTER_ASK_AGAIN`s of 50 ms turns, though X stays behind throughout.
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
    // The node's first turn, as it starts, and a whole wait for an older life later the walk begins.
    turns.begin(&[], &TwoApps { names: &names, now_ms }).map_err(|why| why.0)?;
    now_ms += older_life_uploads_land_within_ms();
    let bound = 10 * POINTER_ASK_AGAIN.value().0 / every_ms;
    for turn in 0..bound {
        begin(&mut turns, &board.rows(), &TwoApps { names: &names, now_ms }, |_| 0)?;
        while let Some(one) = turns.next_work() {
            match one {
                NodeWork::Put { key, value } => board.put(&key, &value),
                NodeWork::Remove { key } => board.remove(&key),
                NodeWork::LoadToRead { .. } => {}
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
    let passes = holds("pass-listing", pass_listing);
    let mut failed = !holds("two-apps", two_apps) || !passes;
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

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("walk") => walk_command(&args[1..]),
        Some(name @ "pass-listing") => ExitCode::from(u8::from(!holds(name, pass_listing))),
        Some(name @ "two-apps") => ExitCode::from(u8::from(!holds(name, two_apps))),
        _ => {
            eprintln!("usage: adoption-tie walk [rule ...] | adoption-tie pass-listing | adoption-tie two-apps");
            ExitCode::from(2)
        }
    }
}
