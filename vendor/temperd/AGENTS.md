# Working on temperd

temperd is a virtual actor library for Rust whose saved state lives in an object store: S3, or Postgres through `docs/postgres.md`. This file is for agents and people changing it. It says how work is done here, and each rule names the file that enforces or explains it.

Layers, bottom up: Ownership, Storage, Execution, Timers, Messaging, Actor API. Each has a page in `docs/`, formal models in `models/` and scripts in `scripts/`.

## The order of work

A change to how a layer behaves goes through these steps in order. A change to tests, docs or scripts alone skips to step 4.

1. **Change the formal model first.** The Quint files in `models/` are the specification. Add the rule, a property that states it, and a switch that removes the rule.
2. **Show the property can fail.** With the switch on, TLC must report the property violated. A property with no failing control proves nothing.
3. **Change the Rust.**
4. **Add a test that fails without the change.** Put the bug back, run the test, and see it go red. Say in your report that you did.
5. **Run the checks** below.
6. **Update the layer's page in `docs/`**: results, what the tests leave out, limits.

If the code has to differ from the plan or the model, write that down in the layer's page under "How the code differs from the plan". Don't loosen an existing model rule or property to make a search pass. If one really is wrong, say so and say what replaces it.

## Code rules

- **A core does no I/O.** Each layer's core is a state machine, such as `Ownership::step(now, event) -> Vec<Effect>`: no clock reads, no tasks, no network. The runtime and the simulator both drive the same core.
- **The determinism linter passes with no opt-outs.** `scripts/check_opt_outs.sh` allows exactly two, both in `crates/runtime/src/spawn.rs`. A third is a decision for a person. The linter also covers the lower crates' test targets, so `std::thread::sleep`, `std::process::id` and the like fail there too. Wait with the test file's own helper.
- **Nothing the simulator runs may depend on `temperd-runtime`.** `check_opt_outs.sh` checks this for `temperd-execution`, `temperd-messaging`, `temperd-dst` and `temperd-simdisk`.
- **Lints are errors.** `unsafe` is forbidden, missing docs are denied, and every Clippy group runs with `-D warnings` (`Cargo.toml`). Production code propagates errors or documents a proven invariant at the exact site; `unwrap`, `expect` and `panic` are for tests (`clippy.toml`).
- **A rare branch gets a probe.** Declare it with `probes!` (`crates/probe`). Storm tests require the probes no run took to equal a written list, `NEVER_TAKEN`, so a change that makes a storm stop reaching a branch fails. If you edit that list, say which paths a storm no longer reaches. See `docs/simulation.md`, "Code probes".
- **Each core has a `validate`** that the harness calls after every step. A new invariant on a core's state goes there.
- **Use `btree_map` for protobuf maps.** `map` encodes in random order, so the same run leaves different bytes.

## Tests

- **Don't run plain `cargo test`.** Use `python3 scripts/run_tests.py`. A simulator run must own SQLite's process-wide state, so each test gets its own process. Tests with real threads and real time need the unoptimized `timed` profile and run one at a time, because their load depends on how fast the code runs.
- **A new test file that uses real threads or real time** goes in `TIMED` in `scripts/run_tests.py` and in `BUILD_TIMED` in `scripts/check_fast.py`.
- **Never add `#[ignore]`, raise a time limit, or widen an assertion to get a green run** without saying so in the PR. A reproducer for a known open bug may be `#[ignore]`d, with the reason beside it.
- **A test that waits must have a limit.** `run_tests.py` has none, so a test that hangs makes the gate hang instead of fail.
- **Copies of a real-time test running side by side need their own `TMPDIR`.** Some name scratch directories from the clock and collide.
- **A failing seed is a finding.** Keep the seed and the schedule, and report it even if a rerun passes.

## Running the checks

Needs Rust 1.95 or newer (v2 builds on 1.99.1), Python 3, Quint 0.33.1, Java for TLC, and the determinism linter (`cargo determinism setup`, see `determinism/linter/README.md`). The linter builds on a pinned nightly. If your machine doesn't have it, the linter didn't run: say so, and don't call the gate green.

```sh
ulimit -Sn 524288     # the real-thread tests open many files

# While working: static checks, the tests outside real time, the Messaging scenarios
python3 scripts/check_fast.py --out DIR --only fmt,opt_outs,clippy,determinism,build,cargo_test_free,messaging_models_scenarios

# Before asking for a merge: the whole gate, on the exact head
python3 scripts/check_fast.py --out DIR
```

- **The gate is `scripts/check_fast.py`.** It runs the checks of `scripts/check.sh` with the parallel parts in parallel. It stops after a phase with a failure, so one red stage can hide later ones. Read `DIR/stages.jsonl` for each stage's exit code and `DIR/STAGE.log` for its output.
- **A new check goes in all three:** `scripts/check.sh`, `scripts/check_fast.py` and `scripts/gate_stages.py`.
- **A soft file limit of 1,024**, which a non-interactive shell often has, makes `a_thousand_loaded_actors_all_answer` fail with `Refused(Fenced)`.
- **TLC binds port 8822**, so the scripts that call it directly run one at a time on a machine. `check_fast.py` starts its own compile server on `TLC_TEST_PORT`.
- **A loaded machine changes what the real-time tests find.** Run them with nothing beside them, as the gate does.

**The Postgres store has its own tests, and they are outside the gate.** They need Docker. Run them with `scripts/postgres_tests.py`, which starts and removes its own container and sets `TEMPERD_POSTGRES_URL`. `docs/postgres.md` says which test files and apps to run, what the results were, and what they leave out. Change anything under `crates/postgres` and run them.

Not in the gate, so nothing runs these unless you do:

| What | Command | When |
| --- | --- | --- |
| Messaging's longer searches, Model 2's three messages among them | `scripts/messaging_models.py --only long` | When Messaging's rules change. Over an hour. |
| Actor API whole-model searches and controls | `scripts/api_models.py`, `scripts/api_controls.py` | When those models change. About 8 hours. |
| The 7(c) deploy model, the boot counter model | `scripts/api_deploy_7c.py`, `scripts/boot_model.py` | When they change. |
| Planted bugs | `scripts/planted_bugs.py`, `scripts/{execution,timers,messaging,actor}_planted_bugs.py`, each with `--work DIR` | After changing a layer's checks or its rules. Hours. |
| Seed sweeps | `temperd-dst soak`, `soak-execution`, `soak-messaging`, `scripts/actor_soak.py` | After changing a storm or a core. |
| LocalStack | `scripts/localstack_tests.py --contract --test localstack --test localstack_faults --test localstack_size --test localstack_load --out DIR` | After changing anything that talks to the store. |
| Postgres | `scripts/postgres_tests.py --smoke` starts a Postgres 16 container, connects once and removes it. `scripts/postgres_tests.py --test [PKG/]FILE ... --out DIR` runs test files against it, one test per process. | After changing anything that talks to Postgres, or the runner. Needs Docker. |
| The bank, end to end | `apps/bank-actor/run_e2e.py`, `apps/bank-actor/run_machines.py` | Before a merge that changes the runtime, Messaging or the Actor API. |
| Real S3 | `scripts/real_s3_tests.py` | Has never run. Don't run it without the owner's word. |

## What a result does and doesn't show

- **LocalStack imitates S3.** A pass there isn't evidence about AWS, and a time there says nothing about real storage.
- **Loopback isn't a network.** The bank's run across machines goes through ssh tunnels, so it isn't a test of one either.
- **A search covers the bounds it ran with.** Give the bounds, the distinct states and the time. A search stopped by its time limit found no violation in what it reached, and no more than that.
- **Random search on one seed says little.** A biased search once hid two rule removals that 1 seed of 4 found (`scripts/messaging_controls.py`).
- **Planted bugs that nothing noticed are listed** in `docs/simulation.md` and the layers' pages. Add to those lists; don't trim them.

## Reporting

- **Read results from the raw files,** not from a summary line or an exit code alone.
- **Name the commit each number came from.** A number measured on a branch before a merge isn't a number for `main`.
- **Say what you didn't check,** in its own list. Include checks you couldn't run and why.
- **Separate what you measured from what you inferred** from reading code.
- **Mark assumed decisions as assumed.** A design decision belongs to the owner. If you had to pick one to keep going, say which and where it's built in, so it can be reversed.
- **In docs, "model" means a formal model.** Define a term before using it, and write plainly.

## Git

- Work on a branch and open a pull request. Don't push to `main`, force-push, or merge your own pull request: the owner merges.
- A commit subject is one sentence saying what changed, such as "Retry a timer entry that hears S3's 409, and change nothing else". The body says why.
- A pull request says what it changes for a caller, what was run on which head, and what wasn't. If it merges before its gate ends, it says so, the run finishes on that head, and anything red gets a follow-up pull request.
- Don't delete or rewrite another agent's branch, worktree or results.
