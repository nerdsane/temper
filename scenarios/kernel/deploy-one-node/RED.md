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

## What the scenarios need of the machine

- `ServedMachine` is one machine for every actor, the one a node's bundles are served by. It tells a control actor from the others by the name the runtime holds it under, `t<tenant>-a<app>-control`, as its start is told it.
- `HeldBundle::also_compiled` says which other bundles a node has compiled. A hash it was not told of is a bundle whose modules are not compiled on this node.
- Before any deploy an app serves the `Serving` of its `HeldBundle`. A proposal is a row of the control log, so no deploy is ever at position 0, and a move under control position 0 ran under that first hash.
- A deploy's commit and its answer are two replies: `Committed`, then `Answered` to an `AnswerOf`.
- Admission's outside work is not simulated. Its answer reaches the control actor as `EndAdmission`, with the text of a verdict record made beforehand (S-VERIFY-02's default).

## What these do not cover yet

The rest of a deploy, on `work/deploy-swap` with the node's board and in `docs/NOT-WIRED.md`:

- That a node reads the pointer: no actor but the control actor serves anything but the bundle its machine was made with, so a deploy changes no move, and `AnswerOf` says `Waiting` of every deploy.
- The nine scenarios that hold that: `moves_run_under_the_hash_their_position_named`, `refused_admission_leaves_every_app_as_it_was`, `crashed_admission_ends_refused_and_unknown`, `the_old_hash_serves_through_admission_and_the_flip`, `a_deploy_survives_a_restart`, `a_deploy_is_one_small_move`, `a_second_proposal_on_one_base_is_a_conflict`, `a_deploy_answers_after_moves_already_sent` and `converted_records_move_by_their_own_commits`. The four here are what those hold of the control actor alone.
- S-VERIFY-02, "a move that applies a message runs at or after the position its sender ran under", and its plant's variant. Nothing delivers a message yet (S-WORK-05).
- S-EVOLVE-03's variant of a partitioned node, and the barrier beyond one node, which wait on Sesh's answer (S-CLUSTER-01).
- S-EVOLVE-03, "taken only from the callers S-EVOLVE-01 lists". `a_deploy_on_an_old_base_is_a_conflict` holds only that an anonymous caller is refused.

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
