# Results of restore-cut-held

> The first `restore-cut`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `restore-cut` or `../restore-cut`, it means that copy as it stood at main `12d937200`.

Every run below ran on workspace-temper-v2-4 through `ws-run`, on 10 November 2026 from 08:33 to 08:35 UTC, at commit `5cba01bdb`. Since `caa872968`, only `README.md` and this file have changed in this model. Each run had an address-space cap (`ulimit -v 12000000`) on a machine other work was sharing, so the seconds are only a guide. Every search ran to its end; none stopped. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. Its rows for `checks/models-of-the-rest/results.txt` would pin each word and state count of `default` and `erasure` and the races, as `../restore-cut`'s do, and that file is a check's own, so they wait for Sesh's words on branch `work/models-held-d-pins` (`run/LANDING.md` rule 7).

## With no plant, at `../restore-cut`'s sizes

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 431,394 | 1,075,388 | 17 | 1.4 | 8 hold | none |
| `--size=erasure` | 37,106 | 87,566 | 13 | 0.1 | 8 hold | `a_chain_of_move_backs_crosses_three_actors` |
| `--size=small` | 497 | 862 | 10 | 0.0 | 8 hold | `a_chain_of_move_backs_crosses_three_actors` |
| `--size=default --set MAX_TIME=3` | 975,174 | | | | 8 hold | none |
| `--size=erasure --set COMMITS=4 --set INTERVAL=2 --set MAX_TIME=3` | 2,379,598 | | | | 8 hold | `a_chain_of_move_backs_crosses_three_actors` |
| `--size=erasure --set INTERVAL=2 --set MAX_TIME=3` | 163,822 | | | | 8 hold | `a_chain_of_move_backs_crosses_three_actors` |

The last three are the round's controls with a bound lifted and its wider probe size, run by the plants harness (one thread, but four for MAX_TIME=3; its lines give no generated count or depth). The state counts are `../restore-cut`'s at every size. The ghost `log_at_copy` always equals the copy's `log_to` when nothing is planted, so it adds no state. The new witness, `a_copy_holds_a_commit_of_its_own_tick`, is reached at every size. `a_chain_of_move_backs_crosses_three_actors` needs three actors, so it is reached only at `default`, as in `../restore-cut`. (The depth at `default` reads 17 where `../restore-cut`'s RESULTS says 16. A four-thread search's depth is not exact, and the counts are the same.)

## Each rule taken out

`races`, one thread. 7 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `the_copy_holds_the_log_past_its_snapshot` | `default` | `a_restore_keeps_all_that_the_move_back_allows` | 3 | 248 |
| `a_restore_moves_each_actor_back_as_far_as_it_must` | `default` | `no_restored_move_rests_on_what_was_not_restored` | 3 | 399 |
| `a_restore_moves_each_actor_back_no_further` | `default` | `a_restore_keeps_all_that_the_move_back_allows` | 4 | 1,677 |
| `copies_go_out_at_the_stated_interval` | `default` | `a_loss_costs_at_most_one_interval_of_moves` | 2 | 190 |
| `a_restore_destroys_each_listed_key_first` | `erasure` | `no_restore_brings_back_an_erased_value` | 3 | 694 |
| `a_restore_builds_a_new_app` | `small` | `the_live_log_only_grows` | 2 | 34 |
| `a_copy_holds_its_actors_whole_log` (new) | `default` | `each_copy_holds_its_actors_log_as_it_stood_when_taken` | 2 | 70 |

The author's six take the same steps and states as in `../restore-cut`.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/restore-cut.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), one thread unless the row says four, each failing property searched again for its shortest run. Every plant's text occurs once in this model as in `../restore-cut`, so none had to be rewritten. The round's `+probe` rows aren't run, since the plain plant reads the property now. Its no-plant probes are `control` and `control-erasure-wider`. One plant is new.

| Plant | Size | Caught by (shortest steps) | In `../restore-cut` |
|---|---|---|---|
| `control`, `control-erasure`, `control-small` | each named | hold: 431,394, 37,106 and 497 states | hold |
| `control-bounds-lifted-time`, `control-bounds-lifted-erasure`, `control-erasure-wider` | as above | hold: 975,174, 2,379,598 and 163,822 states | hold |
| `restore-moves-back-in-one-pass` | `default` | `no_restored_move_rests_on_what_was_not_restored` (5), `a_restore_keeps_all_that_the_move_back_allows` (5) | the same |
| `restore-keeps-the-move-that-rests-on-nothing` | `default` | the same two (3) | the same |
| `restore-keeps-a-move-resting-on-the-cut-itself` | `default` | the same two (3) | the same |
| `restore-moves-back-to-the-last-offender-first` | `default` | NOT CAUGHT, explained (431,394 states) | NOT CAUGHT, explained |
| `copy-drops-its-newest-entry` (RX-1) | `default` | `each_copy_holds_its_actors_log_as_it_stood_when_taken` (3), `a_copy_reaches_every_move_before_it_was_taken` (3), `a_loss_loses_only_the_moves_of_the_last_interval` (6) | NOT CAUGHT |
| `copy-recorded-but-not-stored` (RX-1) | `default` | the same three (3, 3, 6) | NOT CAUGHT |
| `schedule-watches-one-actors-copy` | `default` | `a_loss_costs_at_most_one_interval_of_moves` (3), `a_loss_loses_only_the_moves_of_the_last_interval` (4) | the first (3) |
| `schedule-one-tick-late` | `default` | `a_loss_costs_at_most_one_interval_of_moves` (2), `a_loss_loses_only_the_moves_of_the_last_interval` (3) | the first (2) |
| `restore-reads-the-snapshot-on-one-actor` | `default` | `a_restore_keeps_all_that_the_move_back_allows` (3) | the same |
| `copy-misses-the-commits-of-its-own-tick` (new) | `default` | `each_copy_holds_its_actors_log_as_it_stood_when_taken` (2); the witness `a_copy_holds_a_commit_of_its_own_tick` goes unreached | (not run there) |

So every plant of the round that breaks a promise SPEC makes is caught by a property, with a run. The one the round explained stays explained, for its reason: the move-back loops until nothing moves, so landing on a later offender first takes only another pass to reach the same cut.

The shortest runs, in this model's steps:

- `copy-drops-its-newest-entry`: two commits on actor 0, then `TakeCopy(0)`. The copy holds one, and the log held two when it was taken. The round's weaker property needs a tick between, `Commit`, `Tick`, `TakeCopy(0)`. S-LOG-12's loss property needs six steps, a loss a whole interval later: `Commit`, `Tick`, each actor's copy, `Tick`.
- `copy-recorded-but-not-stored`: `Commit` on actor 2, `Tick`, `TakeCopy(2)`. The copy is recorded as taken at tick 1 and holds nothing of the commit made at tick 0.
- `copy-misses-the-commits-of-its-own-tick`: `Commit` on actor 0, `TakeCopy(0)` at the same tick. Only the ghost's property sees it. A loss straight after would lose a move made before the last copy, and the round's property, reading ticks, can't tell.

## Not run

`races` at any size but each rule's own. Any plant at the lifted sizes. RX-2 (see `README.md`). This model's additions were written by the agent that reran the round's plants on it, so its own rules and properties have had no independent plant round.
