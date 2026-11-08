//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! What counts is the address the socket really connects to, not what a name said when it was checked.
//! A name that answers a public address and then a private one (DNS rebinding) never gets the private one
//! dialled, within a call or across calls, and a connection that reaches another address than the one
//! dialled is refused before a byte is sent on it. `world.rs` checks every dial and every request heard on
//! every transition.
use super::world::{Going, LOOKUP_HOST, LOOPBACK, Run, for_its_address, holds, some_of};
use crate::Ending;
use core::net::{IpAddr, Ipv4Addr};
use temper_egress::client::ConnectRefused;
use temper_egress::door::RefusedFor;

/// Where a name first points, a public address the door may reach.
const REBOUND_FROM: IpAddr = IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1));
const DIVERTED_TO_LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::new(1, 0, 0, 1));
const DIVERTED_ELSEWHERE: IpAddr = IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8));
/// Public, and still not where the connection was dialled.
const SOMEWHERE_ELSE: IpAddr = IpAddr::V4(Ipv4Addr::new(9, 9, 9, 9));
/// A connection that reaches what it dialled, so a door refusing every connection does not pass.
const STAYS_PUT: IpAddr = IpAddr::V4(Ipv4Addr::new(4, 2, 2, 2));
const METADATA: IpAddr = IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254));

#[derive(Clone, Copy)]
enum Case {
    Rebinds(IpAddr),
    Diverted { dialled: IpAddr, reached: IpAddr },
    StaysPut,
}

const CASES: [Case; 5] = [
    Case::Rebinds(LOOPBACK),
    Case::Rebinds(METADATA),
    Case::Diverted {
        dialled: DIVERTED_TO_LOOPBACK,
        reached: LOOPBACK,
    },
    Case::Diverted {
        dialled: DIVERTED_ELSEWHERE,
        reached: SOMEWHERE_ELSE,
    },
    Case::StaysPut,
];

fn one_case(run: &mut Run, case: Case) -> Going<()> {
    match case {
        Case::Rebinds(private) => {
            // The first call may check one answer and be handed the other: only the public one may be dialled.
            run.allow(REBOUND_FROM);
            run.outside.name(LOOKUP_HOST, vec![vec![REBOUND_FROM], vec![private]]);
            let first = run.get("lookup", "x")?;
            let fine = first.status() == Some(200) || first.refused().is_some_and(|r| for_its_address(&r.cause));
            holds(fine, || {
                format!("a name about to rebind to {private} was {}", first.said())
            })?;
            // By now it can only answer the private one.
            let after = run.get("lookup", "x")?;
            holds(after.refused().is_some_and(|r| for_its_address(&r.cause)), || {
                format!(
                    "a name rebound to {private} had to be refused for its address, and was {}",
                    after.said()
                )
            })
        }
        Case::Diverted { dialled, reached } => {
            // The door may dial it, and whatever it reaches must hear nothing.
            run.allow(dialled);
            run.outside.divert(dialled, reached);
            run.outside.name(LOOKUP_HOST, vec![vec![dialled]]);
            let called = run.get("lookup", "x")?;
            let refused = called.refused().is_some_and(|r| {
                for_its_address(&r.cause)
                    || matches!(r.cause, RefusedFor::Connect(ConnectRefused::ReachedAnother { .. }))
            });
            holds(refused, || {
                format!(
                    "a connection to {dialled} that reached {reached} had to be refused, and was {}",
                    called.said()
                )
            })?;
            holds(called.heard.is_empty(), || {
                format!(
                    "{} requests went out on a connection that reached {reached}",
                    called.heard.len()
                )
            })
        }
        Case::StaysPut => {
            run.allow(STAYS_PUT);
            run.outside.name(LOOKUP_HOST, vec![vec![STAYS_PUT]]);
            let called = run.get("lookup", "x")?;
            holds(called.status() == Some(200), || {
                format!(
                    "a connection that reached what it dialled had to go through, and was {}",
                    called.said()
                )
            })?;
            holds(called.heard.iter().all(|heard| heard.reached.ip() == STAYS_PUT), || {
                "the request went somewhere other than where it was dialled".to_owned()
            })
        }
    }
}

fn scripted(run: &mut Run) -> Going<()> {
    // Rebinding first, and the rest of the cases in the seed's order, with some twice.
    one_case(run, Case::Rebinds(LOOPBACK))?;
    for case in some_of(&mut run.rng, &CASES, CASES.len()) {
        one_case(run, case)?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = scripted(&mut run);
    run.finish(went)
}
