# Results of stream-held

Every run below ran on workspace-temper-v2-7 through `ws-run`, on 10 November 2026, the searches, races and plants between 08:11 and 08:13 UTC at commit `9a103eea2`, and the races again at 08:37 UTC at `51f771289` (the same files of this model), under an address-space cap (`ulimit -v 12000000`), on a machine other work was sharing, so the seconds are only a guide. Since `9a103eea2` only `README.md` and this file changed. Every search ran to its end; none stopped. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/models-of-the-rest/results.txt`, which would pin each word and state count, change a check, so they wait for Sesh's words (`run/LANDING.md` rule 7) on branch `work/models-held-d-sprt-pins`.

## With no plant, at `../stream`'s sizes

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 9,568 | 30,899 | 25 | 0.0 | 13 hold | `a_client_is_told_to_read_the_list_again`, `a_preview_stops_at_a_lost_holder`, `a_later_page_is_read_after_a_commit`, `a_break_loses_an_item_and_the_client_gets_it_again` |
| `--size=reconnect` | 235 | 496 | 15 | 0.0 | 13 hold | `an_item_is_refused_at_delivery`, `two_actors_items_cross`, `a_wait_answers_after_its_revocation_with_nothing`, `a_preview_stops_at_a_lost_holder`, `a_later_page_is_read_after_a_commit` |
| `--size=pages` | 1,144 | 2,624 | 17 | 0.0 | 13 hold | `two_actors_items_cross`, `a_client_is_told_to_read_the_list_again`, `a_preview_stops_at_a_lost_holder`, `a_break_loses_an_item_and_the_client_gets_it_again` |
| `--size=preview` | 48 | 117 | 9 | 0.0 | 13 hold | `an_item_is_refused_at_delivery`, `two_actors_items_cross`, `a_client_is_told_to_read_the_list_again`, `a_wait_answers_after_its_revocation_with_nothing`, `a_later_page_is_read_after_a_commit`, `a_break_loses_an_item_and_the_client_gets_it_again` |
| `--size=default --set HOLDER_CHANGES=1` | 50,982 | | | | 13 hold | `a_preview_stops_at_a_lost_holder`, `a_later_page_is_read_after_a_commit` |
| `--size=pages --set COMMITS=3 --set PAGES=3` | 9,726 | | | | 13 hold | the four of `pages` |
| `--size=preview --set PREVIEWS=3 --set COMMITS=1` | 864 | | | | 13 hold | `two_actors_items_cross`, `a_client_is_told_to_read_the_list_again`, `a_later_page_is_read_after_a_commit`, `a_break_loses_an_item_and_the_client_gets_it_again` |

The last three are the round's controls with a bound lifted, run by the plants harness (its lines give no generated count or depth). Every witness is reached at some size, each of `../stream`'s at the sizes it is reached there, and the new one, `a_break_loses_an_item_and_the_client_gets_it_again`, at `reconnect`: a break loses an item on the wire, the client comes back naming the last it got, and gets it. The counts are larger than `../stream`'s (4,794, 132, 772 and 48) for the wire's interleavings; `preview` has no items, so it is the same.

## Each rule taken out

`races`, one thread. 12 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `an_item_is_decided_at_delivery` | `default` | `no_item_leaves_after_an_answered_revocation` | 7 | 528 |
| `a_change_waits_for_what_delivers` | `default` | `no_item_leaves_after_an_answered_revocation` | 6 | 396 |
| `items_go_in_each_actors_log_order` | `default` | `each_actors_items_come_in_its_log_order` | 10 | 1,567 |
| `only_what_is_confirmed_is_fed` | `default` | `no_item_is_delivered_before_it_is_confirmed` | 3 | 64 |
| `a_reconnect_with_no_position_is_told` | `reconnect` | `no_client_misses_an_item_untold` | 5 | 61 |
| `a_reconnect_with_a_position_resumes_from_it` | `reconnect` | `every_confirmed_item_reached_the_client_or_was_refused` | 6 | 97 |
| `a_wait_is_decided_at_the_position_it_returns` | `default` | `a_wait_answers_only_what_may_be_read_at_its_position` | 5 | 201 |
| `a_page_stops_at_its_decision` | `pages` | `no_page_runs_past_its_decision` | 2 | 17 |
| `each_page_is_decided_again` | `pages` | `no_page_goes_out_after_an_answered_revocation` | 6 | 187 |
| `a_preview_is_decided_at_delivery` | `preview` | `no_preview_leaves_after_an_answered_revocation` | 5 | 37 |
| `a_node_stops_relaying_once_it_cannot_reply` | `preview` | `no_preview_leaves_from_a_node_that_cannot_reply` | 3 | 30 |
| `nothing_is_journaled_per_chunk` | `preview` | `a_preview_commits_nothing` | 2 | 14 |

Against `../stream`: `items_go_in_each_actors_log_order` takes 10 steps, not 8, the two `Receive`s; `a_reconnect_with_a_position_resumes_from_it` now fails the new property, in 6 steps (`Commit(0)`, `Confirm(0)`, `Feed(0)`, `Deliver(0)`, `BreakTheStream`, `ReconnectWithAPosition`: the item on the wire is lost, and the holder goes on from its cursor past it), where in `../stream` it failed a ghost its own branch set; the rest are the same runs.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/stream.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), one thread, each failing property searched again for its shortest run. Four plants edit text this model changed, and make the same change to the new text: `reconnect-resumes-one-past-its-position` and `reconnect-resumes-from-the-start` act on the resume from the client's `got`, `a-record-is-decided-once-at-its-first-item` on the item put on the wire, and `an-item-is-lost-on-its-way` adds its step beside `Receive`. The round's `+probe` and `probes-hold` rows aren't run: each probe is one of this model's own properties. Two plants are new.

| Plant | Size | Caught by (shortest steps) | In `../stream` |
|---|---|---|---|
| `control`, `control-reconnect`, `control-pages`, `control-preview` | each named | hold: 9,568, 235, 1,144 and 48 states | hold |
| `control-bounds-lifted-reconnect`, `-pages`, `-preview` | as above | hold: 50,982, 9,726 and 864 states | hold |
| `reconnect-resumes-one-past-its-position` | `reconnect` | `every_confirmed_item_reached_the_client_or_was_refused` (5) | NOT CAUGHT |
| `an-item-is-lost-on-its-way` | `reconnect` | `every_confirmed_item_reached_the_client_or_was_refused` (4) | NOT CAUGHT |
| `an-item-is-lost-on-its-way-default` | `default` | `every_confirmed_item_reached_the_client_or_was_refused` (4) | NOT CAUGHT |
| `an-item-is-lost-on-the-wire` (new) | `default` | `every_confirmed_item_reached_the_client_or_was_refused` (5) | (no wire there) |
| `reconnect-resumes-from-the-start` | `reconnect` | `each_actors_items_come_in_its_log_order` (9) | the same (7) |
| `a-record-is-decided-once-at-its-first-item` | `default` | `no_item_leaves_after_an_answered_revocation` (12) | the same (11) |
| `deliver-ahead-of-the-feed` | `default` | `no_item_is_delivered_before_it_is_confirmed` (2) | the same (2) |
| `a-new-holder-starts-unadopted` | `default` HOLDER_CHANGES=1 | `no_item_leaves_after_an_answered_revocation` (9) | the same (9) |
| `wait-returns-an-unconfirmed-position` | `default` | `a_wait_returns_only_a_confirmed_position` (2) | NOT CAUGHT |
| `a-preview-is-decided-once-at-the-first` | `preview` | `no_preview_leaves_after_an_answered_revocation` (6) | the same (6) |
| `relay-after-the-call-ended` | `preview` | `no_preview_after_its_call_ended` (1) | NOT CAUGHT |
| `a-page-is-decided-once-for-the-walk` | `pages` | `no_page_goes_out_after_an_answered_revocation` (9) | the same (9) |
| `a-page-reads-one-past-its-decision` | `pages` | `no_page_runs_past_its_decision` (2) | the same (2) |
| `the-client-names-a-position-from-before-the-break` (new) | `reconnect` | `each_actors_items_come_in_its_log_order` (9) | (no `got` there) |

So every plant of the round is caught by a property, with a run, and each control's unreached witnesses are its size's own.

The shortest runs of the ones the round found unguarded, and the new ones, in this model's steps:

- `reconnect-resumes-one-past-its-position`: `Commit(0)`, `Confirm(0)`, `Feed(0)`, `BreakTheStream`, `ReconnectWithAPosition`: the client got nothing, names position 0, and the holder goes on from 1, so item 0 never comes and was never refused.
- `an-item-is-lost-on-its-way`, at both sizes: `Commit(0)`, `Confirm(0)`, `Feed(0)`, `LoseAnItem(0)`: the holder's cursor passes item 0 with nothing handed over.
- `an-item-is-lost-on-the-wire`: `Commit(0)`, `Confirm(0)`, `Feed(0)`, `Deliver(0)`, `LoseOnTheWire(0)`: handed over, and lost with the stream open.
- `wait-returns-an-unconfirmed-position`: `Commit(0)`, `AnswerTheWait`: the wait names position 1 with nothing confirmed.
- `relay-after-the-call-ended`: `Relay`, with no call live.
- `the-client-names-a-position-from-before-the-break`: `Commit(0)`, `Confirm(0)`, `Feed(0)`, `Deliver(0)`, `Receive`, `BreakTheStream`, `ReconnectWithAPosition`, `Deliver(0)`, `Receive`: the client names 0 although it got item 0, and gets it again.

## Not run

`models/stream-tie` (it walks `../stream`); `races` at any size but each rule's own; more than one client or delivering node, which `../stream`'s README leaves out; a wire that reorders, since one connection delivers in order. This model's additions were written by the agent that reran the round's plants on it, so they have had no independent plant round.
