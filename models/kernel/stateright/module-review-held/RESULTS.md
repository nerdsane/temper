# Results of the module-review-held model

> The first `module-review`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `module-review` or `../module-review`, it means that copy as it stood at main `12d937200`.

Run on workspace `temper-v2-4`, 10 November 2026, at commit `869359a25`, whose `src/` is this folder's: each size with 4 threads, `races` and every plant on one thread, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins the default size's and `new-verifier-refuses`'s words and state counts, and the race count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 746,296 | 3,271,054 | 22 | 4.9 | 12 hold | `a_readmission_refuses_for_the_new_verifiers_steps`: the new verifier's steps agree with the old here |
| `--size=one` | 7,228 | 23,658 | 14 | 0.0 | 12 hold | `a_fixed_bundle_is_admitted_after_a_rejection`, `a_bundle_rejected_once_is_admitted_unchanged_by_a_later_proposal`: one proposal; and `a_readmission_refuses_for_the_new_verifiers_steps` |
| `--size=two-reviewers` | 677,272 | 2,276,882 | 22 | 3.9 | 12 hold | the two after a crash: no crash; and `a_readmission_refuses_for_the_new_verifiers_steps` |
| `--size=three` | 48,022 | 185,852 | 23 | 0.3 | 12 hold | the six `../module-review` lists there, and `a_readmission_refuses_for_the_new_verifiers_steps` |
| `--size=new-verifier-refuses` | 746,296 | 3,271,054 | 22 | 4.1 | 12 hold | `a_readmission_under_another_reviewer_keeps_the_stored_review`: a re-admission there refuses by the new verifier's steps, so none keeps the stored review admitted |
| `--size=one --set CRASHES=2 --set REVIEWER_CHANGES=2` | 42,986 | | | | 12 hold | the three of `one` |

Each size is `../module-review`'s with the reviewer able to go once, which doubles each count (`three` had 24,011, `one` 3,614). `a_bundle_is_refused_unreachable_with_the_reviewer_gone` is reached at every size. The last row is the round's `control-bounds-lifted`, run by `plants.py` on one thread, which prints only its states.

## Each rule taken out

Each is the shortest run, one thread, by `races`. The first nine are `../module-review`'s, at the same size; their counts moved with the new step.

| Rule taken out | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `admission_waits_for_every_modules_answer` | `default` | `an_admitted_bundle_has_a_pass_on_each_module` | 3 | 110 |
| `a_rejection_is_final_for_its_proposal` | `default` | `no_proposal_the_reviewer_rejected_is_admitted` | 9 | 12,554 |
| `no_approval_passes_a_rejection` | `default` | `no_proposal_the_reviewer_rejected_is_admitted` | 8 | 4,979 |
| `a_rejection_refuses_with_its_reasons` | `default` | `a_rejection_goes_back_with_its_reasons` | 7 | 2,608 |
| `no_reviewer_refuses_with_a_typed_reason` | `default` | `a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason` | 5 | 542 |
| `a_pass_never_admits_what_a_step_refused` | `default` | `no_bundle_a_deterministic_step_refused_is_admitted` | 7 | 3,968 |
| `replay_and_readmission_read_the_stored_answers` | `default` | `a_replay_comes_to_the_verdict_first_reached` | 7 | 2,574 |
| `a_stored_answer_stands_whatever_reviewer_is_configured` | `default` | `a_replay_comes_to_the_verdict_first_reached` | 7 | 2,542 |
| `a_start_with_no_end_ends_unknown` | `default` | `an_admission_ends_under_the_holder_that_began_it` | 6 | 1,083 |
| `an_ask_ends_at_its_deadline` (R-1) | `default` | `at_rest_every_proposal_has_ended` | 5 | 770 |
| `a_readmission_runs_the_new_verifiers_steps` (R-2) | `new-verifier-refuses` | `a_readmission_refuses_what_the_new_verifiers_steps_refuse` | 9 | 10,861 |
| `only_a_later_holder_ends_a_start_unknown` (R-3) | `default` | `a_proposal_ends_unknown_only_once_its_holder_changed` | 3 | 110 |

`races`: 12 races, 0 races not as required.

## The second plant round's plants, on this model

Every plant of `../plant-round-2/plants/module-review.py`, run by `plants.py` with the round's harness (from `work/plant-round-2` at `d566795cf`, sha256 `8052a14f`). A number is the length of the shortest run that breaks that property, from the harness's `--stop` search. Three plants edit text this model changed, and `plants.py` says so beside each: the line that ends a start unknown, and re-admission's verdict, which names its verifier here. The round's `+proposed` rows and its size edit are this model's own now, so they are not plants here.

| Plant | Size | On `../module-review` (the round) | Here |
|---|---|---|---|
| `control` | `default` | holds, 373,148 | holds, 746,296 |
| `control-one` | `one` | holds, 3,614 | holds, 7,228 |
| `control-two-reviewers` | `two-reviewers` | holds, 338,636 | holds, 677,272 |
| `control-three` | `three` | holds, 24,011 | holds, 48,022 |
| `control-bounds-lifted` | `one` CRASHES=2 REVIEWER_CHANGES=2 | holds, 21,493 | holds, 42,986 |
| `control-new-verifier-refuses` | the round's size edit; here `new-verifier-refuses` | holds, 373,148 | holds, 746,296 |
| `a-silence-reads-as-a-pass` | `default` | caught (7, 7) | `an_admitted_bundle_has_a_pass_on_each_module` (7), `a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason` (7) |
| `a-silence-goes-unsaid-beside-a-rejection` | `default` | caught (7) | `a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason` (7) |
| `approval-passes-a-refusal-for-no-reviewer` | `default` | caught (6) | `an_admitted_bundle_has_a_pass_on_each_module` (6) |
| `approval-passes-a-refusal-a-step-made` | `default` | caught (8) | `no_bundle_a_deterministic_step_refused_is_admitted` (8) |
| `end-waits-only-for-asks-in-flight` | `default` | caught (3) | `an_admitted_bundle_has_a_pass_on_each_module` (3), and three more (4 to 5) |
| `a-rejection-is-final-only-under-its-reviewer-version` | `default` | caught (10) | `no_proposal_the_reviewer_rejected_is_admitted` (10) |
| `a-crash-forgets-the-start` | `default` | caught (11) | `no_proposal_the_reviewer_rejected_is_admitted` (11) |
| `replay-asks-again-after-a-silence` | `default` | caught (8) | `replay_and_readmission_ask_the_reviewer_nothing` (8), `a_replay_comes_to_the_verdict_first_reached` (8) |
| `the-deadline-never-fires` (R-1) | `default` | **not caught** | `at_rest_every_proposal_has_ended` (5) |
| `ends-unknown-while-its-holder-runs` (R-3) | `default` | **not caught** | `a_proposal_ends_unknown_only_once_its_holder_changed` (3) |
| `readmission-keeps-the-old-verdict-new-verifier-refuses` (R-2) | the round's size edit; here `new-verifier-refuses` | **not caught** | `a_readmission_refuses_what_the_new_verifiers_steps_refuse` (9) |
| `readmission-keeps-the-old-verdict` | `default` | **not caught** | not caught, 746,296 states: explained below |

The three new catches, each a shortest run:

- `the-deadline-never-fires`: propose bundle 0 with reviewer 0 configured, begin, ask module 0, ask module 1, the reviewer goes. Nothing can answer either ask, so nothing is left for the kernel to do and the proposal never ends.
- `ends-unknown-while-its-holder-runs`: propose, begin, journal the start unknown under the holder that began it. A bundle with nothing wrong is refused.
- `readmission-keeps-the-old-verdict-new-verifier-refuses`: bundle 0 proposed, both modules asked and passed, admitted under verifier 0, a new verifier, and the re-admission keeps the first verdict: admitted, though the new verifier's steps refuse it.

`readmission-keeps-the-old-verdict` at `default` is explained, and is right to hold there: at `default` both verifiers' steps pass bundle 0 and refuse bundle 1, so a re-admission's verdict under the new verifier is the first verdict, and keeping it changes nothing. The same plant at `new-verifier-refuses`, the row above it, is caught, and `checks/79-models-of-the-rest` runs that size, so the checks catch it.

## Not run

`races` at any size but each rule's own; any plant at `new-verifier-refuses` but the two above; plants aimed at what this model adds, by an agent that didn't write it (the round's were written for `../module-review`); a reviewer that comes back; and anything against code, since nothing on `main` runs module review.

## Plant round 3 (an independent round)

Six plants by an agent that wrote none of this model (`plants-round-3.py`, `RESULTS-round-3.md`; two more were the author's in effect), at every size above, on workspace-temper-v2-5. Two caught. Four findings, each with a proposed property that holds on this model at every size and fails on its plant:

- **MR-R3-1.** A silence asked again until the reviewer answers holds a proposal for good once the reviewer has gone, and the model is never at rest, so `at_rest_every_proposal_has_ended` can't see it (S-VERIFY-08, S-VERIFY-01). Proposed: `a_fully_heard_admission_can_end`, read through `next_state` (6 steps on the plant).
- **MR-R3-2.** A later holder can journal unknown a proposal it never began, refusing it with no admission run; R-3's property reads only a start (S-VERIFY-01). Proposed: `a_proposal_ends_unknown_only_from_a_start` (3 steps).
- **MR-R3-3.** `an_admission_ends_under_the_holder_that_began_it` reads the run's own word for its holder, so a run that takes the new holder's epoch at a crash ends under it unseen (S-VERIFY-01, S-WORK-07). Proposed: the same property, also read from the journaled start (6 steps).
- **MR-R3-4.** Nothing reads which reviewer version an answer is stored under; one stored under the version configured when it was heard passes (S-VERIFY-08, decision 157's reading). Proposed: `each_answer_is_stored_under_the_version_it_was_asked_of` (5 steps).

## Plant round 3's misses, closed (models-round4, 10 November)

The four properties the third round's misses asked for are in the model now (README, "From the third plant round"): `a_fully_heard_admission_can_end`, `a_proposal_ends_unknown_only_from_a_start`, `each_answer_is_stored_under_the_version_it_was_asked_of`, and `an_admission_ends_under_the_holder_that_began_it` read from the journaled start too. Runs on workspace-temper-v2-10 through `run/ws-run` (a run slot), at the sources of `work/models-round4` da94b5b1e:

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 746,296 | 15 hold | `a_readmission_refuses_for_the_new_verifiers_steps` |
| `one` | 7,228 | 15 hold | the same three as before |
| `two-reviewers` | 677,272 | 15 hold | the same three as before |
| `three` | 48,022 | 15 hold | the same seven as before |
| `new-verifier-refuses` | 746,296 | 15 hold | `a_readmission_under_another_reviewer_keeps_the_stored_review` |
| `one --set CRASHES=2 --set REVIEWER_CHANGES=2` (the own plants' `control-bounds-lifted`) | 42,986 | 15 hold | as before |

The counts are those before: the ghosts add no state. `races`: 12 races, each as required.

Plant round 3's six plants (and the two it dropped as the author's), rerun by its own harness: each caught where it was, and its four misses now caught at every size where they can act: `a-silence-is-asked-again-until-answered` by `a_fully_heard_admission_can_end` in 6 at all five sizes; `a-later-holder-ends-an-unbegun-proposal-unknown` by `a_proposal_ends_unknown_only_from_a_start` in 3, and `a-crash-hands-the-running-admission-to-the-new-holder` by `an_admission_ends_under_the_holder_that_began_it` in 6, each at `default`, `one` and `new-verifier-refuses` (`two-reviewers` and `three` have no crash); `an-answer-is-stored-under-the-version-configured-when-heard` by `each_answer_is_stored_under_the_version_it_was_asked_of` in 5 at all but `three`, where the reviewer never changes. This model's own 18 plants (`plants.py`), rerun: each as the table above records, `readmission-keeps-the-old-verdict` still not caught, as explained.

Plant round 4 then added two more properties, `an_admission_hears_each_module_itself` and `an_ask_in_flight_ends_with_what_it_heard` (`RESULTS-round-4.md`). With them in, at `work/models-round4` d4b16c9ef, 17 properties hold at all five sizes with the counts above (the ask ghost keeps only the asks of runs still going, so it adds no state), the same witnesses are unreached, and 12 races are as required.
