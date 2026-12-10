# Red before green: the lists unit

Each line is what `temper-v2 dst` printed on the red commit, before the index actor, its feed and the held read
existed (lists answered `list_not_served`, a read past its record's position answered `position_not_reached` at once).
Run on Track B's build sandbox (Tensorlake `v2-index-build`, Ubuntu 24.04, 16 CPUs), 21 November 2026.

## A list against single reads (S-READ-02)

scenario=lists_match_single_reads seed=4 commit=85231ff8fc3b2f56e9f5f003c49542a168e3f624 assertion=transition 48720: in 12 rounds the list never caught up with the single reads: a page of the list was not answered in round 11

## A wait held until its move (S-WORK-04)

scenario=a_wait_answers_the_move_it_waits_for seed=4 commit=85231ff8fc3b2f56e9f5f003c49542a168e3f624 assertion=transition 22431: while nothing moved ww-4, its wait was told 7 times in 20418 ms that position 1 is not reached, more than 3: a wait that polls

## Again on the formatted files (21 November 2026, W-kernel-a, Tensorlake v2-kernel-build)

The two files were formatted as rustfmt has them at 56b6cb4d, on this red line before the index code, so each
scenario's file at green is the one these lines failed on.

scenario=lists_match_single_reads seed=4 commit=56b6cb4d2aff66b6938ce930224bd5331f34ae8f assertion=transition 48720: in 12 rounds the list never caught up with the single reads: a page of the list was not answered in round 11

scenario=a_wait_answers_the_move_it_waits_for seed=4 commit=56b6cb4d2aff66b6938ce930224bd5331f34ae8f assertion=transition 22431: while nothing moved ww-4, its wait was told 7 times in 20418 ms that position 1 is not reached, more than 3: a wait that polls

## Review rv-3be0f6e3, and a list catching up from the logs (S-READ-04, DST-FINDINGS 238)

Run on v2-index2's build sandbox (Tensorlake, Ubuntu 24.04, 16 CPUs), 21 November 2026, at d82fe836: the lists
scenarios set up before the faults, judged on what must always hold under them, and asked to catch up only after them
(Sim::quiet; approved by Sesh and Rita, hub chat, 21 November 2026), on main's index (de2db938), before the index
code. Seeds 0-7 of each. Not recorded, since each fails at green for a class of its own, not the index's:
lists_match_single_reads seed 2 (green: DST-FINDINGS 229, the audit's rule B, as seed 7 here) and seed 7;
a_list_catches_up_with_no_move_left seed 2 (green: door_holds at the run's end, an index log left unread by a disk I/O
error, the class scenarios/suite/RED.md holds for commits_and_logs_hold_through_a_storm). a_wait_answers_the_move_it_waits_for
passes seeds 0-7 here: main's code never takes a lapse for a poke, so the tightening has no red of its own; its red
lines above stand.

scenario=lists_match_single_reads seed=0 commit=d82fe8362993da422253c7239eec20a046cdb7ce assertion=transition 142296: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-0-4", "")] behind after round 23

scenario=lists_match_single_reads seed=1 commit=d82fe8362993da422253c7239eec20a046cdb7ce assertion=transition 155147: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-1-11", ""), ("lw-1-38", "")] behind after round 23

scenario=lists_match_single_reads seed=3 commit=d82fe8362993da422253c7239eec20a046cdb7ce assertion=transition 154387: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-3-0", ""), ("lw-3-1", ""), ("lw-3-7", ""), ("lw-3-11", ""), ("lw-3-12", "")] behind after round 23

scenario=lists_match_single_reads seed=4 commit=d82fe8362993da422253c7239eec20a046cdb7ce assertion=transition 243220: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-4-3", ""), ("lw-4-11", ""), ("lw-4-12", ""), ("lw-4-38", ""), ("lw-4-39", ""), ("lw-4-40", ""), ("lw-4-41", "")] behind after round 23

scenario=lists_match_single_reads seed=6 commit=d82fe8362993da422253c7239eec20a046cdb7ce assertion=transition 104992: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-6-7", ""), ("lw-6-13", ""), ("lw-6-14", ""), ("lw-6-15", "")] behind after round 23

scenario=a_list_catches_up_with_no_move_left seed=1 commit=d82fe8362993da422253c7239eec20a046cdb7ce assertion=transition 62228: in 900000 ms after the faults ended, with no move left, the list never caught up with the single reads: round 65: ["cw-1-0: listed at 0, read at 1", "cw-1-3: not listed, read at 1"]

scenario=a_list_catches_up_with_no_move_left seed=3 commit=d82fe8362993da422253c7239eec20a046cdb7ce assertion=transition 55922: in 900000 ms after the faults ended, with no move left, the list never caught up with the single reads: round 56: ["cw-3-3: listed at 0, read at 1", "cw-3-5: listed at 0, read at 1"]

scenario=a_list_catches_up_with_no_move_left seed=4 commit=d82fe8362993da422253c7239eec20a046cdb7ce assertion=transition 108247: in 900000 ms after the faults ended, with no move left, the list never caught up with the single reads: round 97: ["cw-4-1: listed at 0, read at 1", "cw-4-2: not listed, read at 1", "cw-4-3: not listed, read at 1", "cw-4-4: listed at 0, read at 1"]

scenario=a_list_catches_up_with_no_move_left seed=6 commit=d82fe8362993da422253c7239eec20a046cdb7ce assertion=transition 35173: in 900000 ms after the faults ended, with no move left, the list never caught up with the single reads: round 50: ["cw-6-1: not listed, read at 1"]

## A pinned ref names one commit (U-SOURCE-01, decision 190)

21 November 2026, W-source, Tensorlake build sandbox. Before the node read `x-temper-source`, a ref naming a branch
went on to the door as if it were not there. Seeds 0 to 5 all failed on this assertion at 79a86f8c, the scenario's
last form (an earlier line at fe979e82 was taken before it asked the install path for a deploy, and is replaced).

scenario=a_pinned_ref_names_one_commit seed=4 commit=79a86f8cd486ec0474c5f8847dd94d238fe9d0ef assertion=transition 16683: a pinned ref naming a branch, not a commit's id was answered 401, not refused malformed_source: {"code":"no_credential"}

21 November 2026, W-index (v2-index2), Tensorlake build sandbox. Before a pass recorded the place an actor answered
from, it kept the place as it had listed it, so the snapshot of its own take-up read as newer at the next start and it
took every wait up again. Seed 0 failed on this assertion at a677750c; seed 1 passed (its first start's pass took none
of them up).

scenario=a_pass_after_a_restart_asks_only_what_moved seed=0 commit=a677750c2305fcad37cb89ba11c6e9452635c89f assertion=transition 22171: after start 1, with no move since the last, a pass took up 5 of the 5 waits again: rw-0-0 (epoch Some(3) to Some(5)), rw-0-1 (epoch Some(3) to Some(5)), rw-0-2 (epoch Some(2) to Some(4)), rw-0-3 (epoch Some(2) to Some(4)), rw-0-4 (epoch Some(2) to Some(4))

23 November 2026, W-hotpath (v2-hotpath), Tensorlake box gj1h74bto35at6j47x8mo. Before a node whose start of an app's
index ended well began that index's passes then (DST-FINDINGS 252), a list that took the index up after a late start
waited for the next pass, five minutes on. Recorded at 252's red, 1ba33d0d28, whose restarts.rs is main's, seeds 0-7:
0, 2, 4 and 5 passed.

scenario=a_pass_after_a_restart_asks_only_what_moved seed=1 commit=1ba33d0d28919ec3fe814db480c07c12525e0989 assertion=transition 21438: a list took the index up after the late start, and in 70000 ms no pass caught it up with rw-1-late's single read: rw-1-late listed at 0 as {"created":1417992,"lapses":0,"pokes":0,"status":"Waiting","updated":1417992}, read at 1 as {"created":1417992,"lapses":0,"pokes":0,"status":"Settled","updated":1418813}
scenario=a_pass_after_a_restart_asks_only_what_moved seed=3 commit=1ba33d0d28919ec3fe814db480c07c12525e0989 assertion=transition 23157: a list took the index up after the late start, and in 70000 ms no pass caught it up with rw-3-late's single read: rw-3-late listed at 0 as {"created":1525580,"lapses":0,"pokes":0,"status":"Waiting","updated":1525580}, read at 1 as {"created":1525580,"lapses":0,"pokes":0,"status":"Settled","updated":1525902}
scenario=a_pass_after_a_restart_asks_only_what_moved seed=6 commit=1ba33d0d28919ec3fe814db480c07c12525e0989 assertion=transition 15664: a list took the index up after the late start, and in 70000 ms no pass caught it up with rw-6-late's single read: rw-6-late listed at 0 as {"created":1569491,"lapses":0,"pokes":0,"status":"Waiting","updated":1569491}, read at 1 as {"created":1569491,"lapses":0,"pokes":0,"status":"Settled","updated":1569491}
scenario=a_pass_after_a_restart_asks_only_what_moved seed=7 commit=1ba33d0d28919ec3fe814db480c07c12525e0989 assertion=transition 25497: a list took the index up after the late start, and in 70000 ms no pass caught it up with rw-7-late's single read: rw-7-late listed at 0 as {"created":1482854,"lapses":0,"pokes":0,"status":"Waiting","updated":1482854}, read at 1 as {"created":1482854,"lapses":0,"pokes":0,"status":"Settled","updated":1482854}

21 November 2026, W-index (v2-index2), Tensorlake build sandbox. Before a commit of places counted toward the next
checkpoint, five starts with a read of each wait wrote 64 entries of places after the index's first checkpoint, which
held 16, and no checkpoint came. Seeds 0 to 3 all failed on this assertion at ced659e2 (DST-FINDINGS 249).

scenario=an_index_checkpoints_its_places_too seed=0 commit=ced659e2fa529e06b5b9106d5272f3009dc9d140 assertion=transition 36542: after 5 starts the commits after the index's checkpoint at 0, all but the last, write 64 entries, and a checkpoint now would hold 16: the next take-up of the index folds more than a checkpoint would (10 commits in its log)

21 November 2026, W-index (v2-index2), Tensorlake build sandbox. Before an index was never told on nothing at the
door, a list after every wait was read following a restart answered an empty page, right after the reads and past the
start's first pass and one period, and no node took the index up. Seeds 0 to 3 all failed on this assertion at
fcae991c (DST-FINDINGS 250).

scenario=a_list_after_reads_lists_what_is_stored seed=0 commit=fcae991c5b3133d30a435879905890e218f65aed assertion=transition 18864: after a restart and a read of each of the 8 settled waits, a list past the start's first index pass and one period leaves out 8 of them (lr-0-0, lr-0-1, lr-0-2, lr-0-3, lr-0-4, lr-0-5, lr-0-6, lr-0-7): it answered {"rows":[],"several_actors":true}, and the list right after the reads {"rows":[],"several_actors":true}

22 November 2026, W-SPEC-LOG-10 (v2-index2), Tensorlake build sandbox. Before an index took out its log before its
latest checkpoint, 24 starts with a list, a read of each wait and the index's passes left every commit since the first in
the bucket, 55 to 81 of them before the latest checkpoint, writing 518 to 566 entries against a ceiling of 178 to 192.
Seeds 0 to 3 all failed on this assertion at ea4a0eae02, the scenario's last form: a checkpoint every 10 times what an
index holds, over 24 starts (DST-FINDINGS 255). The earlier line at b7ee628462, taken at twice and over 5 starts, is
replaced. At the same commit an_index_checkpoints_its_places_too passed seeds 0 to 3: its bound scales with the trigger.

scenario=an_index_keeps_no_log_before_its_checkpoint seed=0 commit=ea4a0eae0255819fb62be8a4327f971dedaa9c53 assertion=transition 126231: after 24 starts the index's log in the bucket keeps 68 commits before its latest checkpoint at 68 (first Some(0)), and its 69 commits write 534 entries, against a ceiling of 192: 1 + 10 times the 16 a checkpoint holds and the last commit's 16

22 November 2026, W-index (v2-index2), Tensorlake build sandbox. Before a node told its index's take-ups and the rounds
of its passes, five starts with a list, a read of each wait and the index's passes left no view told by any node: no
take-up under any epoch and no round. Seeds 0 to 3 all failed on this assertion at 9b3c4075b2, the scenario's last form,
which reads the typed views a node tells (an earlier line at ae6658682e read lines a node said, and is replaced)
(DST-FINDINGS 258).

scenario=a_node_says_its_index_passes seed=0 commit=9b3c4075b28dab81527489e18ee8d03c4c2c4cf9 assertion=transition 36542: after 5 starts the nodes told 0 views in all: the index teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-index taken up under 0 epochs ({}), against 5 starts, and 0 rounds of its passes, 0 unreadable and 0 whose counts do not hold together

Seeds 1 and 2 of the scenario's earlier form, five starts, failed the same way at main 3c86d2ed29 (60-dst on box
anopqear8xq5pqdb7htq6, v2-baseline's landing gate, 22 Nov: 11 and 14 commits kept before the latest checkpoint), as the
line at b7ee628462 did. That form is the one this line replaces, and its fix is this landing's (DST-FINDINGS 255).

## Three lists scenarios fail on a clean tree past the seeds they were fixed on (S-READ-02, U-SOURCE-01, S-WORK-04)

At dstc-combo c3f2de2070 (on main 8acec83d45) v2-dst-claims ran each of these three scenarios on all 200 of
checks/dst-seeds' seeds on the clean tree (box 8m9cqv9bauiahzuobwec7, 22 Nov), and `temper-v2 dst <scenario> --seed
<n>` at that commit printed the lines below, the first three red seeds of each. lists_match_single_reads fails seeds
54, 76, 81, 86, 100 and 138, each with the list never catching up with the single reads after the faults end: the class
6f351c5805 (finding 238) fixed for seeds 0-7, DST-FINDINGS 262, owner v2-index2. Its file changed in the merge of main
0bd69c0a28, so its lines were recorded again at that merge, ed139a40e7 (box pdpaul1od0otn8xtlqksu, 22 Nov), where it
fails seeds 54, 76, 100, 121, 126, 136, 138 and 186 of the 200, by the same assertion. The file changed again in
88c73c810a, so 50-ledger counted none of those lines, and they were recorded again at main 1d18b3197f (box
kqm5r0yac3e1rxtskqg7i, 22 Nov), where `temper-v2 dst lists_match_single_reads --seed <n>` fails seeds 54, 76 and 100
by the same assertions and passes 0, 1, 3, 4 and 6. a_pinned_ref_names_one_commit failed seed 180 only there, where a
pinned ref naming a commit's id cut short was answered 503 by the runtime instead of being
refused malformed_source: DST-FINDINGS 261, which v2-kernel's combo (77e1f89be6) closed. That combo also gave the
scenario a new assertion, which failed 27 of the 200 seeds at dstc-combo 80ac4f485d (main 77e1f89be6's code), a
deploy asked again under its own key not told its proposal and its ref: DST-FINDINGS 277, owner v2-kernel, closed by its
fix (green on all 200), which put its waiting plant back in plants/. a_wait_answers_the_move_it_waits_for fails seeds 52 and 115, where
a quiet wait is answered Lapsed with no poke: DST-FINDINGS 265, owner v2-index2. Its timer lapsed between the held read's
stretch and the poke; at 4122894c80 a wait answered lapsed or closed with no poke is judged on that answer (its poke
finds no move left, and a read once caught up finds it there), and on box edei12hbond4nva7mu404 (23 Nov) the scenario
passes all 200 seeds, where at bd6e81c8dc it fails 52 and 115 by the assertion below, and its plant is caught. A plant of a scenario that is red on the clean tree
cannot be caught, so each plant below waits out of plants/ until the push that makes its scenario green on all 200
seeds, which puts it back (focus-temper-v2, a Forum post):

scenario=lists_match_single_reads seed=54 commit=1d18b3197f9288e691a1a1915f30fb144d9709fb owner=v2-index2 assertion=transition 144790: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-54-69", ""), ("lw-54-70", ""), ("lw-54-71", ""), ("lw-54-72", "")] behind after round 23

scenario=lists_match_single_reads seed=76 commit=1d18b3197f9288e691a1a1915f30fb144d9709fb owner=v2-index2 assertion=transition 603003: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-76-59", ""), ("lw-76-60", ""), ("lw-76-61", "")] behind after round 23

scenario=lists_match_single_reads seed=100 commit=1d18b3197f9288e691a1a1915f30fb144d9709fb owner=v2-index2 assertion=transition 252204: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-100-35", ""), ("lw-100-55", ""), ("lw-100-57", ""), ("lw-100-63", ""), ("lw-100-64", ""), ("lw-100-66", "")] behind after round 23

scenario=a_wait_answers_the_move_it_waits_for seed=52 commit=c3f2de20704ea002c7a9f38ccf528f30e6ffc9d0 owner=v2-index2 assertion=transition 34781: the wait on ww-52-quiet was answered without its poke: Some(0) pokes at the first read, Some(0) in the answer, Lapsed: {"actor":"teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-ww-52-quiet","position":1,"chain_head":"261b0218b19824f5c24bfeb8dfa6496f45328c329d26b6a11c7156fd449301a0","bundle":"ed0ee2dc09bb1edf16c024e4cb75e941b58eee46804da6c46d30088fb420fe1d","fields":{"created":2243069,"lapses":1,"pokes":0,"status":"Lapsed","updated":2273969}}

scenario=a_wait_answers_the_move_it_waits_for seed=115 commit=c3f2de20704ea002c7a9f38ccf528f30e6ffc9d0 owner=v2-index2 assertion=transition 32766: the wait on ww-115-quiet was answered without its poke: Some(0) pokes at the first read, Some(0) in the answer, Lapsed: {"actor":"teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-ww-115-quiet","position":1,"chain_head":"f05dddc579a996ef2d1642eeea1dbdbafc45285515aac6f94d35ffaacdc0815d","bundle":"ed0ee2dc09bb1edf16c024e4cb75e941b58eee46804da6c46d30088fb420fe1d","fields":{"created":748714,"lapses":1,"pokes":0,"status":"Lapsed","updated":778933}}

At 6f471ca59a (on main aac5fce6d0) a wait a read found lapsed or closed is judged on that read in later rounds, so a
round's reads stay within a wait's 30 s timer: at main a round after the faults read every wait the run had opened and
took 45-60 s of the run's clock, so every wait it kept waiting lapsed between its list and its read and no round could
be caught up (seed 118: the index fed and folded each lapse; box c70p1zcu4irup1zeh9u44). There, on box
m9suprsykx6adctdfdz4f, `lists_match_single_reads` passes 198 of the 200 seeds (main 8ac7f5c1a6: 191; seeds 54, 76, 97,
100, 107, 118, 121, 126 and 186 now pass) and fails 38 and 154, each by `door_holds` at the run's end: a judge's read of a
wait's log on node 2 met a disk I/O error and that copy was never read again, the class scenarios/suite/RED.md holds for
Sesh (commits storm seeds 30, 48, 50 and 116), which this scenario's new schedule moved those seeds onto. With the unread guard (v2-host/dst-suite-unread-guard 74d02e4fa2) merged
on 3b6ce42536, seed 38 passes and 154 still fails by the same line; the guard alone passes 154 (box jr2g9q92qp15wc8crqkb1,
23 Nov, owner-effect probes on a scratch build). Seed 154's Wait-lw-154-0 on node 2: restored at epoch 5 (step 25394),
unloaded "deadline elapsed" (28855), a read of node 2's disk failed (29649), restored at epoch 6 (32817), the node
stopped "lease expired" (35132), failed its start probe three times, and was lost with its disk (35685), with no lease or
move of node 2 after that to the run's end (72048); node 4 holds the actor from epoch 7 (37368) to epoch 10. Node 2
never unloaded the copy as "storage failed", so the guard keeps it: the lease-lapse class of commits storm 116, which
needs-sesh asks of Sesh ("Unread rule, second class"), and the rule proposed there (a copy whose node stopped and whose
actor another node then holds at a later epoch) clears it: Rita said yes (23 Nov), and v2-dst-suite landed it as
bc22253f47. Resolved there: at 8b54221452 (this unit on main bc22253f47, box vz2tmrdq6qc0ij14pzggz, 23 Nov)
`lists_match_single_reads` and `a_wait_answers_the_move_it_waits_for` pass all 200 seeds each, and both waiting plants
come back to plants/ caught: S-READ-02/a-pass-feeds-nothing (seed 0, the list never catching up; by hand at 6f471ca59a
it failed 12 of seeds 0-29 where the clean tree passed all 30) and S-WORK-04/a-read-past-its-position-is-not-held
(seed 0, a wait that polls).

scenario=lists_match_single_reads seed=38 commit=6f471ca59a owner=v2-index2 assertion=transition 315244: door_holds () broke at the run's end: teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-lw-38-6 on node 2: its log never read again before the run's end, so the writes it holds were never asked of the door: disk I/O error (1 log(s) unread in all)

scenario=lists_match_single_reads seed=154 commit=6f471ca59a owner=v2-index2 assertion=transition 72048: door_holds () broke at the run's end: teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-lw-154-0 on node 2: its log never read again before the run's end, so the writes it holds were never asked of the door: disk I/O error (1 log(s) unread in all)

At 0221c31d81 and 521eaa3bbd (v2-host/advance-clock-waits-3: the sim's Advance stops at a node's next clock wait and at
a step on the wire; merged with main 8f465bee18; boxes zow2g5zbh2gu9otyoqzr6 and 3wp59rwotjiaawvpve2ef, 24 Nov) seed 76
is red in another class: a failed rows ask that waits a whole index pass, latent at main. lw-76-4, -6 and -9 are Lapsed
at position 1 and the list holds each at 0, Waiting, with no move left to feed them. The one catch-up pass that asked
them (temper-host node_task.rs catch_up) ran at ~6,281,000 ms, as the quiet phase restarted nodes 2 and 4; all three
rows asks failed, and catch_up leaves a failed ask for the next pass, INDEX_PASS_EVERY (300 s) later, due ~6,580,000
ms, past the scenario's last round (~6,556,000 ms). A failed feed is asked again after INDEX_FEED_AGAIN_AFTER (500 ms).
At main the same asks succeeded within the rounds. One retry rule for the index's asks: t-v2-index-pass-retry (focus,
Forum a Forum post).

scenario=lists_match_single_reads seed=76 commit=521eaa3bbd0c46b68be7cef5316d38f99ffcd0b9 owner=v2-wake assertion=transition 504228: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-76-4", ""), ("lw-76-6", ""), ("lw-76-9", "")] behind after round 23

scenario=an_index_of_an_app_started_with_is_heard_with_no_pointer seed=0 commit=55deb00f8478d88b87b25f29f67dd87be14e8d29 assertion=a node started with t00000000000000000000000000000001-a00000000000000000000000000000001- and no pointer serves []

scenario=a_pointer_adopted_after_a_take_up_wakes_the_index_s_pass seed=0 commit=55deb00f8478d88b87b25f29f67dd87be14e8d29 assertion=the board's adopting its app's pointer left the work asleep, its index's take-up kept

## A word found in any text field (S-READ-02, task t-v2-search-across-fields, 24 November 2026)

On the red commit the old grammar reads `*` as one plain field, so `contains(*, 'Word')` is refused `unknown_property`
naming `*`, and `contains((line0, line3, line6), 'Word')` is not in the grammar, so it is refused `bad_query_value`; the
17-comparison filter parses and is refused `filter_past_its_bounds` for its length, as at the fix.

scenario=a_word_is_found_in_any_text_field seed=0 commit=204903a0c2e5c978d3c17ab21ce53f90af4966e0 assertion=transition 22072: the list contains((line0, line3, line6), 'Word') and status eq 'Settled' answered 400: {"code":"bad_query_value","names":"$filter"}

## A search of every field reads only text fields (S-READ-02, task t-v2-search-across-fields, 25 November 2026)

On the red commit the old grammar reads `*` as one plain field, so `contains(*, 'Word')` is refused `unknown_property`
naming `*` (or, by a node that holds no description yet, `not_a_text_field` naming `*` from the index); the search of
`pokes`, `contains(pokes, '0')`, is refused `not_a_text_field` naming `pokes` there as at the fix, and is judged first
in each round, so the run fails on the first `*` list. With v2-wake's plant every-text-field-takes-every-indexed-field
in the green code, `*` names the wait's indexed int field `pokes` beside its text fields, and the index refuses the
first `*` list `not_a_text_field` naming `pokes`. Were the index also to search `pokes` and read its `0` as text,
`contains(*, '0')` would list the waits whose `pokes` alone renders `0`, which the scenario names as `*` finding a wait
by its pokes; a door that answered `contains(pokes, '0')` with anything but that refusal fails the round's search of
it.

scenario=a_search_of_every_field_reads_only_text_fields seed=0 commit=106bd77ad7aa4e21c863fa65427ee09e22e58cd5 assertion=transition 17494: the list contains(*, 'Word') and status eq 'Settled' answered 400: {"code":"unknown_property","names":"*"}

## An evolved app's module answers on a node that took the app up before it had one (S-EVOLVE-10, task t-v2-evolve-free, 27 November 2026)

On a production node, 27 November 2026, every module call of TemperPaw after its evolves ended `CouldNotCall` with nothing run: a
node loaded an app's doors and modules once in its life, the first time a commit of one of the app's actors was
confirmed there, and never those of a bundle the app served after (`OutsideWork::heard`, which pushed an app's work only
while it had none). The scenario deploys held-first's counter, starts 16 counters under it, so the nodes their moves run
on take the app up under that version, waits for it to be adopted, deploys the pager over it with its calling module,
waits for that adoption, and asks 16 pages. On the red commit, seed 5, every page ends `Failed` (the module call found
no module loaded on the node's held-first work); seed 7 reads the same. With the fix (the app's work follows the bundle
its adopted pointer names, the board's Pointer row) all 16 pages answer on seeds 0 to 15.

scenario=an_evolved_apps_module_answers_on_a_running_node seed=5 commit=d7d0a3f0cba9ff739ee522ae386d796d633d724e assertion=the module the second version added did not answer on a node that took the app up under the first: page 0 reads "Failed"

With the fix, the scenario is red on seed 30 of checks/dst-seeds' 200 (at 7e7f9530b3, then d725d13a2e and at the combined
evolve-free and seed35-c head 3292075c37, trace b002d00a9e686f33), in a class of its own, not the evolved module's: it
fails `door_holds` at the run's end on Page-evolved-1's log, which a disk I/O error (FailReads on node 3) left unread on
node 3. A probe of `World::let_go_for_good` at 3292075c37 (warm job 81790, 28 Nov) puts it in the class
scenarios/suite/RED.md holds for Sesh with commits storm seed 116, a crash and not a stop: node 3 held the page at
epochs 2 to 8, was down (Crash(3), fault 44175) at epoch 8, and node 2 claimed it at epoch 9 and holds it at epoch 12 at
the run's end; node 3 is up then with no copy, `let_go_damaged` is false and `left_on_stop` is None, so neither of
Rita's 23 Nov rules lets that copy go and no settle can read it again. Whether a crash counts as a stop is Rita's
question (focus, Forum a Forum post); `lists_match_single_reads` meets the class on seeds 38 and 154 above. Seeds
28, 29 and 31 to 34 pass at 3292075c37. Placed by focus (Forum a Forum post), not evolve-free's bug nor
v2-dst-real's settle gap (a Forum post). (Seed 35 was red there too: DST findings 296, fixed by seed35-c.)
The same class, one row for the hub (focus, Forum a Forum post item 1): v2-dst-real's stronger storm meets it
at e7cf4d19a4 (probe at the end of settle, warm job 22932; both seeds pass at main 2a48059b22). Each is a copy on a
node that neither owns nor holds the actor, left with no let-go recorded, while the owner serves it at a later epoch:
commits_and_logs_hold_through_a_storm seed 17 (transition 86952, Counter-n3's copy on node 2, up, no place, not
damaged; node 3 owns it at epoch 2; restore_these asked twice, at 86857 and 86908, and the copy stayed unread) and
tenants_and_sign_in_hold_through_a_storm seed 43 (transition 108961, Runner-r0's copy on node 4, up, no place, its disk
damaged but let_go_damaged false; node 1 owns it at epoch 6; restore_these asked twice, at 108926 and 108945), each
`door_holds () broke at the run's end: ... its log never read again before the run's end ...: disk I/O error (1 log(s)
unread in all)` (Forum a Forum post).
commits_and_logs_hold_through_a_storm seed 46 joins the row by another judge (focus, Forum a Forum post;
v2-dst-real's lines, a Forum post): at 48d9128a63, transition 28763, trace 989e6a9c23cf519a, `a_log_has_no_gap ()
broke at the run's end` on the control's log on node 3, kept unread since node 3 read back 5 rows of the 6 it was
written. A print-only probe at the end look (warm job 61552) finds the control's bucket log rebuilt with 6 rows at
positions 0 to 5 and no gap, the 4 positions told committed (last 5) all there, node 2 serving it at epoch 11 with those
6 rows, and node 3 with no place for it: restored and served right, while the judge keeps a refused copy on a non-owner
node that no longer has a place for it. It is red on the same line at 5c7836b02a and e49e156586 (warm job 6137), so it
predates the harness change that exposed the read-back class.

scenario=an_evolved_apps_module_answers_on_a_running_node seed=30 commit=3292075c377b0d69957498deda10bbd42c34eca4 owner=Sesh assertion=transition 51048: door_holds () broke at the run's end: teaca29d548843eae4646f3be4859ff31-a1262ff49a05b7e13748be9fe5a79a7be-Page-evolved-1 on node 3: its log never read again before the run's end, so the writes it holds were never asked of the door: disk I/O error (1 log(s) unread in all)

## An actor's log bounded by its bytes too, index and record actor (S-READ-09, S-COMMIT-03, task t-v2-actor-db-cap, 27 November 2026)

On the red commit an index makes its next checkpoint due by the entries written since its last one alone, so the
jots' index takes one checkpoint at its take-up and then 24 commits of a 16 KiB copy each, 23 times its checkpoint's row
in bytes; and a record's actor never takes out its log, so the wait keeps all 42 commits of its open, settle and 40
jots, 40 times its largest row. As on the 27 November node (a production node), DST-FINDINGS 255. Run on warm-11, job
v2-actor-db-cap-20261127T155531Z-90131.

scenario=an_index_checkpoints_by_bytes_too seed=0 commit=66dce5445bb4678fe8c6a8751bcf5a30e7df2db4 assertion=transition 20507: after 24 jots of about 16384 bytes the 24 commits after the index's checkpoint at 0, all but the last, hold 400358 bytes in the bucket, and the checkpoint's row 17264: the log grew past the 172640 the next checkpoint is due at by bytes, 10 times the checkpoint's (25 commits in its log, the last at 24)

scenario=an_index_checkpoints_by_bytes_too seed=1 commit=66dce5445bb4678fe8c6a8751bcf5a30e7df2db4 assertion=transition 15087: after 24 jots of about 16384 bytes the 25 commits after the index's checkpoint at 0, all but the last, hold 400803 bytes in the bucket, and the checkpoint's row 17264: the log grew past the 172640 the next checkpoint is due at by bytes, 10 times the checkpoint's (26 commits in its log, the last at 25)

scenario=an_index_checkpoints_by_bytes_too seed=2 commit=66dce5445bb4678fe8c6a8751bcf5a30e7df2db4 assertion=transition 17500: after 24 jots of about 16384 bytes the 25 commits after the index's checkpoint at 0, all but the last, hold 400803 bytes in the bucket, and the checkpoint's row 17264: the log grew past the 172640 the next checkpoint is due at by bytes, 10 times the checkpoint's (26 commits in its log, the last at 25)

scenario=an_actor_s_log_stays_within_its_checkpoints seed=0 commit=66dce5445bb4678fe8c6a8751bcf5a30e7df2db4 assertion=transition 15073: after 40 jots of about 16384 bytes rj-0's log in the bucket keeps 42 commits of 684659 bytes, past 204948: 12 times its largest row of 17079, a checkpoint, 10 times it after, and the last commit (first Some(0), last at 41)

scenario=an_actor_s_log_stays_within_its_checkpoints seed=1 commit=66dce5445bb4678fe8c6a8751bcf5a30e7df2db4 assertion=transition 10519: after 40 jots of about 16384 bytes rj-1's log in the bucket keeps 42 commits of 684659 bytes, past 204948: 12 times its largest row of 17079, a checkpoint, 10 times it after, and the last commit (first Some(0), last at 41)

scenario=an_actor_s_log_stays_within_its_checkpoints seed=2 commit=66dce5445bb4678fe8c6a8751bcf5a30e7df2db4 assertion=transition 14165: after 40 jots of about 16384 bytes rj-2's log in the bucket keeps 42 commits of 684659 bytes, past 204948: 12 times its largest row of 17079, a checkpoint, 10 times it after, and the last commit (first Some(0), last at 41)

## an_index_checkpoints_its_places_too with a heavy wait (S-READ-09, task t-v2-actor-db-cap, 28 November 2026)

Changed for t-v2-actor-db-cap: at a0a4f16c18 an index's checkpoint is due by bytes too, and the starts' place commits
beside a checkpoint of small waits reached 10 times its row before their entries reached 10 times what it holds, so
plant S-READ-09/a-place-counts-for-no-checkpoint was missed ("the check passes with the bug in"). At c88ddd84f5 the
scenario keeps one heavy wait (a 512 KiB note no start reads) in the jots' index, and the judge is unchanged. The
plant stands in for the red: at c88ddd84f5 it is caught on seeds 0, 1 and 2 (warm-10, job
v2-actor-db-cap-judges-20261128T081350Z-83713), and the scenario passes seeds 0 to 2, twice, without it (warm-7, job
v2-actor-db-cap-judges-20261128T081352Z-84460).

plant=S-READ-09/a-place-counts-for-no-checkpoint commit=c88ddd84f5cdaa805c28388e4249c6452a7177b7 seed=0 trace=735924b1d647ea08 assertion=transition 112339: after 24 starts the commits after the index's checkpoint at 0, all but the last, write 369 entries, and a checkpoint now would hold 18: the next take-up of the index folds more than the 180 the next checkpoint is due at, 10 times what it holds (48 commits in its log)

## An actor whose records are past one ask (S-READ-04, DST-FINDINGS 301)

Run on the warm pool (warm-13, job v2-kernel-b1-1795911865-34933), 29 November 2026, at a60e34c1f1, on main d16586e0b6
before the fix: seeds 0 to 3 of each. Only the large wait is behind; the small wait moved beside it is listed where its
read is, and the passes tell `too_long=1`. Production: Seed's session actor on a production node, 20:39Z.

scenario=a_list_catches_up_with_an_actor_past_an_ask seed=0 commit=a60e34c1f1df1a0c9d200cfcd05e2e93d153b160 assertion=transition 35323: in 900000 ms after the last move, the list never caught up with the single reads: round 78: ["ip-0-large: listed at 5, read at 7"]; the index's passes told rows no feed could carry in 3 of 3 rounds (too_long=1)

scenario=a_list_catches_up_with_an_actor_past_an_ask seed=1 commit=a60e34c1f1df1a0c9d200cfcd05e2e93d153b160 assertion=transition 29337: in 900000 ms after the last move, the list never caught up with the single reads: round 93: ["ip-1-large: listed at 5, read at 7"]; the index's passes told rows no feed could carry in 3 of 6 rounds (too_long=1)

scenario=a_list_catches_up_with_an_actor_past_an_ask seed=2 commit=a60e34c1f1df1a0c9d200cfcd05e2e93d153b160 assertion=transition 27360: in 900000 ms after the last move, the list never caught up with the single reads: round 48: ["ip-2-large: listed at 5, read at 7"]; the index's passes told rows no feed could carry in 2 of 5 rounds (too_long=1)

scenario=a_list_catches_up_with_an_actor_past_an_ask seed=3 commit=a60e34c1f1df1a0c9d200cfcd05e2e93d153b160 assertion=transition 32955: in 900000 ms after the last move, the list never caught up with the single reads: round 77: ["ip-3-large: listed at 5, read at 7"]; the index's passes told rows no feed could carry in 3 of 4 rounds (too_long=1)

scenario=a_record_no_feed_can_carry_is_said seed=0 commit=a60e34c1f1df1a0c9d200cfcd05e2e93d153b160 assertion=transition 24262: in 900000 ms after a note of 4800000 characters was written on Wait-ip-0-huge, no node said its index could not be fed it; the index's passes told rows no feed could carry in 3 of 3 rounds (too_long=1)

scenario=a_record_no_feed_can_carry_is_said seed=1 commit=a60e34c1f1df1a0c9d200cfcd05e2e93d153b160 assertion=transition 19963: in 900000 ms after a note of 4800000 characters was written on Wait-ip-1-huge, no node said its index could not be fed it; the index's passes told rows no feed could carry in 3 of 3 rounds (too_long=1)

scenario=a_record_no_feed_can_carry_is_said seed=2 commit=a60e34c1f1df1a0c9d200cfcd05e2e93d153b160 assertion=transition 18948: in 900000 ms after a note of 4800000 characters was written on Wait-ip-2-huge, no node said its index could not be fed it; the index's passes told rows no feed could carry in 3 of 3 rounds (too_long=1)

scenario=a_record_no_feed_can_carry_is_said seed=3 commit=a60e34c1f1df1a0c9d200cfcd05e2e93d153b160 assertion=transition 22210: in 900000 ms after a note of 4800000 characters was written on Wait-ip-3-huge, no node said its index could not be fed it; the index's passes told rows no feed could carry in 3 of 3 rounds (too_long=1)

## A read past its actor's checkpoint is judged (S-LOG-03, t-v2-judge-decodes-only-new-rows)

Run with `temper-scenarios --run` on the warm pool (16 cores), 30 November 2026, at 2bdb09e05c: the judge's end look
counts a read it could not judge ('reads not judged: N') and breaks on one, with its holding logic as at 261d728943, which
held a read only to a log from position 0. Green at the judge that holds a read when answered, from 0 or from its
checkpoint (same traces: eb69fe449a25d2dd, e38b6a9d507cd5df).

scenario=a_read_past_its_checkpoint_is_judged seed=1 commit=2bdb09e05c59779441e675d309a9dd03beeb4f7f assertion=transition 9733: a_read_holds_its_log_at_its_position (S-LOG-03) broke at the run's end: reads not judged: 1, the first of them of Wait OpaqueId(rc-1, 4) on teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Wait-rc-1 at position 2: no node's log and not the bucket's held its actor's log up to that position

scenario=a_read_past_its_checkpoint_is_judged seed=2 commit=2bdb09e05c59779441e675d309a9dd03beeb4f7f assertion=transition 13445: a_read_holds_its_log_at_its_position (S-LOG-03) broke at the run's end: reads not judged: 1, the first of them of Wait OpaqueId(rc-2, 4) on teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Wait-rc-2 at position 2: no node's log and not the bucket's held its actor's log up to that position

scenario=a_pass_leaves_an_idle_actor_it_caught_up seed=0 commit=6886dd2c6cd67546c063b2a90e27e2b66b9c529e assertion=transition 28013: with no move and no restart, passes took up 5 of the 5 waits again after a pass had caught them up (newest epochs [2, 2, 2, 2, 2] to [4, 4, 4, 4, 4]), and 2 of 3 rounds found an actor behind (listed and behind: [(Some(5), Some(5)), (Some(5), Some(0)), (Some(5), Some(5))])

scenario=a_pass_leaves_an_idle_actor_it_caught_up seed=1 commit=6886dd2c6cd67546c063b2a90e27e2b66b9c529e assertion=transition 22124: with no move and no restart, passes took up 5 of the 5 waits again after a pass had caught them up (newest epochs [2, 2, 2, 2, 2] to [3, 4, 4, 3, 4]), and 3 of 3 rounds found an actor behind (listed and behind: [(Some(5), Some(3)), (Some(5), Some(2)), (Some(5), Some(3))])

scenario=a_pass_leaves_an_idle_actor_it_caught_up seed=2 commit=6886dd2c6cd67546c063b2a90e27e2b66b9c529e assertion=transition 20367: with no move and no restart, passes took up 5 of the 5 waits again after a pass had caught them up (newest epochs [2, 2, 2, 2, 2] to [4, 4, 4, 4, 5]), and 3 of 3 rounds found an actor behind (listed and behind: [(Some(5), Some(5)), (Some(5), Some(4)), (Some(5), Some(2))])

scenario=a_pass_leaves_an_idle_actor_it_caught_up seed=3 commit=6886dd2c6cd67546c063b2a90e27e2b66b9c529e assertion=transition 23951: with no move and no restart, passes took up 5 of the 5 waits again after a pass had caught them up (newest epochs [2, 2, 2, 2, 2] to [4, 4, 4, 4, 4]), and 2 of 3 rounds found an actor behind (listed and behind: [(Some(5), Some(0)), (Some(5), Some(5)), (Some(5), Some(5))])

scenario=a_list_shows_a_new_fields_start_on_an_untouched_record seed=1 commit=a0735208c2661df09a09a25b66f20c48fa950838 assertion=transition 39949: under the second version (grade starts at 7), read 16 rounds under the faults and 16 once quiet, a list never matched the books' single reads (S-READ-02): the list shows kept with grade None, and its single read shows Some("7"): [("kept", None), ("later", Some("8")), ("left", None)]

scenario=a_list_shows_a_new_fields_start_on_an_untouched_record seed=2 commit=a0735208c2661df09a09a25b66f20c48fa950838 assertion=transition 34181: under the second version (grade starts at 7), read 16 rounds under the faults and 16 once quiet, a list never matched the books' single reads (S-READ-02): the list shows kept with grade None, and its single read shows Some("7"): [("kept", None), ("later", Some("8")), ("left", None)]

scenario=a_list_shows_a_new_fields_start_on_an_untouched_record seed=3 commit=a0735208c2661df09a09a25b66f20c48fa950838 assertion=transition 40703: under the second version (grade starts at 7), read 16 rounds under the faults and 16 once quiet, a list never matched the books' single reads (S-READ-02): the list shows kept with grade None, and its single read shows Some("7"): [("kept", None), ("later", Some("8")), ("left", None)]

## A caller hears only an answer that passed its check (G-ACK): seed 100 on main, run on the warm pool, 1 December 2026

scenario=lists_match_single_reads seed=100 commit=b5b8c5ccd8951ccc7b3f198591fb1c952ca5609b assertion=transition 57468: trace check: G-ACK is broken: node 1 told a caller Says { error: true, digest: 12948087146436527779 }, and no answer that passed a check says so

## A list and its $count honor x-temper-min-position per actor (S-LOG-03, 2 December 2026)

On `b323b397f9` (`warm-5` job `v2-list-min-pos-1796229753-52542`), before implementing list minimum positions, the API
ignored `x-temper-min-position`, answering 200 immediately even on malformed headers and stale index state.

scenario=a_list_waits_for_its_min_positions seed=0 commit=b323b397f99ce6df14145a3179c123e37e16af32 assertion=transition 16657: list with another app's actor in x-temper-min-position answered 200 code=None names=None, expected 400 malformed_min_position: {"rows":[],"count":0,"several_actors":true}
scenario=a_list_waits_for_its_min_positions seed=1 commit=b323b397f99ce6df14145a3179c123e37e16af32 assertion=transition 8875: list with a bare integer in x-temper-min-position answered 200 code=None names=None, expected 400 malformed_min_position: {"rows":[],"count":0,"several_actors":true}
