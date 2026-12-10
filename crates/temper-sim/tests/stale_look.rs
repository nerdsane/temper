//! A turn never waits on its node's execution: it asks a look at every actor (`views_answered`) and reads the answer
//! on a later turn. A look asked before a pointer's row moved says nothing of work begun after it, under the old row,
//! so its answer must not end a drain or let a barrier pass (S-EVOLVE-03): only a look asked on a turn after the row
//! moved counts.
//!
//! This drives the node's real turns (`PointerTurns`, through `FactsOf` and temperd's own rules over a node's reads)
//! over a node of its own: one app, `a-`, whose actor `a-000001` runs message `X` under deploy 1. The app moves to
//! deploy 2 and then 3. `X` ends before the look the drain reads is asked; `H` begins after that look is asked and
//! before deploy 3's row moves, so the look's answer, taken when it was asked, shows the actor idle. The barrier for
//! deploy 3 must not pass while `H` runs, and must pass once it ends. `H` shows from just before the Put is applied, the
//! latest an actor can read the old row: the core shows a run from the step that starts it, before its handler reads
//! the row (`temperd_execution::core`, `temper_host`'s `handle`), and until its commit is confirmed. The execution answers each look `answer_after`
//! turns after it was asked, with what it held when asked, the earliest a production execution can take it, and a turn
//! that reads the execution any other way fails the test.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use temper_host::pointers::{FactsOf, NodeWork, PointerTurns};
use temper_kernel::control::ControlReply;
use temperd_execution::core::{Stage, View};
use temperd_execution::facts::{Looked, NodeReads};
use temperd_ownership::Process;
use temperd_ownership::store::{Operation, Response};

const APP: &str = "a-";
const ACTOR: &str = "a-000001";
/// The message running under deploy 1, which ends before the look is asked.
const X: u64 = 7;
/// The message that begins after the look is asked and before deploy 3's row moves.
const H: u64 = 9;
/// Turns `H` runs on after deploy 3's row moved.
const H_RUNS_ON: u64 = 6;
/// Turns run after `H` ends, for the barrier to pass.
const TURNS_AFTER: u64 = 10;

/// The look out now: its number, the turn it was asked on, and what the execution held then.
struct Out {
    issued: u64,
    asked_on: u64,
    views: BTreeMap<String, View>,
}

/// A node holding one actor, with an empty store: no older life to settle.
struct Node {
    now_ms: Cell<u64>,
    turn: Cell<u64>,
    running: Cell<Option<u64>>,
    answer_after: u64,
    issued: Cell<u64>,
    out: RefCell<Option<Out>>,
    /// Reads of the execution that wait, which no turn may make.
    waited: Cell<u64>,
}

impl Node {
    fn views_now(&self) -> BTreeMap<String, View> {
        let running = self.running.get();
        let view = View {
            stage: Stage::Ready,
            activation: None,
            mailbox: Vec::new(),
            running,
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
            run_open: running.is_some(),
            let_by_pace: false,
        };
        BTreeMap::from([(String::from(ACTOR), view)])
    }
}

impl NodeReads for Node {
    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }
    fn view_of(&self, actor: &str) -> Option<View> {
        self.waited.set(self.waited.get().saturating_add(1));
        self.views_now().remove(actor)
    }
    fn views(&self) -> Option<BTreeMap<String, View>> {
        self.waited.set(self.waited.get().saturating_add(1));
        Some(self.views_now())
    }
    fn views_answered(&self, issued_after: u64) -> Looked {
        let mut out = self.out.borrow_mut();
        if let Some(look) = out.take_if(|look| look.issued > issued_after) {
            let issued = look.issued;
            if self.turn.get() >= look.asked_on.saturating_add(self.answer_after) {
                return Looked {
                    issued,
                    views: Some(look.views),
                };
            }
            *out = Some(look);
            return Looked { issued, views: None };
        }
        let issued = self.issued.get().max(issued_after).saturating_add(1);
        self.issued.set(issued);
        *out = Some(Out {
            issued,
            asked_on: self.turn.get(),
            views: self.views_now(),
        });
        Looked { issued, views: None }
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
    board.insert(format!("counts:{APP}").into_bytes(), Vec::new());
}

/// What a run saw: the turn each deploy's barrier passed, the turns deploy 3's row moved and `H` ended, and the waiting
/// reads of the execution.
#[derive(Debug, Default)]
struct Run {
    barriers: BTreeMap<u64, u64>,
    moved_to_3: Option<u64>,
    h_ended: Option<u64>,
    waited: u64,
}

fn run(answer_after: u64) -> Result<Run, String> {
    let node = Node {
        now_ms: Cell::new(0),
        turn: Cell::new(0),
        running: Cell::new(Some(X)),
        answer_after,
        issued: Cell::new(0),
        out: RefCell::new(None),
        waited: Cell::new(0),
    };
    let mut board: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    wants(&mut board, 1);
    let mut position = 1;
    let mut turns = PointerTurns::default();
    let mut seen = Run::default();
    let mut moved_to_2 = None::<u64>;
    for turn in 1..=300_u64 {
        if seen
            .h_ended
            .is_some_and(|ended| turn > ended.saturating_add(TURNS_AFTER))
        {
            break;
        }
        node.turn.set(turn);
        // X ends on the turn after deploy 2's row moved, before the drain asks its look.
        if moved_to_2.is_some_and(|moved| turn > moved) && node.running.get() == Some(X) {
            node.running.set(None);
        }
        if seen.h_ended.is_none()
            && seen
                .moved_to_3
                .is_some_and(|moved| turn > moved.saturating_add(H_RUNS_ON))
        {
            node.running.set(None);
            seen.h_ended = Some(turn);
        }
        let rows: Vec<(Vec<u8>, Vec<u8>)> = board.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        turns
            .begin(&rows, &FactsOf(&node))
            .map_err(|error| format!("{error:?}"))?;
        while let Some(work) = turns.next_work() {
            match work {
                NodeWork::Ask { .. } => {
                    turns.heard(Some(reply(position)?));
                    // Deploy 3 once deploy 2 is answered: its row moves while the drain's look is out.
                    if position == 2 {
                        position = 3;
                        wants(&mut board, 3);
                    }
                }
                NodeWork::LoadToRead { .. } => {}
                NodeWork::Put { key, value } => {
                    if key == format!("pointer:{APP}").into_bytes()
                        && let Ok(ControlReply::Pointer { position: moved, .. }) = ControlReply::from_bytes(&value)
                    {
                        if moved == 2 {
                            moved_to_2.get_or_insert(turn);
                        }
                        if moved == 3 && seen.moved_to_3.is_none() {
                            // H begins after the look was asked, under deploy 2's row, before this Put moves it.
                            node.running.set(Some(H));
                            seen.moved_to_3 = Some(turn);
                        }
                    }
                    if key == format!("barrier:{APP}").into_bytes() {
                        let at = value.as_slice().try_into().map(u64::from_be_bytes).ok();
                        seen.barriers.entry(at.unwrap_or_default()).or_insert(turn);
                    }
                    board.insert(key, value);
                }
                NodeWork::Remove { key } => {
                    board.remove(&key);
                }
            }
        }
        // Deploy 2 once deploy 1's barrier has passed.
        if position == 1 && seen.barriers.contains_key(&1) {
            position = 2;
            wants(&mut board, 2);
        }
        let ms = node.now_ms.get().saturating_add(PointerTurns::every_ms());
        node.now_ms.set(ms.saturating_add(1_000));
    }
    seen.waited = node.waited.get();
    Ok(seen)
}

#[test]
fn a_look_asked_before_the_row_moved_passes_no_barrier() -> Result<(), String> {
    for answer_after in 1..=3 {
        let seen = run(answer_after)?;
        assert!(
            seen.barriers.contains_key(&1) && seen.moved_to_3.is_some() && seen.h_ended.is_some(),
            "nothing tested (answered {answer_after} turns after asked): {seen:?}"
        );
        let third = seen.barriers.get(&3).copied();
        assert!(
            third.is_some_and(|third| seen.h_ended.is_some_and(|ended| third >= ended)),
            "deploy 3's barrier passed at turn {third:?} while H, begun under deploy 2 after the look was asked, ran \
             until turn {:?} (answered {answer_after} turns after asked): a look asked before the row moved was read \
             as nothing open. {seen:?}",
            seen.h_ended
        );
        assert_eq!(
            seen.waited, 0,
            "a turn waited on the execution (answered {answer_after} turns after asked): {seen:?}"
        );
    }
    Ok(())
}
