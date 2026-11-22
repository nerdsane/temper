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

## A pass after a restart takes every wait up again on seeds past 0-7 (S-READ-04, main's red, v2-index2's)

At main 3534a1342c the plant tool's clean run of a_pass_after_a_restart_asks_only_what_moved on checks/dst-seeds' 200
seeds fails seeds 107, 110 and 114 (box jx22944lidtwyptd6wqhb, 22 Nov, v2-dst-claims), each on the class c989007c26
fixed for seeds 0-7: after start 1, with no move since the last, a pass takes up all five waits again, their epochs
moving on by two or three. `temper-v2 dst a_pass_after_a_restart_asks_only_what_moved --seed <n>` at that commit
printed these lines. Owner: v2-index2 (focus-temper-v2, a Forum post). The scenario's covers line moved to S-READ-09
at a752c5226f, so its lines were recorded again there (box pdpaul1od0otn8xtlqksu, 22 Nov), where it fails the same three
seeds of the 200 by the same assertions; they are red at main 0bd69c0a28 too, recorded on the same box.

scenario=a_pass_after_a_restart_asks_only_what_moved seed=107 commit=a752c5226ff766b3a2ae64038827cd4203dd54ba owner=v2-index2 assertion=transition 20106: after start 1, with no move since the last, a pass took up 5 of the 5 waits again: rw-107-0 (epoch Some(2) to Some(4)), rw-107-1 (epoch Some(2) to Some(4)), rw-107-2 (epoch Some(2) to Some(4)), rw-107-3 (epoch Some(2) to Some(4)), rw-107-4 (epoch Some(2) to Some(4))

scenario=a_pass_after_a_restart_asks_only_what_moved seed=110 commit=a752c5226ff766b3a2ae64038827cd4203dd54ba owner=v2-index2 assertion=transition 26093: after start 1, with no move since the last, a pass took up 5 of the 5 waits again: rw-110-0 (epoch Some(2) to Some(5)), rw-110-1 (epoch Some(3) to Some(5)), rw-110-2 (epoch Some(3) to Some(5)), rw-110-3 (epoch Some(3) to Some(5)), rw-110-4 (epoch Some(2) to Some(4))

scenario=a_pass_after_a_restart_asks_only_what_moved seed=114 commit=a752c5226ff766b3a2ae64038827cd4203dd54ba owner=v2-index2 assertion=transition 20485: after start 1, with no move since the last, a pass took up 5 of the 5 waits again: rw-114-0 (epoch Some(2) to Some(4)), rw-114-1 (epoch Some(2) to Some(4)), rw-114-2 (epoch Some(2) to Some(4)), rw-114-3 (epoch Some(2) to Some(4)), rw-114-4 (epoch Some(2) to Some(4))

## Three lists scenarios fail on a clean tree past the seeds they were fixed on (S-READ-02, U-SOURCE-01, S-WORK-04)

At dstc-combo c3f2de2070 (on main 8acec83d45) v2-dst-claims ran each of these three scenarios on all 200 of
checks/dst-seeds' seeds on the clean tree (box 8m9cqv9bauiahzuobwec7, 22 Nov), and `temper-v2 dst <scenario> --seed
<n>` at that commit printed the lines below, the first three red seeds of each. lists_match_single_reads fails seeds
54, 76, 81, 86, 100 and 138, each with the list never catching up with the single reads after the faults end: the class
6f351c5805 (finding 238) fixed for seeds 0-7, DST-FINDINGS 262, owner v2-index2. Its file changed in the merge of main
0bd69c0a28, so its lines were recorded again at that merge, ed139a40e7 (box pdpaul1od0otn8xtlqksu, 22 Nov), where it
fails seeds 54, 76, 100, 121, 126, 136, 138 and 186 of the 200, by the same assertion. a_pinned_ref_names_one_commit failed
seed 180 only there, where a pinned ref naming a commit's id cut short was answered 503 by the runtime instead of being
refused malformed_source: DST-FINDINGS 261, which v2-kernel's combo (77e1f89be6) closed. That combo also gave the
scenario a new assertion, and at dstc-combo 80ac4f485d, whose code is main 77e1f89be6's, it fails 27 of the 200 seeds
(17, 23, 26, 37, 42, 65, 82, 85, 87, 91, 96, 115, 120, 121, 124, 128, 131, 138, 141, 143, 148, 168, 169, 170, 185, 190,
192) on "a whole pinned ref's deploy was not told its proposal and its ref", seeds 17 and 23 the same at main itself
(box b5mi6ab88wbq5hjm4mgba): DST-FINDINGS 277, owner v2-kernel (focus-temper-v2, a Forum post). Its lines below
are `temper-v2 dst` at 80ac4f485d. a_wait_answers_the_move_it_waits_for fails seeds 52 and 115, where
a quiet wait is answered Lapsed with no poke: DST-FINDINGS 265, owner v2-index2. A plant of a scenario that is red on the clean tree
cannot be caught, so each plant below waits out of plants/ until the push that makes its scenario green on all 200
seeds, which puts it back (focus-temper-v2, a Forum post):
plant waiting: S-READ-02/a-pass-feeds-nothing (lists_match_single_reads).
plant waiting: U-SOURCE-01/a-branch-reads-as-a-pin (a_pinned_ref_names_one_commit).
plant waiting: S-WORK-04/a-read-past-its-position-is-not-held (a_wait_answers_the_move_it_waits_for).

scenario=lists_match_single_reads seed=54 commit=ed139a40e789f8b5c721ce296c7d0b58b679224b owner=v2-index2 assertion=transition 144790: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-54-69", ""), ("lw-54-70", ""), ("lw-54-71", ""), ("lw-54-72", "")] behind after round 23

scenario=lists_match_single_reads seed=76 commit=ed139a40e789f8b5c721ce296c7d0b58b679224b owner=v2-index2 assertion=transition 603003: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-76-59", ""), ("lw-76-60", ""), ("lw-76-61", "")] behind after round 23

scenario=lists_match_single_reads seed=100 commit=ed139a40e789f8b5c721ce296c7d0b58b679224b owner=v2-index2 assertion=transition 252204: in 12 rounds after the faults ended the list never caught up with the single reads: [("lw-100-35", ""), ("lw-100-55", ""), ("lw-100-57", ""), ("lw-100-63", ""), ("lw-100-64", ""), ("lw-100-66", "")] behind after round 23

scenario=a_pinned_ref_names_one_commit seed=17 commit=80ac4f485da1c22ae1ccc6a80833d249771f4b6a owner=v2-kernel assertion=transition 21362: a whole pinned ref's deploy was not told its proposal and its ref git https://git.tensorlake.ai/project_p/sourced app 5e1f0c9a3b7d2e4f6a8c0b1d3e5f7a9c2b4d6e8f: {"bundle":"b0440121384fbf413c242ca068750e58e9604a49e06d0974e3cc6e2552d10f5d","position":3,"nodes_confirmed":false,"chain_head":"7cc3897f80b82b7cad5221fe9c56467421adff1fb4aba9ba1814cc7bcdbb26ea"}

scenario=a_pinned_ref_names_one_commit seed=23 commit=80ac4f485da1c22ae1ccc6a80833d249771f4b6a owner=v2-kernel assertion=transition 9506: a whole pinned ref's deploy was not told its proposal and its ref git https://git.tensorlake.ai/project_p/sourced app 5e1f0c9a3b7d2e4f6a8c0b1d3e5f7a9c2b4d6e8f: {"bundle":"b0440121384fbf413c242ca068750e58e9604a49e06d0974e3cc6e2552d10f5d","position":3,"nodes_confirmed":true,"chain_head":"83acfaec97a96e13966ed4c7955baad5971d2028bf19d8787340ae0362cc677b"}

scenario=a_pinned_ref_names_one_commit seed=26 commit=80ac4f485da1c22ae1ccc6a80833d249771f4b6a owner=v2-kernel assertion=transition 37839: a whole pinned ref's deploy was not told its proposal and its ref git https://git.tensorlake.ai/project_p/sourced app 5e1f0c9a3b7d2e4f6a8c0b1d3e5f7a9c2b4d6e8f: {"bundle":"b0440121384fbf413c242ca068750e58e9604a49e06d0974e3cc6e2552d10f5d","position":5,"nodes_confirmed":false,"chain_head":"2d8e1154f1cb3a93e1c873c5aee7ea7305bdbe1fce3f5de7cbfe267f323f421c"}

scenario=a_wait_answers_the_move_it_waits_for seed=52 commit=c3f2de20704ea002c7a9f38ccf528f30e6ffc9d0 owner=v2-index2 assertion=transition 34781: the wait on ww-52-quiet was answered without its poke: Some(0) pokes at the first read, Some(0) in the answer, Lapsed: {"actor":"teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-ww-52-quiet","position":1,"chain_head":"261b0218b19824f5c24bfeb8dfa6496f45328c329d26b6a11c7156fd449301a0","bundle":"ed0ee2dc09bb1edf16c024e4cb75e941b58eee46804da6c46d30088fb420fe1d","fields":{"created":2243069,"lapses":1,"pokes":0,"status":"Lapsed","updated":2273969}}

scenario=a_wait_answers_the_move_it_waits_for seed=115 commit=c3f2de20704ea002c7a9f38ccf528f30e6ffc9d0 owner=v2-index2 assertion=transition 32766: the wait on ww-115-quiet was answered without its poke: Some(0) pokes at the first read, Some(0) in the answer, Lapsed: {"actor":"teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-ww-115-quiet","position":1,"chain_head":"f05dddc579a996ef2d1642eeea1dbdbafc45285515aac6f94d35ffaacdc0815d","bundle":"ed0ee2dc09bb1edf16c024e4cb75e941b58eee46804da6c46d30088fb420fe1d","fields":{"created":748714,"lapses":1,"pokes":0,"status":"Lapsed","updated":778933}}
