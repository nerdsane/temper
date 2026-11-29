//! `checks/49-missed-note-heard` (S-CLUSTER-07): what a node does with the note of a commit that missed something, by the
//! host's own reading of a commit's notes, which temper-serve calls with its log's `say`.
//!
//! - Each note led by `told::MISSED_NOTE` adds to the actor's count and becomes its latest miss, in order.
//! - Each says one line of the node's log, naming the actor, the kind and the position.
//! - A move's note, and a miss's form with no note's byte before it, add nothing and say nothing.
//!
//! The script builds this file as a program. Exit 1 is a broken promise.

use std::process::ExitCode;

use temper_host::told::{MISSED_NOTE, MOVE_NOTE, hear_misses, noted};
use temper_kernel::status::{Missed, MissesHeard};

const ACTOR: &str = "a0000000000000001/Item/one";

fn main() -> ExitCode {
    let first = Missed::CheckpointSkipped {
        position: 12,
        head_at: 1,
    };
    let second = Missed::CheckpointSkipped {
        position: 13,
        head_at: 1,
    };
    let notes = vec![
        noted(MOVE_NOTE, &first.to_bytes()),
        first.to_bytes(),
        noted(MISSED_NOTE, &first.to_bytes()),
        noted(MISSED_NOTE, &second.to_bytes()),
    ];
    let mut said = Vec::new();
    let was = MissesHeard { latest: None, count: 3 };
    let heard = hear_misses(ACTOR, &notes, was, |line| said.push(line.to_owned()));
    let mut broken = Vec::new();
    if heard
        != (MissesHeard {
            latest: Some(second),
            count: 5,
        })
    {
        broken.push(format!("two missed notes on a count of 3 were heard as {heard:?}"));
    }
    let names = |line: &String, position: u64| {
        line.contains(ACTOR) && line.contains("checkpoint_skipped") && line.contains(&format!("position {position}"))
    };
    match said.as_slice() {
        [one, two] if names(one, 12) && names(two, 13) => {}
        _ => broken.push(format!(
            "two missed notes said {said:?} on the node's log, not a line naming each"
        )),
    }
    if broken.is_empty() {
        println!(
            "missed-note: each missed note is counted, kept as the latest and said on the node's log; no other is"
        );
        return ExitCode::SUCCESS;
    }
    for one in broken {
        println!("missed-note: {one}");
    }
    ExitCode::from(1)
}
