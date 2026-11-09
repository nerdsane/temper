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

## The third audit's findings

These ran at the commit below, with every scenario in its final form and temper-sim keeping its surface while no step reached the harness. The scenarios' shared files changed there, so each needed a new red, and each failed on its own assertion.

scenario=one_handler_at_a_time_per_node seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=no handler started
scenario=handler_sees_its_holders_earlier_writes seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=no handler started with a write of its holder still unanswered: nothing tested
scenario=replaced_holder_reply_and_sends_never_leave seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=stalled holder: the new holder never answered: nothing tested
scenario=replaced_holder_late_write_may_return seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=the next owner dies: no restore came after a replaced holder's commit: nothing tested
scenario=all_or_nothing seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=0 failures heard and 0 writes answered: nothing tested
scenario=restore_is_a_whole_prefix seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=no restore held anything: nothing tested
scenario=answered_writes_are_in_every_later_restore seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=no restore looked for a write a reply had shown: nothing tested
scenario=restore_after_first_snapshot_excludes_replaced_work seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=no restore came after a replaced holder's commit: nothing tested
scenario=snapshots_stay_among_their_epochs_files seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=no actor had files in two epochs: nothing tested
scenario=timer_is_delivered_on_one_node seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=only [] had a timer's setting answered: nothing tested
scenario=lost_node_actors_are_taken_over seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=the timer's setting was never answered: nothing tested
scenario=lease_lapse_stops_the_node seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=a node whose lease ran out never said it stopped
scenario=drain_hands_actors_off seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=node 1 was drained and never said it handed its actor off
scenario=idle_actor_unloads_and_comes_back seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=an idle actor never unloaded
scenario=node_local_ask_needs_no_network seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=a task on the holder's node asked it for a write and was never answered
scenario=any_node_reaches_the_holder seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=0 of 3 writes answered, crossed the network false: nothing tested
scenario=list_takes_a_start_and_a_limit seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=no page held anything: nothing tested
scenario=known_failing_facts_still_fail seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=timer_give_up_is_recorded fails on seed 1 another way: the timer never gave up: nothing tested, and it is recorded as: holds no record
scenario=timer_give_up_is_recorded seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=the timer never gave up: nothing tested
scenario=barrier_can_tell_a_node_can_no_longer_reply seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=with its timers first: answered before false, stopped false, answered after its lease false
scenario=timer_is_delivered_while_set seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=only [] had a timer's setting answered: nothing tested
scenario=corrupted_disk_keeps_answered_writes seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=no byte changed at random: nothing tested
scenario=timer_runs_with_no_faults_at_all seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=only {} had a timer's setting answered: nothing tested
scenario=lost_ownership_is_signalled seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=the new holder never answered: nothing tested
scenario=start_hook_can_store_its_first_snapshot seed=1 commit=da6dbc8f978a9ae0cebff8391d26e61ee194c667 assertion=the request was never answered: nothing tested

The first full run of 200 seeds. A run lost node 1 for good under the seed's faults, and the last look at the end still called from node 1, which is not there.

scenario=answered_writes_are_in_every_later_restore seed=119 commit=257e97c6b5794c983a5c18ce390aaa609e7d01b0 assertion=transition 11072: node not booted
scenario=answered_writes_are_in_every_later_restore seed=163 commit=257e97c6b5794c983a5c18ce390aaa609e7d01b0 assertion=transition 11111: node not booted
scenario=answered_writes_are_in_every_later_restore seed=170 commit=257e97c6b5794c983a5c18ce390aaa609e7d01b0 assertion=transition 10968: node not booted

## Two timer facts, once the pinned runtime was patched to hold them

These ran at the commit below, where the patches were held back: a wake for an actor another node owns reaches nobody, and a timer out of retries has its row deleted with nothing recorded. Each failed on its own assertion.

scenario=timer_runs_with_no_faults_at_all seed=0 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=timers set and answered that never ran: ["t1", "t2"], in 2700000 ms, with no fault at all
scenario=timer_give_up_is_recorded seed=0 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=a timer gave up and its actor holds no record of it
scenario=timer_is_delivered_while_set seed=154 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=timers set and answered that never ran: ["t2", "t3"], in 19387937 ms

## A request that goes again

`timer_give_up_is_recorded` sent its one request once, so on seed 373 it failed with nothing tested, at the first commit below. No node had stopped: at that seed's 3 s lease the node's read of the owner record outlasted its 600 ms deadline with the reply on its way, so the ownership core failed the read and refused the message as fenced, and a caller that asked for no wait heard that no handler ran. The request now goes again if it is not answered. The other two ran at the commit that holds a timer's record back, each on its own assertion.

scenario=timer_give_up_is_recorded seed=373 commit=3ad38a68cb6bf509585b7526f8d2dc5b1162c808 assertion=the timer never gave up: nothing tested
scenario=timer_give_up_is_recorded seed=0 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=a timer gave up and its actor holds no record of it
scenario=timer_give_up_is_recorded seed=373 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=a timer gave up and its actor holds no record of it

The same again at the commit below, once a file the timer scenarios share took rustfmt's form, with the same record held back.

scenario=timer_give_up_is_recorded seed=0 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=a timer gave up and its actor holds no record of it
scenario=timer_give_up_is_recorded seed=373 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=a timer gave up and its actor holds no record of it

The same again at the commit below, past main's change to the scenarios crate, with the same record held back.

scenario=timer_give_up_is_recorded seed=0 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=a timer gave up and its actor holds no record of it
scenario=timer_give_up_is_recorded seed=373 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=a timer gave up and its actor holds no record of it
