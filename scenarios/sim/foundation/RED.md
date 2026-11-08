# Red

That the simulator keeps to its standard. Each scenario ran at the commit below, where the seam and the host were real and `temper-sim` was its surface with nothing behind it: no step ran, no fault fired and every trace hash was a constant. Each failed on its own assertion.

scenario=seed_replays_to_an_identical_trace seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no transitions ran
scenario=sample_bug_is_caught_and_replays seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the bug went uncaught over 24 seeds from 1
scenario=every_fault_kind_fires seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no fault landed during a recovery
scenario=rule_broken_for_a_moment_is_caught seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=a rule broken for a moment went unseen
scenario=recovery_bug_is_found_while_faults_stay_on seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the recovery bug went unfound over 12 seeds from 1
scenario=plant_faults_off_before_restart_is_caught seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the plant never ran: no node died
scenario=plant_hashmap_decision_changes_the_trace seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=seed 1 gave one trace twice, with a decision in hash order

## The audit's findings

These ran at the commit below, where the simulator's new surface had nothing behind it: fault kinds with no generators, evidence that read empty, events never heard, a transition count stuck at zero. Each failed on its own assertion.

scenario=every_fault_kind_fires seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=over 16 seeds these did no harm: [CrashRestart, CrashInCommit, NodeLost, StalledHolder, Takeover, Partition, MessageLost, MessageDelayed, MessageDuplicated, MessageReordered, StoreReplyLost, UploadCorrupted, TornWrite, LostFsync, DiskError, DiskFull, ClockSkew]; {}
scenario=crash_between_every_pair_of_writes seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=1 pairs, a crash after 0 writes: the bulk write never reached its commit
scenario=rule_broken_for_a_moment_is_caught seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=the hook saw transition 0 and next 0
scenario=recovery_bug_is_found_while_faults_stay_on seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=the bug showed with no node dying in its own recovery over 12 seeds from 1
scenario=plant_faults_off_before_restart_is_caught seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=the check fails with no plant, so it says nothing: over 16 seeds these did no harm: [CrashRestart, CrashInCommit, NodeLost, StalledHolder, Takeover, Partition, MessageLost, MessageDelayed, MessageDuplicated, MessageReordered, StoreReplyLost, UploadCorrupted, TornWrite, LostFsync, DiskError, DiskFull, ClockSkew]; {}

## The third audit's findings

These ran at the commit below, with every scenario in its final form and temper-sim keeping its surface while no step reached the harness. The scenarios' shared files changed there, so each needed a new red, and each failed on its own assertion.

scenario=seed_replays_to_an_identical_trace seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=0 transitions and no handler ran
scenario=sample_bug_is_caught_and_replays seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=the bug went uncaught over 24 seeds from 1
scenario=every_fault_kind_fires seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=over 48 seeds these did no harm: [CrashRestart, CrashInCommit, CrashBetweenWrites, NodeLost, StalledHolder, Takeover, Partition, MessageLost, MessageDelayed, MessageDuplicated, MessageReordered, StoreReplyLost, UploadCorrupted, TornWrite, LostFsync, DiskError, DiskFull, ClockSkew]; {}
scenario=machine_faults_outlast_a_restart seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=node 1's clock was to read 3500 ms from node 2's, and read None
scenario=crash_between_every_pair_of_writes seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=an empty actor's install, a crash after 0 changes: an empty actor's install never came
scenario=rule_broken_for_a_moment_is_caught seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=of 8 moments of 2 transitions each, the hook saw these transitions: []
scenario=recovery_bug_is_found_while_faults_stay_on seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=the recovery bug went unfound over 12 seeds from 1
scenario=plant_faults_off_before_restart_is_caught seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=the check fails with no plant, so it says nothing: over 48 seeds these did no harm: [CrashRestart, CrashInCommit, CrashBetweenWrites, NodeLost, StalledHolder, Takeover, Partition, MessageLost, MessageDelayed, MessageDuplicated, MessageReordered, StoreReplyLost, UploadCorrupted, TornWrite, LostFsync, DiskError, DiskFull, ClockSkew]; {}
scenario=plant_hashmap_decision_changes_the_trace seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=seed 1 gave one trace twice, with a decision in hash order
