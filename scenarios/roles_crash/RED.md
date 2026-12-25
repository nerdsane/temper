# Red before green: a role's give survives a crash between its commit and its delivery

`a_give_survives_a_crash_before_its_delivery` (S-WORK-09, the lead's condition (a), a Forum post) passes on
the green it was written against, d409b4d391: 3 seeds twice, every seed placing its crash (job
v2-roles-from-records-20261201T064554Z-8656). A seed that places no crash fails as nothing tested. Its red is a plant,
as the lead asked (a Forum post).

## Plant caught: the next holder skips redelivering follow-ons from the log

Plant 3, 648ce039c7, one commit off d409b4d391, written by v2-roles-plant (not this check's author), never pushed
(a Forum post). crates/temper-kernel/src/commit.rs: `MoveMachine` gains `committed_work`, false for a
holder that loaded the actor and set only by a holder's own commit that leaves work. `on_wake` runs pending work only
when it is set, so a holder that read the work from the log never delivers it. Job v2-roles-from-records-20261201T064858Z-38245 (temper-v2-warm-14, box job
v2-roles-from-records-1796108175-38267) ran `temper-v2 dst a_give_survives_a_crash_before_its_delivery --seed 0 --seeds 3
--twice`, 1 December 2026. Every seed failed. Every seed placed its crash on Founder crash-2. Only seed 0 failed on the
crashed record itself: it stayed in its giving place. Seeds 1 and 2 failed on Founder crash-0, an earlier try with no
crash placed. The check then stopped at that first bad record, so those two seeds say nothing about crash-2. The
placed crash is shown to matter on one seed of three. (Corrected 1 December 2026 per the B6 review's finding 4a and
the lead's ruling, a Forum post. The scenario now reads the crashed record first, reads only the current
holder's control log, and crashes the record's current holder.)

scenario=a_give_survives_a_crash_before_its_delivery seed=0 commit=648ce039c7c6d66fd08deb9c9a93c37648166567 assertion=transition 34462: node 4 died after the add of Founder crash-2 committed and before its grant reached the control actor, and Founder crash-2 was read as 200 {"actor":"teaca29d548843e
scenario=a_give_survives_a_crash_before_its_delivery seed=1 commit=648ce039c7c6d66fd08deb9c9a93c37648166567 assertion=transition 24604: node 1 died after the add of Founder crash-2 committed and before its grant reached the control actor, and Founder crash-0 was read as 200 {"actor":"teaca29d548843e
scenario=a_give_survives_a_crash_before_its_delivery seed=2 commit=648ce039c7c6d66fd08deb9c9a93c37648166567 assertion=transition 27261: node 1 died after the add of Founder crash-2 committed and before its grant reached the control actor, and Founder crash-0 was read as 200 {"actor":"teaca29d548843e

## Red at main: the judge read the log while its holder had a handler run open

From 483495a1a8 (the startup check asks a failed store request again, so the seed's steps move), three of seeds 0-31
end their judge's read of the control actor while the holder the owner record names has a handler run open on it, and a
log with a run open reads as none: seed 2 at the first read, seeds 12 and 18 at the last (job
v2-kernel-dst-burndown-20261201T083041Z-12181 at main, traced in v2-kernel-dst-burndown-20261201T084236Z-93546). The fix
reads again after each step until a log reads (`most_commits_once_read`), and still fails on none.

scenario=a_give_survives_a_crash_before_its_delivery seed=2 commit=2c2e6de7bc8b174fae4dea9bd1e2e8f2bce438aa assertion=transition 13168: nothing tested: no node's log of the control actor reads
scenario=a_give_survives_a_crash_before_its_delivery seed=12 commit=2c2e6de7bc8b174fae4dea9bd1e2e8f2bce438aa assertion=transition 35917: node 3 died after the add of Founder crash-0 committed, and the control actor's log went from position 4 to None for 1 gives, where each grant should be applied exactly once
scenario=a_give_survives_a_crash_before_its_delivery seed=18 commit=2c2e6de7bc8b174fae4dea9bd1e2e8f2bce438aa assertion=transition 12408: node 1 died after the add of Founder crash-0 committed, and the control actor's log went from position 4 to None for 1 gives, where each grant should be applied exactly once

## Plant caught: the control actor applies a grant copy sent again

The trial's second placement crashes the control actor's holder after a grant's commit is durable and before the add's
node hears it, so the add sends its copy again and it meets its key held. It counts a placement only once the bucket
holds the commit (`rebuilt_rows`), wherever the control actor is held; the earlier rule that the copy land on another
node left seeds 0 and 4 testing nothing and is gone (job v2-roles-from-records-20261202T030740Z-9297, e1c6c1ef7: seeds
0-7 pass, the plant is caught on seeds 0-4; a Forum post).

Plant b5accb85c4, one commit off e1c6c1ef7, never lands. crates/temper-kernel/src/control.rs: the control actor's
search of its log for a grant copy's key never finds it, so a copy sent again is applied again. Job
v2-roles-from-records-20261202T032006Z-67289 (box job v2-roles-from-records-1796181741-70202) ran `temper-v2 dst
a_give_survives_a_crash_before_its_delivery --seed N` for seeds 0-4 on a clean tree, 2 December 2026. Every seed failed
with the key held twice in the control actor's log.

scenario=a_give_survives_a_crash_before_its_delivery seed=0 commit=b5accb85c42afc359b95104bc18b8061a44157aa assertion=transition 29091: a_repeat_gets_its_first_receipt (S-COMMIT-02, S-COMMIT-03) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-control on node 1: its log holds the key Kernel([223, 29, 237, 151, 208, 78, 136, 44, 124, 252, 150, 232, 109, 156, 12, 25, 186, 100, 211, 79, 206, 209, 58, 180, 33, 80, 103, 219, 239, 155, 158, 115]) at 5 and at 7
scenario=a_give_survives_a_crash_before_its_delivery seed=1 commit=b5accb85c42afc359b95104bc18b8061a44157aa assertion=transition 13946: a_repeat_gets_its_first_receipt (S-COMMIT-02, S-COMMIT-03) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-control on node 4: its log holds the key Kernel([220, 119, 208, 214, 45, 202, 164, 1, 87, 146, 232, 47, 34, 226, 229, 66, 22, 38, 44, 240, 31, 70, 169, 174, 253, 72, 230, 237, 253, 188, 117, 78]) at 6 and at 7
scenario=a_give_survives_a_crash_before_its_delivery seed=2 commit=b5accb85c42afc359b95104bc18b8061a44157aa assertion=transition 34046: a_repeat_gets_its_first_receipt (S-COMMIT-02, S-COMMIT-03) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-control on node 2: its log holds the key Kernel([84, 177, 238, 151, 135, 20, 214, 189, 10, 152, 80, 64, 18, 154, 200, 118, 112, 61, 214, 221, 74, 17, 64, 195, 143, 232, 204, 97, 154, 45, 45, 106]) at 6 and at 7
scenario=a_give_survives_a_crash_before_its_delivery seed=3 commit=b5accb85c42afc359b95104bc18b8061a44157aa assertion=transition 19336: a_repeat_gets_its_first_receipt (S-COMMIT-02, S-COMMIT-03) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-control on node 1: its log holds the key Kernel([101, 19, 35, 12, 215, 108, 122, 171, 64, 216, 88, 149, 207, 7, 192, 245, 30, 182, 38, 229, 255, 60, 159, 100, 62, 56, 111, 123, 254, 154, 59, 58]) at 6 and at 9
scenario=a_give_survives_a_crash_before_its_delivery seed=4 commit=b5accb85c42afc359b95104bc18b8061a44157aa assertion=transition 22564: a_repeat_gets_its_first_receipt (S-COMMIT-02, S-COMMIT-03) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-control on node 1: its log holds the key Kernel([103, 152, 222, 191, 142, 99, 106, 121, 7, 145, 132, 7, 210, 171, 224, 42, 249, 44, 242, 13, 238, 147, 10, 176, 101, 233, 223, 185, 144, 38, 66, 80]) at 6 and at 7
