//! covers = ["S-COMMIT-05"]
//! route = "dst"
//!
//! Replay rebuilds a record only by folding what its commits stored. Moves commit under the first bundle, and a
//! second is deployed in which each of them would come out otherwise: `Ship` ends in another status and makes
//! another label (L2-080, L2-081), a `Note` would be refused by a guard, a timer's fire that was refused would
//! now apply, and a rule is false of a shipped order. Then the actor is rebuilt by the second bundle's machine,
//! on a new holder after a crash, and on another after a node is lost with its disk. Each time the records read
//! as they were stored, the log is what it was, row for row, and no label has appeared. Then a `Ship` of the shipped
//! order is refused for its status and writes nothing, since a move is decided on the fold too: a fold that said the
//! order's status again from the second bundle would read it `Planned`, take the `Ship` and make a second label, where
//! a read of the log's end need not show it. The run then goes on under the seed's faults, on the same two orders, with
//! what a later restore holds kept to what was read here.
use super::shipping::name_of;
use super::truth::{
    Hears, Run, Truth, note, number_of, read, read_of, script_then_faults_on_both_bundles, status_is, until_it_fires,
    write,
};
use crate::Ending;
use temper_kernel::commit::{CommitRecord, RefusedFor};
use temper_kernel::outcome::WriteOutcome;
use temper_sim::{Failure, Step};

const ORDER: &str = "shipped";
const CLOSED: &str = "closed";
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

fn labels_in(log: &[CommitRecord]) -> Vec<String> {
    let written = log.iter().flat_map(|commit| &commit.written);
    let of_a_label = written.filter(|one| one.record == name_of("Label"));
    of_a_label.map(|one| one.id.as_str().to_owned()).collect()
}

/// Both records read as their commits stored them, under whichever bundle serves them on this node.
fn reads_as_stored(
    run: &mut Run<Truth>,
    node: u64,
    shipped_at: u64,
    closed_log: &[CommitRecord],
) -> Result<(), Failure> {
    let (fields, reflects) = run.found(node, ORDER, &read(ORDER))?;
    if !status_is(&fields, "Shipped") || number_of(&fields, "last") != Some(3) || reflects.position != Some(shipped_at)
    {
        return run.fail(format!(
            "on node {node} a record shipped under the first bundle reads, last {:?} at {reflects:?}, status {:?}",
            number_of(&fields, "last"),
            fields.get(&name_of("status"))
        ));
    }
    let log = run.log_on(node, ORDER)?;
    let labels = labels_in(&log);
    if labels.len() != 1 {
        return run.fail(format!(
            "on node {node} the log holds the labels {labels:?}, and one move made one"
        ));
    }
    run.found(node, ORDER, &read_of("Label", &labels[0]))?;
    let (fields, _) = run.found(node, CLOSED, &read(CLOSED))?;
    if !status_is(&fields, "Closed") || number_of(&fields, "mark") != Some(0) {
        return run.fail(format!(
            "on node {node} an order whose timer's fire was refused reads as mark {:?}, status {:?}",
            number_of(&fields, "mark"),
            fields.get(&name_of("status"))
        ));
    }
    let stored = run.log_on(node, CLOSED)?;
    if stored != closed_log {
        return run.fail(format!(
            "on node {node} the log of the closed order holds {} commits, and it held {}",
            stored.len(),
            closed_log.len()
        ));
    }
    Ok(())
}

/// A `Ship` of the shipped order, asked from this node, which this number keys: refused for its status, since the
/// order is `Shipped` as its commit stored it and `Ship` takes only `Planned`, so the log is as it was, with one label.
fn ship_is_refused<S: Hears>(run: &mut Run<S>, node: u64, value: i128) -> Result<(), Failure> {
    let before = run.log_on(node, ORDER)?;
    match run.write(node, ORDER, &write("Ship", ORDER, value))? {
        Some(WriteOutcome::Refused {
            reason: RefusedFor::WrongStatus,
            ..
        }) => {}
        other => {
            return run.fail(format!(
                "on node {node} a Ship of an order its commit stored as Shipped was told {other:?}"
            ));
        }
    }
    let after = run.log_on(node, ORDER)?;
    let labels = labels_in(&after);
    if after != before || labels.len() != 1 {
        return run.fail(format!(
            "on node {node} a refused Ship left the log at {} commits from {}, with the labels {labels:?}",
            after.len(),
            before.len()
        ));
    }
    Ok(())
}

fn script(run: &mut Run<Truth>) -> Result<(), Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, 1))?;
    run.committed(1, ORDER, &note(ORDER, 2, "stored"))?;
    let shipped = run.committed(1, ORDER, &write("Ship", ORDER, 3))?;

    run.committed(1, CLOSED, &write("Open", CLOSED, 10))?;
    run.committed(1, CLOSED, &write("Arm", CLOSED, 11))?;
    run.committed(1, CLOSED, &write("Close", CLOSED, 12))?;
    let closed_log = until_it_fires(run, 1, CLOSED)?;
    let refusal = closed_log.iter().find(|commit| commit.action == name_of("Expired"));
    if !refusal.is_some_and(|fire| fire.refused == Some(RefusedFor::WrongStatus) && fire.written.is_empty()) {
        return run.fail(format!(
            "a fire on a closed order is one commit that holds its refusal, and the log holds {:?}",
            refusal.map(|fire| (&fire.refused, fire.written.len()))
        ));
    }

    run.deploys_the_second_bundle(1)?;
    let log_before = run.log_on(1, ORDER)?;
    reads_as_stored(run, 1, shipped.position, &closed_log)?;
    ship_is_refused(run, 1, 21)?;

    run.sim.apply(Step::Crash(1), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[2, 3])?;
    reads_as_stored(run, 2, shipped.position, &closed_log)?;
    let log_after = run.log_on(2, ORDER)?;
    if log_after != log_before {
        return run.fail("a new holder's log of the shipped order is not what its commits stored");
    }
    ship_is_refused(run, 2, 22)?;

    run.sim.apply(Step::LoseNode(2), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[3])?;
    reads_as_stored(run, 3, shipped.position, &closed_log)?;
    let log_after = run.log_on(3, ORDER)?;
    if log_after != log_before {
        return run.fail("after a node was lost with its disk, the log of the shipped order is not what it was");
    }
    ship_is_refused(run, 3, 23)?;
    // Only the second bundle declares this move, so what read all that above was its machine.
    run.committed(3, CLOSED, &write("UsePriority", CLOSED, 13))?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    script_then_faults_on_both_bundles(seed, script)
}
