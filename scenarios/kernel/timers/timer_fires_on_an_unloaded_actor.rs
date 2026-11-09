//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A sleeping actor still fires (L2-050). Each of three nodes holds a ticket with a timer armed, the tickets go
//! idle and unload, the clock goes past T and no request comes, and each must fire, whichever node the scanner
//! runs on. Only then does a request come: it wakes the ticket, as a read did not wake a v1 app, and finds its
//! one fire in the log.
use super::tickets::{
    EXPIRY_MS, IDLE_MS, NODES, Tickets, WATCHED_MS, Watching, fired_once, log_when_asked, moved, scripted, stopped,
};
use crate::Ending;
use temper_sim::{Failure, Options, Sim};

const TICKETS: [(u64, &str); 3] = [(1, "t1"), (2, "t2"), (3, "t3")];

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    for (node, ticket) in TICKETS {
        moved(sim, checks, seed, (node, ticket), "Hold")?;
    }
    sim.pass(4 * IDLE_MS, &NODES, checks)?;
    let armed_for = sim.world().elapsed_ms();
    for (_, ticket) in TICKETS {
        if !checks.unloaded.contains(ticket) {
            return Err(stopped(
                sim,
                seed,
                format!("{ticket} never unloaded before its timer was due: nothing tested"),
            ));
        }
    }
    sim.pass(WATCHED_MS, &NODES, checks)?;
    for (_, ticket) in TICKETS {
        if !checks.first_fire_ms.contains_key(ticket) {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{ticket} unloaded with a timer due {EXPIRY_MS} ms after it was armed, and {} ms after {armed_for} ms, with no request, it had not fired",
                    sim.world().elapsed_ms() - armed_for
                ),
            ));
        }
    }
    for (_, ticket) in TICKETS {
        let log = log_when_asked(sim, checks, seed, ticket)?;
        fired_once(sim, seed, ticket, &log)?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    scripted(seed, options, Watching::default(), script)
}
