//! One chain of work is one trace (S-OBSERVE-04; Rita via hub 26 Nov 9:41 PM ET: "full wide events as one trace", no
//! scattered duplicates and no orphans).
//!
//! One chain, across two apps of one tenant, the storm's own pager and relay:
//! - a person's request asks a page, carrying a traceparent drawn from the seed, as a caller in a trace sends one;
//! - its move asks the pager's calling module, whose run makes two door calls to the keeper, the pager's destination in
//!   the run's outside world;
//! - the keeper hears each call with a traceparent, and the last one it heard goes on as the far side's request: the
//!   relay is asked a runner's run under it, as an app the call reached would be through its edge (the cluster's own
//!   API is no destination a node's door reaches, `Held::api_names`, so the hop from the door to the far app's API is
//!   the scenario's, carrying the header the door sent, and nothing else of it);
//! - the runner's move sends a message to a desk, another record of the relay, whose move takes it, and the runner's
//!   own move lands on how the message ended.
//!
//! What it holds the run to, over every span line (a `move`, `module`, `door` or `request` line that names a trace) the
//! nodes said of the two apps from the chain's request on:
//! - each names one trace, the one the request sent: exactly one trace id;
//! - each names a parent, and every parent is the request's own span (the traceparent's parent id, the root) or the span
//!   of another of these lines, so every span is reachable from the root and none is an orphan;
//! - the keeper heard every call in that trace, each naming a door line's span as its parent, and the relay's first
//!   move's parent is the span of the door call whose traceparent the far side's request carried;
//! - a step's span closes with its step: no module run's or door call's span of an app ends after a move of that app
//!   that started after the span began (the move that asked for the step starts with it, at the same instant), so none
//!   is left open across the move that takes what it came to;
//! - at least one line of each: the page's move, the module's run, a door call, the runner's move and the desk's move.
//!
//! The chain is asked once the seed's faults have stopped (`Sim::quiet`): a line is told after its commit is confirmed,
//! and a node that crashes between the two never tells it (exactly once is not held, S-OBSERVE-03), which would read
//! here as an orphan of what it parents. What the nodes say under the faults is moves_are_told_once_as_typed_views's.
//!
//! check = "a_chain_is_one_trace"
//! covers = ["S-OBSERVE-04"]
//! route = "dst"
use std::collections::{BTreeMap, BTreeSet};

use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::storm::Run;
use crate::{Ending, Entry};
use temper_ir::hash::sha256;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::Value;
use temper_sim::{Failure, NodeView, Step};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_chain_is_one_trace",
    run: a_chain_is_one_trace,
}];

/// The record types of the chain.
const PAGE: &str = "Page";
const RUNNER: &str = "Runner";
const DESK: &str = "Desk";
/// The views that are spans.
const SPANS: [&str; 4] = ["move", "wasm", "door", "request"];
/// How many steps the run takes between looks, and how many looks at most before a part of the chain must have ended.
const STRETCH: usize = 200;
const STRETCHES: usize = 60;

pub fn a_chain_is_one_trace(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = chained(&mut run, seed).err();
    run.ended(failure)
}

/// The trace the chain's request is sent in: its id and its caller's span, the first and last bytes of a digest of the
/// seed, so a seed's run sends the same and no clock or draw inside a step makes it.
fn sent_trace(seed: u64) -> (String, String) {
    let mut named = b"one trace of seed ".to_vec();
    named.extend_from_slice(&seed.to_be_bytes());
    let digest = sha256(&named).0;
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    (
        hex(digest.get(..16).unwrap_or_default()),
        hex(digest.get(24..).unwrap_or_default()),
    )
}

fn chained(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some((pager, relay)) = run.places.iter().find_map(|tenant| tenant.pager.zip(tenant.relay)) else {
        return Err(failed(
            run,
            "nothing tested: no tenant holds both the pager and the relay".to_owned(),
        ));
    };
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    // Each node's first life began its outside work as it booted, before the storm said where a found app's modules
    // are read (`Sim::reading_modules_in`), so that life finds no app installed after it booted, and the pager's module
    // would never run on it. Each node is stopped and booted again, as a deploy restarts them, so the life that takes
    // the page's ask finds the pager as serve's does, its stores configured from its start.
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(NodeView::id).collect();
    for node in nodes {
        run.apply(Step::Crash(node))?;
        run.apply(Step::Boot(node))?;
    }
    run.drain()?;
    let id = format!("ot-{seed}");
    // The desk is opened first, in no trace, and its line said: the chain starts after it.
    let before = run.sim.node_said().len();
    asked(run, relay, (DESK, &id, "open_desk"), (vec![], None))?;
    let opened = |run: &Run| {
        said_of(run, before, relay)
            .iter()
            .any(|line| line.fields.get("temper.action").copied() == Some("open_desk"))
    };
    until(run, opened, ("the desk's opening was said", before))?;
    let (trace, root) = sent_trace(seed);
    let traceparent = format!("00-{trace}-{root}-01");
    let path = format!("one-trace-{seed}");
    let from = run.sim.node_said().len();
    let heard_from = run.sim.world().outside_heard().len();
    let input = vec![("path".to_owned(), apps::text(&path))];
    asked(run, pager, (PAGE, &id, "ask"), (input, Some(&traceparent)))?;
    let page_ended = |run: &Run| {
        said_of(run, from, pager)
            .iter()
            .any(|line| line.what == "move" && line.fields.get("temper.action").copied() == Some("took"))
    };
    until(run, page_ended, ("the page's move took the module's answer", from))?;
    let heard: Vec<String> = run
        .sim
        .world()
        .outside_heard_since(heard_from)
        .into_iter()
        .filter(|one| one.target.contains(&path))
        .map(|one| one.header("traceparent").join(","))
        .collect();
    let Some(onward) = heard.last().cloned() else {
        return Err(failed(run, format!("the keeper heard no call of the page {path}")));
    };
    let desk = apps::id(DESK, &id).ok_or_else(|| failed(run, format!("{id} is no id of a desk")))?;
    asked(
        run,
        relay,
        (RUNNER, &id, "send_run"),
        (vec![("desk".to_owned(), desk)], Some(&onward)),
    )?;
    let run_ended = |run: &Run| {
        let lines = said_of(run, from, relay);
        let of = |set: &str| {
            lines
                .iter()
                .any(|line| line.fields.get("entity_type").copied() == Some(set))
        };
        of(DESK)
            && lines.iter().any(|line| {
                matches!(
                    line.fields.get("temper.action").copied(),
                    Some("run_landed" | "run_turned")
                )
            })
    };
    until(
        run,
        run_ended,
        ("the runner's message ended and the runner moved on how", from),
    )?;
    let mut lines = said_of(run, from, pager);
    let onward_at = lines.len();
    lines.extend(said_of(run, from, relay));
    judged(&lines, onward_at, (&trace, &root), (&heard, &onward)).map_err(|why| failed(run, why))
}

/// Asks this move once the run is quiet, with this traceparent if any, until it commits.
fn asked(
    run: &mut Run,
    place: Place,
    (set, id, action): (&str, &str, &str),
    (input, traceparent): (Vec<(String, Value)>, Option<&str>),
) -> Result<(), Failure> {
    let principal = apps::caller(place.tenant, CallerKind::Person);
    let request = apps::a_move(place, (set, id), (action, input), principal, &format!("{id}-{action}"))
        .map_err(|why| failed(run, why))?;
    let headers: Vec<(String, String)> = traceparent
        .map(|one| ("traceparent".to_owned(), one.to_owned()))
        .into_iter()
        .collect();
    let told = run.ask_with(To::Any, &request, &headers)?.told;
    if told != Some(200) {
        return Err(failed(
            run,
            format!("{set} {id} {action} was told {told:?} once quiet, not 200"),
        ));
    }
    Ok(())
}

/// Steps the run until this holds, within its looks.
fn until(run: &mut Run, holds: impl Fn(&Run) -> bool, (what, since): (&str, usize)) -> Result<(), Failure> {
    for _ in 0..STRETCHES {
        if holds(run) {
            return Ok(());
        }
        run.steps(STRETCH)?;
    }
    if holds(run) {
        return Ok(());
    }
    // What the nodes said since, each line's view and action, and how many requests the outside world heard: what a
    // reader of the failure needs to tell a part of the chain that never ran from one that ran untold.
    let said: Vec<String> = run
        .sim
        .node_said()
        .get(since..)
        .unwrap_or_default()
        .iter()
        .map(|(_, line)| {
            let what = line.split(' ').next().unwrap_or_default();
            let action = line.split(' ').find_map(|word| word.strip_prefix("temper.action="));
            format!("{what}{}", action.map(|one| format!(" {one}")).unwrap_or_default())
        })
        .collect();
    Err(failed(
        run,
        format!(
            "not live: once quiet, within {STRETCHES} looks, not so: {what}; said since: {said:?}; the outside world \
             heard {} requests",
            run.sim.world().outside_heard().len()
        ),
    ))
}

/// One span line: its view and its fields by label.
struct Line<'a> {
    what: &'a str,
    fields: BTreeMap<&'a str, &'a str>,
    whole: &'a str,
}

/// Every span line the nodes said from `from` on of this app.
fn said_of(run: &Run, from: usize, place: Place) -> Vec<Line<'_>> {
    let app = format!("{:032x}", place.app);
    run.sim
        .node_said()
        .get(from..)
        .unwrap_or_default()
        .iter()
        .filter_map(|(_, whole)| {
            let mut words = whole.split(' ');
            let what = words.next().filter(|what| SPANS.contains(what))?;
            let fields: BTreeMap<&str, &str> = words.filter_map(|word| word.split_once('=')).collect();
            fields.contains_key("trace_id").then_some(Line { what, fields, whole })
        })
        .filter(|line| line.fields.get("app_id").copied() == Some(app.as_str()))
        .collect()
}

/// The chain's lines held to one trace with every span reachable from the root: the pager's first, then from
/// `onward_at` on the relay's.
fn judged(
    lines: &[Line<'_>],
    onward_at: usize,
    (trace, root): (&str, &str),
    (heard, onward): (&[String], &str),
) -> Result<(), String> {
    let traces: BTreeSet<&str> = lines
        .iter()
        .filter_map(|line| line.fields.get("trace_id").copied())
        .collect();
    if traces.len() != 1 || !traces.contains(trace) {
        return Err(format!(
            "the chain's {} span lines name {} traces, not the one its request sent, {trace}: {traces:?}",
            lines.len(),
            traces.len()
        ));
    }
    let spans: BTreeSet<&str> = lines
        .iter()
        .filter_map(|line| line.fields.get("span_id").copied())
        .collect();
    for line in lines {
        match line.fields.get("parent_span_id").copied() {
            None => {
                return Err(format!(
                    "a span line names no parent, so it is a root of its own: {}",
                    line.whole
                ));
            }
            Some(parent) if parent != root && !spans.contains(parent) => {
                return Err(format!(
                    "a span line's parent {parent} is neither the request's span {root} nor any line's, so it is \
                     reachable from no root: {}",
                    line.whole
                ));
            }
            Some(_) => {}
        }
    }
    let nanos = |line: &Line<'_>, label: &str| line.fields.get(label).and_then(|at| at.parse::<u64>().ok());
    for step in lines.iter().filter(|line| line.what == "wasm" || line.what == "door") {
        let (Some(began), Some(ended)) = (nanos(step, "start_unix_nano"), nanos(step, "end_unix_nano")) else {
            return Err(format!("a step's span names no start or end: {}", step.whole));
        };
        let app = step.fields.get("app_id");
        let crossed = lines.iter().find(|line| {
            line.what == "move"
                && line.fields.get("app_id") == app
                && nanos(line, "start_unix_nano").is_some_and(|at| at > began && at < ended)
        });
        if let Some(moved) = crossed {
            return Err(format!(
                "a step's span is left open across a move of its app that started after it began: {} ends after {}",
                step.whole, moved.whole
            ));
        }
    }
    let doors: BTreeSet<&str> = lines
        .iter()
        .filter(|line| line.what == "door")
        .filter_map(|line| line.fields.get("span_id").copied())
        .collect();
    for one in heard {
        let mut parts = one.split('-');
        let (sent_trace, sent_parent) = (parts.nth(1), parts.next());
        if sent_trace != Some(trace) || !sent_parent.is_some_and(|parent| doors.contains(parent)) {
            return Err(format!(
                "the keeper heard a call with traceparent {one:?}, not in the trace {trace} under a door line's span \
                 ({doors:?})"
            ));
        }
    }
    let onward_parent = onward.split('-').nth(2).unwrap_or_default();
    let far = lines.get(onward_at..).unwrap_or_default();
    if !far
        .iter()
        .any(|line| line.fields.get("parent_span_id").copied() == Some(onward_parent))
    {
        return Err(format!(
            "no move of the relay is parented on the door call {onward_parent} its request came under"
        ));
    }
    let any = |what: &str, set: Option<&str>| {
        lines
            .iter()
            .any(|line| line.what == what && set.is_none_or(|set| line.fields.get("entity_type").copied() == Some(set)))
    };
    let parts = [
        ("the page's move", any("move", Some(PAGE))),
        ("the module's run", any("wasm", None)),
        ("a door call", any("door", None)),
        ("the runner's move", any("move", Some(RUNNER))),
        ("the desk's move", any("move", Some(DESK))),
    ];
    if let Some((missing, _)) = parts.iter().find(|(_, there)| !there) {
        return Err(format!(
            "nothing tested: no line of {missing} among the chain's {} span lines",
            lines.len()
        ));
    }
    eprintln!(
        "note: one trace {trace}: {} span lines ({} the pager's, {} the relay's), {} calls heard by the keeper",
        lines.len(),
        onward_at,
        lines.len().saturating_sub(onward_at),
        heard.len()
    );
    Ok(())
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
