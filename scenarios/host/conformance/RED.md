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

## A wake that crosses nodes

These ran at the commit below, on the runtime as it came, where a wake loops back to the node whose scan found it. Each failed on its own assertion, on all of seeds 0 to 49.

scenario=wake_to_a_node_that_just_died seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=no wake left node 1 for its owner, node 2, which had just died: nothing tested
scenario=wake_follows_an_owner_change seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=no wake took the old route to node 1, only []: nothing tested
scenario=wake_arrives_twice seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=no wake's frame arrived twice, of []: nothing tested
scenario=wake_lost_on_its_way_leaves_the_entry seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=no wake's frame was lost, of []: nothing tested
scenario=timer_is_delivered_through_network_faults seed=0 commit=46e5ee41446598ef176633cb66b094459f739387 assertion=timers set and answered that never ran: ["t1", "t2"], in 12277422 ms

The first four failed because the wake they watch does not exist there, and their later assertions, that the timer still runs, are the ones the code they wait for has to meet. At the same commit timer_is_delivered_while_set failed on seeds 2, 31, 43 and 108 of 0 to 299, and passed on seeds 66 and 163, which the schedule had moved on from since they were recorded.

timer_is_delivered_through_network_faults came to run two seeds and ask one wake of the pair, once a scanner whose clock had crept ahead was seen to take every actor over with no wake leaving it. That form ran again on the same runtime, with its seed 0 failing as above, and failed on all of seeds 0 to 49.

## A wake on the tree merged with foundation-sim

The merge changed what these scenarios share, so each needed a new red. These ran at the commit below, which puts back the one line of the runtime that sends a wake to its own node. Each failed on its own assertion on all of seeds 0 to 49, but timer_is_delivered_while_set, which failed on seeds 53, 61, 193 and 262 of 0 to 299.

scenario=timer_runs_with_no_faults_at_all seed=0 commit=1d1032a49703e841d7c39d872f918c7816194265 assertion=timers set and answered that never ran: ["t1", "t2"], in 2700000 ms, with no fault at all
scenario=timer_is_delivered_while_set seed=53 commit=1d1032a49703e841d7c39d872f918c7816194265 assertion=timers set and answered that never ran: ["t3"], in 11755942 ms
scenario=timer_is_delivered_through_network_faults seed=0 commit=1d1032a49703e841d7c39d872f918c7816194265 assertion=timers set and answered that never ran: ["t1", "t2"], in 12242516 ms
scenario=wake_to_a_node_that_just_died seed=0 commit=1d1032a49703e841d7c39d872f918c7816194265 assertion=no wake left node 1 for its owner, node 2, which had just died: nothing tested
scenario=wake_follows_an_owner_change seed=0 commit=1d1032a49703e841d7c39d872f918c7816194265 assertion=no wake took the old route to node 1, only []: nothing tested
scenario=wake_arrives_twice seed=0 commit=1d1032a49703e841d7c39d872f918c7816194265 assertion=no wake's frame arrived twice, of []: nothing tested
scenario=wake_lost_on_its_way_leaves_the_entry seed=0 commit=1d1032a49703e841d7c39d872f918c7816194265 assertion=no wake's frame was lost, of []: nothing tested

wake_arrives_twice failed there only because no wake left to be copied, since no copy has ever made a timer run twice on this runtime. So its count has been seen to fail only under a plant, the audit's: `Sample::on_timer` sets its timer again on its first run, so that a firing applies twice. With that in, on the commit below, it fails on all of seeds 0 to 19 with "node 2 holds 2 runs of timer t".

These two ran with the wake going to its owner again, at the commit below, where it answers a wake with "delivered" whatever Execution will do with it, and lets wakes fill a peer's waiting limit. Each failed on its own assertion on all of seeds 0 to 49.

scenario=wake_to_a_stopped_owner seed=0 commit=75794736573ab297e777b30b7eb5950c4b64c6be assertion=8 wakes went to the stopped owner, of 8, and in 3000000 ms nothing ran the timer of woken, on nodes [2]
scenario=wake_burst_leaves_a_caller_room seed=0 commit=75794736573ab297e777b30b7eb5950c4b64c6be assertion=with 4 wakes' frames out and a limit of 4, the caller heard ["NotAnswered { call: 27, actor: \"caller\", body: [114, 101, 97, 100], may_have_run: false }"]

This one ran at the commit below, where a wake that meets a peer's waiting limit takes the scan's whole backoff with it, and failed on its own assertion on 13 of seeds 0 to 49.

scenario=wake_past_a_peers_limit_goes_on_the_next_scan seed=2 commit=979dc5cbd0bfe2570de89499d4f26a670c902e1a assertion=11 of 12 timers ran, 720000 ms after the scan, with 11 wakes' frames sent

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

## A wake on main's simulator, and on the real machine

Merging main changed what these scenarios share, so each needed a new red, from main's `temper-v2 dst`. The wake scenarios and timer_is_delivered_through_network_faults also moved from `Sample` and a wrapper of their own to the real machine through `MachineFrom`, which edited their files. By then main had landed a fix of its own, so the commit below puts back both places that send a wake on: a scan's wake loops back to its own node, and a load's refusal sends nothing further. These ran on a build workspace, through `ws-run`, so the simulator's record of them is in that workspace's clone. Each failed on its own assertion on all of seeds 0 to 19, but timer_is_delivered_while_set, which failed on seeds 53, 58, 61 and 193 of 0 to 299.

scenario=timer_runs_with_no_faults_at_all seed=0 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=timers set and answered that never ran: ["t1", "t2"], in 2700000 ms, with no fault at all
scenario=timer_is_delivered_while_set seed=53 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=timers set and answered that never ran: ["t3"], in 11755942 ms
scenario=timer_is_delivered_while_set seed=58 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=timers set and answered that never ran: ["t2", "t3"], in 19581379 ms
scenario=timer_is_delivered_while_set seed=61 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=timers set and answered that never ran: ["t1", "t2", "t3"], in 11642367 ms
scenario=timer_is_delivered_while_set seed=193 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=timers set and answered that never ran: ["t3"], in 19493546 ms
scenario=timer_is_delivered_through_network_faults seed=0 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=no wake crossed the network: nothing tested
scenario=wake_to_a_node_that_just_died seed=0 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=no wake left node 1 for its owner, node 2, which had just died: nothing tested
scenario=wake_follows_an_owner_change seed=0 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=no wake took the old route to node 1, only []: nothing tested
scenario=wake_arrives_twice seed=0 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=no wake's frame arrived twice, of []: nothing tested
scenario=wake_lost_on_its_way_leaves_the_entry seed=0 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=no wake's frame was lost, of []: nothing tested
scenario=wake_to_a_stopped_owner seed=0 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=no wake took the route to the stopped owner, of []: nothing tested
scenario=wake_burst_leaves_a_caller_room seed=0 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=no wake's frame was out when the caller asked, of 0 in all: nothing tested
scenario=wake_past_a_peers_limit_goes_on_the_next_scan seed=0 commit=1be071986b63fd4de38412c4246ed771d0b47102 assertion=no wake left the scanner: nothing tested

timer_runs_with_no_faults_at_all and timer_is_delivered_while_set failed because a timer never ran. The others failed because the wake they watch never left its scanner, so these lines show they cannot pass without a wake on the wire, and no more. Their later assertions were seen failing on the commits named above, in the scenarios' older form. Three have a line of their own, and with it out on the merged tree each failed alone: wake_to_a_stopped_owner on all of 30 seeds with a node that admits nothing no longer refusing a wake, wake_burst_leaves_a_caller_room on all of 30 with wakes taking a peer's whole limit, and wake_past_a_peers_limit_goes_on_the_next_scan on 7 of 30 with a wake that never left taking the scan's backoff. wake_arrives_twice's count failed on all of 30, with "node 2 holds 2 runs of timer t", with the real machine's fire committing twice. Those were scratch builds, so they have no lines here.

timer_is_delivered_on_one_node's first lines said the fact was known failing on several nodes, and that edit needs a new red too. With a wake looped back it passes, as it should on one node, where the scanner is the owner. So the commit below has no wake reach anything, and it failed on all of seeds 0 to 3.

scenario=timer_is_delivered_on_one_node seed=0 commit=e650d046fb74c7dedfa39a75629e69e4dae8e86b assertion=timers set and answered that never ran: ["t1", "t2", "t3"], in 30901077 ms

## The known-failing list, each way a fact fails

`known_failing_facts_still_fail` now takes any of the ways `KNOWN_FAILING` records for a fact, and `corrupted_disk_keeps_answered_writes` keeps its random runs' failures, so it ran again at the commit below. There, the harness's audit that holds a stored file's rows to its owner's is taken out of `vendor/temperd/crates/dst/src/audit.rs`. With it out, the corrupted disk's scenario passes on every seed tried: nothing else in the run sees a byte changed on a node's disk (DST findings 127). The next commit puts the audit back byte for byte.

scenario=known_failing_facts_still_fail seed=0 commit=e901d2a66b318ff5ae254e0fb91a0e32423ee356 assertion=corrupted_disk_keeps_answered_writes passes on seed 0: "every answered write is in every later restore, on a disk that returns what no one wrote" may hold now, so it should leave the list
scenario=known_failing_facts_still_fail seed=1 commit=e901d2a66b318ff5ae254e0fb91a0e32423ee356 assertion=corrupted_disk_keeps_answered_writes passes on seed 1: "every answered write is in every later restore, on a disk that returns what no one wrote" may hold now, so it should leave the list
scenario=known_failing_facts_still_fail seed=2 commit=e901d2a66b318ff5ae254e0fb91a0e32423ee356 assertion=corrupted_disk_keeps_answered_writes passes on seed 2: "every answered write is in every later restore, on a disk that returns what no one wrote" may hold now, so it should leave the list

Main changed the scenarios crate under the lines above, so the red was taken again on the merged tree, with the same audit taken out:

scenario=known_failing_facts_still_fail seed=0 commit=cac75bdea7c3d4298b3db9782777d6bc581aad2c assertion=corrupted_disk_keeps_answered_writes passes on seed 0: "every answered write is in every later restore, on a disk that returns what no one wrote" may hold now, so it should leave the list
scenario=known_failing_facts_still_fail seed=1 commit=cac75bdea7c3d4298b3db9782777d6bc581aad2c assertion=corrupted_disk_keeps_answered_writes passes on seed 1: "every answered write is in every later restore, on a disk that returns what no one wrote" may hold now, so it should leave the list
scenario=known_failing_facts_still_fail seed=2 commit=cac75bdea7c3d4298b3db9782777d6bc581aad2c assertion=corrupted_disk_keeps_answered_writes passes on seed 2: "every answered write is in every later restore, on a disk that returns what no one wrote" may hold now, so it should leave the list

## Restored (stream D, decision 183; history rows 1, 3, 7, 9, 10, 12, 50, 54, 56, 57, 68, 79, 82, 97 and inventory A2-4)

The host scenarios back at the strength they had before the loosenings found in main's history (restorer r1, reviewed at 21828fc11), kit_journals moved onto Hosted::on_give_up (A2-4), and answered_writes_are_in_every_later_restore left at main's text (its step budget is held for Sesh). kit_journals.rs and kit_timer_runs.rs are this folder's shared helpers, so every scenario here is red again: at the commit below, with plant writer p3's plants in, they fail as below; the next commit takes the plants out.

scenario=all_or_nothing seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 176: c on node 3 holds a timer set by a failed run
scenario=all_or_nothing seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 261: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 2 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-c", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=all_or_nothing seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 84: a on node 1 holds a timer set by a failed run
scenario=answered_writes_are_in_every_later_restore seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 216: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 3, boot: 2 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-c", epoch: 1 } let ticket 2 go, in file Some(2), on a read that reached the store before it
scenario=answered_writes_are_in_every_later_restore seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 198: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 2 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 2 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=answered_writes_are_in_every_later_restore seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 92: reply 1 not eligible at the start of its passing check
scenario=answered_writes_are_in_every_later_restore seed=119 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 119: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=answered_writes_are_in_every_later_restore seed=163 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 664: reply 1 not eligible at the start of its passing check
scenario=answered_writes_are_in_every_later_restore seed=170 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 846: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 8 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 3 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=any_node_reaches_the_holder seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=any_node_reaches_the_holder seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=any_node_reaches_the_holder seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=drain_hands_actors_off seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=drain_hands_actors_off seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=drain_hands_actors_off seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=handler_sees_its_holders_earlier_writes seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 216: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 3, boot: 2 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-c", epoch: 1 } let ticket 2 go, in file Some(2), on a read that reached the store before it
scenario=handler_sees_its_holders_earlier_writes seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 198: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 2 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 2 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=handler_sees_its_holders_earlier_writes seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 92: reply 1 not eligible at the start of its passing check
scenario=idle_actor_unloads_and_comes_back seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=idle_actor_unloads_and_comes_back seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=idle_actor_unloads_and_comes_back seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=known_failing_facts_still_fail seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=barrier_can_tell_a_node_can_no_longer_reply fails on seed 0 another way: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it, and it is recorded as one of: ["ran a message before its timers"]
scenario=known_failing_facts_still_fail seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=barrier_can_tell_a_node_can_no_longer_reply fails on seed 1 another way: reply 1 not eligible at the start of its passing check, and it is recorded as one of: ["ran a message before its timers"]
scenario=known_failing_facts_still_fail seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=barrier_can_tell_a_node_can_no_longer_reply fails on seed 2 another way: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it, and it is recorded as one of: ["ran a message before its timers"]
scenario=lease_lapse_stops_the_node seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=lease_lapse_stops_the_node seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=lease_lapse_stops_the_node seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=list_takes_a_start_and_a_limit seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=list_takes_a_start_and_a_limit seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=list_takes_a_start_and_a_limit seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=lost_node_actors_are_taken_over seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=lost_node_actors_are_taken_over seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-pending", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=lost_node_actors_are_taken_over seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=node_local_ask_needs_no_network seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=node_local_ask_needs_no_network seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=node_local_ask_needs_no_network seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=one_handler_at_a_time_per_node seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 216: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 3, boot: 2 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-c", epoch: 1 } let ticket 2 go, in file Some(2), on a read that reached the store before it
scenario=one_handler_at_a_time_per_node seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 198: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 2 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 2 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=one_handler_at_a_time_per_node seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 92: reply 1 not eligible at the start of its passing check
scenario=reclaim_restores_from_the_bucket seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=reclaim_restores_from_the_bucket seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=reclaim_restores_from_the_bucket seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=replaced_holder_late_write_may_return seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=the next owner dies: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=replaced_holder_late_write_may_return seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=the next owner dies: reply 1 not eligible at the start of its passing check
scenario=replaced_holder_late_write_may_return seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=the next owner dies: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=replaced_holder_reply_and_sends_never_leave seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=stalled holder: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=replaced_holder_reply_and_sends_never_leave seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=stalled holder: reply 1 not eligible at the start of its passing check
scenario=replaced_holder_reply_and_sends_never_leave seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=stalled holder: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=restore_after_first_snapshot_excludes_replaced_work seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=restore_after_first_snapshot_excludes_replaced_work seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=restore_after_first_snapshot_excludes_replaced_work seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=restore_is_a_whole_prefix seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 200: reply 1 not eligible at the start of its passing check
scenario=restore_is_a_whole_prefix seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 352: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 2 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-c", epoch: 1 } let ticket 3 go, in file Some(2), on a read that reached the store before it
scenario=restore_is_a_whole_prefix seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 92: reply 1 not eligible at the start of its passing check
scenario=snapshots_stay_among_their_epochs_files seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 200: reply 1 not eligible at the start of its passing check
scenario=snapshots_stay_among_their_epochs_files seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 198: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 2 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 2 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=snapshots_stay_among_their_epochs_files seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 92: reply 1 not eligible at the start of its passing check
scenario=timer_give_up_is_recorded seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 83: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 3, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-g", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=timer_give_up_is_recorded seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 95: reply 1 not eligible at the start of its passing check
scenario=timer_give_up_is_recorded seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 85: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-g", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=timer_give_up_is_recorded seed=373 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 102: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-g", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=timer_is_delivered_on_one_node seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 202: reply 2 not eligible at the start of its passing check
scenario=timer_is_delivered_on_one_node seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 77: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-t2", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=timer_is_delivered_on_one_node seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 72: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-t1", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=timer_is_delivered_through_network_faults seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=timer_is_delivered_through_network_faults seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=timer_is_delivered_through_network_faults seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-t2", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=timer_is_delivered_while_set seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 160: reply 4 not eligible at the start of its passing check
scenario=timer_is_delivered_while_set seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 104: reply 1 not eligible at the start of its passing check
scenario=timer_is_delivered_while_set seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 83: reply 1 not eligible at the start of its passing check
scenario=timer_is_delivered_while_set seed=53 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 126: reply 1 not eligible at the start of its passing check
scenario=timer_is_delivered_while_set seed=58 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 103: reply 1 not eligible at the start of its passing check
scenario=timer_is_delivered_while_set seed=61 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 102: reply 1 not eligible at the start of its passing check
scenario=timer_is_delivered_while_set seed=154 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 134: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 3, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-t3", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=timer_is_delivered_while_set seed=193 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 90: reply 1 not eligible at the start of its passing check
scenario=timer_runs_with_no_faults_at_all seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=timer_runs_with_no_faults_at_all seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=timer_runs_with_no_faults_at_all seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-t2", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=wake_arrives_twice seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_arrives_twice seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-woken", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=wake_arrives_twice seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_burst_leaves_a_caller_room seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_burst_leaves_a_caller_room seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-due0", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=wake_burst_leaves_a_caller_room seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_follows_an_owner_change seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_follows_an_owner_change seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-woken", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=wake_follows_an_owner_change seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_lost_on_its_way_leaves_the_entry seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_lost_on_its_way_leaves_the_entry seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-woken", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=wake_lost_on_its_way_leaves_the_entry seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_past_a_peers_limit_goes_on_the_next_scan seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_past_a_peers_limit_goes_on_the_next_scan seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-due0", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=wake_past_a_peers_limit_goes_on_the_next_scan seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_to_a_node_that_just_died seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_to_a_node_that_just_died seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-woken", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=wake_to_a_node_that_just_died seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_to_a_stopped_owner seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check
scenario=wake_to_a_stopped_owner seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-woken", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=wake_to_a_stopped_owner seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=reply 1 not eligible at the start of its passing check

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `timer_is_delivered_through_network_faults` seeds 0,1: "only {"t1", "t3"} had a timer's setting answered: nothing te". Cause: a floor or a window the faults in waits now keep from being met (D: more workload; C: the weight).
