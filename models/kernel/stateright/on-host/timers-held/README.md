# The timers model

One actor's timers on the host as it is, in a small Stateright model of its own. It follows `../../kernel-protocol.md` sections 3.1, 3.2, 4.1, 4.2 and 5, with FENCE = `RecheckOwnerBeforeReply` and NEW_OWNER_SNAPSHOT = `BeforeFirstReply` (2.2) as the main case, and uses the log steps of `../log/`, cut to what timers read. RESULTS.md says what each run found.

## The host, as modelled

- **One timer row per actor**, set in the same transaction as each commit to the commit's `next` (OPEN-5). A node runs the row in memory, keeps it when the actor unloads, and loses it on a crash.
- **A timer is delivered at least once while it is set.** `deliver` stays enabled until a commit moves the row. A delivery only wakes the handler: which arming fires is read from the fold, under G-LIVE and G-DUE. So a repeat of any earlier row either does what `deliver` does or changes nothing, and needs no step of its own. Its witness `W-copy` shows a state where it would find nothing. The race models take the repeats apart.
- **A fence at the reply.** A fire is one commit under the holder's own epoch, as in the log model, so a replaced holder's fire can reach the store.
- **A takeover** reads the next due time from the newest commit in its restored list (`recover`), since the old node's row died with it.
- **A failed delivery** applies nothing and leaves the row set. After one the host may give up, in one commit that records it and consumes the arming.

## The give-up record

The protocol has no record for this under v2's FIRE_FAILS value: `DropArming` exists only under the second value, and L-3 names no give-up. The seam says "a give-up is recorded". This model adds `GiveUp(j)`: valid like a fire, it consumes the arming, and it is L-3's third ending, as `DropArming` is under the second value. That is finding F-T1 in RESULTS.md.

## Properties

| Id | Function in `src/props.rs` | Protocol |
|---|---|---|
| SC-4 | `a_fire_applies_once_and_only_while_its_arming_is_live` | SC-4 over `restore(a)`, a give-up too. So once, never after its cancel or replace, never after its give-up. |
| S-5a | `a_fire_is_never_early_against_stored_time` | S-5(a) |
| NX-1 | `each_commit_stores_the_next_due_time_after_it` | 3.2's `next` |
| NX-2 | `a_holders_timer_is_the_next_due_time` | OPEN-2, OPEN-5, G-WAKE: a holder of the current epoch, loaded or not, has its row at the earliest due time, also after a takeover. No row goes without a record of why. |
| L-3q | `at_rest_no_arming_is_live` | L-3 as quiescence (5.3) |
| L-3 | `fair.rs`, `--check=fair` | L-3 under A-1, A-2 and A-3 |

No property reads the fold the steps use: `armings_live_after` works the live armings out on its own. SC-1, SC-3 and the replaced SC-2 and SC-5 are the log model's, whose steps these are.

## What is left out, and why

- **`Drop`, `Resend`, `Restart`, `Sync`, `Skew`.** Each is left out by argument, not by a run. A write may wait on the wire for any number of steps, which is all a late fire needs. A restarted node acts as a Follower does. A replaced holder's reply simply stays at the gate, and a step-down would change nothing later. G-DUE reads the clock in the step that fires, so a clock that moves adds no new kind of fire. Offsets are fixed by each size.
- **S-5(b).** It follows from S-5(a) and the offset: a record staged at `at >= T` on a clock within SKEW lands at or after `T - SKEW`.
- **`Touch` refused.** No client move closes a record here. FIRE_FAILS' rule is a race model.
- **`at` on a client move.** Only S-5 reads `at` here.
- **WAKE_INDEX's and TIMER_ORDER's second values.** v2's values only; fires run in any due order.
- **Other actors, the barrier, messages a fire sends.** Their models have them.

## Not checked against the host's code

The host's facts come from the seam in the build's ARCHITECTURE page. This unit did not open the host's sources. These readings are for a conformance scenario to check: one row per actor; the row set in the commit's transaction; a failed delivery leaving the row set; a give-up as one commit in the actor's own log.

## Sizes and runs

Each size has one crash, one steal, one unload and one failed delivery unless named. Requests are named by the move: `Replace(0, 2)` moves the arming armed at position 0 to due time 2. Time runs to the last due time plus the clock furthest behind, so to 2 with offsets 1, 0 and to 3 with -1.

| Size | Node offsets | Requests |
|---|---|---|
| `default` | 1, 0 | Arm(1), Arm(2), Replace(0, 2), Cancel(1) |
| `small` | 1, 0 | Arm(1); no failed delivery |
| `two-armings` | 1, 0 | Arm(1), Arm(2) |
| `wide-clocks` | 1, -1 | Arm(1), Arm(2) |
| `wide-clocks-replace` | 1, -1 | Arm(1), Arm(2), Replace(0, 2) |
| `wide-clocks-cancel` | 1, -1 | Arm(1), Arm(2), Cancel(0) |
| `wide-clocks-all` | 1, -1 | as `default` |
| `three-nodes` | 1, 0, -1 | Arm(1), Replace(0, 2), Cancel(1) |
| `two-crashes` | 1, 0, -1 | Arm(1), Replace(0, 2); two crashes |
| `two-steals` | 1, 0 | Arm(1), Replace(0, 2), Cancel(1); two steals |

```sh
../run.sh timers check --size=two-armings                 # about a minute, more with other runs on the machine
../run.sh timers check                                    # the default size: about five minutes
../run.sh timers check --check=fair                       # L-3 under A-1, A-2 and A-3
../run.sh timers check --check=fair --set TAKEOVER=WhenNextNeeded
../run.sh timers/races check                              # every race, with its rule and without
../run.sh timers check --set CLIENTS_STOP=0               # client moves at any time: the graph ../../COMPARISON.md counts
```

## Race models

`races/` has one tiny model per tricky rule, each with a field `rule` that removes it. With the rule in place every property must hold and every witness be reached. With it removed some property must fail, and the run prints the shortest run. The rules about liveness are checked as quiescence. RESULTS.md has the table.
