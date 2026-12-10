//! Whose turn it is at the size cap (t-v2-f1-fix-forward: M1, M2 and L5's negative; focus, a Forum post).
//! An actor whose run failed at its database's size cap waits, and after each wait one thing goes through: a waiting
//! message, or the actor's own work (a due timer, or a library run: a timer's retry, a reconcile or a cleanup). The
//! turn goes to the side that did not have it last. So:
//! - **M1:** when the actor's own work had the last turn and a message waits, the message goes before any library run
//!   the actor owes itself. Main's audit checks a message that starts ahead of a retry, and nothing that starts ahead of
//!   a message, so a core that lets a library run go first is not caught there. Its red is that plant escaping main's
//!   audit (v2-defaults-plant writes it); this scenario places the case and says how often it did.
//! - **M2:** the audit counts each exemption it grants and each limit it holds, so a run says how often each was used.
//!   Main names the two exemptions and not the two limits: a retry, or a due timer, that went ahead of a second message.
//!   This scenario places all four and holds each to its label, so on main it fails for the two labels never added:
//!   missing coverage, which is M2's defect.
//! - **L5's negative:** when a message had the last turn, a timer is due and another message waits, the timer goes
//!   first. Its red is v2-defaults-plant's plant, which starts the second message. This scenario counts each ask that
//!   came in that state and was not refused, and holds that the next run to start was the timer's, not a message's.
//!   An end with no start (a library run's, an unload, a storage failure, a restart) judges nothing.
//!
//! One node under the seed's own faults, at their own rates, under the small-cap profile (`Caps::Small`), as a short
//! run fills an actor of 4 MiB. Bells are armed while there is room, and are due once the actor is full. The fill steps
//! its writes down in size until even the smallest fails, so every fire, retry and write fails at the cap from then on,
//! and a read is the only run that ends well. Then a caller asks the actor, now and then, for a small write or a read,
//! for 90 simulated minutes, sometimes two asks at once, at times the seed draws. It also aims reads at the end each
//! failure's wait should have by the kernel's own doubling, a few milliseconds apart, until one is taken: an ask that
//! comes as a wait ends meets the actor's own work. Its node lets an actor go after 30 s with nothing to do, and a wait
//! at the cap counts as nothing, so a long wait unloads it: that ends the retry it owed, and its next load, a message's,
//! finds its timers due.
//!
//! What the run reads is what callers are told, the runs the node reports (messages, timer fires, rollbacks, commits),
//! when the node says the actor's next timer is due, and its restarts. It reads nothing of the kernel's mark or of the
//! core's report, and it counts outside the simulator (crates/temper-sim/ is unchanged):
//! - **At the cap** is when a run rolled back, then an ask was refused at the cap, with no write committed since.
//! - **Last turn** is the kind of the run that went last: a message's, or the actor's own (a fire, or a library run,
//!   which the node reports only by its end: a rollback or a commit with no run under way).
//! - **A retry is owed** after a fire rolled back, until a library run ends (a retry goes before a reconcile or a
//!   cleanup) or the actor is unloaded or lost.
//! - **A timer is due** when the node's earliest timer for the actor is at or before its wall clock.
//! - Each ask is counted in the state it was sent in, once its turn started (answered, committed, or its handler
//!   failed): an ask to an actor this node holds is refused or taken in the step that sends it, and taken only when
//!   the actor runs nothing and nothing waits.
//!
//! What it does not see, so a count can be off: a load or rebuild that ends with no run, which the core counts as the
//! last turn (a wake's load as the actor's own, a message's as a message's), a timer run that found nothing due, a
//! reconcile or cleanup owed, and a timer's pace letting a message by. M1's audit takes the last turn from the core's
//! own report (v2-actor-db-cap, 1 Dec), so it can't catch a core that reports its last turn wrongly; this scenario
//! doesn't read that report either. A run that places a scenario's case no time says "nothing tested" and fails, with
//! what it reached.
//!
//! check = "a_waiting_message_goes_before_the_actors_own_work_at_its_cap"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "each_turn_at_the_size_cap_is_counted"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "a_due_timer_goes_before_a_second_message_at_its_cap"
//! covers = ["S-LOG-10"]
//! route = "dst"

use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::Caps;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Text, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name_of;
use temper_kernel::commit::{MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::outcome::ReadRequest;
use temper_sim::{Event, Failure, Options, Scenario, Schedule, SendError, Sim, World};
use temper_step::TransitionTable;

use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_waiting_message_goes_before_the_actors_own_work_at_its_cap",
        run: a_waiting_message_goes_before_the_actors_own_work_at_its_cap,
    },
    Entry {
        name: "each_turn_at_the_size_cap_is_counted",
        run: each_turn_at_the_size_cap_is_counted,
    },
    Entry {
        name: "a_due_timer_goes_before_a_second_message_at_its_cap",
        run: a_due_timer_goes_before_a_second_message_at_its_cap,
    },
];

type M = MachineFrom<Fixture>;

/// Fields of a pile, each set from one input, so one move commits that many times its bytes.
const COPIES: usize = 16;
/// Bytes of the largest input, under what one message may carry in the small-cap profile.
const BIG: usize = 60_000;
/// Piles an actor under the small-cap profile can't hold.
const PILES: usize = 12;
/// The sizes the fill steps down through, and how many writes of each it tries at most.
const SIZES: [usize; 6] = [BIG, 16_000, 4_000, 800, 100, 10];
const TRIES: usize = 300;
/// Bells, and how long after it is armed each is due: well after the fill, so each fire fails at the cap.
const BELLS: usize = 4;
const BELL_BYTES: usize = 6_000;
const DUE_IN_MS: i128 = 900_000;
/// How long one ask of the fill, sent again after each other end, is tried for, and how long its caller waits for it.
const SETTLES_WITHIN_MS: u64 = 900_000;
const PATIENCE_MS: u64 = 90_000;
/// How long the asks at the cap go on, and the least and the most time between them.
const ASKING_MS: u64 = 5_400_000;
const ASK_AFTER_MS: u64 = 300;
const ASK_SPREAD_MS: usize = 1_500;
/// How long an actor stays loaded with nothing to do. A wait at its cap counts as nothing to do, so a wait longer than
/// this unloads it, which ends the retry it owed and leaves its due timers to its next load. The waits double from 2 s
/// to 300 s, so the shorter waits keep it loaded and the longer ones let it go.
const IDLE_MS: u64 = 30_000;
/// The first wait at the cap and the longest, as `temperd_execution::Config::default()` has them (`cap_wait_ms`,
/// `cap_wait_max_ms`). The asks only aim by them, so a wait the node draws otherwise costs a missed aim, not a verdict.
const FIRST_WAIT_MS: u64 = 2_000;
const LONGEST_WAIT_MS: u64 = 300_000;
/// Around the end each failure's wait should have, an ask every few milliseconds, from a little before it to a little
/// after, until one is taken: an ask that comes as a wait ends meets the actor's own work, which would go then.
const AIM_BEFORE_MS: u64 = 100;
const AIM_AFTER_MS: u64 = 400;
const AIM_EVERY_MS: u64 = 5;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this scenario's app is a name")
}

fn field(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn record(set: &str, notes: &[String], parent: Option<&str>) -> Record {
    let statuses = ["Kept", "Rung"];
    let mut fields = vec![field(
        "status",
        Type::Sum(statuses.iter().map(|one| (name(one), None)).collect()),
    )];
    fields.extend(notes.iter().map(|note| field(note, Type::Text)));
    Record {
        name: name(set),
        fields,
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn set_to(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn status(variant: &str) -> Effect {
    set_to(
        "status",
        Expr::Variant {
            name: name(variant),
            payload: None,
        },
    )
}

fn write(called: &str, set: &str, notes: &[String], follow_ons: Vec<FollowOn>) -> Action {
    let mut effects = vec![status("Kept")];
    effects.extend(notes.iter().map(|note| set_to(note, Expr::Input(name("note")))));
    Action {
        name: name(called),
        record: name(set),
        sources: Sources::Opening(vec![name("Kept"), name("Rung")]),
        input: InputSchema {
            keys: vec![InputKey {
                name: name("note"),
                ty: Type::Text,
                source: InputSource::Caller,
            }],
        },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn the_app() -> App {
    let note = vec!["note".to_owned()];
    let copies: Vec<String> = (0..COPIES).map(|at| format!("n{at}")).collect();
    let ring = Action {
        name: name("Ring"),
        record: name("Bell"),
        sources: Sources::Statuses(vec![name("Kept")]),
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: vec![status("Rung")],
        follow_ons: vec![],
        published: false,
        sentence: None,
    };
    let arm = FollowOn::ArmTimer {
        timer: name("toll"),
        input: Default::default(),
    };
    let moves = |set: &str, action: &str| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::AgentForPerson),
        what: What::Moves {
            record: RecordRef(name(set)),
            actions: vec![ActionRef(name(action))],
        },
        condition: None,
    };
    App {
        records: vec![
            record("Shelf", &[], None),
            record("Pile", &copies, Some("Shelf")),
            record("Sheet", &note, Some("Shelf")),
            record("Bell", &note, Some("Shelf")),
        ],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![
                moves("Pile", "Stack"),
                moves("Sheet", "Write"),
                moves("Bell", "Arm"),
                moves("Bell", "Ring"),
            ],
        },
        actions: vec![
            write("Stack", "Pile", &copies, vec![]),
            write("Write", "Sheet", &note, vec![]),
            write("Arm", "Bell", &note, vec![arm]),
            ring,
        ],
        rules: vec![],
        timers: vec![Timer {
            name: name("toll"),
            record: name("Bell"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(DUE_IN_MS))),
            },
            fires: name("Ring"),
        }],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

#[derive(Debug)]
struct Fixture;
impl MoveTable for Fixture {
    fn table() -> TransitionTable {
        TransitionTable::new(the_app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-cap-turns".to_owned(),
            control_position: 1,
        }
    }
}

fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

fn on_the_shelf(own: &str) -> OpaqueId {
    OpaqueId::of_child(&OpaqueId::new("full".to_owned()), own)
}

fn a_move((set, action, own): (&str, &str, &str), key: &str, bytes: usize) -> Vec<u8> {
    MoveRequest {
        set: name(set),
        action: name(action),
        record: on_the_shelf(own),
        input: vec![("note".to_owned(), Value::Text(Text::new(&"n".repeat(bytes))))],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
    .to_bytes()
    .expect("a move encodes")
}

fn a_read() -> Vec<u8> {
    ReadRequest {
        record: name("Sheet"),
        id: on_the_shelf("s"),
        principal: the_agent(),
        under: 0,
    }
    .to_bytes()
    .expect("a read encodes")
}

/// How an ask ended, as its caller was told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    Applied,
    /// It ran: answered with no move (a read), or its handler failed.
    Ran,
    /// Refused before it ran, as its actor waits at its size cap.
    AtItsCap,
    Other,
}

/// Whose turn a run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Turn {
    Message,
    /// The actor's own: a timer's fire or a library run.
    Own,
}

/// What was under way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Running {
    Message,
    Fire,
}

/// The state an ask was sent in.
#[derive(Clone, Copy, Debug)]
struct Sent {
    at_cap: bool,
    last: Option<Turn>,
    /// The last message or fire that started, which a library run does not change.
    last_started: Option<Turn>,
    retry: bool,
    due: bool,
    /// The node held the actor loaded.
    loaded: bool,
}

/// The cases, each counted once for each ask that ran after it was sent in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Case {
    /// The actor's own work went last, a retry is owed, and a message is taken: M1's case, and the retry exemption.
    AheadOfARetry,
    /// The actor's own work went last at the cap, the last run to start was a message, and a timer is due.
    AheadOfADueTimer,
    /// A message went last, a retry is owed, and another message is taken: the retry goes first.
    RetryFirst,
    /// A message went last, no retry is owed, a timer is due, and another message is taken: the timer goes first.
    TimerFirst,
}

impl Case {
    const ALL: [Self; 4] = [
        Self::AheadOfARetry,
        Self::AheadOfADueTimer,
        Self::RetryFirst,
        Self::TimerFirst,
    ];

    /// The audit's label for the case (names-and-answers.md, sections 3 and 4).
    const fn label(self) -> &'static str {
        match self {
            Self::AheadOfARetry => "a message took its turn at the size cap before a retry run",
            Self::AheadOfADueTimer => "a message took its turn at the size cap before a due timer",
            Self::RetryFirst => "a retry run went ahead of a second message at the size cap",
            Self::TimerFirst => "a due timer went ahead of a second message at the size cap",
        }
    }

    fn of(sent: Sent) -> Vec<Self> {
        let mut cases = vec![];
        if !sent.at_cap {
            return cases;
        }
        match sent.last {
            Some(Turn::Own) => {
                if sent.retry {
                    cases.push(Self::AheadOfARetry);
                }
                if sent.due && sent.last_started == Some(Turn::Message) {
                    cases.push(Self::AheadOfADueTimer);
                }
            }
            Some(Turn::Message) if sent.retry => cases.push(Self::RetryFirst),
            Some(Turn::Message) if sent.due => cases.push(Self::TimerFirst),
            _ => {}
        }
        cases
    }
}

#[derive(Debug, Default)]
struct Watch {
    full: String,
    told: BTreeMap<u64, Told>,
    sent: BTreeMap<u64, Sent>,
    boots: u64,
    running: Option<Running>,
    last: Option<Turn>,
    last_started: Option<Turn>,
    /// A run rolled back with no write committed since, and an ask was refused at the cap after it.
    failed: bool,
    refused: bool,
    retry: bool,
    placed: BTreeMap<Case, usize>,
    /// The wait the node should be in after its last failure, by the kernel's own doubling, and when it should end.
    level_ms: u64,
    aim_at: Option<u64>,
    /// L5: asks sent while a message went last, no retry was owed and a timer was due, and not refused, waiting for
    /// the next run to start; and how the next run was, each time.
    timer_case: BTreeSet<u64>,
    timer_went_first: usize,
    message_went_first: usize,
    /// What the run reached.
    messages: usize,
    fires: usize,
    fires_failed: usize,
    library_ends: usize,
    rollbacks: usize,
    refusals: usize,
    writes: usize,
    asks: usize,
    unloads: usize,
    store_failures: usize,
    aims: usize,
    /// Each state an ask at the cap was sent in, by the last turn, a retry owed, a timer due and the actor loaded: how
    /// many asks were sent in it, how many of those were refused in the step that sent them, and how many ran. What
    /// the cases reached, when one is placed no time.
    states: BTreeMap<State, Counts>,
}

/// A state an ask at the cap was sent in: the last turn, a retry owed, a timer due, and the actor loaded.
type State = (Option<Turn>, bool, bool, bool);
/// Of the asks sent in a state: how many were sent, refused in the step that sent them, and ran.
type Counts = (usize, usize, usize);

impl Watch {
    fn new() -> Self {
        Self {
            full: actor_name_of(&the_app(), &name("Sheet"), &on_the_shelf("s")),
            ..Self::default()
        }
    }

    fn reached(&self) -> String {
        let placed: Vec<String> = Case::ALL
            .iter()
            .map(|case| format!("{case:?} {}", self.placed.get(case).copied().unwrap_or(0)))
            .collect();
        format!(
            "placed: {}; {} asks, {} messages ran, {} fires ({} rolled back), {} library runs ended, {} rollbacks, {} \
             refusals at the cap, {} writes committed, {} unloads, {} storage failures, {} aims at a wait's end; at a \
             due timer after a message, the timer went first {} times and a message {}; asks at the cap by last turn, \
             retry owed, timer due and loaded, sent, refused as sent and ran: {}",
            placed.join(", "),
            self.asks,
            self.messages,
            self.fires,
            self.fires_failed,
            self.library_ends,
            self.rollbacks,
            self.refusals,
            self.writes,
            self.unloads,
            self.store_failures,
            self.aims,
            self.timer_went_first,
            self.message_went_first,
            self.states
                .iter()
                .map(|((last, retry, due, loaded), (sent, refused, ran))| {
                    format!("{last:?}/{retry}/{due}/{loaded} {sent} {refused} {ran}")
                })
                .collect::<Vec<_>>()
                .join(", ")
        )
    }

    fn placed(&self, case: Case) -> usize {
        self.placed.get(&case).copied().unwrap_or(0)
    }

    fn due(&self, world: &World<'_>) -> bool {
        let nodes = world.nodes();
        let Some(node) = nodes.first() else {
            return false;
        };
        match (node.earliest_timer_ms(&self.full), node.wall_ms()) {
            (Some(due), Some(wall)) => due <= wall,
            _ => false,
        }
    }

    fn sent_now(&self, world: &World<'_>) -> Sent {
        Sent {
            at_cap: self.failed && self.refused,
            last: self.last,
            last_started: self.last_started,
            retry: self.retry,
            due: self.due(world),
            loaded: world
                .nodes()
                .first()
                .is_some_and(|node| node.actors().contains(&self.full)),
        }
    }

    /// A run with nothing under way ended: a library run's, as only a library run starts with no event.
    fn library_ended(&mut self) {
        self.next_started(None);
        self.library_ends += 1;
        self.last = Some(Turn::Own);
        self.retry = false;
    }

    /// The next run started, or nothing that can be judged comes now: each ask waiting in L5's case is judged by it.
    fn next_started(&mut self, timer: Option<bool>) {
        let waiting = std::mem::take(&mut self.timer_case).len();
        match timer {
            Some(true) => self.timer_went_first += waiting,
            Some(false) => self.message_went_first += waiting,
            None => {}
        }
    }

    fn ran(&mut self, call: u64, told: Told) {
        if told == Told::AtItsCap {
            self.timer_case.remove(&call);
        }
        self.told.insert(call, told);
        let Some(sent) = self.sent.remove(&call) else {
            return;
        };
        // Its turn started: it ran and ended either way, or committed.
        if matches!(told, Told::Ran | Told::Applied) {
            self.count(sent);
        }
    }

    /// An ask sent in this state ran: each case it places is counted, and its state.
    fn count(&mut self, sent: Sent) {
        for case in Case::of(sent) {
            *self.placed.entry(case).or_default() += 1;
        }
        if sent.at_cap {
            self.states
                .entry((sent.last, sent.retry, sent.due, sent.loaded))
                .or_default()
                .2 += 1;
        }
    }
}

impl Scenario for Watch {
    fn caps(&self) -> Caps {
        Caps::Small
    }

    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { call, actor, reply, .. } if *actor == self.full => {
                let applied = matches!(
                    MoveReply::from_bytes(reply),
                    Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
                );
                self.ran(*call, if applied { Told::Applied } else { Told::Ran });
            }
            Event::NotAnswered { call, actor, told, .. } if *actor == self.full => {
                // `NeverRan`'s reason has no name outside the runtime, so this reads what it says of itself.
                let said = match told {
                    SendError::Handler(_) => Told::Ran,
                    SendError::NeverRan(_) if format!("{told:?}") == "NeverRan(Refused(AtItsCap))" => Told::AtItsCap,
                    _ => Told::Other,
                };
                if said == Told::AtItsCap {
                    self.refusals += 1;
                    self.refused |= self.failed;
                }
                self.ran(*call, said);
            }
            Event::Started { actor, .. } if *actor == self.full => {
                self.next_started(Some(false));
                self.messages += 1;
                self.running = Some(Running::Message);
                (self.last, self.last_started) = (Some(Turn::Message), Some(Turn::Message));
            }
            Event::TimerStarted { actor, timer, .. } if *actor == self.full && timer.starts_with("toll") => {
                self.next_started(Some(true));
                self.fires += 1;
                self.running = Some(Running::Fire);
                (self.last, self.last_started) = (Some(Turn::Own), Some(Turn::Own));
            }
            Event::RolledBack { actor, .. } if *actor == self.full => {
                self.rollbacks += 1;
                self.level_ms = if self.level_ms == 0 {
                    FIRST_WAIT_MS
                } else {
                    (self.level_ms * 2).min(LONGEST_WAIT_MS)
                };
                self.aim_at = Some(world.elapsed_ms() + self.level_ms);
                match self.running.take() {
                    Some(Running::Fire) => {
                        self.fires_failed += 1;
                        self.retry = true;
                    }
                    Some(Running::Message) => {}
                    None => self.library_ended(),
                }
                if !self.failed {
                    (self.failed, self.refused) = (true, false);
                }
            }
            Event::Committed { actor, made, call, .. } if *actor == self.full => {
                let running = self.running.take();
                if running.is_none() && call.is_none() {
                    self.library_ended();
                }
                if !made.is_empty() {
                    self.level_ms = 0;
                    self.writes += 1;
                    (self.failed, self.refused) = (false, false);
                }
            }
            // A read commits nothing, so its end is its finish. A fire's end is its commit or rollback.
            Event::Finished { actor, .. } if *actor == self.full && self.running == Some(Running::Message) => {
                self.running = None;
            }
            Event::Unloaded { actor, .. } if *actor == self.full => {
                self.next_started(None);
                self.unloads += 1;
                (self.running, self.retry) = (None, false);
            }
            Event::StoreFailed { actor, .. } if *actor == self.full => {
                self.next_started(None);
                self.store_failures += 1;
                (self.running, self.retry) = (None, false);
                (self.failed, self.refused) = (false, false);
            }
            _ => {}
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let boots = world.nodes().first().map_or(0, |node| node.boots());
        if boots != self.boots {
            self.boots = boots;
            self.next_started(None);
            (self.level_ms, self.aim_at) = (0, None);
            (self.running, self.retry) = (None, false);
            (self.failed, self.refused) = (false, false);
            (self.last, self.last_started) = (None, None);
        }
        Ok(())
    }
}

fn now(sim: &Sim<M>) -> u64 {
    sim.world().elapsed_ms()
}

fn send(sim: &mut Sim<M>, watch: &mut Watch, body: &[u8]) -> Result<u64, Failure> {
    let full = watch.full.clone();
    let sent = watch.sent_now(&sim.world());
    let started = (watch.messages, watch.fires);
    let call = sim.send(1, &full, body, watch)?;
    // An ask that ended in the step that sent it is already counted; one that hasn't is counted once it ends.
    if !watch.told.contains_key(&call) {
        watch.sent.insert(call, sent);
    } else if matches!(watch.told.get(&call), Some(Told::Ran | Told::Applied)) {
        watch.count(sent);
    }
    if sent.at_cap {
        let refused = usize::from(watch.told.get(&call) == Some(&Told::AtItsCap));
        let state = watch
            .states
            .entry((sent.last, sent.retry, sent.due, sent.loaded))
            .or_default();
        (state.0, state.1) = (state.0 + 1, state.1 + refused);
    }
    // A run may start in the step that sends it, before the ask is known here, so that start judges it at once.
    if Case::of(sent).contains(&Case::TimerFirst) && watch.told.get(&call) != Some(&Told::AtItsCap) {
        if watch.messages > started.0 {
            watch.message_went_first += 1;
        } else if watch.fires > started.1 {
            watch.timer_went_first += 1;
        } else {
            watch.timer_case.insert(call);
        }
    }
    watch.asks += 1;
    Ok(call)
}

fn pass(sim: &mut Sim<M>, watch: &mut Watch, ms: u64) -> Result<(), Failure> {
    let until = now(sim) + ms;
    while now(sim) < until {
        sim.run_for(1, watch)?;
    }
    Ok(())
}

/// Asks this, again after each refusal or fault, until it applied or its run failed. Says how it ended.
fn settled(sim: &mut Sim<M>, watch: &mut Watch, body: &[u8]) -> Result<Told, Failure> {
    let until = now(sim) + SETTLES_WITHIN_MS;
    while now(sim) < until {
        let call = send(sim, watch, body)?;
        let patience = now(sim) + PATIENCE_MS;
        while !watch.told.contains_key(&call) && now(sim) < patience {
            sim.run_for(1, watch)?;
        }
        match watch.told.remove(&call) {
            Some(told @ (Told::Applied | Told::Ran)) => return Ok(told),
            _ => pass(sim, watch, 500)?,
        }
    }
    Ok(Told::Other)
}

/// Arms the bells, then fills the actor until its smallest write fails. Says whether it did.
fn fill(sim: &mut Sim<M>, watch: &mut Watch) -> Result<bool, Failure> {
    for at in 0..BELLS {
        let body = a_move(("Bell", "Arm", &format!("b{at}")), &format!("arm-{at}"), BELL_BYTES);
        if settled(sim, watch, &body)? != Told::Applied {
            return Ok(false);
        }
    }
    for at in 0..PILES {
        let body = a_move(("Pile", "Stack", &format!("p{at}")), &format!("stack-{at}"), BIG);
        if settled(sim, watch, &body)? != Told::Applied {
            break;
        }
    }
    let mut key = 0_usize;
    let mut full = false;
    for bytes in SIZES {
        full = false;
        for _ in 0..TRIES {
            key += 1;
            let body = a_move(("Sheet", "Write", "s"), &format!("top-{key}"), bytes);
            if settled(sim, watch, &body)? != Told::Applied {
                full = true;
                break;
            }
        }
    }
    Ok(full)
}

/// A small write or a read, now and then, sometimes two at once, and asks aimed at the end of each failure's wait.
fn ask_at_the_cap(sim: &mut Sim<M>, watch: &mut Watch, seed: u64) -> Result<(), Failure> {
    let mut draw = Schedule::stream(seed, "cap turns asks");
    let until = now(sim) + ASKING_MS;
    let mut at = 0_usize;
    while now(sim) < until {
        if let Some(aim) = watch
            .aim_at
            .filter(|aim| *aim <= now(sim) + ASK_AFTER_MS + AIM_BEFORE_MS)
        {
            watch.aim_at = None;
            aimed(sim, watch, aim, &mut at)?;
        }
        let together = 1 + usize::from(draw.choose(4) == 0);
        for _ in 0..together {
            at += 1;
            let body = if draw.choose(2) == 0 {
                a_move(("Sheet", "Write", "s"), &format!("ask-{at}"), 10)
            } else {
                a_read()
            };
            send(sim, watch, &body)?;
        }
        let spread = u64::try_from(draw.choose(ASK_SPREAD_MS)).expect("a draw under 1,500 fits");
        pass(sim, watch, ASK_AFTER_MS + spread)?;
    }
    Ok(())
}

/// Asks every few milliseconds around when a wait should end, until one is taken or the aim is past.
fn aimed(sim: &mut Sim<M>, watch: &mut Watch, aim: u64, at: &mut usize) -> Result<(), Failure> {
    watch.aims += 1;
    let from = aim.saturating_sub(AIM_BEFORE_MS);
    if now(sim) < from {
        pass(sim, watch, from - now(sim))?;
    }
    while now(sim) < aim + AIM_AFTER_MS {
        *at += 1;
        let call = send(sim, watch, &a_read())?;
        pass(sim, watch, AIM_EVERY_MS)?;
        if watch.told.get(&call) != Some(&Told::AtItsCap) {
            break;
        }
    }
    Ok(())
}

/// Fills the actor and asks it at its cap, or says why nothing was tested when the fill never reached the cap.
fn driven(seed: u64) -> Result<Result<(Sim<M>, Watch), Ending>, Failure> {
    let mut watch = Watch::new();
    let options = Options {
        nodes: vec![1],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut sim = Sim::<M>::start(seed, options, &mut watch)?;
    if !fill(&mut sim, &mut watch)? {
        let why = format!(
            "nothing tested: the fill never reached the size cap (a bell was not armed, or the smallest write never failed); {}",
            watch.reached()
        );
        return Ok(Err(Ending::failed(sim.trace_hash(), why)));
    }
    ask_at_the_cap(&mut sim, &mut watch, seed)?;
    Ok(Ok((sim, watch)))
}

fn ended(run: Result<Ending, Failure>) -> Ending {
    run.unwrap_or_else(|failure| {
        let why = format!("transition {}: {}", failure.transition, failure.message);
        Ending::failed(failure.trace, why)
    })
}

/// Passes when the case was placed at least once and the audit raised nothing.
fn placed(seed: u64, case: Case, what: &str) -> Ending {
    ended(driven(seed).map(|run| match run {
        Err(ending) => ending,
        Ok((sim, watch)) if watch.placed(case) == 0 => {
            let why = format!("nothing tested: {what} was never placed; {}", watch.reached());
            Ending::failed(sim.trace_hash(), why)
        }
        Ok((sim, _)) => Ending::passed(sim.trace_hash()),
    }))
}

pub fn a_waiting_message_goes_before_the_actors_own_work_at_its_cap(seed: u64) -> Ending {
    placed(
        seed,
        Case::AheadOfARetry,
        "a message taken at the size cap while a retry was owed and the actor's own work went last",
    )
}

/// Passes when an ask came while a message went last, no retry was owed and a timer was due, and each time the next run
/// to start was the timer's.
pub fn a_due_timer_goes_before_a_second_message_at_its_cap(seed: u64) -> Ending {
    ended(driven(seed).map(|run| match run {
        Err(ending) => ending,
        Ok((sim, watch)) if watch.message_went_first > 0 => {
            let why = format!(
                "a message started at the size cap ahead of a due timer after a message went last, {} times; {}",
                watch.message_went_first,
                watch.reached()
            );
            Ending::failed(sim.trace_hash(), why)
        }
        Ok((sim, watch)) if watch.timer_went_first == 0 => {
            let why = format!(
                "nothing tested: no ask came at the size cap while a message went last, no retry was owed and a timer \
                 was due, with a run started after it; {}",
                watch.reached()
            );
            Ending::failed(sim.trace_hash(), why)
        }
        Ok((sim, _)) => Ending::passed(sim.trace_hash()),
    }))
}

/// Passes when each case was placed and its label added: a run says how often each exemption and limit was used.
pub fn each_turn_at_the_size_cap_is_counted(seed: u64) -> Ending {
    ended(driven(seed).map(|run| match run {
        Err(ending) => ending,
        Ok((sim, watch)) => {
            let missing: Vec<String> = Case::ALL
                .iter()
                .filter(|case| watch.placed(**case) == 0 || !sim.reached(case.label()))
                .map(|case| {
                    format!(
                        "'{}' placed {} times, label added: {}",
                        case.label(),
                        watch.placed(*case),
                        sim.reached(case.label())
                    )
                })
                .collect();
            if missing.is_empty() {
                Ending::passed(sim.trace_hash())
            } else {
                let why = format!(
                    "each exemption and limit at the size cap must be placed and counted by its label, and {} of 4 \
                     were not: {}; {}",
                    missing.len(),
                    missing.join("; "),
                    watch.reached()
                );
                Ending::failed(sim.trace_hash(), why)
            }
        }
    }))
}
