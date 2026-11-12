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
scenario=seed_replays_to_an_identical_trace seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=no transitions ran
scenario=sample_bug_is_caught_and_replays seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=the bug went uncaught over 24 seeds from 1
scenario=every_fault_kind_fires seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=no fault landed during a recovery
scenario=rule_broken_for_a_moment_is_caught seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=a rule broken for a moment went unseen
scenario=recovery_bug_is_found_while_faults_stay_on seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=the recovery bug went unfound over 12 seeds from 1
scenario=plant_faults_off_before_restart_is_caught seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=the plant never ran: no node died
scenario=plant_hashmap_decision_changes_the_trace seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=seed 1 gave one trace twice, with a decision in hash order

The rest of C-09's fault list. Each scenario ran at the commit below, where `temper-sim` named these faults and did nothing about them: no partition, full disk, damaged upload, lost disk or roll, and no install asked for. Each failed on its own assertion.

scenario=partition_holds_through_a_restart seed=1 commit=1b25a7e5e1c1d71babc46989eab84d42244103ff assertion=no partition outlasted a lease
scenario=full_disk_stays_full_through_a_restart seed=1 commit=1b25a7e5e1c1d71babc46989eab84d42244103ff assertion=no write ever met a full disk
scenario=corrupted_upload_never_lands seed=1 commit=1b25a7e5e1c1d71babc46989eab84d42244103ff assertion=no upload was damaged
scenario=node_lost_with_its_disk_restores_from_the_bucket seed=1 commit=1b25a7e5e1c1d71babc46989eab84d42244103ff assertion=no node was lost with its disk
scenario=faults_stay_on_through_an_install_and_a_roll seed=1 commit=1b25a7e5e1c1d71babc46989eab84d42244103ff assertion=no install began
scenario=plant_sustained_faults_off_before_restart_is_caught seed=1 commit=1b25a7e5e1c1d71babc46989eab84d42244103ff assertion=the plant never ran: Partition fired {CrashRestart: 37, Takeover: 81, MessageDelayed: 234}

What the audit of the fault list found. Each scenario ran at the commit below, where `temper-sim` kept a record for each partition, full disk, roll, install and lost machine and nothing filled them, and nothing looked at a step for itself: the scheduler alone said what a fault had done. Each failed on its own assertion.

scenario=partition_holds_through_a_restart seed=1 commit=60f4c7ebd83f26c72df6250a132a263fb0238c5f assertion=no Peers partition outlasted a lease
scenario=full_disk_stays_full_through_a_restart seed=1 commit=60f4c7ebd83f26c72df6250a132a263fb0238c5f assertion=no plain file write met a full disk
scenario=node_lost_with_its_disk_restores_from_the_bucket seed=1 commit=60f4c7ebd83f26c72df6250a132a263fb0238c5f assertion=no node was lost while it held an actor with answered writes
scenario=faults_stay_on_through_an_install_and_a_roll seed=1 commit=60f4c7ebd83f26c72df6250a132a263fb0238c5f assertion=no install's request reached a handler
scenario=plant_sustained_faults_off_before_restart_is_caught seed=1 commit=60f4c7ebd83f26c72df6250a132a263fb0238c5f assertion=the plant went unnoticed for Partition
scenario=fence_holds_under_the_fault_list seed=1 commit=60f4c7ebd83f26c72df6250a132a263fb0238c5f assertion=no handler finished on a holder the bucket had replaced

The same scenario, asking for the same things with one actor each, more rolls and more takeovers, so that its 16 seeds reach them. It ran at the commit below, where the harness's audit kept only the last run to send each message, and took a released send for one still waiting when a frame had arrived twice and run a relay twice.

scenario=faults_stay_on_through_an_install_and_a_roll seed=53 commit=12a1b097f8c509e480e82b73b77eb3ffd760745b assertion=seed 59 transition 2994: message 170 left before its run's reply was released

The first full run of 200 seeds. The simulator drew from the seed whether a node a script lost for its own purposes had gone for good, and a third of seeds said it had, so the script's boot of it was refused.

scenario=machine_faults_outlast_a_restart seed=4 commit=257e97c6b5794c983a5c18ce390aaa609e7d01b0 assertion=node 1 was lost for good, and it booted

A database that closed on a full disk left its shared memory in the simulated disk, past the removal of its directory. Seed 90 of `answers_name_their_actor_and_position` met it at dc266effb81e, and this script meets it on any seed. The scenario ran at the commit below, where `remove_all` took only the files.

scenario=holder_serves_again_once_its_disk_has_room seed=1 commit=e681db7e2274a5df6e4169f4dfc9fe5c87417223 assertion=the disk has room again and a can't be restored on it: Some("NeverRan(Refused(Fenced))")

## Sixteen runs a look

`full_disk_stays_full_through_a_restart` looked at 8 runs for each seed, and more than half of all runs hold no restore over an answered write, so seeds 107 and 108 met nine such runs in a row at 29baab93 and said nothing was tested. Nothing was lost: the failure was what the setting allowed by chance. It looks at 16 now, and ran with a run reporting no sustained fault. Seeds 107 and 108 are named here so that every run tries them.

scenario=full_disk_stays_full_through_a_restart seed=1 commit=77ab99d25e62e82162eb7648fafdc5cbb08e8adc assertion=no write ever met a full disk
scenario=full_disk_stays_full_through_a_restart seed=107 commit=77ab99d25e62e82162eb7648fafdc5cbb08e8adc assertion=no write ever met a full disk
scenario=full_disk_stays_full_through_a_restart seed=108 commit=77ab99d25e62e82162eb7648fafdc5cbb08e8adc assertion=no write ever met a full disk

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `faults_stay_on_through_an_install_and_a_roll` seeds 0,1,2,53: "never landed during Recovery: [AskAnswerLost]". Cause: a floor or a window the faults in waits now keep from being met (D: more workload; C: the weight).

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `plant_sustained_faults_off_before_restart_is_caught` seeds 1,2: "plant_sustained_faults_off_before_restart_is_caught seed 1 c". Cause: a timer promise under faults in waits (F: reproduce and triage).
