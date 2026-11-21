//! A proposal's pinned ref (decision 190): an app source outside the node pins a ref to one immutable id and claims its
//! bundle's hash, and the pinned ref rides on the proposal beside the claim. The node takes no identity or power from
//! the ref and fetches nothing; it trusts only the bytes, by the claim it recomputes. So what the node decides of a ref,
//! before any actor is asked or any caller verified, is whether it is one to journal at all.
//!
//! It sits beside the lists unit for its helper (`failure_of`), until it has a unit of its own.
//!
//! A run started as the storm starts one, faults on from its first step, proposes the waits' bundle at the fronts,
//! with a stretch of the run between proposals, and holds every node, whichever answers, to:
//! - a pinned ref beside a claim that is not these bytes' hash is refused `claimed_hash_differs`;
//! - a pinned ref that names a branch, or an id cut short, and not a whole commit id, is refused `malformed_source`: no
//!   mutable or ambiguous ref is trusted;
//! - a pinned ref with no claimed hash beside it is refused `malformed_source`: a ref binds nothing without the hash;
//! - a whole pinned ref beside its own claim is not refused for its ref: it goes on to the door, which, with no
//!   credential, does not let it in.
//!
//! Then it asks the storm's own install path again, under the same faults, until a deploy has asked its app's control
//! actor whether the barrier answered it, so the run's own invariants, which hold every run to that ask, have one to
//! judge on every seed.
//!
//! That the ref is journaled with the proposal and read back with it needs an app installed through the front, which a
//! written schedule's setup under the seed's faults does on few seeds; it is checked live (docs/app-source.md).
//!
//! check = "a_pinned_ref_names_one_commit"
//! covers = ["U-SOURCE-01"]
//! route = "dst"

use super::failure_of;
use crate::Ending;
use crate::client::To;
use crate::suite::apps;
use crate::suite::front;
use crate::suite::storm::Run;
use temper_api::ApiAnswer;
use temper_kernel::control::ControlRequest;
use temper_sim::Failure;

/// The header a proposal names the ref its bundle was pinned from in: kind, locator, the bundle's directory and the
/// immutable id, one space between each.
const SOURCE_HEADER: &str = "x-temper-source";
/// The header a proposal claims its bytes' hash in (decision 190).
const CLAIMED_HEADER: &str = "x-temper-claimed-bundle";
/// Where `temper-source` pins the bundle from: a repository of Tensorlake Git, read by its commit's id.
const LOCATOR: &str = "https://git.tensorlake.ai/project_p/sourced";
/// The commit's id, as git names it.
const COMMIT: &str = "5e1f0c9a3b7d2e4f6a8c0b1d3e5f7a9c2b4d6e8f";
/// The app the proposals name: one no tenant made, since a ref is judged before anything is asked of an app.
const APP: &str = "5e1f0c9a3b7d2e4f6a8c0b1d3e5f7a9c";
/// How many steps of the run go by before each proposal, faults on, so nodes crash, restart and lose messages between.
const BETWEEN: usize = 40;
/// How many times a proposal is asked before the run is held not live: each ask is a whole caller's tries, a stretch of
/// the run apart.
const ASKS: usize = 20;

pub fn a_pinned_ref_names_one_commit(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = refs_judged(&mut run, seed).and_then(|()| a_deploy_asked(&mut run));
    run.ended(judged.err())
}

/// Whether a request at a node's front has asked a control actor whether the barrier answered a deploy.
fn deploy_asked(run: &Run) -> bool {
    run.observed(|seen| {
        seen.heard().iter().any(|heard| {
            heard.front_try.is_some()
                && matches!(
                    ControlRequest::from_bytes(&heard.body),
                    Ok(ControlRequest::AnswerOf { .. })
                )
        })
    })
}

/// The storm's install path asked again, one request at a time, a stretch of the run apart, until a deploy has asked
/// whether the barrier answered it, or the path is through. A request asked `ASKS` times in a row without going through
/// ends it: the run then has nothing for its invariants to judge, and fails saying so, naming the request.
fn a_deploy_asked(run: &mut Run) -> Result<(), Failure> {
    let mut not_through = 0;
    while !deploy_asked(run) && run.installs_pending() > 0 {
        if not_through >= ASKS {
            let first = run.the_first_pending();
            let said = format!(
                "nothing for the run's invariants to judge: no deploy was asked, and the install path's {first} was \
                 asked {ASKS} times in a row under the faults without going through"
            );
            return Err(failure_of(run, said));
        }
        not_through = if run.install_the_first()? { 0 } else { not_through + 1 };
        run.steps(BETWEEN)?;
    }
    Ok(())
}

fn text_of(answer: &ApiAnswer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// A proposal of these bytes under this key, with these headers, asked at the fronts until a node answers: its answer.
/// A caller's tries can all land while the nodes are down, so it asks again after another stretch of the run, under the
/// same key, up to `ASKS` times; a run whose fronts answer none of them is not live, and that is a failure of its own.
fn proposed(run: &mut Run, key: &str, bytes: &str, headers: &[(&str, &str)]) -> Result<Option<ApiAnswer>, Failure> {
    let path = format!("/apps/{APP}/bundles");
    let headers: Vec<(String, String)> = headers
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    for _ in 0..ASKS {
        run.steps(BETWEEN)?;
        let (path, key, bytes, headers) = (path.clone(), key.to_owned(), bytes.to_owned(), headers.clone());
        let request = Box::new(move |_: u64| {
            let mut request = front::post(&path, &key, None, &bytes);
            request.headers.extend(headers.iter().cloned());
            request
        });
        if let Some(answer) = run.at_a_front(To::Any, None, request)? {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// A pinned ref a proposal is refused for: what it is, the headers it is sent with, and the code it is refused with.
type Refused<'a> = (&'a str, Vec<(&'a str, &'a str)>, &'a str);

fn refs_judged(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let fixture = apps::waits().map_err(|why| failure_of(run, why))?;
    let bytes = fixture.written.as_str();
    let key = |what: &str| format!("pinned-{seed}-{what}");
    let pinned = format!("git {LOCATOR} app {COMMIT}");
    let other_hash = "0".repeat(fixture.hash.len());
    let branch = format!("git {LOCATOR} app main");
    let short = format!("git {LOCATOR} app {}", &COMMIT[..12]);
    let refused: [Refused<'_>; 4] = [
        (
            "a pinned ref beside a claim of other bytes",
            vec![(SOURCE_HEADER, &pinned), (CLAIMED_HEADER, &other_hash)],
            "claimed_hash_differs",
        ),
        (
            "a pinned ref naming a branch, not a commit's id",
            vec![(SOURCE_HEADER, &branch), (CLAIMED_HEADER, &fixture.hash)],
            "malformed_source",
        ),
        (
            "a pinned ref naming a commit's id cut short",
            vec![(SOURCE_HEADER, &short), (CLAIMED_HEADER, &fixture.hash)],
            "malformed_source",
        ),
        (
            "a pinned ref with no claimed hash beside it",
            vec![(SOURCE_HEADER, &pinned)],
            "malformed_source",
        ),
    ];
    for (at, (what, headers, code)) in refused.iter().enumerate() {
        match proposed(run, &key(&at.to_string()), bytes, headers)? {
            Some(answer) if !front::done(&answer) && front::said(&answer, "code").as_deref() == Some(*code) => {}
            Some(answer) => {
                let said = format!(
                    "{what} was answered {}, not refused {code}: {}",
                    answer.status,
                    text_of(&answer)
                );
                return Err(failure_of(run, said));
            }
            None => {
                return Err(failure_of(
                    run,
                    format!("{what} was not answered at any front, asked {ASKS} times"),
                ));
            }
        }
    }
    let whole = [
        (SOURCE_HEADER, pinned.as_str()),
        (CLAIMED_HEADER, fixture.hash.as_str()),
    ];
    match proposed(run, &key("whole"), bytes, &whole)? {
        Some(answer) if front::said(&answer, "code").is_some_and(|code| code.ends_with("_source")) => {
            let said = format!(
                "a whole pinned ref beside its own claim was refused for its ref: {}",
                text_of(&answer)
            );
            Err(failure_of(run, said))
        }
        Some(_) => Ok(()),
        None => Err(failure_of(
            run,
            format!("a whole pinned ref beside its own claim was not answered at any front, asked {ASKS} times"),
        )),
    }
}
