# Results of the module-review model

Run on workspace `temper-v2-5` (16 threads, load average about 85 from other work, so the seconds are only a guide), 9 November 2026 between 18:45 and 18:54 UTC: the default and `one` sizes, `races` and each `--stop` below at commit `b5c1eb3c1`, and `two-reviewers` and `three` at `b0f42ad6a`, which changed only the sizes. Every search below ran to its end. `checks/79-models-of-the-rest` pins the default size's words and state count, and the race count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 373,148 | 1,611,110 | 21 | 5.2 | 10 hold | none |
| `--size=one` | 3,614 | 10,951 | 13 | 0.1 | 10 hold | `a_fixed_bundle_is_admitted_after_a_rejection`, `a_bundle_rejected_once_is_admitted_unchanged_by_a_later_proposal`: one proposal |
| `--size=two-reviewers` | 338,636 | 1,060,344 | 21 | 3.7 | 10 hold | the two after a crash: no crash |
| `--size=three` | 24,011 | 87,781 | 22 | 0.3 | 10 hold | six, each needing a crash, no reviewer at the start, a new reviewer or a new verifier, none of which it has |

An earlier `three`, of three proposals with a crash and two new reviewers, had reached 33,012,267 states at its 400 s limit and stopped with no result. That size was taken out.

## Each rule taken out

Each is the shortest run, one thread, at the default size: by `races`, then by `--stop` for each other property its rule breaks. The README says what each rule is.

| Rule taken out | What fails | Steps | States searched | The run |
|---|---|---:|---:|---|
| `admission_waits_for_every_modules_answer` | `an_admitted_bundle_has_a_pass_on_each_module` | 3 | 76 | Propose, begin, end: admitted with nothing asked |
| `a_rejection_is_final_for_its_proposal` | `no_proposal_the_reviewer_rejected_is_admitted` | 9 | 8,126 | Module 1 rejected, asked again, passed, admitted |
| `no_approval_passes_a_rejection` | `no_proposal_the_reviewer_rejected_is_admitted` | 8 | 3,226 | Module 0 asked with no reviewer, module 1 rejected, refused, approved |
| | `an_admitted_bundle_has_a_pass_on_each_module` | 6 | 857 | |
| `a_rejection_refuses_with_its_reasons` | `a_rejection_goes_back_with_its_reasons` | 7 | 1,727 | Module 0 asked with no reviewer, one configured, module 1 rejected: the refusal says only that none was configured |
| `no_reviewer_refuses_with_a_typed_reason` | `a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason` | 5 | 382 | No reviewer configured, both modules asked, admitted |
| | `an_admitted_bundle_has_a_pass_on_each_module` | 5 | 382 | The same run |
| `a_pass_never_admits_what_a_step_refused` | `no_bundle_a_deterministic_step_refused_is_admitted` | 7 | 2,575 | The refused bundle, both modules passed, admitted |
| `replay_and_readmission_read_the_stored_answers` | `a_replay_comes_to_the_verdict_first_reached` | 7 | 1,711 | Refused with no reviewer, one configured, the replay asks it and hears passes |
| | `a_readmission_refuses_only_for_the_new_verifier` | 9 | 7,791 | Admitted on two passes, a new verifier, the re-admission asks and hears a rejection |
| | `replay_and_readmission_ask_the_reviewer_nothing` | 6 | 858 | |
| `a_stored_answer_stands_whatever_reviewer_is_configured` | `a_replay_comes_to_the_verdict_first_reached` | 7 | 1,686 | As above, the stored answer passed over for the newly configured reviewer |
| | `a_readmission_refuses_only_for_the_new_verifier` | 10 | 13,610 | Admitted under version 0, version 1 configured, a new verifier, the re-admission asks version 1 and hears a rejection |
| | `replay_and_readmission_ask_the_reviewer_nothing` | 7 | 1,686 | |
| `a_start_with_no_end_ends_unknown` | `an_admission_ends_under_the_holder_that_began_it` | 6 | 728 | Both modules asked, the holder replaced, the old run's end lands |
| | `at_rest_every_proposal_has_ended` | 4 | 168 | Begun, the holder replaced, the old run's node dies: the proposal never ends |

`races`: 9 races, 0 races not as required.
