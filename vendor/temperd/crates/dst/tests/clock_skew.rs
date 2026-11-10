//! A skew may put a node's wall clock anywhere a u64 of milliseconds reaches, as a scenario of a time off the
//! calendar does with `i64::MAX`, from a clock that has moved on from zero. The harness counts what it moved by
//! without overflowing, and the clock stops at the top of its range rather than wrapping round.
use temperd_dst::{Cluster, Step};

type Result<T = ()> = std::result::Result<T, String>;

fn wall(c: &Cluster, n: u64) -> Result<u64> {
    Ok(c.now_on(n).ok_or(format!("node {n} is not up"))?.wall_ms)
}

#[test]
fn a_skew_past_the_largest_signed_wall_is_counted_and_comes_back() -> Result {
    let mut c = Cluster::new();
    c.step(Step::Boot(1))?;
    c.step(Step::Advance(1_000))?;
    let before = wall(&c, 1)?;
    assert!(before > 0, "the wall clock has moved on from zero");

    c.step(Step::SkewWall(1, i64::MAX))?;
    assert_eq!(wall(&c, 1)?, before + i64::MAX.unsigned_abs());

    c.step(Step::SkewWall(1, -i64::MAX))?;
    assert_eq!(
        wall(&c, 1)?,
        before,
        "a skew back by as much brings the clock back"
    );
    Ok(())
}

#[test]
fn a_wall_clock_at_the_top_of_its_range_stays_there() -> Result {
    let mut c = Cluster::new();
    c.step(Step::Boot(1))?;
    c.step(Step::Advance(1_000))?;
    c.step(Step::SkewWall(1, i64::MAX))?;
    c.step(Step::SkewWall(1, i64::MAX))?;
    assert_eq!(wall(&c, 1)?, u64::MAX);

    c.step(Step::Advance(1))?;
    assert_eq!(
        wall(&c, 1)?,
        u64::MAX,
        "time passing does not wrap the clock round to zero"
    );
    Ok(())
}
