# The explorer's search and its shortcuts, in Lean

SPEC C-12 and decision 50: Lean proves the search and its shortcuts for any step function, and Verus proves the Rust does that search. This directory is the Lean half.

It proves things about a model of the search. It says nothing yet about the Rust explorer, and nothing here runs at install.

## What's proven

`Explorer/System.lean` says what the explorer is given: a `System` with initial states, the moves to try in a state, and a step that can be **any function**. Nothing in these proofs looks inside it. The rule is any function from one state to a yes or no, `bad`.

**The search** (`Search.lean`, `Coverage.lean`, `Finds.lean`), for any step function and any rule:

| Theorem | What it says |
|---|---|
| `search_report_is_true` | The states stored are exactly those within the depth reached, each once, and each way of ending claims only what is so. The rest of this table follows from it, apart from the budget. |
| `every_reported_violation_is_a_real_run` | A reported violation starts at an initial state, replays through the step, and is a shortest one. |
| `search_finds_a_violation_within_its_bounds` | A violation within the depth bound is found, if the budget has room for the states up to it. |
| `search_visits_every_state_within_its_bounds` | Under the same bounds, with no violation stopping it early, every state within the depth is visited. |
| `search_decides_a_finite_system` | If the reachable states fit in a list and both bounds are at least its length, it reports a violation exactly when one is reachable, and ends exhausted exactly when none is. |
| `search_keeps_to_budget` | It stores no more than its budget. Level 0 is always checked, even if the initial states alone are over it. |
| `never_enabled_is_exact` | The "never enabled" line is exactly true within the depth reached. |

A search can't stop at a silent cap: stopping short has its own ending, and that ending has to be right that the budget was too small.

**The shortcuts**, each for any step function that meets the assumptions below:

| Shortcut | Theorems | What happens to depth |
|---|---|---|
| State hashing (`Hashing.lean`) | `hashTable_is_lawful`: a table comparing whole encodings is a lawful store for any hash, collisions included, so all of the above holds of it. | Nothing changes. |
| Renamed records as one state (`Symmetry.lean`) | `search_up_to_renaming_is_true`, `search_up_to_renaming_finds_a_violation`: no violation lost and none made up, and what is stored is exactly the canonical forms of the real states. | Exact: `count` moves are `count` moves. |
| One order of independent moves (`OneOrder.lean`) | `one_order_keeps_a_violation`, `one_order_finds_a_violation`, `search_trying_one_order_is_true`, `one_order_exhausted_means_clean`: no violation lost and none made up. | **It changes.** See below. |
| S-VERIFY-04's rule about records (`Footprints.lean`) | `independent_of_may_try_one_order`: moves that "neither write nor read each other's records nor both write records that one rule reads" are independent, for a step that keeps to its records. | |
| All three at once (`AllTogether.lean`) | `all_shortcuts_find_a_violation`, `all_shortcuts_report_truly`. | As for one order. |

### Trying one order does not keep depth

Decision 50 asks that the shortcuts lose no violation. Trying one order loses none in the end, but it doesn't keep "within its bounds" as it stands, and no proof could. A deferred move runs later, so a violation `count` moves away can be further than that in the reduced search.

`Examples.one_order_moves_a_violation_deeper` shows it with every assumption met: a violation two moves away is found by a full search to depth 2, missed by a reduced search to depth 2, and found by a reduced search to depth 3.

What is true, and proven:

- A reduced search that ends **exhausted** means no violation at any depth.
- A reduced search to depth `count * (maxRank + 1) + maxRank` covers `count` real moves. `maxRank` is the bound on how long a move can be put off.
- With this shortcut on, "explored to depth N" means N moves of the reduced search, not N real moves. A report has to say so to keep S-VERIFY-04's coverage claim exactly true.

## What's assumed

**Trusted:**

- Lean 4.34.0's kernel and its three standard axioms (`propext`, `Classical.choice`, `Quot.sound`). `AXIOMS.txt` keeps `#print axioms` for each main theorem. There is no `sorry`, no axiom of our own and no compiled evaluation (`native_decide`).
- That the statements say what SPEC means. The kernel checks each proof, not whether `search` is the search we mean or `Report.IsTrue` is the claim we mean, so a person has to read those two.

**About the search, always:**

- `moves` is the whole of what gets searched. Every bound on inputs and on the number of records is a bound on that list, so a theorem says nothing about a move it leaves out. "Found if it exists" means in this finite instance, never in the app at every size.
- The step is a function: one state and one move give one outcome or a refusal.
- The rule looks at one state, so this is safety only. Each theorem takes one rule at a time, and S-VERIFY-04's clause about what "one rule reads" has to hold for each rule searched.
- The store is lawful: it holds exactly what was put in it (`Store.Lawful`).

**For a hash table:** the encoding is one-to-one. Nothing is assumed about the hash.

**For renamed records** (`RenamingsAreHarmless`):

- A renamed initial state is an initial state.
- A renamed step is a step, so the app can't treat one record of a type differently from another.
- The rule gives the same answer on renamed states. It may compare records, and can't single one out.
- The canonical form is a renaming of the state, and renamed states share one canonical form.

**For one order** (`SafeToDefer`):

- A run of deferred moves stays independent of every move tried.
- If anything can run, something tried can run.
- A move can't be put off for ever: every step taken while something runnable is deferred lowers a `rank`, which stays at or below `maxRank`.

**To get independence from S-VERIFY-04's rule** (`KeepsToFootprint`, `RuleReads`):

- A move changes only the records it declares it writes.
- Whether it can run, and what it writes, depend only on the records it declares it reads.
- The rule depends only on the records it declares it reads.
- A record is any part of the state a move can touch. A queue, counter or log position two moves both write is a shared record, so those two aren't independent.

**To use one order and renaming together:** the choice of what to defer ignores renaming (`harmless_trying_only`).

So that these aren't vacuous, `Examples.lean` meets them on a small system: the store, renaming and one order all at once, and the assumptions about records on the same records written as a map. There the shortcuts take a search from 8 stored states to 6 with renaming, 5 with one order and 4 with both. It also shows what dropping one does:

| Without | What goes wrong | Theorem |
|---|---|---|
| Comparing whole states | A violation is lost to a hash collision | `fingerprints_can_lose_a_violation` |
| A rule that ignores renaming | A violation is lost | `rule_that_singles_out_a_record_loses_a_violation` |
| A step that ignores renaming | A violation is **made up** | `step_that_singles_out_a_record_makes_up_a_violation` |
| "nor both write records that one rule reads" | A violation is lost | `both_writing_what_the_rule_reads_loses_a_violation` |
| "neither write nor read each other's records" | A violation is lost | `reading_what_the_other_writes_loses_a_violation` |
| A limit on deferring | A violation is lost | `deferring_for_ever_loses_a_violation` |

## What's not done

- **The Rust.** Nothing connects this model to the Rust explorer. Verus proving that the Rust does this search (C-12) is a separate piece of work, and until then this says nothing about the code that runs.
- **The assumptions, on the real step.** Nothing here shows that v2's real step, rules or `tried` meet them. Until they're shown, decision 50's rule stands: the shortcuts count only once proven, and the gate cross-checks them.
- **The gate.** `checks/` doesn't run `check.sh`, because adding it needs Sesh's approval. C-12's ledger row stays not met (decision 52).
- **Liveness.** Counterexamples to liveness rules and the one fairness predicate aren't modelled.
- **Coverage beyond moves.** "Branches never taken" isn't modelled, since the step is opaque here. "Actions never enabled" is.
- **Many workers.** Only the sequential search is modelled, as S-VERIFY-04's core is. The shell that merges many searches isn't.
- **Replaying a renamed run.** A trail stored under renaming replays through the canonical system. A real run of the same length is proven to exist, and undoing the renamings to get it isn't modelled.
- **A search that chooses as it goes.** `tried` is a fixed function of the state, so a search deciding what to defer from what it has already seen isn't directly covered.
- **Cost.** There's no claim about speed or memory, and the budget here counts levels and stored states rather than B-04's units.
- **The other references.** Decision 53's comparisons with Stateright and TLC, and decision 54's use of Lean as a reference, aren't here.

## Planted bugs

Each patch in `plants/` is a wrong version of a rule or a dropped case. Its first lines say what it gets wrong and which theorems must break. S-VERIFY-04's own plant, a silent cap while the report prints the bound it meant to reach, is `silent-cap.patch`.

`plants/run.sh` applies each to a throwaway copy. A plant counts as caught only if the build fails with an error inside one of the theorems it names: a parse error or a missing name catches nothing. `plants/RESULTS.txt` keeps the last run, and all 28 are caught.

A broken build shows a proof depends on what the plant changed. It doesn't by itself show the changed claim is false. `Examples.lean` shows that for the shortcuts' assumptions, in the table above.

## Checking it

`lake` and `lean` 4.34.0 must be on PATH (`lean-toolchain` pins the version; `elan toolchain install leanprover/lean4:v4.34.0` installs it). Then:

```
./check.sh
```

It builds from nothing with warnings as errors, looks for anything in the source that could hide a claim from the kernel, compares `#print axioms` with `AXIOMS.txt`, and runs every plant. It takes under a minute. `./check.sh --update` rewrites the kept outputs.

Build output goes to the repository's `target/lean-explorer`, which git already ignores.
