# Red

One meaning (S-VERIFY-05). The real machine ran under the simulator at the commit below, where nothing yet ran the step over solver terms or the explorer's replay over a real app, and a machine told no watch what it decided. Each scenario failed on its own assertion. On `fixture_readings_match_the_key` the machine's own reading already matched the key on 30 seeds in a row, so what failed there is the replay.

scenario=a_second_meaning_fails_the_run seed=1 commit=019e43a4bc2a0032081ffe59eb5ca620e067c5d5 assertion=a decrement that stops at 0 went uncaught over 8 seeds from 1, 0 moves compared
scenario=fixture_readings_match_the_key seed=1 commit=019e43a4bc2a0032081ffe59eb5ca620e067c5d5 assertion=the explorer's replay read 0 of 23 listed moves

## Left out until it can pass

`terms_and_values_agree_on_every_move`, as it stands at a661565a, with its red there (`seed=1`, "the machine answered 1 moves that reached the step, and the invariant compared 0"). It holds the two readings to agreement on every move the simulator drives. With the code built they never parted on any seed tried, but it asks for 20 applied and 20 refused answers in 20,000 transitions under the default fault rates, and about half the seeds answer too few: of seeds 0 to 39, 19 ended "the run drove too little" (2 to 19 applied, the calls dying with their nodes). No code it runs can change that, and a scenario is not the builder's to edit. Its author settles that bar and brings it back with a new red. Tried on a throwaway copy, its sibling's `options.rates` (each fault at 1) gave 48 of 48 seeds passing, in about 5 seconds a seed against 25.

## Known to fail past the gate's seeds

`fixture_readings_match_the_key` fails seed 245 of 1000, at transition 594: "line 16 of the key, close []: the machine said Refused { reason: UndeclaredAction }, and the key applied". It is the scenario's own race, in `FixedList`: a probe sent while a commit is unread can be answered after that commit is read, and `heard` then takes the probe's answer for the next line's. Seeds 0 to 199, the gate's, pass. Tried on a throwaway copy, skipping the answer to a probe passes seed 245. It is its author's to change.

## For the builder

Unfinished at that commit, for you to fill in: `compare_move` and `replay_moves` in `crates/temper-check/src/one_meaning.rs`; `MachineFrom::machine` handing `T::watch()` to its machine, and `MoveMachine` telling that watch each move it decides, with the records it decided on and what the step gave (`MoveWatch` in `crates/temper-kernel/src/commit.rs`).

The app and the key are Rust text, `SPEC` in `fixture_app.rs` and `KEY` in `fixture_key.rs`, the one copy of each: this crate may compile only Rust and its binary reads no file. The gate's Quint comparison takes that text from between the quotes and writes it beside the library.

`fixture_readings_match_the_key` runs with duplicated messages off: with them on, a request ran twice and the key's next record no longer held, because a key dedups nothing yet (S-COMMIT-03). So nothing here compares a repeat under its key.

## Not here

- The policy encoding against Cedar, on every request: `temper-policy` and a policy request are not on main, so no scenario can compile against them without a second design of them. It waits on the policy-engine unit (C-07's default for a machine not yet built).
- What a scenario can't run, since its binary takes nothing from the OS but its arguments and exit code: the official Quint simulator's reading of the fixture app against its key, Quint traces and paths as Quint tests, the evaluator against a real solver, Stateright and TLC on the corpus, and Ethos and Logos. Those are gate checks.
