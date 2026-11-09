# Red

A deploy on one node (S-VERIFY-02, S-EVOLVE-03), on the real machine through the simulator. Each scenario ran at the commit below, where the app's control actor is not built: `temper_kernel::control::run` refuses every request, `pointer_moves` finds nothing, and no move reads a pointer. Each failed on an assertion, on five seeds of five, through `ws-run`, so the simulator's record of them is in that workspace's clone.

scenario=moves_run_under_the_hash_their_position_named seed=1 commit=4569862aece864459c2e0e56cf3f621744183757 assertion=transition 72: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=refused_admission_leaves_every_app_as_it_was seed=1 commit=4569862aece864459c2e0e56cf3f621744183757 assertion=transition 108: a proposal of bundle-never-admitted was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=crashed_admission_ends_refused_and_unknown seed=1 commit=4569862aece864459c2e0e56cf3f621744183757 assertion=transition 145: the pointer was asked for, and it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=the_old_hash_serves_through_admission_and_the_flip seed=1 commit=4569862aece864459c2e0e56cf3f621744183757 assertion=transition 128: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=a_deploy_survives_a_restart seed=1 commit=4569862aece864459c2e0e56cf3f621744183757 assertion=transition 72: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=a_deploy_is_one_small_move seed=1 commit=4569862aece864459c2e0e56cf3f621744183757 assertion=transition 100: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=a_second_proposal_on_one_base_is_a_conflict seed=1 commit=4569862aece864459c2e0e56cf3f621744183757 assertion=transition 72: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=a_deploy_answers_after_moves_already_sent seed=1 commit=4569862aece864459c2e0e56cf3f621744183757 assertion=transition 156: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=converted_records_move_by_their_own_commits seed=1 commit=4569862aece864459c2e0e56cf3f621744183757 assertion=transition 100: a proposal of bundle-converting was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }

The lines above can no longer count. Merging main after them added another unit's scenarios to `crates/temper-scenarios/src/main.rs`, and the ledger reads any change to that file between a red and its green as the scenario having changed. So the same nine ran again at the merged commit below, with the same files and the same bodies, and each failed on the same assertion.

scenario=moves_run_under_the_hash_their_position_named seed=1 commit=bec82fa3a2810fac76a8190883696a05edef23e5 assertion=transition 72: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=refused_admission_leaves_every_app_as_it_was seed=1 commit=bec82fa3a2810fac76a8190883696a05edef23e5 assertion=transition 108: a proposal of bundle-never-admitted was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=crashed_admission_ends_refused_and_unknown seed=1 commit=bec82fa3a2810fac76a8190883696a05edef23e5 assertion=transition 145: the pointer was asked for, and it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=the_old_hash_serves_through_admission_and_the_flip seed=1 commit=bec82fa3a2810fac76a8190883696a05edef23e5 assertion=transition 128: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=a_deploy_survives_a_restart seed=1 commit=bec82fa3a2810fac76a8190883696a05edef23e5 assertion=transition 72: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=a_deploy_is_one_small_move seed=1 commit=bec82fa3a2810fac76a8190883696a05edef23e5 assertion=transition 100: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=a_second_proposal_on_one_base_is_a_conflict seed=1 commit=bec82fa3a2810fac76a8190883696a05edef23e5 assertion=transition 72: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=a_deploy_answers_after_moves_already_sent seed=1 commit=bec82fa3a2810fac76a8190883696a05edef23e5 assertion=transition 156: a proposal of bundle-second was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }
scenario=converted_records_move_by_their_own_commits seed=1 commit=bec82fa3a2810fac76a8190883696a05edef23e5 assertion=transition 100: a proposal of bundle-converting was not journaled: it answered Refused { reason: CouldNotRun { why: "an app's control actor is not built yet" } }

These lines hold only while `main.rs` stays as it is at that commit up to the first green commit. So the builder commits green on top of this commit before merging main, or takes a new red if a merge reaches that file first.

These say less than each scenario holds. The body refuses everything, so eight of the nine stop at their first proposal, and the ninth at its first read of the pointer after a crash. No assertion past those has run, so a builder may find a script wrong and can say so.

## What the scenarios need of the machine

- `MachineFrom<T>` is one machine for every actor. It tells a control actor from the others by the name the runtime holds it under, `t<tenant>-a<app>-control`, which reaches it through `runs_in`.
- `MoveTable::table_of` gives the table of a bundle by its hash. A hash it does not know is a bundle whose modules are not compiled on this host.
- Before any deploy an app serves `MoveTable::serving()`. A proposal is a row of the control log, so no deploy is ever at position 0, and a move under control position 0 ran under that first hash.
- A deploy's commit and its answer are two replies: `Committed`, then `Answered` to an `AnswerOf`. The barrier answers it, and a handler can't wait inside its own transaction.
- Admission's outside work is not simulated. Its answer reaches the control actor as `EndAdmission`, with the text of a verdict record made beforehand (S-VERIFY-02's default).

## What these do not cover yet

- S-VERIFY-02, "a move that applies a message runs at or after the position its sender ran under", and its plant's variant. Nothing delivers a message yet (S-WORK-05), and on one node every actor adopts at one swap, so a delayed adoption needs a second node.
- S-EVOLVE-03's variant of a partitioned node, and the barrier beyond one node, which wait on Sesh's answer (S-CLUSTER-01).
- S-EVOLVE-03, "taken only from the callers S-EVOLVE-01 lists". S-EVOLVE-01 was not on this unit's reading list, so `a_second_proposal_on_one_base_is_a_conflict` holds only that an anonymous caller is refused and a person is not.
- S-EVOLVE-03's Quarantine. Only a converter that changes a record runs here (S-EVOLVE-15).
- A background pass giving way to other moves. `converted_records_move_by_their_own_commits` holds only that it reaches a record no one asks for.
