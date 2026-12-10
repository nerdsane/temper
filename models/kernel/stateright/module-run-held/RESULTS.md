# Results of module-run-held

> The first `module-run`, which this copy began beside, was retired on 13 November (decision 204 (b)): its Send never checked for an ended run or a removed destination, so a call could leave after the end. Where this file names `module-run` or `../module-run`, it means that copy as it stood at main `12d937200`.

Every run below ran on workspace-temper-v2-4 through `ws-run`, on 10 November 2026: the searches and races at 08:10 UTC and the plants from 08:11 to 08:32 UTC, all at commit `d53ee2f4f`. The one plant rerun after its fix ran at 08:35 UTC, at `5cba01bdb`. This model's source is the same at each, and later commits change only `README.md`, this file and `plants.py`. Each run had an address-space cap (`ulimit -v 12000000`) on a machine other work was sharing, so the seconds are only a guide. Every search ran to its end, apart from the first form of `a-reply-is-dropped-by-the-runner-answered-again-as-in-module-run`, which stopped at the 20-minute limit, no result: with only the guard of the answer-once step taken out, its count of answers grew with no bound. Its second form takes the whole step out. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. Its rows for `checks/models-of-the-rest/results.txt` would pin each word and state count of the eight sizes and the races, and that file is a check's own, so they wait for Sesh's words on branch `work/models-held-d-pins` (`run/LANDING.md` rule 7).

## With no plant, at `../module-run`'s sizes

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 27 | 27 | 11 | 0.0 | 16 hold | `a_replay_is_handed_back_its_reply`, `a_start_with_no_end_is_journaled_unknown`, `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, `a_call_journaled_before_a_removal_is_refused_at_its_send`, `a_call_journaled_before_the_run_ended_stays_unsent` |
| `--size=crash` | 348 | 520 | 13 | 0.0 | 16 hold | `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, and the two new ones |
| `--size=drift` | 198 | 266 | 12 | 0.0 | 16 hold | `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, and the two new ones |
| `--size=budget` | 68 | 90 | 10 | 0.0 | 16 hold | `a_run_pages_through_two_calls`, `a_run_past_its_most_calls_ends_failed`, `a_request_that_differs_ends_the_run`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, and the two new ones |
| `--size=cancel` | 618 | 904 | 12 | 0.0 | 16 hold | `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_late_outcome_is_journaled_refused`, `a_call_journaled_before_a_removal_is_refused_at_its_send` |
| `--size=removal` | 300 | 507 | 13 | 0.0 | 16 hold | `a_request_that_differs_ends_the_run`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, `a_late_outcome_is_journaled_refused`, `a_call_journaled_before_the_run_ended_stays_unsent` |
| `--size=late` | 697 | 940 | 13 | 0.0 | 16 hold | `a_request_that_differs_ends_the_run`, `a_claim_refused_reaches_the_module`, `a_cancel_leaves_a_call_already_sent`, `an_erasure_ends_the_run`, and the two new ones |
| `--size=everything` | 2,171 | 4,179 | 12 | 0.0 | 16 hold | `a_run_pages_through_two_calls`, `a_run_past_its_most_calls_ends_failed`, `a_request_that_differs_ends_the_run`, `an_erasure_ends_the_run` |
| `--size=everything --set CRASHES=2 --set MOST_CALLS=3 --set USES=2 --set ERASURES=1` | 26,288 | | | | 16 hold | `a_request_that_differs_ends_the_run` |

The last is the round's control with its bounds lifted, run by the plants harness, one thread. At every size, `../module-run`'s witnesses are reached exactly where they are reached there. The two new ones are reached at the one size each needs: `a_call_journaled_before_a_removal_is_refused_at_its_send` at `removal` and `everything`, and `a_call_journaled_before_the_run_ended_stays_unsent` at `cancel` and `everything`. So every witness is reached at some size. Each size has more states than in `../module-run` (27, 320, 180, 64, 582, 263, 655 and 1,964 there; the lifted control 23,604) for `State::answered`, which counts the destination's answers.

## Each rule taken out

`races`, one thread. 16 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `a_journaled_reply_is_handed_back` | `crash` | `each_start_is_sent_at_most_once` | 4 | 51 |
| `a_request_that_differs_sends_nothing` | `drift` | `a_run_asks_what_its_journal_says` | 6 | 59 |
| `only_the_life_that_journaled_a_start_sends_it` | `crash` | `each_start_is_sent_at_most_once` | 3 | 27 |
| `journaled_before_it_is_sent` | `default` | `no_request_went_without_its_start` | 1 | 8 |
| `most_calls_at_run_time` | `default` | `a_run_keeps_to_its_most_calls` | 9 | 24 |
| `a_claim_per_call` | `budget` | `each_call_holds_a_claim_of_its_own` | 1 | 3 |
| `a_refused_claim_starts_nothing` | `budget` | the same | 1 | 6 |
| `nothing_starts_after_a_run_ended` | `cancel` | `no_call_starts_after_its_run_ended` | 2 | 46 |
| `a_run_ends_once` | `cancel` | `a_run_has_one_final_outcome` | 2 | 37 |
| `egress_checks_each_call_under_the_adopted_bundle` | `removal` | `nothing_goes_to_a_removed_destination` | 1 | 9 |
| `the_spec_takes_a_result_by_its_guard` | `late` | `a_late_outcome_moved_nothing` | 6 | 205 |
| `a_late_outcome_is_journaled` | `late` | `every_run_ends_in_what_the_journal_says` | 5 | 130 |
| `unknown_only_when_the_kernel_cannot_yet_tell` (new) | `crash` | `an_unknown_end_is_for_an_earlier_lifes_start` | 2 | 13 |
| `a_result_is_taken_after_its_final_outcome` (new) | `cancel` | `a_result_is_taken_only_after_the_final_outcome` | 4 | 110 |
| `nothing_is_sent_once_the_run_ended` (new) | `cancel` | `nothing_is_sent_once_its_run_ended` | 3 | 57 |
| `egress_checks_each_send_under_the_adopted_bundle` (new) | `removal` | `nothing_is_sent_to_a_removed_destination` | 3 | 36 |

The author's twelve take the same steps as in `../module-run`.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/module-run.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), one thread, each failing property searched again for its shortest run. Two plants had to be rewritten for this model's text, since each round guard they edit is a rule here: `unknown-while-its-own-life-may-hear` and `take-before-the-final-outcome-commits`. Each makes the round's change to the new text. The round's `+probe` rows aren't run: each probe is one of this model's properties now. Its no-plant probes are the controls at `cancel` and `removal`, and its answered-once rows are the plain plants, since that step is this model's. Three runs take what this model changed back out, as `../module-run` has it (`-as-in-module-run`), and two plants are new, on the new guards.

| Plant | Size | Caught by (shortest steps) | In `../module-run` |
|---|---|---|---|
| `control`, `control-default`, `control-crash`, `control-drift`, `control-cancel`, `control-removal`, `control-budget`, `control-late` | each named | hold: 2,171, 27, 348, 198, 618, 300, 68 and 697 states | hold |
| `control-bounds-lifted` | `everything` CRASHES=2 MOST_CALLS=3 USES=2 ERASURES=1 | holds, 26,288 states | holds |
| `unknown-while-its-own-life-may-hear` (MR-1) | `crash` | `an_unknown_end_is_for_an_earlier_lifes_start` (2) | NOT CAUGHT |
| `the-same-life-sends-a-start-twice` | `crash` | `each_start_is_sent_at_most_once` (3), `a_destination_gets_one_request_per_place` (3) | the same |
| `most-calls-off-by-one` | `default` | `a_run_keeps_to_its_most_calls` (9) | the same |
| `any-claim-lets-a-call-start` | `budget` | `each_call_holds_a_claim_of_its_own` (6) | the same |
| `drift-checked-only-where-no-end-is` | `drift` | `a_run_asks_what_its_journal_says` (6) | the same |
| `drift-ends-the-run-and-sends-the-new-request` | `drift` | `no_request_went_without_its_start` (6), `each_start_is_sent_at_most_once` (3), `a_destination_gets_one_request_per_place` (4), `a_request_sent_is_what_its_start_holds` (3), `nothing_is_sent_once_its_run_ended` (3) | the first four |
| `cancel-journals-no-outcome` | `cancel` | `every_run_ends_in_what_the_journal_says` (1) | the same |
| `a-removed-destinations-refusal-is-dropped` | `removal` | `every_run_ends_in_what_the_journal_says` (1) | the same |
| `a-reply-is-dropped-by-the-runner` (MR-5) | `default` | `every_run_ends_in_what_the_journal_says` (4) | NOT CAUGHT |
| `a-reply-is-dropped-by-the-runner-crash` | `crash` | `every_run_ends_in_what_the_journal_says` (4) | (the round's answered-once row, 4) |
| `take-before-the-final-outcome-commits` (MR-2) | `cancel` | `a_result_is_taken_only_after_the_final_outcome` (4) | NOT CAUGHT |
| `late-guard-read-at-the-runs-end` | `late` | `a_late_outcome_moved_nothing` (6) | the same |
| `sends-after-the-run-ended-as-in-module-run` (MR-3) | `cancel` | `nothing_is_sent_once_its_run_ended` (3) | fails there with no plant (the round's probe, 3) |
| `sends-to-a-removed-destination-as-in-module-run` (MR-4) | `removal` | `nothing_is_sent_to_a_removed_destination` (3) | fails there with no plant (the round's probe, 3) |
| `a-reply-is-dropped-by-the-runner-answered-again-as-in-module-run` | `default` | NOT CAUGHT, as there (21 states): with the destination answering again, a second answer makes good the dropped reply, so this model's step is what `a-reply-is-dropped-by-the-runner`'s catch rests on | NOT CAUGHT (21 states) |
| `only-a-cancel-stops-a-send` (new) | `cancel` | `nothing_is_sent_once_its_run_ended` (3) | (no such rule there) |
| `the-egress-journals-refused-and-sends-anyway` (new) | `removal` | `nothing_is_sent_to_a_removed_destination` (3) | (no such rule there) |

So every plant of the round is caught by a property, with a run, and each finding's change is shown to be what its property needs.

The shortest runs, in this model's steps:

- MR-1, `unknown-while-its-own-life-may-hear`: `Start(0)`, `UnknownEnd(0)`. The life that journaled the start, and may still hear its answer, journals it unknown.
- MR-2, `take-before-the-final-outcome-commits`: `Start(0)`, `Crash`, `UnknownEnd(0)`, `Take`. The spec takes the result, which `next_of` says would finish, and the journal holds no `Ended` before the `Taken`. A cancel could still end the run failed after it.
- MR-3, `sends-after-the-run-ended-as-in-module-run`: `Start(0)`, `Cancel`, `Send(0)`. In `only-a-cancel-stops-a-send` the same comes with `EraseOwner` in place of `Cancel`.
- MR-4, `sends-to-a-removed-destination-as-in-module-run`: `Start(0)`, `RemoveDestination`, `Send(0)`. `the-egress-journals-refused-and-sends-anyway` takes the same three steps, with the refusal journaled and the request still received: the ghost reads what reached the destination, not the branch.
- MR-5, `a-reply-is-dropped-by-the-runner`: `Start(0)`, `Send(0)`, `Answer(0, Last)`, `End(0)`. The runner takes the last reply and journals nothing, the destination answers no more, and with nothing left to do the run has a start, no end and no final outcome.

## MR-3 and MR-4: the code, and a question for Sesh

Neither has a path on `main` (`428bc748d`). A calling module is refused at admission: `crates/temper-admission/src/modules.rs:405`, `Interface::of`, "a calling module has no generated egress function yet". No move retries, cancels or fails pending work (S-WORK-17). A second version over a deployed one is refused at the route: `crates/temper-api/src/lib.rs:2128-2131`, `new_version_not_checked_yet`. So no destination is ever removed while a call is pending.

MR-4 is latent beyond calling modules. Each node builds its egress once, from the destinations its app's bundle declared when the node started (`crates/temper-serve/src/bin/temper-serve.rs:1182-1201`, `crates/temper-sim/src/node_work.rs:193`), and nothing builds it again on a deploy. Once a second deploy is allowed, a removed destination stays reachable until the node restarts. `docs/NOT-WIRED.md` has a row for it now, naming evolution-check and deploy-one-node.

MR-4 needs no question: S-EVOLVE-10 says "the egress adapter deciding each of its calls under the policy its node has adopted (S-DOOR-10), a removed destination answering refused". MR-3 needs one, and the round left it for Sesh. In one sentence: may a calling module's call that is journaled but not yet sent leave after a cancel or the owner's erasure has committed the run's end? Recommended answer: no. The egress adapter refuses a send once the run's final outcome is journaled, the holder dropping the instance at that commit, so only a call already on the wire ends unknown, as S-WORK-17 says ("drops its instance"; "an outside call already sent ends unknown"). For an erasure it matters more, since the request is sealed under the erased owner's key (S-MODULE-11, S-LOG-08). This model takes that reading.

## Not run

`races` at any size but each rule's own. Any plant at the lifted bounds. A destination that loses an answer with no crash, which would need S-WORK-07's resend or the status query as a step. This model's additions were written by the agent that reran the round's plants on it, so its own rules and properties have had no independent plant round.
