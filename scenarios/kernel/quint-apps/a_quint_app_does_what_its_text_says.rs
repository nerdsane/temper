//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! The scenarios beside this one hold each commit to what the one step makes of the loaded app, so a wrong reading of
//! the text is read the same way on both sides of them. This one holds a text to what it says, by answers written by
//! hand: a move from two statuses starts from each, an opening move makes what is absent and goes on from what is
//! there, a timer's wait is as long as it says and no shorter, and each operator a guard writes means that one and not
//! its neighbour, each on both sides. All of it through the one loader, on the machine a node serves it by, and under
//! the seed's faults after.
use temper_check::loader::{BundleFile, LoadRefusal, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Int, Value};
use temper_kernel::commit::{CommitRecord, MoveReply, RefusedFor};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, NodeView, Sim};

use super::running::{Run, Sample, ask, committed, ended, started, stopped};
use super::table_workload::scripted;
use crate::Ending;

const STEPS: usize = 800;
/// Less than the wait of the text's timer, and past it.
const SHORT_OF_THE_WAIT_MS: u64 = 30_000;
const PAST_THE_WAIT_MS: u64 = 40_000;

const TEXT: &str = r####"module dial_record {
  import temper.* from "./temper"

  type DialId = Id
  type Phase = Drafted | Filed | Closed
  type Row = { phase: Phase, level: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type Given = { level: int }

  pure val record: RecordDecl = { name: "Dial", status: "phase" }
  pure val initial: Row = { phase: Drafted, level: 0 }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "open", from: FirstMove },
    { name: "start_again", from: Opening([Closed]) },
    { name: "file", from: Statuses([Drafted]) },
    { name: "close", from: Statuses([Drafted, Filed]) },
    { name: "arm", from: Statuses([Drafted]) },
    { name: "rung", from: Statuses([Drafted]) },
    { name: "is_less", from: Statuses([Drafted]) },
    { name: "is_at_most", from: Statuses([Drafted]) },
    { name: "is_more", from: Statuses([Drafted]) },
    { name: "is_at_least", from: Statuses([Drafted]) },
    { name: "is_same", from: Statuses([Drafted]) },
    { name: "is_other", from: Statuses([Drafted]) },
    { name: "plus_one", from: Statuses([Drafted]) },
    { name: "minus_one", from: Statuses([Drafted]) },
    { name: "times_three", from: Statuses([Drafted]) },
    { name: "in_both", from: Statuses([Drafted]) },
    { name: "in_either", from: Statuses([Drafted]) },
    { name: "outside", from: Statuses([Drafted]) },
    { name: "named_less", from: Statuses([Drafted]) },
    { name: "named_at_most", from: Statuses([Drafted]) },
    { name: "named_more", from: Statuses([Drafted]) },
    { name: "named_at_least", from: Statuses([Drafted]) },
    { name: "named_same", from: Statuses([Drafted]) },
    { name: "named_plus", from: Statuses([Drafted]) },
    { name: "named_minus", from: Statuses([Drafted]) },
    { name: "named_times", from: Statuses([Drafted]) },
    { name: "named_both", from: Statuses([Drafted]) },
    { name: "named_either", from: Statuses([Drafted]) },
  ]
  pure val timers: List[TimerDecl] = [{ name: "soon", fires: "rung", when: WaitFor(seconds(60)) }]

  pure def open_guard(i: Given, c: Ctx): bool = true
  pure def open_apply(i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Drafted, level: i.level }, follow: [] }
  pure def start_again_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def start_again_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Drafted }, follow: [] }
  pure def file_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def file_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Filed }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Closed }, follow: [] }
  pure def arm_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def arm_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [ArmTimer({ timer: "soon", input: DoRung(Nothing) })],
  }
  pure def rung_guard(t: Row, i: NoInput, c: Ctx): bool = require(by_timer(c), "Only the timer rings it.")
  pure def rung_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def is_less_guard(t: Row, i: Given, c: Ctx): bool = require(i.level < 100, "says no")
  pure def is_less_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def is_at_most_guard(t: Row, i: Given, c: Ctx): bool = require(i.level <= 100, "says no")
  pure def is_at_most_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def is_more_guard(t: Row, i: Given, c: Ctx): bool = require(i.level > 100, "says no")
  pure def is_more_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def is_at_least_guard(t: Row, i: Given, c: Ctx): bool = require(i.level >= 100, "says no")
  pure def is_at_least_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def is_same_guard(t: Row, i: Given, c: Ctx): bool = require(i.level == 100, "says no")
  pure def is_same_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def is_other_guard(t: Row, i: Given, c: Ctx): bool = require(i.level != 100, "says no")
  pure def is_other_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def plus_one_guard(t: Row, i: Given, c: Ctx): bool = require(i.level + 1 == 101, "says no")
  pure def plus_one_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def minus_one_guard(t: Row, i: Given, c: Ctx): bool = require(i.level - 1 == 99, "says no")
  pure def minus_one_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def times_three_guard(t: Row, i: Given, c: Ctx): bool = require(i.level * 3 == 300, "says no")
  pure def times_three_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def in_both_guard(t: Row, i: Given, c: Ctx): bool = require(i.level > 0 and i.level < 10, "says no")
  pure def in_both_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def in_either_guard(t: Row, i: Given, c: Ctx): bool = require(i.level < 0 or i.level > 10, "says no")
  pure def in_either_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def outside_guard(t: Row, i: Given, c: Ctx): bool = require(not(i.level == 100), "says no")
  pure def outside_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_less_guard(t: Row, i: Given, c: Ctx): bool = require(ilt(i.level, 100), "says no")
  pure def named_less_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_at_most_guard(t: Row, i: Given, c: Ctx): bool = require(ilte(i.level, 100), "says no")
  pure def named_at_most_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_more_guard(t: Row, i: Given, c: Ctx): bool = require(igt(i.level, 100), "says no")
  pure def named_more_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_at_least_guard(t: Row, i: Given, c: Ctx): bool = require(igte(i.level, 100), "says no")
  pure def named_at_least_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_same_guard(t: Row, i: Given, c: Ctx): bool = require(eq(i.level, 100), "says no")
  pure def named_same_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_plus_guard(t: Row, i: Given, c: Ctx): bool = require(eq(iadd(i.level, 1), 101), "says no")
  pure def named_plus_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_minus_guard(t: Row, i: Given, c: Ctx): bool = require(eq(isub(i.level, 1), 99), "says no")
  pure def named_minus_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_times_guard(t: Row, i: Given, c: Ctx): bool = require(eq(imul(i.level, 3), 300), "says no")
  pure def named_times_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_both_guard(t: Row, i: Given, c: Ctx): bool = require(and(igt(i.level, 0), ilt(i.level, 10)), "says no")
  pure def named_both_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  pure def named_either_guard(t: Row, i: Given, c: Ctx): bool = require(or(ilt(i.level, 0), igt(i.level, 10)), "says no")
  pure def named_either_apply(t: Row, i: Given, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module dials {
  import temper.* from "./temper"
  import dial_record as dial_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Dial", moves: ["open", "start_again", "file", "close", "arm", "is_less", "is_at_most", "is_more", "is_at_least", "is_same", "is_other", "plus_one", "minus_one", "times_three", "in_both", "in_either", "outside", "named_less", "named_at_most", "named_more", "named_at_least", "named_same", "named_plus", "named_minus", "named_times", "named_both", "named_either"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"####;

const DIALS: Sample = Sample {
    path: "dials.qnt",
    text: TEXT,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};

/// A guard, a level, and whether the guard lets it through: written by hand, so no reading of the text stands beside
/// it.
const WHAT_THE_GUARDS_SAY: [(&str, i128, bool); 57] = [
    ("named_less", 99, true),
    ("named_less", 100, false),
    ("named_less", 101, false),
    ("named_at_most", 100, true),
    ("named_at_most", 101, false),
    ("named_more", 101, true),
    ("named_more", 100, false),
    ("named_at_least", 100, true),
    ("named_at_least", 99, false),
    ("named_same", 100, true),
    ("named_same", 99, false),
    ("named_plus", 100, true),
    ("named_plus", 99, false),
    ("named_minus", 100, true),
    ("named_minus", 98, false),
    ("named_times", 100, true),
    ("named_times", 297, false),
    ("named_both", 5, true),
    ("named_both", -1, false),
    ("named_both", 20, false),
    ("named_either", -1, true),
    ("named_either", 20, true),
    ("named_either", 5, false),
    ("is_less", 99, true),
    ("is_less", 100, false),
    ("is_less", 101, false),
    ("is_at_most", 99, true),
    ("is_at_most", 100, true),
    ("is_at_most", 101, false),
    ("is_more", 99, false),
    ("is_more", 100, false),
    ("is_more", 101, true),
    ("is_at_least", 99, false),
    ("is_at_least", 100, true),
    ("is_at_least", 101, true),
    ("is_same", 100, true),
    ("is_same", 99, false),
    ("is_other", 100, false),
    ("is_other", 99, true),
    ("plus_one", 100, true),
    ("plus_one", 99, false),
    ("minus_one", 100, true),
    ("minus_one", 98, false),
    ("times_three", 100, true),
    ("times_three", 297, false),
    ("in_both", 5, true),
    ("in_both", -1, false),
    ("in_both", 20, false),
    ("in_either", -1, true),
    ("in_either", 20, true),
    ("in_either", 5, false),
    ("outside", 99, true),
    ("outside", 100, false),
    ("is_less", -100, true),
    ("is_more", -101, false),
    ("is_same", -100, false),
    ("is_other", -100, true),
];

fn level(value: i128) -> Vec<(String, Value)> {
    vec![("level".to_owned(), Value::Int(Int::from_i128(value)))]
}

/// A script's asks, each under a key of its own.
struct Asking {
    keys: u64,
}

impl Asking {
    fn key(&mut self) -> String {
        self.keys += 1;
        format!("script-{}", self.keys)
    }
}

fn must_apply(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    (seed, asking): (u64, &mut Asking),
    (actor, action, input): (&str, &str, Vec<(String, Value)>),
) -> Result<(), Failure> {
    let key = asking.key();
    let reply = ask(sim, run, seed, &scripted(actor, "Dial", action, input, &key))?;
    committed(sim, seed, &format!("{action} on {actor}"), &reply).map(|_| ())
}

fn must_refuse(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    (seed, asking): (u64, &mut Asking),
    (actor, action, input): (&str, &str, Vec<(String, Value)>),
    wanted: fn(&RefusedFor) -> bool,
) -> Result<(), Failure> {
    let key = asking.key();
    let reply = ask(sim, run, seed, &scripted(actor, "Dial", action, input, &key))?;
    match &reply {
        MoveReply::Refused { reason } if wanted(reason) => Ok(()),
        other => Err(stopped(sim, seed, format!("{action} on {actor} answered {other:?}"))),
    }
}

fn is_a_wrong_status(reason: &RefusedFor) -> bool {
    matches!(reason, RefusedFor::WrongStatus)
}

fn is_the_guard(reason: &RefusedFor) -> bool {
    matches!(reason, RefusedFor::Guard { .. })
}

/// Whether this actor's log holds a move of this action yet. It asks first, since an actor nothing asks unloads.
fn holds(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    (seed, asking): (u64, &mut Asking),
    (actor, action): (&str, &str),
) -> Result<bool, Failure> {
    must_apply(sim, run, (seed, asking), (actor, "is_at_most", level(1)))?;
    let world = sim.world();
    let nodes = world.nodes();
    let longest = nodes
        .iter()
        .filter_map(|node| node.rows(actor, LOG_PREFIX).ok().flatten());
    let rows = longest.max_by_key(Vec::len).unwrap_or_default();
    let mut found = false;
    for (_, row) in &rows {
        let commit = CommitRecord::from_row(row).map_err(|why| stopped(sim, seed, format!("a row: {why:?}")))?;
        found |= commit.action.as_str() == action;
    }
    Ok(found)
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let mut asking = Asking { keys: 0 };
    let asking = &mut asking;
    must_apply(sim, run, (seed, asking), ("guards", "open", level(1)))?;
    for (guard, value, holds_for_it) in WHAT_THE_GUARDS_SAY {
        if holds_for_it {
            must_apply(sim, run, (seed, asking), ("guards", guard, level(value)))?;
        } else {
            must_refuse(sim, run, (seed, asking), ("guards", guard, level(value)), is_the_guard)?;
        }
    }

    // A move declared from two statuses starts from each, and from no other.
    must_apply(sim, run, (seed, asking), ("first", "open", level(1)))?;
    must_apply(sim, run, (seed, asking), ("first", "close", vec![]))?;
    must_apply(sim, run, (seed, asking), ("second", "open", level(1)))?;
    must_apply(sim, run, (seed, asking), ("second", "file", vec![]))?;
    must_apply(sim, run, (seed, asking), ("second", "close", vec![]))?;
    must_refuse(sim, run, (seed, asking), ("second", "close", vec![]), is_a_wrong_status)?;
    must_refuse(sim, run, (seed, asking), ("second", "file", vec![]), is_a_wrong_status)?;

    // An opening move makes what is absent, and goes on only from what it names.
    must_apply(sim, run, (seed, asking), ("absent", "start_again", vec![]))?;
    must_refuse(
        sim,
        run,
        (seed, asking),
        ("absent", "start_again", vec![]),
        is_a_wrong_status,
    )?;
    must_apply(sim, run, (seed, asking), ("second", "start_again", vec![]))?;
    must_apply(sim, run, (seed, asking), ("second", "file", vec![]))?;

    // A timer's wait is as long as it says, and no shorter.
    must_apply(sim, run, (seed, asking), ("timed", "open", level(1)))?;
    must_apply(sim, run, (seed, asking), ("timed", "arm", vec![]))?;
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    sim.pass(SHORT_OF_THE_WAIT_MS, &up, run)?;
    if holds(sim, run, (seed, asking), ("timed", "rung"))? {
        return Err(stopped(sim, seed, "a timer of sixty seconds rang at thirty".to_owned()));
    }
    sim.pass(PAST_THE_WAIT_MS, &up, run)?;
    if !holds(sim, run, (seed, asking), ("timed", "rung"))? {
        return Err(stopped(
            sim,
            seed,
            "a timer of sixty seconds had not rung at seventy".to_owned(),
        ));
    }
    Ok(())
}

/// The one loader refuses a text whose statement names a move it does not declare, by its own checks of what it read.
fn the_loader_still_refuses() -> Result<(), String> {
    let text = TEXT.replace(
        r#"moves: ["open", "start_again""#,
        r#"moves: ["no_such_move", "open", "start_again""#,
    );
    let text = generate_marked_part(&text).map_err(|why| format!("the generator refused a text: {why:?}"))?;
    let file = BundleFile {
        path: DIALS.path.to_owned(),
        text,
    };
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    match load(&[file], &ceilings) {
        Err(LoadRefusal::Checks(_)) => Ok(()),
        Err(other) => Err(format!("a statement of no move was refused elsewhere: {other:?}")),
        Ok(_) => Err("the one loader took a statement that names a move no record declares".to_owned()),
    }
}

pub fn run(seed: u64) -> Ending {
    if let Err(why) = the_loader_still_refuses() {
        return Ending::failed(String::new(), why);
    }
    let (mut sim, mut run) = match started(seed, DIALS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed).and_then(|()| sim.run(&mut run));
    ended(&sim, went.err(), Ok(()))
}
