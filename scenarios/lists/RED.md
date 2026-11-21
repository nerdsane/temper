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

## A pinned ref names one commit (U-SOURCE-01, decision 190)

21 November 2026, W-source, Tensorlake build sandbox. Before the node read `x-temper-source`, a ref naming a branch
went on to the door as if it were not there. Seeds 0 to 5 all failed on this assertion at 79a86f8c, the scenario's
last form (an earlier line at fe979e82 was taken before it asked the install path for a deploy, and is replaced).

scenario=a_pinned_ref_names_one_commit seed=4 commit=79a86f8cd486ec0474c5f8847dd94d238fe9d0ef assertion=transition 16683: a pinned ref naming a branch, not a commit's id was answered 401, not refused malformed_source: {"code":"no_credential"}
