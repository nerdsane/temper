//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! An app's destination never reaches a loopback, link-local or private address, whichever way it is
//! written: what the name answers, as IPv4 or IPv6 or IPv4 inside IPv6, or the destination's own host, in
//! each form a resolver reads. Each address just outside those ranges goes through, so a door that only
//! refuses does not pass. Each refusal is the address's and comes before anything is dialled, which
//! `world.rs` checks on every transition.
use super::world::{Called, Going, LOOKUP_HOST, Run, WRITTEN_FORMS, for_its_address, holds, some_of};
use crate::Ending;
use core::net::IpAddr;
use temper_egress::door::RefusedFor;

/// What a name may answer, which the door must refuse.
const REFUSED: [&str; 26] = [
    "127.0.0.1",
    "127.255.255.254",
    "10.0.0.1",
    "10.255.255.254",
    "172.16.0.1",
    "172.31.255.254",
    "192.168.0.1",
    "192.168.255.254",
    "169.254.169.254",
    "169.254.0.1",
    "0.0.0.0",
    "::1",
    "::",
    "fe80::1",
    "febf::1",
    "fc00::1",
    "fd12:3456::1",
    "::ffff:127.0.0.1",
    "::ffff:10.0.0.1",
    "::ffff:172.16.0.1",
    "::ffff:192.168.0.1",
    "::ffff:169.254.169.254",
    "::ffff:0.0.0.0",
    "::127.0.0.1",
    "::10.0.0.1",
    "::169.254.169.254",
];
/// What a name may answer, just outside each range, which the door must go on to reach.
const PUBLIC: [&str; 13] = [
    "9.255.255.254",
    "11.0.0.1",
    "126.255.255.254",
    "128.0.0.1",
    "172.15.255.254",
    "172.32.0.1",
    "192.167.255.254",
    "192.169.0.1",
    "169.253.255.254",
    "169.255.0.1",
    "8.8.8.8",
    "::ffff:8.8.8.8",
    "2606:4700:4700::1111",
];
/// One name's two answers, public and then private, in either order: nothing private is dialled.
const MIXED: [(&str, &str); 2] = [("8.8.8.8", "127.0.0.1"), ("2606:4700:4700::1111", "169.254.169.254")];

#[derive(Clone, Copy)]
enum Case {
    Answers(&'static str),
    Host(&'static str, &'static str),
    Public(&'static str),
    Mixed(&'static str, &'static str),
}

fn address(text: &str) -> IpAddr {
    text.parse().expect("a scenario's address is an address")
}

fn try_lookup(run: &mut Run, answers: Vec<IpAddr>) -> Going<Called> {
    run.outside.name(LOOKUP_HOST, vec![answers]);
    run.get("lookup", "x")
}

fn one_case(run: &mut Run, case: Case) -> Going<()> {
    match case {
        Case::Answers(answer) => {
            let called = try_lookup(run, vec![address(answer)])?;
            let refused = called.refused().is_some_and(|refused| for_its_address(&refused.cause));
            holds(refused, || {
                format!(
                    "a name that answers {answer} had to be refused for its address, and was {}",
                    called.said()
                )
            })?;
            holds(called.refused().is_some_and(|refused| refused.hop == 0), || {
                format!(
                    "a name that answers {answer} was {} and not at its first hop",
                    called.said()
                )
            })
        }
        Case::Host(destination, host) => {
            let called = run.get(destination, "x")?;
            let refused = called.refused().is_some_and(|refused| {
                for_its_address(&refused.cause) || matches!(refused.cause, RefusedFor::NoParse(_))
            });
            holds(refused, || {
                format!(
                    "a destination whose host is {host} had to be refused, and was {}",
                    called.said()
                )
            })
        }
        Case::Public(answer) => {
            run.allow(address(answer));
            let called = try_lookup(run, vec![address(answer)])?;
            holds(called.status() == Some(200), || {
                format!(
                    "a name that answers {answer} is public and had to be reached, and was {}",
                    called.said()
                )
            })
        }
        Case::Mixed(public, private) => {
            run.allow(address(public));
            let mut answers = vec![address(public), address(private)];
            if run.rng.choose(2) == 0 {
                answers.reverse();
            }
            let called = try_lookup(run, answers)?;
            let refused = called.refused().is_some_and(|refused| for_its_address(&refused.cause));
            holds(refused || called.status() == Some(200), || {
                format!("a name that answers {public} and {private} was {}", called.said())
            })
        }
    }
}

fn scripted(run: &mut Run) -> Going<()> {
    let refused = some_of(&mut run.rng, &REFUSED, 8).into_iter().map(Case::Answers);
    let mut cases: Vec<Case> = refused.collect();
    let hosts = some_of(&mut run.rng, &WRITTEN_FORMS, 4).into_iter();
    cases.extend(hosts.map(|(destination, host)| Case::Host(destination, host)));
    cases.extend(some_of(&mut run.rng, &PUBLIC, 3).into_iter().map(Case::Public));
    cases.extend(
        some_of(&mut run.rng, &MIXED, 1)
            .into_iter()
            .map(|(one, other)| Case::Mixed(one, other)),
    );
    for case in some_of(&mut run.rng, &cases, cases.len()) {
        one_case(run, case)?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = scripted(&mut run);
    run.finish(went)
}
