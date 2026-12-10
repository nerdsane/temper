# The stream model, held to what its plants found

> On 13 November (decision 204 (b)), a reading found that `a_wait_returns_only_a_confirmed_position` (the answer it reads is `confirmed[0]` itself) and `no_preview_after_its_call_ended` (its ghost is set only after Relay has already refused once the call is over) hold with every rule in or out. They stay: each is the only catch of a plant of the second round (`RESULTS.md`). They are caught by planted bugs (round 2), not by a race. `a_reconnect_with_no_position_is_told`'s race is judged now by `every_confirmed_item_reached_the_client_or_was_refused` alone, in place of `no_client_misses_an_item_untold`, whose ghost only the rule-out branch set.

`../stream` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, its findings S-1 to S-3) found that model doesn't read. It stands beside `../stream`, as C-11's default puts anything new: `../stream` is as it was, and its rows in `checks/models-of-the-rest/results.txt` and its tie are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../stream`'s: the app's one event stream, a wait, a page of history and a streamed call's previews (S-READ-06, S-READ-05, S-WORK-04, S-DOOR-13), one client, one delivering node. That README says what it leaves out; all of it holds here. This one says what is new.

## What is new

In `../stream` one number per actor, `seen`, stood for both the holder's cursor and the position the client names when it comes back, and `no_client_misses_an_item_untold` read it. So a holder that moved its cursor past an item the client never got, or resumed from its own cursor rather than the client's, could not be told from a correct one, and the property read the holder's belief, not what the client got. Here the two are apart, and what the client got is a fact of the state:

- An item the egress adapter lets through goes on `wire` (`Deliver`), and reaches the client only at `Receive`, which puts it in `delivered` and moves the client's `got`, one past the last item of that actor it got. A break loses what is on the wire. So `got` lags the holder's cursor `seen` by what is on its way, by what the egress adapter refused since, and by what a break lost.
- A reconnect with a position goes on from the client's `got` (the rule `a_reconnect_with_a_position_resumes_from_it`), so what a break lost goes again, decided again at its delivery. Taken out, the holder goes on from its own cursor, and no ghost is set: the property below reads what the client got.
- `refused` is a ghost of each item the egress adapter refused at its delivery, set where it refuses.

| Finding | SPEC | New here | What the round's plant does now |
|---|---|---|---|
| S-1. What the client got is not read | S-READ-06: each item delivered "decided for that record when it is delivered", "one actor's items come in its log order", a client that names a position hears what follows it | the wire, `got` and `refused` above, and `every_confirmed_item_reached_the_client_or_was_refused`: with nothing left to do and the stream open, each confirmed item of each actor is in `delivered` or in `refused`; witness `a_break_loses_an_item_and_the_client_gets_it_again` | `reconnect-resumes-one-past-its-position` fails in 5 steps; `an-item-is-lost-on-its-way` in 4, at `reconnect` and at `default` |
| S-2. A wait's answer is not held to a confirmed position | S-WORK-04: a client waits "on a node-local task that hears each commit the actor it holds confirms"; S-READ-06: "a wait's answer is decided at the position it returns"; S-LOG-02 | `a_wait_returns_only_a_confirmed_position`: a wait's answer names a position no further than actor 0's confirmed commits | `wait-returns-an-unconfirmed-position` fails in 2 steps |
| S-3 (minor). A preview after its call's attempt ended passes | S-DOOR-13: the egress adapter relays each delta as it comes and journals "the attempt's end and one final decoded outcome" | ghost `preview_after_the_end`, set where a preview leaves, and `no_preview_after_its_call_ended`. The round left whether SPEC promises this to the lead; it holds here, so it costs nothing if SPEC does not | `relay-after-the-call-ended` fails in 1 step |

`no_client_misses_an_item_untold` is `../stream`'s, kept: it still reads the holder's cursor, which a holder that resumes from its own cursor keeps whole, so the new property is what reads the promise. The witness `an_item_is_refused_at_delivery` counts what is on the wire as handed over, so an item on its way isn't counted as refused. Every other property and witness reads what it read in `../stream`; `delivered` is now what reached the client, which is what the order property always meant.

The state counts are larger than `../stream`'s (for instance 9,568 at `default`, 4,794 there), for the wire's interleavings.

## Promises and what fails without each rule

`stream-held-model rules` lists the 12 rules, `../stream`'s, and `races` takes each out and prints the shortest run.

| Rule | SPEC | What fails without it |
|---|---|---|
| `an_item_is_decided_at_delivery` | S-READ-06 | `no_item_leaves_after_an_answered_revocation` |
| `a_change_waits_for_what_delivers` | S-READ-06, S-POLICY-04 | the same |
| `items_go_in_each_actors_log_order` | S-READ-06 | `each_actors_items_come_in_its_log_order` |
| `only_what_is_confirmed_is_fed` | S-LOG-02 | `no_item_is_delivered_before_it_is_confirmed` |
| `a_reconnect_with_no_position_is_told` | S-READ-06 | `no_client_misses_an_item_untold` (and the new property) |
| `a_reconnect_with_a_position_resumes_from_it` | S-READ-06 | `every_confirmed_item_reached_the_client_or_was_refused` (in `../stream`, a ghost its own branch set) |
| `a_wait_is_decided_at_the_position_it_returns` | S-READ-06 | `a_wait_answers_only_what_may_be_read_at_its_position` |
| `a_page_stops_at_its_decision` | S-READ-05 | `no_page_runs_past_its_decision` |
| `each_page_is_decided_again` | S-READ-05 | `no_page_goes_out_after_an_answered_revocation` |
| `a_preview_is_decided_at_delivery` | S-DOOR-13 | `no_preview_leaves_after_an_answered_revocation` |
| `a_node_stops_relaying_once_it_cannot_reply` | S-DOOR-13 | `no_preview_leaves_from_a_node_that_cannot_reply` |
| `nothing_is_journaled_per_chunk` | S-DOOR-13 | `a_preview_commits_nothing` |

## How the code is tied

Not yet. `models/stream-tie` walks `../stream`'s history steps, not this model's; the two rules it walks (`a_page_stops_at_its_decision`, `each_page_is_decided_again`) and the page steps are unchanged here. No stream, feed or wait is on `main` (`docs/NOT-WIRED.md`), so the wire and the resume are walked against nothing.

## Runs

`RESULTS.md` has what each run found. `checks/79-models-of-the-rest` runs this model, at the sizes its results file pins. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=reconnect
cargo run --release --offline --locked -- check --size=pages
cargo run --release --offline --locked -- check --size=preview
cargo run --release --offline --locked -- races
python3 -I plants.py                                                # the round's plants, aimed at this model
```
