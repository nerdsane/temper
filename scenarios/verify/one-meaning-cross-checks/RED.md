# Red

One meaning (S-VERIFY-05). The real machine ran under the simulator at the commit below, where nothing yet ran the step over solver terms or the explorer's replay over a real app, and a machine told no watch what it decided. Each scenario failed on its own assertion. On `fixture_readings_match_the_key` the machine's own reading already matched the key on 30 seeds in a row, so what failed there is the replay.

scenario=a_second_meaning_fails_the_run seed=1 commit=019e43a4bc2a0032081ffe59eb5ca620e067c5d5 assertion=a decrement that stops at 0 went uncaught over 8 seeds from 1, 0 moves compared
scenario=fixture_readings_match_the_key seed=1 commit=019e43a4bc2a0032081ffe59eb5ca620e067c5d5 assertion=the explorer's replay read 0 of 23 listed moves

## Two scenarios changed after that red

Both ran again at the commit below, with the code behind them put back to unfinished: a machine tells its watch nothing, and `replay_moves` walks nothing. Each failed on its own assertion. The commit after these lines puts that code back byte for byte. So they show that each can fail on what it is for, and not a run before the code was first written. They ran on a build workspace through `ws-run`.

scenario=terms_and_values_agree_on_every_move seed=1 commit=9f8a936dd7766098c378546062e821a704556e91 assertion=transition 89: the machine answered 1 moves that reached the step, and the invariant compared 0
scenario=fixture_readings_match_the_key seed=1 commit=9f8a936dd7766098c378546062e821a704556e91 assertion=the explorer's replay read 0 of 23 listed moves
scenario=fixture_readings_match_the_key seed=245 commit=9f8a936dd7766098c378546062e821a704556e91 assertion=the explorer's replay read 0 of 23 listed moves

`terms_and_values_agree_on_every_move` holds the two readings to agreement on every move the simulator drives. With a draw for a fault on every move it asked for 20 applied and 20 refused answers in 20,000 transitions, and of seeds 0 to 39, 19 ended "the run drove too little" (2 to 19 applied, the calls dying with their nodes), so it stayed out of the tree. It now has two moves between draws (`Options::work_between_faults`) and 40,000 transitions. The bar, every fault kind and each kind's weight are as they were. Measured over seeds 0 to 999 at 20,000 transitions: at 1 between draws 59 seeds still fell short; at 2 none did, a median seed took 62 faults that did harm, and 6 seeds took none, because they reached the bar first; at 7 none fell short either, but 3 of the 12 seeds looked at took no such fault, so 2 is what this keeps.

`fixture_readings_match_the_key` had a race of its own, in `FixedList`: a probe sent while a commit is unread could be answered after that commit is read, and `heard` took the probe's answer for the next line's. Seed 245 failed that way at transition 594: "line 16 of the key, close []: the machine said Refused { reason: UndeclaredAction }, and the key applied". A probe's answer now says nothing of any line, and every check of a line stands. Its line above makes every run try that seed.

## For the builder

Unfinished at that commit, for you to fill in: `compare_move` and `replay_moves` in `crates/temper-check/src/one_meaning.rs`; `MachineFrom::machine` handing `T::watch()` to its machine, and `MoveMachine` telling that watch each move it decides, with the records it decided on and what the step gave (`MoveWatch` in `crates/temper-kernel/src/commit.rs`).

The app and the key are Rust text, `SPEC` in `fixture_app.rs` and `KEY` in `fixture_key.rs`, the one copy of each: this crate may compile only Rust and its binary reads no file. The checks' Quint comparison takes that text from between the quotes and writes it beside the library.

`fixture_readings_match_the_key` runs with duplicated messages off: with them on, a request ran twice and the key's next record no longer held, because a key dedups nothing yet (S-COMMIT-03). So nothing here compares a repeat under its key.

## Not here

- The policy encoding against Cedar, on every request: Cedar's door is on main now, but the prover's encoding of policy is not, so there is nothing yet to compare it with. It waits on that encoding (C-07's default for a machine not yet built).
- What a scenario can't run, since its binary takes nothing from the OS but its arguments and exit code: the official Quint simulator's reading of the fixture app against its key, Quint traces and paths as Quint tests, the evaluator against a real solver, Stateright and TLC on the corpus, and Ethos and Logos. Those are for the checks.
