# Red

S-LOG-06's kit. Each failure below is the line `temper-v2 dst` printed on a clean tree at the commit it names, with the seed run twice to one trace. Seeds run under the condition `Condition::of_seed` draws: seed mod 6 gives torn reads and writes (0), crashes mid-append (1), faults through recovery (2), a full disk (3), a slow store (4) and a slow network (5).

## The pinned copy with the fact removed

The pinned copy keeps these facts today, so a scenario for one passes as soon as it is written. As the entry says, a kit scenario's first failure is against a patch of the pinned copy with that fact removed, which stands in for red and is also its plant. Each patch is one commit on this branch, and the commit after it takes it back, so together they change nothing. `git show <commit>` gives the patch, for whoever writes the plants.

| Commit | The pinned copy without |
| --- | --- |
| d4f89dc3e6ca | one handler at a time per actor on a node |
| 39e1fafe631c | the ownership check at the reply: a holder it refuses still releases its reply and sends |
| 93b45a4991d2 | all or nothing: a handler that returned an error still commits what it wrote |
| 4a0f64ee49cb | a reply from a handler that wrote nothing waits: it leaves at once, durable and owned or not |
| 0c11a7b929bb | every answered write is in every later restore: a reply leaves before its file is in the bucket |
| b72a8a041c25 | no restore after a later holder's first snapshot holds what a replaced holder wrote: a restore takes the epoch with the most files |
| ce309281389b | a timer is delivered while set, even on an unloaded actor: a wake no longer loads an actor |
| 5efdb77be1e7 | a lost node's actors are taken over: a peer's lease never runs out |
| 7b7a4803dc93 | a blocked reply reaching its caller as a typed unknown: its caller hears the handler failed |
| 7bb385dfeb98 | a send to another app's actor: what a commit sent never leaves |
| d00f9f61ed87 | the same answers: a list of a large prefix drops its last row |
| 89532d364679 | drain: a shutting-down node never lets go of an idle actor |

scenario=kit_one_handler_at_a_time seed=2 commit=d4f89dc3e6ca971d5c027b9906485143760e6904 assertion=transition 111: under FaultsThroughRecovery: message 4 started beside a live handler
scenario=kit_replaced_holder_keeps_no_reply_or_send seed=1 commit=39e1fafe631c9333ab4c4fa2a96fa4b46cd4b36e assertion=transition 286: under CrashesMidAppend: a replaced holder's reply to 1099511627778 reached its caller
scenario=kit_all_or_nothing seed=13 commit=93b45a4991d28dee93fe70fd1f4bb34239e01ec2 assertion=transition 187: under CrashesMidAppend: a on node 2 holds the failed write 10
scenario=kit_read_only_reply_waits seed=1 commit=4a0f64ee49cb6a8e4862645261d7034f3d84edc2 assertion=under CrashesMidAppend: a read that saw write 1099511627778 was answered with that write's upload held back
scenario=kit_answered_writes_are_in_every_later_restore seed=1 commit=0c11a7b929bba2aa90857401494a258cf7dd966b assertion=under CrashesMidAppend: write 2 was answered with its upload held back, so a restore now would not hold it
scenario=kit_node_task_gets_its_go_ahead seed=1 commit=0c11a7b929bba2aa90857401494a258cf7dd966b assertion=under CrashesMidAppend: code on node 1 got its go-ahead from node 1 before what it journaled was in the bucket
scenario=kit_no_restore_holds_replaced_writes_after_first_snapshot seed=1 commit=b72a8a041c25e3685b1466b5c449978c44af0421 assertion=transition 424: under CrashesMidAppend: the restore chose Some((1, [1, 2, 3])), and its listing calls for Some((2, [1, 2]))
scenario=kit_timer_is_delivered_while_set seed=1 commit=ce309281389b019c2fc991df1d39968f25652c49 assertion=under CrashesMidAppend: timers set and answered that never ran: ["t1", "t2", "t3"], in 11757313 ms
scenario=kit_lost_node_actors_are_taken_over seed=1 commit=5efdb77be1e7ff46924e47596e4e91bcf4d2bc01 assertion=under CrashesMidAppend: node 1 died and in 11322163 ms nothing took over ["pending-loaded", "pending-idle"]
scenario=kit_blocked_reply_is_a_typed_unknown seed=1 commit=7b7a4803dc93b92410314133c4400748537dbb94 assertion=transition 286: under CrashesMidAppend: 1099511627779 ran on a replaced holder and its caller heard it never ran
scenario=kit_send_to_another_apps_actor seed=1 commit=7bb385dfeb982520797210a3ff7bb87858925788 assertion=under CrashesMidAppend: 437 sends were answered, and none committed on the other app's actor
scenario=kit_same_answers_under_every_condition seed=1 commit=d00f9f61ed878dffa4065c0e7f8e5a4eac2f5071 assertion=under CrashesMidAppend: a read answered Some("1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31"), not "1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32"
scenario=kit_drain_hands_actors_on seed=1 commit=89532d364679ffbae00f446fb1b6677ceb9dcefd assertion=under CrashesMidAppend: node 1 was drained and still holds held-1

Where the harness's audit sees the defect first, the assertion is the audit's: a second handler beside a live one, or a restore that chose an epoch other than the one its listing calls for. The audit ends the run there, so on those seeds the scenario's own check never got to look.

## Missing from the pinned copy

Neither the pinned copy nor the seam offers these yet, so the behaviour is missing, with no patch needed. `crates/temper-sim/src/conformance` names each one and has nothing behind it, and each scenario fails on its own assertion on every seed run. A recorded give-up and the barrier's signal are the runtime's own gaps. The rest are items of the node part that no step or event reaches. A full disk and a disk's read count are the simulator's to give. Each carries this state until it passes.

scenario=kit_timer_give_up_is_recorded seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: a timer out of retries is gone, and no record of it can be read
scenario=kit_barrier_tells_adopted_or_cannot_reply seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 stalled past its lease and the other nodes adopted, and the barrier never settled
scenario=kit_lease_state_and_revocation seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 says its lease is Unknown
scenario=kit_start_hook_runs_before_an_actor_serves seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=transition 67: under CrashesMidAppend: a handler started for hooked-app/control on node 1 at epoch 1, and no start hook had run
scenario=kit_membership_and_placement seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 counts [] as members, with all of [1, 2, 3] up
scenario=kit_unload_or_pin seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 pinned held-1 and let it go when it went idle
scenario=kit_lost_ownership_signal seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: 8 holders stalled past a takeover, and no signal told any of them
scenario=kit_task_hears_each_confirmed_commit seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: 8 commits were confirmed, and the task heard 0
scenario=kit_list_reads_one_page seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 could not read a page of large
scenario=kit_point_in_time_read_and_actor_from_image seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: the stored files gave no database as of 15574 ms
scenario=kit_full_disk_refuses_writes_and_recovers seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=every disk was filled and no write met a full disk: nothing tested
scenario=kit_reads_keep_their_page_cache seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=the disks served no reads at all: nothing tested

## Conditions the simulator cannot make yet

A scenario holds a run to the condition its seed draws, and a run that never met it has tested nothing. The simulator cannot yet make a torn read, a full disk, a slow store or a slow network, so every scenario that runs under them fails on seeds 0, 3, 4 and 5, whatever else it finds. These lines say so for the scenarios above that the pinned copy otherwise passes, and for the one that has no fact of the runtime to remove: `kit_a_run_that_ran_nothing_fails` judges the kit's own verdict (L2-201).

scenario=kit_one_handler_at_a_time seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_replaced_holder_keeps_no_reply_or_send seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_all_or_nothing seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_read_only_reply_waits seed=3 commit=033966d2376516d96566919d6c5742e6e728ddbe assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_answered_writes_are_in_every_later_restore seed=3 commit=033966d2376516d96566919d6c5742e6e728ddbe assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_node_task_gets_its_go_ahead seed=3 commit=033966d2376516d96566919d6c5742e6e728ddbe assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_no_restore_holds_replaced_writes_after_first_snapshot seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_timer_is_delivered_while_set seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_lost_node_actors_are_taken_over seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_blocked_reply_is_a_typed_unknown seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_send_to_another_apps_actor seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_same_answers_under_every_condition seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_drain_hands_actors_on seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_a_run_that_ran_nothing_fails seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=a run that did run failed the kit's verdict: under FullDisk: no write met a full disk: nothing tested

## Named by the entry and not run here

- The node transport's mutual TLS, timeouts, caps and versioned protocol: the simulator replaces the transport, so the entry gives these to a qa check on a real multi-process cluster.
- The Avoids line's L2-011, L2-014, L2-018, L2-019, L2-030, L2-036 and L2-037: the entry gives no text for them, and an agent is not to open what it cites. L2-016, L2-026 and L2-201 have scenarios of their own, as the entry describes them.
