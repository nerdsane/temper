# Quint with TLC, and Stateright: the log and timers models

Build decision 41 asks for the new log and timers models both ways, compared on readability, bugs caught and speed. This file is that comparison.

**Who wrote this.** The agent that wrote the Quint side wrote this file. Another agent wrote the Stateright side. Every number can be rerun with the commands below. The section on reading is one reader's judgement, by an author of one side, and nobody neutral has checked it.

## In short

| | Quint with TLC | Stateright |
|---|---|---|
| Same state graph, log, 1,864,604 states: wall, CPU | 77 to 103 s, 184 s of CPU | 13 to 14 s, 16 s of CPU |
| Same state graph, log, 10,653,431 states | 755 s, 1,207 s of CPU | 89 to 195 s, 108 s of CPU |
| Same state graph, timers, 2,899,602 states | 271 to 399 s, 530 to 564 s of CPU | 13 to 23 s, 24 to 26 s of CPU |
| Same state graph, timers, 13,083,717 states | stopped by the 20-minute timeout, twice: no result | 104 to 185 s, 113 to 118 s of CPU |
| CPU per distinct state, on the runs that finished | log 99 to 113 µs, timers 183 to 207 µs | log 9 to 10 µs, timers 7 to 9 µs |
| Largest complete search under the caps | 10,653,431 states, in 755 s | 62,581,532 states, depth-first, in 388 s |
| Time to catch a removed rule | 1 to 5 s, about a second of it TLC's start-up | under 0.1 s for most, 4.4 s at most |
| Rules caught, of the 21 removed, a list the Quint author chose | all 21 | 14; 2 not caught, 1 no result, 4 not in the model or left to its log model |
| Code lines, the same steps and properties (the ports) | log 335, timers 349 | log 411, timers 404 |
| Code lines, the models as written, narrower on the Quint side | log 272, timers 393, 175 of each shared | log 444, timers 449, nothing shared |
| Driver and search code besides | `run.sh` 96, `check_all.sh` 22 | `main.rs` 229 and 292; `fair.rs` 238 |

- **Speed goes to Stateright**, by 11 times in CPU per state on the log and 22 to 29 times on the timers, on graphs of exactly the same size.
- **Bugs caught: no difference that comes from the tool.** A rule both models hold and check is caught in seconds by both. Every miss comes from what that model chose to include, and the same model in the other tool would miss it too. The list of rules favours the Quint models, which were the source of it. Rules only the Stateright models hold, such as the recheck on reads and the timer row, are not on it.
- **Reading is close.** Quint reads nearer to the protocol, and its liveness is one definition. Rust reads better in a long update, and Stateright's failing runs read much better. See below.
- **The two tools agree exactly.** Step-for-step ports of both Stateright models count the same states as Stateright at all six sizes that finished, from 19,134 to 10,653,431. That is a cross-check of both encodings, whichever tool does the daily work.

## How each was run

Both ran on one machine with 16 cores and 54G, together with other agents' model checks and proofs, with a load average between 15 and 55. So wall times are upper bounds, and they moved by up to a factor of two between runs of the same search. CPU times moved by a few percent. Neither side used symmetry reduction.

| | Quint with TLC | Stateright |
|---|---|---|
| Version | Quint 0.33.0, TLC 2026.10.26 | Stateright 0.31.0, Rust 1.99.1, release build |
| Command | `quint/run.sh <model> [NAME=value]` | `stateright/run.sh <model> check [--size=NAME]` |
| Search | breadth-first, close to it with several workers; stops at the first violation | breadth-first; `--mode=shortest` is one strict breadth-first thread that stops at the first failure |
| Workers | 4 | 4; 1 in `--mode=shortest` |
| Caps | `systemd-run --user --scope -q -p MemoryMax=10G -- timeout 1200`, with TLC's default heap of about 2.2G | the same 1200 s, 7G with no swap, one of 3 shared slots |
| Build | `quint compile --target tlaplus`: 5 s of CPU, 8 to 23 s of wall, once per model text | `cargo build --release`: 7.7 s of CPU after a change to `model.rs`, 45 s from nothing |
| Checked per state | the invariants named; each witness takes its own short run, since TLC stops at the first violation | every property and witness, in one run |

So in every complete pass below Stateright evaluates more per state than TLC: on the log 8 properties and 8 witnesses, against 6 invariants and the deadlock check.

**What was compared.** Two Quint artefacts stand against each Stateright model, because each answers a different question.

- **The models** (`quint/log.qnt`, `quint/timers.qnt`, over `quint/kernel.qnt`) were written from the protocol, before their author read the Stateright code. They are smaller in scope than the Stateright models, and the differences are listed below. So their lines and states do not compare one to one. One change came after: see "Bugs caught".
- **The ports** (`quint/log_port.qnt`, `quint/timers_port.qnt`) are step-for-step translations of `stateright/log/src/model.rs` and `stateright/timers/src/model.rs`, at the commits named below, with the same fields, ghost fields and witness flags in the state. They are there only so both checkers walk one graph. They hold the properties, not the witnesses.

The Stateright sources are at commits 9f64b8f (log) and 8647089 (timers).

## The log model

Both are one actor, with a fence at the reply and a `Snap` before the first reply, and neither reads a clock.

| In the model | Quint model | Stateright model |
|---|---|---|
| Acquire, Recover, Recheck, StoreReceive, Crash, Request, Unload, Load | yes | yes |
| Restart as its own step, and an `up` flag | folded into Crash | yes |
| Sync's step-down, and Drop and Resend (G-SETTLE) | no: the wire keeps every part, and a replaced holder is never told | yes |
| Fingerprints, so a repeat can differ (G-FP) | yes | no |
| A read through the recheck, with R-1 | no | yes |
| L-1 and L-2 as quiescence | no | yes |
| A copy of each part stays in the wire after it lands (protocol 3.5) | yes | no: removed when stored |

**Lines.** Code only, without blanks, comments and attributes.

| | Steps and types | Properties | Witnesses | All |
|---|---:|---:|---:|---:|
| Stateright, `model.rs` and `props.rs` | 366 | 45 | 33 | 444 |
| Quint port, the same steps and properties | 296 | 39 | none | 335 |
| Quint model, narrower scope, with `kernel.qnt` | 232 | 12 | 28 | 272 |

**States and time to a complete pass.** The state counts in each row match exactly.

| Stateright size | Distinct states | TLC on the port: wall, CPU | Stateright: wall, CPU |
|---|---:|---|---|
| `small` | 22,046 | 3.7 s, 8.8 s | 0.1 s, 0.9 s |
| `two-nodes`, protocol 4.10's LOG slice | 1,864,604 | 77 to 103 s, 184 s | 13 to 14 s, 16 s |
| `default`, 3 nodes | 10,653,431 | 755 s, 1,207 s | 89 to 195 s, 108 s |

The Quint model's default, with its narrower scope, has 222,708 states, in 13 to 16 s of wall and 35 s of CPU. At that size, 2 nodes, 2 keys, 1 crash and 1 steal, it also finishes with 3 nodes (573,031 states, 44 s), 2 steals (4,089,350, 303 s), 3 keys (4,270,042, 413 s) and 2 crashes (5,545,873, 314 s).

## The timers model

| In the model | Quint model | Stateright model |
|---|---|---|
| Arm, Cancel, Replace, Fire, Unload, Load, a takeover, a give-up | yes | yes |
| A failed delivery | journaled: `FireRetry` per failure, then the give-up, as 3.10 states them | a bounded fault in memory, then an optional `GiveUp` |
| Which handler fails | one timer's handler always fails | any delivery may fail, once |
| Clocks | one true time, no offset | a fixed offset per node, so a fire can be early on true time |
| The next due time | taken at Unload from the view | a host timer row, set in each commit from `next`, with NX-1 and NX-2 |
| Requests | stop after MAX_TIME, so the quiet check sees a stuck timer | any time while the rule holds |
| Crash | the node comes straight back | the node stays down |
| A property on what passes the fence | `a_fire_applies_once` counts answered fires | none: its properties read the restore only |
| L-3 under fairness | `temporal`, under weak fairness of the whole step, since every run ends | `fair.rs`, under A-1, A-2 and A-3 |

**Lines.** As above. Stateright's `props.rs` works out the live armings again by its own fold, so that no property rests on the steps' fold. The Quint files do not.

| | Steps and types | Properties | Witnesses | All |
|---|---:|---:|---:|---:|
| Stateright, `model.rs` and `props.rs` | 341 | 63 | 45 | 449 |
| Quint port, the same steps and properties | 314 | 35 | none | 349 |
| Quint model, narrower scope, with `kernel.qnt` | 311 | 46 | 36 | 393 |

L-3 under fairness takes one `temporal` definition of two lines in `quint/timers.qnt`, and 238 lines in `fair.rs`.

**States and time to a complete pass.** The state counts in each row match exactly.

| Stateright size | Distinct states | TLC on the port: wall, CPU | Stateright: wall, CPU |
|---|---:|---|---|
| `small` | 19,134 | 5.0 s, 10 s | 0.2 s, under 1 s |
| `two-armings` | 1,595,679 | 179 to 208 s, 322 to 330 s | 11 to 13 s, 11 to 13 s |
| `three-nodes` | 2,899,602 | 271 to 399 s, 530 to 564 s | 13 to 23 s, 24 to 26 s |
| `default` | 13,083,717 | stopped by the 20-minute timeout, twice: no result | 104 to 185 s, 113 to 118 s |

TLC's two stopped runs at `default` reached about 11.7 million states with 2,805 s of CPU, and about 5.3 million with 1,242 s, as other agents' runs took the rest of the machine. A stopped run is no result. At the rate of the other sizes it needs about 2,600 s of CPU, which is about 11 minutes on 4 free cores, so it would finish on a quieter machine, but that was not shown.

The Quint model's default has 143,141 states, in 14 to 54 s of wall and 44 to 49 s of CPU, or 23 s and 68 s with the temporal property. It also finishes with 3 nodes (361,450 states, 48 s), 2 steals (1,985,135, 209 s) and 2 crashes (2,446,584, 260 s).

## Time to catch each removed rule

Each rule is removed the same way in both: the Quint side by `REMOVED=<rule>`, a TLC constant; the Stateright side by an edit to a scratch copy of `model.rs`, listed in `quint/stateright_rules_removed.py`, run through a copy of `stateright/run.sh` that shares its slots and caps. Each runs at its own model's default, so the state counts differ. TLC runs 4 workers and takes about a second to start. Stateright's shortest-run search runs one thread. "Steps" are steps taken, so TLC's trace of N states is N - 1 steps.

**Log**, Quint model and Stateright `two-nodes`:

| Rule removed | Quint with TLC: caught by | Steps | States | Time | Stateright: caught by | Steps | States | Time |
|---|---|---:|---:|---:|---|---:|---:|---:|
| G-BUMP | `one_holder_per_actor_and_epoch` | 2 | 18 | 1.6 s | SC-1 | 2 | 21 | 0.0 s |
| G-RECHECK | `an_answered_commit_survives_every_later_restore` | 10 | 1,639 | 2.0 s | SC-5r | 10 | 8,151 | 0.0 s |
| G-RECHECK on a repeat | the same | 17 | 42,411 | 3.2 s | SC-5r | 18 | 435,040 | 3.5 s |
| G-ACK | the same | 6 | 154 | 1.8 s | SC-5r | 5 | 367 | 0.0 s |
| G-DEDUP | `one_commit_per_key` | 9 | 1,060 | 1.2 s | SC-3 | 9 | 4,935 | 0.0 s |
| G-LOAD | `an_answered_commit_survives_every_later_restore` | 10 | 2,273 | 2.6 s | SC-5r | 10 | 9,133 | 0.0 s |
| `Snap` before the first reply | the same | 5 | 140 | 2.6 s | SC-5r | 5 | 437 | 0.0 s |
| A restore reads every area | `a_replaced_holders_unanswered_write_never_becomes_visible` | 9 | 643 | 2.0 s | SC-2r | 9 | 4,817 | 0.0 s |
| G-POS | `one_commit_per_key` | 8 | 449 | 1.6 s | not caught: no failure in all 1,864,604 states, 16.7 s | | | |
| G-FP | `a_repeat_gets_its_first_receipt` | 8 | 561 | 1.7 s | not in this model: it has no fingerprints | | | |

**Timers**, Quint model and Stateright `default`:

| Rule removed | Quint with TLC: caught by | Steps | States | Time | Stateright: caught by | Steps | States | Time |
|---|---|---:|---:|---:|---|---:|---:|---:|
| G-LIVE | `a_fire_applies_once` | 6 | 395 | 1.5 s | SC-4 | 9 | 1,989 | 0.0 s |
| G-DUE | `no_fire_before_its_due_time` | 9 | 1,398 | 1.7 s | S-5a | 9 | 2,027 | 0.0 s |
| G-WAKE | the quiet check | 11 | 4,763 | 2.0 s | L-3q | 18 | 185,446 | 2.4 s |
| A cancel leaves its timer live | `a_cancelled_or_replaced_timer_never_fires` | 13 | 4,864 | 2.4 s | SC-4 | 15 | 49,446 | 0.3 s |
| A replace leaves the old timer live | `a_replace_leaves_one_timer_live` | 10 | 1,329 | 1.9 s | SC-4 | 12 | 9,627 | 0.0 s |
| The give-up is not recorded | the quiet check | 16 | 21,944 | 3.4 s | L-3q | 20 | 378,030 | 4.4 s |
| G-RECHECK | `a_fire_applies_once` | 18 | 41,594 | 4.5 s | not caught: no failure at any of its 5 properties in 28,996,832 states, 278 to 415 s each | | | |
| G-LOAD | `a_fire_applies_once` | 21 | 41,284 | 4.3 s | no result: at `default` all 5 searches met the 7G memory cap | | | |
| `Snap` before the first reply | `a_fire_applies_once` | 17 | 31,646 | 3.7 s | left to the log model | | | |
| A give-up before the retries are spent | `a_give_up_is_recorded_after_every_retry` | 14 | 7,647 | 2.3 s | not in this model: it journals no retries | | | |
| A journaled retry does not count | `a_give_up_is_recorded_after_every_retry` | 18 | 20,544 | 2.9 s | not in this model | | | |

Rules only the Stateright models hold are not in these tables, since the Quint models cannot catch what they do not have: the recheck on a read, and a timer row that a commit or a takeover sets wrongly (T2 and T6 in that model's own plants).

Why the rows that differ differ:

- **G-POS.** The Stateright log model takes a part off the wire once it lands, and sends it again only if it is not stored, so no second copy can arrive and the rule has nothing to stop. It holds the rule in its race model `resend_fills_the_same_spot`, caught in 3 steps. The Quint model keeps every copy on the wire, as protocol 3.5 does.
- **G-RECHECK and G-LOAD on the timers.** The Stateright timers model's properties read the restore only, and it leaves the replaced SC-5 to its log model, whose steps these are and which catches both rules above. With G-RECHECK removed a fire passes the fence and then disappears, and no restore shows a trace of it. The Quint model's `a_fire_applies_once` also counts the fires that pass the fence, and that clause catches both rules. G-LOAD gave no result on the Stateright side: without it the state space grew past the memory cap of each search. A stopped search is no result, so it is not counted as missed.
- **The give-up.** The two removals differ, as the models do. In the Quint model no step commits the give-up, so the timer stays live with nothing to deliver it. In the Stateright model the give-up clears the row and writes nothing.
- **G-WAKE, and how a quiet check can go blind.** A pending client move can load an actor or set a new row, so while one is always enabled, a quiet state never comes. At `three-nodes` the Stateright model's L-3q finds nothing with G-WAKE removed, with no failure in 2,990,485 states and 31.9 s, and its NX-2 catches the rule in 8 steps. At `default`, whose client moves can run out, L-3q catches it. The Quint model first had the same blind spot, under a workload with a pending cancel: a complete pass with G-WAKE removed. It now stops requests after MAX_TIME, as protocol 2.1 does.

The Stateright side also has 35 race models (20 log, 15 timers), each a tiny model with its rule as a switch, 2 to 19 states with the rule in place. Each catches its rule at once, some of them rules the full model cannot show, G-POS among them. The Quint side has none. The Stateright author also planted rules in copies of the full models (their RESULTS.md files), with the same outcomes where the plants overlap.

## Bugs caught

- **Found by both, apart.** "A replaced holder's work never becomes visible" is false if "replaced" means the epoch moved on. A write that lands after the takeover and before the new owner's read is in that owner's `Snap`. TLC shows it in 7 steps with no crash, as a restore, and Stateright in 11, as a read (F-L1 in its results). Both stand on protocol 2.2's form, where "replaced" means a later `Snap` is stored.
- **Found by both, apart.** The protocol has no record for a host's give-up under v2's value of FIRE_FAILS. The Stateright model adds `GiveUp(j)` (its F-T1). The Quint model reads it through 3.10's other value, with journaled retries. The two readings differ, and Sesh's ruling should pick one: `quint/RESULTS.md` and that model's F-T1 set out the question.
- **Found only by Stateright's model.** A repeat's receipt needs the fence too, since Load has no epoch check (F-L2). The Quint log model as first written had no Load, so it could not find this, and it passed. After reading that finding, its author added Unload, Load and the check, and TLC then caught the rule's removal. Stateright's model found it because it had Load, not because of the tool.
- **Found only by Stateright's models, for the same reason.** A write can be restored while its send is dropped (F-L4), and snapshots and compaction need their rules restated for areas (F-L3, in race models). The Quint models have no sends, and no cached snapshots.
- **A point about stating the quiet check, from the Quint side.** A pending client move can hide a lost wake, as above. The Stateright model catches the same rule another way, so nothing went uncaught.
- **Not found by either.** Neither search met a run that breaks a property of the protocol as written, with every rule in place, at any size that finished.

## Which reads better, and why

This is close, and it differs by part of the model.

**Quint reads better in two places.**

- **It is nearer the protocol's own text.** A step is one expression: its guards, then the next state. There is no `actions` list to keep in step with a `next_state` match, which takes 48 and 44 lines in the Rust, and nondeterminism is in the language: `nondet part = wire.oneOf()`.
- **Liveness is one definition.** `weakFair(step, state).implies(eventually(...))`, which TLC checks for no more code. Stateright's `eventually` does not cover fairness, so the Rust side carries a fair-cycle search of its own, 238 lines in `fair.rs`. In exchange that search states A-1, A-2 and A-3 per step, which the Quint line does not attempt.

**Rust reads better in three places.**

- **A long update reads straight down.** `y.role = Role::Holder` beats `nodes.set(n, { ...me, role: Holder, in_flight: Nothing, loaded: true })`, which nests, and `let part = x.in_flight.as_ref()?;` beats `| Nothing => all { false, state' = state }`.
- **The standard library is there.** Quint lists have no `contains`, `find` or `starts_with`, so each model writes its own, `.select(...).length() > 0` shows up often, and `action`, `any` and `next` are taken as names.
- **A failing run reads far better.** Stateright's model prints a numbered list of named steps and the last state: `5. Request(0, 0)`, `6. Acquire(1)`. TLC prints every state in full, as one nested record, under a step name with a line number in the compiled file, such as `log_kernel_recover("n1") line 796`. An evaluation error also points to the compiled file, not the Quint source.

**Properties are about even.** The same property, from the port and from the Stateright model:

```quint
val an_answered_commit_is_in_every_later_restore: bool = all {
  state.receipts.forall(commit => restored.contains_commit(commit)),
  state.read_answers.forall(list => restored.starts_with(list)),
}
```
```rust
fn an_answered_commit_is_in_every_later_restore(_: &LogModel, s: &State) -> bool {
    let restored = s.store.restore();
    s.receipts.iter().all(|c| restored.contains(c)) && s.read_answers.iter().all(|list| restored.starts_with(list))
}
```

**On the same steps, Quint is shorter by 19% on the log and 8% on the timers.** That is less than the first look suggests: most of the larger gap between the models as written comes from their narrower scope and from one shared kernel, which a Rust crate could give too.

**Writing them.** Quint's type checker caught every slip in the ports before any run, and both ports matched on their first run. The tool chain's seams did cost time on the Quint side, in ways that do not show in the text. `or` in a step does not short-circuit under TLC, so a guard of the form `not(p) or f(x)` crashed the search until it was rewritten. A named function passed to `foldl` gave an internal error in the compile step. An importing module's constants cannot share the imported module's names, so each is named twice, and a TLC config refuses a negative number or a record as a constant's value. The Rust side's time went elsewhere: `main.rs`, at 229 and 292 lines, holds the sizes, the arguments, the labels and a shortest-run search that TLC has built in.

## Other differences that mattered

- **Memory.** On the same graph of 1,864,604 states, TLC peaked at 2.9G and Stateright at 0.4G; at 13,083,717 states Stateright peaked at 2.4G, and TLC, stopped near 11.7 million states, at 2.8G. TLC keeps its queue on disk and only fingerprints in memory, so its heap stayed at its default. Stateright's breadth-first search hit the 7G cap on several sizes near 13 to 21 million states, and its depth-first mode then finished sizes up to 62,581,532 states. TLC never hit the cap here. Its limit was the 20-minute timeout.
- **Reach, within the caps.** On the log, Stateright finished in 89 to 195 s what TLC finished in 755 s. The largest complete search here is 62,581,532 states in 388 s for Stateright, and 10,653,431 states in 755 s for TLC. So each model's "about a minute" default is a much smaller size for TLC.
- **One run or many.** Stateright checks every property and witness in one run, and goes on past an expected failure such as X-1. TLC stops at its first violation, so each witness and each expected failure takes a run of its own: 2 seconds each here, 12 of them.

## What this does not show

- **One machine under load.** The ratio of wall times is rough. The ratio of CPU per state is the steadier number.
- **The rules removed were chosen by the models' authors**, not by the independent plant round that protocol 4.10 asks for. Neither side's catch rate is a score.
- **TLC ran on compiled output.** A TLC run on hand-written input might be faster than this. Decision 26 asks for this path, so this is the path measured.
- **Nothing here is a proof.** Each result is checked to its size, under the cuts each README names. The host's facts come from the seam, not from the host's code.
- **The ports are one translator's work.** Matching state counts show the same number of states, which is strong evidence of the same graph, and no more than that.

## Rerun

```sh
cd models/kernel
quint/run.sh log                                # the Quint log model
quint/run.sh timers                             # the Quint timers model
quint/check_all.sh                              # each with every rule removed, and to each witness
quint/run.sh log_port                           # Stateright's two-nodes, 1,864,604 states
quint/run.sh log_port 'NODES={0,1,2}'           # Stateright's default, 10,653,431 states
quint/run.sh timers_port                        # Stateright's default, 13,083,717 states
quint/run.sh timers_port NODE_COUNT=3 LAST_NODE_RUNS_BEHIND=TRUE 'WORKLOAD="arm_replace_cancel"' LAST_TIME=3   # three-nodes
stateright/run.sh log check --size=two-nodes
stateright/run.sh timers check
quint/stateright_rules_removed.py log           # the same rules, removed from a scratch copy
quint/stateright_rules_removed.py timers
```
