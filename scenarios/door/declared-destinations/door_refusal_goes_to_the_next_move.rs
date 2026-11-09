//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! A refusal is data. Each cause goes to the next transition as a typed outcome that says which cause it
//! was and on which hop, on the path the effect declared, and commits on the actor under the seed's faults,
//! a refusal on a redirect hop included, a redirect to this cluster's own API and one too many, so a refused
//! call ends in a journaled move rather than in an error nobody hears. Inside one run of several calls, as
//! a calling module makes, a refused call's reply is that call's alone and the run goes on (v1 failed a
//! whole WASM run on one refusal). The module host isn't here yet, so the run is the door's one call
//! function called in turn: a module's own run waits for S-MODULE-11's scenarios.
use super::world::{
    API_ADDRESS, EVIL_ADDRESS, Going, LOOKUP_HOST, LOOPBACK, OWN_API_HOST, Run, get, holds, name, paths, some_of,
};
use crate::Ending;
use core::net::{IpAddr, Ipv4Addr};
use std::collections::BTreeSet;
use temper_egress::client::ConnectRefused;
use temper_egress::door::{EffectDescriptor, Outcome, Refused, RefusedFor};
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::limits::{Count, REDIRECTS_A_CALL_FOLLOWS};
use temper_ir::values::{Int, Value};
use temper_sim::outside::Answer;

const DIVERTED: IpAddr = IpAddr::V4(Ipv4Addr::new(1, 0, 0, 1));
/// How many tries one run of several calls gets at ending with no fault to blame.
const RUN_ATTEMPTS: usize = 64;

/// One call that each cause refuses, and how to know that cause.
#[derive(Clone, Copy)]
enum Cause {
    NotDeclared,
    NoParse,
    LeavesPrefix,
    LeavesDestination,
    Address,
    ReachedAnother,
    ClusterApi,
    TooManyRedirects,
}
const CAUSES: [Cause; 8] = [
    Cause::NotDeclared,
    Cause::NoParse,
    Cause::LeavesPrefix,
    Cause::LeavesDestination,
    Cause::Address,
    Cause::ReachedAnother,
    Cause::ClusterApi,
    Cause::TooManyRedirects,
];

impl Cause {
    fn is(self, cause: &RefusedFor) -> bool {
        match self {
            Self::NotDeclared => *cause == RefusedFor::NotDeclared,
            Self::NoParse => matches!(cause, RefusedFor::NoParse(_)),
            Self::LeavesPrefix => *cause == RefusedFor::LeavesPrefix,
            Self::LeavesDestination => *cause == RefusedFor::LeavesDestination,
            Self::Address => matches!(cause, RefusedFor::PrivateAddress(_)),
            Self::ReachedAnother => matches!(cause, RefusedFor::Connect(ConnectRefused::ReachedAnother { .. })),
            Self::ClusterApi => *cause == RefusedFor::ClusterApi,
            Self::TooManyRedirects => *cause == RefusedFor::TooManyRedirects,
        }
    }

    /// The hop it is refused on: the destination itself, or the redirect that brings it.
    fn on_its_hop(self, hop: u32) -> bool {
        match self {
            Self::NotDeclared | Self::NoParse | Self::LeavesPrefix | Self::Address | Self::ReachedAnother => hop == 0,
            Self::LeavesDestination | Self::ClusterApi => hop == 1,
            Self::TooManyRedirects => {
                let past = |hop: u32| REDIRECTS_A_CALL_FOLLOWS.within(Count(u64::from(hop))).is_err();
                past(hop) && hop.checked_sub(1).is_some_and(|before| !past(before))
            }
        }
    }

    /// Sets the world up for this cause, and says what to ask for.
    fn set_up(self, run: &mut Run) -> (&'static str, &'static str) {
        match self {
            Self::NotDeclared => ("nowhere", "x"),
            Self::NoParse => ("decimal", "x"),
            Self::LeavesPrefix => ("api", "../admin"),
            Self::LeavesDestination => {
                run.outside.answer(
                    API_ADDRESS,
                    "/v1/away",
                    Answer::redirect(302, "http://evil.example/@api.declared.example/"),
                );
                ("api", "away")
            }
            Self::Address => {
                run.outside.name(LOOKUP_HOST, vec![vec![LOOPBACK]]);
                ("lookup", "x")
            }
            Self::ReachedAnother => {
                run.allow(DIVERTED);
                run.outside.divert(DIVERTED, EVIL_ADDRESS);
                run.outside.name(LOOKUP_HOST, vec![vec![DIVERTED]]);
                ("lookup", "x")
            }
            Self::ClusterApi => {
                run.outside.answer(
                    API_ADDRESS,
                    "/v1/home",
                    Answer::redirect(307, &format!("http://{OWN_API_HOST}/v1/apps")),
                );
                ("api", "home")
            }
            Self::TooManyRedirects => {
                run.outside
                    .answer(API_ADDRESS, "/v1/round", Answer::redirect(302, "/v1/round"));
                ("api", "round")
            }
        }
    }
}

/// The move a refusal goes on to says what `Refused::next_move` promises, on whichever path is declared.
fn says_its_cause(refused: &Refused) -> Going<()> {
    let wanted_input = vec![
        ("cause".to_owned(), Value::Text(refused.cause.word().into())),
        ("hop".to_owned(), Value::Int(Int::from_i128(i128::from(refused.hop)))),
    ];
    let Some(next) = refused.next_move(&paths()) else {
        return Err(format!("{refused:?} went to no next move, though its effect declares a refused path").into());
    };
    holds(next.action == name("call_refused"), || {
        format!("{refused:?} went to {} and not its refused path", next.action.as_str())
    })?;
    holds(next.input == wanted_input, || {
        format!("{refused:?} went on with {:?}", next.input)
    })?;
    let elsewhere = OutcomePaths {
        refused: Some(name("on_refusal")),
        ..paths()
    };
    let moved = refused.next_move(&elsewhere).map(|next| next.action);
    holds(moved == Some(name("on_refusal")), || {
        format!("{refused:?} did not follow the path its effect declares, and went to {moved:?}")
    })?;
    let undeclared = OutcomePaths {
        refused: None,
        ..paths()
    };
    let moved = refused.next_move(&undeclared).map(|next| next.action);
    holds(moved.is_none(), || {
        format!("{refused:?} has no refused path and went to {moved:?}")
    })
}

fn each_cause_commits(run: &mut Run) -> Going<()> {
    let mut words = BTreeSet::new();
    for cause in some_of(&mut run.rng, &CAUSES, CAUSES.len()) {
        let (destination, path) = cause.set_up(run);
        let called = run.get(destination, path)?;
        let Some(refused) = called.refused() else {
            return Err(format!("{destination} {path} had to be refused, and was {}", called.said()).into());
        };
        holds(cause.is(&refused.cause), || {
            format!(
                "{destination} {path} was refused for the wrong cause: {:?}",
                refused.cause
            )
        })?;
        holds(cause.on_its_hop(refused.hop), || {
            format!("{destination} {path} was refused on the wrong hop: {refused:?}")
        })?;
        says_its_cause(refused)?;
        words.insert(refused.cause.word());
    }
    holds(words.len() == CAUSES.len(), || {
        format!("{} causes went to the next move as {words:?}", CAUSES.len())
    })
}

/// Several calls in one run: good and refused in turn, in a task of a node that dies with it.
fn one_run_of_calls(run: &mut Run) -> Going<()> {
    let (api, nowhere) = (name("api"), name("nowhere"));
    let calls: [EffectDescriptor<'_>; 5] = [
        get(&api, "first", &[]),
        get(&nowhere, "x", &[]),
        get(&api, "second", &[]),
        get(&api, "../admin", &[]),
        get(&api, "third", &[]),
    ];
    for _ in 0..RUN_ATTEMPTS {
        let door = &run.door;
        let a_run = async {
            let mut replies = vec![];
            for call in &calls {
                replies.push(door.call(call).await);
            }
            replies
        };
        let faults = run.outside.faults();
        let heard_before = run.outside.heard().len();
        let Some(replies) = run.sim.run_task(a_run, &mut run.checks)? else {
            continue;
        };
        let cut_off = |reply: &Outcome| matches!(reply, Outcome::Failed(_) | Outcome::Unknown(_));
        if replies.iter().any(cut_off) && run.outside.faults() > faults {
            continue;
        }
        let said = |reply: &Outcome| match reply {
            Outcome::Answered(answer) => format!("answered {}", answer.status),
            Outcome::Refused(refused) => format!("refused {:?}", refused.cause),
            Outcome::Failed(error) => format!("failed {error:?}"),
            Outcome::Unknown(error) => format!("unknown {error:?}"),
        };
        let replies_said: Vec<String> = replies.iter().map(said).collect();
        let shape = replies_said.iter().map(String::as_str).collect::<Vec<_>>();
        let as_wanted = matches!(
            replies.as_slice(),
            [
                Outcome::Answered(_),
                Outcome::Refused(Refused {
                    cause: RefusedFor::NotDeclared,
                    ..
                }),
                Outcome::Answered(_),
                Outcome::Refused(Refused {
                    cause: RefusedFor::LeavesPrefix,
                    ..
                }),
                Outcome::Answered(_),
            ]
        );
        holds(as_wanted, || {
            format!("a run of five calls, two of them refused, got replies {shape:?}")
        })?;
        let heard = run.outside.heard();
        let targets: Vec<&str> = heard[heard_before..]
            .iter()
            .map(|heard| heard.target.as_str())
            .collect();
        return holds(targets == ["/v1/first", "/v1/second", "/v1/third"], || {
            format!("a run's calls around two refusals went out as {targets:?}")
        });
    }
    Err(format!("no go at a run of calls ended in {RUN_ATTEMPTS} attempts").into())
}

fn scripted(run: &mut Run) -> Going<()> {
    each_cause_commits(run)?;
    one_run_of_calls(run)
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = scripted(&mut run);
    run.finish(went)
}
