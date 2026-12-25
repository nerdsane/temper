//! `checks/49-move-span-confirmed` (S-OBSERVE-03, S-OBSERVE-04): `tell_moves` stamps a confirmed move span's end with
//! `commit.times.confirmed_ms` (clamped at `told.commit_ms`) rather than a late `node-work` dequeue timestamp
//! (`now_ms`), falling back to `now_ms` only when `confirmed_ms == 0`.
//!
//! Exit 1 means the span timing contract broke; exit 2 means the check could not run.

use std::process::ExitCode;

use temper_host::told::{MOVE_NOTE, MOVED, noted, tell_moves};
use temper_ir::values::{Name, OpaqueId};
use temper_ir::views::Shown;
use temper_kernel::moved::MoveTold;
use temperd_execution::core::CommitTimes;

const ACTOR: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002-Post-p1";

fn name(text: &str) -> Name {
    Name::parse(text).expect("valid name")
}

fn move_note(commit_ms: u64) -> Vec<u8> {
    let told = MoveTold {
        position: 1,
        set: name("Post"),
        action: name("add"),
        record: OpaqueId::new("p1".to_owned()),
        from: None,
        to: Some(name("Posted")),
        outcome: name("applied"),
        commit_ms,
        principal: OpaqueId::new("rita".to_owned()),
        trace_context: Vec::new(),
    };
    noted(MOVE_NOTE, &told.to_bytes().expect("encode MoveTold"))
}

fn move_span_bounds(commit_ms: u64, times: CommitTimes, now_ms: u64) -> Result<(u64, u64), String> {
    let notes = vec![move_note(commit_ms)];
    let mut found = None;
    tell_moves(ACTOR, &notes, (times, now_ms), |view| {
        if view.what != MOVED {
            return;
        }
        let mut start = None;
        let mut end = None;
        for (label, shown) in view.fields {
            if let Shown::Number(n) = shown {
                match *label {
                    "start_unix_nano" => start = Some(*n),
                    "end_unix_nano" => end = Some(*n),
                    _ => {}
                }
            }
        }
        if let (Some(s), Some(e)) = (start, end) {
            found = Some((s, e));
        }
    });
    found.ok_or_else(|| "tell_moves emitted no move view with start/end_unix_nano".to_owned())
}

fn main() -> ExitCode {
    // 1. Late node-work drain (10s after confirmation): move span must end at confirmed_ms, not now_ms.
    let times = CommitTimes {
        started_ms: 1_000,
        returned_ms: 1_010,
        asked_ms: 1_010,
        committed_ms: 1_012,
        confirmed_ms: 1_350,
    };
    let (start, end) = match move_span_bounds(1_000, times, 11_350) {
        Ok(bounds) => bounds,
        Err(why) => {
            eprintln!("move-span-confirmed: {why}");
            return ExitCode::FAILURE;
        }
    };
    if start != 1_000_000_000 || end != 1_350_000_000 {
        eprintln!(
            "move-span-confirmed: late node-work inflated move span: start={start} end={end} \
             (expected start=1000000000 end=1350000000 from confirmed_ms=1350, not now_ms=11350)"
        );
        return ExitCode::FAILURE;
    }

    // 2. Fallback when confirmed_ms == 0: ends at now_ms.
    let zero = CommitTimes::default();
    let (_, fallback_end) = match move_span_bounds(1_000, zero, 1_250) {
        Ok(bounds) => bounds,
        Err(why) => {
            eprintln!("move-span-confirmed: {why}");
            return ExitCode::FAILURE;
        }
    };
    if fallback_end != 1_250_000_000 {
        eprintln!("move-span-confirmed: fallback end={fallback_end}, expected 1250000000");
        return ExitCode::FAILURE;
    }

    // 3. Clock skew clamp: confirmed_ms < commit_ms never yields end < start.
    let skewed = CommitTimes {
        started_ms: 1_400,
        returned_ms: 1_410,
        asked_ms: 1_410,
        committed_ms: 1_412,
        confirmed_ms: 1_500,
    };
    let (skew_start, skew_end) = match move_span_bounds(2_000, skewed, 2_500) {
        Ok(bounds) => bounds,
        Err(why) => {
            eprintln!("move-span-confirmed: {why}");
            return ExitCode::FAILURE;
        }
    };
    if skew_start != 2_000_000_000 || skew_end != 2_000_000_000 {
        eprintln!(
            "move-span-confirmed: skewed clamp failed: start={skew_start} end={skew_end} (expected both 2000000000)"
        );
        return ExitCode::FAILURE;
    }

    println!("move-span-confirmed: ok");
    ExitCode::SUCCESS
}
