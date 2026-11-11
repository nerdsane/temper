//! covers = ["S-COMMIT-03", "S-LOG-02"]
//! route = "dst"
//!
//! Many clients over many orders, on the real machine, each asking one thing at a time through the seed's faults,
//! recovery included, and asking again under the same key when an answer is lost. Every kind of fault a run takes
//! stays on, at its usual weight: only more of the work comes between two of them. On every transition, inside each
//! node: every commit a caller was told of is where it was told, in every later restore and every view of its log; no
//! key is in a log twice; and a repeat is told its first receipt, and is not told again that it applied, whichever
//! attempt got there first. When the faults end, asks from across the run are made once more and are answered the same
//! way, and each order is asked for its real log, since a view can hold a tail lost with its node, and that log holds
//! every receipt where it was told.
//!
//! The floor is at the bottom. A run that answers too few of them, or crashes too few nodes in recovery, tested less
//! than this says, and so fails.
use super::orders::{Orders, body_of, move_of};
use crate::Ending;
use crate::heavy::{BUCKET_CEILING, Promises, RunShape, Shown, floor, look};
use temper_kernel::commit::{MoveReply, MoveRequest};
use temper_sim::clients::{Asks, Clients, Shape};
use temper_sim::{Failure, Options, Request, Schedule, Sim};

const ORDERS: usize = 16;
const CLIENTS: usize = 16;
const STEPS: usize = 28_000;
/// How many ordinary moves come between two draws for a fault. A request takes about 17 transitions with no fault at
/// all, and as it is a node dies about every 90.
const WORK_BETWEEN_FAULTS: usize = 7;
/// How many asks are made once more when the faults have ended.
const ASKS_AGAIN: usize = 128;

/// What a look must reach per run. A seed below one takes another seed, and a real fall fails. These don't move to fit a
/// seed: when a look falls short, the workload does more, or something is wrong.
const ANSWERED: u64 = 190;
const RECEIPTS: u64 = 170;
const REPLAYED: u64 = 145;
const KILLED_IN_RECOVERY: u64 = 11;
const RESTORES_CHECKED: u64 = 115;

#[derive(Clone, Copy, Debug)]
enum Status {
    Absent,
    Open,
    Waiting,
}

/// A client's guess at what will commit, from what the last answers said of each order.
#[derive(Debug)]
struct OrderMoves {
    status: [Status; ORDERS],
}

fn order(at: usize) -> String {
    format!("load-{at}")
}

impl Asks for OrderMoves {
    fn next(&mut self, _client: usize, key: &str, rng: &mut Schedule) -> Option<Request> {
        let at = rng.choose(ORDERS);
        let some: &[&str] = match self.status[at] {
            Status::Absent => &["Open", "Wait"],
            Status::Open => &[
                "Touch",
                "Touch",
                "Touch",
                "Hold",
                "AddLines",
                "FinishLine",
                "Everything",
            ],
            Status::Waiting => &["Touch", "Touch", "Checked", "Remind", "Quiet", "Release"],
        };
        let order = order(at);
        Some(Request {
            actor: order.clone(),
            body: body_of(&move_of(some[rng.choose(some.len())], &order, key)),
        })
    }
    fn settled(&mut self, _client: usize, asked: &Request, reply: &[u8]) {
        let (Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. }), Ok(request)) =
            (MoveReply::from_bytes(reply), MoveRequest::from_bytes(&asked.body))
        else {
            return;
        };
        let at = (0..ORDERS).find(|at| order(*at) == asked.actor);
        if let Some(at) = at {
            self.status[at] = match (request.action.as_str(), self.status[at]) {
                ("Open" | "Release", _) => Status::Open,
                ("Wait" | "Hold" | "Everything", _) => Status::Waiting,
                (_, status) => status,
            };
        }
    }
}

fn load() -> (RunShape, OrderMoves) {
    let run = RunShape {
        options: Options {
            steps: STEPS,
            work_between_faults: WORK_BETWEEN_FAULTS,
            bucket_ceiling: BUCKET_CEILING,
            ..Options::default()
        },
        clients: Shape {
            clients: CLIENTS,
            asks: u64::MAX,
            patience_ms: 5_000,
            first_wait_ms: 50,
            most_wait_ms: 2_000,
        },
        asks_again: ASKS_AGAIN,
    };
    let moves = OrderMoves {
        status: [Status::Absent; ORDERS],
    };
    (run, moves)
}

fn nothing_more(_: u64, _: &mut Sim<Orders>, _: &mut Clients<OrderMoves, Promises<()>>) -> Result<(), Failure> {
    Ok(())
}

fn enough(shown: &Shown) -> Result<(), String> {
    floor("callers were answered", shown.answered, shown.runs, ANSWERED)?;
    floor("a caller was told of a commit", shown.receipts, shown.runs, RECEIPTS)?;
    floor(
        "a repeat got its first receipt",
        shown.repeats_replayed,
        shown.runs,
        REPLAYED,
    )?;
    floor(
        "a node died in its own recovery",
        shown.killed_in_recovery,
        shown.runs,
        KILLED_IN_RECOVERY,
    )?;
    floor(
        "a restore had a receipt to hold",
        shown.restores_checked,
        shown.runs,
        RESTORES_CHECKED,
    )
}

pub fn run(seed: u64) -> Ending {
    look::<Orders, _, ()>(seed, load, nothing_more, enough)
}
