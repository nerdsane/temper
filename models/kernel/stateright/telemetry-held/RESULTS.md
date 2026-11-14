# Results of telemetry-held

> The first `telemetry`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `telemetry` or `../telemetry`, it means that copy as it stood at main `12d937200`.

Every run below ran on workspace-temper-v2-7 through `ws-run`, on 10 November 2026 between 08:07 and 08:13 UTC, at commit `f5976f604` (races and plants) and `9a103eea2` (the two searches; this model's files are the same at both), under an address-space cap (`ulimit -v 12000000`), on a machine other work was sharing, so the seconds are only a guide. Every search ran to its end; none stopped. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/models-of-the-rest/results.txt`, which would pin each word and state count, change a check, so they wait for Sesh's words (`run/LANDING.md` rule 7) on branch `work/models-held-d-sprt-pins`.

## With no plant, at `../telemetry`'s sizes

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 1,161 | 2,810 | 18 | 0.0 | 9 hold | none |
| `--size=two-restarts` | 3,051 | 7,552 | 22 | 0.0 | 9 hold | none |
| `--size=two-restarts --set COMMITS=4 --set OUTAGES=2 --set UNLOADS=2` | 27,075 | | | | 9 hold | none |

The last is the round's control with its bounds lifted, run by the plants harness (its lines give no generated count or depth). Each state count is `../telemetry`'s: the new ghosts are functions of the state under every rule.

## Each rule taken out

`races`, one thread. 6 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched | The run |
|---|---|---|---:|---:|---|
| `an_event_goes_only_once_confirmed` | `default` | `no_event_is_of_a_commit_not_confirmed` | 2 | 26 | Commit, Export |
| `an_events_id_comes_from_its_record` | `default` | `each_event_has_one_id` | 4 | 109 | Commit, Confirm, Restart, Export |
| `exporting_adds_no_commit` | `default` | `exporting_made_no_commit` | 3 | 48 | Commit, Confirm, Export: the log holds 2 commits for 1 move |
| `telemetry_never_delays_a_move` | `default` | `telemetry_never_holds_a_commit` | 1 | 10 | Outage: no commit can be taken |
| `a_later_life_goes_on_from_what_is_stored` | `default` | `at_rest_every_confirmed_commit_has_its_event` | 3 | 57 | Commit, Confirm, Restart |
| `undelivered_events_keep_no_actor_loaded` | `default` | `an_outage_leaves_an_actor_free_to_unload` | 2 | 20 | Commit, Confirm |

Against `../telemetry`: `telemetry_never_delays_a_move` fails in 1 step, not 2, since the outage alone holds a commit back; the rest are the same runs.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/telemetry.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), one thread, each failing property searched again for its shortest run. Every plant's text occurs once in this model as in `../telemetry`. The round's `+probe` rows and `probe-holds` aren't run: each probe is one of this model's own properties. One plant is new, for T-3.

| Plant | Size | Caught by (shortest steps) | In `../telemetry` |
|---|---|---|---|
| `control`, `control-two-restarts` | each named | hold: 1,161 and 3,051 states | hold |
| `control-bounds-lifted` | `two-restarts` COMMITS=4 OUTAGES=2 UNLOADS=2 | holds, 27,075 states | holds |
| `commit-waits-for-the-collector` | `default` | `telemetry_never_holds_a_commit` (1) | NOT CAUGHT |
| `commit-waits-for-the-backlog` | `default` | `telemetry_never_holds_a_commit` (3) | NOT CAUGHT |
| `export-writes-its-position-as-a-commit` | `default` | `every_commit_is_a_moves` (3) | NOT CAUGHT |
| `stored-position-counts-the-commits-own-event` | `default` | `at_rest_every_confirmed_commit_has_its_event` (6) | the same (6) |
| `stored-position-is-what-is-confirmed` | `default` | `at_rest_every_confirmed_commit_has_its_event` (6) | the same (6) |
| `a-send-into-an-outage-counts-as-delivered` | `default` | `at_rest_every_confirmed_commit_has_its_event` (5) | the same (5) |
| `export-skips-an-event` | `default` | `at_rest_every_confirmed_commit_has_its_event` (5) | the same (5) |
| `a-later-lifes-ids-count-from-its-start` | `two-restarts` | `at_rest_every_confirmed_commit_has_its_event` (7), `each_copy_carries_its_own_records_id` (7) | the first (7) |
| `load-starts-from-the-tail` | `default` | `at_rest_every_confirmed_commit_has_its_event` (4) | the same (4) |
| `load-reads-the-stored-position` | `default` | holds, 1,695 states: not a defect | the same |
| `restart-goes-on-from-the-collectors-count` | `two-restarts` | NOT CAUGHT, explained (864 states; `an_event_comes_twice_under_one_id` and `a_later_life_sends_again` not reached) | the same |
| `two-records-ids-swapped` (new) | `default` | `each_copy_carries_its_own_records_id` (4), `at_rest_every_confirmed_commit_has_its_event` (6) | (not run there) |

So every plant of the round that breaks a promise SPEC makes is caught by a property, with a run. The two that aren't are the round's own explained ones: `load-reads-the-stored-position` is the forgetting a host's unload does, which keeps every promise, and `restart-goes-on-from-the-collectors-count` is a stronger node, not a weaker one (before any copy comes, the collector's count is what was delivered); only its two re-send witnesses go unreached, which `checks/79-models-of-the-rest`'s pinned words would catch once this model's rows are in.

The shortest runs of the three the round found unguarded, in this model's steps:

- `commit-waits-for-the-collector`: `Outage`. The actor is loaded with room to commit, and `Commit` can't be taken.
- `commit-waits-for-the-backlog`: `Commit`, `Confirm`, `Outage`: a confirmed event is undelivered with the collector down, and the next move waits.
- `export-writes-its-position-as-a-commit`: `Commit`, `Confirm`, `Export`: the export's own commit makes two in the log for one move.
- `two-records-ids-swapped`: `Commit`, `Commit`, `Confirm`, `Export`: record 0's copy carries id 1.

## Not run

SPEC's other variants for S-OBSERVE-03 (personal values, export's deadline, an OTLP endpoint with a secret), which `../telemetry`'s README leaves out; sizes past four commits, two outages, two unloads and two restarts; `races` at any size but `default`. This model's additions were written by the agent that reran the round's plants on it, so they have had no independent plant round.
