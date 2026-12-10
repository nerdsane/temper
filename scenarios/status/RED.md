# Red before green: an older life's upload past its signing

What `temper-v2 dst an_older_lifes_upload_past_its_signing_is_refused` printed at 6d5c9278c3, before the store refused a
write past its signature's expiry: an older life's upload, handed to the store past `UPLOAD_VALID` after it was signed,
landed (S-EVOLVE-03). The load-once scenario's red that was here went with that scenario: the look at each actor an older
life held is gone, and the fence's scenarios in older_life_late_write.rs stand for it (decision 226, Rita's cue,
a Forum post).

## An older life's upload past its signing lands (S-EVOLVE-03)

scenario=an_older_lifes_upload_past_its_signing_is_refused seed=0 commit=6d5c9278c39703066c1d470d366fe7bc2276b2d8 assertion=transition 14475: an upload the older life sent by 170664 ms landed at 291664 ms, past its signing's 60000 ms and twice the allowed 30000 ms skew: 1 of its files landed, so no fence a later life waits out bounds when an older life's write can land
scenario=an_older_lifes_upload_past_its_signing_is_refused seed=1 commit=6d5c9278c39703066c1d470d366fe7bc2276b2d8 assertion=transition 9540: an upload the older life sent by 115745 ms landed at 236745 ms, past its signing's 60000 ms and twice the allowed 30000 ms skew: 1 of its files landed, so no fence a later life waits out bounds when an older life's write can land
scenario=an_older_lifes_upload_past_its_signing_is_refused seed=2 commit=6d5c9278c39703066c1d470d366fe7bc2276b2d8 assertion=transition 13280: an upload the older life sent by 184018 ms landed at 305018 ms, past its signing's 60000 ms and twice the allowed 30000 ms skew: 1 of its files landed, so no fence a later life waits out bounds when an older life's write can land

## A write sent as a deploy is answered takes more than 1 s, fence or none (S-EVOLVE-03, Rita's bar)

What `temper-v2 dst a_deploy_during_the_fence_takes_a_write_within_a_second --seeds 16` printed at f40d61572d on the
warm pool, 1 December: 9 of 16 seeds over 1 s. Run again with the fence made 0, 6 of 16 were over (to 3.0 s), and with
the fence 0 and no restart at all, 11 of 16 (to 4.8 s). On all 16 the write ran under the deployed version while the
fence stood. So this red is the deploy-to-write path's on any node, not the fence's: the fence's own check is
a_deploy_during_the_fence_takes_a_write_before_its_answer.

scenario=a_deploy_during_the_fence_takes_a_write_within_a_second seed=0 commit=f40d61572d967854b44552dae0f290aca4f1f00a assertion=transition 14912: a write under deploy 6, sent as its answer came while node 1's 240000 ms fence stood, was told 200 after 2262 ms, not live and taking writes within 1000 ms of its commit
scenario=a_deploy_during_the_fence_takes_a_write_within_a_second seed=1 commit=f40d61572d967854b44552dae0f290aca4f1f00a assertion=transition 9862: a write under deploy 6, sent as its answer came while node 1's 240000 ms fence stood, was told 200 after 1099 ms, not live and taking writes within 1000 ms of its commit
scenario=a_deploy_during_the_fence_takes_a_write_within_a_second seed=2 commit=f40d61572d967854b44552dae0f290aca4f1f00a assertion=transition 13807: a write under deploy 6, sent as its answer came while node 1's 240000 ms fence stood, was told 200 after 4698 ms, not live and taking writes within 1000 ms of its commit
scenario=a_deploy_during_the_fence_takes_a_write_within_a_second seed=3 commit=f40d61572d967854b44552dae0f290aca4f1f00a assertion=transition 13791: a write under deploy 6, sent as its answer came while node 1's 240000 ms fence stood, was told 200 after 1341 ms, not live and taking writes within 1000 ms of its commit

## GET /status waits for the take-ups of a node's fresh life (S-CLUSTER-03)

What `temper-v2 dst a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors --seed 0 --seeds 3` printed at
aa90d50ca1, the scenario with the fix taken out, on the warm pool (warm-13), 1 December 2026. It exited 1: seeds 0 to 2
all failed the same way, the list's first ask of an asleep app's control actor waiting behind the held take-ups until its
time ran out. The run ends there, before the wait on the list (`?after=`), so these lines show nothing of that half. It
was run after the fix had landed (dcc7a84c3f, then b5b8c5ccd8), at the red's own commit, an ancestor of both
b5b8c5ccd8 and this one.

scenario=a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors seed=0 commit=aa90d50ca1d92b812a01b182085dfe94414eed0e assertion=transition 20387: node 1's GET /status was told 503 {"code":"unavailable"} after 66349 ms, not its status within 25000 ms, with 64 of 73 take-ups held: S-CLUSTER-03, a start that can't store its first snapshot delays nothing else
scenario=a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors seed=1 commit=aa90d50ca1d92b812a01b182085dfe94414eed0e assertion=transition 15569: node 1's GET /status was told 503 {"code":"unavailable"} after 68452 ms, not its status within 25000 ms, with 64 of 73 take-ups held: S-CLUSTER-03, a start that can't store its first snapshot delays nothing else
scenario=a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors seed=2 commit=aa90d50ca1d92b812a01b182085dfe94414eed0e assertion=transition 19162: node 1's GET /status was told 503 {"code":"unavailable"} after 67093 ms, not its status within 25000 ms, with 64 of 73 take-ups held: S-CLUSTER-03, a start that can't store its first snapshot delays nothing else

The waits on the list (`?after=`): what `temper-v2 dst a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors
--seed 0 --seeds 8` printed for seeds 1 and 6 at 33d7723c72, the scenario with the fix taken out, on the warm pool (job
v2-status-stall-20261201T042858Z-97889), 1 December 2026. It exited 1. On these two seeds waits on the list were held (3
and 4), its waits left 48 marks on each, and nodes asked control actors for them (17 and 7 asks). A take-up is counted
while one of those asks is out, which does not prove which ask caused it. The run ends in the phase under the faults, so
these lines show nothing of the 25 s bound. Seeds 0, 3, 4, 5 and 7 failed the same check, but on those no wait on the
list was held or left a mark: they show what its reads led to, and on seed 3 its waits' own shell asks and 3 take-ups.
Seed 2 failed on G-ACK at transition 84858 (trace 6968ecbf4bd69c1f), which is no evidence for this; v2-gack-seed100 has
it. 6a4a0822d1, the red before it (job v2-status-stall-20261201T041841Z-59340), showed waits on the list leading to shell
asks or take-ups on five seeds (1, 2, 3, 6 and 7), not the six 33d7723c72's message says. None of them left a mark.

scenario=a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors seed=1 commit=33d7723c72f9758afd9ce2a917d89cda26a626ec assertion=transition 110310: under the seed's faults, in 7936743 ms, reads of the status list were told {None: 5, Some(200): 8, Some(503): 115}, waits on it {None: 3, Some(200): 7, Some(503): 36}, and 3 more, on one that named app 6f975a03c365100fee98037f396bc42, were held: its reads led to LedTo { shell_asks: 140, marks: 0, node_asks: 0, take_ups: 150 }, its waits to LedTo { shell_asks: 103, marks: 48, node_asks: 17, take_ups: 69 }, and both asked 12 apps' actors (the first Some("td48f3ce7a954f0458dbd04ed6106a417-a0d4be8763d294d810ce2944d9aa2793d-control")); reads of that app's status were told {Some(200): 1}, waits on it {Some(200): 1, Some(503): 1}, and 1 more were held: its reads led to LedTo { shell_asks: 1, marks: 0, node_asks: 0, take_ups: 1 }, and its waits to LedTo { shell_asks: 2, marks: 1, node_asks: 1, take_ups: 0 }: S-CLUSTER-03, a status list takes up no actor
scenario=a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors seed=6 commit=33d7723c72f9758afd9ce2a917d89cda26a626ec assertion=transition 56242: under the seed's faults, in 5512479 ms, reads of the status list were told {None: 5, Some(200): 9, Some(503): 51}, waits on it {None: 4, Some(200): 9, Some(503): 12}, and 4 more, on one that named app 6f975a03c365100fee98037f396bc42, were held: its reads led to LedTo { shell_asks: 156, marks: 0, node_asks: 0, take_ups: 150 }, its waits to LedTo { shell_asks: 103, marks: 48, node_asks: 7, take_ups: 25 }, and both asked 12 apps' actors (the first Some("td48f3ce7a954f0458dbd04ed6106a417-a0d4be8763d294d810ce2944d9aa2793d-control")); reads of that app's status were told {None: 1, Some(200): 1, Some(503): 5}, waits on it {Some(200): 1}, and 1 more were held: its reads led to LedTo { shell_asks: 1, marks: 0, node_asks: 0, take_ups: 1 }, and its waits to LedTo { shell_asks: 0, marks: 1, node_asks: 1, take_ups: 0 }: S-CLUSTER-03, a status list takes up no actor
scenario=a_new_version_takes_writes_within_a_second_while_its_store_is_slow seed=1 commit=2232e1b672cbdc4841ff867150aa13c705761803 assertion=transition 301989: version 1, Committed at 6, took no write within 40000 ms (0 tries, the last told 503 {"code":"unavailable"}); node 1 (boot 581): loaded Some(1), board ["counts:", "pointer"]; node 2 (boot 543): loaded Some(2), board []; node 3 (boot 523): loaded Some(0), board []; node 4 (boot 483): loaded Some(0), board []

A request answered after its node's process ended (the suite's front, DST-FINDINGS 315): what `temper-v2 dst
a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors --seed 0 --seeds 4` printed for seeds 1 to 3 at
909580b6d6, the judge with the front unfixed, on the warm pool (job v2-status-stall-20261201T060813Z-9749), 1 December
2026. It exited 1. Seed 0 failed the same way, and has no line here: with the fix it says "nothing tested", as main did.

scenario=a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors seed=1 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=transition 10741: a_request_is_answered_in_its_nodes_life () broke: try 111 at node 1's front, GET /status, was answered 503 after its node's process ended: it went to process Some(3) of the node, and None was up when it was answered
scenario=a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors seed=2 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=transition 13335: a_request_is_answered_in_its_nodes_life () broke: try 152 at node 2's front, GET /status?after=b8b39ff444a4e8f3bd541dd3734993c64e3b435270e619524cf217fbd4152812, was answered 503 after its node's process ended: it went to process Some(1) of the node, and None was up when it was answered
scenario=a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors seed=3 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=transition 13044: a_request_is_answered_in_its_nodes_life () broke: try 151 at node 2's front, GET /status, was answered 503 after its node's process ended: it went to process Some(1) of the node, and None was up when it was answered

## A restarted node's write waits behind another app's starts that wait for their pointer (S-CLUSTER-03)

What `temper-v2 dst a_write_is_answered_while_other_apps_wait_for_their_pointers --seed <n>` printed for seeds 0 to 3
at 60e84bacc9 on the warm pool (job v2-restart-writes-20261201T161959Z-15684), 1 December 2026, task
t-v2-writes-dead-after-restart: each exited 1. The 72 woken counters of the app whose pointer the node had not adopted
took the 64 places it loads in and waited in their activation hooks for that pointer; the write to the served app's new
counter, sent a second later, was answered only once the 30 s hook limit had cut those 64 off, as on a production node at
13:34-13:37Z (a Forum post). The run at 882e24ab8a before it (job v2-restart-writes-20261201T142908Z-62153)
failed all four seeds too but its file was not formatted, so no line here comes from it.

scenario=a_write_is_answered_while_other_apps_wait_for_their_pointers seed=0 commit=60e84bacc99a0d68d4631bd400b0d8959c03a204 assertion=transition 19920: node 1's write to a new counter of app 87b288dde36d60583cdfb1488eaa855a, whose pointer it had adopted, was told 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a87b288dde36d60583cdfb1488eaa855a-Counter-after-the-wakes","position":0,"chain_head":"","bundle":"f260d0b384881aa96edd28551b91912ce82f3b352250ed9816ad6b69075d3e51","mark":"recorded"} after 32172 ms, not done within 20000 ms, sent as 72 counters of app 1262ff49a05b7e13748be9fe5a79a7be were woken there before it had that app's pointer (64 load at once): of app 1262ff49a05b7e13748be9fe5a79a7be's 72 woken starts 0 ready, 8 starting, 0 failed (the first None), 64 with no place (woken, so cut off or never taken up): S-CLUSTER-03, an app whose pointer a node has yet to adopt delays no other app
scenario=a_write_is_answered_while_other_apps_wait_for_their_pointers seed=1 commit=60e84bacc99a0d68d4631bd400b0d8959c03a204 assertion=transition 15255: node 1's write to a new counter of app 87b288dde36d60583cdfb1488eaa855a, whose pointer it had adopted, was told 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a87b288dde36d60583cdfb1488eaa855a-Counter-after-the-wakes","position":0,"chain_head":"","bundle":"f260d0b384881aa96edd28551b91912ce82f3b352250ed9816ad6b69075d3e51","mark":"recorded"} after 32154 ms, not done within 20000 ms, sent as 72 counters of app 1262ff49a05b7e13748be9fe5a79a7be were woken there before it had that app's pointer (64 load at once): of app 1262ff49a05b7e13748be9fe5a79a7be's 72 woken starts 0 ready, 8 starting, 0 failed (the first None), 64 with no place (woken, so cut off or never taken up): S-CLUSTER-03, an app whose pointer a node has yet to adopt delays no other app
scenario=a_write_is_answered_while_other_apps_wait_for_their_pointers seed=2 commit=60e84bacc99a0d68d4631bd400b0d8959c03a204 assertion=transition 18731: node 1's write to a new counter of app 87b288dde36d60583cdfb1488eaa855a, whose pointer it had adopted, was told 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a87b288dde36d60583cdfb1488eaa855a-Counter-after-the-wakes","position":0,"chain_head":"","bundle":"f260d0b384881aa96edd28551b91912ce82f3b352250ed9816ad6b69075d3e51","mark":"recorded"} after 31594 ms, not done within 20000 ms, sent as 72 counters of app 1262ff49a05b7e13748be9fe5a79a7be were woken there before it had that app's pointer (64 load at once): of app 1262ff49a05b7e13748be9fe5a79a7be's 72 woken starts 0 ready, 8 starting, 0 failed (the first None), 64 with no place (woken, so cut off or never taken up): S-CLUSTER-03, an app whose pointer a node has yet to adopt delays no other app
scenario=a_write_is_answered_while_other_apps_wait_for_their_pointers seed=3 commit=60e84bacc99a0d68d4631bd400b0d8959c03a204 assertion=transition 18866: node 1's write to a new counter of app 87b288dde36d60583cdfb1488eaa855a, whose pointer it had adopted, was told 200 {"actor":"teaca29d548843eae4646f3be4859ff31-a87b288dde36d60583cdfb1488eaa855a-Counter-after-the-wakes","position":0,"chain_head":"","bundle":"f260d0b384881aa96edd28551b91912ce82f3b352250ed9816ad6b69075d3e51","mark":"recorded"} after 31898 ms, not done within 20000 ms, sent as 72 counters of app 1262ff49a05b7e13748be9fe5a79a7be were woken there before it had that app's pointer (64 load at once): of app 1262ff49a05b7e13748be9fe5a79a7be's 72 woken starts 0 ready, 8 starting, 0 failed (the first None), 64 with no place (woken, so cut off or never taken up): S-CLUSTER-03, an app whose pointer a node has yet to adopt delays no other app
