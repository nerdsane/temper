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
5. Sesh: "all bugs found by proper DST setup need to be recorded". When a DST run finds a bug in code that exists, add a line to `docs/DST-FINDINGS.md` in the push that fixes it.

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
- **The node as it ships.** The simulator may vary only the timing numbers decisions 121 and 124 list, each range including the real node's value; otherwise it runs the node exactly as `temper-serve` builds it.

It is not unit tests, mocks of kernel components, a second scheduler or a test-only reimplementation of any logic, integration tests against real services, end-to-end tests of a deployment, a seeded Tokio test, or faults returned as errors and switched off before a restart. v1's simulator made exactly these mistakes. Don't repeat them.

## The pathologies, which keep coming back

Sesh has had to ask about these again and again: "i wanna make sure we dont slip into parallel implementations, mocks, integrations tests that mascarade as DST". Each has already happened here, so read this before you write a scenario or touch the simulator. A reviewer reads every unit for them. If you catch yourself doing one, stop.

- **A parallel implementation.** Logic only the simulator or a test has. An executor in the simulator hearing what the real one doesn't. Conformance logic that lives in the harness. If a real node doesn't run it, it proves nothing about a real node.
- **A mock or stand-in.** Anything fake above the I/O boundary. Constants standing in for a real actor. A flag standing in for a deploy. An unfinished body that stays once its builder has gone.
- **An integration test called DST.** A scenario drawing no faults. Faults off during recovery. A run outside a node's real mode. Asking through a path that draws no faults. A fault filtered out for a reason that no longer holds, or with no reason.
- **A scenario that can't fail.** One that passes with its behaviour removed. A floor lowered to fit a bad seed: make the workload do more, or find out why it did less. Reading a view where the real log is the truth.
- **A fabricated fault.** An error made up in the harness instead of coming from the simulated disk, network or clock.
- **The world leaking in.** A clock, thread or random source outside the seam. `47-determinism` and the determinism linter (`vendor/temperd/determinism`) refuse these. A lint you'd have to quiet is telling you something.
- **A check made easier.** Widening an allow list, renaming to get past a word, or matching a check's text by luck. Calling it a correction doesn't change that: leave it red and say what line it needs, for Sesh.
- **A wait that spins.** A loop that checks again with no pause, such as `until grep -q done log; do read -t 3 < /dev/zero || true; done`, uses a whole core for nothing: `read` from `/dev/zero` returns at once. To wait for a process, use `timeout 590 tail --pid=<pid> -f /dev/null`. To wait for a line in a log, use the `Monitor` tool, or a background command that exits when the line comes. A loop that polls must `sleep` 30 seconds or more between tries.
- **A build on the laptop.** Builds, checks, scenarios, proofs and model checks run on a workspace through `ws-run`, never on the laptop, unless the lead says so for that run, as for real UniKon apps. If `ws-run` says no workspace answered, wait until one does: don't fall back to the laptop.

Three checks hold parts of these (decision 183), each with a list in `checks/dst-guards/` held against what main had at 40cbc331a (the guards' `BASE`), and `checks/dst-guards/guards.py`'s head says what each can't see: `47-sim-runs-production` (the simulator, the scenarios crate and the scenarios hold no second implementation of a trait production implements for a type of its own, but the I/O seams and sample folders guards.py names, no copy of a production integer constant under its name, and no function body with a production body's token shape of 60 tokens or more; and the simulator depends on nothing but production, the harness and the dependencies `OTHER_DEPENDENCIES` names with why), `60-no-phase-without-faults` (each `quiet`, `faults_end`, `end_seeded_faults`, run with no faults, hand-picked fault list and fault-free wait in a scenario is counted in a row of fault-free.txt with a SPEC ID and why, or `owed` for what main held at 40cbc331a), and `46-dst-numbers-pinned` (each constant and static whose value holds a number, each `rates:`, `steps:` and `faults:` a struct literal writes, under `scenarios/suite/` each run option, and the bodies of the fault weights, the run defaults and the simulator's waits keep how they are written unless the pin changes with them: a `base` pin takes `decision <n>`, and a pin of a number new since `BASE` says `decision <n>` or `new: <why>`; a file new since `BASE` needs no pins, but under `scenarios/suite/` each such number takes one from its first commit; a literal written inline is not seen). copies.txt and fault-free.txt's `owed` rows never hold more than `BASE` had. When you remove a copy, remove its line in the same commit; when you remove a fault-free phase, lower or remove its row; when a number of `BASE`'s must change, its pin names the decision. `crates/temper-sim/` is a protected path, as `scenarios/` is: a modification or deletion there needs Sesh's words at `temper-v2 push` and lands on a rule-11 review, though push lets a new file through, a change that only adds lines to a `RED.md`, and one that only adds whole module declarations and their scenarios' entries to a `mod.rs`, as the rules of red allow (ledger.rs, `adds_only_declarations`). Not `crates/temper-scenarios/src/main.rs`, nor a `mod.rs` whose lines decide what runs or how it is judged (push.rs's `LISTS_THAT_JUDGE`): `scenarios/suite/mod.rs`, `scenarios/suite/apps/mod.rs`, `crates/temper-sim/src/assertions/mod.rs`, `crates/temper-sim/src/conformance/mod.rs`, `scenarios/sim/foundation/mod.rs` and `checks/explorer/src/fixtures/mod.rs`. A line added to one needs words as a change does.

Correct first, then fast. A speedup never changes a verdict.


## Built isn't done

Sesh, 9 November: "formal model then to deterministic simulator it gets like run there then agents use it as users you need to do all three how is it gonna work if it's not wired".

A piece is done when it has all three: a small model of it passes, it runs in the simulator on its real path, and an agent has used it from outside as a person or agent would, with what they saw in `docs/used-as-a-user/`. Until then it's in `docs/NOT-WIRED.md`, and that row names who owes the rest. A caller added only so that something is called doesn't count.
## What counts

`temper-v2 status` computes one row per SPEC ID from git and the results at main's last green gate; `status --json` is the same as data. No report moves it. A row is met only under the rule in `docs/VERIFICATION.md`. `promises/ids.txt` and `promises/routes.txt` are generated from SPEC with `temper-v2 ids` and `temper-v2 ids --routes`, `promises/must-have.txt` lists the must-have IDs, `promises/extra.txt` lists rows SPEC does not hold yet, and `promises/held.txt` lists rows that can't count yet and why.

- **Covers lines.** A check says what it covers in its own text: a script in `checks/`, a scenario in its source file under `scenarios/`, which the scenarios binary must compile. `covers = ["S-COMMIT-01"]`, in a comment or not, with `route = "dst"` on that line or within two lines of it, and a blank line before the next declaration. The route is proven, runtime, dst, qa, structure or budget, and only a check by the route SPEC gives the ID can meet its row. A covers line anywhere else fails the gate. So does a check with none, and a check that names an ID but never ran counts for nothing.
- **Which check.** A dst check is a scenario, and any other route is a script in `checks/`. A script's name is its file name. A scenario's is one plain word: `check = "<name>"` beside the covers line, or else the file's stem. `temper-scenarios --list` and the covers lines under `scenarios/` must name the same scenarios.
- **Suite invariants.** An invariant of the suite (`scenarios/suite/`) is declared in its own file by a covers line with `check = "<its scenario>"`, `invariant = "<its name>"` and `owner = "<its stream>"` beside it: a storm invariant, registered in `scenarios/suite/invariant.rs`'s list, by the name its failure gives it, which `temper-v2 dst all` holds to the IDs its `covers()` names. Written over code that already exists, it has no red: an ID it names counts only on a plant of that ID filed against that invariant, by an agent who did not write it, which it caught, and on its seeds passing at the tip. Such a plant names its author, `by: <stream>`, and ledger-check refuses one whose author is the invariant's owner: the independence is declared, not proved, but it is written and checked. And which invariant caught a plant is read from the check's failed-seed line, text the code under test could write: an honest plant is trusted not to.
- **Scenarios.** The crate `temper-scenarios` builds one binary, whose code calls `temper-sim`. `--list` prints one name per line. `--run <name> --seed <n>` prints exactly one line `trace <hash>` and exits 0. A failed assertion exits 1 with that line and ends stderr with `<name> seed <n>: <what failed>`, or fails an `assert!`, `assert_eq!` or the like in the workspace's code. Any other ending is a crash, which is not red. The binary sees no environment variables and runs in an empty directory, and it takes from the OS only its arguments and its exit code.
- **Red.** (A suite invariant has none: see "Suite invariants".) Paste the line `temper-v2 dst` prints into the `RED.md` beside the scenario, from a run on a committed tree, and commit it before the code. Between red and green the scenario's file and every Rust file it shares must not change: the scenarios crate, the files beside it, and any it uses from another unit's folder. Rust in another unit's folder that it doesn't use may change. A `Cargo.toml` and a `RED.md` may gain lines, and any other non-Rust file may change. A `mod.rs` may gain only whole module declarations in their place: a `mod <name>;` or `pub mod <name>;` at the line's start beside its other module lines, under a `#[path = "<file>.rs"]` that stays in its folder or none, and, to list one, its scenario's `Entry { name: "<name>", run: <name>::run }` in its `SCENARIOS`; no line inside a function. The crate's `main.rs` may gain only whole units in their place: a `#[path = "../../../scenarios/<area>[/<unit>]/mod.rs"]` over a `mod <name>;` beside the crate's other modules, and, to list one, its `.chain(<name>::SCENARIOS)` in the list, or a crate file's `mod <name>;` alone, under a name `main.rs` didn't use and with no attribute before it. A new module's file is code no one reviewed, as any new file is: a `#![macro_use]` or a method there can change what code already in the crate does. A `mod.rs` whose lines decide what runs or how it is judged may not gain a line (push.rs's `LISTS_THAT_JUDGE`: `scenarios/suite/mod.rs`, `scenarios/suite/apps/mod.rs`, `scenarios/sim/foundation/mod.rs`), and only a file in the scenario's own folder that is no list is freed by holding another scenario's covers line. `temper-v2 dst` refuses a scenario name listed twice. Code outside the scenarios crate must change, and a comment is no change. The seed you recorded must pass at green: every run of many seeds tries each seed its `RED.md` names. Editing the scenario's file later needs a new red.
- **Known failing.** A scenario on main passes. A fact the pinned runtime does not keep yet is on the known-failing list in `scenarios/host/conformance/`, and `known_failing_facts_still_fail` holds that it still fails as written.
- **Plants.** `plants/<ID>/<name>.patch` is that ID's planted bug, with a header line `check: <name>` above the diff naming the check by the ID's route that must catch it, and its ID and name in plain words. Anything else under `plants/` fails the gate. The agent who writes the plant did not write the check. `temper-v2 plant <ID|all>` applies each patch in a throwaway worktree, settles `Cargo.lock` from what is already fetched, and compiles the whole workspace. A plant is caught only when that check passes on the clean tree and exits 1 on an assertion with the patch in, not on a build error. A plant edits code the compiler reads: a patch that touches `checks/`, `tools/`, `plants/`, `promises/`, `.claude/`, this file, build settings, the root manifest beyond its lints, or a scenario when its check is a scenario, catches nothing. Neither does a file under `crates/` no compiler reads, a build script, or a patch that changes the tree while it builds or runs. A plant may also name a suite invariant, with header lines `invariant: <name>` and `by: <its author's stream>` beside its check: then it is caught only when that invariant is the one that broke, as its failure line names it (`<name> (<covers>) broke: ...`), and another invariant's break or a judge of the simulator's own is a miss. A plant against a check script names the line that check prints when it catches the bug, with a header line `line: <text>`: then it is caught only when the check exits 1 and a line of its output, other than one ending `: ok`, holds that text. A plant against a scenario may name a line too, which counts only in a failed seed's line, `<scenario> seed <n> trace <hash> FAILED: ...`. It is an error when the check's output on the clean tree holds that text too, when a line the patch adds holds it, or when the plant names an invariant as well. A plant that names neither is still caught on exit 1 alone, and its verdict says so, until each plant has its line. Commit a plant before running it. Every plant runs on every gate run.
- **Crates.** Any crate under `crates/` must be listed in `checks/crates.txt` and be on the workspace's edition, and a core or kernel crate depends on an outside crate only if a `uses` line there says so. No crate of ours runs code while the tree builds, no build script and no proc macro, unless that file says `build` for it.
- **Unit tests.** None lands: `50-ledger` refuses every unit test and test target (C-07), and v2's crates hold none today, no `tests/` or `benches/` directory and no `#[cfg(test)]`. A case that DST, a check or real use can't cover goes to Sesh first, with why, before any unit test is written for it (decision 192 (k)).
- **Kernel code.** Core and kernel crates hold no `cfg`, `cfg_attr` or `cfg!` at all: code the checks' own builds leave out is code no lint reads. They compile only `.rs` files in their own directory, and read no variable while compiling but `CARGO_PKG_...`. They hold no `#` that opens no attribute, no `#[rustfmt::...]`, no format or build settings of their own, and no non-ASCII outside a literal or a comment.

## Pushing to main

Work goes straight to main in small pushes, from a checkout of your own. There are no unit branches, queues or batches. To push:

1. Commit. Then `git pull --no-rebase --no-edit origin main`. Resolve conflicts so both sides' behaviour stays.
2. `cargo build --workspace`, `cargo fmt --all --check`, and `temper-v2 dst <scenario> --seeds 3 --twice` for your own scenarios.
3. `git push origin HEAD:main`. If main moved, go back to step 1.

- **Push whenever something works.** Commit red, then green, and push them together. Never push a scenario that fails.
- **Don't run the whole `temper-v2 check` or `plant all`.** The background checks run them on main. Only a green gate counts a promise as met. If it goes red, the lead tells whoever broke it, and they fix it on main.
- **Never loosen a check.** Don't remove or weaken a check, scenario or plant, and don't raise a budget, without Sesh's words. If you think one is wrong, return blocked and say why.

## Working rules

- Run heavy work (builds, simulation, model checks, proofs) through `temper-v2`, so it stays inside a memory-limited box.
- Never run `ddtool`, `bzl`, `pass` or `gpg`.
- Never use outside connectors or other organisations' repos for v2.
- The one exception is the pinned runtime under `vendor/temperd`. Sesh: "we can use temperd".
- If a UniKon post tool is available, post once at the end of your run. Start the post with `[agent <role>, <unit>]`, and never put private records content in it.
- If an action is denied or blocked, report it. Never retry it another way.
