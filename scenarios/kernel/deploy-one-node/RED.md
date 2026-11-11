# Red

An app's control actor (S-VERIFY-02, S-EVOLVE-03), on the real machine through the simulator. The machine came first here, so each red was taken on a commit that takes the behaviour out of it, with `temper-v2 dst <names> --seed 1` through `ws-run`, and the commit after them restores the code exactly.

With every verdict admitting, a deploy committing whatever the pointer names and a start with no end staying running for good, each fails on what it is about. The last fails on 3 seeds of 40 there, since a seed's faults can keep its load from getting that far:

scenario=a_refused_admission_moves_no_pointer seed=1 commit=cd7ac90f3e61571cbc518f5faa74e86e261ab495 assertion=transition 164: a verdict that does not admit bundle-never-admitted ended its admission Admitted
scenario=a_deploy_on_an_old_base_is_a_conflict seed=1 commit=cd7ac90f3e61571cbc518f5faa74e86e261ab495 assertion=transition 254: t00000000000000000000000000000007-a00000000000000000000000000000001-control at position 7: the pointer moved to bundle-third from bundle-first, and it named bundle-second
scenario=a_start_with_no_end_ends_unknown seed=1 commit=cd7ac90f3e61571cbc518f5faa74e86e261ab495 assertion=transition 855: a proposal whose admission's holder died stands at Running, its end sent: true
scenario=the_pointer_moves_from_its_head_under_faults seed=17 commit=cd7ac90f3e61571cbc518f5faa74e86e261ab495 assertion=transition 259: t00000000000000000000000000000007-a00000000000000000000000000000001-control at position 5: the pointer moved to a bundle no verdict admits

With those judged again and every deploy in the log saying `Answered`, what a deploy may say with no node adopting it is what fails:

scenario=a_deploy_on_an_old_base_is_a_conflict seed=1 commit=b6fe40c7c803f5a74d69cdd2712855d3d678f556 assertion=transition 288: no node has adopted the deploy at position 6, and its answer was asked for: Answered { position: 6, bundle: "bundle-second" }
scenario=the_pointer_moves_from_its_head_under_faults seed=1 commit=b6fe40c7c803f5a74d69cdd2712855d3d678f556 assertion=transition 3290: no node has adopted the deploy at position 2, and its answer was asked for: Answered { position: 2, bundle: "bundle-second" }

## Following the pointer

A running node learns a new version through `ctx.board()` (Sesh, decision 101). A machine names a row of the board by its kind, and the host writes the key from the handle it minted for the move, so these scenarios changed with the machine: `deploying.rs` holds every other bundle with its table, a whole deploy waits for its answer, and what said `Waiting` of every deploy now waits for `Answered`. Each ran at a commit that takes one behaviour out, through `ws-run`, with `temper-v2 dst`, on the commit named. No file under `scenarios/` changes after these until the commit that restores the code.

With a row of the board written with no app in it, one app's move reads and writes another's:

scenario=one_apps_move_cant_reach_anothers_pointer seed=0 commit=547af3b7eb35c48ecda91c0b8636ac55b4cac1c3 assertion=transition 48: the row barrier: holds "t00000000000000000000000000000003-a00000000000000000000000000000001-wrote-first", which a move of another app wrote

With every actor going on under what it started with, every verdict admitting, a start with no end staying running for good, an admission ending again, a deploy committing whatever the pointer names, a key on a control actor answering any move, a control actor needing a bundle on its node, and a node adopting a deploy by asking every actor of the app, each fails on what it is about. `the_pointer_moves_from_its_head_under_faults` fails on 9 seeds of 40 there, since a seed's faults can keep its load from getting that far:

scenario=an_admission_ends_once_by_its_verdict seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 150: a verdict of a newer release ended an admission Admitted
scenario=a_key_on_the_control_actor_answers_only_its_move seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 130: a deploy under a proposal's key must be a conflict of its key, and answered Committed { position: 0 }
scenario=a_node_with_no_bundle_serves_only_the_control_actor seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 830: t00000000000000000000000000000007-a00000000000000000000000000000002-control was asked 10 times and never answered
scenario=a_refused_admission_moves_no_pointer seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 200: a verdict that does not admit bundle-never-admitted ended its admission Admitted
scenario=a_deploy_on_an_old_base_is_a_conflict seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 282: t00000000000000000000000000000007-a00000000000000000000000000000001-control at position 7: the pointer moved to bundle-third from bundle-first, and it named bundle-second
scenario=a_start_with_no_end_ends_unknown seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 926: a proposal whose admission's holder died stands at Running, its end sent: true
scenario=moves_run_under_the_hash_their_position_named seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 167: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-first ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=refused_admission_leaves_every_app_as_it_was seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 200: a verdict that does not admit bundle-never-admitted ended its admission Admitted
scenario=crashed_admission_ends_refused_and_unknown seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 396: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-kept ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=the_old_hash_serves_through_admission_and_the_flip seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 485: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-o0 ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=a_deploy_survives_a_restart seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 270: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-old ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=a_deploy_is_one_small_move seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 189: a deploy ran handlers on 2 of 2 orders and restored []
scenario=a_second_proposal_on_one_base_is_a_conflict seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 303: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-o0 ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=a_deploy_answers_after_moves_already_sent seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 608: t00000000000000000000000000000007-a00000000000000000000000000000001-o0 at position 7: it landed after the deploy at 2 was answered, under position 0
scenario=converted_records_move_by_their_own_commits seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 197: a read of t00000000000000000000000000000007-a00000000000000000000000000000001-moved must see its label as converted, and it reads {Name("created"): Time(Time(Int { negative: false, magnitude: [] })), Name("label"): Text(plain), Name("served_by"): Text(bundle-first), Name("status"): Sum { variant: Name("Open"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [] }))}
scenario=a_node_serves_a_bundle_it_was_not_started_with seed=1 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 726: t00000000000000000000000000000007-a00000000000000000000000000000003-control was asked 10 times and never answered
scenario=the_pointer_moves_from_its_head_under_faults seed=11 commit=bd876b76b2e9e3d787b66c79ca565c722d777670 assertion=transition 559: t00000000000000000000000000000007-a00000000000000000000000000000001-control at position 5: the pointer moved to a bundle no verdict admits

Main's merge changed `crates/temper-scenarios/src/heavy.rs`, and the scenarios' files took a type's edit and rustfmt, so all of them ran again at the commits below, on the same two behaviours taken out.

scenario=one_apps_move_cant_reach_anothers_pointer seed=0 commit=29a332346ce19b78526160d320d34458a615994e assertion=transition 48: the row barrier: holds "t00000000000000000000000000000003-a00000000000000000000000000000001-wrote-first", which a move of another app wrote

scenario=an_admission_ends_once_by_its_verdict seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 150: a verdict of a newer release ended an admission Admitted
scenario=a_key_on_the_control_actor_answers_only_its_move seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 130: a deploy under a proposal's key must be a conflict of its key, and answered Committed { position: 0 }
scenario=a_node_with_no_bundle_serves_only_the_control_actor seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 830: t00000000000000000000000000000007-a00000000000000000000000000000002-control was asked 10 times and never answered
scenario=a_refused_admission_moves_no_pointer seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 200: a verdict that does not admit bundle-never-admitted ended its admission Admitted
scenario=a_deploy_on_an_old_base_is_a_conflict seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 282: t00000000000000000000000000000007-a00000000000000000000000000000001-control at position 7: the pointer moved to bundle-third from bundle-first, and it named bundle-second
scenario=a_start_with_no_end_ends_unknown seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 926: a proposal whose admission's holder died stands at Running, its end sent: true
scenario=moves_run_under_the_hash_their_position_named seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 167: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-first ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=refused_admission_leaves_every_app_as_it_was seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 200: a verdict that does not admit bundle-never-admitted ended its admission Admitted
scenario=crashed_admission_ends_refused_and_unknown seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 396: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-kept ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=the_old_hash_serves_through_admission_and_the_flip seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 485: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-o0 ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=a_deploy_survives_a_restart seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 270: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-old ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=a_deploy_is_one_small_move seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 189: a deploy ran handlers on 2 of 2 orders and restored []
scenario=a_second_proposal_on_one_base_is_a_conflict seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 303: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-o0 ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=a_deploy_answers_after_moves_already_sent seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 608: t00000000000000000000000000000007-a00000000000000000000000000000001-o0 at position 7: it landed after the deploy at 2 was answered, under position 0
scenario=converted_records_move_by_their_own_commits seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 197: a read of t00000000000000000000000000000007-a00000000000000000000000000000001-moved must see its label as converted, and it reads {Name("created"): Time(Time(Int { negative: false, magnitude: [] })), Name("label"): Text(plain), Name("served_by"): Text(bundle-first), Name("status"): Sum { variant: Name("Open"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [] }))}
scenario=a_node_serves_a_bundle_it_was_not_started_with seed=1 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 726: t00000000000000000000000000000007-a00000000000000000000000000000003-control was asked 10 times and never answered

scenario=the_pointer_moves_from_its_head_under_faults seed=11 commit=affc16779e790b9b09d2dfd776dd755dcd25e112 assertion=transition 559: t00000000000000000000000000000007-a00000000000000000000000000000001-control at position 5: the pointer moved to a bundle no verdict admits

What the answer waited for was read before the row moved, so a handler between a node's turn and that turn's work was in no drain (the board model's F-1). The simulator's driver could not show it until it ran handlers there. No behaviour was taken out here: this is what the code did.

scenario=a_handler_between_a_turn_and_its_row_is_in_the_drain seed=0 commit=a4b10207b439d1793bd0b70c1b7b8e956cf1e936 assertion=transition 220: the barrier passed the deploy at 5 with a move that read the old row still to be answered
scenario=a_handler_between_a_turn_and_its_row_is_in_the_drain seed=1 commit=a4b10207b439d1793bd0b70c1b7b8e956cf1e936 assertion=transition 220: the barrier passed the deploy at 5 with a move that read the old row still to be answered
scenario=a_handler_between_a_turn_and_its_row_is_in_the_drain seed=2 commit=a4b10207b439d1793bd0b70c1b7b8e956cf1e936 assertion=transition 220: the barrier passed the deploy at 5 with a move that read the old row still to be answered

Main's merge changed `deploying.rs`, to name a record by its id and its actor truly, so all of them ran once more at the commits below, on the same behaviours taken out. The first takes out the read after the row moves, the second writes a row with no app, and the third is the rest.

scenario=a_handler_between_a_turn_and_its_row_is_in_the_drain seed=0 commit=a5595053244c46c065b73c22fa42186f4b9c6377 assertion=transition 220: the barrier passed the deploy at 5 with a move that read the old row still to be answered

scenario=one_apps_move_cant_reach_anothers_pointer seed=0 commit=9002ca4cdf5f10dbd29c8fe1b4709a98ed7bee3b assertion=transition 48: the row barrier: holds "t00000000000000000000000000000003-a00000000000000000000000000000001-wrote-first", which a move of another app wrote

scenario=an_admission_ends_once_by_its_verdict seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 158: a verdict of a newer release ended an admission Admitted
scenario=a_key_on_the_control_actor_answers_only_its_move seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 138: a deploy under a proposal's key must be a conflict of its key, and answered Committed { position: 0 }
scenario=a_node_with_no_bundle_serves_only_the_control_actor seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 838: t00000000000000000000000000000007-a00000000000000000000000000000002-control was asked 10 times and never answered
scenario=a_refused_admission_moves_no_pointer seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 216: a verdict that does not admit bundle-never-admitted ended its admission Admitted
scenario=a_deploy_on_an_old_base_is_a_conflict seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 293: t00000000000000000000000000000007-a00000000000000000000000000000001-control at position 7: the pointer moved to bundle-third from bundle-first, and it named bundle-second
scenario=a_start_with_no_end_ends_unknown seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 950: a proposal whose admission's holder died stands at Running, its end sent: true
scenario=moves_run_under_the_hash_their_position_named seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 175: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-first ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=refused_admission_leaves_every_app_as_it_was seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 216: a verdict that does not admit bundle-never-admitted ended its admission Admitted
scenario=crashed_admission_ends_refused_and_unknown seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 418: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-kept ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=the_old_hash_serves_through_admission_and_the_flip seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 497: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-o0 ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=a_deploy_survives_a_restart seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 278: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-old ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=a_deploy_is_one_small_move seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 199: a deploy ran handlers on 2 of 2 orders and restored []
scenario=a_second_proposal_on_one_base_is_a_conflict seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 311: a move on t00000000000000000000000000000007-a00000000000000000000000000000001-o0 ran under bundle-first with the table of Some("bundle-first"), and it must run under bundle-second
scenario=a_deploy_answers_after_moves_already_sent seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 608: a caller heard of t00000000000000000000000000000007-a00000000000000000000000000000001-o2 at position 6 after the deploy at 2 was answered, and that move ran under position 0
scenario=converted_records_move_by_their_own_commits seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 207: a read of t00000000000000000000000000000007-a00000000000000000000000000000001-moved must see its label as converted, and it reads {Name("created"): Time(Time(Int { negative: false, magnitude: [] })), Name("label"): Text(plain), Name("served_by"): Text(bundle-first), Name("status"): Sum { variant: Name("Open"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [] }))}
scenario=a_node_serves_a_bundle_it_was_not_started_with seed=1 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 726: t00000000000000000000000000000007-a00000000000000000000000000000003-control was asked 10 times and never answered
scenario=the_pointer_moves_from_its_head_under_faults seed=6 commit=d753e4da4f1ffd5ae935de4f3e5b1caf9787af19 assertion=transition 1568: t00000000000000000000000000000007-a00000000000000000000000000000001-control at position 5: the pointer moved to a bundle no verdict admits

## What the scenarios need of the machine

- `ServedMachine` is one machine for every actor, the one a node's bundles are served by. It tells a control actor from the others by the name the runtime holds it under, `t<tenant>-a<app>-control`, as its start is told it.
- `HeldBundle::also_holds` gives a node another bundle of the app, with its modules compiled, and a store found through `temper_host::BundleStore` gives it any others. A hash it can't find is a bundle whose modules are not compiled on this node.
- Before any deploy an app serves the `Serving` of its `HeldBundle`. A proposal is a row of the control log, so no deploy is ever at position 0, and a move under control position 0 ran under that first hash.
- A deploy's commit and its answer are two replies: `Committed`, then `Answered` to an `AnswerOf`.
- Admission's outside work is not simulated. Its answer reaches the control actor as `EndAdmission`, with the text of a verdict record made beforehand (S-VERIFY-02's default).

## What these do not cover yet

- S-VERIFY-02, "a move that applies a message runs at or after the position its sender ran under", and its plant's variant. Nothing delivers a message under a moved pointer here, and on one node every actor adopts at one swap, so a delayed adoption needs a second node.
- S-EVOLVE-03's variant of a partitioned node, and the barrier beyond one node, which wait on `cluster-and-barrier` (S-CLUSTER-01).
- S-EVOLVE-03, "taken only from the callers S-EVOLVE-01 lists". `a_deploy_on_an_old_base_is_a_conflict` holds only that an anonymous caller is refused.
- That a bundle route's `nodes_confirmed` turns true: no scenario here goes through `temper_api`, and the scenarios that do run a machine with one bundle for good. `tools/first-run/run.sh` and `checks/44-serve-runs` hold it on a real node.

## Under the door

`deploying.rs`'s app permitted moves and no read, so `a_refused_admission_moves_no_pointer` was told `ReadRefused`. It now permits a person, the kind `read_body` reads as, to read an order, and nothing asserts less. These ran at the commit below, where no machine has a door and a machine with none moves nothing, on seed 1, through `ws-run`.

scenario=a_refused_admission_moves_no_pointer seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 46: Open on t00000000000000000000000000000007-a00000000000000000000000000000001-kept did not commit: it answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=a_deploy_on_an_old_base_is_a_conflict seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 46: Open on t00000000000000000000000000000007-a00000000000000000000000000000001-o0 did not commit: it answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=a_start_with_no_end_ends_unknown seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 46: Open on t00000000000000000000000000000007-a00000000000000000000000000000001-kept did not commit: it answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=the_pointer_moves_from_its_head_under_faults seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 46: Open on t00000000000000000000000000000007-a00000000000000000000000000000001-first did not commit: it answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=a_refused_admission_moves_no_pointer seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 46: Open on t00000000000000000000000000000007-a00000000000000000000000000000001-kept did not commit: it answered Ok(Refused { reason: NoKey })

A deploy under a proposal's key was told it committed, at the proposal's position, though no pointer moved. No behaviour was taken out here: this is what main did.

scenario=a_key_on_the_control_actor_answers_only_its_move seed=1 commit=bfe90200429552d239ad0f90de2b9cfe6934a3b6 assertion=transition 120: a deploy under a proposal's key must be a conflict of its key, and answered Committed { position: 0 }

Each of these at a commit that takes its behaviour out: a control actor needs a bundle on its node, and an admission ends again. The next commit but one puts them back.

scenario=a_node_with_no_bundle_serves_only_the_control_actor seed=1 commit=10dfb7256d2045293c04ac88e7c5a9f36c6f915c assertion=transition 802: t00000000000000000000000000000007-a00000000000000000000000000000002-control was asked 10 times and never answered
scenario=an_admission_ends_once_by_its_verdict seed=1 commit=10dfb7256d2045293c04ac88e7c5a9f36c6f915c assertion=transition 154: an admission that ended Refused { why: "its verdict does not admit it" } ended again as Admitted

## What a caller sends stops at its type

S-DOOR-09 and C-03, on the real machine, before `crates/temper-kernel/src/facts.rs`: a control actor journals any text as a bundle or a parent, and a verdict's text as why it refused.

scenario=a_proposal_holds_only_bundle_hashes seed=1 commit=4a47a5001c757537229857031c279fc19c659a7c assertion=transition 60: a proposal of "sk-live-mark" on "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f" answered Proposed { position: 0 }
scenario=a_proposal_holds_only_bundle_hashes seed=2 commit=4a47a5001c757537229857031c279fc19c659a7c assertion=transition 60: a proposal of "sk-live-mark" on "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f" answered Proposed { position: 0 }
scenario=a_proposal_holds_only_bundle_hashes seed=3 commit=4a47a5001c757537229857031c279fc19c659a7c assertion=transition 60: a proposal of "sk-live-mark" on "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f" answered Proposed { position: 0 }

A move that names a record of another actor (S-COMMIT-04), on `deploying.rs` as it names a record now: by its id, past its actor's scope. The machine doesn't read a move's record against its actor at this commit.

scenario=a_move_names_a_record_of_its_actor seed=1 commit=343efa922292d912ab0f10e2e6905a2d651905cf assertion=transition 104: a move naming a record of no actor here committed on t00000000000000000000000000000007-a00000000000000000000000000000001-mine, from 1 rows to 2, writing ["mine", "a-record-of-no-actor-here"]; a read of that id there hears Found { fields: {Name("created"): Time(Time(Int { negative: false, magnitude: [] })), Name("served_by"): Text(bundle-first), Name("status"): Sum { variant: Name("Open"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [] }))}, reflects: Reflects { actor: "t00000000000000000000000000000007-a00000000000000000000000000000001-mine", position: Some(1) } }

Again beside main as it stood before this landed, since the Rust these scenarios share moved under the reds above: at a commit that takes the behaviour out. The commit after next puts it back.

scenario=a_move_names_a_record_of_its_actor seed=1 commit=2de9acf12874aa3942c7bab2c97298db3fc38865 assertion=transition 104: a move naming a record of no actor here committed on t00000000000000000000000000000007-a00000000000000000000000000000001-mine, from 1 rows to 2, writing ["mine", "a-record-of-no-actor-here"]; a read of that id there hears Found { fields: {Name("created"): Time(Time(Int { negative: false, magnitude: [] })), Name("served_by"): Text(bundle-first), Name("status"): Sum { variant: Name("Open"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [] }))}, reflects: Reflects { actor: "t00000000000000000000000000000007-a00000000000000000000000000000001-mine", position: Some(1) } }

## A key on a control actor stops at its type

S-DOOR-09 and C-03, before `CallerKey`: a control actor keeps any key.

scenario=a_control_key_stops_at_its_type seed=1 commit=c2c12bb481a9d0a2a39beb3516a5231323adb8fe assertion=transition 52: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }
scenario=a_control_key_stops_at_its_type seed=2 commit=c2c12bb481a9d0a2a39beb3516a5231323adb8fe assertion=transition 52: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }
scenario=a_control_key_stops_at_its_type seed=3 commit=c2c12bb481a9d0a2a39beb3516a5231323adb8fe assertion=transition 52: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }

## Its look under faults reads the pointer first

`a_control_key_stops_at_its_type` changed its file, so it needed a red again. 664ed5188 lets any key within its bound through, as before `CallerKey`, and the next commit puts the type back.

scenario=a_control_key_stops_at_its_type seed=0 commit=664ed51882a8038fa19c414e303c69d318430b1d assertion=transition 52: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }
scenario=a_control_key_stops_at_its_type seed=1 commit=664ed51882a8038fa19c414e303c69d318430b1d assertion=transition 52: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }
scenario=a_control_key_stops_at_its_type seed=2 commit=664ed51882a8038fa19c414e303c69d318430b1d assertion=transition 52: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }
scenario=a_control_key_stops_at_its_type seed=3 commit=664ed51882a8038fa19c414e303c69d318430b1d assertion=transition 52: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }

## As this folder now stands

Main changed a file these share, so each is seen failing again on what it is about: 777874d0e lets a key, a trace context and a proposal's bundle past their types, and the next commit puts them back.

scenario=a_control_key_stops_at_its_type seed=0 commit=777874d0e8ef58bd124680b29651cad77e07139b assertion=transition 60: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }
scenario=a_control_key_stops_at_its_type seed=1 commit=777874d0e8ef58bd124680b29651cad77e07139b assertion=transition 58: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }
scenario=a_control_key_stops_at_its_type seed=2 commit=777874d0e8ef58bd124680b29651cad77e07139b assertion=transition 58: Propose { bundle: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921", parent: "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f", principal: Principal { kind: Person, id: OpaqueId(person-1, 8), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None }, key: "sk-live-mark\n" } answered Proposed { position: 0 }
scenario=a_proposal_holds_only_bundle_hashes seed=0 commit=777874d0e8ef58bd124680b29651cad77e07139b assertion=transition 68: a proposal of "sk-live-mark" on "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f" answered Proposed { position: 0 }
scenario=a_proposal_holds_only_bundle_hashes seed=1 commit=777874d0e8ef58bd124680b29651cad77e07139b assertion=transition 68: a proposal of "sk-live-mark" on "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f" answered Proposed { position: 0 }
scenario=a_proposal_holds_only_bundle_hashes seed=2 commit=777874d0e8ef58bd124680b29651cad77e07139b assertion=transition 68: a proposal of "sk-live-mark" on "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f" answered Proposed { position: 0 }

`one_apps_move_cant_reach_anothers_pointer` runs on the real machine now, with no machine of its own, since 47-determinism lets only production code and its sample folders implement `ActorMachine`. Its red on its new text: at the commit below a pointer row is keyed by the app's id without its tenant, so two tenants' apps with one id share it, and the next commit undoes that.

scenario=one_apps_move_cant_reach_anothers_pointer seed=0 commit=40b452eb071a64a89f2afab5f50c8bd9404165dd assertion=transition 246: the board has a pointer row "pointer:a00000000000000000000000000000001-", which is no app's key
scenario=one_apps_move_cant_reach_anothers_pointer seed=1 commit=40b452eb071a64a89f2afab5f50c8bd9404165dd assertion=transition 246: the board has a pointer row "pointer:a00000000000000000000000000000001-", which is no app's key

`a_node_serves_a_bundle_it_was_not_started_with` loses its door's first listing now, and its caller asks again on no connection, as a real node has answered a lost listing since R-7. Its red on its new text: at the commit below a door's lost listing is answered as a failure of the actor, which no caller may ask again on, and the next commit undoes that.

scenario=a_node_serves_a_bundle_it_was_not_started_with seed=0 commit=25f6be0db5c0a581526e00be1574d597bcdfbfdc assertion=transition 263: a move at the door was told Handler("the door's listing failed")
scenario=a_node_serves_a_bundle_it_was_not_started_with seed=1 commit=25f6be0db5c0a581526e00be1574d597bcdfbfdc assertion=transition 263: a move at the door was told Handler("the door's listing failed")

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the gate's seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the gate, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_deploy_on_an_old_base_is_a_conflict` seeds 0: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_deploy_survives_a_restart` seeds 0,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_handler_between_a_turn_and_its_row_is_in_the_drain` seeds 0: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_node_serves_a_bundle_it_was_not_started_with` seeds 0: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_refused_admission_moves_no_pointer` seeds 0: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_second_proposal_on_one_base_is_a_conflict` seeds 0: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_start_with_no_end_ends_unknown` seeds 0,1: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `an_admission_ends_once_by_its_verdict` seeds 0,1,2: "a control log that does not read left its start at None". Cause: under faults in waits (F: reproduce and triage).
- `converted_records_move_by_their_own_commits` seeds 0: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps).
- `crashed_admission_ends_refused_and_unknown` seeds 0,1: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `one_apps_move_cant_reach_anothers_pointer` seeds 0,1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `refused_admission_leaves_every_app_as_it_was` seeds 0: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `the_pointer_moves_from_its_head_under_faults` seeds 6: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the gate's seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the gate, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_control_key_stops_at_its_type` seeds 0: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_deploy_answers_after_moves_already_sent` seeds 0,1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_deploy_is_one_small_move` seeds 0,1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_deploy_on_an_old_base_is_a_conflict` seeds 1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_deploy_survives_a_restart` seeds 1: "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01". Cause: under faults in waits (F: reproduce and triage).
- `a_handler_between_a_turn_and_its_row_is_in_the_drain` seeds 1: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_key_on_the_control_actor_answers_only_its_move` seeds 0,1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_node_serves_a_bundle_it_was_not_started_with` seeds 1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_node_with_no_bundle_serves_only_the_control_actor` seeds 0,1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_proposal_holds_only_bundle_hashes` seeds 0,1,3: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_refused_admission_moves_no_pointer` seeds 1: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_second_proposal_on_one_base_is_a_conflict` seeds 1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `a_start_with_no_end_ends_unknown` seeds 2: "the node has no log of t00000000000000000000000000000007-a00". Cause: under faults in waits (F: reproduce and triage).
- `converted_records_move_by_their_own_commits` seeds 1: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `crashed_admission_ends_refused_and_unknown` seeds 2: "the node has no log of t00000000000000000000000000000007-a00". Cause: under faults in waits (F: reproduce and triage).
- `moves_run_under_the_hash_their_position_named` seeds 0,1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `refused_admission_leaves_every_app_as_it_was` seeds 1: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `the_old_hash_serves_through_admission_and_the_flip` seeds 0,1,2: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
- `the_pointer_moves_from_its_head_under_faults` seeds 0,1,2,11: "t00000000000000000000000000000007-a0000000000000000000000000". Cause: under faults in waits (F: reproduce and triage).
