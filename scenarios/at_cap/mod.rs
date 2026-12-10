//! An actor whose database is at its cap costs its node one handler run and one rebuild for each backoff, not one for
//! each ask (S-LOG-10's cap on one actor's database, task t-v2-actor-at-its-cap-stops).
//!
//! An actor is filled by moves alone to its cap, `ACTOR_DATABASE`, until the smallest write fails there with at
//! most three pages left, since a write may need more than one. Its pages are those its newest file in the bucket says it
//! has. Every handler run on it counts: a caller's write or read, the node's own look and journaling, and a
//! timer's fire. The first cap failure of a holding begins a backoff of 2 s, and each after it, twice the last, to 300 s.
//! A backoff may hold one handler run, the probe that failed, and one rebuild. It ends early only with its holding (a
//! restart or a new claim takes what a process holds) or with a write that committed, a library run's such as a timer's
//! Retry included, which its database's count of commits says: a read that worked says nothing of
//! room, so a slot it takes doubles the wait as a failed run does (focus's last rule). A commit that ends it keeps its
//! level: the next cap failure doubles it, unless the node starts again from its first wait (`Watch::held_by` and
//! `Watch::failed` cite each place it does). A rollback while a fault fills or fails the node's disk is no cap failure,
//! and nothing here reads an error's text.
//!
//! A backoff that a library run's commit ends early hides the next run from that bar: before the fix, a failed fire's
//! Retry commits before anything else runs. So two cap failures must also be at least the least wait then in force
//! apart (`Gap`), whatever committed between them. A read doesn't fail at the cap, so only the first bar sees one.
//!
//! Each case runs twice under the seed's own faults: at the cap, and the same with no cap. The second says what a healthy
//! actor on the same node waits in simulated time, over the asks whose node lived through them. A run stops at its bound,
//! or once the bar is broken and ten rebuilds are counted.
//!
//! - A caller asks every 2.5 s, every fourth ask a read, beside one armed timer.
//! - Four outside calls are pending, and nothing asks but the node's own work (`node_task`).
//! - 24 timers come due and nothing asks.
//!
//! Four more leave room for a small write and not for a bell's fire, and count from before the first failure:
//!
//! - (a) A delete refused in a wait that a failed fire began is sent again 1 s after that wait, or the next, is over, as
//!   a timer due at its end could have the slot first and the slot is held for a caller for one wait. It has one of
//!   those two slots, commits, and a run then begins sooner than a backoff would let one. Nothing else asks but
//!   the write that shows this. The app's language has no delete: it clears a record's note, a commit small enough for
//!   the room left, and frees none.
//! - (b) A caller reads every 2.5 s while timers are due. No three slots in a row go to one side while both want them.
//! - (c) A caller reads every 2.5 s after a write of its failed. Each slot is one run, and doubles the wait: the longest
//!   wait a run reaches, which a restart cuts short, is said and not required.
//! - (d) A write refused in a wait is never sent again. A due timer has the slot by the end of the next two waits.
//!
//! The last is the dropped-reply case, focus's condition for deploying the fix:
//!
//! An actor is grown to near its cap, so a small write fits and a large one does not. It asks one effect of an
//! at-most-once destination and one of a destination that honours keys, each answering 5 s or 12 s after it hears the
//! request, by turns. Large writes then fail at the cap until both answers have come, so each reaches its node with a
//! backoff open (`Watch`'s windows) in the process that sent it. With no more large writes, small ones fit, and the
//! actor journals what it can. Then:
//!
//! - each attempt its log says started has an end there;
//! - the at-most-once effect is never sent twice, and ends answered or unknown;
//! - the keyed effect is answered, or its attempt ended unknown and it was sent again under its one key, only after
//!   an end that named when a resend might begin.
//!
//! It doesn't ask that the reply be applied. Nothing is dropped where a node journals a reply at once, so this passes
//! on a kernel with no wait at the cap: it is a guard on a fix that adds one, not a red. It covers an attempt's end
//! (`EffectAsk::End`) and not a module's door call (`DoorEnded`).
//!
//! The kinds of failure (a full disk, a statement that alone crosses the cap, a database already past its cap when it
//! opens) are storage's own: `checks/63-temperd-storm` runs their cases. Each case here holds one of their properties
//! itself: a run that fails at the cap commits nothing, though one statement of it alone crossed the cap, so every
//! rollback finds the database at the commits it stood at (`Watch::rollback_wrote`). Nothing here starts a node on an
//! actor already past its cap: a node's caps are its scenario's for the whole run, so no database outgrows them.
//!
//! Each case has a second form, its name ending `_small`, under the small-cap profile (`Caps::Small`): the same case,
//! its actor's cap and an ask's most 64 times smaller (4 MiB and 64 KiB), and each size it writes scaled to them
//! (`Size`). Waits and windows are the same. The gate runs the small forms (focus, a Forum post).
//!
//! check = "an_actor_at_its_cap_is_refused_before_it_runs"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_backs_off_the_nodes_own_calls"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_backs_off_its_timers"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_leaves_a_trace_of_each_finished_reply"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_lets_a_delete_sent_again_past_due_timers"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_gives_reads_and_due_timers_turns"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_runs_one_steady_read_for_each_backoff"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_is_refused_before_it_runs_small"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_backs_off_the_nodes_own_calls_small"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_backs_off_its_timers_small"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_leaves_a_trace_of_each_finished_reply_small"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_lets_a_delete_sent_again_past_due_timers_small"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_gives_reads_and_due_timers_turns_small"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_runs_one_steady_read_for_each_backoff_small"
//! covers = ["S-LOG-10"]
//! route = "dst"
//!
//! check = "an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer_small"
//! covers = ["S-LOG-10"]
//! route = "dst"

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr};

use temper_egress::effects::KEY_HEADER;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::integration::{Destination, Endpoint, Integration, Reach, Scheme};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::{ACTOR_DATABASE, Caps, Milliseconds};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Text, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name_of;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::effects::{AttemptEnd, EffectAsk, EffectEntry};
use temper_kernel::outcome::ReadRequest;
use temper_sim::outside::{Answer, Outside, Turn};
use temper_sim::{Event, Failure, Options, OutsideWork, Scenario, Sim, World};
use temper_step::TransitionTable;
use temperd_dst::replay::parse_file_key;

use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "an_actor_at_its_cap_is_refused_before_it_runs",
        run: an_actor_at_its_cap_is_refused_before_it_runs,
    },
    Entry {
        name: "an_actor_at_its_cap_is_refused_before_it_runs_small",
        run: an_actor_at_its_cap_is_refused_before_it_runs_small,
    },
    Entry {
        name: "an_actor_at_its_cap_backs_off_the_nodes_own_calls",
        run: an_actor_at_its_cap_backs_off_the_nodes_own_calls,
    },
    Entry {
        name: "an_actor_at_its_cap_backs_off_the_nodes_own_calls_small",
        run: an_actor_at_its_cap_backs_off_the_nodes_own_calls_small,
    },
    Entry {
        name: "an_actor_at_its_cap_backs_off_its_timers",
        run: an_actor_at_its_cap_backs_off_its_timers,
    },
    Entry {
        name: "an_actor_at_its_cap_backs_off_its_timers_small",
        run: an_actor_at_its_cap_backs_off_its_timers_small,
    },
    Entry {
        name: "an_actor_at_its_cap_leaves_a_trace_of_each_finished_reply",
        run: an_actor_at_its_cap_leaves_a_trace_of_each_finished_reply,
    },
    Entry {
        name: "an_actor_at_its_cap_leaves_a_trace_of_each_finished_reply_small",
        run: an_actor_at_its_cap_leaves_a_trace_of_each_finished_reply_small,
    },
    Entry {
        name: "an_actor_at_its_cap_lets_a_delete_sent_again_past_due_timers",
        run: an_actor_at_its_cap_lets_a_delete_sent_again_past_due_timers,
    },
    Entry {
        name: "an_actor_at_its_cap_lets_a_delete_sent_again_past_due_timers_small",
        run: an_actor_at_its_cap_lets_a_delete_sent_again_past_due_timers_small,
    },
    Entry {
        name: "an_actor_at_its_cap_gives_reads_and_due_timers_turns",
        run: an_actor_at_its_cap_gives_reads_and_due_timers_turns,
    },
    Entry {
        name: "an_actor_at_its_cap_gives_reads_and_due_timers_turns_small",
        run: an_actor_at_its_cap_gives_reads_and_due_timers_turns_small,
    },
    Entry {
        name: "an_actor_at_its_cap_runs_one_steady_read_for_each_backoff",
        run: an_actor_at_its_cap_runs_one_steady_read_for_each_backoff,
    },
    Entry {
        name: "an_actor_at_its_cap_runs_one_steady_read_for_each_backoff_small",
        run: an_actor_at_its_cap_runs_one_steady_read_for_each_backoff_small,
    },
    Entry {
        name: "an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer",
        run: an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer,
    },
    Entry {
        name: "an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer_small",
        run: an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer_small,
    },
];

type M = MachineFrom<Fixture>;
/// What one commit asked and journaled of outside effects: the keys and destinations asked, and the entries.
type Effects = (Vec<(String, String)>, Vec<EffectEntry>);

/// Fields of a pile, each set from one input, so one move of one message commits that many times its bytes.
const COPIES: usize = 16;
const PAGE: u64 = 4096;
/// How long after it is armed a bell is due, inside what a case then counts. A fill can take longer, so a case whose
/// every bell rang first has tested none.
const DUE_IN_MS: i128 = 240_000;
/// What a case writes, for the profile of limits its node runs under.
#[derive(Clone, Copy, Debug)]
struct Size {
    caps: Caps,
    /// Bytes of one large input, under what one message may carry.
    big: usize,
    /// The large moves that take the actor most of the way to its cap: each commits `COPIES` times `big`, and its
    /// request beside it.
    stacks: usize,
    /// Bytes of a bell's note where a fire must fail and a small write must not: its commit holds the whole record,
    /// which is more than the `room` left, and eight pages more.
    large: usize,
    /// Pages left under the cap near it: more than any small write needs, and fewer than a large one.
    room: u32,
    /// Bytes of a caller's write that fails at the cap, under what one message may carry.
    ask: usize,
}

impl Size {
    /// The pages of the cap.
    fn cap(self) -> u32 {
        u32::try_from(ACTOR_DATABASE.under(self.caps).value().0 / PAGE).unwrap_or(u32::MAX)
    }
}

impl Default for Size {
    fn default() -> Self {
        REAL
    }
}

/// The real cap, 256 MiB, and a 4 MiB ask.
const REAL: Size = Size {
    caps: Caps::Production,
    big: 3_900_000,
    stacks: 4,
    large: 1_200_000,
    room: 200,
    ask: 65_536,
};

/// The small-cap profile's, 4 MiB and a 64 KiB ask: three stacks, as a move commits its request beside its copies.
const SMALL_CAPS: Size = Size {
    caps: Caps::Small,
    big: 60_000,
    stacks: 3,
    large: 60_000,
    room: 4,
    ask: 16_000,
};
/// A small write, which takes room in a page it shares and no page of its own, and the smallest: the fill ends once
/// the smallest fails at the cap. A change that needs no room of its own, such as one to a row in place, may still fit.
const SMALL: usize = 800;
const SMALLEST: usize = 10;
/// The most pages an actor may have left when the smallest write fails: a write may need more than one.
const LAST_PAGES: u32 = 3;
/// Bells armed then. A fire that fails comes due again later, so each of them may take a slot first.
const LARGE_BELLS: usize = 8;
/// Waits from this one on tell a slot taken at once from one that came after another wait, in steps of seconds.
const LONG_ENOUGH_MS: u64 = 4_000;
/// How long after a wait ends its refused caller asks again: no caller does in the same instant, and the slot is held
/// for one for a whole wait, which is `LONG_ENOUGH_MS` or more. A timer due when the wait ends is there first.
const RESENT_AFTER_MS: u64 = 1_000;
/// How long after a slot is free its run may take to begin: the steps of one ask here take up to about 3 s.
const SOON_MS: u64 = 5_000;
/// How long cases (a) to (d) look.
const TURNS_MS: u64 = 1_800_000;
/// Rebuilds after which a run that broke the bar has shown its rate.
const ENOUGH_REBUILDS: usize = 10;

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

fn copies() -> Vec<String> {
    (0..COPIES).map(|at| format!("n{at}")).collect()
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

fn text(literal: &str) -> Expr {
    Expr::Literal(Value::Text(Text::new(literal)))
}

fn destination(called: &str, host: &str, at_most_once: bool) -> Integration {
    Integration::Destination(Destination {
        name: name(called),
        deadline: Milliseconds(25_000),
        honours_keys: true,
        may_carry_personal_data: true,
        keeps_keys_for: Some(Milliseconds(86_400_000)),
        status_query: None,
        at_most_once,
        reach: Reach::Endpoint(Endpoint {
            scheme: Scheme::Https,
            host: Text::new(host),
            port: 443,
            path_prefix: Text::new("/"),
            streamed: None,
        }),
        middleware: None,
        params: Default::default(),
        keys: vec![],
    })
}

fn the_app() -> App {
    let note = vec!["note".to_owned()];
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
    // Below its destination's prefix, as a request's path is.
    let request = [("method", "POST"), ("path", "notes"), ("body", "note")];
    let call = |to: &str| FollowOn::OutsideCall {
        destination: name(to),
        request: Expr::MakeRecord(request.iter().map(|(key, value)| (name(key), text(value))).collect()),
        paths: OutcomePaths::default(),
    };
    let actions = vec![
        write("Stack", "Pile", &copies(), vec![]),
        write("Write", "Sheet", &note, vec![]),
        write("Arm", "Bell", &note, vec![arm]),
        write("Ask", "Errand", &note, vec![call("mailer")]),
        write("Page", "Errand", &note, vec![call("pager")]),
        ring,
    ];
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
            record("Pile", &copies(), Some("Shelf")),
            record("Sheet", &note, Some("Shelf")),
            record("Bell", &note, Some("Shelf")),
            record("Errand", &note, Some("Shelf")),
        ],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![
                moves("Pile", "Stack"),
                moves("Sheet", "Write"),
                moves("Bell", "Arm"),
                moves("Bell", "Ring"),
                moves("Errand", "Ask"),
                moves("Errand", "Page"),
            ],
        },
        actions,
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
        integrations: vec![
            destination("mailer", "mailer.example.com", false),
            destination("pager", "pager.example.com", true),
        ],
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
            bundle: "bundle-at-cap".to_owned(),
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

fn a_move(shelf: &str, (set, action, own): (&str, &str, &str), key: &str, bytes: usize) -> Vec<u8> {
    MoveRequest {
        set: name(set),
        action: name(action),
        record: OpaqueId::of_child(&OpaqueId::new(shelf.to_owned()), own),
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

/// What a handler run of the capped actor was for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum For {
    /// A caller's move.
    Write,
    /// A caller's read.
    Read,
    /// The node's own look at what its effects need next, which only reads.
    Look,
    /// The node's own journaling of an effect's step.
    Journal,
    /// Any other ask, such as its app's index reading its rows.
    Other,
    /// A timer's fire.
    Fire,
}

/// One backoff of the capped actor in one holding of it, from the cap failure that began it.
#[derive(Clone, Debug)]
struct Window {
    began_ms: u64,
    wait_ms: u64,
    /// The run whose end began it, and every run inside its wait.
    runs: BTreeMap<For, usize>,
    rebuilds: usize,
}

impl Window {
    /// At most one handler run and one rebuild for each backoff.
    fn is_broken(&self) -> bool {
        self.runs.values().sum::<usize>() > 1 || self.rebuilds > 1
    }
}

/// The first wait and the longest, as each node here has them: nothing that configures one sets its own. The doubling
/// is this check's: what a node says its wait is, or its own doubling, would be as wrong as the node.
fn first_and_longest_ms() -> (u64, u64) {
    let node = temperd_execution::Config::default();
    (node.cap_wait_ms, node.cap_wait_max_ms)
}

/// The wait that follows this one, the first if none came before.
fn next_wait_ms(last: Option<u64>) -> u64 {
    let (first, longest) = first_and_longest_ms();
    last.map_or(first, |last| (last * 2).min(longest))
}

/// How long after one cap failure the next one came, and the least wait that then held: one doubling for each cap
/// failure. A lower bound: a slot that commits no write doubles the node's wait too (`again`, cap.rs:122), which this
/// does not model, so the real wait is never shorter.
#[derive(Clone, Copy, Debug)]
struct Gap {
    ms: u64,
    wait_ms: u64,
}

/// The one run a backoff's end gives.
#[derive(Clone, Copy, Debug)]
struct Slot {
    what: For,
    chain: usize,
    /// The window whose wait it came after.
    after: usize,
    /// A timer was due as it began, and a call had ended in that wait, so each side wanted it.
    due: bool,
    asked: bool,
}

/// The commit that ended a backoff, as it was heard: a run may begin in the same step.
#[derive(Clone, Copy, Debug)]
struct Cleared {
    at: u64,
    chain: usize,
    /// The wait of the window it came after, or 0 if none was open.
    wait_ms: u64,
    /// How many runs had begun.
    runs: usize,
    holding: (u64, u64),
}

/// A fault fails the node's reads now, or has damaged its disk.
fn disk_fails(world: &World<'_>) -> bool {
    let nodes = world.nodes();
    let mut ids = nodes.iter().map(|node| node.id());
    ids.any(|id| world.reads_failing(id) || world.disk_damaged(id))
}

/// A timer of the actor's is due, as its node knows them.
fn timer_due(world: &World<'_>, actor: &str) -> bool {
    let nodes = world.nodes();
    let node = nodes.first();
    let due = node.and_then(|node| node.earliest_timer_ms(actor).zip(node.wall_ms()));
    due.is_some_and(|(at, now)| at <= now)
}

#[derive(Default)]
struct Watch {
    full: String,
    size: Size,
    look: Vec<u8>,
    read: Vec<u8>,
    measuring: bool,
    /// Each call that ended: whether its move applied.
    ended: BTreeMap<u64, bool>,
    /// The run under way, by what it is for.
    running: Option<For>,
    /// This node's disk is full by a fault, now and at any time in the run under way.
    disk_full: bool,
    disk_was_full: bool,
    /// Its disk failed its reads, or lay damaged, at any time in the run under way. A read fault lasts for one poll of
    /// a handler, so it is over by the time that run's rollback is heard.
    disk_failed: bool,
    /// The run under way began once the open window's wait was over, so it has that window's one slot.
    in_slot: bool,
    /// Each slot, in order.
    slots: Vec<Slot>,
    /// A call ended in the open window's wait.
    asked_in_wait: bool,
    /// How many times a backoff ended early, so that slots of one chain of backoffs are told from another's.
    chain: usize,
    /// The holding the open window is of: its node's boots and its epoch.
    holding: (u64, u64),
    open: bool,
    /// How long its last backoff was, the least its last cap failure's wait was, and when that failure was. A commit
    /// that ends a backoff leaves all three. `forget` starts the first two again, only where the node starts again.
    level_ms: Option<u64>,
    floor_ms: Option<u64>,
    failed_at: u64,
    /// When the first commit since its last cap failure wrote.
    wrote_at: Option<u64>,
    /// Since its last claim its node unloaded it as idle or as storage had failed, and kept its wait.
    unloaded: bool,
    /// A backoff began since the last close, so the slots since then are one chain's.
    chained: bool,
    /// A library run's commit ended the last backoff, and the next run has the turn its end gave.
    turn_left: bool,
    /// How many commits its database stood at when this holding last said.
    stands_at: Option<u64>,
    /// Rollbacks heard with its database at more commits than it stood at before them.
    rolled_back_wrote: usize,
    windows: Vec<Window>,
    /// Each gap between two cap failures with no reset between. A commit ends no gap, so a retry's can't hide a short
    /// one.
    gaps: Vec<Gap>,
    runs: BTreeMap<For, usize>,
    /// The bell whose fire is under way, and each whose fire committed before anything was measured.
    firing: Option<String>,
    rung_before: BTreeSet<String>,
    cap_failures: usize,
    other_failures: usize,
    rebuilds: usize,
    was_rebuilding: bool,
    /// A caller's write failed at the cap before anything was measured.
    refused: bool,
    /// Each move of the set-up, with the pages the actor's newest file said after it, and how it ended if it did not
    /// apply: what a case that never came to its cap says of how far it came.
    set_up: Vec<String>,
    /// The one ask a case follows, whether the run under way is its, and the write a run of it committed.
    wanted: Vec<u8>,
    asked_for: bool,
    wanted_done: Option<Cleared>,
    /// Its log's commits that asked or journaled an outside effect, by position: the effects' keys and destinations,
    /// and the entries. A commit lost before it was durable goes when another takes its place.
    log: BTreeMap<u64, Effects>,
    /// Each outside effect that log asked, by its key: the destination.
    asked: BTreeMap<String, String>,
    /// What that log journaled of them, in order.
    journal: Vec<EffectEntry>,
}

impl Watch {
    /// Whether a backoff is open now.
    fn waits_at(&self, now: u64) -> bool {
        let last = self.windows.last().filter(|_| self.open);
        last.is_some_and(|last| now < last.began_ms + last.wait_ms)
    }

    /// Reads what a commit asked and journaled of outside effects, from the rows it made. Only a small row can have.
    fn journaled(&mut self, made: &[(Vec<u8>, Vec<u8>)]) {
        let small = made.iter().filter(|(_, value)| value.len() < 100_000);
        for commit in small.filter_map(|(_, value)| CommitRecord::from_row(value).ok()) {
            let asked = commit.asked_effects.iter();
            let asked: Vec<_> = asked
                .map(|one| (one.key.clone(), one.destination.as_str().to_owned()))
                .collect();
            let lost = self.log.split_off(&commit.position);
            if lost.is_empty() && asked.is_empty() && commit.effect_journal.is_empty() {
                continue;
            }
            self.log.insert(commit.position, (asked, commit.effect_journal));
            self.asked = self.log.values().flat_map(|(asked, _)| asked.iter().cloned()).collect();
            self.journal = self
                .log
                .values()
                .flat_map(|(_, entries)| entries.iter().cloned())
                .collect();
        }
    }

    /// A holding that ended took its backoff with it, as what a process holds goes with it.
    fn held_by(&mut self, world: &World<'_>) {
        let boots = world.nodes().first().map_or(0, |node| node.boots());
        let holding = (boots, world.owner_epoch(&self.full).unwrap_or(0));
        if holding != self.holding {
            let (was_boots, was_epoch) = self.holding;
            // The kernel's own resets, by line at dfd1de822e's vendor/temperd/crates/execution/src/core/cap.rs, and no
            // others but `failed`'s. A restarted node has no waits (`Caps::new`, :42).
            let restarted = holding.0 != was_boots;
            // A claim more than one epoch past its wait's (`claimed`, :152-157).
            let claimed_past = holding.1 > was_epoch + 1;
            // Its node lost it (`lost` and `lost_all`, :162-165). No event says so: a claim with neither unload before it
            // is taken as one.
            let lost = holding.1 != was_epoch && !self.unloaded;
            if restarted || claimed_past || lost {
                self.forget();
            }
            self.unloaded = false;
            self.holding = holding;
            self.stands_at = None;
            self.close();
        }
    }

    /// Its next cap failure starts from the first wait.
    fn forget(&mut self) {
        (self.level_ms, self.floor_ms, self.wrote_at) = (None, None, None);
    }

    fn close(&mut self) {
        self.chain += usize::from(self.chained);
        (self.open, self.in_slot, self.chained, self.turn_left) = (false, false, false, false);
    }

    /// A library run committed a write, such as a timer's Retry: that ends the backoff as any write does, and who has
    /// the turn it was for is still counted.
    fn end_wait(&mut self) {
        self.turn_left |= self.open;
        (self.open, self.in_slot) = (false, false);
    }

    /// Whether the actor's database stands at more commits than when it was last asked, so a write committed. A read
    /// or a timer run that finds nothing due commits nothing.
    fn wrote(&mut self, world: &World<'_>) -> bool {
        let now = world.nodes().first().and_then(|node| node.commit_now(&self.full));
        let wrote = self.stands_at.zip(now).is_some_and(|(before, now)| now > before);
        self.stands_at = now;
        wrote
    }

    /// A run that ended with no committed write begins a backoff: the first, or twice the last one's wait, even if a
    /// commit ended that one, unless `forget` came since.
    fn begin(&mut self, what: For, now: u64) {
        let wait_ms = next_wait_ms(self.level_ms);
        self.level_ms = Some(wait_ms);
        (self.open, self.in_slot, self.asked_in_wait) = (true, false, false);
        (self.chained, self.turn_left) = (true, false);
        self.windows.push(Window {
            began_ms: now,
            wait_ms,
            runs: BTreeMap::from([(what, 1)]),
            rebuilds: 0,
        });
    }

    fn ran(&mut self, what: For, world: &World<'_>) {
        self.running = Some(what);
        self.disk_was_full = self.disk_full;
        self.disk_failed = disk_fails(world);
        if !self.measuring {
            return;
        }
        self.held_by(world);
        *self.runs.entry(what).or_default() += 1;
        let now = world.elapsed_ms();
        self.in_slot = false;
        let after = self.windows.len().saturating_sub(1);
        match self.windows.last_mut().filter(|_| self.open) {
            Some(window) if now < window.began_ms + window.wait_ms => *window.runs.entry(what).or_default() += 1,
            None if !self.turn_left => {}
            backoff => {
                self.in_slot = backoff.is_some();
                self.turn_left = false;
                let (chain, asked, due) = (self.chain, self.asked_in_wait, timer_due(world, &self.full));
                self.slots.push(Slot {
                    what,
                    chain,
                    after,
                    due,
                    asked,
                });
            }
        }
    }

    /// A run rolled back. A fault of this node's disk may be why, which says nothing of the cap.
    fn failed(&mut self, what: For, world: &World<'_>) {
        let faulted = self.disk_was_full || self.disk_full || self.disk_failed || disk_fails(world);
        if !self.measuring {
            self.refused |= what == For::Write && !faulted;
            return;
        }
        self.held_by(world);
        if faulted {
            self.other_failures += 1;
            self.close();
            return;
        }
        self.cap_failures += 1;
        let now = world.elapsed_ms();
        // The longest wait has passed since a commit that wrote, with no cap failure (`is_over`, cap.rs:181, which
        // `failed` applies at :103-104 and `committed` at :136-141).
        // This can come sooner than the node's. After storage failed and a restore took the actor back to an earlier
        // commit, a commit whose seq isn't past the node's mark is no write there and only lowers the mark's seq
        // (cap.rs:147-148), but it is a write here. A cap failure at least the longest wait after that commit, and less
        // than that after the first one the node counts, if any, then starts from the first wait here and not there.
        let (_, longest) = first_and_longest_ms();
        if self.wrote_at.is_some_and(|at| now >= at + longest) {
            self.forget();
        }
        if let Some(wait_ms) = self.floor_ms {
            let ms = now - self.failed_at;
            self.gaps.push(Gap { ms, wait_ms });
        }
        // With no wait it is the first, and otherwise twice the last (`failed`, cap.rs:91-104).
        self.floor_ms = Some(next_wait_ms(self.floor_ms));
        if !self.open || self.in_slot {
            self.begin(what, now);
        }
        (self.failed_at, self.wrote_at) = (now, None);
    }

    fn is_broken(&self) -> bool {
        self.windows.iter().any(Window::is_broken) || self.too_soon().is_some()
    }

    /// One broken check doesn't end a run before the other had cap failures to judge.
    fn is_settled(&self) -> bool {
        self.is_broken() && self.rebuilds >= ENOUGH_REBUILDS
    }

    /// A run that fails at its cap commits nothing, though one statement of it alone crossed the cap
    /// (`one_statement_that_alone_crosses_the_real_size_cap_is_rolled_back`, actor_db.rs:729), so each rollback finds
    /// the database at the commits it stood at.
    fn rollback_wrote(&self) -> Option<String> {
        (self.rolled_back_wrote > 0).then(|| {
            format!(
                "{} rollbacks found its database at more commits than before them",
                self.rolled_back_wrote
            )
        })
    }

    /// What is wrong with how far apart its cap failures came, if something is.
    fn too_soon(&self) -> Option<String> {
        let short: Vec<&Gap> = self.gaps.iter().filter(|gap| gap.ms < gap.wait_ms).collect();
        let one = short.first()?;
        Some(format!(
            "{} of {} gaps between cap failures were shorter than the least wait then in force ({} ms in one of {} ms)",
            short.len(),
            self.gaps.len(),
            one.ms,
            one.wait_ms
        ))
    }
}

impl Scenario for Watch {
    fn caps(&self) -> Caps {
        self.size.caps
    }

    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { call, reply, .. } => {
                let applied = matches!(
                    MoveReply::from_bytes(reply),
                    Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
                );
                self.ended.insert(*call, applied);
                self.asked_in_wait |= self.waits_at(world.elapsed_ms());
            }
            Event::NotAnswered { call, .. } => {
                self.ended.insert(*call, false);
                self.asked_in_wait |= self.waits_at(world.elapsed_ms());
            }
            Event::Started { actor, body, .. } if *actor == self.full => {
                self.asked_for = *body == self.wanted;
                let what = if *body == self.look {
                    For::Look
                } else if *body == self.read {
                    For::Read
                } else if MoveRequest::from_bytes(body).is_ok() {
                    For::Write
                } else if EffectAsk::from_bytes(body).is_ok() {
                    For::Journal
                } else {
                    For::Other
                };
                self.ran(what, world);
            }
            Event::TimerStarted { actor, timer, .. } if *actor == self.full => {
                self.asked_for = false;
                self.firing = timer.starts_with("toll/").then(|| timer.clone());
                self.ran(For::Fire, world);
            }
            // A library run's rollback, such as a timer's Retry, comes with no run under way.
            Event::RolledBack { actor, .. } if *actor == self.full => {
                if self.wrote(world) {
                    self.rolled_back_wrote += 1;
                }
                if let Some(what) = self.running.take() {
                    self.failed(what, world);
                }
            }
            // Any write that committed ends the backoff, a library run's too, such as a timer's Retry, though it makes no
            // row. A slot that committed no write doubles the wait.
            Event::Committed { actor, made, .. } if *actor == self.full => {
                let what = self.running.take();
                let wrote = self.wrote(world) || !made.is_empty();
                if self.asked_for && !made.is_empty() {
                    let last = self.windows.last().filter(|_| self.open);
                    self.wanted_done = Some(Cleared {
                        at: world.elapsed_ms(),
                        chain: self.chain,
                        wait_ms: last.map_or(0, |last| last.wait_ms),
                        runs: self.runs.values().sum(),
                        holding: self.holding,
                    });
                }
                if what == Some(For::Fire) && !self.measuring {
                    self.rung_before.extend(self.firing.take());
                }
                self.journaled(made);
                if self.measuring {
                    self.held_by(world);
                    if wrote {
                        self.wrote_at.get_or_insert(world.elapsed_ms());
                    }
                    match what {
                        Some(_) if wrote => self.close(),
                        None if wrote => self.end_wait(),
                        Some(what) if self.in_slot => self.begin(what, world.elapsed_ms()),
                        _ => {}
                    }
                }
            }
            Event::Unloaded { actor, .. } | Event::StoreFailed { actor, .. } if *actor == self.full => {
                self.unloaded = true;
            }
            _ => {}
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.disk_failed |= disk_fails(world);
        if self.measuring {
            self.held_by(world);
        }
        if self.stands_at.is_none() {
            self.wrote(world);
        }
        let now = world.nodes().iter().any(|node| node.rebuilding(&self.full));
        if self.measuring && now && !self.was_rebuilding {
            self.rebuilds += 1;
            if let Some(window) = self.windows.last_mut().filter(|_| self.open) {
                window.rebuilds += 1;
            }
        }
        self.was_rebuilding = now;
        Ok(())
    }
}

/// How many 4 KiB pages this actor's database has once the newest change file the bucket holds for it is applied, as
/// that file's own header says (the size in pages after it, at byte 12, `temperd_storage::ltx`): its committed size as
/// anyone who reads the bucket can see it, which no node is asked for. `None` when the bucket holds no file of it. It
/// copies the bucket, so only set-up moves and the end of a measure ask it.
fn stored_db_pages(sim: &Sim<M>, actor: &str) -> Option<u32> {
    let prefix = Sim::<M>::bucket_prefix(actor);
    let ours = sim
        .stored_objects()
        .into_iter()
        .filter(|(key, _)| key.starts_with(&prefix));
    let files = ours.filter_map(|(key, bytes)| parse_file_key(&key).map(|file| ((file.epoch, file.txid), bytes)));
    let (_, bytes) = files.max_by_key(|(at, _)| *at)?;
    Some(u32::from_be_bytes(bytes.get(12..16)?.try_into().ok()?))
}

/// One step of the run, and whether a fault has filled the node's disk.
fn step(sim: &mut Sim<M>, watch: &mut Watch) -> Result<(), Failure> {
    sim.run_for(1, watch)?;
    watch.disk_full = sim.disk_full_until(1).is_some();
    watch.disk_was_full |= watch.disk_full;
    Ok(())
}

/// Asks this until it applied, under its one key, or a run failed at the cap, and notes it in the set-up. Says whether
/// it applied.
fn until_applied(sim: &mut Sim<M>, watch: &mut Watch, key: &str, body: &[u8]) -> Result<bool, Failure> {
    let applied = asked_until_applied(sim, watch, body)?;
    let pages = stored_db_pages(sim, &watch.full).unwrap_or(0);
    let how = match (applied, watch.refused) {
        (true, _) => "",
        (false, true) => ", refused at the cap",
        (false, false) => ", not applied",
    };
    watch.set_up.push(format!("{key} {pages}{how}"));
    Ok(applied)
}

/// Asks this until it applied, under its one key, or a run failed at the cap. Says whether it applied.
fn asked_until_applied(sim: &mut Sim<M>, watch: &mut Watch, body: &[u8]) -> Result<bool, Failure> {
    let actor = watch.full.clone();
    watch.refused = false;
    for _ in 0..40 {
        let call = sim.send(1, &actor, body, watch)?;
        for _ in 0..4_000 {
            if watch.ended.contains_key(&call) {
                break;
            }
            step(sim, watch)?;
        }
        if watch.ended.remove(&call) == Some(true) {
            return Ok(true);
        }
        if watch.refused {
            return Ok(false);
        }
        for _ in 0..10 {
            step(sim, watch)?;
        }
    }
    Ok(false)
}

/// How far a set-up came, for a case that never came to its cap: each move, with the pages after it, of the cap's. A
/// long one shows its first and last `SHOWN` moves, which hold its large moves and where it stopped.
fn came(watch: &Watch, size: Size) -> String {
    const SHOWN: usize = 12;
    let moves = &watch.set_up;
    let shown = if moves.len() <= 2 * SHOWN {
        moves.join("; ")
    } else {
        let (first, last) = (&moves[..SHOWN], &moves[moves.len() - SHOWN..]);
        format!("{}; ...; {}", first.join("; "), last.join("; "))
    };
    format!(". Set-up, in pages of {}: {shown}", size.cap())
}

/// Writes the large moves that take it most of the way to its cap. Says which never applied, if one did not.
fn stack(sim: &mut Sim<M>, watch: &mut Watch) -> Result<Option<String>, Failure> {
    let size = watch.size;
    for at in 0..size.stacks {
        let key = format!("stack-{at}");
        if !until_applied(
            sim,
            watch,
            &key,
            &a_move("full", ("Pile", "Stack", "p"), &key, size.big),
        )? {
            return Ok(Some(key));
        }
    }
    Ok(None)
}

/// Gives the actor its timers and its outside calls and, unless this is the baseline, grows its database to its cap by
/// moves alone, until the smallest write fails within `LAST_PAGES` of it. Says how many pages the bucket's newest file
/// says it has then, or what never came.
fn fill(sim: &mut Sim<M>, watch: &mut Watch, case: Case) -> Result<Result<u32, String>, Failure> {
    let full = watch.full.clone();
    if case.filled
        && let Some(key) = stack(sim, watch)?
    {
        return Ok(Err(key));
    }
    let mut asks: Vec<(String, Vec<u8>)> = vec![];
    // Long ids, so that few timers fill a page and a retried one may need another.
    let long = "x".repeat(840);
    for at in 0..case.bells {
        let (key, own) = (format!("arm-{at}"), format!("b{at:03}{long}"));
        asks.push((key.clone(), a_move("full", ("Bell", "Arm", &own), &key, 6_000)));
    }
    for at in 0..case.errands {
        let (key, own) = (format!("ask-{at}"), format!("e{at}"));
        asks.push((key.clone(), a_move("full", ("Errand", "Ask", &own), &key, 10)));
    }
    for (key, body) in asks {
        if !until_applied(sim, watch, &key, &body)? {
            return Ok(Err(key));
        }
    }
    let mut most = watch.size.big;
    for at in (0..400).filter(|_| case.filled) {
        let left = watch
            .size
            .cap()
            .saturating_sub(stored_db_pages(sim, &full).unwrap_or(0)) as usize;
        let bytes = match left {
            0 => SMALL,
            1..=3 => 3_000,
            _ => (left - 3) * 4_092,
        }
        .min(most);
        let key = format!("top-{at}");
        if until_applied(sim, watch, &key, &a_move("full", ("Sheet", "Write", "s"), &key, bytes))? {
            continue;
        }
        if !watch.refused {
            return Ok(Err(key));
        }
        if bytes == SMALLEST {
            return Ok(Ok(stored_db_pages(sim, &full).unwrap_or(0)));
        }
        most = if bytes == SMALL { SMALLEST } else { SMALL };
    }
    if case.filled {
        return Ok(Err("the smallest write, failing at the cap,".to_owned()));
    }
    Ok(Ok(stored_db_pages(sim, &full).unwrap_or(0)))
}

/// What one case asks of its actor.
#[derive(Clone, Copy, Debug)]
struct Case {
    size: Size,
    filled: bool,
    /// How often a caller asks the capped actor, every fourth ask a read.
    asks_every_ms: Option<u64>,
    bells: usize,
    errands: usize,
    window_ms: u64,
}

/// What one run of a case came to.
struct Measured {
    watch: Watch,
    filled_to: Result<u32, String>,
    pages: u32,
    ms: u64,
    sent: usize,
    /// How long each of the healthy actor's asks waited whose node lived through it, in order.
    waits: Vec<u64>,
    unanswered: usize,
    trace: String,
}

impl Measured {
    fn wait_at(&self, percent: usize) -> Option<u64> {
        let last = self.waits.len().checked_sub(1)?;
        self.waits.get((self.waits.len() * percent / 100).min(last)).copied()
    }

    fn said(&self) -> String {
        let (count, p50, p90, most) = (self.waits.len(), self.wait_at(50), self.wait_at(90), self.waits.last());
        format!(
            "the healthy actor's waits: {count} answered, p50 {p50:?} ms, p90 {p90:?} ms, most {most:?} ms, {} not \
             answered",
            self.unanswered
        )
    }
}

fn shelf(of: &str) -> String {
    let sheet = OpaqueId::of_child(&OpaqueId::new(of.to_owned()), "s");
    actor_name_of(&the_app(), &name("Sheet"), &sheet)
}

/// One node over this outside world, under the seed's own faults, and what watches its actor.
fn started(seed: u64, outside: &Outside, size: Size) -> Result<(Sim<M>, Watch), Failure> {
    let read = ReadRequest {
        record: name("Sheet"),
        id: OpaqueId::of_child(&OpaqueId::new("full".to_owned()), "s"),
        principal: the_agent(),
        under: 0,
    };
    let mut watch = Watch {
        full: shelf("full"),
        size,
        look: EffectAsk::Next.to_bytes().expect("a look encodes"),
        read: read.to_bytes().expect("a read encodes"),
        ..Watch::default()
    };
    let options = Options {
        nodes: vec![1],
        outside: Some(OutsideWork {
            world: outside.clone(),
            integrations: the_app().integrations,
        }),
        ..Options::default()
    };
    let sim = Sim::<M>::start(seed, options, &mut watch)?;
    Ok((sim, watch))
}

fn measured(seed: u64, case: Case) -> Result<Measured, Failure> {
    let (full, well) = (shelf("full"), shelf("well"));
    let (mut sim, mut watch) = started(seed, &Outside::new(seed), case.size)?;
    let filled_to = fill(&mut sim, &mut watch, case)?;
    let from = sim.world().elapsed_ms();
    let (mut next_full, mut next_well, mut sent) = (from, from, 0_usize);
    // The healthy actor's asks out: when each was sent, and its node's boots then.
    let mut out: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    let (mut waits, mut unanswered) = (vec![], 0);
    let boots_of = |sim: &Sim<M>| sim.world().nodes().first().map_or(0, |node| node.boots());
    watch.measuring = filled_to.is_ok();
    while watch.measuring {
        let now = sim.world().elapsed_ms();
        if now >= from + case.window_ms || watch.is_settled() {
            break;
        }
        if let Some(every) = case.asks_every_ms
            && now >= next_full
        {
            next_full = now + every;
            sent += 1;
            let body = if sent.is_multiple_of(4) {
                watch.read.clone()
            } else {
                a_move(
                    "full",
                    ("Sheet", "Write", "s"),
                    &format!("ask-full-{sent}"),
                    case.size.ask,
                )
            };
            sim.send(1, &full, &body, &mut watch)?;
        }
        if now >= next_well {
            next_well = now + 1_000;
            let body = a_move("well", ("Sheet", "Write", "s"), &format!("well-{now}"), 64);
            let boots = boots_of(&sim);
            out.insert(sim.send(1, &well, &body, &mut watch)?, (now, boots));
        }
        step(&mut sim, &mut watch)?;
        let (now, boots) = (sim.world().elapsed_ms(), boots_of(&sim));
        for (call, applied) in std::mem::take(&mut watch.ended) {
            match out.remove(&call) {
                Some((asked, then)) if then == boots && applied => waits.push(now - asked),
                Some((_, then)) if then == boots => unanswered += 1,
                _ => {}
            }
        }
    }
    waits.sort_unstable();
    Ok(Measured {
        filled_to,
        pages: stored_db_pages(&sim, &full).unwrap_or(0),
        ms: sim.world().elapsed_ms() - from,
        sent,
        waits,
        unanswered,
        trace: sim.trace_hash(),
        watch,
    })
}

/// What broke the bar in a run at the cap, held to the same case's run with no cap, if anything did.
fn broken(case: Case, plain: &Measured, capped: &Measured) -> Option<String> {
    let watch = &capped.watch;
    let cap = || case.size.cap();
    match &capped.filled_to {
        Err(key) => {
            return Some(format!(
                "nothing tested: {key} never came, so the actor never came to its cap{}",
                came(watch, case.size)
            ));
        }
        Ok(pages) if *pages + LAST_PAGES < cap() => {
            return Some(format!(
                "nothing tested: the smallest write failed at {pages} pages, and its cap is {}",
                cap()
            ));
        }
        Ok(_) => {}
    }
    let mut wrong = vec![];
    let bad: Vec<&Window> = watch.windows.iter().filter(|window| window.is_broken()).collect();
    if !bad.is_empty() {
        let shown: Vec<String> = bad
            .iter()
            .take(3)
            .map(|window| {
                format!(
                    "{:?} and {} rebuilds in one of {} ms",
                    window.runs, window.rebuilds, window.wait_ms
                )
            })
            .collect();
        wrong.push(format!(
            "{} of {} backoffs held more than one handler run or one rebuild ({})",
            bad.len(),
            watch.windows.len(),
            shown.join("; ")
        ));
    }
    wrong.extend(watch.too_soon());
    wrong.extend(watch.rollback_wrote());
    if watch.cap_failures == 0 {
        wrong.push(format!(
            "nothing tested: no run failed at the cap{}",
            came(watch, case.size)
        ));
    }
    if case.bells > 0 && watch.rung_before.len() >= case.bells {
        wrong.push("nothing tested of its timers: each fired before the actor was at its cap".to_owned());
    }
    if capped.pages > cap() {
        wrong.push(format!(
            "its database was committed at {} pages, past its cap",
            capped.pages
        ));
    }
    match (capped.wait_at(50), plain.wait_at(90)) {
        (Some(with), Some(without)) if with > without => wrong.push(format!(
            "the healthy actor's median wait, {with} ms, is past the {without} ms that nine in ten took with no cap"
        )),
        (Some(_), Some(_)) => {}
        _ => wrong.push("nothing tested of the healthy actor's wait: too few of its asks were answered".to_owned()),
    }
    if wrong.is_empty() {
        return None;
    }
    Some(format!(
        "an actor at its cap of {} pages must, for each backoff of 2 s doubling to 300 s, run at most one handler and \
         rebuild at most once, its timers' fires and the node's own asks among them, and delay no other actor: {}. In \
         {} ms with {} asks of a caller: handler runs {:?}, timer fires {}, cap failures {}, failures under a disk \
         fault {}, rebuilds {}. At the cap, {}; with no cap, {}",
        cap(),
        wrong.join("; "),
        capped.ms,
        capped.sent,
        watch.runs,
        watch.runs.get(&For::Fire).copied().unwrap_or(0),
        watch.cap_failures,
        watch.other_failures,
        watch.rebuilds,
        capped.said(),
        plain.said(),
    ))
}

fn judged(seed: u64, case: Case) -> Ending {
    let plain = measured(seed, Case { filled: false, ..case });
    let both = plain.and_then(|plain| measured(seed, case).map(|capped| (plain, capped)));
    match both {
        Ok((plain, capped)) => match broken(case, &plain, &capped) {
            None => Ending::passed(capped.trace),
            Some(why) => Ending::failed(capped.trace, why),
        },
        Err(failure) => ended_as(failure),
    }
}

/// The ending of a run the simulator failed.
fn ended_as(failure: Failure) -> Ending {
    let why = format!("transition {}: {}", failure.transition, failure.message);
    Ending::failed(failure.trace, why)
}

fn is_refused_before_it_runs(size: Size) -> Case {
    Case {
        size,
        filled: true,
        asks_every_ms: Some(2_500),
        bells: 1,
        errands: 0,
        window_ms: 900_000,
    }
}

pub fn an_actor_at_its_cap_is_refused_before_it_runs(seed: u64) -> Ending {
    judged(seed, is_refused_before_it_runs(REAL))
}

pub fn an_actor_at_its_cap_is_refused_before_it_runs_small(seed: u64) -> Ending {
    judged(seed, is_refused_before_it_runs(SMALL_CAPS))
}

fn backs_off_the_nodes_own_calls(size: Size) -> Case {
    Case {
        size,
        filled: true,
        asks_every_ms: None,
        bells: 0,
        errands: 4,
        window_ms: 1_800_000,
    }
}

pub fn an_actor_at_its_cap_backs_off_the_nodes_own_calls(seed: u64) -> Ending {
    judged(seed, backs_off_the_nodes_own_calls(REAL))
}

pub fn an_actor_at_its_cap_backs_off_the_nodes_own_calls_small(seed: u64) -> Ending {
    judged(seed, backs_off_the_nodes_own_calls(SMALL_CAPS))
}

fn backs_off_its_timers(size: Size) -> Case {
    Case {
        size,
        filled: true,
        asks_every_ms: None,
        bells: 24,
        errands: 0,
        window_ms: 900_000,
    }
}

pub fn an_actor_at_its_cap_backs_off_its_timers(seed: u64) -> Ending {
    judged(seed, backs_off_its_timers(REAL))
}

pub fn an_actor_at_its_cap_backs_off_its_timers_small(seed: u64) -> Ending {
    judged(seed, backs_off_its_timers(SMALL_CAPS))
}

// The dropped-reply case.

/// Where each destination answers: the at-most-once one, then the one that honours keys.
const PAGER: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 81));
const MAILER: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 82));
/// How long after a request its answer comes, in even rounds and in odd ones: inside each destination's deadline, and
/// about when the second backoff and the third are open. A node restarts often, so a short wait more often ends first.
const ANSWERS_AFTER_MS: (u64, u64) = (5_000, 12_000);
/// How long past an answer its backoff must last, so the node has asked to journal it in it.
const STAYS_OPEN_MS: u64 = 2_000;
/// Tries at an answer that comes with a backoff open on the node that sent its request: a restart ends one.
const ROUNDS: usize = 8;
/// How long the effects get to come to an end once no large write is asked.
const SETTLES_WITHIN_MS: u64 = 600_000;

pub fn an_actor_at_its_cap_leaves_a_trace_of_each_finished_reply(seed: u64) -> Ending {
    replies_traced(seed, REAL)
}

pub fn an_actor_at_its_cap_leaves_a_trace_of_each_finished_reply_small(seed: u64) -> Ending {
    replies_traced(seed, SMALL_CAPS)
}

fn replies_traced(seed: u64, size: Size) -> Ending {
    let outside = Outside::new(seed);
    for (host, address) in [("pager.example.com", PAGER), ("mailer.example.com", MAILER)] {
        outside.name(host, vec![vec![address]]);
    }
    let judged = started(seed, &outside, size).and_then(|(mut sim, mut watch)| {
        let why = replied(&mut sim, &mut watch, &outside)?;
        Ok((sim.trace_hash(), why))
    });
    match judged {
        Ok((trace, None)) => Ending::passed(trace),
        Ok((trace, Some(why))) => Ending::failed(trace, why),
        Err(failure) => ended_as(failure),
    }
}

/// Grows the actor to near its cap, with this many bells whose fires need more room than is left. Says what never
/// applied, if a move did not.
fn near_the_cap(sim: &mut Sim<M>, watch: &mut Watch, bells: usize) -> Result<Option<String>, Failure> {
    let (full, size) = (watch.full.clone(), watch.size);
    if let Some(key) = stack(sim, watch)? {
        return Ok(Some(key));
    }
    for at in 0..bells {
        let (key, own) = (format!("arm-{at}"), format!("b{at:03}"));
        if !until_applied(
            sim,
            watch,
            &key,
            &a_move("full", ("Bell", "Arm", &own), &key, size.large),
        )? {
            return Ok(Some(key));
        }
    }
    for at in 0..40 {
        let pages = stored_db_pages(sim, &full).unwrap_or(0);
        let left = (size.cap() - size.room).saturating_sub(pages) as usize;
        if left <= 8 {
            return Ok(None);
        }
        let key = format!("near-{at}");
        let body = a_move(
            "full",
            ("Sheet", "Write", "s"),
            &key,
            ((left - 3) * 4_092).min(size.big),
        );
        if !until_applied(sim, watch, &key, &body)? {
            return Ok(Some(key));
        }
    }
    Ok(Some("a write that came to near the cap".to_owned()))
}

/// Asks both effects, and large writes until both answers have come. Says each effect whose answer came with a backoff
/// open, and to stay open, in the process that sent its request.
fn a_round(sim: &mut Sim<M>, watch: &mut Watch, outside: &Outside, round: usize) -> Result<Vec<String>, Failure> {
    let full = watch.full.clone();
    let old: BTreeSet<String> = watch.asked.keys().cloned().collect();
    let (even, odd) = ANSWERS_AFTER_MS;
    let after = if round.is_multiple_of(2) { even } else { odd };
    for address in [PAGER, MAILER] {
        let answer = Turn::AnswerAfter(after, Answer::plain(200, "{}"));
        outside.turns(address, "/notes", vec![answer]);
    }
    for action in ["Page", "Ask"] {
        let (key, own) = (format!("{action}-{round}"), format!("{action}{round}"));
        sim.send(1, &full, &a_move("full", ("Errand", action, &own), &key, 10), watch)?;
    }
    let (from, heard_before) = (sim.world().elapsed_ms(), outside.heard().len());
    // Each of this round's effects, by its key: when its first request was heard, and its node's boots then.
    let mut heard: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut waited = BTreeSet::new();
    let (mut next_large, mut large) = (from, 0_usize);
    watch.measuring = true;
    loop {
        step(sim, watch)?;
        let (now, boots) = {
            let world = sim.world();
            let boots = world.nodes().first().map_or(0, |node| node.boots());
            (world.elapsed_ms(), boots)
        };
        for request in outside.heard_since(heard_before) {
            for key in request.header(KEY_HEADER) {
                if watch.asked.contains_key(key) && !old.contains(key) {
                    heard.entry(key.to_owned()).or_insert((now, boots));
                }
            }
        }
        for (key, (at, then)) in &heard {
            let came = at + after;
            if (came..came + 500).contains(&now) && *then == boots && watch.waits_at(now + STAYS_OPEN_MS) {
                waited.insert(key.clone());
            }
        }
        let last = heard.values().map(|(at, _)| at + after).max().unwrap_or(0);
        if (heard.len() == 2 && now > last + STAYS_OPEN_MS) || now > from + 90_000 {
            break;
        }
        if heard.len() == 2 && now >= next_large {
            next_large = now + 1_000;
            large += 1;
            let key = format!("large-{round}-{large}");
            sim.send(
                1,
                &full,
                &a_move("full", ("Sheet", "Write", "s"), &key, watch.size.big),
                watch,
            )?;
        }
    }
    watch.measuring = false;
    watch.close();
    Ok(waited.into_iter().collect())
}

fn address_of(destination: &str) -> IpAddr {
    if destination == "pager" { PAGER } else { MAILER }
}

/// One effect's attempts, as its actor's log tells them.
#[derive(Default)]
struct Attempts {
    started: BTreeSet<u32>,
    ended: BTreeMap<u32, (AttemptEnd, Option<u64>)>,
    /// A resend that began with no end before it that named when one might.
    early: Option<u32>,
}

impl Attempts {
    fn of(watch: &Watch, effect: &str) -> Self {
        let mut attempts = Self::default();
        for entry in &watch.journal {
            match entry {
                EffectEntry::Started { key, attempt, .. } if key == effect => {
                    let before = attempt.checked_sub(1).and_then(|before| attempts.ended.get(&before));
                    let named = matches!(before, Some((AttemptEnd::Unknown | AttemptEnd::Transient, Some(_))));
                    if *attempt > 1 && !named {
                        attempts.early = Some(*attempt);
                    }
                    attempts.started.insert(*attempt);
                }
                EffectEntry::Ended {
                    key,
                    attempt,
                    end,
                    retry_at,
                } if key == effect => {
                    attempts.ended.insert(*attempt, (*end, *retry_at));
                }
                _ => {}
            }
        }
        attempts
    }

    fn last_end(&self) -> Option<AttemptEnd> {
        let last = self.started.last()?;
        self.ended.get(last).map(|(end, _)| *end)
    }

    /// Nothing more is to come of it, or it was sent again after an end that was not known.
    fn is_settled(&self) -> bool {
        match self.last_end() {
            Some(AttemptEnd::Unknown | AttemptEnd::Transient) => {
                let end = self.started.last().and_then(|last| self.ended.get(last));
                end.is_some_and(|(_, retry_at)| retry_at.is_none())
            }
            Some(_) => true,
            None => false,
        }
    }
}

fn replied(sim: &mut Sim<M>, watch: &mut Watch, outside: &Outside) -> Result<Option<String>, Failure> {
    if let Some(key) = near_the_cap(sim, watch, 0)? {
        return Ok(Some(format!(
            "nothing tested: {key} never applied, so the actor never came near its cap{}",
            came(watch, watch.size)
        )));
    }
    let mut tested: BTreeMap<String, String> = BTreeMap::new();
    for round in 0..ROUNDS {
        for key in a_round(sim, watch, outside, round)? {
            let to = watch.asked.get(&key).cloned().unwrap_or_default();
            tested.insert(key, to);
        }
        if ["pager", "mailer"]
            .iter()
            .all(|to| tested.values().any(|one| one == to))
        {
            break;
        }
    }
    // Liveness after the faults (S-WORK-07): an attempt a lost holder started ends only once a new holder takes its
    // actor up and journals it unknown. On this one node the seed's faults stop the process every 40 s or so, and a new
    // one waits up to the old scanner's expiry (60 s) before it wakes anything, so the settle is judged once they stop;
    // the rounds above, the cap's own, run under them throughout (t-v2-at-cap-quiet-settle).
    sim.quiet(watch)?;
    let until = sim.world().elapsed_ms() + SETTLES_WITHIN_MS;
    let settled = |watch: &Watch| watch.asked.keys().all(|key| Attempts::of(watch, key).is_settled());
    let mut seen = usize::MAX;
    while sim.world().elapsed_ms() < until {
        // Only a commit that journals something can settle one.
        if watch.journal.len() != seen {
            seen = watch.journal.len();
            if settled(watch) {
                break;
            }
        }
        step(sim, watch)?;
    }
    Ok(lost(watch, outside, &tested))
}

/// What was lost without a trace, or sent against its destination's contract, if anything was.
fn lost(watch: &Watch, outside: &Outside, tested: &BTreeMap<String, String>) -> Option<String> {
    let mut wrong: Vec<String> = watch.rollback_wrote().into_iter().collect();
    for to in ["pager", "mailer"] {
        if !tested.values().any(|one| one == to) {
            wrong.push(format!(
                "nothing tested: no answer of {to} came with a backoff at the cap open"
            ));
        }
        let of_it: Vec<&String> = watch
            .asked
            .iter()
            .filter(|(_, one)| *one == to)
            .map(|(key, _)| key)
            .collect();
        let heard = outside.heard();
        let reached = heard.iter().filter(|request| request.reached.ip() == address_of(to));
        let keys: Vec<Vec<&str>> = reached.map(|request| request.header(KEY_HEADER)).collect();
        if to == "pager" && keys.len() > of_it.len() {
            wrong.push(format!(
                "{} at-most-once effects were sent {} times",
                of_it.len(),
                keys.len()
            ));
        }
        if to == "mailer" && keys.iter().collect::<BTreeSet<_>>().len() > of_it.len() {
            wrong.push(format!(
                "{} keyed effects were sent under more keys: {keys:?}",
                of_it.len()
            ));
        }
    }
    let (mut answered, mut unknown) = (0_usize, 0_usize);
    for (key, to) in &watch.asked {
        let attempts = Attempts::of(watch, key);
        for attempt in attempts.started.iter().filter(|at| !attempts.ended.contains_key(*at)) {
            wrong.push(format!(
                "{to}'s {key}: attempt {attempt} started and left no trace of its end"
            ));
        }
        if let Some(early) = attempts.early {
            wrong.push(format!(
                "{to}'s {key}: attempt {early} began with no end before it that allowed a resend"
            ));
        }
        if !tested.contains_key(key) {
            continue;
        }
        let was_unknown = attempts.ended.values().any(|(end, _)| *end == AttemptEnd::Unknown);
        unknown += usize::from(was_unknown);
        answered += usize::from(attempts.last_end() == Some(AttemptEnd::Answered));
        let traced = match attempts.last_end() {
            Some(AttemptEnd::Answered) => true,
            Some(AttemptEnd::Unknown) if to == "pager" => attempts.started.len() == 1,
            _ => to == "mailer" && was_unknown && attempts.started.len() > 1,
        };
        if !traced {
            wrong.push(format!(
                "{to}'s {key}: its finished reply came in a backoff, and its attempts {:?} ended {:?}",
                attempts.started, attempts.ended
            ));
        }
    }
    if wrong.is_empty() {
        return None;
    }
    Some(format!(
        "a finished reply that comes while its actor waits at its cap must leave a trace: an at-most-once effect's \
         ends answered or unknown and is never sent again, and a keyed one's is answered, or ends unknown and is sent \
         again under its one key: {}. Of {} replies that came in a backoff, {answered} ended answered and {unknown} \
         were unknown first; cap failures {}, rebuilds {}",
        wrong.join("; "),
        tested.len(),
        watch.cap_failures,
        watch.rebuilds,
    ))
}

// Who gets the one slot after each wait.

/// What case (a), (b), (c) or (d) asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turns {
    /// A delete refused in a wait is sent again once it is over.
    Delete,
    /// A caller reads every 2.5 s while timers are due.
    ReadsAndTimers,
    /// A caller's write fails, and then it only reads, every 2.5 s.
    Reads,
    /// A write refused in a wait is never sent again.
    Gone,
}

/// Where cases (a) and (d) are with the one ask they follow.
#[derive(Clone, Copy, Debug)]
enum Trial {
    Idle,
    /// Its first try is out, in this chain and this window.
    Sent {
        call: u64,
        chain: usize,
        window: usize,
    },
    /// It was refused in that window. Its next try is out, if one is.
    Refused {
        call: Option<u64>,
        chain: usize,
        window: usize,
    },
    /// It had a slot after its refusal, and committed there.
    Done(Cleared),
}

/// Nothing but the actor's own backoff keeps a run of it from beginning.
fn may_run(sim: &Sim<M>, watch: &Watch) -> bool {
    let world = sim.world();
    let nodes = world.nodes();
    let well = nodes
        .first()
        .is_some_and(|node| node.admitting() && !node.stalled() && node.ready(&watch.full));
    well && !watch.disk_full && !world.reads_failing(1) && !world.disk_damaged(1)
}

/// Follows one ask through its refusal, and says what is wrong, if something is. Counts each trial it saw through.
fn follow(
    sim: &mut Sim<M>,
    watch: &mut Watch,
    turns: Turns,
    trial: Trial,
    tested: &mut usize,
) -> Result<(Trial, Option<String>), Failure> {
    let (now, full) = (sim.world().elapsed_ms(), watch.full.clone());
    let runs = watch.runs.values().sum::<usize>();
    if !may_run(sim, watch) {
        return Ok((Trial::Idle, None));
    }
    let last = watch.windows.len().saturating_sub(1);
    match trial {
        Trial::Idle => {
            let Some(window) = watch.windows.last().filter(|_| watch.waits_at(now + 1_000)) else {
                return Ok((Trial::Idle, None));
            };
            let by_a_timer = window.runs.contains_key(&For::Fire);
            let none_due = turns == Turns::Gone && !timer_due(&sim.world(), &full);
            if !by_a_timer || none_due || window.wait_ms < LONG_ENOUGH_MS {
                return Ok((Trial::Idle, None));
            }
            // The app's language has no delete: this clears a record's note, which is one small commit.
            let key = format!("delete-{now}");
            watch.wanted = a_move("full", ("Sheet", "Write", "s"), &key, 0);
            watch.wanted_done = None;
            let (chain, body) = (watch.chain, watch.wanted.clone());
            let call = sim.send(1, &full, &body, watch)?;
            Ok((
                Trial::Sent {
                    call,
                    chain,
                    window: last,
                },
                None,
            ))
        }
        Trial::Sent { chain, .. } | Trial::Refused { chain, .. } if watch.wanted_done.is_some() => {
            let done = watch.wanted_done.filter(|done| done.chain == chain && done.wait_ms > 0);
            let was_refused = matches!(trial, Trial::Refused { .. });
            let Some(done) = done.filter(|_| turns == Turns::Delete && was_refused) else {
                return Ok((Trial::Idle, None));
            };
            // Room came back, so a write asked now needn't wait.
            let after = a_move("full", ("Sheet", "Write", "s"), &format!("after-{now}"), 0);
            sim.send(1, &full, &after, watch)?;
            Ok((Trial::Done(done), None))
        }
        Trial::Sent { chain, .. } | Trial::Refused { chain, .. } if watch.chain != chain => Ok((Trial::Idle, None)),
        Trial::Sent { call, chain, window } => match watch.ended.remove(&call) {
            None => Ok((trial, None)),
            Some(false) if last == window && watch.waits_at(now) => Ok((
                Trial::Refused {
                    call: None,
                    chain,
                    window,
                },
                None,
            )),
            Some(_) => Ok((Trial::Idle, None)),
        },
        Trial::Refused { call, chain, window } if turns == Turns::Delete => {
            let of_it = watch
                .slots
                .iter()
                .filter(|slot| slot.after >= window && slot.chain == chain);
            let since: Vec<For> = of_it.map(|slot| slot.what).collect();
            if since.iter().any(|what| !matches!(what, For::Write | For::Fire)) {
                // Another ask had a slot, so this was not the delete beside timers alone.
                return Ok((Trial::Idle, None));
            }
            if since.contains(&For::Write) && watch.running.is_none() {
                return Ok((trial, Some("a delete had a slot and did not commit".to_owned())));
            }
            if last >= window + 2 {
                let why = format!(
                    "a delete refused in one wait and sent again 1 s after each had no slot in the next 2: they \
                     went to {since:?}"
                );
                return Ok((trial, Some(why)));
            }
            let call = call.filter(|call| watch.ended.remove(call).is_none());
            let ends = watch.windows.last().map_or(0, |one| one.began_ms + one.wait_ms);
            if call.is_some() || now < ends + RESENT_AFTER_MS || watch.running.is_some() {
                return Ok((Trial::Refused { call, chain, window }, None));
            }
            let body = watch.wanted.clone();
            let call = Some(sim.send(1, &full, &body, watch)?);
            Ok((Trial::Refused { call, chain, window }, None))
        }
        Trial::Refused { chain, window, .. } => {
            if let Some(slot) = watch.slots.iter().find(|s| s.after >= window && s.chain == chain) {
                *tested += usize::from(slot.what == For::Fire);
                return Ok((Trial::Idle, None));
            }
            if !timer_due(&sim.world(), &full) {
                return Ok((Trial::Idle, None));
            }
            let kept = watch
                .windows
                .get(window)
                .map_or(0, |one| one.began_ms + 3 * one.wait_ms);
            let why = (now > kept + SOON_MS).then(|| {
                "a write refused in one wait was never sent again, and no due timer had the slot by the end of the \
                 next 2"
                    .to_owned()
            });
            Ok((trial, why))
        }
        Trial::Done(done) if done.holding != watch.holding => Ok((Trial::Idle, None)),
        Trial::Done(done) if runs > done.runs => {
            *tested += 1;
            Ok((Trial::Idle, None))
        }
        Trial::Done(Cleared { at, wait_ms, .. }) => {
            let why = (now >= at + wait_ms).then(|| {
                format!("no run began in the {wait_ms} ms after the delete committed, so it didn't clear the mark")
            });
            Ok((trial, why))
        }
    }
}

/// The first three slots in a row that all went to one side while both wanted them, if any did, and whether any three
/// were wanted by both. A timer must be due at each. The first may come after a wait shorter than a caller's next ask,
/// so a call need have ended only in the other two's waits.
fn one_sided(slots: &[Slot]) -> (Option<Vec<For>>, bool) {
    let wanted = |three: &&[Slot]| match three {
        [first, second, third] => {
            let one_chain = first.chain == second.chain && second.chain == third.chain;
            one_chain && first.due && second.due && third.due && second.asked && third.asked
        }
        _ => false,
    };
    let threes: Vec<&[Slot]> = slots.windows(3).filter(wanted).collect();
    let fires = |three: &[Slot]| three.iter().filter(|slot| slot.what == For::Fire).count();
    let bad = threes.iter().find(|three| matches!(fires(three), 0 | 3));
    (
        bad.map(|three| three.iter().map(|slot| slot.what).collect()),
        !threes.is_empty(),
    )
}

fn slots_shared(seed: u64, turns: Turns, size: Size) -> Ending {
    let judged = started(seed, &Outside::new(seed), size).and_then(|(mut sim, mut watch)| {
        let why = shared(&mut sim, &mut watch, turns)?;
        Ok((sim.trace_hash(), why))
    });
    match judged {
        Ok((trace, None)) => Ending::passed(trace),
        Ok((trace, Some(why))) => Ending::failed(trace, why),
        Err(failure) => ended_as(failure),
    }
}

fn shared(sim: &mut Sim<M>, watch: &mut Watch, turns: Turns) -> Result<Option<String>, Failure> {
    let bells = if turns == Turns::Reads { 0 } else { LARGE_BELLS };
    if let Some(key) = near_the_cap(sim, watch, bells)? {
        return Ok(Some(format!(
            "nothing tested: {key} never came, so the actor never came near its cap{}",
            came(watch, watch.size)
        )));
    }
    let full = watch.full.clone();
    let from = sim.world().elapsed_ms();
    let (mut next_ask, mut asks, mut tested) = (from, 0_usize, 0_usize);
    let (mut trial, mut wrong) = (Trial::Idle, vec![]);
    watch.measuring = true;
    while sim.world().elapsed_ms() < from + TURNS_MS && !watch.is_settled() {
        let now = sim.world().elapsed_ms();
        match turns {
            Turns::Delete | Turns::Gone => {
                let (next, why) = follow(sim, watch, turns, trial, &mut tested)?;
                trial = next;
                wrong.extend(why);
            }
            Turns::ReadsAndTimers | Turns::Reads if now >= next_ask => {
                (next_ask, asks) = (now + 2_500, asks + 1);
                let marks = turns == Turns::Reads && !watch.open;
                let body = if marks {
                    a_move(
                        "full",
                        ("Sheet", "Write", "s"),
                        &format!("mark-{asks}"),
                        watch.size.large,
                    )
                } else {
                    watch.read.clone()
                };
                sim.send(1, &full, &body, watch)?;
            }
            Turns::ReadsAndTimers | Turns::Reads => {}
        }
        if !wrong.is_empty() || tested >= 3 {
            break;
        }
        step(sim, watch)?;
    }
    let longest = watch.windows.iter().map(|one| one.wait_ms).max().unwrap_or(0);
    let bad: Vec<&Window> = watch.windows.iter().filter(|one| one.is_broken()).collect();
    if let Some(one) = bad.first() {
        wrong.push(format!(
            "{} of {} backoffs held more than one handler run or one rebuild ({:?} and {} rebuilds in one of {} ms)",
            bad.len(),
            watch.windows.len(),
            one.runs,
            one.rebuilds,
            one.wait_ms
        ));
    }
    wrong.extend(watch.too_soon());
    wrong.extend(watch.rollback_wrote());
    let (one_side, had_three) = one_sided(&watch.slots);
    let read_slots = watch.slots.iter().filter(|slot| slot.what == For::Read).count();
    if turns == Turns::ReadsAndTimers
        && let Some(slots) = one_side
    {
        wrong.push(format!(
            "three slots in a row went to one of the reads and the due timers: {slots:?}"
        ));
    }
    // A run that showed what is wrong tested something, whatever it did not come to.
    let untested = match turns {
        _ if watch.cap_failures == 0 => Some("no run failed at the cap"),
        Turns::Delete if tested == 0 => Some("no refused delete was followed to its end"),
        Turns::Gone if tested == 0 => Some("no refused write was followed to a fire"),
        Turns::ReadsAndTimers if !had_three => Some("no three slots in a row were wanted by both"),
        Turns::Reads if read_slots == 0 => Some("no read had a slot"),
        _ => None,
    };
    if let Some(what) = untested.filter(|_| wrong.is_empty()) {
        wrong.push(format!("nothing tested: {what}"));
    }
    if wrong.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!(
        "after each backoff of an actor at its cap one run has the slot, one that ends with no committed write doubles \
         the wait to at most 300 s, and a caller and a due timer who both want it take turns ({turns:?}): {}. In {} ms: \
         handler runs {:?}, cap failures {}, failures under a disk fault {}, rebuilds {}, slots {}, of them reads {}, \
         longest wait {longest} ms, trials seen through {tested}, asks on the clock {asks}",
        wrong.join("; "),
        sim.world().elapsed_ms() - from,
        watch.runs,
        watch.cap_failures,
        watch.other_failures,
        watch.rebuilds,
        watch.slots.len(),
        read_slots,
    )))
}

pub fn an_actor_at_its_cap_lets_a_delete_sent_again_past_due_timers(seed: u64) -> Ending {
    slots_shared(seed, Turns::Delete, REAL)
}

pub fn an_actor_at_its_cap_lets_a_delete_sent_again_past_due_timers_small(seed: u64) -> Ending {
    slots_shared(seed, Turns::Delete, SMALL_CAPS)
}

pub fn an_actor_at_its_cap_gives_reads_and_due_timers_turns(seed: u64) -> Ending {
    slots_shared(seed, Turns::ReadsAndTimers, REAL)
}

pub fn an_actor_at_its_cap_gives_reads_and_due_timers_turns_small(seed: u64) -> Ending {
    slots_shared(seed, Turns::ReadsAndTimers, SMALL_CAPS)
}

pub fn an_actor_at_its_cap_runs_one_steady_read_for_each_backoff(seed: u64) -> Ending {
    slots_shared(seed, Turns::Reads, REAL)
}

pub fn an_actor_at_its_cap_runs_one_steady_read_for_each_backoff_small(seed: u64) -> Ending {
    slots_shared(seed, Turns::Reads, SMALL_CAPS)
}

pub fn an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer(seed: u64) -> Ending {
    slots_shared(seed, Turns::Gone, REAL)
}

pub fn an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer_small(seed: u64) -> Ending {
    slots_shared(seed, Turns::Gone, SMALL_CAPS)
}
