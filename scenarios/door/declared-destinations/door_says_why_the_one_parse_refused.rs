//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! The one parse refuses a `Location` for what it holds, and its refusal says which: credentials before a host, a byte
//! no URL carries, a fragment, a scheme that is neither of the two, a host in no one written form, a port no socket
//! has. So a hop that writes a host another way goes no further than the parse, on whichever hop it comes, and the next
//! move hears why. Its own far side heard the hop before it and nothing after.
use super::world::{API_ADDRESS, Going, Run, holds, some_of};
use crate::Ending;
use temper_egress::client::ParseRefused;
use temper_egress::door::RefusedFor;
use temper_sim::outside::Answer;

const REFUSALS: [(&str, ParseRefused); 14] = [
    (
        "http://api.declared.example@evil.example/v1/x",
        ParseRefused::Credentials,
    ),
    (
        "http://api.declared.example:80@evil.example/v1/x",
        ParseRefused::Credentials,
    ),
    (
        "http://user:secret@api.declared.example/v1/x",
        ParseRefused::Credentials,
    ),
    ("http://evil.example\\@api.declared.example/v1/x", ParseRefused::Byte),
    ("http://api.declared.example/v1/ x", ParseRefused::Byte),
    ("http://api.declared.example/v1/x#y", ParseRefused::Fragment),
    ("ftp://api.declared.example/v1/x", ParseRefused::Scheme),
    ("gopher://api.declared.example/v1/x", ParseRefused::Scheme),
    ("http://api..declared.example/v1/x", ParseRefused::Host),
    ("http://-api.declared.example/v1/x", ParseRefused::Host),
    ("http://2130706433/v1/x", ParseRefused::Host),
    ("http://api.declared.example:0/v1/x", ParseRefused::Port),
    ("http://api.declared.example:65536/v1/x", ParseRefused::Port),
    ("http://api.declared.example:eighty/v1/x", ParseRefused::Port),
];

fn script(run: &mut Run) -> Going<()> {
    for (location, why) in some_of(&mut run.rng, &REFUSALS, REFUSALS.len()) {
        run.outside
            .answer(API_ADDRESS, "/v1/start", Answer::redirect(307, location));
        let call = run.get("api", "start")?;
        let right = call
            .refused()
            .is_some_and(|refused| refused.hop == 1 && refused.cause == RefusedFor::NoParse(why));
        holds(right, || {
            format!("{location} had to be refused for {why:?}, and was {}", call.said())
        })?;
        holds(call.heard.len() == 1, || {
            format!("{location}: {} requests were heard", call.heard.len())
        })?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = script(&mut run);
    run.finish(went)
}
