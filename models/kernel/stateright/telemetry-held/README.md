# The telemetry model, held to what its plants found

> The first `telemetry`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `telemetry` or `../telemetry`, it means that copy as it stood at main `12d937200`.

> On 13 November (decision 204 (b)), `no_answer_waited_on_the_collector` went, since nothing set its ghost, so it could not fail; and `exporting_adds_no_commit`'s race is judged by `every_commit_is_a_moves` alone, read off the log, in place of `exporting_made_no_commit`, counted only in the rule-out branch. `docs/MODELS.md` lists this model's remaining races that only show a rule's switch exists.

`../telemetry` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, its findings T-1 to T-3) found that model doesn't read. It stands beside `../telemetry`, as C-11's default puts anything new: `../telemetry` is as it was, and its rows in `checks/models-of-the-rest/results.txt` are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../telemetry`'s: S-OBSERVE-03's export from the log, one actor, its holder and one collector that can go away, a restart and an unload. That README says what it leaves out; all of it holds here. This one says what is new.

## What is new

The round's pattern was here twice: two properties read a ghost or a count that only the removed rule's own branch writes, so they said only that no other step gets there. Both promises are now read off what happens: whether a commit can be taken, and how many commits the actor's log holds against how many moves were made.

| Finding | SPEC | New here | What the round's plant does now |
|---|---|---|---|
| T-1. Nothing reads that a move goes on while the collector is down | S-OBSERVE-03: "telemetry never delays, fails or changes a move" | `telemetry_never_holds_a_commit`, read through `next_state` as `an_outage_leaves_an_actor_free_to_unload` is: a loaded actor under its commit bound can always take `Commit`. Holding a commit back removes steps, not states, so no state property could see it. The rule `telemetry_never_delays_a_move`, taken out, now holds the move back while the collector is down, which is what a delay is | `commit-waits-for-the-collector` fails in 1 step, `commit-waits-for-the-backlog` in 3 |
| T-2. "Exporting adds no commit of its own" reads a count only the removed rule's branch writes | S-OBSERVE-03: "the position it last delivered living in the node's memory and in the actor's database, written with its next commit, so exporting adds no commit of its own" | ghost `moves`, counted only by `Commit`, and `every_commit_is_a_moves`: the actor's log holds as many commits as moves were made. The rule `exporting_adds_no_commit`, taken out, now writes the position by a commit in the actor's log | `export-writes-its-position-as-a-commit` fails in 3 steps |
| T-3 (minor). `each_event_has_one_id` reads only that an id is below the commit count | S-OBSERVE-03: "an id derived from its record so a re-sent copy is the same event" | ghost `received_from`, each copy at the collector as its id and the commit it was made from, set at `Export`, and `each_copy_carries_its_own_records_id` | `a-later-lifes-ids-count-from-its-start` fails it in 7 steps, beside the at-rest property; a new plant, `two-records-ids-swapped`, ids one to one and below the count, fails it in 4 |

`no_answer_waited_on_the_collector` and its ghost are `../telemetry`'s, kept. With the rule's branch now holding the move back, nothing sets that ghost, so the property can't fail here; `telemetry_never_holds_a_commit` is what reads the promise. `exporting_made_no_commit` is kept too, and fails beside `every_commit_is_a_moves` when the rule is out, since that branch still counts its commits.

Under every rule, `moves` equals `committed` and `received_from` is `received` paired with itself, so the state counts are `../telemetry`'s.

## Promises and what fails without each rule

`telemetry-held-model rules` lists the 6 rules, `../telemetry`'s, and `races` takes each out and prints the shortest run.

| Rule | What fails without it |
|---|---|
| `an_event_goes_only_once_confirmed` | `no_event_is_of_a_commit_not_confirmed` |
| `an_events_id_comes_from_its_record` | `each_event_has_one_id` (and `each_copy_carries_its_own_records_id`) |
| `exporting_adds_no_commit` | `exporting_made_no_commit`, `every_commit_is_a_moves` |
| `telemetry_never_delays_a_move` | `telemetry_never_holds_a_commit` (was `no_answer_waited_on_the_collector`) |
| `a_later_life_goes_on_from_what_is_stored` | `at_rest_every_confirmed_commit_has_its_event` |
| `undelivered_events_keep_no_actor_loaded` | `an_outage_leaves_an_actor_free_to_unload` |

All are S-OBSERVE-03's.

## How the code is tied

Not yet: `TelemetryWriter` writes nothing on `main` (`docs/NOT-WIRED.md`), as for `../telemetry`.

## Runs

`RESULTS.md` has what each run found. `checks/79-models-of-the-rest` runs this model, at the sizes its results file pins. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=two-restarts
cargo run --release --offline --locked -- races
python3 -I plants.py                                                # the round's plants, aimed at this model
```
