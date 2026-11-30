# Results of quint-held

Every run below ran on workspace-temper-v2-4 through `run/ws-run` (but `larger.txt`'s, on workspace-temper-v2-5, below), on 10 November 2026, under an address-space cap (`ulimit -v 12000000`), with TLC 2026.10.26 (the pinned one) at a 4 GB heap, on a machine other work shared, so the seconds are only a guide. Every result here is "checked to" the size named, by a complete TLC search; none of it is a proof. No search stopped at the 20-minute limit or the memory cap unless a row says so. None of the checks runs this folder yet: its rows for check 85 change a check, so they wait for Sesh's words (`run/LANDING.md` rule 7) on branch `work/models-held-d-q-pins` (README, "In the checks").

**The compile.** Workspace 4 has the pinned Quint 0.33.0 and Apalache 0.62.1. `check.py --compile` wrote `tla/` there from the text in this folder, and the run of `results.txt` below compiled each model again, offline in a network namespace with only a loopback, and found both byte for byte what `tla/` holds. So the modules TLC reads are the compile of the text here, not hand edits.

## `results.txt`: 46 runs, all as it says

`python3 -I check.py` at `73fb8700e` (this folder as it lands, but README.md, this file and `larger.txt`'s counts): 156 s of wall clock, 515 s of CPU, 501 s of it TLC's, largest process 1.8 GB. A run that must break an invariant or deadlock ran on one TLC worker, so its trace is a shortest one; a complete pass on four.

| Model | Size | Distinct states | Depth | Wall | In `../quint` |
|---|---|---:|---:|---:|---|
| log | default | 222,708 | 27 | 36 s | the same |
| log | default, `G-RECHECK-PAST-3` taken out | 222,708 | 27 | 32 s | (no such rule) |
| timers | default, with `every_timer_ends_under_a_fair_schedule` | 178,133 | 35 | 105 s | 143,141, depth 35 |
| timers | `ARM_THIRD=TRUE STEALS=0`, with the temporal property | 62,606 | 33 | 55 s | (no such size) |

In each, every property holds, the temporal property holds, and the timers model's quiet check finds no deadlock. The log model's count is `../quint`'s exactly: nothing it does changed. The timers model's default has a quarter more states, since a failed delivery and a give-up now carry the holder's clock, so two of them at different times are two states.

Sizes measured on the way at `f97bd1c61` (the same text, compiled there into the modules `c10d38a39` commits; each a complete pass of the invariants, four workers): `ARM_THIRD=TRUE CRASHES=0 STEALS=0` 1,834 states, depth 26; `ARM_THIRD=TRUE CRASHES=0` 134,214, depth 34; `ARM_THIRD=TRUE STEALS=0` 62,606, depth 33. With `ARM_THIRD=TRUE` at the default's faults, a first try under the temporal property, at `4973ebb4c`, where `third` could always be armed, had passed 2.7 million distinct states at depth 30 after 13 minutes and was stopped, no result; that is why `ARM_THIRD` is off at the default size.

### Each rule taken out

States of TLC's trace, the initial one among them. Each row is pinned in `results.txt`.

| Model | Rule taken out | Size | Caught by | States of trace | In `../quint` |
|---|---|---|---|---:|---|
| log | G-BUMP | default | `one_holder_per_actor_and_epoch` | 3 | the same |
| log | G-RECHECK | default | `an_answered_commit_survives_every_later_restore` | 11 | the same |
| log | G-RECHECK-REPEAT | default | `an_answered_commit_survives_every_later_restore` | 18 | the same |
| log | G-ACK | default | `an_answered_commit_survives_every_later_restore` | 6 | the same |
| log | G-POS | default | `one_commit_per_key` | 8 | the same |
| log | G-DEDUP | default | `one_commit_per_key` | 10 | the same |
| log | G-FP | default | `a_repeat_gets_its_first_receipt` | 9 | the same |
| log | G-LOAD | default | `an_answered_commit_survives_every_later_restore` | 11 | the same |
| log | SNAP-FIRST | default | `an_answered_commit_survives_every_later_restore` | 6 | the same |
| log | RESTORE-NEWEST | default | `a_replaced_holders_unanswered_write_never_becomes_visible` | 10 | the same |
| log | **G-RECHECK-PAST-3** (new) | default | nothing: a complete pass, 222,708 states | | (no such rule) |
| log | **G-RECHECK-PAST-3** (new) | `STEALS=2` | `an_answered_commit_survives_every_later_restore` | 14 | (no such rule) |
| timers | G-LIVE | default | `no_delivery_before_its_due_time` (new) | 6 | `a_fire_applies_once`, 7 |
| timers | G-LIVE, `INVARIANT=a_fire_applies_once` | default | `a_fire_applies_once` | 7 | as there |
| timers | G-DUE | default | `no_delivery_before_its_due_time` (new) | 9 | `no_fire_before_its_due_time`, 10 |
| timers | G-DUE, `INVARIANT=no_fire_before_its_due_time` | default | `no_fire_before_its_due_time` | 10 | as there |
| timers | G-DUE | `ARM_THIRD=TRUE STEALS=0` | `no_delivery_before_its_due_time` | 9 | |
| timers | G-WAKE | default | `no_unloaded_actor_sleeps_past_a_due_timer` (new) | 10 | the quiet check, 12 |
| timers | G-WAKE | `ARM_THIRD=TRUE STEALS=0` | `no_unloaded_actor_sleeps_past_a_due_timer` | 10 | |
| timers | G-WAKE, `INVARIANT=a_fire_applies_once` | default | the quiet check (deadlock) | 12 | as there |
| timers | G-WAKE, deadlock check off, `INVARIANT=a_fire_applies_once` | default | `every_timer_ends_under_a_fair_schedule` | 13 (a loop, not pinned) | as there |
| timers | CANCEL-REMOVES | default | `a_cancelled_or_replaced_timer_never_fires` | 14 | the same |
| timers | REPLACE-CANCELS | default | `a_replace_leaves_one_timer_live` | 10 | the same |
| timers | GIVE-UP | default | the quiet check (deadlock) | 17 | the same |
| timers | RETRIES-FIRST | default | `a_give_up_is_recorded_after_every_retry` | 15 | the same |
| timers | RETRY-COUNTED | default | `a_give_up_is_recorded_after_every_retry` | 18 | the same |
| timers | G-RECHECK | default | `a_fire_applies_once` | 19 | the same |
| timers | G-LOAD | default | `a_fire_applies_once` | 22 | the same |
| timers | SNAP-FIRST | default | `a_fire_applies_once` | 18 | the same |

Three rules are caught first, a step or two sooner, by a new property, and each is still caught by `../quint`'s property when that is the only invariant: G-LIVE lets a fire of a timer not yet armed go out at time 0, before its due time, which the wire shows a step before the restore does; G-DUE's early fire is on the wire a step before it lands; G-WAKE's holder unloads keeping no due time, which the new property reads at the tick where `first` comes due, two ticks before time runs out and the quiet check finds nothing left to do.

### Witnesses

Each reached, so no property is vacuous at its size for want of the state it names. `../quint`'s eleven are reached in the same number of states; two are new.

| Model | Witness | Size | States of trace |
|---|---|---|---:|
| log | `witness_two_nodes_hold_at_once` | default | 3 |
| log | `witness_the_fence_holds_an_answer_back` | default | 5 |
| log | `witness_a_write_lands_after_replacement` | default | 10 |
| log | `witness_a_repeat_reaches_the_new_holder` | default | 11 |
| log | `witness_an_answer_outlives_a_takeover` | default | 12 |
| log | `a_write_after_the_takeover_never_becomes_visible` (broken on purpose, `../quint`'s finding) | default | 8 |
| timers | `witness_an_unloaded_actor_has_a_due_timer` | default | 10 |
| timers | `witness_a_fire_is_in_flight_when_its_holder_is_replaced` | default | 11 |
| timers | `witness_a_cancel_stops_a_due_timer` | default | 11 |
| timers | `witness_a_replace_races_a_fire` | default | 16 |
| timers | `witness_a_second_fire_is_written_and_stays_hidden` | default | 17 |
| timers | `witness_a_give_up_follows_a_takeover` | default | 21 |
| timers | `witness_a_failed_delivery_is_journaled_on_time` (new) | default | 15 |
| timers | `witness_an_unloaded_actor_waits_on_two_timers` (new) | `ARM_THIRD=TRUE STEALS=0` | 12 |

## C-11's bound check (Q-3)

C-11 asks for "a fencing bug that shows only past a small bound, such as one in the reply fence that shows only past epoch 3, which a check bounded below that misses". With `G-RECHECK-PAST-3` taken out, the default size, whose epoch stops at 3, finds nothing in a complete pass (222,708 states, the same as with the rule in), and `STEALS=2`, which reaches epoch 4, breaks `an_answered_commit_survives_every_later_restore` in 14 states of trace, 13 steps, the length the round's plant found. Both are rows of `results.txt`, so a run of it holds C-11's bound check; in the checks, once check 85 runs this folder (the pins branch), every run of the checks whose inputs changed would.

## The round's plants

`python3 -I plants.py` at `73fb8700e`, about 08:55 to 10:50 UTC: each of `../stateright/plant-round-2/plants/quint.py`'s plants, aimed at this folder's modules, run by that file's own runner (`run_plants`) as the round ran them: the properties on one TLC worker, so each trace is a shortest one, each property TLC breaks taken out and the search run again until a complete pass (the quiet check, once found, turned off); then each witness the same way. A length here is steps, the states of the trace less the initial one, as the round's RESULTS-2.md counts them. `PLANT_STATE=~/.local/state/models-held-d-q`, `MEM_GB=10`, TLC's heap 4 GB, the 20-minute limit a search.

Where this folder's module has the round's text, a plant is the round's edit; most texts carry other numbers here, since Quint numbers each name it compiles and the text changed above them (`timer_531` where the round had `timer_496`, the same parameter of `start_fire`), and those plants make the same edit with this module's numbers. Two edit text that changed: the fence's test, which `G-RECHECK-PAST-3` now sits beside, so the round's edit is made to the `G-RECHECK` half of it; and the give-up a host keeps only in memory, which is this folder's give-up record, with its time. The round's two `+probe` rows aren't run: their probe is this folder's `no_delivery_before_its_due_time`, so the plain plant reads it. Two plants are new: `control-timers-two-timers` and `unload-keeps-the-latest-due-time-two-timers`, at the two-timer size. Each `qnt-` plant is an edit to the Quint text, compiled on workspace 4 offline as check.py's compile is.

| Plant | Size | Caught by (shortest steps) | On `../quint` (the round) |
|---|---|---|---|
| `control-log` | log, default | holds, 222,708 states, depth 27; every witness reached | the same |
| `control-log-bounds-lifted` | log `MOVES={"a","b","c"}`, four workers | holds, 766,024 states, depth 27 | the same |
| `control-timers` | timers, default, with the temporal property | holds, 178,133 states, depth 35; the temporal property holds; every witness reached | 143,141 states |
| `control-timers-bounds-lifted` | timers `FIRE_RETRIES=2 TIME_LIMIT=3`, four workers | holds, 730,218 states, depth 39 | 279,252 states |
| `control-timers-two-timers` (new) | timers `ARM_THIRD=TRUE STEALS=0`, with the temporal property | holds, 62,606 states, depth 33; the temporal property holds; every witness reached but `witness_a_fire_is_in_flight_when_its_holder_is_replaced`, which needs a steal | (no such size) |
| `reply-fence-gone-past-epoch-3` | log, default | NOT CAUGHT, explained (222,708 states): below epoch 4 it can't act, as C-11 says it must be missed | the same |
| `reply-fence-gone-past-epoch-3-two-steals` | log `STEALS=2` | `an_answered_commit_survives_every_later_restore` (13); the search for a second property then stopped at the limit, no result | the same |
| `recheck-passes-until-the-new-owners-snap-is-stored` | log, default | `an_answered_commit_survives_every_later_restore` (10), `a_replaced_holders_unanswered_write_never_becomes_visible` (18) | the same |
| `dedup-reads-only-its-own-epochs-commits` | log, default | `one_commit_per_key` (12) | the same |
| `a-repeat-with-another-fingerprint-commits-anew` | log, default | `one_commit_per_key` (9), `a_replaced_holders_unanswered_write_never_becomes_visible` (15); the search for a third then stopped at the limit, no result | the same |
| `load-reads-only-its-own-epochs-area` | log, default | `one_commit_per_key` (14) | the same |
| `crash-restarts-under-its-old-epoch` | log, default | NOT CAUGHT, explained as in the round (70,709 states, depth 25) | the same |
| `late-write-lands-in-the-current-area` | log, default | `a_replaced_holders_unanswered_write_never_becomes_visible` (9), `one_commit_per_key` (10) | the same |
| `a-failing-delivery-before-its-due-time` | timers, default | **`no_delivery_before_its_due_time` (11)** | **NOT CAUGHT** (Q-1); the round's probe on the restore, 12 |
| `give-up-records-nothing` | timers, default | the quiet check, a deadlock (17); `witness_a_give_up_follows_a_takeover` unreached | the same |
| `a-late-working-timer-is-retried-and-given-up` | timers, default | NOT CAUGHT (411,451 states): round 1's F-T1, with Sesh | the same (285,775 states) |
| `wake-loads-an-empty-view` | timers, default | the quiet check (12), `a_replace_leaves_one_timer_live` (16), `a_cancelled_or_replaced_timer_never_fires` (19) | the same |
| `wake-one-tick-late` | timers, default | NOT CAUGHT, explained (173,313 states): no row bounds how late a fire may be | the same (140,023 states) |
| `unload-keeps-the-latest-due-time` | timers, default | NOT CAUGHT, explained (178,133 states, the control's): one timer live, so the latest is the earliest | **NOT CAUGHT** (Q-2) |
| `unload-keeps-the-latest-due-time-two-timers` (new) | timers `ARM_THIRD=TRUE STEALS=0` | **`no_unloaded_actor_sleeps_past_a_due_timer` (12)**; `witness_a_fire_is_in_flight_when_its_holder_is_replaced` unreached, as in the control at this size | (no such size) |
| `unload-with-a-due-timer` | timers, default, with the temporal property | invariants and the quiet check hold (195,877 states); `every_timer_ends_under_a_fair_schedule` broken (a loop of 15, not a shortest) | the same (155,329 states, a loop of 11) |
| `cancel-allowed-on-a-timer-no-longer-live` | timers, default | `a_cancelled_or_replaced_timer_never_fires` (13) | the same |
| `a-retry-counts-twice` | timers `FIRE_RETRIES=2` | `a_give_up_is_recorded_after_every_retry` (17) | the same |
| `qnt-control-log`, `qnt-control-timers` | default | each text here compiles to the module checked in, byte for byte; hold at 222,708 and 178,133 states | the same for `../quint`'s |
| `qnt-dedup-reads-only-its-own-epochs-commits` | log, default, on the text | `one_commit_per_key` (12), as its module edit | the same |
| `qnt-a-failing-delivery-before-its-due-time` | timers, default, on the text | **`no_delivery_before_its_due_time` (11)**, as its module edit | **NOT CAUGHT** |
| `qnt-give-up-records-nothing` | timers, default, on the text | the quiet check (17), as its module edit | the same |

So each of the round's plants that breaks a promise SPEC makes is caught by a property or the quiet check, with a shortest run, and the ones left are explained as the round explained them, or with Sesh (F-T1).

The shortest runs of the three that Q-1 to Q-3 are about:

- `a-failing-delivery-before-its-due-time` (11): n1 takes the actor over, its `Snap` lands and is rechecked; the client arms `first`, it lands and is answered; the client replaces it with `second`, it lands and is answered; at time 0, `start_fire(n1, second)` delivers `second`, due at 2, to its failing handler and stages `FireRetry({ timer: second, at: 0 })`. On the wire, before it lands, it is a delivery two ticks early.
- `unload-keeps-the-latest-due-time-two-timers` (12): n1 takes over and recovers; the client arms `first` (due 1), then `third` (due 2), each landing and answered; n1 unloads the actor keeping 2, the later due time; time ticks to 1, and `first` is due on an actor whose holder sleeps until 2.
- `reply-fence-gone-past-epoch-3-two-steals` (13), and `REMOVED=G-RECHECK-PAST-3 STEALS=2` in `results.txt` (14 states): n1 takes epoch 1 and crashes, takes epoch 2; n2 steals epoch 3, recovers, and its `Snap` lands; n1 steals epoch 4, recovers, and its `Snap` lands; n2, replaced, rechecks its `Snap` and serves, since at epoch 3 its fence is gone; a client's write to n2 lands in area 3 and is answered; the restore, from area 4's `Snap`, doesn't hold it.

## `larger.txt`

`python3 -I check.py --larger` at `73fb8700e`, two runs at once, four workers each, run from the pins branch's checkout (the same tree: `work/models-held-d-q-pins` had nothing else committed then) on workspace-temper-v2-5 through `ws-run`, under the same cap. Each a complete pass; in each every property holds and the timers model's quiet check finds no deadlock.

| Model | Size | Distinct states | Depth | In `../quint` |
|---|---|---:|---:|---|
| log | 3 nodes | 573,031 | 27 | the same |
| log | `STEALS=2` | 4,089,350 | 33 | the same |
| log | 3 keys | 4,270,042 | 30 | the same |
| log | `CRASHES=2` | 5,545,873 | 34 | the same |
| timers | 3 nodes | 454,735 | 35 | 361,450 |
| timers | `CRASHES=2` | 3,100,560 | 42 | 2,446,584 |
| timers | `STEALS=2` | 2,573,341 | 43 | 1,985,135 |
| timers | `ARM_THIRD=TRUE CRASHES=0` (a steal, no crash) | 134,214 | 34 | (no such size) |
| timers | `ARM_THIRD=TRUE`, the default's faults, invariants only | stopped at the 20-minute limit: no result | | |

The run read a draft of `larger.txt` with no counts in it, so it ended with 2 on the counts alone, and the counts `larger.txt` now pins are the ones it found (a complete pass counts the same on any run). The last size has no row.

## Not run, and what is left

- None of the checks runs this folder: its rows wait on `work/models-held-d-q-pins` for Sesh's words.
- The ports (`log_port`, `timers_port`) aren't copied, and nothing here was compared with the Stateright models (`../COMPARISON.md`).
- TLC's `-simulate` and Apalache's own checker; any plant at `larger.txt`'s sizes but `STEALS=2`; the plants' second searches that stopped at the 20-minute limit (two, as in the round).
- The two-timer workload at the default's faults (a crash and a steal): under the temporal property it passed 2.7 million states in 13 minutes and was stopped, and with the invariants only it stopped at the 20-minute limit. Neither is a result, and it has no row.
- The Stateright timers model's S-5a reads fires only, the same shape as Q-1 (the round's note); that model is not this folder's.
- This folder's additions were written by the agent that reran the round's plants on it, so its new property, rule and size have had no independent plant round.

## For Sesh

C-11's default line keeps "the two Quint models and their ports ... as they are, with no new ones", and also puts "anything new ... in a new model beside it". This folder is a held copy beside `../quint`, which stays as it is. Question: is a strengthened copy of the two Quint models, with the round's Q-1 to Q-3, a new Quint model that line forbids, or the held copy every other model gets? Recommended answer: the held copy, since the originals are untouched and TLC stays the outside cross-check on compiled Quint; if it is forbidden, Q-1 and Q-2 belong in the Stateright timers model instead, and Q-3's rows in `checks/quint-models/results.txt` would need a change to `../quint`'s kernel, which C-11's line keeps as it is.
