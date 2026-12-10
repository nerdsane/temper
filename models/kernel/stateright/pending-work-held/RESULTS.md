# Results of the pending-work model, held

> The first `pending-work`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `pending-work` or `../pending-work`, it means that copy as it stood at main `12d937200`.

Run on workspace-temper-v2-5 through `run/ws-run`, 10 November 2026, under a 12 to 14 GB address-space cap: the searches and races at `35a45c890` (08:15 to 08:22 UTC), the plants at `11cf88283` (08:22 to 08:27 UTC; the two commits differ only in README files and `docs/MODELS.md`). Every search below ran to its end. The seconds are a shared machine's, only a guide. Nothing here is a proof, and no check runs this model until its `79` rows land, which wait on Sesh's words (branch `work/models-held-c-pins`).

## Searches

Four threads, breadth first.

| Arguments | States | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---|---|
| `--size=default` | 760,608 | 12 | 2.9 | 12 hold | none |
| `--size=at-most-once` | 574,262 | 11 | 2.1 | 12 hold | `a_retry_of_a_call_sends_again_under_its_key` (no retry of a call there, as `../pending-work`) |
| `--size=two-cancels` | 398,469 | 10 | 1.5 | 12 hold | the same (no retries there) |
| `--size=default --set CANCELS=2 --set RETRIES=2 --set CRASHES=1` (the round's bound-lifted control) | 17,034,508 | | | 12 hold | none |

Each count is `../pending-work`'s at the same size: the three new properties read the log and a ghost that no step sets with every rule in, so they add no state. The new witness `work_past_its_bound_ends_unknown_by_itself` is reached at every size.

## Each rule taken out

`races`: each is the shortest run, one thread, at the size named.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `only_a_logged_move_removes_pending_work` | `default` | `no_work_leaves_with_nothing_journaled` | 1 | 58 |
| `a_move_on_pending_work_requires_authorization` | `default` | `no_move_on_pending_work_was_forbidden` | 1 | 197 |
| `a_retry_keeps_its_key` | `default` | `every_attempt_of_a_call_has_one_key` | 2 | 680 |
| `a_retry_never_fires_a_timer_early` | `default` | `no_timer_fires_before_its_time` | 1 | 111 |
| `a_retry_is_refused_past_its_bound` | `default` | `no_retry_goes_past_its_bound` | 2 | 794 |
| `a_retry_is_refused_at_most_once` | `at-most-once` | `an_at_most_once_destination_gets_one_attempt` | 2 | 680 |
| `a_cancel_of_a_call_sent_ends_unknown` | `default` | `what_was_sent_never_ends_cancelled` | 2 | 692 |
| `ended_work_takes_no_move` | `default` | `each_piece_of_work_ends_once` | 2 | 469 |
| `a_late_answer_ends_nothing_twice` | `default` | `each_piece_of_work_ends_once` | 3 | 3,692 |
| `a_move_ends_its_work_as_it_names` (new) | `default` | `each_move_ends_its_work_as_it_says` | 1 | 112 |
| `ended_work_is_never_sent_again` (new) | `default` | `nothing_ended_is_sent_again` | 2 | 1,189 |
| `work_ends_unknown_only_past_its_bound` (new) | `default` | `nothing_ends_unknown_before_its_bound` | 1 | 102 |

12 rules taken out, 0 not as required. The first nine are `../pending-work`'s, at its lengths.

## The second plant round's plants

`plants.py`, by the round's harness: each property that fails, with the length of its shortest run (the small crate's `--stop`). A "witness not reached" beside a catch is the plant moving a witness, which `79` would see too.

| Plant | Size | On `../pending-work` (the round) | Here |
|---|---|---|---|
| `control`, `control-at-most-once`, `control-two-cancels` | each named | holds | holds: 760,608, 574,262 and 398,469 states |
| `control-bounds-lifted` | `default` CANCELS=2 RETRIES=2 CRASHES=1 | holds, 17,034,508 states | holds, 17,034,508 states |
| `cancel-takes-the-intent-with-no-outcome` | `default` | `at_rest_each_piece_of_work_has_ended` (7) | `each_move_ends_its_work_as_it_says` (1), `at_rest_each_piece_of_work_has_ended` (7) |
| `a-cancel-ends-the-work-done` | `default` | NOT CAUGHT | `each_move_ends_its_work_as_it_says` (1) |
| `a-fail-ends-cancelled` | `default` | NOT CAUGHT | `each_move_ends_its_work_as_it_says` (1) |
| `bound-refused-only-for-calls` | `default` | `no_retry_goes_past_its_bound` (2) | the same (2) |
| `the-authorizer-skips-retries` | `default` | `no_move_on_pending_work_was_forbidden` (1) | the same (1) |
| `a-sent-call-ends-unknown-only-after-a-retry` | `default` | `what_was_sent_never_ends_cancelled` (2) | the same (2) |
| `a-fail-of-a-sent-call-ends-failed` | `default` | `what_was_sent_never_ends_cancelled` (2) | the same (2) |
| `a-cancelled-message-is-sent-again` | `default` | NOT CAUGHT | `nothing_ended_is_sent_again` (2) |
| `a-message-ends-unknown-before-its-bound` | `default` | NOT CAUGHT | `nothing_ends_unknown_before_its_bound` (1) |
| `an-ended-call-begins` (this model's own: PW-2's other road) | `default` | | `nothing_ended_is_sent_again` (2) |

Every plant of the round's file is caught, the four it didn't catch by the property its finding asked for, the rest as on `../pending-work` at the same lengths. The round's `+probe` and `probe-...-holds` rows are this model's properties now, and the controls above are where they hold with no plant.

## Not run

No plant at `at-most-once` or `two-cancels`. No tie to code: nothing on `main` makes these moves. This model's three properties and three named rules were chosen and raced by the agent that wrote this copy, which wrote none of `../pending-work` nor the round's plants, so no independent round has tried them.
