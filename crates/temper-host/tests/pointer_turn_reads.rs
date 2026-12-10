//! A node's pointer turn reads its execution through the core's single queue, one round trip a read, and the asks it
//! hands over go out only once the turn's reads are done. On a production node (30 November, 20:01Z) Arni Ops' deploy swapped
//! while the node held about 14,500 of its actors: the turn after read what was open on each of them, one round trip an
//! actor, and every turn after read each drained actor again, so the turn never ended, no app's pointer was asked again,
//! and adoption stopped on the whole node.
//!
//! This drives the node's real turns (`PointerTurns`, through `FactsOf` and temperd's own rules over a node's reads)
//! over a node of its own that counts its round trips to the core: one for every actor's view (`views`, a `Msg::Look`)
//! and one for each actor's (`view_of`, a `Msg::LookAt`). App `a-` holds `N` actors, each with a message running; app
//! `b-` holds none. Both adopt deploy 1; then `a-` swaps to deploy 2, and `b-` is wanted at deploy 2 on the turn after.
//! It holds three things, at `N` = `SMALL` and `N` = `BIG`:
//! 1. `b-`'s ask goes out on the turn after `a-`'s swap, after at most one view of every actor, whatever `N` is.
//! 2. No turn reads an actor's view one by one: no turn looks at an older life's actors (S-EVOLVE-03's wait for an
//!    older life is one wait per node life).
//! 3. A turn's round trips to the core do not grow with `N`.
use std::cell::Cell;
use std::collections::BTreeMap;

use temper_host::pointers::{FactsOf, NodeWork, PointerTurns};
use temper_kernel::control::ControlReply;
use temperd_execution::core::{Stage, View};
use temperd_execution::facts::NodeReads;
use temperd_ownership::Process;
use temperd_ownership::store::{Operation, Response};

const SMALL: usize = 100;
/// About what a production node held of Arni Ops when it wedged was 14,500; this is enough to tell a count that grows with it.
const BIG: usize = 2_000;
/// Turns run after `a-`'s swap, with its actors' messages still running.
const TURNS_AFTER: u64 = 8;

/// A node holding `held` actors of `a-`, each with a message running, and an empty store.
struct Node {
    held: usize,
    now_ms: Cell<u64>,
    /// Round trips to the core: views of every actor, and views of one.
    looks: Cell<u64>,
    looks_at: Cell<u64>,
}

impl Node {
    fn actor(at: usize) -> String {
        format!("a-{at:06}")
    }

    fn view() -> View {
        View {
            stage: Stage::Ready,
            activation: None,
            mailbox: Vec::new(),
            running: Some(7),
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
            run_open: true,
            let_by_pace: false,
        }
    }

    fn round_trips(&self) -> u64 {
        self.looks.get().saturating_add(self.looks_at.get())
    }
}

impl NodeReads for Node {
    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }
    fn view_of(&self, actor: &str) -> Option<View> {
        self.looks_at.set(self.looks_at.get().saturating_add(1));
        let at = actor.strip_prefix("a-").and_then(|at| at.parse::<usize>().ok());
        at.is_some_and(|at| at < self.held).then(Self::view)
    }
    fn views(&self) -> Option<BTreeMap<String, View>> {
        self.looks.set(self.looks.get().saturating_add(1));
        Some((0..self.held).map(|at| (Self::actor(at), Self::view())).collect())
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

fn wants(board: &mut BTreeMap<Vec<u8>, Vec<u8>>, app: &str, position: u64) {
    board.insert(
        format!("wants:{app}@{position:016x}").into_bytes(),
        position.to_be_bytes().to_vec(),
    );
}

/// What one run with `a-` holding `held` actors showed.
#[derive(Debug)]
struct Seen {
    /// The turn `a-`'s swap to deploy 2 was heard, and the turn `b-`'s ask for deploy 2 went out.
    swapped_at: Option<u64>,
    b_asked_at: Option<u64>,
    /// Round trips to the core from the end of the swap's turn until `b-`'s ask went out.
    before_b_asked: Option<u64>,
    /// The most round trips, and the most views of one actor, any one turn made.
    most_round_trips: u64,
    most_looks_at: u64,
}

fn run(held: usize) -> Result<Seen, String> {
    let node = Node {
        held,
        now_ms: Cell::new(0),
        looks: Cell::new(0),
        looks_at: Cell::new(0),
    };
    let mut board: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    let mut wanted: BTreeMap<&str, u64> = BTreeMap::from([("a-", 1), ("b-", 1)]);
    for (app, position) in &wanted {
        wants(&mut board, app, *position);
    }
    let mut seen = Seen {
        swapped_at: None,
        b_asked_at: None,
        before_b_asked: None,
        most_round_trips: 0,
        most_looks_at: 0,
    };
    let mut turns = PointerTurns::default();
    let mut adopted: BTreeMap<String, u64> = BTreeMap::new();
    let mut swap_ended_at = 0_u64;
    for turn in 1..=40_u64 {
        if seen.swapped_at.is_some_and(|at| turn > at.saturating_add(TURNS_AFTER)) {
            break;
        }
        // Deploy 2 of `a-` once both have adopted deploy 1.
        if wanted.get("a-") == Some(&1) && adopted.len() == 2 {
            wanted.insert("a-", 2);
            wants(&mut board, "a-", 2);
        }
        let (round_trips, looks_at) = (node.round_trips(), node.looks_at.get());
        let rows: Vec<(Vec<u8>, Vec<u8>)> = board.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        turns
            .begin(&rows, &FactsOf(&node))
            .map_err(|error| format!("{error:?}"))?;
        while let Some(work) = turns.next_work() {
            match work {
                NodeWork::Ask { actor, .. } => {
                    let app = if actor.starts_with("a-") { "a-" } else { "b-" };
                    let position = wanted.get(app).copied().unwrap_or(1);
                    if app == "b-" && position == 2 && seen.b_asked_at.is_none() {
                        seen.b_asked_at = Some(turn);
                        seen.before_b_asked = Some(node.round_trips().saturating_sub(swap_ended_at));
                    }
                    let reply = ControlReply::Pointer {
                        bundle: String::from("bundle"),
                        position,
                    };
                    turns.heard(Some(reply.to_bytes().map_err(|error| format!("{error:?}"))?));
                }
                NodeWork::LoadToRead { .. } => {}
                NodeWork::Put { key, value } => {
                    if let Some(app) = key.strip_prefix(b"pointer:".as_slice()) {
                        let app = String::from_utf8_lossy(app).into_owned();
                        let position = wanted.get(app.as_str()).copied().unwrap_or(1);
                        if app == "a-" && position == 2 && seen.swapped_at.is_none() {
                            seen.swapped_at = Some(turn);
                            // `b-` is wanted at deploy 2 from the turn after the swap.
                            wanted.insert("b-", 2);
                            wants(&mut board, "b-", 2);
                        }
                        adopted.insert(app, position);
                    }
                    board.insert(key, value);
                }
                NodeWork::Remove { key } => {
                    board.remove(&key);
                }
            }
        }
        if seen.swapped_at == Some(turn) {
            swap_ended_at = node.round_trips();
        }
        let turn_round_trips = node.round_trips().saturating_sub(round_trips);
        let turn_looks_at = node.looks_at.get().saturating_sub(looks_at);
        seen.most_round_trips = seen.most_round_trips.max(turn_round_trips);
        seen.most_looks_at = seen.most_looks_at.max(turn_looks_at);
        let ms = node.now_ms.get().saturating_add(PointerTurns::every_ms());
        node.now_ms.set(ms.saturating_add(1_000));
    }
    Ok(seen)
}

#[test]
fn a_swap_of_one_app_holds_no_other_apps_ask_and_no_turn_reads_every_actor() -> Result<(), String> {
    let reads = 0_u64;
    let small = run(SMALL)?;
    let big = run(BIG)?;
    for (held, seen) in [(SMALL, &small), (BIG, &big)] {
        let (Some(swapped), Some(asked)) = (seen.swapped_at, seen.b_asked_at) else {
            return Err(format!("nothing tested with {held} actors held: {seen:?}"));
        };
        assert!(
            asked <= swapped.saturating_add(1)
                && seen
                    .before_b_asked
                    .is_some_and(|before| before <= reads.saturating_add(1)),
            "with {held} actors of a- held, b-'s ask went out at turn {asked}, a-'s swap was heard at turn {swapped}, \
             and {:?} round trips to the core came between them; one view of every actor and {reads} of one at most \
             may: {seen:?}",
            seen.before_b_asked
        );
        assert!(
            seen.most_looks_at <= reads,
            "with {held} actors of a- held, a turn read {} actors' views one by one, past {reads}: {seen:?}",
            seen.most_looks_at
        );
    }
    assert!(
        big.most_round_trips <= small.most_round_trips,
        "a turn's round trips to the core grew with the actors held: {} at {SMALL}, {} at {BIG}",
        small.most_round_trips,
        big.most_round_trips
    );
    Ok(())
}
