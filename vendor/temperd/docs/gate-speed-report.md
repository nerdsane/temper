# Making temperd's gate faster

Measured on `arun-worker-04` (16 cores, 61 GB of memory) from branch `gate-speed`, which starts at `770a1a4` on `messaging`. Started November 6, 2026, for Arun Parthiban to decide what to adopt. On November 7, 2026, Arun adopted the build profile and `check_fast.py`. The other proposals have not been adopted.

## The result

The test `messaging_storms_keep_the_audit_clean_and_reach_every_required_path` runs a simulated cluster through 200 seeds, and it took 503 seconds in the unoptimized build every test uses. With `opt-level = 1` on temperd's own crates it takes 11 seconds, and its output matches once thread ids and run times are removed. Debug assertions and overflow checks stay on.

That change, plus running stages side by side, takes the gate from 8,906 seconds to 4,207 from a cold build folder. Every check still runs, and the results match the unchanged gate's. The gate is `scripts/check.sh` on the Messaging branch, the largest gate today. Most of the gate used to run one thing at a time on 16 cores: 91 of its 148 minutes used fewer than 4 cores.

A result cache can take a later run to 1,341 seconds after a Rust-only change and to 826 seconds with no change. It gets there by reusing earlier passes, so those stages do not run again, and that needs a decision from Arun. On a Rust-only change, every model-based test, trace validation and storm stage runs again, and only stages that read nothing but models and scripts are reused. Model-based tests and trace validation are reused only when nothing they read has changed, and that run may not meet the rule that all three kinds of tests keep running in every gate. Without the cache, a merge gate takes 3,933 to 4,207 seconds.

My recommendation has three steps.

1. Adopt the build profile first. It is two entries in `Cargo.toml`, and no test or model file changes.
2. Adopt `scripts/check_fast.py`, and run it beside `check.sh` for a while. Two full runs and 7 runs of its busiest phase are too few to call it stable.
3. Use the cache on working branches, if Arun accepts it there, and run without it before a merge to `main`.

## Terms

| Term | Meaning here |
|---|---|
| Messaging | The layer under development on the `messaging` branch, and the source of the gate measured here |
| Coverage bar | The list of checks Arun set, each of which must come out equal or better |
| Cold, warm | A run from an empty build folder, and a run that reuses an earlier build |
| Storm | A simulation test that runs a seeded cluster with faults and audits the result, 200 seeds in the gate |
| Soak | The same simulation at 5,000 seeds, run by hand |
| Audit | The rule checks a simulation applies to a finished run |
| Probe | A named point in the code that records it was reached |
| TLC | The model checker that visits every reachable state of a model, up to its bounds |
| Compile server | The Apalache process that turns a Quint model into TLC's input, once per search |
| Model 1, Model 2 | The two largest TLC searches: one message with 2 claims and 2 refusals, and three messages with 2 claims and 2 refusals |
| Ownership search | The TLC search of `ownership.qnt` that stops at a 300-second limit, followed by random traces on 4 seeds |
| Race | A TLC search of every order of one short script of events |
| Rule switch | A setting that turns off one rule of a model, after which TLC must report a violation |
| Removal | A race with one rule removed from the model, after which TLC must report a violation |
| Witness | A search for a state that shows a model can reach an interesting case |
| Model-based test | Rust code driven through traces generated from a Quint model, compared at each checkpoint |
| Trace validation | Quint replaying a journal, the record of what a Rust run did, and accepting or rejecting it fact by fact |
| Refinement | Replaying traces of the Messaging model through the ownership and execution models beneath it |
| Planted bug | A bug patched into a copy of the code on purpose, to show which checks notice it |
| Real-time tests | The 34 tests in three test files of `temperd-runtime` that use real threads and real time |
| Lease | The time-limited right of a node to run an actor, which the node must renew |

## Ranked proposals

Times are measured unless the row says otherwise. Load averages are in the section on measurements.

| Rank | Proposal | Time saved, measured | Effort | Risk | Coverage compared with the unchanged gate | Commit |
|---|---|---|---|---|---|---|
| 1 | Run stages side by side with `check_fast.py`, sharing cores through a token pipe, with one compile server | 3,352 s, from 7,559 to 4,207 | Medium. One script, small edits to 11 scripts | Medium. Few repeat runs so far | Equal, or further for the ownership search. Planted bugs: none lost or gained with the token pipe active | `acd4ff9`, `9a28499`, `a1a554d`, `b178fa0` |
| 2 | `opt-level = 1` on temperd's crates, with a `timed` profile that keeps real-time tests unoptimized | 1,347 s, from 8,906 to 7,559 | Small. Two profile entries and the test runner | Low, if real-time tests stay on the `timed` profile | Equal, including every planted bug that still applies | `acd4ff9`, `d55a7c7` |
| 3 | Result cache for stages whose inputs have not changed | Against a warm run of 3,933 s: 2,593 s on a Rust-only change and 3,107 s on no change. Nothing when a model or script changes | Small. One script and one flag | Medium. Reused stages do not run, so a flaky failure in them cannot show, and whether that meets the rules is Arun's call | Logs match, and the reused stages did not run | `9a28499`, `71b78b7`, `44282dd` |
| 4 | Link tests with `lld`, which this machine already has | About 8 s per rebuild (4.1 s against 11.9 s on average), and 12.7 s on a cold build. Rebuilds ran at a load of 11 to 15 | Small. One line of cargo configuration | Low | All tests pass, and outputs match outside the real-time tests | No prototype commit |

Proposals 1 and 2 add up to the 4,207 seconds. The 3,352-second gain was measured with the profile in place. Proposal 3 builds on both. Proposal 4 helps someone iterating on code more than it helps the gate.

Spreading the seeds of the ownership search sits outside the ranking, because it changes which traces run. It costs no measurable time and should improve coverage, as the section on seeds shows.

`check_fast.py` lists the gate's commands a second time, so it and `check.sh` could drift apart. Adopting it should replace one with the other.

`check.sh` runs its tests through `scripts/run_tests.py`. Plain `cargo test` builds the real-time tests with `opt-level = 1`, where the real-load test failed 4 of 8 runs alone, so nobody should use it as a gate. With this line, `check.sh`'s test stage passed from a cold build in 605 seconds at a load of 5 to 7: 372 tests, none failed, 8 ignored, and doc tests passed. `check.sh` has not been run from start to end with it.

## How `check_fast.py` runs the gate

It runs the commands of `check.sh`, with the same bounds, seeds, steps and trace counts, in five phases.

1. Static checks and builds, each in its own build folder.
2. Every test outside the real-time tests, and every search other than the three below, side by side.
3. Model 1 and Model 2, one after the other on every core.
4. The ownership search, alone, because the cores it gets decide how far it reaches.
5. The real-time tests, one at a time, with nothing beside them.

A token pipe is a named pipe holding one token per core. Each piece of work takes the tokens for the cores it will use, the way `make -j` shares job slots. The wait for tokens falls outside each search's time limit. With `GATE_JOBS` unset, the scripts run serially as they did, which a full serial run confirmed.

Worker counts do change under `GATE_JOBS`. Small TLC searches get 4 workers, storage races 8 and storage removals 4, where the unchanged gate gives each search every core. That moves times and depth, as the appendix shows, and finished searches reach the same states. The search `race local reuse` goes from 111 seconds to 184 to 200.

| Phase | Time (s) | Mean busy cores | Mean load |
|---|---|---|---|
| Static checks and builds | 266 | 11.7 | 27.4 |
| Tests and small searches | 1,091 | 13.7 | 18.2 |
| Model 1 and Model 2 | 2,037 | 14.9 | 19.1 |
| Ownership search | 422 | 12.4 | 17.0 |
| Real-time tests | 386 | 2.8 | 3.9 |
| Total | 4,207 | 13.0 | 17.8 |

Model 1 and Model 2 are now the largest cost, at 48% of the run, and they use the machine fully. Running them faster needs more cores or a faster model checker.

## Measurements

| Run | Time (s) | Load before to after |
|---|---|---|
| Unchanged gate, cold | 8,906 | 1.3 to 2.3 |
| New profile, serial, cold | 7,559 | 5.9 to 2.6 |
| New profile, side by side, cold | 4,207 | 7.3 to 1.8 |
| New profile, side by side, warm, no cache | 3,933 | 2.4 to 1.2 |
| With cache, Rust-only change | 1,341 | 1.6 to 3.9 |
| With cache, no change | 826 | 1.2 to 1.7 |

Static checks and builds take longer on a cold folder. Builds now compete with each other and the `timed` profile is one more build, so they take 266 seconds against 126 for the static checks and 76 for the test build. A warm folder takes 20 seconds. The saving comes after the builds.

### What the profile changes

| Test | Unchanged (s) | New profile (s) |
|---|---|---|
| Messaging storm | 503 | 11 |
| Execution storm | 365 | 8 |
| Storage storm | 175 | 5 |
| All tests, cold build plus run, serial | 1,598 | 593 |
| Cold build of the tests, serial | 76 | 176, of which 78 is the `timed` profile |

The storm times come from single runs of the whole test set, at a load of 4.9 to 20.1 on the unchanged build and 3.1 to 15.5 on the new one. Most of that load is the test run. The last two rows are from the full serial gate runs.

Optimizing only the dependencies, SQLite included, gains almost nothing, with the messaging storm at 500 seconds. Optimizing temperd's crates and the dependencies gives the same run time as temperd's crates alone (214 seconds against 217 for the whole test set), for a build of 179 seconds against 121, without the `timed` profile in either.

The 5,000-seed soak, a by-hand command outside `check.sh`, took 290 seconds on the new profile at a load of 8 to 12. An estimate for the unchanged profile is 13,000 seconds, scaled from 521.6 seconds for 200 seeds. It stays outside the gate because the session running this work asked for that, and Arun has not decided.

### TLC

A small TLC run took 15.1 to 15.4 seconds, of which TLC's own search took about 1. A compile server that stays running takes that to 9.9 to 10.1 seconds, at a load of 1.2 to 2.4. Every side-by-side gate run used one server for all its searches.

Worker threads scale well, so the largest searches need them. A search of 1,988,216 states took 113 seconds on 16 workers and 174 on 8, at a load of 2 to 17 that came mostly from the search.

## Coverage, side by side

`scripts/gate_compare.py` compares two runs from their logs, ignoring times and absolute paths. It fails if the second run has no log for a stage of the first, or has a stage that did not exit 0. All six runs passed: the serial run, two full side-by-side runs and three cached runs. A first version of this tool had gaps that a review found, so these results come from the corrected one. The appendix lists every TLC search.

No file under `crates/` or `models/` differs from `770a1a4`, and neither does `Cargo.lock`. The test names, `validate()` calls and audit checks are the same code, and only the profile they build under changed.

| What the bar compares | Unchanged | `check_fast.py` |
|---|---|---|
| Rust tests | 372 passed, 8 ignored, 2 doc tests | Same names and results |
| Static checks | fmt, clippy `-D warnings`, opt-outs, linter, 15 spawn forms. These print little, so the evidence is the same command, a log and exit 0, and the spawn count | Same |
| Scenarios | Storage 55 and 27, Execution 52 and 13, Messaging 63 and 23, all passing | Same counts |
| Model-based tests, Messaging | 1,635 traces, 103,043 checkpoints, 7 and 12 false states noticed | Same |
| Model-based tests, Execution | 72 traces, 4,407 checkpoints, 4 false states noticed | Same |
| Model-based tests, Storage | 42 traces with 3,683 checkpoints, 41 with 2,258, both false states noticed | Same |
| Model-based tests, Ownership | 65 traces, 1,891 checkpoints | Same |
| Distinct traces | Messaging 1,635 of 1,635, Execution 72 of 72, Storage 42 of 42 and 41 of 41, Ownership 64 of 65 | Same counts, and the same traces by hash |
| Trace validation, Messaging | 44 journals, 788 facts, 15 false journals rejected at the false fact, forged checks rejected at fact 9 | Same |
| Trace validation, Execution | 24 journals with 1,507 facts and 7 false, 24 with 855 and 4 false, forged checks rejected | Same |
| Trace validation, Storage | 13 journals with 953 facts and 5 false, 3 faulty runs, 8 with 298 and 6 false | Same |
| Trace validation, Ownership | 19 journals, 694 facts, 5 negative controls rejected | Same |
| Refinement | 200 traces, 200 ownership replays of 1,852 steps, 598 node replays of 2,217 steps | Same |
| Simulation tests | 200-seed storms, audit clean, exact probe lists | Same output once thread ids and run times are removed |
| 5,000-seed soak, run by hand | The record in `docs/simulation.md`: 5,071,390 steps, 62,810 replies, 231,707 never ran, 70,336 unknown, 16 probes never taken | Same numbers, and two runs identical once thread ids are removed |
| TLC, Model 1 | 26,949,544 states, finished | Same states |
| TLC, Model 2 | 116,047,240 states, finished | Same states |
| TLC, Execution's largest search | 1,073,842 states, depth 43 | Same |
| TLC, ownership search | Stopped at its limit at 1,986,414 states | Stopped at its limit at 2,094,184 to 2,524,554 |
| TLC, a violation for every rule switch | 25 of 25, and all 18 removals | Same rules violated |
| Search rates | 25 of 25 rule switches on 4 of 4 seeds, 23 of 24 witnesses fired, 1 covered by a named test | Same |
| Planted bugs, storage, new profile | 21 bugs and a control, 110 results | No bug lost or gained: 94 results identical, 16 differ only in a scratch folder's name |
| Planted bugs, execution, new profile | 35 bugs and a control, 198 results | No bug lost or gained: 179 results identical, 19 differ only in a path |
| Planted bugs, with `GATE_JOBS` set | Compared with the two rows above | No bug lost or gained, and all 110 and 198 results match once scratch paths are removed. Run with `GATE_JOBS` and `GATE_CORES` set, at a load of 1 to 3 at start and end. These checks do not use TLC, whose worker changes are covered by the rule switches and removals |

Three limits apply to this table.

- Messaging has no planted-bug script, so its checks have no such comparison. It is the largest gate.
- Only Messaging's logs name the fact where a false journal was rejected. Storage, Execution and Ownership log that all were rejected, and the bar's "at the same fact" is unverified for them.
- The soak's left column is a record from an earlier commit in `docs/simulation.md`, written November 6, 2026.

Two numbers differ between runs of one search, and both come from races between TLC's workers. The depth TLC reports for a finished search can change while its states stay equal. Model 1 reported 40 and then 39 on the unchanged scripts, and 39 or 40 on the new profile. Model 2 reported 62 or 63 with `check_fast.py` and only 62 in two runs of the unchanged scripts, so the cause of its 63 is inferred. A rule-switch search stops at the first violation it meets, so its state count changes too, and the bar compares which rule it violates.

## Repeat runs

No run of the final design has failed, and the counts are small. An earlier design did fail: running Model 1 and Model 2 side by side stopped Model 1 at its time limit, which is why they now run one at a time. Each bound below is the failure rate that zero failures in that many runs rules out at 95% confidence.

| What repeated | Runs | Failures | Rate ruled out above |
|---|---|---|---|
| Whole gate, final design, nothing reused | 2 | 0 | 78% |
| Model 1 and Model 2, one at a time | 3 | 0 | 63% |
| Phase 2, nothing reused, final design | 7 | 0 | 35% |
| Real-time tests, the whole set | 16 | 0 | 17% |
| Real-load test on the `timed` profile, alone | 30 | 0 | 10% |

Coverage matched the baseline on every run. The real-load test also ran in each of the 16 runs of the set, which makes 46 runs and a bound of 6.3%. These counts are the reason to run `check_fast.py` beside the existing gate before retiring it.

## The cache

`scripts/gate_cache.py` reuses a stage's pass when its key is unchanged. The key is a SHA-256 over the stage's name and command, the contents of every file it may read, the tools, a list of environment variables, the machine's architecture and the checkout's absolute path. Tracked and untracked files count alike, so an uncommitted edit forces a rerun. Only a pass is stored. A second checkout has its own keys, so it never reuses another's results.

Stages that use the simulator depend on the whole tree except `docs/` and Markdown files. The Messaging model stages and the control searches depend only on `models/` and `scripts/`. Watching file opens with `inotifywait` on a private copy showed the scenario, race, end and control stages opening nothing outside those two folders. That check ran at reduced settings (a 120-second limit, and 20 samples on 1 seed for the control searches). The removal stages and Model 1 and Model 2 use the same TLC code and were not watched.

`scripts/gate_cache_check.py` shows that each change forces a rerun, on a copy of the repository.

| Change | Stages that rerun, of 4 sampled |
|---|---|
| A byte added to a model, or to a script | 4 |
| A new uncommitted file in `models/` | 4 |
| A byte added to a Rust file, `Cargo.lock`, `Cargo.toml` or `clippy.toml` | The 2 that use the simulator |
| A byte added to `docs/simulation.md` | 0 |
| A new compiled Python file | 0 |
| `quint`, `java` or `node` reports another version | 4 |
| `rustc` or `cargo` reports another version | The 2 that use the simulator |
| `RUSTFLAGS`, `JAVA_TOOL_OPTIONS` or `MESSAGING_TLC_HEAP` set | 4 |

The heap setting joined the key after the review. It was missing from the prototype's first version.

When a tool version changes, its key changes, so every stage using that tool runs again and the old results stay unused. Apalache and Quint's Rust evaluator under `~/.quint` are hashed too, so a replaced file there forces a rerun with the same version number. Quint's own JavaScript is covered by `quint --version` alone, so replacing it under the same version would go unnoticed.

The tests always run, because some measure real time. The ownership search always runs, because its reach depends on the cores it gets. Static checks and builds always run too, since cargo already reuses their work.

The cache has limits. Of the last 60 commits before this branch, leaving out merges, 41 touched `models/` or `scripts/`, so they rerun everything. Another 16 could reuse the model stages, and 3 could reuse every cached stage. Any edit to any script reruns everything, which is safe and coarser than it needs to be. Running without the cache before a merge to `main` means no check is skipped there, at the cost of the saving on that run.

## Seeds

Quint's random generator is a counter, so a seed is the position where a run starts reading one fixed stream. Each trace starts where the last one stopped, and two runs that reach the same position at a trace's start repeat each other from then on.

The ownership search uses seeds 51 to 54, and this overlap wastes most of it. Over the first 5,000 traces of each, they give 7,340 distinct traces of 20,000, with pairs merging by trace 131 to 1,556. Scaled to the gate, that is an estimate of about 22,300 distinct of its 80,000 traces. Seeds spread by a hash, as `messaging_controls.py` and `messaging_conformance.py` already do, give 20,000 distinct of 20,000. A run of 20,000 samples took 117.7 and 117.8 seconds on seeds 51 and 54, and 118.0 and 119.1 seconds on two spread seeds, at a load of 0.2 to 1.5.

Spread seeds come from a hash of the seed number, with no reference to today's code, so tuning cannot creep in. After changing `MAX_EPOCH` in a copy of the model, seeds 51 to 54 still shared 3,334 to 4,886 of 5,000 traces, at new merge points. Every pair involving a spread seed shared none of 5,000 on both versions of the model, one change being all I tried. The `durable-timers` branch already hashes its seeds in `scripts/timers_seeds.py`, which I read and did not run.

No gate has run with spread seeds, and no planted bug has run on them, so the gain in coverage remains an estimate. Adopting them means rerunning the planted bugs. The search has no violation to find on today's code, so the search-rate check has no rate to compare for it.

## An everyday check

This is a separate option, counted apart from the gate's gains. The full gate still runs before any merge to `main`.

`check_fast.py --only fmt,opt_outs,clippy,determinism,build,cargo_test_free,messaging_models_scenarios` took 34 seconds on a warm build folder, at a load of 9 to 13. It runs the static checks, the 345 tests outside the real-time tests, the 200-seed storms among them, and the 86 Messaging scenarios.

Model-based tests, trace validation, the TLC searches and the real-time tests run only in the full gate, so this check cannot stand in for it. Its use is a quick answer while someone is working on a change. A cold build folder would take longer, and I did not time that.

## What did not help

| Idea | Measured result |
|---|---|
| Model 1 and Model 2 side by side on 8 workers each | Model 1 hit its 1,200 s limit at 16,436,329 of 26,949,544 states |
| More threads in `quint run` | 118.6 to 119.4 s for 20,000 samples at 1, 2, 4 and 8 threads, and 38 to 40 s for 400 written traces, at a load of 6 to 9. The traces did not change |
| Nextest 0.9.151, added after this report with Arun's approval | The 345 tests outside the real-time tests took 11.3 to 11.4 s against about 13 s for `run_tests.py`, with doc tests included in the 13 s. Each took about 14 s in total, over 3 rounds at a load of 5 to 7. The same tests passed. Real-time tests must stay one at a time, so nextest has nothing more to gain |
| Optimizing only dependencies | Messaging storm 500 s against 503 s |
| `opt-level = 1` on the real-time tests | The real-load test failed 4 of 8 alone at a load of about 10, against 0 of 8 unoptimized |
| JVM settings on a 1,988,216-state search | ParallelGC 108 s, a 24 GB heap with it 106 s, off-heap fingerprints 119 s, against 113 s |
| TLC's `IStateQueue=StateDeque` setting | 102 s, and it changed reported depth from 57 to 83, so it fails the bar |
| JVM settings on Model 1 | ParallelGC with a 24 GB heap took 1,064 s in one run at a load of 2 to 19, inside the 970 to 1,166 s of the default settings. Same states, depth 39 |
| Sharing a build folder between checkouts | Rejected as unsafe. A second copy of the tree rebuilt in 0.4 s against 119.5 s cold, at a load of 14 to 17, because both `git archive` copies had the same file times. Real worktrees were not tried. On a tiny test crate, a second copy with different source and older file times ran the first copy's program with no warning, so a gate could pass on the wrong code |

## What was not measured

- `mold` and `sccache`, which are not installed. I did not try to install them.
- The Timers gate. The prototype lives on the Messaging history, and it has not run on `durable-timers`.
- Class data sharing for the JVM, and reusing compiled TLA+ between runs. A small run spends about 9 seconds outside TLC's search, so both could matter.
- Splitting `drive-messaging` across processes inside one stage.
- A larger machine. Going from 8 to 16 workers gave 1.54 to 1.59 times the speed on the 1,988,216-state search. A guess from that, with no measurement behind it, is about 1.5 times again from 32 cores.
- Running real-time tests pinned to some cores beside other work. That phase averages 2.8 busy cores, so it could save up to about 386 seconds, by estimate, and it risks the failures in the first finding below.

## Findings outside the speed work

None of these has been fixed.

1. A live node can lose its lease under the real-load test. `real_load_with_a_node_killed_starts_each_handler_at_most_once` has no limit on its send rate, so its load grows with code speed, from 79,000 to 85,000 sends unoptimized to 3.1 to 4.1 million in the runs recorded here at `opt-level = 1`. A later retest found those counts are not typical: most runs sent 220,000 to 400,000, and the high counts it logged are almost all refusals from a node that had already stopped. In an instrumented run, a surviving node reported `lease expired` while its longest core step was 28 ms. The failures take two forms, `NeverRan(Refused(ShuttingDown))` and `message N has not ended`. With three copies at once at a load of 44.6, the unoptimized build failed 4 of 12, 2 of each form. At `opt-level = 1`, 4 of 8 alone failed with the first form, and 4 of 12 at three at once with the second. One instrumented run showed node 2 stopping and the test passing, so the test may only fail when the stopped node is node 1. I inferred that from that run, and I have not traced why renewal falls behind. This has since been traced and fixed: see Lease loss under load in [messaging.md](messaging.md).
2. Model 1 sits close to its time limit. Against a limit of 1,200 s it took 1,098 and 1,166 s on the unchanged scripts, and 970 to 1,129 s in four runs on the new profile. A busy machine could fail the gate for a reason unrelated to the code.
3. Seven planted bugs no longer apply, and neither planted-bug script is part of `check.sh`. `marker-survives-restart` no longer compiles, and it stops `planted_bugs.py` when reached. `join-running-check`, `keep-failed-sends`, `cancel-keeps-running`, `fixed-request-limit`, `no-queue-limit` and `starved-timers` no longer match the source, which stops `execution_planted_bugs.py` before it starts. These seven were left out of the comparison above, so they are untested on either build.
4. Messaging has no planted-bug script.
5. The ownership search's seeds repeat much of their work, as the section on seeds shows.
6. `check.sh` runs the 200-seed storms and leaves the 5,000-seed soak as a command to run by hand. Three planted bugs get past the storms and reach the soak: `reuse-after-other-owner` and `unload-keeps-uploading` in storage, and `wakeup-past-refused-close` in execution. Written or model-based tests in the gate also notice all three, so the gate still catches them today.
7. `crates/s3/tests/real_s3.rs` passes as a no-op unless `TEMPERD_S3_TEST_BUCKET` is set at build time.
8. `--n-threads=2` in the gate's `quint run` commands has no effect on time.
9. The planted bug `commit-on-core` goes unnoticed on both builds, as `docs/execution.md` records.

## Surprises along the way

My first gate design failed, because 8 workers cannot finish Model 1 inside its limit, and my first `check_fast.py` reserved 2 cores for each Quint process, which uses one. My first cache key counted Python's compiled files. That mistake could only force extra reruns, and it hid most of the saving until I fixed it. The first file-read check also saw a planted-bug run copying the worktree, so I redid it on a private copy.

A review of this report's first draft found more. The draft called outputs byte-identical without saying what had been removed from them, and it claimed that no parallel run had failed. It also credited the planted-bug results to the side-by-side script, though those runs had no token pipe, so I ran them again with one. Distinct trace counts were missing from the draft, so I measured them. `gate_compare.py` was also missing exit-code and missing-log checks, and it merged different model files into one name.

## Commands to reproduce

Set up the tool environment. `check_fast.py` uses `scripts/gate_bin/quint` to add `--server-endpoint=localhost:${TLC_TEST_PORT:-18830}` to `verify`.

    git checkout gate-speed
    python3 scripts/gate_stages.py /tmp/base                         # check.sh's commands, one log per stage
    python3 scripts/check_fast.py --out /tmp/fast                    # the prototype gate
    python3 scripts/check_fast.py --out /tmp/cached --cache /tmp/c   # with the cache, run twice
    python3 scripts/gate_compare.py /tmp/base /tmp/fast              # coverage against a run of check.sh
    python3 scripts/gate_cache_check.py                              # each change forces a rerun
    python3 scripts/run_tests.py --lane free                         # tests outside the real-time tests
    python3 scripts/seed_overlap.py --model models/ownership.qnt --init init \
        --step simulationStepWithGiveUp --traces 5000 --steps 80 --threads 2 \
        --seeds 51 52 53 54 --spread 4 --spread-from 51 --jobs 4

To time the baseline, run `gate_stages.py` from a checkout of `770a1a4`. The planted bugs run with `python3 scripts/planted_bugs.py --work DIR` and `python3 scripts/execution_planted_bugs.py --work DIR`, each with `--only` naming the bugs that still apply, because of the third finding. Setting `GATE_JOBS` and `GATE_CORES` around them exercises the side-by-side code. The soak is `temperd-dst soak-messaging 5000 1500`. The linker comparison sets `RUSTFLAGS="-C link-arg=-fuse-ld=lld"`.

Throwaway scripts off the branch produced the JVM, linker, real-load, distinct-trace and shared-folder numbers.

## Appendix: every stage and every search

Stage times, with the load average before and after each stage. The stages of the unchanged gate and the serial run follow one another, so their times add up to the totals above. The prototype's stages overlap, so its total is the run's length.

| Stage | Unchanged (s) | Load | New profile, serial (s) | Load |
|---|---|---|---|---|
| fmt | 0.7 | 1.3 to 1.4 | 0.7 | 5.8 to 5.8 |
| clippy | 45.2 | 1.4 to 4.0 | 54.9 | 5.8 to 5.9 |
| opt_outs | 0.6 | 4.0 to 4.0 | 0.6 | 5.9 to 5.6 |
| determinism_all_targets | 46.1 | 4.0 to 4.9 | 55.3 | 5.6 to 5.1 |
| determinism_default | 32.3 | 4.9 to 3.9 | 34.2 | 5.1 to 3.9 |
| spawn_forms | 1.3 | 3.9 to 3.9 | 1.3 | 3.9 to 3.8 |
| cargo_test | 1,598.1 | 3.9 to 1.8 | 592.6 | 3.8 to 2.5 |
| conformance | 90.0 | 1.8 to 2.6 | 122.8 | 2.5 to 2.5 |
| storage_models | 309.0 | 2.6 to 7.8 | 298.9 | 2.5 to 5.4 |
| storage_conformance | 364.7 | 7.8 to 2.1 | 346.0 | 5.4 to 2.4 |
| execution_models | 300.0 | 2.1 to 11.7 | 301.4 | 2.4 to 10.8 |
| execution_conformance | 495.7 | 11.7 to 2.4 | 482.7 | 10.8 to 2.2 |
| messaging_models | 3,988.2 | 2.4 to 1.5 | 3,821.5 | 2.2 to 1.5 |
| messaging_controls | 150.1 | 1.5 to 7.6 | 148.8 | 1.5 to 6.7 |
| messaging_refinement | 599.9 | 7.6 to 2.8 | 597.5 | 6.7 to 2.0 |
| messaging_conformance | 884.3 | 2.8 to 2.3 | 700.0 | 2.0 to 2.6 |
| Total | 8,906.2 | | 7,559.2 | |

Every search that runs to its end or to its time limit, from the baseline and the cold prototype run. The result is the same on both sides of each row. TLC logs depth only for some searches. A time after the change can be longer, because a search has fewer workers and shares cores with other work in phase 2.

| Search | States before | Depth before | Time before (s) | States after | Depth after | Time after (s) | Result |
|---|---|---|---|---|---|---|---|
| race replaced owner | 6,046 | - | 16 | 6,046 | - | 11 | finished |
| race listing gap | 423 | - | 15 | 423 | - | 10 | finished |
| race dead claimant | 109,176 | - | 19 | 109,176 | - | 16 | finished |
| race claim after its sender died | 20,709 | - | 16 | 20,709 | - | 12 | finished |
| race local reuse | 1,988,216 | - | 111 | 1,988,216 | - | 200 | finished |
| race fence during an await | 50 | - | 14 | 50 | - | 9 | finished |
| race ticket added during a check | 20 | - | 13 | 20 | - | 10 | finished |
| race message during closing | 7 | - | 14 | 7 | - | 9 | finished |
| race reload beside leftover work | 29 | - | 14 | 29 | - | 9 | finished |
| race error behind an upload | 19 | - | 14 | 19 | - | 10 | finished |
| race lost claim during a load | 9 | - | 14 | 9 | - | 9 | finished |
| race failed handler beside a capture | 4 | - | 14 | 4 | - | 9 | finished |
| race commits against the log limit | 110 | - | 13 | 110 | - | 9 | finished |
| model 2 max epoch 2 | 1,073,842 | 43 | 61 | 1,073,842 | 43 | 200 | finished |
| race break beside a delivered frame | 7 | - | 15 | 7 | - | 13 | finished |
| race time limit beside a live attempt | 12 | - | 15 | 12 | - | 13 | finished |
| race fence during a run | 5 | - | 15 | 5 | - | 11 | finished |
| race fence before a start, refusal | 13 | - | 15 | 13 | - | 12 | finished |
| race fence before a start, error | 13 | - | 15 | 13 | - | 11 | finished |
| race two messages at once | 52 | - | 15 | 52 | - | 11 | finished |
| race break with a waiter | 13 | - | 15 | 13 | - | 13 | finished |
| race actor that keeps moving | 12,915 | - | 16 | 12,915 | - | 13 | finished |
| race message for another owner | 6 | - | 15 | 6 | - | 11 | finished |
| race stale route with nothing moving | 7 | - | 15 | 7 | - | 11 | finished |
| race full node named by the record | 7 | - | 15 | 7 | - | 11 | finished |
| race refusal on a send with a caller | 5 | - | 15 | 5 | - | 11 | finished |
| race partition under a handler's send | 10 | - | 15 | 10 | - | 11 | finished |
| race full mailbox on a handler's message | 5 | - | 15 | 5 | - | 12 | finished |
| race full mailbox on the helper's send | 61 | - | 15 | 61 | - | 11 | finished |
| race failed load on the helper's send | 3 | - | 15 | 3 | - | 11 | finished |
| race give-up beside its own claim | 14 | - | 15 | 14 | - | 10 | finished |
| race give-up then a claim | 6 | - | 15 | 6 | - | 10 | finished |
| messaging one message, 2 claims, 2 refusals | 26,949,544 | 40 | 1098 | 26,949,544 | 39 | 1114 | finished |
| messaging_placement two messages, 2 claims, 2 refusals | 523,808 | 34 | 15 | 523,808 | 34 | 11 | finished |
| messaging_placement three messages, 2 claims, 2 refusals | 116,047,240 | 62 | 855 | 116,047,240 | 62 | 912 | finished |
| everySendEnds with two messages | 523,808 | - | 49 | 523,808 | - | 100 | finished |
| ownership with evict and giveUp | 1,986,414 | - | 303 | 2,235,003 | - | 303 | stopped at its limit |

Every rule switch and the rule TLC reports it breaking, identical on both sides.

| Rule switch | Rule broken |
|---|---|
| messaging RESEND_AFTER_BREAK | atMostOnce |
| messaging RESEND_ON_LIMIT | oneLiveCopy |
| messaging RESEND_UNKNOWN | atMostOnce |
| messaging REFUSE_AFTER_START | refusedNeverRan |
| messaging REFUSE_AFTER_START | retryMeansNotRun |
| messaging REUSE_ID | okMeansHandled |
| messaging NO_END_ON_BREAK | waitHasLifeline |
| messaging NO_REFUSAL_LIMIT | attemptsBounded |
| messaging ACCEPT_ANYWHERE | ranOnOwner |
| messaging KEEP_ROUTE | refusalsNeedAMove |
| messaging KEEP_RECORD_WHEN_FULL | noBounce |
| messaging RETRY_WITH_CALLER | callerEndsAtOnce |
| messaging NO_BUDGET | budgetBounded |
| messaging GIVE_UP_BLIND | recordOutlivesHolder |
| messaging GIVE_UP_RAISES_EPOCH | everyEpochClaimed |
| messaging FULL_WAITS_WITHOUT_BUDGET | fullEndsWithoutBudget |
| messaging FULL_ENDS_HELPER | helperWaitsOutFull |
| messaging HOOK_WAITS | hookEndsAtOnce |
| messaging_placement NO_LOADED_LIMIT | loadedBounded |
| messaging_placement PASS_WITHOUT_PROOF | noPassWithoutProof |
| messaging_placement DRAIN_HOLDS_CALLER | drainEnds |
| messaging_placement DRAIN_NO_BUDGET | drainEnds |
| messaging_placement IGNORE_FULL_FLAG | waitOnlyWithFlag |
| messaging_placement WAIT_FIRST | waitOnlyWhenAllFull |
| messaging_placement STOP_KEEPS_SENDS | stopEndsSends |

The 18 removals, each a race with one rule removed, each report the same rule on both sides.

## Since this report

Added on November 8, 2026, at step 10 of Messaging. The report above stands as measured at `770a1a4`, and these change its findings:

- Finding 3: all seven stale planted bugs apply and are measured again. Timers' changes fixed four. `no-queue-limit` and `starved-timers` needed new patterns. `marker-survives-restart` is now planted in the simulator's restart, as a harness patch. A bug that does not compile now fails its script's run and gets no row, and a timeout kills the whole process group.
- Finding 4: Messaging has a planted-bug script with 76 bugs, in `docs/messaging.md`. Its first run found 8 bugs nothing caught or only a probe list noticed, and each now has a test.
- Timers came into the speedups at `ece0351`. `check.sh` and `check_fast.py` agree there on all 17 stage groups and 518 tests, and again at `ec92879` on all 17 and 555 tests, with Timers step 9 included. `check_fast.py` took 3,925 s there and `check.sh` 8,367 s, on different machines, so those two times do not compare.
