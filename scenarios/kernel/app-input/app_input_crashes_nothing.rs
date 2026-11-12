//! covers = ["C-03"]
//! route = "dst"
//!
//! C-03's simulator run, which catches what its lint can't see: a panic inside a call to `std`, or a stack that
//! runs out, on a path an input really reaches. No bundle, record or request can crash kernel code. An input the
//! kernel can't read comes back a failure to the one who sent it and writes nothing, the actor it went to and
//! the actor beside it go on committing, and a bundle the loader can't take comes back a refusal.
//!
//! Requests go through the real host to the real machine, from the seed: random bytes, a real request cut short
//! or spoilt, and values nested past what the kernel reads and far past it, in every kind that nests. So do the
//! seed's faults, disks that corrupt what they hold included, for the rest of the run. Bundles go through the one
//! loader, the whole form with a spoilt or a deep spec in its place. A row a commit wrote, spoilt, goes through
//! every reader of what the store and the wire hold; what a machine says when a row of its log does not read
//! is `unreadable_commit_row_fails_the_request`'s.
//!
//! An ending here is an answer. What this exists to catch ends the run on no assertion here, as a panic or a
//! stack overflow, and either ends the checks' run of it.
use std::collections::{BTreeMap, BTreeSet};

use crate::Ending;
use crate::kernel_commit_core::orders::{
    LogRule, LogView, Orders, Watching, applied, ask, body_of, log_on, move_of, name, request_of, script_then_faults,
    stopped, under_faults,
};
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, RECURSION};
use temper_ir::values::Value;
use temper_kernel::asks::Asks;
use temper_kernel::commit::{CommitKey, CommitRecord, KernelMove, MoveReply, MoveRequest};
use temper_kernel::outcome::{CallEnded, ReadRequest, read_outcome, write_outcome};
use temper_kernel::platform::{PlatformReply, PlatformRequest};
use temper_sim::{Event, Failure, NodeView, Request, Schedule, Sim};

/// The actor bad requests go to.
const TARGET: &str = "gets-bad-input";
/// The actor beside it, which hears of none of them.
const BESIDE: &str = "beside-it";
/// A key that goes on a move that must commit if it can. Every other key's move must not.
const GOOD: &str = "good-";
const NODE: u64 = 1;
/// How many bad requests a seed's script sends, with no faults on, each with its moves after it.
const SCRIPTED_REQUESTS: usize = 24;
/// How many bad bundles a seed sends to the loader, and how many spoilt forms of each row to the readers.
const BAD_BUNDLES: usize = 12;
const SPOILT_ROWS: usize = 8;
/// How many levels past the kernel's depth a value or a spec goes: just past it, and well past any stack.
const PAST: [usize; 3] = [1, 64, 50_000];
/// How many levels short of it, so that what reads it takes it and whatever comes after has it to deal with.
const SHORT: [usize; 4] = [0, 1, 2, 8];
/// The most bytes a spoiling writes in one place, and the most it adds up to.
const MOST_SPOILT: usize = 16;
const MOST_RANDOM: usize = 256;

/// An app the loader takes, once the generator has written its marked part.
const SPEC: &str = r#"module counter_record {
  import temper.* from "./temper"

  type CounterId = Id
  type Phase = Counting | Stopped
  type Row = { phase: Phase, count: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type StartIn = { from_count: int }
  type BumpIn = { amount: int }

  pure val record: RecordDecl = { name: "Counter", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "start", from: FirstMove },
    { name: "bump", from: Statuses([Counting]) },
  ]

  pure def start_guard(i: StartIn, c: Ctx): bool = require(i.from_count >= 0, "A count starts at zero or more.")
  pure def start_apply(i: StartIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Counting, count: i.from_count }, follow: [] }
  pure def bump_guard(t: Row, i: BumpIn, c: Ctx): bool = require(i.amount > 0, "A bump adds something.")
  pure def bump_apply(t: Row, i: BumpIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, count: t.count + i.amount }, follow: [] }

  // temper:generated begin
  // temper:generated end
}

module counter {
  import temper.* from "./temper"
  import counter_record as counter_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Counter", moves: ["start", "bump"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;
/// Where a deep definition goes in that spec.
const FIRST_MODULE: &str = "module counter_record {\n";

fn deepest_read() -> usize {
    usize::try_from(RECURSION.value().0).expect("the kernel's depth is a small number")
}

/// A depth from the seed, around the kernel's.
fn a_depth(rng: &mut Schedule) -> usize {
    if rng.choose(2) == 0 {
        deepest_read() + PAST[rng.choose(PAST.len())]
    } else {
        deepest_read() - SHORT[rng.choose(SHORT.len())]
    }
}

fn a_byte(rng: &mut Schedule) -> u8 {
    u8::try_from(rng.choose(usize::from(u8::MAX) + 1)).expect("a byte is a byte")
}

/// These bytes with something wrong with them: cut short, overwritten, grown, or a count claiming far too much.
fn spoilt(bytes: &[u8], rng: &mut Schedule) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let at = rng.choose(out.len().max(1));
    match rng.choose(4) {
        0 => out.truncate(at),
        1 => {
            for _ in 0..=rng.choose(MOST_SPOILT) {
                let at = rng.choose(out.len().max(1));
                let byte = a_byte(rng);
                if let Some(held) = out.get_mut(at) {
                    *held = byte;
                }
            }
        }
        2 => {
            let grown: Vec<u8> = (0..=rng.choose(MOST_SPOILT)).map(|_| a_byte(rng)).collect();
            out.splice(at..at, grown);
        }
        _ => {
            let end = out.len().min(at + size_of::<u64>());
            if let Some(count) = out.get_mut(at..end) {
                count.fill(u8::MAX);
            }
        }
    }
    out
}

/// Each way a value nests, around this one.
const NESTS: [fn(Value) -> Value; 5] = [
    |value| Value::List(vec![value]),
    |value| Value::Set(BTreeSet::from([value]).into()),
    |value| Value::Map(BTreeMap::from([(Value::Bool(true), value)]).into()),
    |value| Value::Record(BTreeMap::from([(name("a"), value)]).into()),
    |value| Value::Sum {
        variant: name("A"),
        payload: Some(Box::new(value)),
    },
];

/// A move whose input is nested this many levels by this nest, as no encoder of ours would write it. The kernel's
/// own form of one and of two levels says what one more level adds, which goes in as many times as it takes.
fn deep_request(key: &str, levels: usize, nest: fn(Value) -> Value) -> Vec<u8> {
    let with = |value: Value| {
        let mut asked = move_of("Touch", TARGET, key);
        asked.input = vec![("deep".to_owned(), value)];
        body_of(&asked)
    };
    let one = with(nest(Value::Bool(true)));
    let two = with(nest(nest(Value::Bool(true))));
    let start = one.iter().zip(&two).take_while(|(a, b)| a == b).count();
    let level = &two[start..start + (two.len() - one.len())];
    [&one[..start], &level.repeat(levels), &one[start..]].concat()
}

/// Can the machine read this as what it says it is? It tells them apart by the first byte, and so does this.
fn reads(body: &[u8]) -> bool {
    match body.first() {
        Some(b'r') => ReadRequest::from_bytes(body).is_ok(),
        Some(b'k') => KernelMove::from_bytes(body).is_ok(),
        _ => MoveRequest::from_bytes(body).is_ok(),
    }
}

/// A body that can't be a move anyone meant, from the seed. A value deep enough to read is one the closed input
/// of the move it asks for refuses.
fn bad_request(key: &str, rng: &mut Schedule) -> Vec<u8> {
    loop {
        let body = match rng.choose(3) {
            0 => {
                let length = rng.choose(MOST_RANDOM);
                let first = [b'm', b'r', b'k', a_byte(rng)][rng.choose(4)];
                std::iter::once(first).chain((0..length).map(|_| a_byte(rng))).collect()
            }
            1 => spoilt(&body_of(&move_of("Touch", TARGET, key)), rng),
            _ => {
                return deep_request(key, a_depth(rng), NESTS[rng.choose(NESTS.len())]);
            }
        };
        if !reads(&body) {
            return body;
        }
    }
}

/// How a bad request ended, as its caller heard it.
#[derive(Debug, Default)]
struct NothingBadCommits {
    answer: Option<Vec<u8>>,
    not_answered: bool,
    /// Numbers the moves and requests of the faulted part of the run.
    next: u64,
}

impl LogRule for NothingBadCommits {
    /// A commit only ever comes from a move that was meant to.
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let is_bad = |commit: &&CommitRecord| matches!(&commit.key, CommitKey::Caller(key) if !key.starts_with(GOOD));
        match view.commits.iter().find(is_bad) {
            Some(commit) => Err(format!(
                "{} on node {} committed a request that does not read: position {}",
                view.actor, view.node, commit.position
            )),
            None => Ok(()),
        }
    }
    fn heard(&mut self, event: &Event) {
        match event {
            Event::Answered { actor, reply, .. } if actor == TARGET => self.answer = Some(reply.clone()),
            Event::NotAnswered { actor, .. } if actor == TARGET => self.not_answered = true,
            _ => {}
        }
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.next += 1;
        if rng.choose(2) == 0 {
            let body = bad_request(&format!("bad-{}", self.next), rng);
            return Some(Request {
                actor: TARGET.to_owned(),
                body,
            });
        }
        let actor = [TARGET, BESIDE][rng.choose(2)];
        Some(request_of(&move_of("Touch", actor, &format!("{GOOD}{}", self.next))))
    }
}

/// Every reader of what the store and the wire hold, on bytes that may be anything. Each says what it says.
fn every_reader_takes(bytes: &[u8]) {
    if let Ok(commit) = CommitRecord::from_row(bytes) {
        drop(commit.outside_changes());
    }
    drop(MoveRequest::from_bytes(bytes));
    drop(KernelMove::from_bytes(bytes));
    drop(ReadRequest::from_bytes(bytes));
    drop(MoveReply::from_bytes(bytes));
    drop(PlatformRequest::from_bytes(bytes));
    drop(PlatformReply::from_bytes(bytes));
    write_outcome(TARGET, Asks::of(bytes), CallEnded::Replied(bytes));
    read_outcome(TARGET, CallEnded::Replied(bytes));
}

fn bundle(spec: &str) -> [BundleFile; 1] {
    [BundleFile {
        path: "counter.qnt".to_owned(),
        text: spec.to_owned(),
    }]
}

/// A definition that opens and closes this many levels of one of the forms that nest, in the spec it goes in.
fn deep_spec(spec: &str, levels: usize, rng: &mut Schedule) -> String {
    let form = [
        ("pure val deep = ", "(", "1", ")"),
        ("pure val deep = ", "[", "1", "]"),
        ("pure val deep = ", "not(", "true", ")"),
        ("pure val deep = ", "{ a: ", "1", " }"),
        ("pure val deep = ", "if (true) 1 else ", "1", ""),
        ("pure val deep = ", "1 + ", "1", ""),
        ("pure val deep: ", "List[", "int", "] = []"),
    ];
    let (head, open, middle, close) = form[rng.choose(form.len())];
    let close = if close.starts_with(']') {
        "]".repeat(levels) + " = []"
    } else {
        close.repeat(levels)
    };
    let deep = format!("{FIRST_MODULE}  {head}{}{middle}{close}\n", open.repeat(levels));
    spec.replacen(FIRST_MODULE, &deep, 1)
}

/// The loader takes the whole form before and after, the same, and whatever came between it refused or took.
fn bad_bundles(rng: &mut Schedule) -> Result<(), String> {
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let spec = generate_marked_part(SPEC).map_err(|why| format!("the whole form has no marked part: {why:?}"))?;
    let whole = load(&bundle(&spec), &ceilings).map_err(|why| format!("the whole form is refused: {why:?}"))?;
    for _ in 0..BAD_BUNDLES {
        if rng.choose(2) == 0 {
            let levels = a_depth(rng);
            if load(&bundle(&deep_spec(&spec, levels, rng)), &ceilings).is_ok() && levels > deepest_read() {
                return Err(format!("the loader took a spec {levels} levels deep"));
            }
        } else {
            let spoilt = String::from_utf8_lossy(&spoilt(spec.as_bytes(), rng)).into_owned();
            drop(load(&bundle(&spoilt), &ceilings));
        }
    }
    let again = load(&bundle(&spec), &ceilings).map_err(|why| format!("the whole form is refused after: {why:?}"))?;
    if again != whole {
        return Err("the whole form reads another way after what the loader was handed".to_owned());
    }
    Ok(())
}

fn script(sim: &mut Sim<Orders>, checks: &mut Watching<NothingBadCommits>, seed: u64) -> Result<(), Failure> {
    let mut rng = Schedule::stream(seed, "app-input");
    let nodes = sim.world().nodes().len();
    for actor in [TARGET, BESIDE] {
        let open = move_of("Open", actor, &format!("{GOOD}open"));
        let reply = ask(sim, checks, seed, (NODE, actor), &body_of(&open))?;
        applied(sim, seed, "a move before anything bad", &reply)?;
    }
    for round in 0..SCRIPTED_REQUESTS {
        let before = log_on(sim, seed, NODE, TARGET)?.len();
        let body = bad_request(&format!("bad-{round}"), &mut rng);
        checks.rule.answer = None;
        checks.rule.not_answered = false;
        sim.send(NODE, TARGET, &body, checks)?;
        sim.drive(checks, |_| true, |_| false)?;
        let answer = checks.rule.answer.take();
        if answer.is_none() && !checks.rule.not_answered {
            let said = format!(
                "request {round} of the bad ones ended in nothing, its body {} bytes",
                body.len()
            );
            return Err(stopped(sim, seed, said));
        }
        if let Some(Ok(MoveReply::Applied { position })) = answer.map(|reply| MoveReply::from_bytes(&reply)) {
            let said = format!("request {round} of the bad ones says it committed at {position}");
            return Err(stopped(sim, seed, said));
        }
        let after = log_on(sim, seed, NODE, TARGET)?.len();
        if after != before {
            let said = format!("request {round} of the bad ones took the log from {before} rows to {after}");
            return Err(stopped(sim, seed, said));
        }
        for actor in [TARGET, BESIDE] {
            let touch = move_of("Touch", actor, &format!("{GOOD}{round}"));
            let reply = ask(sim, checks, seed, (NODE, actor), &body_of(&touch))?;
            applied(sim, seed, "a move after a bad request", &reply)?;
        }
    }
    if sim.world().nodes().len() != nodes {
        return Err(stopped(sim, seed, "a node went down with no fault on".to_owned()));
    }
    let world = sim.world();
    let held = world.nodes();
    let rows = held
        .iter()
        .find(|view| view.id() == NODE)
        .map(|view: &NodeView<'_>| view.rows(TARGET, temper_kernel::log::LOG_PREFIX));
    let Some(Ok(Some(rows))) = rows else {
        return Err(stopped(sim, seed, "the log it wrote has no rows to spoil".to_owned()));
    };
    for (_, row) in rows.iter() {
        for _ in 0..SPOILT_ROWS {
            every_reader_takes(&spoilt(row, &mut rng));
        }
    }
    bad_bundles(&mut rng).map_err(|message| stopped(sim, seed, message))
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, under_faults(), NothingBadCommits::default(), script)
}
