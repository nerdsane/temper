//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! v1's most common wound: the same semantics written twice, a checker with its own reading of what an action does.
//! Here the program serves a spec that means something else than the one the terms read, one line apart, and the
//! invariant must fail the run: once for a next record, a decrement that stops at 0, and once for a decision, a guard
//! that refuses what the other reading applies.
use super::fixture::{EveryMoveCompared, Meaning, SPEC, Watched, compared, parted, start_counting};
use crate::Ending;
use crate::workload::{folded, run_seed};
use temper_sim::Options;

/// How many seeds in a row a second meaning gets to show.
const SEEDS: u64 = 8;

fn with_line_changed(line: &str, changed: &str) -> String {
    assert!(SPEC.contains(line), "the fixture holds this line: {line}");
    SPEC.replace(line, changed)
}

#[derive(Debug)]
struct StopsAtZero;
impl Meaning for StopsAtZero {
    fn spec() -> String {
        with_line_changed(
            "{ next: { ...t, count: t.count - i.by }, follow: [] }",
            "{ next: { ...t, count: if (t.count - i.by < 0) 0 else t.count - i.by }, follow: [] }",
        )
    }
}

#[derive(Debug)]
struct TogglesOnlyOn;
impl Meaning for TogglesOnlyOn {
    fn spec() -> String {
        with_line_changed(
            "pure def toggle_guard(t: Row, i: NoInput, c: Ctx): bool = true",
            "pure def toggle_guard(t: Row, i: NoInput, c: Ctx): bool = require(not(t.flag), \"A flag only goes up.\")",
        )
    }
}

/// The trace of each seed it took, and how many moves were compared without their parting.
fn hunt<M: Meaning>(seed: u64) -> (Vec<String>, bool, u64) {
    let mut traces = Vec::new();
    let mut read = 0;
    for tried in seed..seed.saturating_add(SEEDS) {
        start_counting();
        let mut checks = EveryMoveCompared::new();
        let options = Options {
            steps: 20_000,
            ..Options::default()
        };
        let (sim, _) = run_seed::<Watched<M>>(tried, options, &mut checks);
        traces.push(sim.trace_hash());
        read += compared();
        if parted().is_some() {
            return (traces, true, read);
        }
    }
    (traces, false, read)
}

pub fn run(seed: u64) -> Ending {
    let (mut traces, next_records_caught, read_one) = hunt::<StopsAtZero>(seed);
    let (other, decision_caught, read_two) = hunt::<TogglesOnlyOn>(seed);
    traces.extend(other);
    let trace = folded(&traces);
    if !next_records_caught {
        return Ending::failed(
            trace,
            format!(
                "a decrement that stops at 0 went uncaught over {SEEDS} seeds from {seed}, {read_one} moves compared"
            ),
        );
    }
    if !decision_caught {
        return Ending::failed(
            trace,
            format!("a guard only one reading has went uncaught over {SEEDS} seeds from {seed}, {read_two} moves compared"),
        );
    }
    Ending::passed(trace)
}
