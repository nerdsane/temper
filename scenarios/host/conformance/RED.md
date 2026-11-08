# Red

The facts the actor machine relies on from its host. Each scenario ran at the commit below, where the seam and the host were real and `temper-sim` was its surface with nothing behind it: no step ran, no fault fired and every trace hash was a constant. Each failed on its own assertion.

scenario=one_handler_at_a_time_per_node seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no handler started
scenario=replaced_holder_reply_and_sends_never_leave seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the new holder never answered: nothing tested
scenario=replaced_holder_late_write_may_return seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no restore came after a replaced holder's commit: nothing tested
scenario=all_or_nothing seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=0 failures heard and 0 writes answered: nothing tested
scenario=answered_writes_are_in_every_later_restore seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no write was answered: nothing tested
scenario=restore_after_first_snapshot_excludes_replaced_work seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=no restore came after a replaced holder's commit: nothing tested
scenario=timer_is_delivered_while_set seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=only [] had a timer's setting answered: nothing tested
scenario=lost_node_actors_are_taken_over seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the timer's setting was never answered: nothing tested
scenario=timer_give_up_is_recorded seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the timer never gave up: nothing tested
scenario=barrier_can_tell_a_node_can_no_longer_reply seed=1 commit=3d5a9abc9d980f69670a7e6586f82b0967201f72 assertion=the first write was never answered: nothing tested

## The audit's findings

These ran at the commit below, where the simulator's new surface had nothing behind it: fault kinds with no generators, evidence that read empty, events never heard, a transition count stuck at zero. Each failed on its own assertion.

scenario=replaced_holder_reply_and_sends_never_leave seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=a holder not replaced: sent false, target started true, answered true: nothing tested
scenario=all_or_nothing seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=0 looks at a row with a timer, and 0 at one whose timer ran: nothing tested
scenario=lease_lapse_stops_the_node seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=a node whose lease ran out never said it stopped
scenario=drain_hands_actors_off seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=node 1 was drained and never said it handed its actor off
scenario=idle_actor_unloads_and_comes_back seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=an idle actor never unloaded
scenario=node_local_ask_needs_no_network seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=another node's ask: answered true, frames 0: nothing tested
scenario=any_node_reaches_the_holder seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=3 of 3 writes answered, crossed the network false: nothing tested
scenario=known_failing_facts_still_fail seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=barrier_can_tell_a_node_can_no_longer_reply fails on seed 0 another way: with its timers first: answered before true, stopped false, answered after its lease false, and it is recorded as: ran a message before its timers
scenario=lost_ownership_is_signalled seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=a holder replaced while idle heard nothing it could act on
scenario=start_hook_can_store_its_first_snapshot seed=1 commit=328cefdcf68e5bf40fba73aefd334195368d9087 assertion=the hook never ran

These two came after, once the wake went where the release runtime sends it and bytes could change on a disk. Each has failed since it was written, on the facts themselves, and stays known-failing.

scenario=timer_runs_with_no_faults_at_all seed=0 commit=14aa0dec6240711535d0e3624ad1fcc9e723665c assertion=timers set and answered that never ran: ["t1", "t2"], in 2700000 ms, with no fault at all
scenario=corrupted_disk_keeps_answered_writes seed=35 commit=5adc6e27e301ceafb50691fee14c789f2fa1d722 assertion=transition 5348: b restored on node 3 at epoch 3 without write 292, answered in epoch 2

scenario=timer_is_delivered_on_one_node is timer_is_delivered_while_set on one node, whose body failed at its own red commit above.

replaced_holder_late_write_may_return's second path, with no failure, came after green and has not been seen red by a missing behaviour, since the runtime has that behaviour. It needs its late write to show or it fails, and the plant that fences at the write fails the scenario.

## A wake that crosses nodes

These ran at the commit below, on the runtime as it came, where a wake loops back to the node whose scan found it. Each failed on its own assertion, on all of seeds 0 to 49.

scenario=wake_to_a_node_that_just_died seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=no wake left node 1 for its owner, node 2, which had just died: nothing tested
scenario=wake_follows_an_owner_change seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=no wake took the old route to node 1, only []: nothing tested
scenario=wake_arrives_twice seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=no wake's frame arrived twice, of []: nothing tested
scenario=wake_lost_on_its_way_leaves_the_entry seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=no wake's frame was lost, of []: nothing tested
scenario=timer_is_delivered_through_network_faults seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=timers set and answered that never ran: ["t1", "t2"], in 12277422 ms

The first four failed because the wake they watch does not exist there, and their later assertions, that the timer still runs, are the ones the code they wait for has to meet. At the same commit timer_is_delivered_while_set failed on seeds 2, 31, 43 and 108 of 0 to 299, and passed on seeds 66 and 163, which the schedule had moved on from since they were recorded.

timer_is_delivered_through_network_faults came to run two seeds and ask one wake of the pair, once a scanner whose clock had crept ahead was seen to take every actor over with no wake leaving it. That form ran again on the same runtime, with its seed 0 failing as above, and failed on all of seeds 0 to 49.
