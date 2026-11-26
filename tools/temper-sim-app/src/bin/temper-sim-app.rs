//! `temper-sim-app simulate`: one simulation request on standard input, its answer on standard output
//! (S-READ-10, docs/design/sim-anywhere.md section 8). The node's shell runs this as a process apart from serving (C-15),
//! and what it answers is `temper_simulate::answer`'s, which the simulator's front runs in its own process.

use temper_io::{ExitCode, arguments, read_bytes, say};

fn main() -> ExitCode {
    let args = arguments();
    let [command] = args.as_slice() else {
        say("usage: temper-sim-app simulate < request.json");
        return ExitCode::FAILURE;
    };
    if command != "simulate" {
        say("usage: temper-sim-app simulate < request.json");
        return ExitCode::FAILURE;
    }
    let Ok(request) = read_bytes("/dev/stdin") else {
        say("temper-sim-app: standard input can't be read");
        return ExitCode::FAILURE;
    };
    say(&String::from_utf8_lossy(&temper_simulate::answer(&request)));
    ExitCode::SUCCESS
}
