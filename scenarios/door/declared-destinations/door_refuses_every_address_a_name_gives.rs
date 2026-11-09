//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! A name may give any address, and several at once. Before anything is dialled the door reads every address a name
//! gives, wherever it comes in the list, in the seed's order, so one public address beside a private one does not get
//! a call through. Every range that is never a public destination is refused, whichever way it is written: this
//! network, a carrier's shared space, loopback, private, link-local, multicast and broadcast, and each of those inside
//! an IPv6 form. What lies just beside those ranges is public, and goes through.
use super::world::{Going, LOOKUP_HOST, Run, for_its_address, holds, some_of};
use crate::Ending;
use core::net::{IpAddr, Ipv4Addr};
use temper_egress::client::ConnectRefused;
use temper_egress::door::RefusedFor;

/// The public address a name gives beside each of these.
const PUBLIC: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 40));
/// Each is never reached, by the text of a name's answer.
const NEVER: [&str; 32] = [
    "0.0.0.1",
    "0.255.255.255",
    "10.0.0.1",
    "10.255.255.255",
    "100.64.0.1",
    "100.100.100.100",
    "100.127.255.255",
    "127.0.0.1",
    "127.255.255.254",
    "169.254.0.1",
    "169.254.169.254",
    "172.16.0.1",
    "172.31.255.255",
    "192.168.0.1",
    "224.0.0.1",
    "239.255.255.255",
    "255.255.255.255",
    "::",
    "::1",
    "fe80::1",
    "fc00::1",
    "fd12:3456::1",
    "ff02::1",
    "::ffff:10.0.0.1",
    "::ffff:127.0.0.1",
    "::ffff:100.64.0.1",
    "::ffff:169.254.169.254",
    "::7f00:1",
    "64:ff9b::a00:1",
    "64:ff9b::7f00:1",
    "2002:7f00:1::",
    "2002:a00:1::",
];
/// Just beside those ranges, so a door that refuses too much does not pass.
const REACHED: [&str; 6] = [
    "100.63.255.255",
    "100.128.0.1",
    "172.15.255.255",
    "172.32.0.1",
    "11.0.0.1",
    "2606:4700::1",
];

fn refused_for_its_address(run: &mut Run, addresses: Vec<IpAddr>, said: &str) -> Going<()> {
    run.outside.name(LOOKUP_HOST, vec![addresses]);
    let call = run.get("lookup", "x")?;
    let refused = call.refused().is_some_and(|refused| for_its_address(&refused.cause));
    holds(refused, || {
        format!("{said} had to be refused for its address, and was {}", call.said())
    })?;
    holds(call.heard.is_empty(), || {
        format!("{said} was heard, and it had to be refused")
    })
}

fn address(text: &str) -> IpAddr {
    text.parse().expect("an address here is one")
}

fn script(run: &mut Run) -> Going<()> {
    run.allow(PUBLIC);
    for text in some_of(&mut run.rng, &NEVER, NEVER.len()) {
        let never = address(text);
        refused_for_its_address(run, vec![never], &format!("a name that gives {text}"))?;
        refused_for_its_address(
            run,
            vec![PUBLIC, never],
            &format!("a name that gives a public address and then {text}"),
        )?;
        refused_for_its_address(
            run,
            vec![never, PUBLIC],
            &format!("a name that gives {text} and then a public address"),
        )?;
    }
    for text in REACHED {
        let beside = address(text);
        run.allow(beside);
        run.outside.name(LOOKUP_HOST, vec![vec![beside]]);
        let call = run.get("lookup", "x")?;
        holds(call.status() == Some(200), || {
            format!(
                "{text} is no private address, and a name that gives it was {}",
                call.said()
            )
        })?;
    }
    // A name that gives nothing reaches nothing, and says so.
    run.outside.name(LOOKUP_HOST, vec![vec![]]);
    let call = run.get("lookup", "x")?;
    let says_so = call
        .refused()
        .is_some_and(|refused| refused.cause == RefusedFor::Connect(ConnectRefused::NoAddress));
    holds(says_so, || format!("a name that gives no address was {}", call.said()))
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = script(&mut run);
    run.finish(went)
}
