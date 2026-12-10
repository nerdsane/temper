//! A record's node lists its files once (finding 286, P1(d)). A node's request handler asks the bucket whether an actor has any
//! file before it decides a request of it (`Node::has_files`, S-CLUSTER-02: on an actor with no files, a read is
//! answered absent with no claim), and remembers each actor a listing found a file of, "a file stays, so these need no
//! listing" (`WithFiles`). A create's listing finds none, by definition, so the record its move then commits is not
//! remembered, and its node's request handler lists it again on its next request, though that node holds it and confirmed its
//! commit: a bucket LIST, about 50 ms on R2, on the critical path of the second request to every new record (neon-286,
//! "a stale `WithFiles` `LIST`", 271 ms against 221 ms for the third). A commit the node confirmed is a file it knows of.
//!
//! The app is the guarded counter (apps/guarded.qnt), installed by the storm's own setup with the seed's faults held,
//! which then begin (`Run::start_set_up_before_the_faults`, decision 207). The faults stop at once (`Sim::quiet`): a
//! count of listings is what a request makes when every ask is answered, and under faults a lost listing is asked
//! again. A counter is started, and then bumped `BUMPS` times a second apart through the front of the node that holds
//! it. Each bump's listings of the counter by that node's request handler are counted, and any is the break. A bump not told 200,
//! or a run whose start no request handler listed (which would say the count reads the wrong name), says nothing was tested.
//!
//! check = "a_record_is_listed_once_by_its_node"
//! covers = ["S-CLUSTER-02"]
//! route = "dst"

use super::{COUNTER, EVERY_MS, bump_of, failed, holder, pass, started};
use crate::Ending;
use crate::client::To;
use crate::suite::apps;
use crate::suite::storm::Run;
use temper_sim::Failure;

/// How many bumps go through the counter's holder's front.
const BUMPS: usize = 3;
/// The counter every bump moves.
const ID: &str = "listed-0";

pub fn a_record_is_listed_once_by_its_node(seed: u64) -> Ending {
    let started = apps::guarded()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|guarded| Run::start_set_up_before_the_faults(seed, vec![("guarded", guarded)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = listed(&mut run).err();
    run.ended(failure)
}

fn listed(run: &mut Run) -> Result<(), Failure> {
    let Some(place) = run.more.first().copied().flatten() else {
        return Err(failed(
            run,
            "nothing tested: the guarded counter was not installed".to_owned(),
        ));
    };
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let record = place.record(COUNTER, ID);
    if !started(run, place, ID, To::Any)? {
        return Err(failed(run, format!("nothing tested: {ID}'s start was not told 200")));
    }
    if listings_of(run, &record, None, 0) == 0 {
        return Err(failed(
            run,
            format!("nothing tested: no request handler listed {record} for its start"),
        ));
    }
    let Some(holding) = holder(run, &record) else {
        return Err(failed(
            run,
            format!("nothing tested: no node was seen to hold {record}"),
        ));
    };
    let mut over = vec![];
    for at in 0..BUMPS {
        pass(run, EVERY_MS)?;
        let from = run.sim.world().actor_listings().len();
        let bump = bump_of(run, place, ID, at)?;
        let asked = run.ask(To::Prefer(holding), &bump)?;
        if asked.told != Some(200) {
            return Err(failed(
                run,
                format!(
                    "nothing tested: {ID}'s bump {at} through node {holding} was told {:?}",
                    asked.told
                ),
            ));
        }
        let lists = listings_of(run, &record, Some(holding), from);
        if lists > 0 {
            over.push(format!("bump {at}: {lists}"));
        }
    }
    if over.is_empty() {
        return Ok(());
    }
    Err(failed(
        run,
        format!(
            "node {holding} holds {record} and confirmed its commits, and its request handler listed the record's files again: {}",
            over.join("; ")
        ),
    ))
}

/// How many listings of this actor a request handler made from this point of the run on, by this node's if one is named.
fn listings_of(run: &Run, actor: &str, node: Option<u64>, from: usize) -> usize {
    run.sim
        .world()
        .actor_listings()
        .get(from..)
        .unwrap_or_default()
        .iter()
        .filter(|listed| listed.actor == actor && node.is_none_or(|node| listed.node == node))
        .count()
}
