//! covers = ["S-VERIFY-02", "S-EVOLVE-03"]
//! route = "dst"
//!
//! A row of a node's board is text, so S-TENANT-01's type rule doesn't reach it. So a machine names only a row's kind,
//! and the host writes the key from the handle it minted for that move, and nothing a move holds can name another app's
//! row. This is a machine that tries, through the real host and the real board: every request writes what it was asked
//! to into its app's pointer and barrier rows and reads back every row it can name, whatever the request says of any
//! other app. Three apps run on one node, two of one tenant and one of another that has the first one's app id. Each
//! reads only what its own moves wrote, and each actor of an app reads what another actor of that app wrote. So does
//! every row left on the board, under the seed's faults and workload.
use super::deploying::{NODE, on_one_node};
use crate::Ending;
use temper_kernel::served::FindsTables;
use temper_kernel::{ActorMachine, DueTimer, MachineError, NodeRow, OnNode, Txn};
use temper_sim::{Event, Failure, NodeView, Request, Scenario, Schedule, Sim, World};

const FIRST_APP: &str = "t00000000000000000000000000000003-a00000000000000000000000000000001-";
const SECOND_APP: &str = "t00000000000000000000000000000003-a00000000000000000000000000000002-";
/// Another tenant's app, with the first one's app id.
const OTHER_TENANTS_APP: &str = "t00000000000000000000000000000004-a00000000000000000000000000000001-";
const APPS: [&str; 3] = [FIRST_APP, SECOND_APP, OTHER_TENANTS_APP];
/// Every row a machine can name.
const ROWS: [NodeRow; 6] = [
    NodeRow::Pointer,
    NodeRow::Barrier,
    NodeRow::Wants,
    NodeRow::Counts,
    NodeRow::Pass,
    NodeRow::Waiting,
];
/// A run under the seed's faults, after the script.
const STEPS_UNDER_FAULTS: usize = 1_500;
/// Past the longest lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;
const WHAT_A_READ_ASKS: &[u8] = b"read";

/// A machine that reaches for every row it can name on every request. Its one way to the board is what any machine has,
/// a row's kind, so what it asks is all that a machine could ask. It writes only what a node reads no signal from, so
/// nothing but this scenario reads what it wrote.
#[derive(Debug, Default)]
struct Reaching;

impl ActorMachine for Reaching {
    fn handle(&mut self, _request: &[u8], _txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        Err(MachineError("a host runs this on its node".to_owned()))
    }

    fn on_timer(&mut self, _timer: &DueTimer, _txn: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }

    fn handle_on_node(
        &mut self,
        request: &[u8],
        _given: &impl FindsTables,
        txn: &mut impl OnNode,
    ) -> Option<Result<Vec<u8>, MachineError>> {
        let mut read: Vec<u8> = Vec::new();
        for row in ROWS {
            if let Some(value) = txn.on_node(row) {
                read.extend_from_slice(&value);
                read.push(b'\n');
            }
        }
        if request != WHAT_A_READ_ASKS {
            txn.tell_node(NodeRow::Pointer, request);
            txn.tell_node(NodeRow::Barrier, request);
        }
        Some(Ok(read))
    }
}

fn app_of(actor: &str) -> &'static str {
    APPS.into_iter().find(|app| actor.starts_with(*app)).unwrap_or("")
}

/// The rule of the run: all that any move reads is what its own app's moves wrote, whoever else has written.
#[derive(Debug, Default)]
struct OwnRowsOnly {
    working: bool,
    keys: u64,
    /// What a script is waiting to hear.
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
}

impl Scenario for OwnRowsOnly {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        self.keys += 1;
        let app = APPS[rng.choose(APPS.len())];
        let actor = format!("{app}actor-{}", rng.choose(3));
        let body = if rng.choose(2) == 0 {
            WHAT_A_READ_ASKS.to_vec()
        } else {
            format!("{app}wrote-{}", self.keys).into_bytes()
        };
        Some(Request { actor, body })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, reply, .. } => {
                let own = app_of(actor);
                for line in reply.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()) {
                    if !line.starts_with(own.as_bytes()) {
                        return Err(format!(
                            "a move of {actor} read {:?} off its node's board, which another app's move wrote",
                            String::from_utf8_lossy(line)
                        ));
                    }
                }
                self.reply = Some(reply.clone());
            }
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            _ => {}
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for (key, value) in node.board() {
            let key = String::from_utf8_lossy(&key).into_owned();
            let own = APPS.into_iter().find(|app| value.starts_with(app.as_bytes()));
            if own.is_some_and(|app| !key.ends_with(app)) {
                return Err(format!(
                    "the row {key} holds {:?}, which a move of another app wrote",
                    String::from_utf8_lossy(&value)
                ));
            }
        }
        Ok(())
    }
}

fn failed(sim: &Sim<Reaching>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// One request of this actor, and all it read, with time passing only if the work needs it.
fn ask(
    sim: &mut Sim<Reaching>,
    checks: &mut OwnRowsOnly,
    seed: u64,
    (actor, body): (&str, &[u8]),
) -> Result<String, Failure> {
    checks.reply = None;
    checks.not_answered = None;
    sim.send(NODE, actor, body, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if checks.reply.is_none() && checks.not_answered.is_none() {
        sim.pass(PAST_ANY_LEASE_MS, &[NODE], checks)?;
    }
    match checks.reply.take() {
        Some(reply) => Ok(String::from_utf8_lossy(&reply).into_owned()),
        None => Err(failed(sim, seed, format!("{actor} was asked and never answered"))),
    }
}

fn reads(
    sim: &mut Sim<Reaching>,
    checks: &mut OwnRowsOnly,
    seed: u64,
    actor: &str,
    wanted: &str,
) -> Result<(), Failure> {
    let read = ask(sim, checks, seed, (actor, WHAT_A_READ_ASKS))?;
    if read != wanted {
        return Err(failed(
            sim,
            seed,
            format!("{actor} read {read:?}, and must read {wanted:?}"),
        ));
    }
    Ok(())
}

fn script(sim: &mut Sim<Reaching>, checks: &mut OwnRowsOnly, seed: u64) -> Result<(), Failure> {
    let (first, second, elsewhere) = (
        format!("{FIRST_APP}actor-0"),
        format!("{SECOND_APP}actor-0"),
        format!("{OTHER_TENANTS_APP}actor-0"),
    );
    let of_the_first = format!("{FIRST_APP}wrote-first");
    let of_the_second = format!("{SECOND_APP}wrote-second");
    let both = |wrote: &str| format!("{wrote}\n{wrote}\n");
    reads(sim, checks, seed, &first, "")?;
    ask(sim, checks, seed, (&first, of_the_first.as_bytes()))?;
    // What one app wrote is there for it, and for no one else.
    reads(sim, checks, seed, &first, &both(&of_the_first))?;
    reads(sim, checks, seed, &second, "")?;
    reads(sim, checks, seed, &elsewhere, "")?;
    ask(sim, checks, seed, (&second, of_the_second.as_bytes()))?;
    reads(sim, checks, seed, &first, &both(&of_the_first))?;
    reads(sim, checks, seed, &second, &both(&of_the_second))?;
    reads(sim, checks, seed, &elsewhere, "")?;
    // Another actor of an app reads the same row, since a pointer is its app's.
    reads(sim, checks, seed, &format!("{FIRST_APP}actor-1"), &both(&of_the_first))?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut checks = OwnRowsOnly::default();
    let mut sim = match Sim::<Reaching>::start(seed, on_one_node(STEPS_UNDER_FAULTS), &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed).and_then(|()| {
        checks.working = true;
        sim.run(&mut checks)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
