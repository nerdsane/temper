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
//! Then the page is read in the same trace, once every node has started again so the read wakes its actor, and read
//! again by an agent acting for its person, whom the pager's policy lets read nothing, so that read is refused.
//!
//! What it holds the run to, over every span line (a `move`, `wasm`, `door` line or a request's stage that names a trace,
//! and each `request` line) the nodes said of the two apps from the chain's request on:
//! - each names one trace, the one the request sent: exactly one trace id;
//! - each names a parent, and every parent is the request's own span (the traceparent's parent id, the root) or the span
//!   of another of these lines, so every span is reachable from the root and none is an orphan;
//! - the keeper heard every call in that trace, each naming a door line's span as its parent, and the relay's request's
//!   parent is the span of the door call whose traceparent the far side's request carried;
//! - each request's stages are under it (S-OBSERVE-04): the page's move, and an ask of the page's actor with the door's
//!   listing inside it and the claim and restore of that cold actor's wake; the read, a `read record` with the listing
//!   inside it, and the claim and restore of a wake it began inside the ask it began in (the record's, or one its
//!   shell made first, of whatever app), every claim in the trace inside the ask that tells it (B-06); and the refused read, told 403, whose `read record` holds no listing, claim or
//!   restore, since its refusal is decided before any of them (S-CLUSTER-02);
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
const SPANS: [&str; 11] = [
    "move",
    "wasm",
    "door",
    "request",
    "read",
    "actor.ask",
    "door.policy",
    "door.listing",
    "owner.claim",
    "actor.restore",
    "actor.start",
];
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
    let requests = requests_of(run, from, &trace);
    judged(&lines, (&requests, onward_at), (&trace, &root), (&heard, &onward)).map_err(|why| failed(run, why))?;
    let page = format!("{:032x}", pager.app);
    let posted = requests
        .first()
        .map(|line| line.fields.get("span_id").copied().unwrap_or_default());
    let under_the_move = staged(&lines, (posted.unwrap_or_default(), "actor.ask", &page));
    under(
        &lines,
        (under_the_move, "the page's move"),
        &["door.listing", "owner.claim", "actor.restore"],
    )
    .map_err(|why| failed(run, why))?;
    // Every node starts again, so the read finds the page's actor asleep and wakes it.
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(NodeView::id).collect();
    for node in nodes {
        run.apply(Step::Crash(node))?;
        run.apply(Step::Boot(node))?;
    }
    run.drain()?;
    let headers = vec![("traceparent".to_owned(), traceparent.clone())];
    let read_from = run.sim.node_said().len();
    let read = run
        .read_with((pager, PAGE, &id), false, &headers)?
        .map(|answer| answer.status);
    let refused = run
        .read_with((pager, PAGE, &id), true, &headers)?
        .map(|answer| answer.status);
    if (read, refused) != (Some(200), Some(403)) {
        return Err(failed(
            run,
            format!("the page's read was told {read:?} and the agent's {refused:?}, not 200 and 403"),
        ));
    }
    let lines = said_of(run, read_from, pager);
    let requests = requests_of(run, read_from, &trace);
    let request = requests.first().and_then(|line| line.fields.get("span_id").copied());
    let mut reads = staged(&lines, (request.unwrap_or_default(), "read", &page));
    reads.retain(|read| read.fields.get("name").copied() == Some("record"));
    under(&lines, (reads, "the read"), &["door.listing"]).map_err(|why| failed(run, why))?;
    // The read's request may wait on a wake, of the record's actor or of one its shell asks first, of whatever app. A wake
    // is told once, inside the ask it began in (B-06): if that is one of the read's, its claim and restore are both
    // inside it; one that began before the read is told where it began. Either way, every claim told in the trace lies
    // inside the ask that tells it.
    let every: Vec<Line<'_>> = run
        .sim
        .node_said()
        .get(read_from..)
        .unwrap_or_default()
        .iter()
        .filter_map(|(_, whole)| line_of(whole))
        .collect();
    let request = requests.first().and_then(|line| line.fields.get("span_id").copied());
    let asks: Vec<&Line<'_>> = every
        .iter()
        .filter(|line| {
            matches!(line.what, "read" | "actor.ask") && line.fields.get("parent_span_id").copied() == request
        })
        .collect();
    let claimed: Vec<&Line<'_>> = asks
        .into_iter()
        .filter(|ask| {
            let own = ask.fields.get("span_id").copied();
            every
                .iter()
                .any(|line| line.what == "owner.claim" && line.fields.get("parent_span_id").copied() == own)
        })
        .collect();
    if !claimed.is_empty() {
        under(&every, (claimed, "the read"), &["owner.claim", "actor.restore"]).map_err(|why| failed(run, why))?;
    }
    let nanos = |line: &Line<'_>, at: &str| line.fields.get(at).and_then(|one| one.parse::<u64>().ok());
    for claim in every.iter().filter(|line| line.what == "owner.claim") {
        let parent = claim.fields.get("parent_span_id").copied();
        let ask = every.iter().find(|line| line.fields.get("span_id").copied() == parent);
        let inside = ask.is_some_and(|ask| {
            let start = nanos(claim, "start_unix_nano");
            nanos(ask, "start_unix_nano") <= start && start <= nanos(ask, "end_unix_nano")
        });
        if !inside {
            return Err(failed(
                run,
                format!(
                    "a wake's claim is told by an ask it did not begin in (B-06): {}",
                    claim.whole
                ),
            ));
        }
    }
    // The refused read is refused before its door lists or wakes anything: its read of the record holds no listing, claim
    // or restore (focus, for (c): a refusal is decided before any wake, list or bucket call). The asks its shell makes
    // first, of the app's control actor or of its tenant, go on as ever.
    let refused = requests.get(1).and_then(|line| line.fields.get("span_id").copied());
    let asks: Vec<Option<&str>> = every
        .iter()
        .filter(|line| {
            line.what == "read"
                && line.fields.get("name").copied() == Some("record")
                && line.fields.get("parent_span_id").copied() == refused
        })
        .map(|ask| ask.fields.get("span_id").copied())
        .collect();
    let paid: Vec<&str> = every
        .iter()
        .filter(|line| asks.contains(&line.fields.get("parent_span_id").copied()))
        .map(|line| line.what)
        .filter(|what| ["door.listing", "owner.claim", "actor.restore"].contains(what))
        .collect();
    if !paid.is_empty() {
        return Err(failed(
            run,
            format!("the refused read paid {paid:?} before its refusal, which is decided before any listing or wake"),
        ));
    }
    Ok(())
}

/// Each request line the nodes said from `from` on in this trace, in the order they said them.
fn requests_of<'a>(run: &'a Run, from: usize, trace: &str) -> Vec<Line<'a>> {
    run.sim
        .node_said()
        .get(from..)
        .unwrap_or_default()
        .iter()
        .filter_map(|(_, whole)| line_of(whole))
        .filter(|line| line.what == "request" && line.fields.get("trace_id").copied() == Some(trace))
        .collect()
}

/// Each line of this stage of this app whose parent is this span.
fn staged<'a, 'b>(lines: &'b [Line<'a>], (parent, what, app): (&str, &str, &str)) -> Vec<&'b Line<'a>> {
    let of = |line: &&Line<'_>| {
        line.what == what
            && line.fields.get("parent_span_id").copied() == Some(parent)
            && line.fields.get("app_id").copied() == Some(app)
    };
    lines.iter().filter(of).collect()
}

/// That one of these steps is there with each of these stages inside it.
fn under(lines: &[Line<'_>], (steps, whose): (Vec<&Line<'_>>, &str), stages: &[&str]) -> Result<(), String> {
    let missing = |step: &&Line<'_>| {
        let own = step.fields.get("span_id").copied();
        let inside = |what: &&&str| {
            lines
                .iter()
                .any(|line| line.what == **what && line.fields.get("parent_span_id").copied() == own)
        };
        stages.iter().find(|what| !inside(what)).copied()
    };
    match steps
        .iter()
        .map(|step| (step, missing(step)))
        .find(|(_, missing)| missing.is_none())
    {
        Some(_) => Ok(()),
        None => Err(format!(
            "{whose}'s request has no ask of the page's app under it with {stages:?} inside: {:?}",
            steps.iter().map(|step| (missing(step), step.whole)).collect::<Vec<_>>()
        )),
    }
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
        .filter_map(|(_, whole)| line_of(whole))
        .filter(|line| line.fields.get("app_id").copied() == Some(app.as_str()))
        .collect()
}

/// This line the node said, if it is a span's.
fn line_of(whole: &str) -> Option<Line<'_>> {
    let mut words = whole.split(' ');
    let what = words.next().filter(|what| SPANS.contains(what))?;
    let fields: BTreeMap<&str, &str> = words.filter_map(|word| word.split_once('=')).collect();
    fields.contains_key("trace_id").then_some(Line { what, fields, whole })
}

/// The chain's lines held to one trace with every span reachable from the root: the pager's first, then from
/// `onward_at` on the relay's.
fn judged(
    lines: &[Line<'_>],
    (requests, onward_at): (&[Line<'_>], usize),
    (trace, root): (&str, &str),
    (heard, onward): (&[String], &str),
) -> Result<(), String> {
    let all: Vec<&Line<'_>> = lines.iter().chain(requests).collect();
    let traces: BTreeSet<&str> = all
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
    let spans: BTreeSet<&str> = all
        .iter()
        .filter_map(|line| line.fields.get("span_id").copied())
        .collect();
    for line in &all {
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
    let far = requests
        .iter()
        .find(|line| line.fields.get("parent_span_id").copied() == Some(onward_parent));
    let far_moves = far.and_then(|far| far.fields.get("span_id")).is_some_and(|far| {
        let relays = lines.get(onward_at..).unwrap_or_default();
        relays
            .iter()
            .any(|line| line.what == "move" && line.fields.get("parent_span_id") == Some(far))
    });
    if !far_moves {
        return Err(format!(
            "no request of the relay, with a move of the relay under it, is parented on the door call {onward_parent} \
             its request came under"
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
