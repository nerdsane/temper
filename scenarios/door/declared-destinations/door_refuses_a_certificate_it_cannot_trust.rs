//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! A call to a declared https destination is made over TLS, and the door's client takes the far side's certificate
//! only if a root it pins signed it, it is valid on the run's clock, and it names the host the destination declares.
//! A far side showing one that no pinned root signed, one that has expired, or one that names another host gets no
//! request: the call ends failed with nothing left the kernel, its cause the typed certificate refusal, and the far
//! side hears nothing. With a good certificate the same call gets its reply. The seed's faults go on around each call,
//! so a call they end first is no answer either way, and each call is asked again until it ends as its certificate
//! says or the run gives up.
use super::world::{Going, Run, SECURE_ADDRESS, SECURE_HOST, holds, name};
use crate::Ending;
use temper_egress::client::{ClientError, Method};
use temper_egress::door::{EffectDescriptor, Outcome};
use temper_sim::outside::Shown;

/// How many times one call is asked before the run gives up on it ending as its certificate says.
const MOST_TRIES: usize = 50;

/// What a network's error says of itself, as the client hands it on. The scenarios name no type of the I/O boundary's
/// own (`temper_io::net`), so a typed refusal is read as it writes itself: `Certificate(Untrusted)` and the like.
fn says(error: &impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

/// How a call ended, and what the far side heard of it.
struct Ended {
    outcome: Outcome,
    heard: usize,
}

fn call(run: &mut Run) -> Going<Option<Ended>> {
    let destination = name("secure");
    let descriptor = EffectDescriptor {
        destination: &destination,
        method: Method::Get,
        path_and_query: "x",
        headers: &[],
        body: b"",
    };
    let heard_before = run.outside.heard().len();
    let task = run.door.call(&descriptor);
    let Some(outcome) = run.sim.run_task(task, &mut run.checks)? else {
        return Ok(None);
    };
    let heard = run.outside.heard().len() - heard_before;
    Ok(Some(Ended { outcome, heard }))
}

/// The far side shows this, and every call to it ends refused for this cause, or ends by a seed's fault before the
/// certificate was read. It never gets a reply, and the far side hears nothing.
fn refused_for(run: &mut Run, shown: Shown, cause: &str) -> Going<()> {
    let said = format!("{shown:?}");
    run.outside.shows(SECURE_ADDRESS, shown);
    for _ in 0..MOST_TRIES {
        let Some(ended) = call(run)? else {
            continue;
        };
        holds(ended.heard == 0, || {
            format!("a far side showing a certificate {said} heard {} requests", ended.heard)
        })?;
        match ended.outcome {
            Outcome::Failed(ClientError::NotConnected(error)) if says(&error).starts_with("Certificate(") => {
                let refused = says(&error);
                let wanted = format!("Certificate({cause})");
                return holds(refused == wanted, || {
                    format!("a certificate {said} was refused as {refused}, not {wanted}")
                });
            }
            // A seed's fault ended it before the certificate was read.
            Outcome::Failed(ClientError::NotConnected(error))
                if matches!(says(&error).as_str(), "Closed" | "TimedOut" | "Refused" | "NoSuchName") => {}
            other => {
                return Err(format!(
                    "a call to a far side showing a certificate {said} ended {}",
                    ending(&other)
                )
                .into());
            }
        }
    }
    Err(
        format!("over {MOST_TRIES} calls none to a far side showing a certificate {said} reached its certificate")
            .into(),
    )
}

/// How a call ended, in words, since an ending does not print itself.
fn ending(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Answered(reply) => format!("answered {}", reply.status),
        Outcome::Refused(_) => "refused by the door".to_owned(),
        Outcome::Failed(error) => format!("failed, {error:?}"),
        Outcome::Unknown(error) => format!("unknown, {error:?}"),
    }
}

fn script(run: &mut Run) -> Going<()> {
    refused_for(run, Shown::Untrusted, "Untrusted")?;
    refused_for(run, Shown::Expired, "Expired")?;
    refused_for(run, Shown::OtherName("elsewhere.example".to_owned()), "OtherName")?;

    answered_over_tls(run)?;
    a_refusal_in_a_log(run)
}

/// A far side showing a good certificate gets the call, over TLS, under the name the destination declares.
fn answered_over_tls(run: &mut Run) -> Going<()> {
    run.outside.shows(SECURE_ADDRESS, Shown::Good);
    for _ in 0..MOST_TRIES {
        let Some(ended) = call(run)? else {
            continue;
        };
        match ended.outcome {
            Outcome::Answered(_) => {
                let heard = run.outside.heard();
                let last = heard.last().map(|heard| heard.tls_name.clone());
                return holds(ended.heard == 1 && last == Some(Some(SECURE_HOST.to_owned())), || {
                    format!(
                        "a call answered over TLS was heard {} times, the last with the name {last:?}",
                        ended.heard
                    )
                });
            }
            Outcome::Failed(ClientError::NotConnected(error)) if says(&error).starts_with("Certificate(") => {
                return Err(format!("a good certificate was refused as {}", says(&error)).into());
            }
            _ => {}
        }
    }
    Err(format!("over {MOST_TRIES} calls none to a far side showing a good certificate was answered").into())
}

/// Every run must get a refusal into a log, as every door scenario's does.
fn a_refusal_in_a_log(run: &mut Run) -> Going<()> {
    let refused = run.get("nothing_declares_this", "x")?;
    holds(refused.refused().is_some(), || {
        format!("a name no bundle declares was {}", refused.said())
    })
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = script(&mut run);
    run.finish(went)
}
