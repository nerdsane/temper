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
3. Commit the scenario and run `temper-v2 dst <scenario> --seed <n>`. Record each failure (scenario, seed, assertion, commit) in the scenario's `RED.md` before writing the code: paste the line `dst` prints, `scenario=<name> seed=<n> commit=<sha> assertion=<text>`. A line counts only if `dst` really failed there and the commit is an ancestor of the green commit, so let `land` do the rebase: it keeps the record, and a rebase by hand does not.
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

`temper-v2 status` computes one row per SPEC ID from git and the results at main's tip; `status --json` is the same as data. No report moves it. A row is met only under the rule in `docs/VERIFICATION.md`. `promises/ids.txt` and `promises/routes.txt` are generated from SPEC with `temper-v2 ids` and `temper-v2 ids --routes`, and `promises/must-have.txt` lists the must-have IDs.

- **Covers lines.** A check says what it covers in its own text: a script in `checks/`, a scenario in its source file under `scenarios/`. `covers = ["S-COMMIT-01"]`, in a comment or not, with `route = "dst"` on that line or within two lines of it, and a blank line before the next declaration. The route is proven, runtime, dst, qa, structure or budget, and only a check by the route SPEC gives the ID can meet its row. A covers line anywhere else fails the gate. So does a check with none, and a check that names an ID but never ran counts for nothing.
- **Which check.** A dst check is a scenario, and any other route is a script in `checks/`. A script's name is its file name. A scenario's is one plain word: `check = "<name>"` beside the covers line, or else the file's stem. `temper-scenarios --list` and the covers lines under `scenarios/` must name the same scenarios.
- **Scenarios.** The crate `temper-scenarios` builds one binary, which links `temper-sim`. `--list` prints one name per line. `--run <name> --seed <n>` prints exactly one line `trace <hash>` and exits 0. A failed assertion exits 1 with that line and ends stderr with `<name> seed <n>: <what failed>`, or fails an `assert!`, `assert_eq!` or the like in the workspace's code. Any other ending is a crash, which is not red. The binary sees no environment variables.
- **Red.** Paste the line `temper-v2 dst` prints into the `RED.md` beside the scenario, from a run on a committed tree, and commit it before the code. The scenario's file must not change between red and green, and code outside the scenarios crate must.
- **Plants.** `plants/<ID>/<name>.patch` is that ID's planted bug, with a header line `check: <name>` above the diff naming the check by the ID's route that must catch it. The agent who writes the plant did not write the check. `temper-v2 plant <ID|all>` applies each patch in a throwaway worktree, settles `Cargo.lock` from what is already fetched, and builds the whole workspace. A plant is caught only when that check passes on the clean tree and exits 1 on an assertion with the patch in, not on a build error. A plant edits code: a patch that touches `checks/`, `tools/`, `plants/`, `promises/`, `.claude/` or this file, or a scenario when its check is a scenario, catches nothing. Commit a plant before running it. Every plant runs on every gate run.
- **Crates.** Any crate under `crates/` must be listed in `checks/crates.txt`, and a core or kernel crate depends on an outside crate only if a `uses` line there says so.

## Landing

- `cargo run -q -p temper-v2 -- check` runs every check in `checks/` on your tree.
- `cargo run -q -p temper-v2 -- dst <scenario|all> [--seeds N] [--seed S] [--twice]` runs scenarios, and `-- plant <ID|all>` runs plants, each inside a memory-limited box.
- `cargo run -q -p temper-v2 -- land <branch>` rebases your branch on main, runs every check itself, and moves main only if all of them pass. It is the only way main moves; never push main yourself.
- Changes to `checks/`, `tools/`, `vendor/`, `promises/`, this file, `.claude/`, `.cargo/`, the root `Cargo.toml`, the toolchain file, the format and clippy settings or the git ignore and attribute files, edits to or deletions of an existing model, scenario or plant, and changes to the external dependency set, a version included, need Sesh's approval. `land` refuses them until the lead passes Sesh's words with `--approved`.

## Working rules

- Run heavy work (builds, simulation, model checks, proofs) through `temper-v2`, so it stays inside a memory-limited box.
- Never run `ddtool`, `bzl`, `pass` or `gpg`.
- Never use outside connectors or other organisations' repos for v2.
- The one exception is the pinned runtime under `vendor/temperd`. Sesh: "we can use temperd".
- If a UniKon post tool is available, post once at the end of your run. Start the post with `[agent <role>, <unit>]`, and never put private records content in it.
- If an action is denied or blocked, report it. Never retry it another way.
