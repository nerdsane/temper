//! `temper-sim-app run <request.json>` and `temper-sim-app replay <request.json> <journal.jsonl>`: one app's moves, run in
//! memory over the one step, as docs/app-sim/README.md says. Nothing runs a move yet.

use std::process::ExitCode;

use temper_io::say;

fn main() -> ExitCode {
    say("temper-sim-app: will not run: nothing here runs a move yet");
    ExitCode::from(2)
}
