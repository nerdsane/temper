# Results of module-run-moves-held

Every run below ran on workspace-temper-v2-2 through `ws-run`, on 11 November 2026. The searches (one thread), the races and the plants ran from 17:17 to 17:38 UTC at commit `325ccd680`, and the one plant rewritten after it, `a-second-take-with-its-guard-gone`, at 17:38 UTC at `830e8c04f`; `src/`, `Cargo.toml` and `Cargo.lock` are the same at both, and are the ones beside this file but for two comments of `src/props.rs` changed since, and `plants.py` at `830e8c04f` is the one beside it but for one plant's words. Both are commits of this stream's tree, handed to the workspace by `ws-run` and not to origin. An earlier round, at `788b82216`, differed in `props.rs` (the witness `a_run_a_crash_cut_ends_in_one_of_its_moves`, then wider, and the comments), in three plants' words, and in lacking the plant `a-second-take-with-its-guard-gone`: its searches and races gave the same as below, and its eleven plants the same catches as their rows below. Each search took under a second.

## With no plant

One thread each. Every property holds at every size.

| Arguments | States | Generated | Depth | Witnesses not reached |
|---|---:|---:|---:|---|
| `--size=default` | 29 | 29 | 13 | `a_replay_is_handed_back_its_reply`, `a_start_with_no_end_is_journaled_unknown`, `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, `a_call_journaled_before_a_removal_is_refused_at_its_send`, `a_call_journaled_before_the_run_ended_stays_unsent`, `an_asking_move_lost_before_its_commit_was_confirmed`, `a_run_a_crash_cut_ends_in_one_of_its_moves` |
| `--size=ask` | 137 | 177 | 14 | `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, `a_call_journaled_before_a_removal_is_refused_at_its_send`, `a_call_journaled_before_the_run_ended_stays_unsent` |
| `--size=crash` | 356 | 533 | 15 | the same seven |
| `--size=drift` | 203 | 273 | 14 | `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, `a_call_journaled_before_a_removal_is_refused_at_its_send`, `a_call_journaled_before_the_run_ended_stays_unsent` |
| `--size=budget` | 73 | 97 | 12 | `a_run_pages_through_two_calls`, `a_run_past_its_most_calls_ends_failed`, `a_request_that_differs_ends_the_run`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, `a_call_journaled_before_a_removal_is_refused_at_its_send`, `a_call_journaled_before_the_run_ended_stays_unsent`, `a_run_with_no_result_ends_in_its_failed_move` |
| `--size=cancel` | 623 | 911 | 14 | `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_late_outcome_is_journaled_refused`, `a_call_journaled_before_a_removal_is_refused_at_its_send` |
| `--size=removal` | 310 | 526 | 15 | `a_request_that_differs_ends_the_run`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, `a_call_journaled_before_the_run_ended_stays_unsent` |
| `--size=late` | 705 | 953 | 15 | `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_call_journaled_before_a_removal_is_refused_at_its_send`, `a_call_journaled_before_the_run_ended_stays_unsent` |
| `--size=everything` | 2,187 | 4,213 | 14 | `a_run_pages_through_two_calls`, `a_run_past_its_most_calls_ends_failed`, `a_request_that_differs_ends_the_run`, `an_erasure_ends_the_run` |
| `--size=everything --set CRASHES=2 --set MOST_CALLS=3 --set USES=2` | 16,056 | 33,360 | 20 | `a_request_that_differs_ends_the_run`, `an_erasure_ends_the_run` |

Every witness is reached at some size, `a_request_that_differs_ends_the_run` at `drift` and `an_erasure_ends_the_run` at `cancel`, as in `../module-run-held`. The lifted search sets no `ERASURES` (`../module-run-held`'s sets one), so `an_erasure_ends_the_run` isn't reached there. Each of `../module-run-held`'s witnesses is reached at the sizes it is reached there. The new ones: each end at every size but `a_run_with_no_result_ends_in_its_failed_move` at `budget` (its one use makes no second call, so no run there passes its most calls); the lost asking move at every size with a crash; and a run a crash cut, which needs a start an earlier life journaled, at every size with a crash.

In the round at `788b82216`, the same searches with four threads gave the same states at every size, but at `late` the four-thread search said `a_late_outcome_is_journaled_refused` was not reached, which the one-thread search, the plants harness's control (one thread) and a shortest-run search (8 steps, 213 states) each reached. Three more four-thread searches at `late`, run at 17:05 UTC, reached it each time. So a witness a multi-threaded search says it did not reach is read here only from a one-thread search.

## Each rule taken out

`races`, one thread. 20 races, 0 not as required. Each is the shortest run to the first property its rule names. `../module-run-held`'s sixteen break the same property as there, each in two steps more (`Ask` and `Confirm` first), but `a_run_ends_once`, in one more (Ask, Cancel, EraseOwner: without that rule a cancel needs no running run, so the commit needn't be confirmed). The four new ones:

| Rule | Size | What fails | Steps | States searched | The run |
|---|---|---|---:|---:|---|
| `a_run_starts_after_its_asking_commit_is_confirmed` | `ask` | `nothing_is_sent_for_a_move_that_never_happened` | 4 | 42 | Ask, Start(0), Send(0), CrashLosingTheAsk |
| `the_done_move_takes_only_an_answer` | `default` | `the_done_move_only_from_an_answer` | 8 | 20 | Ask, Confirm, Start(0), Send(0), Answer(0, Failed), End(0), Finish(Result { ok: false }), Take |
| `a_result_that_says_the_run_failed_takes_the_failed_move` | `default` | `a_run_its_move_started_ends_in_one_of_its_moves` | 8 | 20 | the same eight steps; the record ends waiting, its journal `Taken(NoMove)` |
| `a_run_with_no_result_takes_the_failed_move` | `default` | the same | 12 | 29 | two calls each answered `More`, then Finish(Failed), Take |

## Plants

`python3 -I plants.py`: each plant one exact edit to a scratch copy, run by `../plant-round-2/plants.py` (main's), one thread, each failing property searched again for its shortest run. The plants were written by this model's author, so this is not an independent round. Four of them make the same change as a race (each says which: the three new ones, and `unknown-while-its-own-life-may-hear`, carried from `../module-run-held`), so they show again what the race shows; the other eight are evidence of their own.

| Plant | Size | Caught by (shortest steps) |
|---|---|---|
| `control`, `control-default`, `control-ask`, `control-crash`, `control-drift`, `control-cancel`, `control-removal`, `control-budget`, `control-late` | each named | hold: 2,187, 29, 137, 356, 203, 623, 310, 73 and 705 states |
| `control-bounds-lifted` | `everything` CRASHES=2 MOST_CALLS=3 USES=2 | holds, 16,056 states |
| `a-run-starts-on-an-unconfirmed-commit` | `ask` | `no_request_went_without_its_start` (4), `nothing_is_sent_for_a_move_that_never_happened` (4), `nothing_is_sent_before_its_asking_commit_is_confirmed` (3) |
| `a-crash-loses-a-confirmed-ask` | `ask` | `no_request_went_without_its_start` (5), `nothing_is_sent_for_a_move_that_never_happened` (5) |
| `a-result-that-says-the-run-failed-moves-nothing` (`work/module-calls`'s `ModuleEnded::Answered(None) => None`) | `default` | `a_run_its_move_started_ends_in_one_of_its_moves` (8) |
| `a-run-with-no-result-takes-the-done-move` | `default` | `the_done_move_only_from_an_answer` (12) |
| `a-late-failure-still-moves` | `late` | `a_late_outcome_moved_nothing` (8) |
| `a-failure-taken-before-the-run-ended` | `cancel` | `a_result_is_taken_only_after_the_final_outcome` (6), `the_done_move_only_from_an_answer` (7), `the_failed_move_only_from_a_run_that_failed` (6) |
| `a-second-take-with-its-guard-gone` (at `830e8c04f`) | `default` | `a_run_takes_at_most_one_move` (9) |
| `unknown-while-its-own-life-may-hear` | `crash` | `an_unknown_end_is_for_an_earlier_lifes_start` (4) |
| `the-same-life-sends-a-start-twice` | `crash` | `each_start_is_sent_at_most_once` (5), `a_destination_gets_one_request_per_place` (5) |
| `most-calls-off-by-one` | `default` | `a_run_keeps_to_its_most_calls` (11) |
| `cancel-journals-no-outcome` | `cancel` | `every_run_ends_in_what_the_journal_says` (3), `a_run_its_move_started_ends_in_one_of_its_moves` (3) |
| `a-reply-is-dropped-by-the-runner` | `default` | `every_run_ends_in_what_the_journal_says` (6), `a_run_its_move_started_ends_in_one_of_its_moves` (6) |

Twelve plants, twelve caught. The five carried from `../module-run-held` are caught by the properties that catch them there. `a_run_takes_at_most_one_move` is kept true by two things, the handler taking an end once and a second take finding the record out of the status that asked; no rule takes out the first, and with only the second's rule taken out (`the_spec_takes_a_result_by_its_guard`) the first still keeps it, so it is the one property only a plant shows can fail. That plant's first form, at `325ccd680`, took the once-check out whole, so a take could come again without end, and its search stopped at the harness's 20-minute limit with no result; its second form allows two takes, and is the row above.
