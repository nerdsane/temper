//! Each record of an actor has its own slot for outside work (S-WORK-07: "at most one effect per record is in flight, a
//! calling module's whole run counting as one"; "a port uses a child record, which has its own slot"). So while a far side
//! holds its reply to a child's call, the child's parent, in the same actor, still starts work of its own, and only the
//! child's own next work waits.
//!
//! The app is switchboard.qnt beside this file: a board and its line, a child in the board's actor, each of which can ask
//! the pager's calling module's run (the compiled module admission made for the suite's pager) and one plain outside
//! effect. Its nodes run production's machine (`ServedMachine`) and production's outside work, as admission's seeds run
//! an app (`temper_sim::admission_seeds`), with every fault `Options::default()` draws left on throughout, the outside
//! world's own included. Nothing here ends or holds a fault.
//!
//! One step the loader does not take yet is taken here (`as_sent`). A record whose moves ask both kinds of work has a sum
//! for its `Ask`. For a `RunModule` the loader takes the variant's payload as the module's input. For a `CallOutside` it
//! keeps the variant, which no egress can send (`EgressCall::of_attempt` reads a record), so the effect would end failed with
//! nothing sent. The scenario takes that payload in the IR, as the loader does for `RunModule`.
//!
//! Boards go in rounds, one of each kind in [`KINDS`] that the run has not yet settled. On each, a person opens the board,
//! adds its line and has the line ask its first work, whose first request the far side answers only after `HOLD_MS`. Once
//! that request has been heard, and not before, the line asks a second piece of work, and then the board asks its own. A
//! request told no answer is asked again under its key. The kinds:
//! - the line's run is held, its second work is another run, and the board asks a run;
//! - the line's run is held, its second work is an effect, and the board asks an effect;
//! - the control: the line's effect is held, its second work is another effect, and the board asks an effect. An actor
//!   keeps a slot a record for effects, so this shows the hold, the asks and this judge can see work start beside a held
//!   call under the seed's faults.
//!
//! What counts is the board's log as the bucket's files rebuild it, by temperd's own reader (`World::rebuilt_rows`), read
//! each time a holder's check lets the board's outcomes go and once more as the board ends, never a node's live commits;
//! and what the outside world heard, and when. A board whose log a read can't show whole, from its opening on, is not
//! judged, and is counted in the run's note. It holds the run to:
//! - on every board judged, the line's second work starts only after the line's first ended (safety);
//! - of the boards tested, at least one of each kind has the board's own work start while the line's reply is held: its
//!   start is journaled after the line's first start and before the held reply's end, and its request is heard before
//!   the reply is due.
//!
//! A board is tested only when the held reply came and was journaled `Answered`, and the answers to both asks made during
//! the hold came at least `ROOM_MS` before the reply was due. Only the node that journaled a call's start journals its
//! answer, so one life of one node held the board from the call's start to its reply, and a board whose node went down or
//! was taken over meanwhile says nothing. The faults may still slow one board's work past its hold, and SPEC bounds no
//! start in time, so one board that did not start beside its line's call fails nothing. A kind fails once `ENOUGH`
//! tested boards of it did not, or the rounds end with none that did. The run tested nothing, and says so, if the control
//! never started beside its held call or if a kind has no tested board.
//!
//! The rounds run under the seed's faults first, and then, for each kind not yet settled, up to `ENOUGH` more once the
//! faults end (`Sim::quiet`). A tested board needs one node's life to last from its line's first start past `HOLD_MS`,
//! and the default faults crash a node every 8 to 15 s (v2-kernel's trace of seeds 0 and 2), so under them 3 of 48
//! held calls ended `Answered` and none was tested beside its board's own ask (seeds 0 to 7). What the quiet rounds
//! assert is a start SPEC promises while a call is held, not a recovery the faulted rounds did not have, and the
//! faulted rounds still judge every board they read, the safety above included.
//!
//! check = "a_child_s_held_call_holds_no_other_record"
//! covers = ["S-WORK-07"]
//! route = "dst"

use core::net::{IpAddr, Ipv4Addr};
use std::collections::{BTreeMap, BTreeSet};

use temper_check::gate::{bundle_hash, bundle_of_files};
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_host::modules::artefacts_named;
use temper_ir::kinds::App;
use temper_ir::kinds::action::FollowOn;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::seed_answer::SeedModule;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name_of;
use temper_kernel::commit::{CommitRecord, MoveReply, MoveRequest};
use temper_kernel::effects::{AttemptEnd, EffectEntry};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::module_call::{EgressEntry, EgressReply};
use temper_kernel::served::ServedMachine;
use temper_sim::admission_seeds::{held, modules_of};
use temper_sim::outside::{Answer, Outside, Turn};
use temper_sim::{Event, Failure, Options, OutsideWork, Request, Rows, Scenario, Schedule, Sim, World};

use crate::Ending;
use crate::suite::apps;

const SWITCHBOARD: &str = include_str!("switchboard.qnt");
/// The pager's calling module, as its author wrote it: the loader takes a module's source beside the spec naming it.
const PAGER_SOURCE: &str = include_str!("../suite/apps/pager.rs");

/// The app's two destinations, by their hosts, and the address each has in the run's outside world.
const KEEPER_HOST: &str = "keeper.switchboard.example";
const KEEPER: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 61));
const BELL_HOST: &str = "bell.switchboard.example";
const BELL: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 62));
/// What comes before each request's own path at either of them.
const PREFIX: &str = "/v1/";

const NODES: [u64; 3] = [1, 2, 3];
/// The tenant whose person asks every move.
const TENANT: u128 = 1;
/// How long the far side holds its reply to a line's first request: a third of its destination's deadline.
const HOLD_MS: u64 = 20_000;
/// How long before the held reply is due the asks made during the hold must have been answered, for a board to be
/// tested: half of the hold.
const ROOM_MS: u64 = HOLD_MS / 2;
/// How long after its held reply is due a board goes on, so that its line's second work can start.
const SETTLE_MS: u64 = HOLD_MS;
/// How long a board goes on at most, whatever it came to: nine holds.
const BOARD_MS: u64 = 9 * HOLD_MS;
/// A move whose end no one has heard this long after it was asked is asked again, under its key.
const ASK_AGAIN_MS: u64 = 5_000;
/// How long after a move was refused or not answered it is asked again.
const TICK_MS: u64 = 500;
/// How many tested boards of a kind must not have started beside their held call for the kind to fail.
const ENOUGH: usize = 3;
/// How many rounds of boards the run makes under the seed's faults at most.
const ROUNDS: usize = 12;
/// The most transitions of the seed's schedule the run takes: a bound on a run whose clock stops, never its end.
const MOST_STEPS: usize = 200_000;

/// A piece of outside work a record asks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    /// A calling module's whole run.
    Run,
    /// A plain outside effect.
    Effect,
}

impl Work {
    const fn word(self) -> &'static str {
        match self {
            Self::Run => "module run",
            Self::Effect => "outside effect",
        }
    }

    /// Where its first request goes.
    const fn address(self) -> IpAddr {
        match self {
            Self::Run => KEEPER,
            Self::Effect => BELL,
        }
    }
}

/// What a board's records ask: its line's first and second work, then its own.
struct Kind {
    name: &'static str,
    first: Work,
    second: Work,
    parent: Work,
}

const KINDS: [Kind; 3] = [
    Kind {
        name: "runs",
        first: Work::Run,
        second: Work::Run,
        parent: Work::Run,
    },
    Kind {
        name: "mixed",
        first: Work::Run,
        second: Work::Effect,
        parent: Work::Effect,
    },
    Kind {
        name: "control",
        first: Work::Effect,
        second: Work::Effect,
        parent: Work::Effect,
    },
];
/// The place in `KINDS` of the control, which main keeps already.
const CONTROL: usize = 2;

/// How many boards of a kind were tested, and how many of those had their own work start beside the line's held call.
#[derive(Clone, Copy, Default)]
struct Tally {
    tested: usize,
    beside: usize,
}

impl Tally {
    const fn settled(self) -> bool {
        self.beside > 0 || self.tested >= ENOUGH
    }
}

/// The moves of a board, in order. From `SECOND` on they are asked only once the line's first request has been heard.
const SECOND: usize = 3;
const PARENT: usize = 4;

/// One board of a round.
struct Board {
    kind: usize,
    id: OpaqueId,
    line: OpaqueId,
    actor: String,
    /// Each move's request, in the order they are asked, which one is next, and when it is next asked.
    asks: Vec<Vec<u8>>,
    next: usize,
    ask_at_ms: u64,
    begun_ms: u64,
    /// When the outside world first heard the line's first request, when it first heard the board's own, and when the
    /// board's own ask was answered.
    first_heard_ms: Option<u64>,
    parent_heard_ms: Option<u64>,
    parent_told_ms: Option<u64>,
    /// The board's log as the bucket's files rebuilt it, each commit by its position as the last read that held it
    /// showed it, and why its latest read failed, if it did.
    log: BTreeMap<u64, CommitRecord>,
    unread: Option<String>,
}

impl Board {
    fn new(app: &App, kind: usize, round: usize, now_ms: u64) -> Result<Self, String> {
        let asks = KINDS.get(kind).ok_or("no such kind of board")?;
        let id = OpaqueId::new(format!("b{round}-{}", asks.name));
        let line = OpaqueId::of_child(&id, "line");
        let actor = actor_name_of(app, &name("Line")?, &line);
        let asks = vec![
            a_move(("Board", &id), ("open", vec![]))?,
            a_move(("Board", &id), ("add_line", vec![]))?,
            work(("Line", "line", &line), asks.first, &path_of(&id, "first"))?,
            work(("Line", "line", &line), asks.second, &path_of(&id, "second"))?,
            work(("Board", "board", &id), asks.parent, &path_of(&id, "parent"))?,
        ];
        Ok(Self {
            kind,
            id,
            line,
            actor,
            asks,
            next: 0,
            ask_at_ms: now_ms,
            begun_ms: now_ms,
            first_heard_ms: None,
            parent_heard_ms: None,
            parent_told_ms: None,
            log: BTreeMap::new(),
            unread: None,
        })
    }

    /// When the far side's held reply is due, once it has heard the request.
    fn due_ms(&self) -> Option<u64> {
        self.first_heard_ms.map(|heard| heard.saturating_add(HOLD_MS))
    }

    fn over(&self, now_ms: u64) -> bool {
        let settled = self.due_ms().is_some_and(|due| now_ms >= due.saturating_add(SETTLE_MS));
        settled || now_ms >= self.begun_ms.saturating_add(BOARD_MS)
    }

    /// The outside world heard a request for this target.
    fn heard(&mut self, target: &str, now_ms: u64) {
        if target == target_of(&path_of(&self.id, "first")) {
            self.first_heard_ms.get_or_insert(now_ms);
        } else if target == target_of(&path_of(&self.id, "parent")) {
            self.parent_heard_ms.get_or_insert(now_ms);
        }
    }

    /// Takes in what the bucket's files hold of the board's log now, each commit there taking its position's place in
    /// what was read before: a checkpoint takes the commits before it out of the log (S-LOG-10).
    fn read_the_bucket(&mut self, rows: Rows) {
        self.unread = self.read(rows).err();
    }

    fn read(&mut self, rows: Rows) -> Result<(), String> {
        let rows = rows.map_err(|why| format!("{}'s files did not rebuild: {why}", self.actor))?;
        for (key, row) in rows.unwrap_or_default() {
            if key.starts_with(LOG_PREFIX) {
                let commit = CommitRecord::from_row(&row)
                    .map_err(|why| format!("a row of {}'s log in the bucket reads as {why:?}", self.actor))?;
                self.log.insert(commit.position, commit);
            }
        }
        Ok(())
    }

    /// Whether what was read is the whole log, from the board's opening to its last commit read, with no hole.
    fn read_whole(&self) -> bool {
        let opened = self
            .log
            .values()
            .next()
            .is_some_and(|commit| commit.action.as_str() == "open");
        let no_hole = self
            .log
            .keys()
            .zip(self.log.keys().skip(1))
            .all(|(at, next)| at.checked_add(1) == Some(*next));
        self.unread.is_none() && opened && no_hole
    }

    /// Where the log has each piece of outside work of the board and its line.
    fn places(&self) -> Places<'_> {
        let mut places = Places::default();
        for (&at, commit) in &self.log {
            let runs = commit.asked_modules.iter().map(|asked| (&asked.record, &asked.key));
            let effects = commit.asked_effects.iter().map(|asked| (&asked.record, &asked.key));
            for (record, key) in runs.chain(effects) {
                places.asked.entry(record).or_default().push(key);
            }
            for entry in &commit.egress_journal {
                match entry {
                    EgressEntry::Started { key, .. } => {
                        places.started.entry(key).or_insert(at);
                    }
                    EgressEntry::Ended {
                        key,
                        place: 0,
                        reply: EgressReply::Answered { .. },
                    } => {
                        places.answered.entry(key).or_insert(at);
                    }
                    EgressEntry::Ended { .. } => {}
                }
            }
            for entry in &commit.module_journal {
                places.ended.entry(&entry.key).or_insert(at);
            }
            for entry in &commit.effect_journal {
                match entry {
                    EffectEntry::Started { key, .. } => {
                        places.started.entry(key).or_insert(at);
                    }
                    EffectEntry::Ended {
                        key,
                        attempt: 1,
                        end: AttemptEnd::Answered,
                        ..
                    } => {
                        places.answered.entry(key).or_insert(at);
                    }
                    EffectEntry::Outcome { key, .. } => {
                        places.ended.entry(key).or_insert(at);
                    }
                    EffectEntry::Ended { .. } | EffectEntry::Queried { .. } => {}
                }
            }
        }
        places
    }

    /// What the board came to: whether its own work started beside its line's held call, if it was tested. It breaks the
    /// run if its line's second work started before its first ended.
    fn judged(&self) -> Result<Option<bool>, String> {
        let places = self.places();
        let of = |record: &OpaqueId, nth: usize| places.asked.get(record).and_then(|keys| keys.get(nth)).copied();
        let (first, second, parent) = (of(&self.line, 0), of(&self.line, 1), of(&self.id, 0));
        let started = |key: Option<&str>| key.and_then(|key| places.started.get(key)).copied();
        if let (Some(first), Some(second_at)) = (first, started(second)) {
            let first_ended = places.ended.get(first).copied();
            if first_ended.is_none_or(|ended| second_at <= ended) {
                return Err(format!(
                    "{}'s second outside work started at {second_at} of its log, and its first had ended at \
                     {first_ended:?}: S-WORK-07, at most one effect of a record is in flight, a calling module's whole \
                     run counting as one",
                    self.line.as_str()
                ));
            }
        }
        let answered = first.and_then(|key| places.answered.get(key)).copied();
        let (Some(first_at), Some(answered), Some(_), Some(parent), Some(due), Some(told)) = (
            started(first),
            answered,
            second,
            parent,
            self.due_ms(),
            self.parent_told_ms,
        ) else {
            return Ok(None);
        };
        if told.saturating_add(ROOM_MS) > due {
            return Ok(None);
        }
        let journaled = started(Some(parent)).is_some_and(|at| first_at < at && at < answered);
        let heard = self.parent_heard_ms.is_some_and(|heard| heard < due);
        Ok(Some(journaled && heard))
    }
}

/// Where a board's log has its outside work, each by its stored key: what each record asked, in log order, where each
/// first started, where its held call was answered, and where its outcome is.
#[derive(Default)]
struct Places<'a> {
    asked: BTreeMap<&'a OpaqueId, Vec<&'a str>>,
    started: BTreeMap<&'a str, u64>,
    answered: BTreeMap<&'a str, u64>,
    ended: BTreeMap<&'a str, u64>,
}

struct Watch {
    app: App,
    world: Outside,
    /// The run's clock, as the last transition left it.
    now_ms: u64,
    /// How many of the outside world's requests have been looked at.
    heard: usize,
    round: usize,
    boards: Vec<Board>,
    tallies: [Tally; KINDS.len()],
    /// The boards whose logs no read showed whole.
    unread: Vec<String>,
    over: bool,
    /// The round after which no more are made, and the first round made once quiet, if one was.
    last_round: usize,
    quiet_from: Option<usize>,
}

impl Watch {
    /// The next round's boards, one of each kind not yet settled, each line's first request scripted to be held. None
    /// once every kind is settled or the rounds are done.
    fn next_round(&mut self) -> Result<(), String> {
        if self.round == self.last_round || self.tallies.iter().all(|tally| tally.settled()) {
            self.over = true;
            return Ok(());
        }
        self.round += 1;
        for (kind, tally) in self.tallies.iter().enumerate() {
            if tally.settled() {
                continue;
            }
            let board = Board::new(&self.app, kind, self.round, self.now_ms)?;
            let held = Turn::AnswerAfter(HOLD_MS, Answer::plain(200, "ok"));
            if let Some(asks) = KINDS.get(kind) {
                let target = target_of(&path_of(&board.id, "first"));
                self.world.turns(asks.first.address(), &target, vec![held]);
            }
            self.boards.push(board);
        }
        Ok(())
    }

    /// The round's boards are over: each is read once more and judged, and the next round begins.
    fn round_over(&mut self, world: &World<'_>) -> Result<(), String> {
        for mut board in std::mem::take(&mut self.boards) {
            board.read_the_bucket(world.rebuilt_rows(&board.actor));
            if !board.read_whole() {
                let why = board.unread.as_deref().unwrap_or("its log has a hole, or no opening");
                self.unread.push(format!("{}: {why}", board.id.as_str()));
                continue;
            }
            if let (Some(beside), Some(tally)) = (board.judged()?, self.tallies.get_mut(board.kind)) {
                tally.tested += 1;
                tally.beside += usize::from(beside);
            }
        }
        self.next_round()
    }

    /// A move's call ended: the board's next move is asked if this one was applied, or this one again a little later.
    fn ended(&mut self, body: &[u8], reply: Option<&[u8]>) {
        let now_ms = self.now_ms;
        let asking = |board: &&mut Board| board.asks.get(board.next).is_some_and(|ask| ask == body);
        let Some(board) = self.boards.iter_mut().find(asking) else {
            return;
        };
        let reply = reply.map(MoveReply::from_bytes);
        if matches!(reply, Some(Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. }))) {
            if board.next == PARENT {
                board.parent_told_ms = Some(now_ms);
            }
            board.next += 1;
            board.ask_at_ms = now_ms;
        } else {
            board.ask_at_ms = now_ms.saturating_add(TICK_MS);
        }
    }

    /// What each kind's boards came to, in words.
    fn said(&self) -> String {
        let each: Vec<String> = KINDS
            .iter()
            .zip(self.tallies)
            .map(|(kind, tally)| {
                format!(
                    "a board's {} beside its line's held {}: {} of {} tested",
                    kind.parent.word(),
                    kind.first.word(),
                    tally.beside,
                    tally.tested
                )
            })
            .collect();
        each.join("; ")
    }

    /// How the run failed, if it did, from what its boards came to.
    fn failed(&self) -> Option<String> {
        let said = self.said();
        let nothing = |why: &str| {
            Some(format!(
                "nothing tested: {why} ({said}; {} rounds; unread: {:?})",
                self.round, self.unread
            ))
        };
        if self.tallies.get(CONTROL).is_none_or(|control| control.beside == 0) {
            return nothing("the control's own effect never started beside its held effect");
        }
        if self.tallies.iter().any(|tally| tally.tested == 0) {
            return nothing("a kind of board has none tested");
        }
        if !self.over {
            return nothing("the run's steps ended before its rounds did");
        }
        self.tallies.iter().any(|tally| tally.beside == 0).then(|| {
            format!(
                "while the far side held its reply to a line's call, its board's own outside work did not start, \
                 though both are records of one actor and each has its own slot (S-WORK-07): {said}"
            )
        })
    }
}

impl Scenario for Watch {
    fn next_request(&mut self, _rng: &mut Schedule) -> Option<Request> {
        let now_ms = self.now_ms;
        let due = |board: &&mut Board| {
            let may_ask = board.next < SECOND || board.first_heard_ms.is_some();
            may_ask && board.next < board.asks.len() && now_ms >= board.ask_at_ms
        };
        let board = self.boards.iter_mut().find(due)?;
        board.ask_at_ms = now_ms.saturating_add(ASK_AGAIN_MS);
        Some(Request {
            actor: board.actor.clone(),
            body: board.asks.get(board.next)?.clone(),
        })
    }

    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.now_ms = world.elapsed_ms();
        match event {
            Event::Answered { body, reply, .. } => self.ended(body, Some(reply.as_slice())),
            Event::NotAnswered { body, .. } => self.ended(body, None),
            // A holder's check let the board's outcomes go, so what they rest on is in the bucket.
            Event::Released { actor, .. } => {
                if let Some(board) = self.boards.iter_mut().find(|board| board.actor == *actor) {
                    board.read_the_bucket(world.rebuilt_rows(actor));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.now_ms = world.elapsed_ms();
        for request in world.outside_heard_since(self.heard) {
            self.heard += 1;
            for board in &mut self.boards {
                board.heard(&request.target, self.now_ms);
            }
        }
        if !self.over && self.boards.iter().all(|board| board.over(self.now_ms)) {
            self.round_over(world)?;
        }
        Ok(())
    }

    fn done(&self, _world: &World<'_>) -> bool {
        self.over
    }
}

fn name(text: &str) -> Result<Name, String> {
    Name::parse(text).map_err(|why| format!("{text} is no name: {why:?}"))
}

/// The path of a request a board's records make: the board's id and which work it is.
fn path_of(board: &OpaqueId, which: &str) -> String {
    format!("{}-{which}", board.as_str())
}

fn target_of(path: &str) -> String {
    format!("{PREFIX}{path}")
}

/// A move of this record by the tenant's person, under a key of its own.
fn a_move((set, record): (&str, &OpaqueId), (action, input): (&str, Vec<(String, Value)>)) -> Result<Vec<u8>, String> {
    let from = input.iter().find(|(key, _)| key == "path").map(|(_, path)| path);
    let key = match from {
        Some(Value::Text(path)) => format!("{action}-{}", path.as_str()),
        _ => format!("{action}-{}", record.as_str()),
    };
    MoveRequest {
        set: name(set)?,
        action: name(action)?,
        record: record.clone(),
        input,
        principal: apps::caller(TENANT, CallerKind::Person),
        key,
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
    .to_bytes()
    .map_err(|why| format!("{action} has no form: {why:?}"))
}

/// The move by which this record asks this work, whose first request is for this path.
fn work((set, of, record): (&str, &str, &OpaqueId), work: Work, path: &str) -> Result<Vec<u8>, String> {
    let mut input = vec![("path".to_owned(), apps::text(path))];
    let action = match work {
        Work::Run => {
            input.push(("again".to_owned(), apps::text(&format!("{path}-again"))));
            format!("{of}_page")
        }
        Work::Effect => format!("{of}_tell"),
    };
    a_move((set, record), (&action, input))
}

/// The app with each outside effect's request as a door sends one: the payload of its variant, where its record's `Ask`
/// is a sum, as the loader takes a module's input.
fn as_sent(mut app: App) -> App {
    let asked = app.actions.iter_mut().flat_map(|action| action.follow_ons.iter_mut());
    for follow_on in asked {
        if let FollowOn::OutsideCall { request, .. } = follow_on
            && let Expr::Variant {
                payload: Some(payload), ..
            } = request
        {
            let sent = (**payload).clone();
            *request = sent;
        }
    }
    app
}

/// The switchboard, its hash, and what admission compiled of the pager's module, read as a node reads them.
fn switchboard() -> Result<(App, String, Vec<SeedModule>), String> {
    let pager = apps::pager()?;
    let verdict = VerdictRecord::read(&pager.journaled.1).ok_or("the pager's verdict is no record")?;
    let read_file = |file: &str| {
        let found = pager.artefacts.iter().find(|(named, _)| named == file);
        found.map(|(_, text)| text.clone().into_bytes())
    };
    let compiled = artefacts_named(&verdict.modules, read_file)
        .map_err(|why| format!("the pager's verdict names a module as {why:?}"))?
        .into_iter()
        .map(|named| SeedModule {
            module: named.module,
            named: named.named,
            bytes: named.bytes,
        })
        .collect();
    let written =
        generate_marked_part(SWITCHBOARD).map_err(|why| format!("the generator refused switchboard.qnt: {why:?}"))?;
    let files = [("switchboard.qnt", written.as_str()), ("pager.rs", PAGER_SOURCE)].map(|(path, text)| BundleFile {
        path: path.to_owned(),
        text: text.to_owned(),
    });
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(&files, &ceilings).map_err(|why| format!("the one loader refused switchboard.qnt: {why:?}"))?;
    Ok((as_sent(admitted.ir), bundle_hash(&bundle_of_files(&files)), compiled))
}

pub fn run(seed: u64) -> Ending {
    let (app, hash, compiled) = match switchboard() {
        Ok(loaded) => loaded,
        Err(why) => return Ending::failed(String::new(), format!("nothing tested: {why}")),
    };
    let world = Outside::new(seed);
    world.name(KEEPER_HOST, vec![vec![KEEPER]]);
    world.name(BELL_HOST, vec![vec![BELL]]);
    let options = Options {
        nodes: NODES.to_vec(),
        bundle: Some(held(app.clone(), &hash)),
        modules: modules_of(&app, &compiled),
        outside: Some(OutsideWork {
            world: world.clone(),
            integrations: app.integrations.clone(),
        }),
        ..Options::default()
    };
    let mut watch = Watch {
        app,
        world,
        now_ms: 0,
        heard: 0,
        round: 0,
        boards: vec![],
        tallies: [Tally::default(); KINDS.len()],
        unread: vec![],
        over: false,
        last_round: ROUNDS,
        quiet_from: None,
    };
    match ran(seed, options, &mut watch) {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

/// The run's rounds under the seed's faults, then once quiet for each kind not yet settled, judged: its trace, or how
/// it failed.
fn ran(seed: u64, options: Options, watch: &mut Watch) -> Result<String, Failure> {
    let mut sim = Sim::<ServedMachine>::start(seed, options, watch)?;
    sim.run_for(MOST_STEPS, watch)?;
    if watch.over && !watch.tallies.iter().all(|tally| tally.settled()) {
        sim.quiet(watch)?;
        watch.quiet_from = Some(watch.round.saturating_add(1));
        watch.last_round = watch.round.saturating_add(ENOUGH);
        watch.over = false;
        sim.run_for(MOST_STEPS, watch)?;
    }
    let landed: BTreeSet<String> = sim.landed().keys().map(|kind| format!("{kind:?}")).collect();
    eprintln!(
        "note: seed {seed}: {}; {} rounds in {}s, quiet from round {:?}; unread: {:?}; faults landed: {landed:?}",
        watch.said(),
        watch.round,
        watch.now_ms / 1_000,
        watch.quiet_from,
        watch.unread
    );
    match watch.failed() {
        None => Ok(sim.trace_hash()),
        Some(message) => Err(Failure {
            seed,
            transition: sim.world().transition(),
            message,
            trace: sim.trace_hash(),
        }),
    }
}
