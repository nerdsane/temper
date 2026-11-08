# How we know it works, and how far we are

Sesh: "decide and set up what you're gonna use to verify that your new implementation is working and you're going in the right direction for all the promises".

## The one measure: the promise ledger

Every promise is one row. The rows are the 163 SPEC entries, plus what UniKon needs that SPEC does not yet say. A row counts as met only when all of this is true on `main`:

- A landed check names the promise (`covers = [...]`), and its route is proven, runtime, dst, qa, structure or budget.
- For a dst check: it failed on an assertion before the code existed (recorded with the commit), and it now passes on every seed, run twice to identical traces.
- The promise's planted bug, chosen by an agent who did not write the check, makes the check fail.

`temper-v2 status` computes this from git and check results. An agent's report can't move the number, and neither can the lead.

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
| Budgets | Is it fast? | Measured numbers the gate protects: under a second per app at install, 50 ms p99 commit target | Every landing |
| QA | Does it work for someone using it? | Agents who never saw the code, as users, on a real multi-process cluster, trying to misuse it too. What breaks becomes a red scenario | Every user-facing unit |
| v1 lessons | Do old bugs stay dead? | Every row of the v1 defect ledger replayed as a scenario, plus a sibling on another path | Every landing |
| UniKon parity | Does UniKon's real usage work? | The site's real HTTP calls replayed against v1 and v2 for each ported app; every exported app admitted, with rules added where it checks too little | Every landing once apps arrive |

## Rules that keep it honest

- No agent grades its own work: scenarios, code, audit and QA come from different agents.
- Loosening a check, a scenario or a budget needs Sesh's words.
- A stopped run is no result, not a pass.
- Every result names what it rests on and how far it reaches: proven, checked to a size, or explored.
