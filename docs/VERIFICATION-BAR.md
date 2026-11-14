# Against the bar: the checker and the explorer, measured

Sesh's bar, in his words: "prove checker and stateexplorer (with cross entitiy inv) needs to be as accurate as most
accurate existing ones, and faster than fastest existing", and "needs to win across ... board and ... single core and
multi core. And obviously they need to be correct first and then fast". He named the tools to beat: Bend for the proof
checker, and Stateright and TLC, "the typescript version" (`tla-ts`), for the explorer.

**Where it stands: not met.** On accuracy nothing here found a wrong answer from ours. On one core, against Stateright on the same
step, main's search wins `registry:8`, `shop:3:3` and `shop:4:2` and loses `calls:3:3` by 8%; tpp is faster than both on `shop`
and `calls`. At 8 threads, with `explorer-speed`'s many-core search, which is not on main yet, ours wins `registry:8` and loses
`shop` and `calls` to Stateright. On the private ports, admission at 8 threads is no faster than at 1.

This file holds public results only. The private ports were measured on the laptop, by app id and counts, and those are kept
outside this repo. Every number here is from a run on the laptop, under `nice -n 5`, on a machine other agents were loading, so
a wall time is the least of its runs and two rows from different hours can differ by more than the tools do. Instructions
do not move with load. A row that did not run says so.

To run them again:

- `explorer-check bar <shape> <rule> <ours|ours-renaming|stateright|hand> <threads>`, in `checks/explorer/src/bar.rs`. With
  `BAR_CLOCK=1` it counts no heap, as what admission runs has no counter on its heap: only those runs are quoted as wall time.
- `explorer-check bar-cfg <shape> <rule>` prints the model for TLC, tpp and tla-ts on the same instance.
- `explorer-check bar-phases <shape> <rule> <none|renaming>` says which part of a search spent its instructions.
- `explorer-check bar-app <app> <most moves>` sets the explorer beside Stateright on each safety rule of an app.
- `explorer-check proof-bar <solvers> <scratch> <out> <question or app>..` sets the checker beside Ethos and Logos.

## The explorer

### What ran, on one core and on eight

**One core, after the search's memo and store changes (10 November, a quieter workspace).**
- Where and when: workspace-temper-v2-8, held from new runs from 01:30 to 01:34 UTC.
- How: each run pinned to one core with `taskset`; ours, Stateright and TLC (1 worker) one after another, so each saw the same load; least of 3, in seconds, the 1-minute load range beside each row.
- Ours: main with bfcc245a8's four changes and the `calls-plain` shape (`fb4b9d5c4`), built on that workspace.
- Every tool reached the same states on each shape.
- tpp and tla-ts weren't run this time; their last numbers are in the next table.

| | Ours | Stateright | TLC, 1 worker | Load |
|---|---|---|---|---|
| `registry:8` | 0.389 | 0.512 | 4.919 | 5.3 to 5.7 |
| `shop:3:3` | 1.223 | 1.445 | 3.450 | 4.3 to 5.1 |
| `shop:4:2` | 6.333 | 7.041 | 7.619 | 2.9 to 4.5 |
| `calls-plain:3:3` | 2.535 | 5.395 | 26.117 | 2.3 to 2.9 |
| `calls:3:3`, with sentences | 6.361 | 5.390 | | 1.8 to 2.0 |

- `calls-plain` is the calls machine with no sentence on a refused send. It's the like for like with Stateright and TLC, which keep no run of a refused send.
- `calls` with sentences (`journal_only`) has the search keep and replay a run for every one of its 1.41 million refused sends, for the report. Only the explorer's own fixtures set `journal_only`: no app's search does (`docs/NOT-WIRED.md`). So no app outside those fixtures pays that, and the row counts work Stateright doesn't do.
- What changed since the table below: the move memo looks up by the records part's number first (`4a51a83de`); the store compares a state with a slice's own equality (`a2e4cc77a`); a working table's shard is picked by the hash's high byte, as its bucket was by the low bits (`5590beaec`); and a move's input is shared (`2de3638aa`). On `shop:3:3` that is 31% fewer instructions per generated state, with every count unchanged.
- Many cores: the threaded search (`explorer-speed`, merged with main and made to start no threads on a small level) is held for Sesh's words under LANDING.md rule 7, as it changes files under `checks/`.

**On a workspace, loaded host.** workspace-temper-v2-8, 16 CPUs, a Xeon at 2.5 GHz with about half the laptop's speed on one core,
22:18 to 22:30 UTC on 9 November, held from new runs while older ones finished, so its 1-minute load was 3.5 to 8.6 throughout. Each
cell is the least of 3 runs, in seconds, with the load at that run's start beside it; every run reached the states below. Main's search
is main at the time (one thread), "many-core" is `explorer-speed`'s search at d3dd7393b, not on main, and every binary was built on a
workspace. TLC's times include starting its JVM; tla-ts's are its own.

| | `registry:8` | `shop:3:3` | `shop:4:2` | `calls:3:3` |
|---|---|---|---|---|
| main, 1 thread | 0.433 (8.6) | 1.991 (5.7) | 9.08 (6.3) | 6.79 (7.2) |
| Stateright, 1 | 0.606 (7.2) | 1.989 (5.4) | 8.95 (6.6) | 5.75 (7.7) |
| TLC, 1 worker | 3.27 (7.2) | 1.92 (5.2) | 5.37 (5.6) | 22.0 (4.7) |
| tpp, 1 | 0.909 (8.1) | 0.433 (6.2) | 1.78 (5.4) | 8.79 (3.8) |
| tla-ts, 1 | 1.96 (6.8) | 1.41 (4.9) | 5.42 (5.7) | 28.9 (3.5) |
| many-core, 8 threads | 0.143 (8.6) | 0.983 (7.0) | 4.42 (5.4) | 3.24 (5.5) |
| many-core, 16 | 0.168 (8.6) | 0.858 (5.4) | 3.74 (5.7) | 3.17 (5.2) |
| Stateright, 8 | 0.430 (7.2) | 0.846 (5.2) | 3.73 (6.0) | 2.22 (7.3) |
| Stateright, 16 | 0.465 (7.3) | 0.682 (5.2) | 3.03 (6.2) | 2.92 (7.2) |
| TLC, 8 | 1.68 (7.7) | 1.35 (4.9) | 2.43 (5.5) | 6.62 (4.2) |
| TLC, 16 | 1.69 (7.7) | 1.33 (5.1) | 2.24 (5.0) | 5.45 (4.9) |
| tpp, 8 | 0.160 (7.7) | 0.099 (5.7) | 0.353 (4.4) | 1.60 (3.5) |
| tpp, 16 | 0.172 (7.3) | 0.104 (5.1) | 0.398 (5.0) | 1.75 (4.6) |
| tla-ts, 8 | 1.23 (7.0) | 1.07 (4.9) | 1.91 (5.5) | 5.92 (3.9) |
| tla-ts, 16 | 1.76 (7.3) | 1.42 (5.1) | 2.60 (5.0) | 6.14 (5.5) |

On one core main's search beats Stateright on `registry:8` by 29%, ties it on `shop`, and loses `calls:3:3` by 18%; it beats TLC and
tla-ts on `registry:8` and `calls:3:3` and loses `shop:4:2` to both by 1.7 times; tpp beats it on `registry:8` and both `shop` shapes, by
4.6 and 5.1 times on `shop`, and ours beats tpp on `calls:3:3`. On many cores tpp wins every shape.

Each row is one search under one rule across records, all reaching the same number of distinct states, by the same depth. `shop`
runs through the production step, with the rule read by the production interpreter, and `registry` and `calls` are step functions
written by hand. TLC, tpp and tla-ts read a TLA+ module of their own, and `shop` is read from `shop_exact.tla`. Stateright drives
the same step through the same `offered_moves`. `hand` is Stateright on a model written for it. Ours has no many-core search on
main, so its 8-thread cells are empty here, and the next table measures `explorer-speed`'s.

| Shape | States | Ours | ours, renaming | Stateright | hand | tpp | tla-ts | TLC |
|---|---|---|---|---|---|---|---|---|
| `registry:8`, one core | 76,544 | 0.19 s | 0.24 s | 0.32 s | 0.16 s | 0.37 s | 1.20 s | 1.84 s |
| `registry:8`, 8 | | none | none | 0.19 s | 0.12 s | 0.08 s | 0.84 s | 0.97 s |
| `shop:3:3`, one core | 82,240 | 0.93 s | 0.41 s | 0.96 s | not written | 0.22 s | 0.83 s | 1.21 s |
| `shop:3:3`, 8 | | none | none | 0.52 s | | 0.07 s | 1.03 s | 1.35 s |
| `shop:4:2`, one core | 315,900 | 4.81 s | 1.42 s | 5.11 s | not written | 0.79 s | 2.76 s | 2.77 s |
| `shop:4:2`, 8 | | none | none | 1.78 s | | 0.22 s | 1.44 s | 1.42 s |
| `calls:3:3`, one core | 1,291,266 | 8.80 s | 1.14 s | 2.73 s | not written | 3.55 s | 13.40 s | 11.22 s |
| `calls:3:3`, 8 | | none | none | 3.32 s | | 1.18 s | 4.49 s | 4.73 s |

Those are the build that landed with this file, one after the other within minutes, the least of 2 or 3 runs. Ours on `shop:3:3` peaked
at 69 MB against Stateright's 42 MB, TLC's 381 MB and tpp's 23 MB, and ours on `calls:3:3` at 606 MB against 154 MB, 2,331 MB and
512 MB.

Many cores, `explorer-speed`'s search at d3dd7393b, which is that branch's and not yet main's, beside Stateright on the same step, at
one and at 8 threads. Built on a workspace and run on the laptop, 16 threads, at 19:07 to 19:13 UTC on 9 November with its 1-minute
load at 3.2 to 4.7: the least of 3 runs, ours and Stateright's in the same window, every run reaching the states above.

Main's own search on one core, at fa20fdce8 with the shared refused runs, beside Stateright, built on a workspace and run on the laptop at
19:26 UTC with its 1-minute load at 2.4 to 2.8 on 16 threads, the least of 3: `registry:8` 0.150 s against 0.219, `shop:3:3` 0.849 against
0.899, `shop:4:2` 4.73 against 4.80, `calls:3:3` 2.69 against 2.49. So on one core ours wins three of the four, by 31%, 6% and 1.5%, and
loses `calls` by 8%.

| Shape | Ours, 1 | Ours, 8 | Stateright, 1 | Stateright, 8 | At 1 | At 8 |
|---|---|---|---|---|---|---|
| `registry:8` | 0.16 s | 0.066 s | 0.24 s | 0.17 s | ours wins | ours wins, 2.5 times |
| `shop:3:3` | 0.84 s | 0.40 s | 0.86 s | 0.35 s | ours by 3% | ours loses by 17% |
| `shop:4:2` | 4.52 s | 1.97 s | 4.52 s | 1.56 s | a tie | ours loses by 26% |
| `calls:3:3` | 4.38 s | 1.51 s | 2.51 s | 0.96 s | ours loses | ours loses, 1.6 times |

That branch has neither the shared refused runs nor the run each shares with the last, so its `calls` is 13,955 instructions per
generated state where main's is now 7,186. On one core ours and Stateright scale alike; at 8 ours goes 2.2 to 2.9 times faster and
Stateright 1.4 to 2.9. Where ours waits on one thread, measured on `shop:4:2` at 8: of 2.32 s, the workers' share 1.72 s, putting what
they made into the store in level order (`take_made`) 0.47 s, and on `calls:3:3` building the refused runs 1.00 s of 2.22 s. Those two
are what is left to share out.

On the 113 private ports through admission's production path (`judge_rules_on`, wired over that branch), one port at a time on the
laptop at load 3 to 11: all 342 rules' verdicts and searches the same at 1, 2, 4, 8 and 16 threads, run one search after another
or side by side, and no faster: all ports' admission 11.0 s at 1 thread one after another, 11.3 to 14.2 s side by side at 1 to 16.
Proofs are 6 to 8 s of it and run one after another, and a search on more threads got slower, which points at what the searches of
one app share.

Ours with the renaming shortcut, which is what admission runs, reaches fewer states: 3,486 of `shop:3:3`, 9,400 of `shop:4:2`
and 49,970 of `calls:3:3`. On `registry:8` it can't rename 8 records within its limit, so it reaches them all. No other tool here
ran with symmetry, so that column compares no like with like, and it gave the same answer as ours without it on every rule that
finished on both.

`calls` is where ours loses most to Stateright, and most of that is work no other tool does: a report keeps a run for each refused
send, 790,560 of them on `calls:3:3`, and shows each is an actual run by replaying every move of it through the step. A scratch
build with that loop skipped took 3,244 instructions per generated state against Stateright's 5,359, and 3.2 s against 4.4 s in
the same minutes, so the search itself is not what loses there. The loop stays, as a report's run must be an actual run. First
each run read what it shares with the last one instead of working it out again, 1.67 levels a run instead of 9: 14,807
instructions per generated state to 9,781, with every move still replayed. Then, by Sesh's "3 yes" (decision 116), a prefix two
runs share replays once, and a run is shown actual as a copy of a move is that move, which `renamings_are_lawful` asks: 9,781 to
7,186, against Stateright's 5,577. Every one of the 15,942 refused runs of the search suite and the 9,311 of the follow-ons came
out the same, in order, as did each checker defect. A scratch build held each run to one worked out from nothing, on at least
15,948 runs of the search suite and 9,311 of the follow-ons, and none differed. The wall times in the table above are from before
that; on the build after it, in the same minutes on the loaded laptop, ours took 6.8 to 10.9 s and Stateright 3.3 to 5.8 s on one
core.

Read by row, on one core and with no renaming:

| Against | Ours wins | Ours loses |
|---|---|---|
| Stateright on the same step | `registry:8`, `shop:4:2` by 6%, `shop:3:3` by 3%, which is noise | `calls:3:3`, 3.2 times |
| Stateright on a hand model | | `registry:8`, by 3 hundredths |
| TLC | `registry:8`, `shop:3:3`, `calls:3:3` | `shop:4:2`, 1.7 times |
| tla-ts | `registry:8`, `calls:3:3` | `shop:3:3` by 12%, `shop:4:2` 1.7 times |
| tpp | `registry:8` | `shop:3:3` 4.2 times, `shop:4:2` 6.1 times, `calls:3:3` 2.5 times |

| Shape | Ours, instructions per generated state | Stateright on the same step | Ours, bytes of heap per state |
|---|---|---|---|
| `registry:8` | 4,463 | 5,425 | 84 |
| `shop:3:3` | 19,470 | 21,414 | 921 |
| `shop:4:2` | 21,046 | 22,473 | 1,113 |
| `calls:3:3` | 9,781 | 5,577 | 496 |

Stateright on the same step is the same step, so it gains by what follows as much as ours does. Those counts are of the build that
lands the run each refused send shares with the last, on main of 9 November at about 17:45 UTC.

### D64, a model of a log and its failover

Rust's D64 model, wrapped as an `ExploreStep` outside this repo, with every property as one rule. With the fill time of each
log position kept, as the TLA+ keeps it, it reaches TLC's and tpp's 15,034,557 distinct states at depth 28. Without that, which
is what the earlier 9.5M numbers ran, it reaches 9,500,997. TLC and tpp count 105,395,774 generated states where the Rust
counts 50,625,079. The Rust model doesn't count a step that changes nothing, which is part of that, and how much of it was not
measured.

| 15,034,557 states | Wall | CPU | Peak memory | Instructions per generated state |
|---|---|---|---|---|
| ours, one core | 84.7 s | 82.6 s | 2.9 GB | 17,842 |
| Stateright, one thread | 153.4 s | 136.5 s | 4.0 GB | 11,705 |
| Stateright, 8 | 60.3 s | 371.7 s | 4.0 GB | 11,695 |
| tpp, 8 workers | 206.0 s | 1,060.2 s | 29.4 GB | |
| TLC, 8 workers | 529.5 s | 2,655.9 s | 5.2 GB | |
| tla-ts, 8 workers | did not finish in 1,800 s | 6,295 s by then | 9.8 GB by then | |

All in one hour on the loaded laptop, one after the other, but for tla-ts, an hour before. On the same model on 7 November, on
an emptier machine: TLC 213.9 s and tpp 92.6 s, at 8 workers. tpp ended twice on SIGTERM under a 22 GB memory cap, and with
no cap it peaked at 29.4 GB.

The first bad run of plant P6, rule SC-4: ours 0.31 s and 28 MB, Stateright 0.50 s on one thread and 136 MB, 0.12 s on 8, and all
at the same 9 moves. By TLA+, with 136,858 distinct states before it stops: tpp 0.86 s, TLC 3.4 s, and tla-ts 3.9 s, 10 states
in each trace. To run tla-ts, `Repeat` comes out of `Apalache.tla`, which `B2` doesn't call, as tla-ts refuses an operator
passed on as a parameter. Ours and Stateright search the Rust model and stop at another count: 203,160 and about 207,150.

### Accuracy

- **The same states.** `same_states.rs`, on every run of the checks: the production step reaches TLC's count of states and depth
  on `shop_exact.tla`, at 2 and 2, 3 and 2, and 2 and 3 records, and each rule's first bad run is as long as TLC's. By hand on
  `shop:3:3`, `shop:4:2`, `calls` up to 1,291,266 and `registry:8`, all six tools count the same distinct states, but for ours
  with renaming and the first-bad-run stops.
- **`shop.tla` did not show this before.** `checks/explorer/src/compare.rs` compares the search's states with TLC's after
  reading each down to the module's variables, and `shop.tla` leaves out which invoice a refusal came from. So the two
  "agreed" at 1,144 and 664 states. That is no bug in the search, but it was no check of the count either, and `shop_exact.tla` is.
- **Apalache**, 0.62.4, on `registry` with 3 records, with type annotations: `nobody_is_denied` false at 4 moves, as ours says,
  in 3 s. `one_holder_at_most` holds to length 6 in 4.6 s, and length 12 did not finish in 400 s. Ours searches all 134 states
  in a third of a millisecond. It is bounded and symbolic, so this is a check of an answer and no race.
- **Where another tool found what ours missed, now closed.** A search held 2 records of a type a rule names and 3 of one it
  compares. A rule "at most two lamps are lit", written with `filter(..).size() <= 2`, goes through its table once, so it got 2
  records and its search found nothing, where TLC at 3 records finds it in 3 moves. Its verdict was
  `rejected-needs-coordination`, never proven. Now a number a rule compares a count of records with asks for one more record than
  that number, of every type the rule names: a size, a size across two types, a fold. A table gone through N times at once asks
  for N. A number past `RECORDS_A_COUNT_TAKES`, which is 8, asks for nothing, since no search could reach it inside a rule's budget.
  So a rule like that keeps what it names and goes to its proof, and its report prints what it held. What each search runs over
  from what it is asked for is what `checks/49-core-proofs` proves of `bounds.rs`, and the number itself comes from `explore_app`,
  which is outside those proofs. `same_states.rs` holds each form
  to TLC at the size that finds it, on the same states and first bad run, and at too few, where TLC finds nothing either. The
  number must be a literal: a rule comparing a count with a field or a sum of fields is not followed.
- **What that cost.** Nothing on actual apps' rules: on the private ports, on the laptop, the second step before and after this
  gave every rule the same verdict, depth, states and moves tried, as none of them compares a count of records with a number.
  Their counts are kept outside this repo. On the public sample `lamps` with those two rules, the second step now finds both
  false, at 3 and at 4 lamps, on 249 and 990 states.
- **Not exercised:** TLC or tla-ts on an actual app's rule. No tool here reads an app but through the one step, so what holds
  actual apps' rules to an outside reading is Stateright on the same step, which shares that step's meaning, and the small apps
  above. The tools not run: Spin, Alloy, FizzBee and P, none pinned here.

### Where the production step's instructions went

`shop:3:2`, instructions per generated state, by the same search and the same states throughout:

| After | Per generated state, no renaming | With renaming |
|---|---|---|
| where it stood | 277,676 | 879,189 |
| a state shared until written, bytes with no copy, refusal at the source | 158,115 | 435,231 |
| a rule's reading kept for a set of records | 139,503 | |
| names and text shared, not copied (`temper-ir`) | 75,354 | |
| what an instance offers, names read once | 61,033 | |
| what the step said of a move on its actor's records kept | 46,254 | 202,296 |
| each row with its bytes | 33,457 | 140,824 |
| each part of a state with its bytes, under each renaming | 33,403 | 69,601 |
| what a move leaves worked out once for each part | 20,146 | 58,046 |

What is left, on `shop:3:2` with no renaming, of 20,146 a generated state: the step 12,600, at 4.55 moves tried for each generated;
the search's own code 4,700; offering moves 1,300; reading a rule 400; reading a state 400; writing one 400.

Those tables are one search's working, in `AppOnTheStep`, kept per search and forgotten past a size. They hold only what can be
worked out again. `checks/47-determinism` allows this crate no thread-local, no hash map from `std`, no pointer's value and no lock
of its own, so the tables hash the same on every run and the locks are `temper_io::shared`.

The step reads the move and the records of its own actor and nothing else, and each move of a search has one time and one
principal, so what it said it says again, and that is the one thing that makes an actual move cheap. It runs no second meaning:
the step still decides each first time, and `same_states.rs` holds each saved refusal to the step.

What these tables are worth, measured: with the step from before them grafted onto today's main, the same states cost 164,773
instructions per generated state on `shop:3:3` and 155,127 on `shop:3:2`, 8 to 9 times what they cost now. With names and text owned
instead of shared, `shop:3:3` costs 30,786 and `shop:4:2` 33,648, about 1.65 times. Two checks read what such a table is.
`checks/45-app-input` and `checks/48-scope` read `Name` and `Text` as plain values, by item and by what each holds, by Sesh's "3 yes"
(decision 112), and `checks/48-scope` skips its holder rule for `crates/temper-admission/src/explore_app.rs` alone, with its static
rule still reading that file, by his "1 2 3 all yes" (decision 113), as `Name` sits in a table of one search's, which goes when the
search does.

## The proof checker

On the public questions in `proofs/checker/questions`, by `proof-bar` at 7ecc913a, each proof as cvc5 1.4.2 wrote it, with
Ethos under `--require-proof-of-false`, since without it Ethos says correct of a proof cut short.

| 38 questions | |
|---|---|
| cvc5 said unsat, sat, unknown | 33, 3, 2 |
| ours accepted, of the 32 it could read | 31 |
| Ethos and Logos accepted | 32 of 32 |
| accepted by ours and not by Ethos | 0 |
| Z3 on what ours accepted | agrees on all 31 |

`uses_a_real_number` is a real number, which no part of the checker reads, as `proofs/checker/manifest.txt` expects. The one
gap is `square_is_never_negative`, refused at `arith_mult_sign`, a sign of a product of unknowns, which the table has no row
of: the manifest has it as not yet. `budget_with_multiplication`, refused before at a `let` of `to_int`, is accepted: the
translator writes cvc5's steps over real numbers in integers, by `int_geq_scaled` and `int_eq_scaled`.

On the public sample apps that give questions (`checks/explorer/gate_apps`, `checks/admission-binary`, `checks/one-meaning`,
`checks/kernel-generic/registry`), 16 questions: cvc5 proved 6, ours accepted 5, and Ethos and Logos accepted all 6. The one
ours refuses is on `lamps`, at `quant-miniscope-or`, a quantifier over an `or` split into one for each disjunct, which has
no row. Before `quant-merge-prenex` had a row, that proof was refused earlier, at it. Ours accepted none that Ethos refused.

Broken proofs: 5,649 mutants of the 31 accepted public proofs, every one refused by ours. Of 418 of those handed to Ethos,
Ethos said correct of one, with two arguments swapped. Of the sample apps' 1,407, ours accepted one, a proof cut down to a
question's own fact `false`, which refutes the question, as `mutation.rs` doesn't expect: nothing false was accepted.

| Per accepted proof, public questions | p50 | p95 | largest |
|---|---|---|---|
| ours, translate and check | 0.13 ms | 0.74 ms | 0.81 ms |
| ours, instructions | 2.2 M | 10.8 M | 10.8 M |
| Ethos, own process | 20.1 ms | 26.4 ms | 31.7 ms |
| Ethos, instructions | 204 M | 251 M | 251 M |
| Logos, own process | 3.2 ms | 8.5 ms | 9.7 ms |
| Logos, instructions | 6.7 M | 83.7 M | 86.7 M |

Ours runs in process and each of those starts a process. Ethos reads cvc5's rule files each run, and no proof took it under about
200 M instructions. The largest public proof is 528 commands. Of the private ports, the same comparison and its counts are kept
outside this repo: there, every proof Ethos accepts ours accepts too.

**Bend: the same work, in `checks/checker-bar`.** Bend checks dependent types by reduction and ours checks the steps of a
refutation, so `checks/checker-bar` writes Bend's own bench, `proofs_<n>`, as questions with the same rewrites, and Temper's
claims that an earlier trial proved in Bend as questions, and its README says how comparable each reading is. On this laptop,
9 November, at 7ecc913a: on `proofs_3200`, 17,074 cases, ours 449 ms and 5.51e9 instructions on one core against the BendTT
kernel's 946 ms and 10.29e9, and 230 ms against 431 ms with each side's reading of definitions taken off, which is the fairest
reading; on 16 threads 70 ms against BendTT's 201 ms in 16 files at once. It loses the least favourable reading, our whole
against Bend's theorems alone, 449 ms against 431 ms. On Temper's 30-state machine, an agent's proof against Bend's agent's
proof, 16.6 ms and 167e6 instructions against 22.2 ms and 251e6; cvc5's proof, twice as long, takes fewer instructions than
Bend's, 240e6, and more time, 28.5 ms.

## What a verdict says is not yet proven

`NOT_YET_PROVEN` in `crates/temper-check/src/checker/basis.rs` is what a verdict's basis prints. `checks/43-small-checker` pins it,
and its comment says it changes only with Sesh's approval: he gave it (decision 101, item 17). What each line can say today, by
what ran:

- **That the checker's Rust applies exactly the rule table.** `checks/49-core-proofs` proves one way, that a proof it accepts Lean's
  checker accepts. Left: that `lean.rs` says what Lean says, compared only by reading, that the reader takes all its grammar and
  reads it as cvc5 and Z3 do, and the calls around `run_proof` that name SHA-256 and the table.
- **That the table's rules are sound.** `checks/49-lean-checker` proves it of the rules as Lean states them, so the line goes.
  What that rests on is in the trusted base.
- **The translation.** `checks/49-lean-translation` proves valid questions mean the rule holds in Lean's model of the IR,
  `checks/49-lean-link` that an accepted proof makes a question valid, and `checks/49-core-proofs` which moves each question asks
  about and what it asks, and what `sorted_terms.rs` writes for a literal truth or a number an `i128` holds, arithmetic, a
  comparison, a negation, a moment a wait later, two moments apart, a count left and a truth's `not`. Left: that it writes each other operation's meaning as its text, that each
  method calls in its line what is proved, and that Lean's model is the Rust step, which `checks/49-lean-meaning` only samples.
- **The step.** `checks/49-core-proofs` proves what one action decides and what each check reads, in terms of its operations, and
  `integers.rs`'s arithmetic. Left: what each other operation gives, in `on_values.rs`, `on_terms.rs` and `sorted_terms.rs`.
- **The explorer's search.** `checks/49-lean-explorer` proves the search and its shortcuts for any step function, and
  `checks/49-core-proofs` that the Rust does it as far as its reported runs, what it covers, what its reports hold, what a liveness
  search that finds no run has missed, what one search runs over, what each is left of the app's budget and that it renames only
  by renamings. Left: how a report prints what it holds, `Setting::of` and `OnThisApp`, and `explore_app`, which tells the search
  what an app's moves, states and rules are and which `checks/explorer` holds to TLC on small apps, and no further.
