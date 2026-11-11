//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! Sesh, decision 99: policy decides first, so a refused caller hears only what the policy says. Someone with no permit
//! hears one answer of any move, first moves included, in the same bytes, whether the case is there or not, whether its
//! guard would pass or not, whatever its status, whatever a forbid would say of it and however far its log has come;
//! under a key of its own, under the key Bob just committed under, with an If-Match long past, with no key, and asking
//! only whether the move is allowed or whether the key repeats. What they read is what the policy says, with no position,
//! at the door of an actor with no files too, and asking there leaves no trace. What can't be put to the policy, an action
//! the app doesn't declare or input it doesn't take, says only that, and no position either.
use super::world::{
    Asking, CAROL, Desk, FILE_SENTENCE, Script, amount, cases_of_the_load, could_not_start, id, its_whole_life, n,
    name, passes_on_staff, person, strangers, under_faults, with_faults,
};
use crate::Ending;
use temper_ir::values::Value;
use temper_kernel::commit::RefusedFor;
use temper_kernel::refusal::{Asked, HowToAsk, RefusedBy, TypedRefusal, WouldLetThrough};
use temper_sim::{Failure, Schedule};

/// Everything anyone might ask of a case, none of which they may make: first moves, and moves a status or a guard or a
/// rule would stop.
fn every_ask() -> Vec<(&'static str, Vec<(&'static str, Value)>)> {
    vec![
        ("File", amount(1)),
        ("File", amount(-1)),
        ("FileLarge", amount(1)),
        ("Settle", vec![]),
        ("Charge", n(-1)),
        ("Hold", vec![]),
        ("Release", vec![]),
        ("Close", vec![]),
        ("Reopen", vec![]),
        ("Mine", n(1)),
        ("Purge", vec![]),
        ("Nope", vec![]),
        ("Hold", n(1)),
    ]
}

/// Each stage, each stranger asks all of it, each way there is, and [`super::world::Ear`] holds the answers to one.
fn asks_all_of_it(run: &mut Script<Desk>, case: &str, key: Option<&str>, at_the_door: bool) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, case);
    for who in strangers() {
        for (action, given) in every_ask() {
            let mut askings = vec![Asking::Fresh, Asking::Stale, Asking::Keyless, Asking::Asked];
            if let Some(key) = key {
                askings.push(Asking::Under(key.to_owned()));
                askings.push(Asking::RepeatOf(key.to_owned()));
            }
            // Carol asks every way there is, and the other two each one of them, so a run stays short.
            if who.id().as_str() != CAROL {
                let one = rng.choose(askings.len());
                askings = vec![askings[one].clone()];
            }
            for asking in &askings {
                let body = run.body_asking(&who, action, case, &given, asking)?;
                if at_the_door {
                    run.at_the_door(case, &body)?;
                } else {
                    run.call(case, &body)?;
                }
            }
        }
    }
    Ok(())
}

fn what_carol_hears_is_the_policy(run: &mut Script<Desk>, case: &str) -> Result<(), Failure> {
    let carol = person(CAROL);
    let (refused, position) = run.refused(&carol, "Close", case, &[])?;
    let wanted = TypedRefusal {
        refused_by: RefusedBy::NoStatement,
        would_pass: WouldLetThrough::Callers {
            who: vec![passes_on_staff()],
        },
        how_to_ask: HowToAsk::FileDecision {
            asked: Asked::Move { action: name("Close") },
            record: id(case),
        },
    };
    if refused.reason != RefusedFor::PolicyRefused || refused.told.as_ref() != Some(&wanted) || position.is_some() {
        return run.fail(format!(
            "with no permit, Carol must hear what the policy says of Close and no position: {refused:?} at {position:?}"
        ));
    }
    if refused
        .told
        .as_ref()
        .is_some_and(|told| told.words().contains(FILE_SENTENCE))
    {
        return run.fail("a refused caller read a guard's sentence");
    }
    Ok(())
}

fn script(run: &mut Script<Desk>) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "a_stranger_hears_one_answer_to_a_move");
    let case = format!("c{}", rng.choose(1_000));
    its_whole_life(run, &case, asks_all_of_it)?;
    what_carol_hears_is_the_policy(run, &case)?;
    under_faults(run, &cases_of_the_load(), &strangers())
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Script::<Desk>::start(seed, with_faults()) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
