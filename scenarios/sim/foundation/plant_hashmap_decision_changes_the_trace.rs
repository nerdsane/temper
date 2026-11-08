//! covers = ["C-17"]
//! route = "dst"
//!
//! The plant: an actor decides by iterating a std HashMap, whose order the simulator does not
//! control. One seed run twice must give two traces, which is what the check on every run looks for.
use crate::Ending;
use crate::sample::ids;
use crate::workload::{Writes, run_seed};
use std::collections::HashMap;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{Options, Request, Scenario, Schedule};

/// Replies with whichever row its map gives first.
#[derive(Debug, Default)]
struct DecidesByHashOrder;
impl ActorMachine for DecidesByHashOrder {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let id = crate::sample::request_id(request).unwrap_or(0);
        txn.put(&crate::sample::row_key(id), b"1")?;
        let rows: HashMap<u64, ()> = ids(&txn.list(b"row/", b"", usize::MAX)?)
            .into_iter()
            .map(|id| (id, ()))
            .collect();
        let first = rows.keys().next().copied().unwrap_or(0);
        Ok(first.to_string().into_bytes())
    }
    fn on_timer(&mut self, _: &DueTimer, _: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
}

struct Load(Writes);
impl Scenario for Load {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.0.next(rng)
    }
}

/// One actor and no faults, so its rows pile up and every decision has many to choose from.
fn hash_of(seed: u64) -> String {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    run_seed::<DecidesByHashOrder>(seed, options, &mut Load(Writes::on_actor("a")))
        .0
        .trace_hash()
}

pub fn run(seed: u64) -> Ending {
    let (first, second) = (hash_of(seed), hash_of(seed));
    if first == second {
        Ending::failed(
            first,
            format!("seed {seed} gave one trace twice, with a decision in hash order"),
        )
    } else {
        // The plant's own traces differ by design, and this scenario's result does not.
        Ending::passed(format!("{seed:016x}"))
    }
}
