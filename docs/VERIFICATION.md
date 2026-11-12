# How we know it works, and how far we are

## The one measure: the promise ledger

Every promise is one row. The rows are the SPEC entries, one per line of `promises/ids.txt`, plus what UniKon needs that SPEC does not yet say, in `promises/extra.txt`. A row counts as met only when all of this is true on `main`:

- A check on main names the promise (`covers = [...]`), and its route is proven, runtime, dst, qa, structure or budget.
- For a dst check: it failed on an assertion before the code existed (a suite invariant, written over code that already exists, has no red, and a plant against it stands in: see below) (recorded with the commit), and it now passes on the seeds `checks/60-dst` names, 20 of them and each seed its `RED.md` names, each run twice to identical traces (Sesh, decision 115). Further seeds run without stopping on the background checks' continuous machine.
- The promise's planted bug, chosen by an agent who did not write the check, makes the check fail.

`temper-v2 status` computes this from git and check results. An agent's report can't move the number, and neither can the lead.

What that means, exactly:

- **Each check counts by its newest answer.** The background checks run every check, all scenarios and all plants on main's newest commits, whole or in parts, and nothing waits for them. A check's answer is its newest result, a whole run's or a part's (each part run keeps a record of its own), at a commit on main's first-parent line at or before the tip, so a red at a newer commit replaces an older pass at once. A scenario's answer is seed by seed: each seed's newest result counts, so a red seed stays red until that same seed passes at a newer commit, whatever other seeds passed since. A pass at an older commit counts only while nothing it reads has changed since, judged as `check --touched-by` judges it, by the reads line main's tip holds: a script by its reads line, and by any change if it has none; a scenario by what the scenarios binary is built from, `checks/60-dst`, the tool it runs and how a check is started; a plant's verdict by `checks/70-plants`. Otherwise it is stale until that part runs again. Scripts, scenarios and plants alike, whoever ran them.
- **The route is SPEC's.** `promises/routes.txt`, generated from SPEC, gives each ID its route. Only a check by that route can meet the row, and only that check can catch its plant. Other checks may cover the ID too.
- **A check speaks for itself.** A script declares its covers line in its own text in `checks/`, and a scenario in its own source under `scenarios/`, in a file the scenarios binary compiles. A covers line anywhere else fails the checks, as does a check with none, a listed scenario with none, and a covers line for a scenario that is not listed. Prose and tools that speak of covers lines are the exception: this file, `AGENTS.md`, `tools/` and `plants/`.
- **Red before green.** A dst check counts only if a `RED.md` line was in history before the first passing commit of its file as it stands at the tip, the simulator was seen failing that seed on an assertion at the commit it names, and that seed's own newest answer on main is a pass, which nothing it reads has changed since. Between red and green the scenario's file and every Rust file it shares must be the same: the scenarios crate, its own folder, and any it uses from another unit's folder. Rust in another unit's folder that it doesn't use may change. Among what it shares, a `Cargo.toml` may gain lines, a `mod.rs` only whole module declarations and their scenarios' entries in their place (but not `scenarios/suite/mod.rs`, `scenarios/suite/apps/mod.rs` or `scenarios/sim/foundation/mod.rs`, which decide what runs or how it is judged, and gain nothing), the crate's `main.rs` only whole units in their place, a scenario name may not be listed twice, and code outside the scenarios crate must change by more than its comments; the scenario's file must still be the same at the tip. The binary runs with no environment in an empty directory, its code must call `temper-sim`, and `temper-sim` must link the pinned runtime. It must pass at the tip on the seed count in `checks/dst-seeds`, each seed run twice, ending the same and printing the same, unless `checks/60-dst` asks for a sample.
- **A suite invariant has no red; a plant against it stands in.** An invariant of the suite (`scenarios/suite/`), written over code that already exists, can't fail before its code does. Its covers line names the invariant (`invariant = "..."`), and an ID it names counts only when a plant of that ID, filed against that invariant by an agent who did not write it, was caught with that invariant the one that broke (the plant names its author, `by:`, the invariant its owner, `owner =`, and ledger-check refuses the two being one), and the invariant's scenario passes on its seeds at the tip. Its `covers()` and its covers lines must name the same IDs (`temper-v2 dst all`).
- **Three seeds a commit.** Sesh, decision 138: "per code commit, `60-dst` runs every scenario at 3 seeds, one of them run twice to compare", in place of decisions 115 and 116's 20 seeds twice. Each commit runs every scenario on its first 3 seeds and each seed its `RED.md` names; the first seed and each `RED.md` seed run twice to one trace. A scenarios binary byte for byte the same as one that passed those seeds keeps that answer, since one binary and one seed give one trace, and a failure is never kept. Every scenario runs on 200 seeds, and on new seeds past them, without stopping on main's newest commit on the background checks' continuous machine, and each red there names its scenario, seed and commit. A plant's scenario still runs on the count in `checks/dst-seeds`.
- **Never red on main.** `push` refuses a scenario that fails. A fact the pinned runtime does not keep yet is listed known-failing, and `known_failing_facts_still_fail` holds that it still fails. It counts for nothing until it passes.
- **A plant is a bug that builds.** With the patch in, the whole workspace must compile and the check must exit 1. A patch that does not compile, changes nothing, edits `checks/`, `tools/`, `plants/`, `promises/`, `.claude/`, `AGENTS.md`, build settings, the root manifest beyond its lints, or a scenario under a scenario's check, adds a build script, changes a file under `crates/` no compiler reads, or changes the tree while it builds or runs, catches nothing. Every plant runs on every run of the checks, a file under `plants/` that would not run fails the checks, and only its newest verdict on main counts, until anything changes after it.
- **Held rows.** Nothing compares a row's plants with the defects SPEC's entry names, so a row whose named defects have no plant yet sits in `promises/held.txt`, with why. It is not met whatever its checks say.
- **What this can't see.** Results are plain files in the repository's git directory, unsigned, so what can write there can edit them. Code the tree builds and runs does so as the same user, with no wall around it: `push` and `check` refuse build scripts and proc macros of our own and stop if the tree changes between checks, and the scans refuse OS calls in what does not have the permission, but the crates with `os`, a build script of the pinned runtime or an approved outside crate could still write results. Linking and naming the simulator is all the checks can check of a scenario; that each scenario's run really goes through it is the DST audit's to say. The number is safe from what an agent reports, and not from an agent setting out to forge those files.

The distance to the goal is three numbers:

1. **UniKon must-have promises met**, out of the rows tagged must-have for the switch.
2. **UniKon apps admitted on v2**, out of the apps in the export, and how many passed parity with v1.
3. **All promises met**, out of all rows.

## What checks what

| Layer | What it answers | Tool | Runs |
|---|---|---|---|
| Formal models | Is the design right? | Seven small Stateright models with race models under them; Quint with TLC compared on one | On protocol change; fast sizes on every run of the checks |
| Proof for any size | Is the safety core right at every size? | Verus kernel proof, with planted bugs that must break it | On protocol change |
| Code matches design | Does the program take only steps the protocol allows? | A trace check: every simulator run and QA log replayed through a runnable copy of the protocol | Every run |
| Deterministic simulation | Does the real program keep its promises under faults? | Our simulator: whole nodes in one thread, seeded; crashes, lost and reordered messages, torn writes, clock skew | Every run of the checks, many seeds, each run twice, or only a sample twice while `checks/60-dst` asks for one; fresh seeds in the background |
| Proven core | Is the trusted code right? | Verus on the proof checker, step function, translation, verdict code and explorer | Every change to them |
| Planted bugs | Would the checks notice? | One plant per promise; the check must fail with it | Every run of the checks |
| Structure | Can the wrong thing even compile? | no_std core built for a target with no OS, crate-graph check, forbid-level lints | Every run of the checks |
| Cross-checks | Do we read Quint as Quint does? | Quint's typechecker and simulator against our parser and step; TLC on generated harnesses; Stateright against our explorer | Every run of the checks on sample apps |
| Budgets | Is it fast? | Measured numbers the checks protect: under six seconds of calibrated work per app at install, and a ratchet on commit latency on a profile set from a real bucket, with the 50 ms p99 target reported beside it | Every run of the checks |
| QA | Does it work for someone using it? | Agents who never saw the code, as users, on a real multi-process cluster, trying to misuse it too. What breaks becomes a red scenario | Every user-facing unit |
| v1 lessons | Do old bugs stay dead? | Every row of the v1 defect ledger replayed as a scenario, plus a sibling on another path | Every run of the checks |
| UniKon parity | Does UniKon's real usage work? | The site's real HTTP calls replayed against v1 and v2 for each ported app; every exported app admitted, with rules added where it checks too little | Every run of the checks once apps arrive |

## Rules that keep it honest

- No agent grades its own work: scenarios, code, audit and QA come from different agents.
- Loosening a check, a scenario or a budget needs Sesh's words.
- A stopped run is no result, not a pass.
- Every result names what it rests on and how far it reaches: proven, checked to a size, or explored.
