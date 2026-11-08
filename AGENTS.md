# Rules for agents building Temper v2

Read this before you change anything. What v2 promises is in SPEC.md, kept outside this repo at the path in `TEMPER_V2_SPEC`.

## The rule

Everything you build is checked against SPEC.md, the formal models and deterministic simulation (DST), and then used by QA agents as v2's users would use it. Unit tests count for nothing and do not land. No agent grades its own work: scenarios, code, the DST audit and QA come from different agents.

## What you build from

- Every agent reads `docs/ARCHITECTURE.md`: it says where each thing lives. `docs/VERIFICATION.md` says how a promise counts as met.
- Your unit's SPEC entries, SPEC section 0 ("How to read this") and your area's formal model under `models/<area>/` are the whole truth for your work. Read nothing else kept beside SPEC: those files keep options Sesh turned down and plans that later changed.
- An entry's Why, Keeps and Avoids lines explain it and add nothing to it. Don't open anything they or its Sources line cite.
- Section 0's authority order is for the lead, not for you.
- If your entries, section 0 and the model seem to conflict, or an entry is unclear, stop: return `cannot_as_specified` and say what conflicts. Don't settle it yourself. The lead fixes SPEC or the model, with Sesh's approval.

## Red before green

1. Write the DST scenarios for your unit's SPEC IDs first, including the v1 defects those IDs name.
2. Run them. Each must fail on an assertion because the behaviour is missing. A compile error or a crash elsewhere is not red.
3. Commit the scenario and run `temper-v2 dst <scenario> --seed <n>`. Record each failure (scenario, seed, assertion, commit) in the scenario's `RED.md` before writing the code: paste the line `dst` prints, `scenario=<name> seed=<n> commit=<sha> assertion=<text>`. A line counts only if `dst` really failed there and the commit is an ancestor of the green commit, so never rebase: `push` merges main in, and the red commit stays.
4. Build until the scenarios pass on many seeds. A scenario that never failed counts for nothing.

## What DST means

DST is the TigerBeetle VOPR and FoundationDB standard:
- **The real production code.** Several whole v2 nodes run in one process, from the same crates and functions as the release build.
- **Fakes only at the I/O boundary.** Network, disk, clock, randomness and task scheduling go through the kernel's I/O traits.
- **One thread and one seeded scheduler.** The same seed on the same commit gives a bit-identical trace.
- **Simulated time** that jumps forward.
- **Faults chosen from the seed while the system runs.** Crashes and restarts (mid-append too), partitions, packet loss, delay, reordering and duplication, disk faults and clock skew, kept on during recovery.
- **Randomized workloads from the seed.**
- **Checks inside each node.** SPEC's and the model's invariants are checked on every state transition, and each trace is validated against the formal model.
- **Exact replay.** A failing seed replays exactly and becomes a regression scenario.

It is not unit tests, mocks of kernel components, a second scheduler or a test-only reimplementation of any logic, integration tests against real services, end-to-end tests of a deployment, a seeded Tokio test, or faults returned as errors and switched off before a restart. v1's simulator made exactly these mistakes. Don't repeat them.

## What counts

`temper-v2 status` computes one row per SPEC ID from git and the results at main's last green gate; `status --json` is the same as data. No report moves it. A row is met only under the rule in `docs/VERIFICATION.md`. `promises/ids.txt` and `promises/routes.txt` are generated from SPEC with `temper-v2 ids` and `temper-v2 ids --routes`, `promises/must-have.txt` lists the must-have IDs, `promises/extra.txt` lists rows SPEC does not hold yet, and `promises/held.txt` lists rows that can't count yet and why.

- **Covers lines.** A check says what it covers in its own text: a script in `checks/`, a scenario in its source file under `scenarios/`, which the scenarios binary must compile. `covers = ["S-COMMIT-01"]`, in a comment or not, with `route = "dst"` on that line or within two lines of it, and a blank line before the next declaration. The route is proven, runtime, dst, qa, structure or budget, and only a check by the route SPEC gives the ID can meet its row. A covers line anywhere else fails the gate. So does a check with none, and a check that names an ID but never ran counts for nothing.
- **Which check.** A dst check is a scenario, and any other route is a script in `checks/`. A script's name is its file name. A scenario's is one plain word: `check = "<name>"` beside the covers line, or else the file's stem. `temper-scenarios --list` and the covers lines under `scenarios/` must name the same scenarios.
- **Scenarios.** The crate `temper-scenarios` builds one binary, whose code calls `temper-sim`. `--list` prints one name per line. `--run <name> --seed <n>` prints exactly one line `trace <hash>` and exits 0. A failed assertion exits 1 with that line and ends stderr with `<name> seed <n>: <what failed>`, or fails an `assert!`, `assert_eq!` or the like in the workspace's code. Any other ending is a crash, which is not red. The binary sees no environment variables and runs in an empty directory, and it takes from the OS only its arguments and its exit code.
- **Red.** Paste the line `temper-v2 dst` prints into the `RED.md` beside the scenario, from a run on a committed tree, and commit it before the code. Between red and green the scenario's file and what it shares must not change: the scenarios crate, the files beside it. A `mod.rs` may gain lines, and a `RED.md` too. Code outside the scenarios crate must change, and a comment is no change. The seed you recorded must pass at green: every run of many seeds tries each seed its `RED.md` names. Editing the scenario's file later needs a new red.
- **Known failing.** A scenario on main passes. A fact the pinned runtime does not keep yet is on the known-failing list in `scenarios/host/conformance/`, and `known_failing_facts_still_fail` holds that it still fails as written.
- **Plants.** `plants/<ID>/<name>.patch` is that ID's planted bug, with a header line `check: <name>` above the diff naming the check by the ID's route that must catch it, and its ID and name in plain words. Anything else under `plants/` fails the gate. The agent who writes the plant did not write the check. `temper-v2 plant <ID|all>` applies each patch in a throwaway worktree, settles `Cargo.lock` from what is already fetched, and compiles the whole workspace. A plant is caught only when that check passes on the clean tree and exits 1 on an assertion with the patch in, not on a build error. A plant edits code the compiler reads: a patch that touches `checks/`, `tools/`, `plants/`, `promises/`, `.claude/`, this file, build settings, the root manifest beyond its lints, or a scenario when its check is a scenario, catches nothing. Neither does a file under `crates/` no compiler reads, a build script, or a patch that changes the tree while it builds or runs. Commit a plant before running it. Every plant runs on every gate run.
- **Crates.** Any crate under `crates/` must be listed in `checks/crates.txt` and be on the workspace's edition, and a core or kernel crate depends on an outside crate only if a `uses` line there says so. No crate of ours runs code while the tree builds, no build script and no proc macro, unless that file says `build` for it.
- **Kernel code.** Core and kernel crates hold no `cfg`, `cfg_attr` or `cfg!` at all: code the checks' own builds leave out is code no lint reads. They compile only `.rs` files in their own directory, and read no variable while compiling but `CARGO_PKG_...`. They hold no `#` that opens no attribute, no `#[rustfmt::...]`, no format or build settings of their own, and no non-ASCII outside a literal or a comment.

## Pushing to main

Work goes to main in small pushes, each from a checkout of your own. There are no unit branches and no queue.

- `cargo run -q -p temper-v2 -- push [--approved "<Sesh's words, and where>"]`, on committed work, is how main moves. It checks what your commits touch, merges main in, builds, and pushes to main, here and on GitHub, trying again if main moved first. Never rebase, and never push main any other way.
- **Small pushes.** Push whenever something works. A push should take under three minutes.
- **Red, then green, in one push.** Commit the scenario, run it red, commit its `RED.md` line, commit the code that turns it green, and push them together. Red stays in your checkout until then.
- **Never a red scenario on main.** `push` refuses a scenario that fails.
- **What a push runs.** Format, clippy on the crates you touched, the whole workspace's build, the structure and ledger checks, the determinism lint on the crates you touched, and the scenarios and plants your change touches, each seed twice on a few seeds. Code the scenarios link touches them all. It also tries every plant's patch, since one that stopped applying would stop the gate.
- **What runs on main.** `temper-v2 gate --watch` runs the whole `check`, all scenarios and all plants on all their seeds, one run at a time on main's tip. A row counts only at a green gate. Checks your unit doesn't affect run there and not in your checkout, so don't run them yourself.
- **A stopped line.** When the gate goes red, it names the push that broke it in a line starting `GATE RED`, which `temper-v2 status` shows too. Until what failed passes on main, `push` refuses anything but a fix: a push that touches a file the breaking push changed, or what failed, and that makes what failed pass. If you broke it, fix or revert it now. If you didn't, wait, or help.
- **Sesh's words.** `push` refuses without them anything that could loosen what judges: changes to `tools/`, `vendor/`, `promises/`, this file, `.claude/`, the root `Cargo.toml`, the trace check's files in `temper-sim`, and in any directory `.cargo/`, the toolchain file, the format and clippy settings or the git ignore and attribute files; edits to or deletions of an existing check, model, scenario, plant, canary or file of `crates/temper-scenarios`; and changes to the external dependency set, a version included. Adding a check, a scenario, a plant or a model needs none, and neither does a line added to a `RED.md`, a scenario's `mod.rs` or the scenarios binary's `main.rs`.
- `cargo run -q -p temper-v2 -- check` runs every check in `checks/` on your tree. `-- dst <scenario|all> [--seeds N] [--seed S] [--twice]` runs scenarios, and `-- plant <ID|ID/name|all>` runs plants, each inside a memory-limited box.
- `push`, `gate` and `check` run nothing from the tree until cargo says no code of ours runs while it builds, and they stop if a check changes the tree.

## Working rules

- Run heavy work (builds, simulation, model checks, proofs) through `temper-v2`, so it stays inside a memory-limited box.
- Never run `ddtool`, `bzl`, `pass` or `gpg`.
- Never use outside connectors or other organisations' repos for v2.
- The one exception is the pinned runtime under `vendor/temperd`. Sesh: "we can use temperd".
- If a UniKon post tool is available, post once at the end of your run. Start the post with `[agent <role>, <unit>]`, and never put private records content in it.
- If an action is denied or blocked, report it. Never retry it another way.
