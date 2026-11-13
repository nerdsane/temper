# Results of the chain-bound model, held

> The first `chain-bound`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `chain-bound` or `../chain-bound`, it means that copy as it stood at main `12d937200`.

Run on workspace-temper-v2-5 through `run/ws-run`, 10 November 2026, at `1dc934e6`, 09:01 to 09:09 UTC, under a 12 to 14 GB address-space cap: the searches, the races and the plants. Every search below ran to its end. The seconds are a shared machine's, only a guide. Nothing here is a proof, and no check runs this model until its `79` rows land, which wait on Sesh's words (branch `work/models-held-c-pins`).

An earlier run, at `35a45c890` and `11cf88283` (08:15 to 08:37 UTC), had CB-2's property read the receiver's dedup index as well as the history, so `restart-forgets-the-dedup-index` failed it too (3 steps), though what that plant breaks is the dedup, not a follow-on's journaled end. The property now reads only the history as what is committed; everything below is from the run after that change.

## Searches

Four threads, breadth first.

| Arguments | States | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---|---|
| `--size=default` | 282,444 | 13 | 0.7 | 7 hold | `a_copy_comes_after_it_was_decided` (no copy there, as `../chain-bound`) |
| `--size=small` | 38,648 | 12 | 0.1 | 7 hold | `a_chain_of_sent_calls_runs_past_the_bound` (as `../chain-bound`) |
| `--size=long` (the round's control; no check runs it) | 62,754,179 | | | 7 hold | `a_copy_comes_after_it_was_decided` |
| `--size=small --set COPIES=2 --set RESTARTS=2 --set FAN_OUT=3` (the round's bound-lifted control) | 7,238,082 | | | 7 hold | `a_chain_of_sent_calls_runs_past_the_bound` |

Each count is `../chain-bound`'s at the same size: the three new properties read the state and add none. `long` stopped at the memory cap in the round (past 24.7 million states) and in this model's first run (at 53 million states, 12 GB); the second run finished it.

## Each rule taken out

`races`: each is the shortest run, one thread, at the size named.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `the_count_comes_from_the_commit` | `small` | `no_chain_passes_the_bound_between_outside_calls` | 4 | 917 |
| `only_a_call_the_door_sent_starts_again` | `default` | `no_chain_passes_the_bound_between_outside_calls` | 4 | 461 |
| `past_the_bound_is_refused_and_journaled` | `default` | `no_chain_passes_the_bound_between_outside_calls` | 4 | 441 |
| `nothing_past_the_bound_is_dropped` | `default` | `each_follow_on_made_is_on_its_way_or_committed` | 4 | 441 |
| `only_past_the_bound_is_refused` (new) | `default` | `nothing_within_the_bound_is_refused` | 2 | 28 |
| `a_refused_commit_makes_nothing` (new) | `default` | `a_refused_commit_causes_nothing` | 5 | 1,744 |
| `a_timer_for_now_counts_on` | `default` | `no_chain_passes_the_bound_between_outside_calls` | 4 | 447 |
| `each_move_keeps_to_the_fan_out` | `default` | `no_move_passes_the_fan_out` | 3 | 70 |
| `a_second_copy_is_answered_from_the_dedup_index` | `small` | `each_follow_on_is_decided_once` | 4 | 895 |

9 rules taken out, 0 not as required. `nothing_past_the_bound_is_dropped` names CB-2's property first now, and it fails at the length the old ghost property did in `../chain-bound` (4 steps, 441 states).

## The second plant round's plants

`plants.py`, by the round's harness: each property that fails, with the length of its shortest run (the small crate's `--stop`).

| Plant | Size | On `../chain-bound` (the round) | Here |
|---|---|---|---|
| `refused-a-step-early` | `default` | NOT CAUGHT | `nothing_within_the_bound_is_refused` (2) |
| `refused-a-step-late` | `default` | `no_chain_passes_the_bound_between_outside_calls` (4) | the same (4) |
| `a-refusal-is-dropped-by-another-road` | `default` | NOT CAUGHT | `each_follow_on_made_is_on_its_way_or_committed` (4) |
| `a-follow-on-is-lost-on-its-way` | `small` | NOT CAUGHT | `each_follow_on_made_is_on_its_way_or_committed` (2) |
| `restart-forgets-the-dedup-index` | `small` | `each_follow_on_is_decided_once` (5) | the same (5) |
| `count-from-the-receivers-own-last-commit` | `default` | `no_chain_passes_the_bound_between_outside_calls` (4) | the same (4), and `nothing_within_the_bound_is_refused` (4) |
| `the-door-skips-the-fan-out` | `default` | no result: the memory cap, past 26.8 million states | `no_move_passes_the_fan_out` (3): the full search finished here, 57,000,135 states, one thread, 218 s, under a 12 GB cap |
| `the-door-skips-the-fan-out-two-commits` | `default` COMMITS=2 | `no_move_passes_the_fan_out` (3) | the same (3) |
| `the-door-skips-the-fan-out-shortest` (this model's: the same plant, `--stop` alone) | `default` | | `no_move_passes_the_fan_out` (3, shortest; 69 states) |
| `a-refused-commit-makes-follow-ons` | `default` | NOT CAUGHT | `a_refused_commit_causes_nothing` (5) |

Every plant of the round's file is caught, the four it didn't catch by the property its finding asked for, the rest as on `../chain-bound` at the same lengths. The round's `+probe` and `probe-...-holds` rows are this model's properties now, and the controls above are where they hold with no plant.

## Not run

No plant at `long`. No tie to code: no bound on `main` (`docs/NOT-WIRED.md`). This model's three properties and two named rules were chosen and raced by the agent that wrote this copy, which wrote none of `../chain-bound` nor the round's plants, so no independent round has tried them.
