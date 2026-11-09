# The telemetry model

S-OBSERVE-03's export from the log: one event per commit, sent only once it's confirmed, re-sent under one id, with no commit of its own, no delay to any move, and a collector outage losing nothing. No other model reads this. It is checked to a stated size and proves nothing for any size.

## What it is

One actor, its holder and one collector that can go away. The position delivered is in memory and goes down with the next commit, so a restart re-sends what wasn't known to be delivered. An actor can unload with events undelivered. `props.rs` reads what the collector holds, and `exporting_made_no_commit` and `no_answer_waited_on_the_collector` read a count and a ghost the rule's own branch sets, so those two say only that no other step gets there.

## Promises and what fails without each rule

| Rule | What fails without it |
|---|---|
| `an_event_goes_only_once_confirmed` | `no_event_is_of_a_commit_not_confirmed` |
| `an_events_id_comes_from_its_record` | `each_event_has_one_id` |
| `exporting_adds_no_commit` | `exporting_made_no_commit` |
| `telemetry_never_delays_a_move` | `no_answer_waited_on_the_collector` |
| `a_later_life_goes_on_from_what_is_stored` | `at_rest_every_confirmed_commit_has_its_event` |
| `undelivered_events_keep_no_actor_loaded` | `an_outage_leaves_an_actor_free_to_unload` |

All are S-OBSERVE-03's. They're the author's own. No plant agent has tried this model.

## What it leaves out

What's in an event, personal values among them (S-LOG-08), and refused requests' events. Traces (S-OBSERVE-04). The collector's own deduplication: this model says only that a copy carries one id. Export's deadline.

## How the code is tied

`TelemetryWriter` writes nothing yet (`docs/NOT-WIRED.md`), so nothing is tied.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- races
```
