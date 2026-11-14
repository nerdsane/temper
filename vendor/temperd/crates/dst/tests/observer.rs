//! An observer's read of a node's log (v2's own patch, decision 217): what `Cluster::observed_rows` reads from the
//! disk's files is what the node's own connection reads as committed, at each state those files pass through, and the
//! observer's read is served by no read of the disk.
use temperd_dst::scenarios::{activate, call};
use temperd_dst::{Cluster, Schedule, Step};
use temperd_ownership::LEASE_MS;

type Result<T = ()> = std::result::Result<T, String>;
const A: &str = "account-42";

/// The observer's read of node `n`'s log of `A` is the node's own, and the disk served none of it.
fn agree(c: &Cluster, n: u64, when: &str) -> Result {
    let before = c.disk_reads(n);
    let observed = c.observed_rows(n, A, b"");
    assert_eq!(
        c.disk_reads(n),
        before,
        "{when}: the observer's read was served by the disk"
    );
    let again = c.observed_rows(n, A, b"");
    assert_eq!(observed, again, "{when}: a second look read otherwise");
    assert_eq!(observed, c.committed_rows(n, A, b""), "{when}");
    Ok(())
}

fn owner(c: &mut Cluster, n: u64, r: &mut Schedule) -> Result {
    c.step(Step::Boot(n))?;
    c.drain(r)?;
    activate(c, n, A, r)
}

#[test]
fn an_observer_reads_what_the_node_reads_through_commits_spills_checkpoints_and_resets() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    // The first commits sit in the log, with the database file not written yet.
    agree(&c, 1, "after the activation")?;
    call(&mut c, 1, A, 1, true)?;
    agree(&c, 1, "after a commit")?;
    // A handler that spills pages to the log and rolls back leaves frames past the last commit.
    c.step(Step::Invoke {
        node: 1,
        actor: A.into(),
        id: 2,
        write: true,
    })?;
    c.step(Step::Begin(2))?;
    c.step(Step::Spill(2))?;
    agree(&c, 1, "while a handler holds its database")?;
    c.step(Step::Abort(2))?;
    c.drain(&mut r)?;
    agree(&c, 1, "after a spilled handler rolled back")?;
    call(&mut c, 1, A, 3, true)?;
    agree(&c, 1, "after a commit over the rolled-back frames")?;
    // Checkpoints copy the log into the file, and a commit after a full one restarts the log.
    for id in 4..=12u64 {
        call(&mut c, 1, A, id, id % 3 != 0)?;
        agree(&c, 1, &format!("after call {id}"))?;
        c.step(Step::CaptureRelease(1, A.into()))?;
        call(&mut c, 1, A, id + 100, true)?;
        agree(
            &c,
            1,
            &format!("after call {} past the capture's read", id + 100),
        )?;
        c.step(Step::CaptureAcquire(1, A.into()))?;
        c.step(Step::CapturePass(1, A.into(), false))?;
        c.step(Step::Checkpoint(1, A.into()))?;
        agree(&c, 1, &format!("after checkpoint {id}"))?;
        c.drain(&mut r)?;
        agree(&c, 1, &format!("after the drain of {id}"))?;
    }
    assert!(
        c.coverage.contains("the log was reset"),
        "no reset of the log was reached"
    );
    // Another node takes the actor over from the bucket, on a disk of its own.
    c.step(Step::Crash(1))?;
    c.step(Step::Advance(LEASE_MS + 1))?;
    owner(&mut c, 2, &mut r)?;
    agree(&c, 2, "on the node that took it over")?;
    call(&mut c, 2, A, 200, true)?;
    agree(&c, 2, "after a commit there")?;
    Ok(())
}

#[test]
fn an_observer_forgets_a_lost_disk() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    agree(&c, 1, "before the loss")?;
    let held = c.observed_rows(1, A, b"")?;
    assert!(
        held.is_some_and(|rows| !rows.is_empty()),
        "the node held no rows to lose"
    );
    c.step(Step::LoseNode(1))?;
    agree(&c, 1, "after the node was lost with its disk")?;
    // The node comes back on a new disk, whose changes are counted from none, and takes the actor back from the bucket.
    c.step(Step::Advance(LEASE_MS + 1))?;
    owner(&mut c, 1, &mut r)?;
    agree(&c, 1, "on the new disk, restored from the bucket")?;
    call(&mut c, 1, A, 2, true)?;
    agree(&c, 1, "after a commit on the new disk")?;
    Ok(())
}
