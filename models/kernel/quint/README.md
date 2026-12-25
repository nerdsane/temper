# Log and timers in Quint

Two small models of the kernel on the host, in Quint, checked by TLC on the output of `quint compile --target tlaplus`. They follow `../kernel-protocol.md` under FENCE = `RecheckOwnerBeforeReply` and NEW_OWNER_SNAPSHOT = `BeforeFirstReply` (2.2, 4.9): a fence at the reply, none at the store. They were written from the protocol alone, before reading the Stateright models of the same names, with one change after: the log model's Unload, Load and the check on a repeat, from that model's finding (RESULTS.md). `../COMPARISON.md` sets the two side by side.

| File | What it is |
|---|---|
| `kernel.qnt` | The cut-down kernel both models share: one actor's areas, `restore`, Acquire, Recover, StoreReceive, Recheck and Crash. |
| `log.qnt` | Client commits on it, with the log's properties. |
| `timers.qnt` | Armings, fires, retries and give-ups on it (4.2, 3.10), with the timers' properties. |
| `log_port.qnt`, `timers_port.qnt` | Step-for-step ports of `../stateright/log/src/model.rs` and `../stateright/timers/src/model.rs`, for the comparison only, so that both checkers can walk one state graph. They are not models of their own. |
| `run.sh` | One TLC run: `./run.sh log`, `./run.sh timers REMOVED=G-WAKE`, `./run.sh log CRASHES=2`. |
| `check_all.sh` | Both models at their default size, under each removed rule, and to each witness. |
| `stateright_rules_removed.py` | Removes the same rules from a scratch copy of each Stateright model, for the comparison. |
| `tla/` | What TLC reads in the checks: each `.qnt` above compiled by `quint compile --target tlaplus` with Quint 0.33.0 and Apalache 0.62.1, the two modules those extend (`Apalache.tla`, `Variants.tla`, from that Apalache's jar, under the Apache License 2.0), and `compiled.txt`, the sha256 of each Quint file and each module. |
| `RESULTS.md` | What each run found. |

`run.sh` compiles once per version of the model text, then runs TLC directly with 4 workers, under `systemd-run --user --scope -q -p MemoryMax=10G -- timeout 1200`. Compiled modules and TLC's output go to `~/.local/state/kernel-models/quint/`. Each run adds a line to `runs.log`, which git ignores. A run that stops early is no result, and its line says so. It looks for TLC at `$HOME/.local/bin/tlc`, for Apalache's jar under `~/.quint` and for `/usr/bin/time`, which the machine it was written on had. The workspaces have TLC on PATH instead, and no `/usr/bin/time`, so there the check below is the way to run these.

## On every run of the checks

`checks/85-quint-models-on-tlc` runs both models and both ports under TLC on a run of the checks whose commit changed what it reads, and holds what TLC finds to `checks/quint-models/results.txt`. A pass is kept under the hash of that check, `results.txt`, the Quint text, the modules in `tla/`, the TLC on PATH with its jar, and whether a compiler was there, so a commit that changes none of those runs no TLC (decision 116):

- each model at its default size to a complete pass with every property, the timers model with `every_timer_ends_under_a_fair_schedule` and the quiet check too;
- each rule in the table below taken out, and caught by the property RESULTS.md names, or by the quiet check;
- each witness reached, and `a_write_after_the_takeover_never_becomes_visible` still broken, as RESULTS.md's finding says;
- each port at the Stateright model's `small`, where `../COMPARISON.md` has the two counts equal.

A run that must break an invariant or deadlock runs on one TLC worker, so the search is breadth-first exactly, and its trace is the shortest and the same every run. A complete pass checks a temporal property once, on the whole graph (`-lncheck final`), since TLC's default checks it again and again as time passes, which is work done over. The run that must break one keeps the default, which breaks it long before the whole graph is in, on four workers: the loop TLC prints then differs from run to run (19 to 23 states for `G-WAKE`), so only which property breaks is pinned there. A result that moved fails the check with 1, and a count that moved with every result in place fails it with 2. `checks/85-quint-models-on-tlc --larger` runs the sizes in `checks/quint-models/larger.txt` instead, which take minutes each: for the continuous loop or a run by hand. On a workspace at a load average of about 95 on 16 cores, a run of the check took 345 s of wall clock and 636 s of CPU (RESULTS.md).

**Why the compiled modules are checked in.** `quint compile --target tlaplus` runs Apalache, which Quint 0.33.0 fetches from GitHub the first time into `~/.quint`. On 9 November only workspace 4 of the ten had it, and not the background checks' machine, and the background checks build offline. Offline, with no Apalache, the compile fails: `Error fetching https://github.com/apalache-mc/apalache/releases/download/v0.62.1/apalache.tgz`. TLC is on every workspace. So TLC reads `tla/`, and the check fails if a Quint file or a module isn't the one `compiled.txt` names: a change to the text needs `checks/85-quint-models-on-tlc --compile`, where Quint and Apalache are, and the modules it writes in the same commit. Where both are on the machine, the check also compiles each model again, in a network namespace with only a loopback of its own, and fails if any differs from what is checked in. Where they aren't, it says so, and only the hashes tie the modules to the text. Apalache's server prints its log to the compiler's output before the module, so what is kept starts at the `MODULE` line. Past that line, two compiles of one text came out the same byte for byte.

## The properties

| Asked for | Named here | Protocol |
|---|---|---|
| one holder per actor and epoch | `one_holder_per_actor_and_epoch` | SC-1(a) |
| an answered commit survives every later restore | `an_answered_commit_survives_every_later_restore` | FENCE's replacement of SC-2 and SC-5(a), first half (2.2) |
| a replaced holder's unanswered write never becomes visible | `a_replaced_holders_unanswered_write_never_becomes_visible` | the same replacement, second half |
| one commit per key | `one_commit_per_key` | SC-3, WINDOW none |
| | `a_repeat_gets_its_first_receipt` | S-2(a) |
| a fire applies once | `a_fire_applies_once` | SC-4, TIMER_FIRE |
| cancel and replace | `a_cancelled_or_replaced_timer_never_fires`, `a_replace_leaves_one_timer_live` | SC-4, 3.1's replace |
| an unloaded actor's due timers fire | the quiet check, and `every_timer_ends_under_a_fair_schedule` | L-3 |
| a give-up recorded | `a_give_up_is_recorded_after_every_retry`, and the quiet check | FIRE_FAILS (2.2, 3.10) |
| | `no_fire_before_its_due_time` | S-5(a) |
| a held app fires no timer until served | `no_fire_while_held`, and the fair schedule's ending once served | S-EVOLVE-15 |

"Replaced" means what 2.2 means: a later owner's `Snap` is stored. With "replaced" read as "the epoch moved on", the property is false, and the run that shows it is in `RESULTS.md`.

**The quiet check** is L-3 as quiescence (5.3). `nothing_left_to_do` is enabled only once time is past MAX_TIME and no timer is live in the restore. TLC reports any other state with no enabled step as a deadlock. So a deadlock means a timer that came due and that nothing can now fire or record. The check needs every run to end, so `every_timer_ends_under_a_fair_schedule` states the same thing under weak fairness of `step`, and TLC checks it as a temporal property.

**A witness** (protocol 6) is written as an invariant that is false in the state to reach, so a run reaches the witness when TLC reports it violated.

## Sizes

Both defaults are 4.10's LOG slice: 2 nodes, 1 crash, 1 steal, one actor.

- **log:** keys `k1` and `k2`, moves `a` and `b`, so a repeat can carry another fingerprint.
- **timers:** one client workload of three moves: arm `first` (due 1), cancel it, or replace it with `second` (due 2). The handler of `first` works. The handler of `second` always fails, so it can only end in a give-up. MAX_TIME is 2 and FIRE_RETRIES is 1. HOLD_FROM and SERVE_AT are both 0, so the app is never held; the hold's runs set them to 1 and 2, so `first` comes due while held and the serve comes before MAX_TIME.

Every constant is set on the command line, so a size needs no change to the model.

## Choices, and what is left out

- **One actor.** Actors share nothing at this level, so one stands for all, as in the LOG slice.
- **No clocks, leases or control positions.** No property here rests on a clock (1). True time is one number with no skew, and the barrier's model owns leases and G-CP.
- **The hold is a window of true time**, not a control position: every node sees it at once. How a hold reaches each node that holds the app (the pass and its barrier, S-EVOLVE-15) is the host's, and its scenarios test it; this model checks only that a fire waits it out and comes once after.
- **Crash folds in Restart.** A down node takes no steps, which is what a node that is up may also do, so `up` adds no safety behaviour.
- **A takeover is two steps.** `acquire_lost_actor` is progress, which no bound limits and which needs nobody to ask, as the host promises. `steal` is a fault, limited by MAX_STEALS.
- **The wire keeps every part** (3.5). Loss needs no step, since a part need never land. For this reason there is no Resend, and G-SETTLE is not modelled.
- **A replaced holder is never told.** Sync's step-down is left out: a replaced holder goes on serving, and only the fence stops its replies. That allows more runs, not fewer.
- **Requests stop after MAX_TIME.** Without this a pending cancel could always load an unloaded actor, and no deadlock could show a lost wake.
- **An arming's id is its timer's name**, in place of (actor, position). With WINDOW none a key commits once, so the two name the same thing.
- **Unload** is not taken while no timer is live, or once one is due. Neither loses a run in which a timer waits on its wake, and the second stops a cycle of unload and load from hiding a stuck timer.
- **Left out as out of this model's scope:** Snapshot, Ship and Compact (4.7), reads, messages, claims and outside calls.
- **The host's retries are journaled as 3.10 states them:** `FireRetry` per failed delivery, then a give-up, named `DropArming` there. Backoff is out of scope (7).

## Rules removed

`REMOVED=<rule>` drops one rule. Each is a one-line test of its name at the place the rule is made.

| Name | The rule |
|---|---|
| `G-BUMP` | a takeover moves the epoch on |
| `G-RECHECK` | a reply leaves only if the node's epoch is still current |
| `G-RECHECK-REPEAT` | the same check on a repeat's receipt, which writes nothing |
| `G-ACK` | a reply names a stored record |
| `G-POS` | a part fills exactly the next position of its area |
| `G-DEDUP` | a key in the view commits nothing |
| `G-FP` | a repeat with another fingerprint gets no receipt |
| `G-LOAD` | a new owner reads the store, not its memory |
| `SNAP-FIRST` | a new owner serves only once its `Snap` is stored and rechecked |
| `RESTORE-NEWEST` | a restore reads only the newest area that starts with a `Snap` |
| `G-LIVE` | a fire needs its timer live |
| `G-DUE` | a fire needs its timer due |
| `G-WAKE` | an unloaded actor's holder keeps its next due time |
| `CANCEL-REMOVES` | a cancel takes its timer out of `live` |
| `REPLACE-CANCELS` | a replace takes the old timer out of `live` |
| `GIVE-UP` | a timer with no retry left commits a give-up |
| `RETRIES-FIRST` | a give-up comes only once every retry is spent |
| `RETRY-COUNTED` | a journaled retry counts |
| `HOLD-WAITS` | a due timer of a held app does not fire, and its arming stays live |
