//! A node restarted while its execution is still loading adopts every app's deploy within `ADOPT_WITHIN_MS`
//! (S-EVOLVE-03: the swap waits on no older life, only the answer does). On a production node at ed0e5d7af1 (30 November, 21:02Z
//! on), 51 of 52 apps had no bundle at 21:05Z and a pointer turn took 124 s: a turn hands out its asks and puts only
//! after its reads, and while the execution is loading, each read of it waits `ASK_WITHIN_MS` (60 s) and comes back
//! with nothing.
//!
//! This drives the node's real turns (`PointerTurns`, through `FactsOf` and temperd's own rules over a node's reads)
//! over a node of its own whose execution never answers in time: each `views()` and `view_of` costs `SLOW_MS` and
//! says nothing, and each store request costs `ROUND_TRIP_MS`. A load claims its actor in this life, but its first
//! snapshot is not stored, as an execution still loading leaves it. Apps `a0` to `a5` each hold `OLDER` actors of an
//! older life and are asked their deploy's answer on every turn; app `ai`'s control actor answers its pointer from
//! turn `2i + 1` on, as control actors come up one by one after a restart. App `r`'s deploy is sent again on every
//! turn for a position its control actor does not yet name, so some app asks on every turn, as deploys sent again
//! until confirmed did on a production node. App `d` adopts position 1 and then is deployed position 2, a swap, so its drain
//! must read what is open.
//!
//! Every app must adopt its latest position within `ADOPT_WITHIN_MS` of the restart: twice an execution read's wait,
//! as a drain whose one read of the execution comes back with nothing may take one. And no barrier passes for an app
//! whose older life's actors have no snapshot stored, however the execution answers (S-EVOLVE-03).
use core::ops::Bound;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use temper_host::pointers::{FactsOf, NodeWork, PointerTurns};
use temper_kernel::control::ControlReply;
use temperd_execution::core::View;
use temperd_execution::facts::{Looked, NodeReads};
use temperd_ownership::store::{Operation, Response};
use temperd_ownership::{Process, actor_prefix, owner_key};

/// A store's round trip, as a turn on a production node paid it.
const ROUND_TRIP_MS: u64 = 16;
/// What an execution read waits before it comes back with nothing (`ASK_WITHIN_MS`).
const SLOW_MS: u64 = 60_000;
const ADOPT_WITHIN_MS: u64 = 2 * SLOW_MS;
/// The older life's actors of each app `ai`.
const OLDER: usize = 8;
const APPS: u64 = 6;
/// How long a run may go before it is called stuck: a day.
const DAY_MS: u64 = 86_400_000;
const PAGE: usize = 1_000;
const BEFORE: Process = Process { node: 1, boot: 1 };
const THIS: Process = Process { node: 1, boot: 2 };

/// A node's reads: of a store, each a round trip, and of an execution still loading, which never answers in time.
#[derive(Default)]
struct Node {
    now_ms: Cell<u64>,
    requests: Cell<u64>,
    slow_reads: Cell<u64>,
    /// Looks at every actor asked without waiting, none of which the execution answers.
    looks: Cell<u64>,
    keys: RefCell<BTreeSet<String>>,
    owners: RefCell<BTreeMap<String, bool>>,
}

impl Node {
    fn older(&self, actor: &str) {
        self.keys
            .borrow_mut()
            .insert(format!("{}/e1/1.snapshot", actor_prefix(actor)));
        self.keys.borrow_mut().insert(owner_key(actor));
        self.owners.borrow_mut().insert(owner_key(actor), false);
    }

    /// A load claims the actor in this life; the execution, still loading, stores no snapshot of it yet.
    fn claimed(&self, actor: &str) {
        self.owners.borrow_mut().insert(owner_key(actor), true);
    }

    fn waits_on_the_execution(&self) {
        self.slow_reads.set(self.slow_reads.get().saturating_add(1));
        self.now_ms.set(self.now_ms.get().saturating_add(SLOW_MS));
    }
}

impl NodeReads for Node {
    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }
    fn view_of(&self, _actor: &str) -> Option<View> {
        self.waits_on_the_execution();
        None
    }
    // VIEWS: at d2d66ac1c0 this returns a map, and a read not answered in time an empty one.
    fn views(&self) -> Option<BTreeMap<String, View>> {
        self.waits_on_the_execution();
        None
    }
    fn views_answered(&self, issued_after: u64) -> Looked {
        self.looks.set(self.looks.get().max(issued_after).saturating_add(1));
        Looked {
            issued: self.looks.get(),
            views: None,
        }
    }
    fn of_store(&self, operation: Operation) -> Option<Response> {
        self.requests.set(self.requests.get().saturating_add(1));
        self.now_ms.set(self.now_ms.get().saturating_add(ROUND_TRIP_MS));
        match operation {
            Operation::Get { key } => {
                let Some(&this) = self.owners.borrow().get(&key) else {
                    return Some(Response::Missing);
                };
                let (holder, epoch) = if this { (THIS, 2) } else { (BEFORE, 1) };
                let (node, boot) = (holder.node, holder.boot);
                let bytes = format!(r#"{{"holder":{{"node":{node},"boot":{boot}}},"epoch":{epoch}}}"#);
                Some(Response::Found {
                    etag: String::from("e"),
                    bytes: bytes.into_bytes(),
                })
            }
            Operation::List { prefix, token } => {
                let keys = self.keys.borrow();
                let from = token.as_ref().map_or(Bound::Included(&prefix), Bound::Excluded);
                let mut page: Vec<String> = keys
                    .range::<String, _>((from, Bound::Unbounded))
                    .take_while(|key| key.starts_with(&prefix))
                    .take(PAGE.saturating_add(1))
                    .cloned()
                    .collect();
                let more = page.len() > PAGE;
                page.truncate(PAGE);
                let next = page.last().filter(|_| more).cloned();
                Some(Response::Listed { keys: page, next })
            }
            Operation::Put { .. } | Operation::Delete { .. } => Some(Response::Failed(String::from("read only"))),
        }
    }
    fn life(&self) -> Option<Process> {
        Some(THIS)
    }
}

fn wants(prefix: &str, position: u64) -> (Vec<u8>, Vec<u8>) {
    (
        format!("wants:{prefix}@{position:016x}").into_bytes(),
        position.to_be_bytes().to_vec(),
    )
}

#[test]
fn a_node_restarted_while_its_execution_loads_adopts_every_deploy_in_time() -> Result<(), String> {
    let node = Node::default();
    let apps: Vec<String> = (0..APPS).map(|at| format!("a{at}-")).collect();
    let mut board: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    for prefix in &apps {
        for at in 0..OLDER {
            node.older(&format!("{prefix}{at:06}"));
        }
        let (key, value) = wants(prefix, 1);
        board.insert(key, value);
    }
    for prefix in ["d-", "r-"] {
        let (key, value) = wants(prefix, 1);
        board.insert(key, value);
    }
    // The latest position each app must adopt.
    let mut latest: BTreeMap<String, u64> = apps.iter().map(|prefix| (prefix.clone(), 1)).collect();
    latest.insert(String::from("d-"), 2);
    latest.insert(String::from("r-"), 1);
    let reply = |position: u64| {
        let pointer = ControlReply::Pointer {
            bundle: String::from("bundle"),
            position,
        };
        pointer.to_bytes().map_err(|error| format!("{error:?}"))
    };
    let mut turns = PointerTurns::default();
    let mut adopted: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut barriers: Vec<String> = Vec::new();
    let all_in = |adopted: &BTreeMap<String, (u64, u64)>| {
        latest
            .iter()
            .all(|(prefix, at)| adopted.get(prefix).is_some_and(|(position, _)| position >= at))
    };
    let mut turn = 0_u64;
    while !all_in(&adopted) && node.now_ms.get() < DAY_MS {
        turn = turn.saturating_add(1);
        for prefix in &apps {
            board.insert(format!("counts:{prefix}").into_bytes(), Vec::new());
        }
        // r's deploy sent again, for a position its control actor does not name yet.
        let (key, value) = wants("r-", 2);
        board.insert(key, value);
        // d deployed position 2 once it serves 1.
        if adopted.get("d-").is_some_and(|(position, _)| *position == 1) {
            let (key, value) = wants("d-", 2);
            board.insert(key, value);
        }
        let rows: Vec<(Vec<u8>, Vec<u8>)> = board.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        turns
            .begin(&rows, &FactsOf(&node))
            .map_err(|error| format!("{error:?}"))?;
        let mut loaded = Vec::new();
        while let Some(work) = turns.next_work() {
            match work {
                NodeWork::Ask { actor, .. } => {
                    let answer = if actor.starts_with("d-") {
                        Some(if adopted.contains_key("d-") { 2 } else { 1 })
                    } else if actor.starts_with("r-") {
                        Some(1)
                    } else {
                        // a`i`'s control actor answers from turn 2i + 1 on.
                        let at = apps.iter().position(|prefix| actor.starts_with(prefix.as_str()));
                        let up = at
                            .and_then(|at| u64::try_from(at).ok())
                            .map(|at| at.saturating_mul(2).saturating_add(1));
                        up.filter(|up| turn >= *up).map(|_| 1)
                    };
                    turns.heard(answer.map(reply).transpose()?);
                }
                NodeWork::LoadToRead { actor } => loaded.push(actor),
                NodeWork::Put { key, value } => {
                    if let Some(app) = key.strip_prefix(b"barrier:".as_slice()) {
                        barriers.push(String::from_utf8_lossy(app).into_owned());
                    }
                    if let Some(app) = key.strip_prefix(b"pointer:".as_slice()) {
                        let app = String::from_utf8_lossy(app).into_owned();
                        if let Ok(ControlReply::Pointer { position, .. }) = ControlReply::from_bytes(&value) {
                            adopted.insert(app, (position, node.now_ms.get()));
                        }
                    }
                    board.insert(key, value);
                }
                NodeWork::Remove { key } => {
                    board.remove(&key);
                }
            }
        }
        for actor in loaded {
            node.claimed(&actor);
        }
        node.now_ms
            .set(node.now_ms.get().saturating_add(PointerTurns::every_ms()));
    }
    let settled_unstored: Vec<&String> = barriers.iter().filter(|app| apps.contains(app)).collect();
    assert!(
        settled_unstored.is_empty(),
        "a barrier passed for {settled_unstored:?}, whose older life's actors have no snapshot stored in this life, while \
         the execution answered no look (S-EVOLVE-03)"
    );
    let late: Vec<String> = latest
        .iter()
        .filter(|(prefix, at)| {
            adopted
                .get(*prefix)
                .is_none_or(|(position, ms)| position < at || *ms > ADOPT_WITHIN_MS)
        })
        .map(|(prefix, at)| format!("{prefix} {at}: {:?}", adopted.get(prefix)))
        .collect();
    assert!(
        late.is_empty(),
        "with an execution that never answers in time, these apps adopted their latest deploy late or not at all \
         (prefix, position wanted: position adopted and when, ms): {late:?}; every app must within {ADOPT_WITHIN_MS} ms. \
         {turn} turns, {} execution reads of {SLOW_MS} ms each, {} store requests, {} ms in all (S-EVOLVE-03)",
        node.slow_reads.get(),
        node.requests.get(),
        node.now_ms.get()
    );
    eprintln!(
        "note: every app adopted in time: {adopted:?}; {turn} turns, {} execution reads, {} store requests, {} ms",
        node.slow_reads.get(),
        node.requests.get(),
        node.now_ms.get()
    );
    Ok(())
}
