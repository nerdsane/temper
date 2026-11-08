# How we know it works, and how far we are

## The one measure: the promise ledger

Every promise is one row. The rows are the SPEC entries, one per line of `promises/ids.txt`, plus what UniKon needs that SPEC does not yet say, in `promises/extra.txt`. A row counts as met only when all of this is true on `main`:

- A landed check names the promise (`covers = [...]`), and its route is proven, runtime, dst, qa, structure or budget.
- For a dst check: it failed on an assertion before the code existed (recorded with the commit), and it now passes on every seed, run twice to identical traces.
- The promise's planted bug, chosen by an agent who did not write the check, makes the check fail.

`temper-v2 status` computes this from git and check results. An agent's report can't move the number, and neither can the lead.

What that means, exactly:

- **Only the tip counts.** Every result is read at main's tip, from the landing of that very commit, scripts, scenarios and plants alike. A tip that reached main any other way has no met row until a landing passes.
- **The route is SPEC's.** `promises/routes.txt`, generated from SPEC, gives each ID its route. Only a check by that route can meet the row, and only that check can catch its plant. Other checks may cover the ID too.
- **A check speaks for itself.** A script declares its covers line in its own text in `checks/`, and a scenario in its own source under `scenarios/`, in a file the scenarios binary compiles. A covers line anywhere else fails the gate, as does a check with none, a listed scenario with none, and a covers line for a scenario that is not listed. Prose and tools that speak of covers lines are the exception: this file, `AGENTS.md`, `tools/` and `plants/`.
- **Red before green.** A dst check counts only if a `RED.md` line was in history before its first passing commit, the simulator was seen failing that seed on an assertion at the commit it names, and that seed passes at the tip. Between red and green the scenario's file and what it shares must be the same, and code outside the scenarios crate must change by more than its comments; the scenario's file must still be the same at the tip. A pass recorded before a rebase still counts as a pass. The binary runs with no environment in an empty directory, its code must call `temper-sim`, and `temper-sim` must link the pinned runtime. It must pass at the tip on the seed count in `checks/dst-seeds`, each seed run twice, ending the same and printing the same.
- **Stays red.** A scenario that never passed on main may land failing, if a `RED.md` line names a seed the simulator saw fail and that still fails. It counts for nothing until it passes. Once it has passed on main, failing fails the gate.
- **A plant is a bug that builds.** With the patch in, the whole workspace must compile and the check must exit 1. A patch that does not compile, changes nothing, edits `checks/`, `tools/`, `plants/`, `promises/`, `.claude/`, `AGENTS.md`, build settings, the root manifest beyond its lints, or a scenario under a scenario's check, adds a build script, changes a file under `crates/` no compiler reads, or changes the tree while it builds or runs, catches nothing. Every plant runs on every gate run, a file under `plants/` that would not run fails the gate, and only its verdict at the tip counts.
- **Held rows.** Nothing compares a row's plants with the defects SPEC's entry names, so a row whose named defects have no plant yet sits in `promises/held.txt`, with why. It is not met whatever its checks say.
- **What this can't see.** Results are plain files in the repository's git directory, unsigned, so what can write there can edit them. Code the tree builds and runs does so as the same user, with no wall around it: `land` refuses build scripts and proc macros of our own and stops if the tree changes between checks, and the scans refuse OS calls in what does not have the permission, but the crates with `os`, a build script of the pinned runtime or an approved outside crate could still write results. Linking and naming the simulator is all the gate can check of a scenario; that each scenario's run really goes through it is the DST audit's to say. The number is safe from what an agent reports, and not from an agent setting out to forge those files.

The distance to the goal is three numbers:

1. **UniKon must-have promises met**, out of the rows tagged must-have for the switch.
2. **UniKon apps admitted on v2**, out of the apps in the export, and how many passed parity with v1.
3. **All promises met**, out of all rows.

## What checks what

| Layer | What it answers | Tool | Runs |
|---|---|---|---|
| Formal models | Is the design right? | Seven small Stateright models with race models under them; Quint with TLC compared on one | On protocol change; fast sizes on every landing |
| Proof for any size | Is the safety core right at every size? | Verus kernel proof, with planted bugs that must break it | On protocol change |
| Code matches design | Does the program take only steps the protocol allows? | A trace check: every simulator run and QA log replayed through a runnable copy of the protocol | Every run |
| Deterministic simulation | Does the real program keep its promises under faults? | Our simulator: whole nodes in one thread, seeded; crashes, lost and reordered messages, torn writes, clock skew | Every landing, many seeds, each run twice; fresh seeds in the background |
| Proven core | Is the trusted code right? | Verus on the proof checker, step function, translation, verdict code and explorer | Every change to them |
| Planted bugs | Would the checks notice? | One plant per promise; the check must fail with it | Every landing |
| Structure | Can the wrong thing even compile? | no_std core built for a target with no OS, crate-graph check, forbid-level lints | Every landing |
| Cross-checks | Do we read Quint as Quint does? | Quint's typechecker and simulator against our parser and step; TLC on generated harnesses; Stateright against our explorer | Every landing on sample apps |
| Budgets | Is it fast? | Measured numbers the gate protects: under a second per app at install, and a ratchet on commit latency on a profile set from a real bucket, with the 50 ms p99 target reported beside it | Every landing |
| QA | Does it work for someone using it? | Agents who never saw the code, as users, on a real multi-process cluster, trying to misuse it too. What breaks becomes a red scenario | Every user-facing unit |
| v1 lessons | Do old bugs stay dead? | Every row of the v1 defect ledger replayed as a scenario, plus a sibling on another path | Every landing |
| UniKon parity | Does UniKon's real usage work? | The site's real HTTP calls replayed against v1 and v2 for each ported app; every exported app admitted, with rules added where it checks too little | Every landing once apps arrive |

## Rules that keep it honest

- No agent grades its own work: scenarios, code, audit and QA come from different agents.
- Loosening a check, a scenario or a budget needs Sesh's words.
- A stopped run is no result, not a pass.
- Every result names what it rests on and how far it reaches: proven, checked to a size, or explored.
