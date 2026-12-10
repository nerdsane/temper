//! A deploy's answer waits until the work its node had open under the older position has ended (the drain). A node
//! reads what is open on its actors through one view of every actor (`views`, a `Msg::Look`), asked on the core's queue
//! and waited on for as long as an ask is; a view not answered in that time says nothing of what is open. Read as
//! "nothing open", one such timeout ended a drain entry while its message still ran, or found no entry to make, and
//! the answer came under older work.
//!
//! This drives the node's real turns (`PointerTurns`, through `FactsOf` and temperd's own rules over a node's reads)
//! over a node of its own: one app, `a-`, whose actor `a-000001` is held with message 7 running when the app's pointer
//! moves from deploy 1 to deploy 2. The node's view of every actor times out once, as production's does after
//! `ASK_WITHIN_MS`: either when the drain is first read, or on the turn after its drain entry is made. Either way the
//! answer for deploy 2 must wait until message 7 has ended.
use std::cell::Cell;
use std::collections::BTreeMap;

use temper_host::pointers::{FactsOf, NodeWork, PointerTurns};
use temper_kernel::control::ControlReply;
use temperd_execution::core::{Stage, View};
use temperd_execution::facts::NodeReads;
use temperd_ownership::Process;
use temperd_ownership::store::{Operation, Response};

const APP: &str = "a-";
const ACTOR: &str = "a-000001";
const MESSAGE: u64 = 7;
/// Turns message 7 runs on after a view times out.
const RUNS_ON: u64 = 3;
/// Turns run after the message ends, for the answer to come.
const TURNS_AFTER: u64 = 10;

/// Which of the node's views of every actor times out.
#[derive(Clone, Copy, Debug)]
enum Unanswered {
    /// The one on the turn that first reads the drain.
    FirstRead,
    /// The one on the turn after the drain entry is made.
    AfterEntry,
}

/// A node holding one actor, with an empty store: no older life to settle.
struct Node {
    now_ms: Cell<u64>,
    running: Cell<bool>,
    /// The next view of every actor says nothing, as one not answered in time does.
    views_time_out: Cell<bool>,
}

impl Node {
    fn view(&self) -> View {
        let running = self.running.get();
        View {
            stage: Stage::Ready,
            activation: None,
            mailbox: Vec::new(),
            running: running.then_some(MESSAGE),
            cancelled: false,
            tickets: Vec::new(),
            held: 0,
            in_flight: 0,
            log_frames: 0,
            log_resettable: false,
            waiting_for_room: false,
            close_retry: false,
            log_full: false,
            timer_due: false,
            retry_pending: false,
            holding_entry: false,
            running_timer: false,
            woken: false,
            run_open: running,
            let_by_pace: false,
        }
    }
}

/// As production's node reads its execution (`temperd_runtime::node`): a view not answered in time says nothing.
impl NodeReads for Node {
    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }
    fn view_of(&self, actor: &str) -> Option<View> {
        (actor == ACTOR).then(|| self.view())
    }
    fn views(&self) -> Option<BTreeMap<String, View>> {
        if self.views_time_out.replace(false) {
            return None;
        }
        Some(BTreeMap::from([(String::from(ACTOR), self.view())]))
    }
    fn of_store(&self, operation: Operation) -> Option<Response> {
        match operation {
            Operation::Get { .. } => Some(Response::Missing),
            Operation::List { .. } => Some(Response::Listed {
                keys: Vec::new(),
                next: None,
            }),
            Operation::Put { .. } | Operation::Delete { .. } => Some(Response::Failed(String::from("read only"))),
        }
    }
    fn life(&self) -> Option<Process> {
        Some(Process { node: 1, boot: 2 })
    }
}

fn reply(position: u64) -> Result<Vec<u8>, String> {
    let pointer = ControlReply::Pointer {
        bundle: String::from("bundle"),
        position,
    };
    pointer.to_bytes().map_err(|error| format!("{error:?}"))
}

fn wants(board: &mut BTreeMap<Vec<u8>, Vec<u8>>, position: u64) {
    board.insert(
        format!("wants:{APP}@{position:016x}").into_bytes(),
        position.to_be_bytes().to_vec(),
    );
}

/// The turn each deploy's answer came at, and the turn message 7 was first seen ended.
fn answers(unanswered: Unanswered) -> Result<(BTreeMap<u64, u64>, Option<u64>), String> {
    let node = Node {
        now_ms: Cell::new(0),
        running: Cell::new(true),
        views_time_out: Cell::new(false),
    };
    let mut board: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    wants(&mut board, 1);
    board.insert(format!("counts:{APP}").into_bytes(), Vec::new());
    let mut position = 1;
    let mut turns = PointerTurns::default();
    let mut answered: BTreeMap<u64, u64> = BTreeMap::new();
    let (mut armed_at, mut ended) = (None::<u64>, None::<u64>);
    for turn in 1..=200_u64 {
        if ended.is_some_and(|ended| turn > ended.saturating_add(TURNS_AFTER)) {
            break;
        }
        // Deploy 2 once deploy 1 is answered: the pointer moves while message 7 runs.
        if position == 1 && answered.contains_key(&1) {
            position = 2;
            wants(&mut board, 2);
            board.insert(format!("counts:{APP}").into_bytes(), Vec::new());
            if matches!(unanswered, Unanswered::FirstRead) {
                node.views_time_out.set(true);
                armed_at = Some(turn);
            }
        }
        if ended.is_none() && armed_at.is_some_and(|at| turn > at.saturating_add(RUNS_ON)) {
            node.running.set(false);
            ended = Some(turn);
        }
        let rows: Vec<(Vec<u8>, Vec<u8>)> = board.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        turns
            .begin(&rows, &FactsOf(&node))
            .map_err(|error| format!("{error:?}"))?;
        while let Some(work) = turns.next_work() {
            match work {
                NodeWork::Ask { .. } => turns.heard(Some(reply(position)?)),
                NodeWork::LoadToRead { .. } => {}
                NodeWork::Put { key, value } => {
                    if key == format!("barrier:{APP}").into_bytes() {
                        let at = value.as_slice().try_into().map(u64::from_be_bytes).ok();
                        answered.entry(at.unwrap_or_default()).or_insert(turn);
                    }
                    board.insert(key, value);
                }
                NodeWork::Remove { key } => {
                    board.remove(&key);
                }
            }
        }
        // Every actor's view times out on the turn after the drain entry is made.
        let entry = turns
            .older_lives()
            .iter()
            .any(|(app, look)| app == APP && look.older_work > 0);
        if matches!(unanswered, Unanswered::AfterEntry) && entry && armed_at.is_none() {
            node.views_time_out.set(true);
            armed_at = Some(turn);
        }
        let ms = node.now_ms.get().saturating_add(PointerTurns::every_ms());
        node.now_ms.set(ms.saturating_add(1_000));
    }
    Ok((answered, ended))
}

fn holds_until_the_message_ends(unanswered: Unanswered) -> Result<(), String> {
    let (answered, ended) = answers(unanswered)?;
    let first = answered.get(&1).copied();
    let second = answered.get(&2).copied();
    assert!(
        first.is_some() && ended.is_some(),
        "nothing tested ({unanswered:?}): deploy 1 answered at {first:?}, message {MESSAGE} ended at {ended:?}"
    );
    assert!(
        second.is_some_and(|second| ended.is_some_and(|ended| second >= ended)),
        "deploy 2's answer came at turn {second:?}, while message {MESSAGE}, open under deploy 1, ran until turn \
         {ended:?}: a view not answered in time ({unanswered:?}) was read as nothing open"
    );
    Ok(())
}

#[test]
fn a_timed_out_view_does_not_end_a_drain_entry() -> Result<(), String> {
    holds_until_the_message_ends(Unanswered::AfterEntry)
}

#[test]
fn a_timed_out_view_of_every_actor_does_not_skip_the_drain() -> Result<(), String> {
    holds_until_the_message_ends(Unanswered::FirstRead)
}
