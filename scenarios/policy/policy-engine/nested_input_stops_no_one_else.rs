//! covers = ["S-AUTH-11"]
//! route = "dst"
//!
//! L2-153: a nested input once aborted the process every tenant shared. Here over-deep requests go to one account
//! among plain moves of others. Each ends as an engine error, and each node then still answers the others' moves.
//! Under the seed's faults both go on and are judged the same. A deep request that takes a process down ends the
//! run there, whichever seed it is.
use super::judge::{Ends, FromList, Judge, ask, shuffled};
use super::ledger::{INGEST_DEEPEST, INGEST_OVER, LedgerApp, PEEK, SMALL, UNDER_THE_LINE, open, plain, with_nesting};
use crate::Ending;
use crate::workload::ending;
use temper_sim::{Failure, Options, Schedule, Sim};

const OTHERS: [&str; 2] = ["other-0", "other-1"];
/// Enough asks of one account that each node calls it.
const CALLS_TO_REACH_EVERY_NODE: usize = 3;

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "nested_input_stops_no_one_else");
    let deep = [
        with_nesting(INGEST_OVER, SMALL, Ends::EngineError),
        with_nesting(INGEST_DEEPEST, SMALL, Ends::EngineError),
    ];
    let others = OTHERS.map(|other| plain(PEEK, other, Ends::Applied));
    let moves: Vec<_> = deep.iter().chain(&others).cloned().collect();
    let walk = shuffled(moves.clone(), &mut rng);
    let mut judge = Judge::new(FromList(moves));
    let mut sim = match Sim::<LedgerApp>::start(seed, Options::default(), &mut judge) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let script = |sim: &mut Sim<LedgerApp>, judge: &mut Judge<FromList>| -> Result<(), Failure> {
        ask(sim, judge, seed, &open(SMALL, UNDER_THE_LINE))?;
        for other in OTHERS {
            ask(sim, judge, seed, &open(other, UNDER_THE_LINE))?;
        }
        for asked in &walk {
            ask(sim, judge, seed, asked)?;
        }
        for other in &others {
            for _ in 0..CALLS_TO_REACH_EVERY_NODE {
                ask(sim, judge, seed, other)?;
            }
        }
        sim.run(judge)
    };
    let went = script(&mut sim, &mut judge);
    ending(&sim, went.err(), Ok(()))
}
