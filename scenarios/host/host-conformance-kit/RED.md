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
| 4eba6063d8e7 | each handler seeing its holder's earlier writes before they are durable: a handler reads only what is durable |
| 4185ad5c1b8c | a reply from a handler that wrote nothing waits, over a write a takeover then loses: it leaves at once |
| 9f054f0eec1a | every reply passing the ownership check, a handler that wrote nothing included: a fence lets such a reply go |
| 318388a61314 | a commit's sends never leaving before it is durable: they leave when it commits |
| a3bcc130c379 | a restore being a whole prefix with no hole: it carries on past a missing file |
| e12a8e313c9a | every answered write in every later restore: a restore takes the newest epoch, whether or not it starts with a snapshot |
| 9bdb41f8bc5e | a late write that lands after the claim and before the listing being in the first snapshot, with no failure: a listing shows only what landed by the claim |
| 60d910903af1 | the same, with the next holder failing first: past a failed claimant, a listing leaves out what landed after the claim |
| 03c030553ed4 | a cached snapshot staying among its own epoch's files: a restore reads the newest snapshot of any epoch, a replaced holder's included |
| 379e0061d369 | an earlier epoch's files being deleted only behind a later holder's stored first snapshot: they go once a new holder has restored from them |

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

scenario=kit_handler_sees_its_holders_earlier_writes seed=1 commit=4eba6063d8e726995fd345b18ea2e2a035108646 assertion=under CrashesMidAppend: read 1099511627779 ran after write 1099511627778 on the same holder and saw [1099511627777], without it
scenario=kit_read_only_reply_over_a_lost_write seed=1 commit=4185ad5c1b8c09c577cbe4464e5ccac758853b6a assertion=under CrashesMidAppend: read 1099511627779's caller was told of write 1099511627778, and a takeover lost it: the next holder saw [1099511627777, 1099511627780]
scenario=kit_holder_replaced_while_unloaded_answers_nothing seed=1 commit=9f054f0eec1ad5460823f2294820b9a1dd5971a0 assertion=transition 680: under CrashesMidAppend: a replaced holder's reply to 1099511627780 reached its caller
scenario=kit_send_waits_for_its_commit seed=1 commit=318388a6131420e5a463257edea7f88a263e17bf assertion=under CrashesMidAppend: position 1 of held-1 names two commits at the receiver: ["1099511627778", "1099511627779"], and a takeover lost write 1099511627778
scenario=kit_restore_is_a_whole_prefix seed=1 commit=a3bcc130c379f2d4b1d9aa7e7a5c3efc18880dc1 assertion=under CrashesMidAppend: a restore of held-1 on node 2 holds what filled spot 1500 without what filled spot 10, which came before it
scenario=kit_restore_starts_from_a_first_snapshot seed=1 commit=e12a8e313c9a594c9eb5d52622528cec8cce73e5 assertion=under CrashesMidAppend: write 1099511627779 of held-2 was answered, and a restore whose listing showed a newest epoch with no start holds only []
scenario=kit_late_write_is_in_the_first_snapshot seed=1 commit=9bdb41f8bc5e221352cd7ba4e373ce4af044cf23 assertion=under CrashesMidAppend: Serves: write 1099511627779 landed before node 2 listed held-1, and its restore holds [1099511627777]
scenario=kit_late_write_is_in_the_first_snapshot seed=1 commit=60d910903af1605fa9df74f2ff1c6db4c9b3f0ca assertion=under CrashesMidAppend: FailsFirst: write 1099511627789 landed before node 3 listed held-2, and its restore holds [1099511627787]
scenario=kit_cached_snapshot_stays_in_its_epoch seed=1 commit=03c030553ed46f2524af454f8412507636104763 assertion=transition 646: under CrashesMidAppend: a restore of held-1 at epoch 3 shows write 1099511627779, written by a replaced holder after the next holder's first snapshot
scenario=kit_earlier_epochs_outlast_the_next_first_snapshot seed=1 commit=379e0061d3698d49cd3715496f60b55b4bf384cf assertion=under CrashesMidAppend: write 1099511627779 of held-2 was answered, and after the next holder died short of its first snapshot, the one after it holds [1099511627781]

Where the harness's audit sees the defect first, the assertion is the audit's: a second handler beside a live one, or a restore that chose an epoch other than the one its listing calls for. The audit ends the run there, so on those seeds the scenario's own check never got to look.

A stand-in that changes how a restore chooses its files (a3bcc130c379, e12a8e313c9a, 03c030553ed4) also changes the audit's own choice the same way, and a3bcc130c379 also drops the rebuild's checks that the files follow on. 379e0061d369 also keeps its deletes out of the storage core's count of requests in flight. Without these the audit or the core stops the run first, so the scenario's own assertion would never have been seen to fail. Each of them is a defect the harness catches by itself as well. The two stand-ins for the late write change the simulated bucket's listing, since a listing that has passed a file's place is how a holder comes to miss it.

## The sample machine with the fact removed

The entry's plant here is a machine, not a host: one that sends a message only through the host's send, with no record of it in the commit. The kit's actor is this scenario's sample machine, and commit bc529ba45706 takes the record out of it, and the commit after it puts the record back.

scenario=kit_restored_write_still_sends_its_message seed=1 commit=bc529ba45706341762598e5f47fd171e6b560a22 assertion=under CrashesMidAppend: Serves: write 1099511627779 of held-1 was restored while the fence dropped its send, and its message was never sent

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
scenario=kit_handler_sees_its_holders_earlier_writes seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_read_only_reply_over_a_lost_write seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_holder_replaced_while_unloaded_answers_nothing seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_send_waits_for_its_commit seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_restored_write_still_sends_its_message seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_restore_is_a_whole_prefix seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_restore_starts_from_a_first_snapshot seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_late_write_is_in_the_first_snapshot seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_cached_snapshot_stays_in_its_epoch seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_earlier_epochs_outlast_the_next_first_snapshot seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested

## Named by the entry and not run here

- The node transport's mutual TLS, timeouts, caps and versioned protocol: the simulator replaces the transport, so the entry gives these to a qa check on a real multi-process cluster.
- The Avoids line's L2-011, L2-014, L2-018, L2-019, L2-030, L2-036 and L2-037: the entry gives no text for them, and an agent is not to open what it cites. L2-016, L2-026 and L2-201 have scenarios of their own, as the entry describes them.
