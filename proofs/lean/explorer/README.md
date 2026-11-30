# The explorer's search and its shortcuts, in Lean

SPEC C-12 and decision 50: Lean proves the search and its shortcuts for any step function, and Verus proves the Rust does that search. This directory is the Lean half.

It proves things about a model of the search. It says nothing yet about the Rust explorer, and nothing here runs at install.

## What's proven

`Explorer/System.lean` says what the explorer is given: a `System` with initial states, the moves to try in a state, and a step that can be **any function**. Nothing in these proofs looks inside it. The rule is any function from one state to a yes or no, `bad`.

**The search** (`Search.lean`, `Coverage.lean`, `Finds.lean`), for any step function and any rule:

| Theorem | What it says |
|---|---|
| `search_report_is_true` | The states stored are exactly those within the depth reached, each once, each with an actual run to it, and each way of ending claims only what is so. A budget ending is right about the budget it names. The rest of this table follows from it, apart from the budgets. |
| `every_reported_violation_is_a_real_run` | A reported violation starts at an initial state, replays through the step, and is a shortest one. |
| `every_stored_state_has_a_real_run` | Every state the report holds comes with a run that replays to it. |
| `search_finds_a_violation_within_its_bounds` | A violation within the depth bound is found, if both budgets have room for the states up to it. |
| `search_visits_every_state_within_its_bounds` | Under the same bounds, with no violation stopping it early, every state within the depth is visited. |
| `search_decides_a_finite_system` | If the reachable states fit in a list, the depth bound is at least its length and both budgets have room for it, it reports a violation exactly when one is reachable, and ends exhausted exactly when none is. |
| `search_keeps_to_budget` | It claims no more states than its budget. Level 0 is always checked, even if the initial states alone are over it. |
| `search_keeps_to_bytes_budget` | Past level 0, it claims no level that took the store to the bytes budget. |

A search can't stop at a silent cap: stopping short has its own ending, and that ending has to be right about the budget it names. For `maxStates`, the next level has something new and takes the total over. For `bytesPerState`, which can run out with `maxStates` to spare, the store counts at least that much per state with the next level in.

**What admission runs** (`RealRun.lean`). `explore` is the search over canonical states, and for a violation, the actual run with the renamings undone, then replayed. The Rust's `explore_app` runs every safety rule this way.

| Theorem | Assumes | What it says |
|---|---|---|
| `every_violation_explore_reports_is_a_real_run` | **Nothing** | A reported violation starts at an initial state of the actual system, replays through the actual step, and breaks the rule. The replay is inside `explore`, so this holds whatever `canon` and the renamings do. |
| `a_run_that_does_not_stand_is_a_defect` | **Nothing** | A run that doesn't replay ends in a checker defect, never in a report. |
| `undoRenamings_replays`, `brokenRun_stands` | The renamings are right | Undoing the renamings gives actual moves, one for one, that replay. |
| `explore_report_is_true` | The renamings are right | The report is true of the actual system: depth is exact, what's stored is exactly the canonical forms of the actual states within that depth, a violation is an actual run, and a clean ending is clean. |
| `explore_has_no_defect` | The renamings are right | So an actual violation is never refused as a defect. |
| `explore_finds_a_violation_within_its_bounds` | The renamings are right | An actual violation within the bounds is found, and printed as an actual run. |

**The shortcuts**, each for any step function that meets the assumptions below:

| Shortcut | Theorems | What happens to depth |
|---|---|---|
| State hashing (`Hashing.lean`) | `hashTable_is_lawful`: a table comparing whole encodings is a lawful store for any hash, collisions included, so all of the above holds of it. | Nothing changes. |
| Renamed records as one state (`Symmetry.lean`) | `search_up_to_renaming_is_true`, `search_up_to_renaming_finds_a_violation`: no violation lost and none made up, and what is stored is exactly the canonical forms of the actual states. | Exact: `count` moves are `count` moves. |
| One order of independent moves (`OneOrder.lean`) | `one_order_keeps_a_violation`, `one_order_finds_a_violation`, `search_trying_one_order_is_true`, `one_order_exhausted_means_clean`: no violation lost and none made up. | **It changes.** See below. |
| S-VERIFY-04's rule about records (`Footprints.lean`) | `independent_of_may_try_one_order`: moves that "neither write nor read each other's records nor both write records that one rule reads" are independent, for a step that keeps to its records. | |
| All three at once (`AllTogether.lean`) | `all_shortcuts_find_a_violation`, `all_shortcuts_report_truly`, `all_shortcuts_report_real_runs`. **Narrower than the three alone.** See below. | As for one order. |

### The "never enabled" line

The line is per action, as the Rust prints it through `action_of`. `actions` is the list it picks from, and `actionOf` says which action a move belongs to.

The Rust's line reads only the states it went on from, and says how many (`Explorer/Expanded.lean`): every level before the one it stopped at, which is every state it holds if it ended exhausted. Reading what the last level's moves do would be work its budget never counted.

| What it reads | Theorem | What it says |
|---|---|---|
| The states it went on from | `search_expanded` | Exactly what fewer moves than the depth reached can reach, and every state it holds when it ended exhausted. |
| No shortcut | `never_enabled_expanded_is_exact` | Exact over those states. |
| Renaming, which is what admission runs | `never_enabled_expanded_is_exact_up_to_renaming`, `explore_never_enabled_expanded_is_exact` | Exact about the actual system over those states, if a renamed move stays the same action. |
| Beside a line over every state it holds | `this_line_says_less`, `the_lines_agree_when_exhausted` | It names all that one names, and may name more. When it ended exhausted the two name the same actions. |

The table below is of `neverEnabled`, a line over every state a report holds, which nothing prints unless the search ended exhausted. One order and all three shortcuts have only this one, as the Rust runs neither.

| Mode | Theorem | What it says |
|---|---|---|
| No shortcut | `never_enabled_is_exact` | Exact within the depth reached. |
| Renaming, which is what admission runs | `never_enabled_is_exact_up_to_renaming`, `explore_never_enabled_is_exact` | Exact about the actual system within the depth reached, if a renamed move stays the same action. |
| One order | `one_order_never_enabled_is_exact_when_exhausted` | Exact about the actual system at any depth, when the search ended exhausted. |
| One order, stopped at a bound | `one_order_never_enabled_is_true` | One-sided. An action on the list is never enabled within `count` actual moves, once `count * (maxRank + 1)` is within the depth reached. An action off the list is enabled by an actual run within that depth, which may be further than `count`. |
| All three | `all_shortcuts_never_enabled_is_exact_when_exhausted`, `all_shortcuts_never_enabled_is_true` | As for one order. Renaming has to be harmless on the actual system here, not only the reduced one. |

Under one order the line must read every move at each stored state, deferred ones too. `one_order_keeps_what_can_run` is why that loses nothing: what an actual run can enable, a stored state enables.

Per move, the line would be false. `Examples.move_by_move_line_would_be_false_under_renaming` has every assumption of renaming met and a search that ends exhausted, and it would print a move as never enabled that runs in an initial state. "Branches never taken" isn't modelled.

### Trying one order does not keep depth

Decision 50 asks that the shortcuts lose no violation. Trying one order loses none in the end, but it doesn't keep "within its bounds" as it stands, and no proof could. A deferred move runs later, so a violation `count` moves away can be further than that in the reduced search.

`Examples.one_order_moves_a_violation_deeper` shows it with every assumption met: a violation two moves away is found by a full search to depth 2, missed by a reduced search to depth 2, and found by a reduced search to depth 3.

What is true, and proven:

- A reduced search that ends **exhausted** means no violation at any depth.
- A reduced search to depth `count * (maxRank + 1)` covers `count` actual moves. `maxRank` is the bound on how long a move can be put off. `Examples.one_order_moves_a_violation_one_level_deeper` shows less isn't enough at `count` 1 and `maxRank` 1, and nothing here says less isn't enough at every `count` and `maxRank`.
- With this shortcut on, "explored to depth N" means N moves of the reduced search, not N actual moves. A report has to say so to keep S-VERIFY-04's coverage claim exactly true.

### All three at once is narrower than the three alone

The all-shortcuts theorems need renaming to stay harmless once only the tried moves run. So at any state a renaming fixes, such as a blank start, a move and its renamed twin must be tried together (`twins_are_tried_together`).

That rules out a case that arises in practice. `one` before `two` on two records of a type from a blank start is allowed by S-VERIFY-04's rule about records, and on the instance S-VERIFY-04 requires, yet it meets no all-shortcuts theorem (`Examples.one_before_two_meets_no_all_shortcuts_theorem`).

The restriction can't simply be dropped. `Examples.shortcuts_safe_alone_lose_a_violation_together` has a system that meets `RenamingsAreHarmless` and `SafeToDefer` separately. Each shortcut alone finds the violation, and with both on the search ends clean and exhausted, though one actual move breaks the rule.

S-VERIFY-04's text has no clause ruling this out. Nothing is lost today, since that shortcut isn't built, but it needs the lead before it is.

## What's assumed

**Trusted:**

- Lean 4.34.0's kernel and its three standard axioms (`propext`, `Classical.choice`, `Quot.sound`). `AXIOMS.txt` keeps `#print axioms` for each main theorem. There is no `sorry`, no axiom of our own and no compiled evaluation (`native_decide`).
- That the statements say what SPEC means. The kernel checks each proof, not whether `search` and `explore` are the search we mean or `Report.IsTrue` is the claim we mean, so a person has to read those.

**About the search, always:**

- `moves` is the whole of what gets searched. Every bound on inputs and on the number of records is a bound on that list, so a theorem says nothing about a move it leaves out. "Found if it exists" means in this finite instance, never in the app at every size.
- The step is a function: one state and one move give one outcome or a refusal.
- The rule looks at one state, so this is safety only. Each theorem takes one rule at a time, and S-VERIFY-04's clause about what "one rule reads" has to hold for each rule searched.
- The store is lawful: it holds exactly what was put in it (`Store.Lawful`).
- What the store counts for the bytes budget (`Store.bytes`) can be any function, and no proof looks inside it. Where a theorem needs the search not to stop for bytes, it assumes `Store.RoomForBytes`: with any of the states stored, the count stays under the budget.

**For a hash table:** the encoding is one-to-one. Nothing is assumed about the hash.

**For renamed records** (`RenamingsAreHarmless`):

- A renamed initial state is an initial state.
- A renamed step is a step, so the app can't treat one record of a type differently from another.
- The rule gives the same answer on renamed states. It may compare records, and can't single one out.
- The canonical form is a renaming of the state, and renamed states share one canonical form.

**For the actual run** (`RenamingsUndo`):

- `undo` undoes a renaming, both ways round, and `andThen` is one renaming after another. The Rust's `inverse` and `then` must be that.
- The canonical form comes from a renaming on the list the search tries.

**For the "never enabled" line under renaming:** a renamed move is a move of the same action. The Rust's `action_of` and `rename_move` must keep to that.

**For one order** (`SafeToDefer`):

- A run of deferred moves stays independent of every move tried.
- If anything can run, something tried can run.
- A move can't be put off for ever: every step taken while something runnable is deferred lowers a `rank`, which stays at or below `maxRank`.

**To get independence from S-VERIFY-04's rule** (`KeepsToFootprint`, `RuleReads`):

- A move changes only the records it declares it writes.
- Whether it can run, and what it writes, depend only on the records it declares it reads.
- The rule depends only on the records it declares it reads.
- A record is any part of the state a move can touch. A queue, counter or log position two moves both write is a shared record, so those two aren't independent.

**To use one order and renaming together:** the choice of what to defer ignores renaming (`harmless_trying_only`), which is what makes this narrower than the three alone.

So that these aren't vacuous, `Examples.lean` meets them on a small system: the store and both budgets, renaming and undoing it, one order, all at once, and S-VERIFY-04's rule on the same records written as a map, through to a whole `SafeToDefer` (`records_safe_to_defer`). There the shortcuts take a search from 8 stored states to 6 with renaming, 5 with one order and 4 with both. `Counterexamples.lean` shows what dropping one does:

| Without | What goes wrong | Theorem |
|---|---|---|
| Comparing whole states | A violation is lost to a hash collision | `fingerprints_can_lose_a_violation` |
| A rule that ignores renaming | A violation is lost | `rule_that_singles_out_a_record_loses_a_violation` |
| A step that ignores renaming | A violation is **made up** | `step_that_singles_out_a_record_makes_up_a_violation` |
| Undoing the renamings | The printed run doesn't replay | `stored_trail_does_not_replay` |
| Undoing them correctly | An actual violation is refused as a defect, and never printed wrong | `wrong_undoing_is_refused_as_a_defect` |
| A line per action | A line that isn't so | `move_by_move_line_would_be_false_under_renaming` |
| Room for bytes | The search ends out of budget with a violation it never reached | `bytes_budget_can_hide_a_violation` |
| "nor both write records that one rule reads" | A violation is lost | `both_writing_what_the_rule_reads_loses_a_violation` |
| "neither write nor read each other's records" | A violation is lost | `reading_what_the_other_writes_loses_a_violation` |
| A limit on deferring | A violation is lost | `deferring_for_ever_loses_a_violation` |
| Deferring that ignores renaming | A violation is lost, though each shortcut is safe alone | `shortcuts_safe_alone_lose_a_violation_together` |

## How it lines up with the Rust

This is from reading `crates/temper-check/src/explorer/` at the commit that last changed this file. It's what Verus has to prove. Nothing here proves it, and the comparison below only tries it.

| Lean | Rust |
|---|---|
| `search`, `searchLevels` | `Walk::run_levels` |
| `keepNew`, `nextLevel` | `Walk::next_level`, `StateStore::insert` |
| `budgetRunOut` | The check on `Inserted::New` in `next_level`, then the bytes check in `run_levels`. Not the check on moves tried, or the bytes read at a kept refused send: see below. |
| `Bounds` | `SearchLimits` |
| `Ending`, `BudgetKind`, `Defect` | `Ending`, `BudgetKind`, `Defect`. Lean has fewer of each: see below. |
| `Store.bytes` | `Walk::stored_bytes`, which with no graph and no refused send kept is `StateStore::stored_bytes` |
| `System.canonically` | `Walk::canonicalize` |
| `undoRenamings`, `brokenRun` | `Walk::real_run`, `Walk::broken_run` |
| `explore` | `search` with `Shortcut::Renaming`, and with `noRenaming` for `Shortcut::None` |
| `replay` | `replay` |
| `Report.neverEnabledExpanded` | `never_enabled`, from `enabled` as the last level it finished left it |

### On random systems

`agreement/` has 18,000 random systems, written by `gen.py` with seed 7, and keeps what `explore` says of each: how it ended, the depth, the states, the actions never enabled over the states it went on from and a violation's actual run. `check.sh` holds Lean to those files. `checks/48-explorer-search` holds the Rust explorer to them, so the checks need no Lean.

| Set | What it stresses | End the same | Cut short by moves tried |
|---|---|---|---|
| `bytes` | Tight bytes budgets, 18 to 70 a state, with room for every move | 6,000 | 0 |
| `plain` | Small state budgets and depths | 4,644 | 1,356 |
| `sym` | Renaming on three records | 3,217 | 2,783 |

Anything else that differs fails that check, and so does a change in those counts. A search cut short must claim no more than Lean's. With moves tried counted and an action past its budget refused, in a throwaway copy of `search` with no proofs, all 18,000 end the same. So on these systems that is the only difference.

This is a comparison on small systems and proves nothing about the Rust. No set has a bytes budget in play with renaming on. States here are all one length, and no system has inputs, follow-ons or refused sends.

The bytes budget used to differ. `StateStore::insert` grew the table before it looked a state up, so seeing a state again could spend bytes, and 532 of the `bytes` set stopped where Lean's search didn't. S-VERIFY-04 and B-04 budget what is stored, so Lean was right and the Rust changed: it looks first.

### Where they differ

The first two are places where the Rust keeps to SPEC and Lean is behind it.

| The Rust | Lean | What it means |
|---|---|---|
| **Counts each move tried** against `max_states`, as S-VERIFY-04 counts each assignment of an action's inputs as an explored state. | Counts only new states. | The Rust can run out sooner, naming the same budget, so it refuses and never reports a false clean. But `search_finds_a_violation_within_its_bounds`, `search_visits_every_state_within_its_bounds`, `search_decides_a_finite_system` and what rests on them don't carry over as stated: room for the states isn't room for the moves. Nor does `BudgetKind.IsOver` for `maxStates`: the Rust can run out with nothing new in the next level. What a report claims it stored should carry over, and `search_keeps_to_budget`, since the Rust stops no later. |
| **Refuses an action past its budget** before anything runs, as `AssignmentsPastBudget`. | Has no such ending. | The same way round: the Rust refuses where Lean would run. |
| **Refused sends.** `SendRefused` takes the place of an ending that found nothing, and a refused run that doesn't replay makes any ending a checker defect. `refused_sends` lists the runs, and `search_sends` searches the whole state set for sends no rule's search reached. | Its step refuses a move or doesn't. It has no send, and only a violation's run is replayed. | Not modelled. |
| **A kept refused send spends bytes**, though it is a state seen again: the list's entry and the run the report will hold count from when it is kept, and the budget is read there too, in the middle of a level. | A state seen again spends nothing, and `Store.bytes` reads only the store. | The Rust can run out sooner, naming the same budget, so it refuses and never reports a false clean. A level with nothing new can stop it. `Store.RoomForBytes`, and the theorems resting on it, don't carry over to a search that keeps refused sends. |
| **A follow-on refused** gives a next state, its row gone, and `Taken::refuse_action` says so, so that move doesn't show its action enabled. Only the Rust's step (`temper_admission::explore_app`) does this. | A move with a next state is enabled. | The Rust's "never enabled" holds what Lean's would call enabled, only for such a follow-on, and it errs towards saying less was reached. Its random systems never refuse an action this way. |
| **Stops at the first** new state over `max_states`. | Counts the whole level. | The same ending, depth and states, as `budgetRunOut`'s comment says and the comparison shows. The report's `generated`, `tried` and `stored_bytes`, and the store past what it claims, include the level it left unfinished, and none of them is modelled. |
| **Saturates** its counts at `u64`, and at `u32` for a state's index and a move's ordinal. | Doesn't. | Past those it's `StoreFull` or a defect at replay. Not modelled. |
| **Stores can fail**, and states can fail to decode. | Its store can't. | See "Stores that fail" below. |
| **Liveness searches** also store a graph, and its edges count as stored bytes, so seeing a state again there does spend an edge's bytes. | Not modelled. | The edge is stored, so the count is right. See "Liveness" below. |

`Report::bytes_per_state` also divides all stored bytes, the unfinished level's too, by the states of the finished levels. So after a bytes stop the figure it prints overstates. It's no coverage claim, and it isn't modelled: see "What it prints" below.

## What's not done

- **The Rust.** Nothing connects this model to the Rust explorer. Verus proving that the Rust does this search (C-12) is a separate piece of work, and until then this says nothing about the code that runs. That includes `real_run`: `undoRenamings` is a model of it, and a bug in the Rust's own would still turn an actual violation into a defect.
- **The assumptions, on v2's step.** Nothing here shows that v2's step, rules or `tried` meet them. `SafeToDefer`, `RenamingsAreHarmless` and `KeepsToFootprint` also speak of every value of `State`, unreachable ones included. They can be met, but v2's step could fail one on a state no run reaches, even where the search is fine. Until they're shown, decision 50's rule stands: the shortcuts count only once proven, and the checks cross-check them.
- **The checks.** `checks/` doesn't run `check.sh` yet, so nothing runs these proofs on main, or holds Lean to `agreement/*.endings`. `checks/48-explorer-search` holds only the Rust to them. C-12's ledger row stays not met (decision 52).
- **Liveness.** Counterexamples to liveness rules and the one fairness predicate aren't modelled.
- **Branches never taken.** The step is opaque here, so there's nothing to say about branches.
- **A whole app.** This is one search for one rule. Sharing an app's state budget between its rules, and the app's own "never enabled" line, which lists what every rule's search lists, aren't modelled.
- **Stores that fail.** The Lean store can't fail, so `StateDoesNotDecode` and `StoreFull` aren't here, and `StateNotStored` is only the start of a run.
- **Many workers.** Only the sequential search is modelled, as S-VERIFY-04's core is. The shell that merges many searches isn't.
- **A search that chooses as it goes.** `tried` is a fixed function of the state, so a search deciding what to defer from what it has already seen isn't directly covered.
- **What it prints.** The report's text, the bounds it lists and its counts, `generated`, `stored_bytes` and the bytes per state it works out, aren't modelled. `Report.IsTrue` takes the bounds from outside the report.
- **Cost.** There's no claim about speed or memory. Since `Store.bytes` can be any function, the bytes budget is proven to stop the search when that count says so, and nothing is said about what a store costs in practice. `checks/48-explorer-search` holds the count to what the report's refused sends hold, each run counted with the start state it holds and no other, and on two fixtures of its own the heap to under twice the budget. The count leaves out what a list reserved past its length, a move's own heap (`size_of` sees only the move itself, and no fixture's move has any), the size it keeps of each start state, and the one run an ending holds. The states and the graph are read only at the end of a level, as Lean's search reads them, so one wide level can go past the budget before it stops.
- **The other references.** Decision 53's comparisons with Stateright and TLC, and decision 54's use of Lean as a reference, aren't here.

## Planted bugs

Each patch in `plants/` is a wrong version of a rule or a dropped case. Its first lines say what it gets wrong and which theorems must break. S-VERIFY-04's own plant, a silent cap while the report prints the bound it meant to reach, is `silent-cap.patch`.

`plants/run.sh` applies each to a throwaway copy. A plant counts as caught only if the build fails with an error inside one of the theorems it names: a parse error or a missing name catches nothing. `plants/RESULTS.txt` keeps the last run, and all 45 are caught.

A broken build shows a proof depends on what the plant changed. It doesn't by itself show the changed claim is false. `Counterexamples.lean` shows that for the assumptions, in the table above.

## Checking it

`lake` and `lean` 4.34.0 must be on PATH (`lean-toolchain` pins the version; `elan toolchain install leanprover/lean4:v4.34.0` installs it). Then:

```
./check.sh
```

It builds from nothing with warnings as errors, looks for anything in the source that could hide a claim from the kernel, compares `#print axioms` with `AXIOMS.txt`, runs every plant, and compares what the search says of the random systems with `agreement/*.endings`. `./check.sh --update` rewrites the kept outputs.

Build output goes to the repository's `target/lean-explorer`, which git already ignores.
