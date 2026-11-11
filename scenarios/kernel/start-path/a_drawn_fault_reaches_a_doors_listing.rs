//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A door's listing is a request of the bucket like any other, made by the node's own door, and the seed's faults reach it
//! as they reach any other: here nothing is drawn but a lost reply or a request that never got there, no cut comes, and no
//! scenario says a listing shall fail. Each ask costs the bucket a listing of that actor's files. A door asks a lost one
//! again, and one whose every ask was lost tells its caller a typed failure, never absent, while one whose listing came
//! back says absent. Over a run the seed loses some door's ask, and gives a door of each kind: the losses come often
//! enough, and the doors are many enough, that some listing loses all its asks. Neither claims anything.
use super::starting::{Heard, Orders, Run, an_order, orders_on_the_seam, read_of, scripted};
use crate::Ending;
use temper_kernel::outcome::ReadOutcome;
use temper_sim::{Failure, FaultKind, Options, Sim};

type Script = Run<Orders>;

/// How many actors with no files a run asks of.
const UNHELD_ACTORS: usize = 160;
/// In ten thousand transitions: a reply or a request lost, so that some of a door's own are, and some door loses every
/// one of its asks.
const LOST_RATE: u32 = 4_000;

/// How many listings of this actor's folder have reached the bucket, counted where each request lands.
fn listings_of(run: &Script, actor: &str) -> u64 {
    let folder = Sim::<Orders>::bucket_prefix(actor);
    let work = run.sim.bucket_work().iter();
    work.filter(|(key, _)| key.starts_with(&folder))
        .map(|(_, counted)| counted.lists)
        .sum()
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let (mut absent, mut failed, mut reached) = (0, 0, 0);
    for at in 0..UNHELD_ACTORS {
        let nothing = an_order(&format!("nothing-{at}"));
        let from = run.a_node_up();
        let told = run.door_of(from, &nothing, &read_of(&nothing))?;
        run.left_no_trace(&nothing, "a door's read of nothing")?;
        reached += listings_of(run, &nothing);
        match told.as_ref().and_then(|ended| ended.read_outcome()) {
            Some(ReadOutcome::Absent { .. }) => absent += 1,
            Some(ReadOutcome::Failed { .. }) => failed += 1,
            other => return run.fail(format!("a read of {nothing}, which has no files, was told {other:?}")),
        }
    }
    if run.sim.door_asks_lost() == 0 {
        return run.fail(format!(
            "{UNHELD_ACTORS} doors listed under lost replies and no ask of theirs was lost, so no drawn fault reached a listing"
        ));
    }
    if reached == 0 {
        return run.fail(format!(
            "{UNHELD_ACTORS} doors were asked of actors they don't hold, and the bucket was asked for no listing"
        ));
    }
    if failed == 0 {
        return run.fail(format!(
            "{UNHELD_ACTORS} doors listed under lost replies and none was told of one, so no listing lost every ask"
        ));
    }
    if absent == 0 {
        return run.fail(format!("all of {UNHELD_ACTORS} doors failed, so none said absent"));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![FaultKind::StoreReplyLost],
        rates: vec![(FaultKind::StoreReplyLost, LOST_RATE)],
        count_bucket: true,
        ..orders_on_the_seam()
    };
    scripted::<Orders>(seed, options, Heard::holding_ready_to_its_word(), script)
}
