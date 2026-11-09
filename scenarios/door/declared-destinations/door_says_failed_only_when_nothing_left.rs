//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! A call through the door that ends without an answer says only what is known. Failed means nothing left the kernel
//! on its last hop: no connection could be made, so its caller may try again. Unknown means a request may have reached
//! the far side, so what it did there can't be told, and never reads as failed. The seed's faults fail a name, a
//! connection or a read here and there, and nothing retries these calls behind the door, so each ending is read as
//! it came. Over a run some of each must come, or nothing was tested.
use super::world::{API_ADDRESS, Going, Run, holds, name};
use crate::Ending;
use temper_egress::client::{ClientError, Method};
use temper_egress::door::{EffectDescriptor, Outcome};
use temper_sim::outside::Answer;

/// How many of each ending a run goes on until it has seen.
const OF_EACH: u64 = 2;
/// A seed's faults, one step in ninety-six, end some in each way long before this many.
const MOST_CALLS: usize = 1_500;

fn script(run: &mut Run) -> Going<()> {
    run.outside
        .answer(API_ADDRESS, "/v1/start", Answer::redirect(307, "/v1/end"));
    let destination = name("api");
    let descriptor = EffectDescriptor {
        destination: &destination,
        method: Method::Post,
        path_and_query: "start",
        headers: &[],
        body: b"some bytes",
    };
    let (mut failed, mut unknown) = (0_u64, 0_u64);
    for _ in 0..MOST_CALLS {
        if failed >= OF_EACH && unknown >= OF_EACH {
            break;
        }
        let heard_before = run.outside.heard().len();
        let task = run.door.call(&descriptor);
        let Some(outcome) = run.sim.run_task(task, &mut run.checks)? else {
            continue;
        };
        let heard = run.outside.heard().len() - heard_before;
        match outcome {
            Outcome::Failed(ClientError::NotConnected(_)) => {
                failed += 1;
                holds(heard <= 1, || {
                    format!("a call said failed after its far side heard {heard} requests")
                })?;
            }
            Outcome::Failed(error) => {
                return Err(format!("a call that got as far as sending said failed: {error:?}").into());
            }
            Outcome::Unknown(ClientError::Lost(_) | ClientError::Reply(_)) => unknown += 1,
            Outcome::Unknown(error) => {
                return Err(format!("a call that never connected said unknown: {error:?}").into());
            }
            Outcome::Answered(_) | Outcome::Refused(_) => {}
        }
    }
    holds(failed >= OF_EACH && unknown >= OF_EACH, || {
        format!("over {MOST_CALLS} calls {failed} failed and {unknown} ended unknown: nothing tested")
    })?;
    // Every run must get a refusal into a log.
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
