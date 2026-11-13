# Results of the effect-slots model, held

> The first `effect-slots`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `effect-slots` or `../effect-slots`, it means that copy as it stood at main `12d937200`.

Run on workspace-temper-v2-3 through `run/ws-run`, under `ulimit -v 12000000`, 10 November 2026: the searches and races at 08:13 to 08:15 UTC at `19c8c2a8a` and again at 08:15 to 08:16 at `3248ba04d` (the same model source; the second commit adds only READMEs and `../roll-held`'s rule lists), and the plants at 08:16 to 08:17 UTC at `3248ba04d`. Later commits change only this folder's documents. Every search below ran to its end; none stopped and none hit the memory cap. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/models-of-the-rest/results.txt` wait for Sesh's words on branch `work/models-held-c-nr-pins`.

## Searches

Four threads each, so the seconds are only a guide.

| Arguments | States | Generated | Properties | Witnesses not reached |
|---|---:|---:|---|---|
| `--size=default` | 234 | 378 | 10 hold | `a_later_holder_journals_an_unknown`: the size has no crash |
| `--size=crash` | 1,373 | 2,056 | 10 hold | none |
| `--size=four` | 18,950 | 30,418 | 10 hold | none |
| `--size=four --set CRASHES=2` | 93,843 | 138,571 | 10 hold | none |

`../effect-slots` has 234, 653 and 6,774 states at the first three. `default` has no crash, so no unknown and no life past the first, and its states are the same. With a crash the journal here keeps an unknown apart from an end heard, and each ending says which lives began and ended it, so states `../effect-slots` merged as one `Ended` are apart here. Both of `../effect-slots`'s witnesses are reached at every size, as there.

## Each rule taken out

`races`, each the shortest run, one thread, at the size named.

| Rule out | What fails | Steps | States searched |
|---|---|---:|---:|
| `one_in_flight_per_record` | `at_most_one_effect_is_in_flight_per_record` | 4 | 68 |
| `each_record_has_its_own_slot` | `a_stuck_call_delays_only_its_own_record` | 2 | 17 |
| `a_records_effects_go_in_log_order` | `a_records_effects_start_in_log_order` | 3 | 39 |
| `a_start_with_no_end_ends_unknown` | `at_rest_every_effect_has_ended` (at `crash`) | 6 | 395 |
| `an_effect_begins_only_from_its_waiting_intent` | `nothing_begins_before_it_is_asked` | 1 | 11 |
| `only_a_later_holder_journals_unknown` | `only_a_later_holder_journals_unknown` (at `crash`) | 3 | 54 |
| `only_the_life_that_began_it_hears_its_end` | `each_end_is_heard_by_the_life_that_began_it` (at `crash`) | 4 | 133 |

7 rules taken out, 0 not as required. The first four are `../effect-slots`'s, at the same lengths.

## The round's plants

`plants.py`, run by the round's harness (`../plant-round-2/plants.py`, as on `main`): each plant an exact edit to a scratch copy, a full search on one thread, and each property that fails searched again for its shortest run (`--stop=`). The number is that shortest run's length.

| Plant | Size | On `../effect-slots` (the round) | Here |
|---|---|---|---|
| `control`, `control-crash`, `control-four` | each named | holds | holds: 234, 1,373, 18,950 states |
| `control-bounds-lifted` | `four` CRASHES=2 | holds (and the round's four probes hold there) | holds, 93,843 states, every new property in |
| `a-crash-drops-the-waiting-intents` | `crash` | `a_records_effects_start_in_log_order` (4), only through the parent's second effect | `every_ended_effect_began` (2), and `a_records_effects_start_in_log_order` (4) |
| `a-crash-drops-the-childs-waiting-intent` | `crash` | NOT CAUGHT | `every_ended_effect_began` (2) |
| `a-crash-forgets-the-waiting-intents` (not the round's: lost back to not asked) | `crash` | not run | `at_rest_every_effect_asked_has_ended` (4), `a_records_effects_start_in_log_order` (4) |
| `begin-before-its-commit` | `default` | `a_records_effects_start_in_log_order` (2) | `nothing_begins_before_it_is_asked` (1), `a_records_effects_start_in_log_order` (2) |
| `the-child-begins-before-its-commit` | `default` | NOT CAUGHT | `nothing_begins_before_it_is_asked` (1) |
| `an-ended-effect-begins-again` | `default` | `a_records_effects_start_in_log_order` (5) | `each_effect_begins_at_most_once` (4), `a_records_effects_start_in_log_order` (5) |
| `the-childs-ended-effect-begins-again` | `default` | NOT CAUGHT | `each_effect_begins_at_most_once` (4) |
| `the-holder-that-began-it-journals-it-unknown` | `crash` | NOT CAUGHT | `only_a_later_holder_journals_unknown` (3) |
| `a-later-life-hears-the-end` | `crash` | NOT CAUGHT, no new state (653, the control's count) | `each_end_is_heard_by_the_life_that_began_it` (4) |
| `order-by-effect-number-not-the-log` | `four` | `a_records_effects_start_in_log_order` (3), `a_stuck_call_delays_only_its_own_record` (2) | the same, (3) and (2) |
| `slot-shared-only-while-a-parent-waits` | `four` | `at_most_one_effect_is_in_flight_per_record` (4) | the same (4) |

Every plant of the round is caught, each by the property its finding asked for, at the round's probe's length (2, 1, 4, 3), and `a-later-life-hears-the-end`, for which the round ran no probe, in 4: a crash after the start, and the later life takes the end. At `default` the witness `a_later_holder_journals_an_unknown` is not reached, as in the control: that size has no crash.

## What did not run

No tie or scenario: no check walks this model against `EffectsSoFar`, as for `../effect-slots`. No size larger than `four` with two crashes. No plant agent other than the one who wrote this model has tried its new rules, so their removal is the author's own, as `../effect-slots`'s first were.
