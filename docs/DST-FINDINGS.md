# Bugs found, and what found each

Sesh, 8 November: "all bugs found by proper DST setup need to be recorded".

An entry is a bug in code that already existed when it was found, or, in 21 and 202, a behaviour held for Sesh as a question of what SPEC promises rather than a bug in the code. Not every entry was found by DST. Part 1's table below gives the class of what found each, with its numbers, and only classes S and R were found by a scenario on production code with faults drawn from the seed, not counting the two R whose fault the script placed (47, 95). A red before the code exists doesn't count. A mistake in the scenario itself doesn't count unless it hid a bug in the implementation.

- **Scenario:** with the seed on record. Seeds move when a schedule changes.
- **Found at:** the earliest commit on record. "First listed" means the commit that first wrote it in `scenarios/host/conformance/KNOWN-FAILING.md`.
- **Found by** (Part 1, 10 November, read from each entry as written, not rerun): (a) DST, with the fault it needed, drawn from the seed or scripted as a fault step; (b) DST, with no fault needed; (c) the model checker; (d) use as a user or a test on OS sockets, which DST only reproduced, if at all; (e) reading, an audit or a check that is not DST, with any scenario written after.
- **Where:** our code, the pinned runtime (`vendor/temperd`), or the simulator (`crates/temper-sim`, and the harness and simulated disk under `vendor/temperd/crates/dst` and `simdisk`).
- **Fixed:** the commit, or "open". A fix on a branch is named as one, because it is not on main until it lands.
- **Counts:** a count of seeds or runs is what the run behind it printed, as its entry's author wrote it down. Those runs' logs are kept outside this repo, in the build records, or were scratch runs never kept, so no count here can be reproduced from the repo alone. Where an entry names the commit and the seeds, a rerun there is the way to check it.
- **Numbers:** seven numbers were each given to two findings: 34, 40, 41, 44, 48, 49 and 56. On 13 November the later of each pair, by its place in this file, took a new number, and its heading says which it had.

Part 1 is bugs in the implementation, our code and the pinned runtime, whatever found them. Part 2 is bugs in DST's own harness. A harness bug can hide bugs or report false ones, so it's recorded, but never counted as DST finding a bug.

This record starts from what was written down by 9 November, so some details are missing, and it says so where they are.

**Held for Sesh, as of Sun 15 Nov 2026, 12:20 am New York** (the build records' run/held-for-sesh.md):
- **234:** a vault write its tenant's platform log applied is left with no sealed value when the shell's read of its commit or its seal fails and its caller's tries end, so the key reads as no value until it is written again. `values_sealed_at_their_version` found it on `a_wait_settled_before_its_timer` seeds 1 and 6 at 8286c9383 (work/dst-time-pace-only, not on main). It is numbered in the records (run/finding-numbers.txt) and has no entry here yet: its fix waits on Sesh's choice among three designs (run/unit-notes/finding-234-design.md in the records).
- **235:** check 45's floor that every fault kind lands on some run of its 64 plain seeds is met for AskAnswerLost by one landing at main. Its fix, holding that floor and the other reach rules over the seed set, up to 1,024 seeds, landed with its entry at d24a80f96 and was reverted with it at a7dbc26cd, since its review read it as raising a bound.
- **236:** a node whose wall clock crept ahead stamped an effect's asking commit in the future, and once the clock went back a resend began 17.4 s after the ask (228's open edge, below). Its fix, the window counted on the node's monotonic clock handed to the kernel, is a SPEC change, and is not on main.
- **230:** whether an app no node has adopted yet should name no bundle in its status, a SPEC question (S-CLUSTER-07), on which the outside-work storm's seed 60 fails its setup (230's entry, below).
- **The tenants and sign-in storm's seeds 42 and 53** (on main since 7b48d5832): `policy_holds` judges a repeat's receipt (`Replayed`) under the entry's state when the repeat was asked, posted, where the ledger's policy refuses an amend, not under the state before the commit the receipt names; whether it may judge it that second way is a suite question, not a finding of production's (run/held-for-sesh.md, 14 Nov, 4:28 PM).
- **6's latent class:** the commits storm's seeds 28, 34 and 59 fail `a_log_has_no_gap` at the run's end on a copy a fault changed that its node never read again (6's entry, below), as they do in the background checks' 60-dst after each landing at e63426de8, 5d2ddf964 and fb19e7bf7 (ws-1).
- **A storm plant's clean seeds** (run/held-for-sesh.md, 14 Nov, 9:06 PM): the plant tool judges a storm plant on the first 4 seeds its storm passes clean, and S-AUTH-07's `a-delivered-move-is-journaled-as-the-platform` and S-AUTH-08's `a-service-subject-acts-as-the-platform` break their own judges on the focused storms only past those 4, so they stay recorded missed; whether the tool may look at the first 16 raises a bound, so it is Sesh's. Not a finding: the plants' records, not production, are short.

# Part 1: bugs in the implementation, and what found each

Read again on 13 November, in audit G (in the build records, outside this repo: `run/audit-13-nov/G-findings-part1.md`), from each entry's own Scenario, Found at, Found by and Where lines; the files each named fix commit changed; and, for each retired scenario, its folder, its `//!` doc and its covers line, at the commit before the retirement (`c800b9577^`) or at the commit the entry names, with how the fault came for each entry that needed one. Nothing was run again for this. Decision 204 (a) retired every scenario outside `scenarios/suite` at `96ad8e0bf`, so the scenarios behind most R, F and X entries can't run on main now, and no count here says what today's suite would find.

| Class | What found it | Entries | Numbers |
|---|---|---|---|
| S | Today's suite: the storm or one of its written schedules | 6 | 185, 198, 202, 207, 208, 211 |
| R | A retired scenario on production code, under the fault the bug needed, drawn from the seed | 11 | 20, 21, 25, 41, 161, 165, 170, 176, 180, 181, 212 |
| R | A retired scenario on production code, under the fault the bug needed, placed by its script (`Step::FillDisk`, `Step::CorruptDiskBytes`) | 2 | 47, 95 |
| F | A retired scenario, a check's fault-free measure or a scratch scenario, that needed no fault | 34 | 7, 22, 23, 28, 33, 34, 35, 36, 44, 46, 48, 49, 56, 69, 78, 86, 88, 97, 99, 100, 116, 117, 118, 119, 125, 142, 169, 174, 179, 187, 213, 214, 215, 216 |
| X | A stand-in or a parallel implementation on the path that found it: the host conformance kit's sample actor (S-LOG-06), the Takeover fault's re-aiming of a request, or `Sim::call`'s own listing | 9 | 1, 2, 3, 4, 5, 6, 9, 40, 114 |
| H | Not DST: use of a running node, a check over sockets, the model checker, a program check, a review, an audit or an audit's probe, with any scenario written after | 54 | 8, 10, 32, 45, 51, 52, 54, 55, 57, 58, 59, 60, 62, 63, 64, 65, 68, 70, 74, 75, 76, 77, 79, 80, 84, 85, 107, 109, 122, 124, 130, 132, 155, 171, 173, 177, 184, 186, 189, 192, 194, 195, 196, 197, 199, 204, 205, 206, 219, 220, 221, 225, 231, 233 |
| ? | The entry doesn't say | 0 | none |

By AGENTS.md's definition of DST, production code under faults drawn from the seed, S and R found 17 of the 116, and 19 with the two placed faults.

- **S** is what the storm found, whether or not the bug needed a fault: 208 and 211 needed none, by their own Found by lines. For a retired scenario, R and F part on that: R where the bug needed a fault, drawn from the seed or placed by the script, and F where it needed none.
- **R and F:** each retired world but the host conformance kit drove production code through a client of its own, and the HTTP worlds, first-path's among them, through their own copy of serve's shell as well. Audit G didn't count that as X where the bug sat in the production code the world drove; a stricter reading would move most of R and F to X. 95's path ran through one, the HTTP world's own copy of serve's shell. Audit G didn't read each retired world's client code to see whether it shaped any other R or F entry.
- **X:** 9 was first seen in a soak of the vendored harness's storm over Messaging (`vendor/temperd/crates/dst`, 979dc5cbd's message), and the kit's scenario was written red after it. Either way it is X or H, not S or R.
- **H:** three entries were an audit's probes run as scratch DST scenarios. 51 and 52 needed no fault, and 54's stall and rotted files were placed by its script (`Step::Pause` and `rot_stored_files`, at fad711fa). Audit G classed all three H, as its brief said, and none of them would count toward S and R's 17 either way.
- **Open:** audit G left three questions that bear on S and R: how many of 202's 503s come from `Sim::call`'s own listings (if many do, 202 leans X); 47's cached page was left by the simulator's own look at a restore; and 180's order of events came from the simulator waking timers late after a resume.

Of the 116, 97 have a fix on main in production code (`crates/` but `temper-sim` and the scenarios, or `vendor/temperd` but its `dst` crate), 3 of them in part (181, 189, 202). By the files that each fix commit named in the entry or by audit G changed (for a merge, the branch it merged), at least 19 of the 97 also change `crates/temper-sim` or `vendor/temperd/crates/dst`: 1, 2, 6, 9, 52, 54, 55, 78, 79, 114, 161, 169, 174, 184, 185, 202, 212, 213 and 233. Where a Fixed line says "this push", only the commit audit G found for it was read, not the whole push, so 19 is a floor, and 78 with a fix in production code alone a ceiling. 18 have no fix on main, and 186's fix is in `tools/` alone. Three of the 97 came after audit G and are counted from their own entries and the files their landings changed: 6 (on main since 6c4355918, in the vendored storage, with the harness's and temper-sim's reads), 231 (since a4f1271d6, in temper-check and temper-step alone) and 233 (since 918d8fba9, in temper-host and temper-serve, with temper-sim's draws). 201, a bug in the suite's own audit whose fix is in the suite alone, was filed here until 13 November and is in Part 2 now.

Whether today's suite has a judge for each entry is audit G's reading of each entry's own lines, `scenarios/suite/RED.md`, the simulator audit (audit A, in the build records) and `docs/DST-CLAIMS.md`. DST-CLAIMS alone doesn't name most of the judges below.

- **Shown, 10:** a suite judge or the storm's own rule showed the bug, by the entry's own lines or RED.md: 6, 184, 185, 198, 202, 204, 207, 208, 211 and 233. 233's judge, `a_nonce_seals_under_a_key_once`, showed it on its own written schedule, read here from its entry, as it came after audit G; 6's, the commits storm (on main since 32cc28d58), which audit G read as on a branch, showed it without the fix (19 of 64 seeds passing at f74a6b292, ws-8).
- **A rule that holds it, 2:** a judge's rule holds what the bug breaks, but no run shows the storm reaching its shape: 20 (the audit's rule B, whose line names S-COMMIT-02) and 180 (temperd's `validate_cores`, which the simulator runs after every step, and which caught it in a retired scenario).
- **In part, 11:** a judge holds part of what the bug breaks, or judges it in code that DST-CLAIMS or audit A says the storm doesn't reach: 7, 21, 28, 32, 34, 70, 95, 142, 161, 179 and 181.
- **None, 93:** DST-CLAIMS says nothing in the suite holds the entry's SPEC ID, or the bug is in code no suite scenario runs, such as admission, the listener and sockets. 231, which came after audit G, is one: no app the suite serves spawns a child.

Each entry's row is in audit G.

## 1. A timer on an unloaded actor another node owns never ran

- **Scenario:** `timer_runs_with_no_faults_at_all` seed 0, `timer_fires_on_an_unloaded_actor` seed 0, `timer_is_delivered_while_set`.
- **Found at:** 5adc6e27, first listed. 14aa0dec has the plainest case, with no fault.
- **Found by:** (b) DST, with no fault needed: it failed with no fault at all.
- **Wrong:** a wake went back to the scanner's node and was refused, so a timer ran only if the scanner's node held the actor. This happened with no fault at all.
- **Where:** the pinned runtime.
- **Fixed:** 5df16549. Its wake routing went when the vendored copy took upstream's own fix of the same thing, 0a12561183, whose design stands (`vendor/temperd/VENDORED.md`, "Dropped, because upstream has the same fix"). Not rerun for this line.

## 2. A timer out of retries left no record

- **Scenario:** `timer_give_up_is_recorded`, every seed from 0 to 199. `timer_out_of_retries_ends_in_a_journaled_give_up` seed 0.
- **Found at:** fd857a42, first listed.
- **Found by:** (b) DST, with no fault needed: a handler that fails until its retries are spent, on every seed.
- **Wrong:** the timer's row was deleted and nothing else was written, so neither the actor nor anyone else could read that it gave up.
- **Where:** the pinned runtime.
- **Fixed:** 5df16549.

## 3. Nothing tells a barrier that a node can no longer reply

- **Scenario:** `barrier_can_tell_a_node_can_no_longer_reply` seed 0, every seed tried.
- **Found at:** 3d5a9abc, first listed.
- **Found by:** (a) DST, with the fault it needed: a stall past the lease, scripted by the conformance kit on one schedule, not drawn from the seed.
- **Wrong:** a node whose lease has run out can still answer if it runs a message before it next looks at its timers, and no signal says when that window has passed.
- **Where:** the pinned runtime.
- **Fixed:** open.

## 4. A holder replaced while idle hears nothing

- **Scenario:** `lost_ownership_is_signalled` seed 0, every seed tried.
- **Found at:** 5adc6e27, first listed.
- **Found by:** (a) DST, with the fault it needed: a holder replaced while idle, scripted by the conformance kit, not drawn from the seed.
- **Wrong:** the runtime tells whoever runs a node only of handed-off actors, stops and failed replies. A holder with a run in hand hears through that run's reply, and an idle one hears nothing.
- **Where:** the pinned runtime.
- **Fixed:** open.

## 5. The start hook can't store the first snapshot

- **Scenario:** `start_hook_can_store_its_first_snapshot` seed 0, every seed tried.
- **Found at:** 5adc6e27, first listed.
- **Found by:** (b) DST, with no fault needed: a hook the runtime lacks, on every seed.
- **Wrong:** the only hook is activation, and its context refuses writes and can't reach ownership or another actor.
- **Where:** the pinned runtime.
- **Fixed:** open.

## 6. A changed byte on a node's disk goes unnoticed

- **Scenario:** `corrupted_disk_keeps_answered_writes` seed 35 at first, now seed 0 and every seed tried; that scenario is retired. In today's suite, the commits storm, `commits_and_logs_hold_through_a_storm` (on main since 32cc28d58), which draws `DiskCorrupted` with the disk's faults (decision 209).
- **Found at:** 5adc6e27.
- **Found by:** (a) DST, with the fault it needed: a changed byte on a node's disk.
- **Wrong:** the next snapshot carries the bad byte to the bucket, which then holds what its owner never committed. Before the audit compared every row, a later restore lacked a write that was answered. A byte changed in the log file has no scenario of its own: the capture runs again and again with no time passing, so a reply waiting on it never leaves.
- **Seen again:** as 24b5b52b1 (9 November) wrote it down, from a run whose log is not in this repo: `a_fire_is_decided_under_every_fault` with this fault on, 4 of 160 seeds (seed 2 first), each ending "a drive was still going after 20000 steps". On seed 2 each step was node 2's capture of `fire-forbidden` at txid 11, run again under a new job with no time passing. With every other fault on and a full disk among them, 120 of 120 seeds passed, and a full disk landed on 33 of 40 counted. So that scenario takes a full disk in and says in its name that it leaves this out.
- **Seed 115:** this same failure. A timer branch pinned it there when seed 35 stopped showing the old message, and a merge replaced that with a pin on every seed.
- **Where:** the pinned runtime.
- **Fixed:** on main since 6c4355918, from work/dst-f6-land (d31355db4 and the commits before it, and the merge with main's observer of a node's disk, 5047db482), with follow-ups at ffe4c5155, on main at 1a6d924ae. The storage holds each read of the rows it owns to what its own process wrote, and its capturer holds what it copies, and at most 4 pages of the database file at each pass and checkpoint, to the chain's sums (`vendor/temperd/crates/storage/src/written.rs`, `Capturer::scrub`; in safe Rust, decision 216). A read that meets a changed byte fails the activation, nothing more of that copy is served or stored, and the next claim restores the actor from the bucket. The judges', the trace check's and the audit's reads mark nothing for the node, and a judge's read that meets a changed byte is kept until that copy reads again, as any failed read is. Main's storms draw no DiskCorrupted, and on them nothing moved: storm-compare against main c55ec46ca, 139 seeds the same, none different, 5 past the bound on both sides. Measured on the commits storm, seeds 0-63, each at most 300 s, at 7a's tip f74a6b292, which turns this fault on: without the branch, 19 pass, 3 seeds end on a changed byte served (38, 43, 55) and 42 on a log never read again (f6N, ws-8); with it (d31355db4 with main c55ec46ca, f6N6, ws-9), 62 pass, seed 1 ends on the audit's key-conflict rule, and seed 50 on a log never read again: a copy a fault changed that its node never read, held for Sesh (run/held-for-sesh.md, 14 Nov, 11:33 AM). In one log on 14 of those seeds at 68eea5bff (f6N-plants, ws-9): with the reads unchecked, 8 end on a changed byte served (5 "a row moved or vanished", 3 "does not decode"); with the scrub off, all 14 pass and 8 take another course, as the scrub found a change there first. At the merge with main's observer, 5047db482 on 7a's tip (f6N7, ws-9), 60 of the commits storm's 64 pass: seed 1 on the audit's key-conflict rule, which 7a's lead is tracing, and seeds 30, 48 and 50 on a log never read again, the class held for Sesh above; since main's decision 217 the judges read the disk itself and see a changed byte the node's page cache hides. storm-compare of 5047db482 against main 1c563c3e3: 146 the same, none different, 6 past the 300 s bound at both. The observer's read is held to what the node's process committed (`Writer::holds_committed`, `Written::check_committed`): rows it never committed, on a disk a landed fault changed, are `ReadFailed::Damaged`, and on any other disk the rows are given as read. The follow-ups (ffe4c5155): a list's mismatch names its first differing row and key, and `Cluster::committed_rows_or_failure`, with no caller since the observer, goes; at 7a's tip with them (f6F, ws-9), every seed of 0-63 ends on the trace and ending it had at 5047db482. The commits storm landed on main at 32cc28d58: at its tip 91537d884, with this fix in, seeds 0-63, 300 s each, on ws-5, 61 pass, and 30, 48 and 50 fail `a_log_has_no_gap` at the run's end on a log never read again, the class held for Sesh (records: run/logs/storms/7a-final-91537d884-64.log); with the waits beside its counter (7fea8c886), at 26069ecda, 61 pass and 28, 34 and 59 fail the same way (waits-final-26069ecda-64.log). In the background checks' 60-dst after each landing at 461772916 (ws-1), which runs the six seeds scenarios/suite/RED.md names for it, 30, 48 and 50 pass and 28, 34 and 59 fail the same way, at the transitions RED.md carries (124963, 38762 and 14552).

## 7. A timer's fire was not one whole move

- **Scenario:** `a_fire_is_one_append_of_the_whole_move` seed 0, five seeds of five.
- **Found at:** 7cc9daae.
- **Found by:** (b) DST, with no fault needed: five seeds of five, a kernel key.
- **Wrong:** a fire kept the key `Caller("")`, which a caller could send and every fire shared. Its arming was never consumed, so the fire's commit and every later one still named that timer as next due.
- **Where:** our code, `crates/temper-kernel`.
- **Fixed:** c93b3625.

## 8. A stopped owner swallowed its wakes

- **Scenario:** `wake_to_a_stopped_owner` seed 0, on the timer branch.
- **Found at:** f2d01c76, by an audit. The scenario's red is at 75794736.
- **Found by:** (e) reading, an audit or a check that is not DST: an audit found it; the scenario was written red after.
- **Wrong:** a stopped owner with its process up answered every wake before Execution looked at it. The scanner kept its route, so every later scan went to the same node and the timer never ran.
- **Where:** the pinned runtime, in our own patch to it.
- **Fixed:** e8a84f44. That patch went when the vendored copy took upstream's own fix of the same thing, 0a12561183, whose design stands (`vendor/temperd/VENDORED.md`, "Dropped, because upstream has the same fix": "a node that admits nothing refuses a wake"). Not rerun for this line.

## 9. A wake past a peer's limit starved a timer

- **Scenario:** `wake_past_a_peers_limit_goes_on_the_next_scan` seed 2, on the timer branch, after a soak of the storm over Messaging (979dc5cbd's message).
- **Found at:** 979dc5cb.
- **Found by:** (b) DST, with no fault needed: a soak's wake storm with a poison actor and one slot; no fault is named.
- **Wrong:** a wake that never left still took a backoff. With one slot and a poison actor first in key order, the timer behind it never ran.
- **Where:** the pinned runtime, in our own patch to it.
- **Fixed:** 11000f90.

## 10. Wakes could fill a peer's limit and turn callers away

- **Scenario:** `wake_burst_leaves_a_caller_room` seed 0, on the timer branch.
- **Found at:** f2d01c76, by an audit. The scenario's red is at 75794736.
- **Found by:** (e) reading, an audit or a check that is not DST: an audit found it, with the limit scaled down to 4; the scenario was written red after.
- **Wrong:** wakes shared a peer's waiting limit with callers, so a backlog of wakes left a caller hearing `TooManyWaiting`. Seen only with the limit scaled down to 4, against a default of 10,000.
- **Where:** the pinned runtime, in our own patch to it.
- **Fixed:** 8c85b255.

## 20. A frame delivered twice can commit a move its caller is told was refused

- **Scenario:** `a_commit_holds_each_follow_on_as_declared` seed 131, at f12e7d63 on branch `dev/dst-strength-seed-131`, under the seed's faults with a duplicated frame among them. Its first failure on main is `a_copied_frame_changes_no_answer`, every seed tried, at fd656559. The scenario on main leaves duplicated frames out because of this and of finding 19, and `truth.rs`, which holds what callers are told, has always left them out.
- **Found at:** f12e7d63.
- **Found by:** (a) DST, with the fault it needed: a duplicated frame.
- **Wrong:** a request's first delivery runs on a log with no such record and is refused `NoSuchRecord`, which writes nothing. Its second delivery runs after a move has made the record, and commits at position 1. The first run's reply goes out, and the caller hears refused while a log holds its move. So a write is told refused with its move committed, which S-COMMIT-02 says never happens. Nothing dedups a refused request: S-COMMIT-03's index holds only what committed. The same goes for a frame the runtime refuses: the runtime says it never ran, the caller hears failed, and its copy can still run.
- **Shown:** the event trace of that seed: `Note/work-32` refused at transition 832 to 847, its duplicate committing `commit/...01` at 864, and `answered call32 Note/work-32 Ok(Refused { reason: NoSuchRecord })` at 880. The same trace has `Open/work-28` told `NeverRan(Refused(Fenced))` at 669, and the same body committing `commit/...00` at 850, with its send already ended, so that run can only be a copy's.
- **Not shown:** whether a network outside the simulator can deliver a frame twice to the machine. The simulator's `MessageDuplicated` fault does, as a proxy that retries would.
- **Where:** the pinned runtime, `crates/messaging` under `vendor/temperd`. A frame that arrives twice ran its message twice, and the machine can't tell: both runs are one body, and it may keep nothing of a refusal.
- **Fixed:** d58fcf1e. A frame is its sender's process, its sequence and its try, and a copy of one a process has read runs nothing and adds nothing to what its caller hears. A refusal still writes nothing and keeps no key, so a caller's own retry is still a new send, decided on the log it finds. With the fix, that seed passes at `dev/dst-strength-seed-131`, as does every seed from 0 to 199 of that scenario and of the eight beside it there. A copy past the boots it kept still ran: finding 32.

## 21. A caller's own attempts under one key can end refused and committed

- **Scenario:** `answers_hold_under_heavy_load` seed 176 at 9ddc2246 on `scratch/heavy-try`, `FinishLine/c6-25`, with no duplicated frame needed. `each_attempt_answers_for_itself` holds what stays true of it, on every seed.
- **Found at:** 9ddc2246, for a client out of patience. d58fcf1e, for a first attempt that comes last.
- **Found by:** (a) DST, with the fault it needed: a second attempt that overlaps its first, under the heavy scenarios' faults; the code does what the model says.
- **Wrong:** a refusal stores nothing, so it says nothing of another attempt under its key. A client sends a second attempt with its first still out: the first is refused, the record is made, and the second commits. Or a caller told unknown asks again, and its retry passes the first attempt on the way and is refused: the record is made, and the first attempt arrives and commits. These are two sends, each run once, so finding 20's fix does not reach them. Read across a caller's attempts, S-COMMIT-02's "nothing of its move was committed" and its "a repeat settles a remaining unknown" don't hold here. A refusal that stores nothing, which section 0 and the model's `Request` require, and those can't both hold.
- **Shown:** both shapes, in that scenario's two scripts, seeds 0 to 199. In a scratch count at b80d8db3, a caller heard a commit on a key it had heard refused 493 times, in 184 of 200 seeds of `answers_hold_under_heavy_load`, all with finding 20's fix in, so none of them from a copy. That count includes the asks made once more when the faults end, so it doesn't say how many overlapped. No refusal was decided on a log holding its key's commit: `Promises` in `crates/temper-scenarios/src/heavy.rs` fails a run for that, and every seed passed.
- **How often while the faults are on:** counted at 7dc108d5 up to the moment the faults end, before any ask is made once more, so every one of these overlapped: in 54 of 431 runs of the two heavy scenarios, 60 keys told refused then committed in some log, and 37 of those keys were then told a receipt.
- **Not shown:** how often a first attempt can come last on the production transport, where a frame a node has read but not run is the only way to be late past a broken connection.
- **Where:** the promise, not the code. The code does what the model's `Request` and S-1(c) say.
- **Fixed:** not fixed. A default on S-COMMIT-03 reads a refusal as answering only its own attempt, as of the position it names, and that waits on Sesh. So a receipt settles a key and a refusal does not, while a caller has another attempt out. Nothing holds a client to any way of retrying.

## 23. A message's end with no declared path was a commit nothing could read

- **Scenario:** `a_fire_is_checked_at_the_position_it_fills` seed 0, then `a_kernel_commit_holds_its_time_due_and_bundle` seed 0.
- **Found at:** fad2c9b5, on the way to main, and then ff398ef2.
- **Found by:** (b) DST, with no fault needed: seed 0, a bookkeeping commit.
- **Wrong:** a message whose sender declares no path for how it ended was journaled under the message's cause and the kernel's action, which no app declares, so a commit under a move's cause named no move. Made a bookkeeping commit, it then named its cause twice, in `caused_by` as well as its kernel cause.
- **Where:** our code, `crates/temper-kernel/src/commit/delivery.rs`.
- **Fixed:** 625316a3, as a bookkeeping commit about the move that sent the message, with the message's place in its `message_outcome`.

## 34. A commit's row read its message outcome and its outside effects in the other order from how it wrote them

- **Scenario:** `effect_key_is_stored_and_kept_on_every_attempt` seed 0, with 12 others of `every_asked_effect_reaches_egress`'s unit and every scenario here, on the way to main.
- **Found at:** 45f65740, a merge of main's outside effects into delivery that was never pushed.
- **Found by:** (b) DST, with no fault needed: seed 0, a merge's row order.
- **Wrong:** `CommitRecord::to_row` wrote the effects and then the outcome, and `from_row` read the outcome first, so a row with either read as "Malformed { reading: \"a byte\" }" and the log stopped there.
- **Where:** our code, `crates/temper-kernel/src/commit.rs`.
- **Fixed:** a167780b, reading them in the order they are written.

## 22. A rule that compared two rows whole refused every move once the clock had moved

- **Scenario:** `a_quint_rule_compares_rows_by_their_fields` seed 1. First seen in 6 of 280 runs of private ports through the same path, on 3 apps, whose ids are kept outside this repo.
- **Found at:** 581e7bcf for the public scenario. What first said so was `scenarios/kernel/quint-apps/watching.rs`, comparing a refusal with the one step.
- **Found by:** (b) DST, with no fault needed: a rule over two rows once the clock moved.
- **Wrong:** a step rule such as `a.status == Retired implies a == { ...b, status: Retired }` is true to Quint, whose rows hold only what `Row` declares. A row in the kernel also holds `created` and `updated`, and the move sets `updated`, so the equality read false as soon as a commit's time differed from the last, and the move was refused as `RuleBroken`. A grep finds such a rule in 12 of the private ports, so one of those apps could never make those moves.
- **Where:** our code, `temper-quint`'s lowering of `==` and `!=`.
- **Fixed:** the commit after the one that lists this. `==` and `!=` on a record-shaped value compare the fields its type declares, and a comparison of anything else is unchanged.

## 25. A commit a full disk refuses is tried again at once, for as long as the disk stays full

- **Scenario:** `every_asked_effect_reaches_egress` seeds 34, 147 and 229, in this unit's first runs of it.
- **Found by:** (a) DST, with the fault it needed: a full disk.
- **Where:** the pinned runtime, `Execution`'s commit failure and `Timers`' reconcile. A due timer's run whose commit fails with "database or disk is full" rolls back and runs again with no wait, and so does the library run that moves its wake entry, each with its own PUT and DELETE of that entry in the bucket. On a production node that is a loop of bucket writes until the disk has room, and in a run a drive with no time passing never ends ("a drive was still going after 20000 steps").
- **Fixed:** open in the runtime. The simulator's tick now holds a bounded number of steps while a disk is full, so time does pass and the disk's term ends (finding 26).

## 44. A node's request handler answered every first move with an engine error

- **Scenario:** `a_read_of_nothing_claims_nothing` seed 1, seed 2.
- **Found at:** 0c633f6c, on a checkout not on main, with the authorizer on every machine.
- **Found by:** (b) DST, with no fault needed: every first move through the authorizer.
- **Wrong:** a machine with no request handler refuses every move, as it must, and `intercept` makes one to decide a request on an actor with no files. So a first move the step let through came back `PolicyEngine` from the request handler, and no first move through a node's request handler could make an actor.
- **Where:** our code.
- **Fixed:** b17fdc54, now on main: what the step lets through goes to the actor, whose machine a host has handed its authorizer.

## 28. A verified person read as no person in a policy statement

- **Scenario:** `acting_for_is_the_person_behind_the_move` seeds 1, 2 and 3, each on its own assertion. An audit of the policy engine found the same bug by a scratch scenario.
- **Found at:** 44f5abb5, in the second round of wrong changes in `docs/DST-STRENGTH.md`.
- **Found by:** (b) DST, with no fault needed: a scenario of the strength round, each seed on its own assertion.
- **Wrong:** `crates/temper-kernel/src/policy.rs` read the commit's stored `acting_for`, and the production authorizer stores none for a person calling for themselves. So Cedar read a verified person as the typed value meaning no person, while a guard and the library's `acting_for` read them as themselves. A forbid naming that person stopped no one, which lets them past policy, and a permit naming a record's owner refused its owner.
- **Shown:** on seed 1, `NotBanned by <the banned person's id> is in its log at 1, and nothing that policy lets through asked it`. On seed 3, `<the owner's id> moving Mine on c0 must end as Applied, and it answered Refused { reason: PolicyRefused }`.
- **Not shown:** this reaches no node yet, since `ServedMachine` runs no authorizer until `work/authorization` lands.
- **Why nothing caught it:** `twins.rs`, `ledger.rs`, `orders_with_an_authorizer.rs` and the fixtures of `checks/49-policy-typed` and `checks/49-read-authorization` build a person with themselves as `acting_for`, which the authorizer never does.
- **Where:** our code.
- **Fixed:** in the commit that adds this entry. It reads `Principal::person()`, as the step does.

## 33. How long ago something was read below zero in a policy statement

- **Scenario:** `a_condition_decides_what_it_says` seeds 1 and 2. An audit of the policy engine found the same bug by a scratch scenario.
- **Found at:** bcd9c2d2, in the second round of wrong changes in `docs/DST-STRENGTH.md`.
- **Found by:** (b) DST, with no fault needed: a scenario of the strength round.
- **Wrong:** `crates/temper-step/src/interpret/cedar_form.rs` gave a time between two times Cedar's subtraction. The step and the library read the count between them whichever comes first, so `between(this.created, now)` was the time since in a guard and that time below zero in a statement. A permit on it never held. A forbid on it never fired, which lets a caller past policy.
- **Shown:** on seed 1, `alice moving SinceMade on d0 must end as Applied, and it answered Refused { reason: PolicyRefused }`. The audit's scratch scenario showed the forbid: a move it should have stopped in its log.
- **Why nothing caught it:** `checks/49-policy-typed`'s one case of it compares two equal times, so the answer is zero either way.
- **Where:** our code.
- **Fixed:** in the commit that adds this entry. Cedar reads the later less the earlier.

## 40. A claim that reached another actor ran there

- **Scenario:** `each_value_stays_with_one_record_under_faults`, seeds 782, 799, 813, 839 and 848, among 14 of 1000.
- **Found at:** 3f671143.
- **Found by:** (a) DST, with the fault it needed: the Takeover fault's re-aiming, the harness's own (finding 15), which an outside caller's routing would not do.
- **Wrong:** a claim that reached a record's actor took the slot in that record's log, so a value's hold sat where its registry could not see it. A granted move had the same way in, against S-COMMIT-04's "committed in the actor its id names". That one was read from the code, and no run was seen failing on it. The Takeover fault's re-aiming (finding 15) is what sent them there, and an outside caller's routing would not.
- **Where:** our code: `MoveMachine::handle`.
- **Fixed:** 80be6785, where each runs only on the actor it names.

## 41. After the faults, some actors stay unreachable with a node lost for good

- **Scenario:** `each_value_stays_with_one_record_under_faults` with its reads retried across nodes, as written in that unit's issue to its scenario writer, seeds 94 and 119 of 300.
- **Found at:** bca5a991, on a scratch copy of the scenario.
- **Found by:** (a) DST, with the fault it needed: a node lost for good; where it sits is not settled.
- **Wrong:** with one node lost for good, some actors answer every read with `NeverRan(BudgetUsed)` or `NeverRan(Refused(ShuttingDown))` for over 3,000 simulated seconds, through repeated `Sim::quiet`, with no new claim of the actor, while other actors on the same nodes answer. It may be a node stuck shutting down with work outstanding, which `Cluster::stopped` does not count, so nothing revives it. That is not confirmed.
- **Where:** not settled: the pinned runtime or the simulator.
- **Fixed:** open.

## 32. A copy that outlasted the boots a node keeps ran as a frame never read

- **Scenario:** `a_copy_outlasts_the_boots_a_node_remembers`, every seed tried, at 46c4f525.
- **Found at:** 46c4f525, by an audit of d58fcf1e, which brought it in.
- **Found by:** (e) reading, an audit or a check that is not DST: an audit of d58fcf1e found it; its scenario, written after, needs duplicated frames and restarts.
- **Wrong:** d58fcf1e kept the frames of a sending node's four newest boots and dropped any older one whole, so a copy of a frame of a dropped boot found nothing and ran as a frame never read. A caller's move is refused, its node restarts four more times with a copy still on its way, the record is made, and the copy commits the move its caller was told was refused, which is finding 20 again. "Newest" went by a boot's number, and the runtime asks only that a boot's number be fresh. So a live boot with the lowest number lost what it had read on every frame: with a harness whose boots count down, the copy of a frame of the newest boot ran too, every seed tried.
- **Not shown:** that a network outside the simulator can do this. It takes a frame that outlives four restarts of its sender, on top of finding 20's question of whether a frame can arrive twice at all.
- **Where:** the pinned runtime, `crates/messaging` under `vendor/temperd`.
- **Fixed:** 67924c51. A boot pushed out keeps a line above all it ever sent, so nothing of it runs, and the boot that goes is the one first read longest ago.

## 35. A deploy under another move's key was told it committed

- **Scenario:** `a_key_on_the_control_actor_answers_only_its_move` seed 1.
- **Found at:** bfe90200, in the second round of wrong changes in `docs/DST-STRENGTH.md`.
- **Found by:** (b) DST, with no fault needed: a scenario of the strength round.
- **Wrong:** an app's control actor answered a key by the first commit that held it, whatever that commit was. So a deploy under a proposal's key answered `Committed` at the proposal's position, with no pointer moved, and so did a deploy under another caller's key or of another proposal. A proposal under a deploy's key answered `Proposed` at the deploy's position.
- **Shown:** `a deploy under a proposal's key must be a conflict of its key, and answered Committed { position: 0 }`.
- **Not shown:** the first route digests a caller's key with what it is the key of, so through it a proposal's key can't reach a deploy. Another caller's key can, by reading: that digest holds no caller. This was not run through the route.
- **Where:** our code, `crates/temper-kernel/src/control.rs`.
- **Fixed:** in the commit that adds this entry. A key answers only the move it made: its kind, its caller and what it wrote. Anything else is `ControlRefusal::KeyConflict`, which the route answers as `key_conflict`.

## 36. An app's control actor stopped loading its app's bundle at its start

- **Scenario:** `boot_with_a_corrupt_record_and_a_malformed_bundle` seeds 1 and 2, when `MachineFrom` began making the machine a node runs.
- **Found at:** 7c0d9693, on `work/first-path`, before it reached main.
- **Found by:** (b) DST, with no fault needed: a malformed bundle, which is input, not a fault.
- **Wrong:** a control actor's start read its log and nothing else, so an app whose bundle can't be loaded stood as `Ready`, and what stands for its status said nothing of it.
- **Where:** our code, `ServedMachine::recovered`.
- **Fixed:** 5ee99345. The control actor's start loads what its node holds of the bundle first, so the failure stays that app's and shows as its status.

## 212. A disk that failed was reported as a corrupt record (numbered 40 until 13 November, when two findings held it)

- **Scenario:** `a_read_of_nothing_claims_nothing` seed 0, `ready_means_recovered` seed 1, `a_full_store_reports_failed_and_delays_no_one` seed 0, `a_start_that_panics_stays_in_its_app` seed 0.
- **Found at:** d6cd195c.
- **Found by:** (a) DST, with the fault it needed: a disk that failed or filled.
- **Wrong:** `NodeStarts::store_failed` called anything that was not out of room `CorruptRecord`, so a healthy actor on a disk that failed reported its record corrupt. By the same rule `StartFailure::of_hook` called every error it did not know a panic, a cancelled hook and a store's error among them. That second part was read in the code and not seen failing on its own.
- **Where:** our code, with what it read from the pinned runtime.
- **Fixed:** this push. The runtime now says of a stored file that does not read, and of a hook that panicked. Only the first is `CorruptRecord` and only the second `Panicked`. Anything else is `StoreCannotWrite` or `RecoveryFailed`, which say nothing of what the actor holds.

## 213. An authorizer claimed an actor for anything a node's own machine ran (numbered 41 until 13 November, when two findings held it)

- **Scenario:** `ingress_answers_under_the_apps_own_bundle` seed 0, `a_read_of_no_platform_log_claims_nothing` seed 0.
- **Found at:** d6cd195c.
- **Found by:** (b) DST, with no fault needed: a read of an actor with no files.
- **Wrong:** `intercept` asked `M::machine()` with no scope and no bundle. A `ServedMachine` then had nothing to say and a `PlatformMachine` said nothing of a log's request, so a read of an actor with no files claimed it and stored a first snapshot, against S-CLUSTER-02's default, on every machine a node runs. On a host with two apps it could also have answered from the wrong app's table.
- **Where:** our code.
- **Fixed:** this push. The authorizer tells the machine its scope and its app's bundle as a start does, and a platform log answers for itself.

## 45. A move that claims failed behind the authorizer, and a message there left for an actor no authorizer reads

- **Scenario:** `a_value_is_claimed_under_its_actor_name` seed 1, and `a_message_reaches_its_receivers_actor_name` seed 1.
- **Found at:** 18bdfa73, after a probe of a stricter check on every move showed a Quint app's first move answering 503 for a name it did not expect.
- **Found by:** (b) DST, with no fault needed: a probe of a stricter check on every move.
- **Wrong:** the actor names a record's actor `<Set>-<id>`, and the machine took an actor's name for its record's id. So behind the actor name encoder, a granted move failed its check of which actor it was for, and every move that gives a value of a unique key ended unknown. A conflict read the holder by its actor's name, found nothing, and named no one. A value given up was never released, since the release named the sender by its record's id and the hold named it by its actor's. A message went to its receiver's id, on an actor the actor name encoder never reads, so what it moved or made was out of every caller's reach, and its answer came back to a third name, so the sender journaled it unknown. No scenario ran any of this: the scenarios of claims and messages each name an actor by its record's id.
- **Where:** our code: `MoveMachine::handle`, `MoveMachine::claims_needed`, `Pending::copy_from`, and `ClaimedMove::heard`.
- **Fixed:** in the commit before this entry. `claims::actor_name` is the one place that says what the egress calls an actor, and the route calls it. A granted move is held to either of an actor's two names, a claim and a copy of a message go by the name the actor's start was told, a message from an actor the actor named goes to what the actor name encoder would ask, and a conflict reads and names the record by its id.

## 46. An outside caller's path made a second record of one id

- **Scenario:** `a_path_names_the_record_it_moves` seed 1, by an outside caller's path, and `a_move_names_a_record_of_its_actor` seed 1, by a raw move.
- **Found at:** the second round of wrong changes in `docs/DST-STRENGTH.md`. Both still failed at 93e20fba, with main merged in at c8c61c76, on a branch of their own until this was fixed. There the machine held a granted move to its actor's names, and a move with no grant still wasn't.
- **Found by:** (b) DST, with no fault needed: a scenario of the strength round.
- **Wrong:** S-COMMIT-04 says a record commits in the actor its id names, and a path's set is part of that name. With `Note('n1')` already made, `POST /apps/<id>/tdata/Elsewhere('n1')/App.write` answers `recorded` at `...-Elsewhere-n1`, and there are two notes `n1`. The route doesn't read its set against the action's record, and the machine doesn't read a move's record against its actor.
- **Shown:** `a path naming a set no app declares made a second note n1`, and `a move naming a record of no actor here committed`.
- **Not shown:** what a second record does to a read of the first, or to anything that reads across a set. No scenario on main asks this. A child a move makes has an id in the step's form (`7:order-1a`), which `root_of` doesn't read back, so the hold asks the log about those. `actor_of_record` and `move_is_for_me` still take such a child for an actor of its own, so by reading, a granted move on one would stop there. No scenario runs that.
- **Where:** our code, `crates/temper-api/src/lib.rs` and `crates/temper-kernel/src/commit.rs`.
- **Fixed:** an outside caller's path, in the commit that adds this line. Its route tells the actor the set its path names, and the machine refuses a set other than its action's record as `undeclared_action`, with or without `Api::hold`. `a_path_names_its_actions_record` holds it, and its seeds 0 to 3 failed at 03e121a8 with `Elsewhere('one')/App.make_tag` committing a second tag. A raw move, in the commit that adds this sentence: `decide`, which every move goes through, refuses as `NoSuchRecord` a record whose id doesn't name this actor and that its log doesn't hold, so nothing commits there whatever caused the move, and an ask hears the same. `a_move_names_a_record_of_its_actor` and `a_permit_moves_only_a_record_of_its_actor` hold it. Scenarios that named a record by its actor's whole name, or an actor by a word of their own, now name each truly.

## 48. A read's option with no IR to read it by was answered as an outage

- **Scenario:** `read_route_returns_authorized_records` seed 2.
- **Found at:** 1e04dd3b, on the way to main.
- **Found by:** (b) DST, with no fault needed: seed 2, a route with no IR.
- **Wrong:** `temper-api` answered `$select` on a route holding no app's IR with `503 description_not_held`, which says to ask again, and asking again never changes it.
- **Where:** our code.
- **Fixed:** 2271a414, a typed refusal.

## 49. A refused move that named its action lost what it refused by

- **Scenario:** `a_route_says_what_a_refusal_says` seed 0.
- **Found at:** the merge of main into d9427f80, which is on main.
- **Found by:** (b) DST, with no fault needed: seed 0, a merge.
- **Wrong:** `temper-api` answered an undeclared action with its name and without `refused_by`, `would_pass`, `how_to_ask` and `words`, since naming it went round what S-POLICY-06 hands a refused caller.
- **Where:** our code.
- **Fixed:** the push that brings this line: naming an action and a pinned refusal both go through `telling`, and what the policy refused is what its caller hears.
## 47. A start's read could answer from what its connection had cached, over a row gone bad on the disk

- **Scenario:** `a_bad_row_fails_its_own_start` seed 3.
- **Found at:** 540802e3, the first commit where a start reads only the end of its log (S-CLUSTER-06), on the way to main.
- **Found by:** (a) DST, with the fault it needed: a row gone bad on the disk.
- **Wrong:** the row went bad on the disk while the page that holds it stood in the page cache of the connection a start reads through, left there by the simulator's own look at what a restore gave and, in production, by a restore's check on a short log. So a start reported ready over a row the next reader found bad. It stayed hidden while a start folded the whole log, which read past what the cache could hold.
- **Where:** the pinned runtime (`vendor/temperd/crates/execution/src/actor.rs`, `crates/storage/src/db.rs`).
- **Fixed:** in this push. An activation's hook lets go of what its connection has cached before its first read, so it reads the disk.

## 214. A bundle's repeated statements spent none of its budget (numbered 48 until 13 November, when two findings held it)

- **Scenario:** `a_request_is_weighed_before_it_is_read` seed 1.
- **Found at:** 7740bb82, on a checkout not on main, with statements named by what they say.
- **Found by:** (b) DST, with no fault needed: a bundle's repeated statements.
- **Wrong:** two statements that say the same thing are one (S-POLICY-01's default), and the authorizer dropped a repeat before it weighed it. So a bundle past the ceiling only by its repeats decided a move that must end as an engine error (S-AUTH-11).
- **Where:** our code.
- **Fixed:** 1365ff13, now on main: Cedar holds one, and each still weighs what it would.

## 215. The machine a node hosts handed nobody its authorizer (numbered 49 until 13 November, when two findings held it)

- **Scenario:** `no_statement_permits_no_move` seed 1, and every scenario that moves a record through `MachineFrom`.
- **Found at:** 7740bb82, on a checkout not on main, once main's `PlatformMachine` wrapped the `MoveMachine` a host hands its authorizer to.
- **Found by:** (b) DST, with no fault needed: every move through MachineFrom.
- **Wrong:** `PlatformMachine` took the trait's empty `answers_through`, so the authorizer stopped there, and every move on a node was refused with an engine error. It refused, so nothing moved that shouldn't have, and nothing moved that should.
- **Where:** our code.
- **Fixed:** 1365ff13, now on main.

## 56. A caller the policy refused heard a record's state, a guard's sentence and how far its log was

- **Scenario:** `a_stranger_hears_one_answer_to_a_move`, `a_stranger_hears_one_answer_to_a_read`, `a_used_key_tells_a_stranger_nothing`, `a_statement_of_a_record_not_there_holds_nothing` and `ingress_checks_policy_first`, each seed 1, and the rest in `scenarios/policy/policy-first/RED.md`.
- **Found at:** 52a72530, on main's ed6e6ea9.
- **Found by:** (b) DST, with no fault needed: seed 1 of each policy-first scenario.
- **Wrong:** `MoveMachine::decide` ran the step before it asked the policy. A caller with no permit heard `record_exists`, `no_such_record`, `wrong_status`, a guard with its sentence, `record_moved` and a key's conflict; a read told anyone that a record wasn't there, and how far its log had come, and so did a refused move's outcome, `POST /api/authorize` and a keyless write. A forbid that read the record named itself only where it held, to callers it stopped nothing of. A node's request handler held no authorizer, so a first move the policy refused claimed its actor.
- **Where:** our code.
- **Fixed:** in the push that adds this line: policy decides first (Sesh, decision 99). The raw reply of a refused move keeps the position it was decided on, which a node's checks read, and what a caller hears (`write_outcome`) says none. Still open: a record past the policy's limit on values answers an engine error where a small one is refused, whoever asks.

## 55. A 409 on a timer's entry left an armed timer with nothing to wake it

- **Scenario:** `a_409_on_a_timers_entry_loses_no_timer` seed 0.
- **Found at:** 070b38d2. Upstream's work against S3 itself named this first (its 2145081d9a), and this scenario then failed on our copy, so DST reproduced it and did not find it.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: upstream's work against S3 itself named it first.
- **Wrong:** the bucket client read S3's 409 as a conflict, and the timers core reads a conflict on an entry as an earlier send having landed. The move's reply said Ok with no entry in the bucket, so once the actor left memory nothing would wake it for its timer.
- **Where:** the pinned runtime.
- **Fixed:** 2e49f198.
## 54. A stale ready hid a failed control actor

- **Scenario:** `a_failed_control_actor_fails_its_app` seed 0.
- **Found at:** cd57ccf9, by an audit's probe, on every seed it ran. On record at fad711fa.
- **Found by:** (a) DST, with the fault it needed: a holder stalled past its lease and a start that failed, in an audit's probe.
- **Wrong:** `app_status_of` said ready if any node said ready, and `status_of` kept `(Ready, NotHeld)` and a same-epoch `Serving` with no order between nodes. So a holder that stalled past its lease still said ready after the next start, on another node, had failed: `[(2, Failed { why: CorruptRecord }), (3, Starting), (1, Ready { read: Absent })]`, and the app stood as ready. S-TENANT-05 says a failure of an app's control actor fails that app.
- **Where:** our code, `crates/temper-kernel/src/start.rs`.
- **Fixed:** this push. `app_status_of` goes by the latest start that has ended, by its epoch, and one still going takes nothing back. The scenario itself is left out of this push: its last step is a `Load`, which no correct machine can turn into a start when another node's record or a stale holder stands in the way, and its writer has that.

## 51. A read of a control actor with no files claimed it

- **Scenario:** `a_read_of_no_control_actor_claims_nothing` seed 0.
- **Found at:** cd57ccf9, by an audit's probe, on every seed it ran. On record at fad711fa.
- **Found by:** (b) DST, with no fault needed: an audit's probe, seed 0.
- **Wrong:** `ServedMachine::told_on_nothing` sent anything that read as a `ControlRequest` to the actor, so a read of the pointer through the authorizer left owner epoch 1 and a first snapshot, against S-CLUSTER-02's default. It went by the bytes alone, so the same bytes claimed an ordinary actor with no files too.
- **Where:** our code, `crates/temper-kernel/src/served.rs`.
- **Fixed:** this push. An authorizer hands a machine the scope it minted, as a start hands `recovered` its own, so an app's control actor answers on no rows what leaves nothing, and those bytes are nothing to any other actor.

## 52. A production node's configuration refused requests as it came back

- **Scenario:** `a_request_before_ready_waits_for_its_answer` seed 0, on `Options::as_a_node_runs`.
- **Found at:** cd57ccf9, by an audit's probe of a read on 8 seeds with the seam off, which failed on 2. On record at fad711fa, with a read and a move for each of three orders, on all 4 seeds run.
- **Found by:** (b) DST, with no fault needed: an audit's probe with the seam off, nothing gone wrong.
- **Wrong:** `Node::start` leaves the seam off, so `booting` is false, and a node with no lease yet refuses with `Fenced`. A request sent as the nodes come back, with nothing gone wrong, ends `NeverRan(Refused(Fenced))`, against S-CLUSTER-03's "wait". Nothing saw it because the scenarios run with the seam on, and because `ready_means_recovered` accepts a failure for its early read.
- **Where:** our code: what `vendor/temperd/crates/runtime/src/node.rs` starts a node on.
- **Fixed:** this push. `Config::waits_for_its_lease`, on in `Config::of_a_node`, holds what comes in until the node has its lease, as the seam does. It leaves the seam off on a production node, where a lapsed lease ends the process, which `checks/44-serve-runs` holds, and it is one line to take back if the lead turns the seam on there.

## 100. A log the kernel runs committed whatever a caller sent it

- **Scenario:** `caller_text_stops_at_its_type` seed 1, and `a_proposal_holds_only_bundle_hashes` seed 1.
- **Found at:** 4a47a500, on seeds 1 to 3 of each.
- **Found by:** (b) DST, with no fault needed: seeds 1 to 3, a caller's text.
- **Wrong:** A platform log held any text with something in it as an issuer, an audience, a readable name, a certificate or a sealed subject, so a URL holding a credential or a query went in, and it held anything beside a key's parts and an app's id in any form it read. A control actor journaled any text as a bundle or a parent, and a verdict's text as why it refused. So a secret a caller sent there reached the log as text, against S-DOOR-09 and C-03, and `checks/44-secret-type` had been loosened to let it.
- **Where:** our code, `crates/temper-kernel/src/platform.rs` and `control.rs`.
- **Fixed:** this push. Those logs' commits hold only a `Fact`, each part read by its own type first (`crates/temper-kernel/src/facts.rs`), and the check holds that again.

## 117. An ask about a move told a caller no statement permits what state a record is in

- **Scenario:** `an_ask_hears_what_its_move_would` seed 1, and `a_caller_no_statement_permits_reaches_nothing` seed 1 through the production API.
- **Found at:** 16987a98, the authorizer's landing, and on main since.
- **Found by:** (b) DST, with no fault needed: seed 1, through the production API.
- **Wrong:** `POST /api/authorize` answered what stopped the step. An agent no statement names heard `wrong_status` of a closed note and `not_allowed` of an open one, and a guard's words where one stopped it. Its own move says `not_allowed` of both, as `a_refusal_says_nothing_its_caller_may_not_read` holds, so an ask was a way round that.
- **Where:** our code.
- **Fixed:** fb8c055f1, policy first, which finding 56 records: the same bug, found by that unit on the same code while this round ran. This round's own fix, 7dc3cafd2, came out when main's merged in, since policy first decides before the step and an ask hears what its move would with nothing more.

## 118. A node's request handler decided a first move with no authorizer

- **Scenario:** `a_guard_at_ingress_says_nothing_to_a_stranger` seed 1, and `ingress_uses_the_nodes_policy_statements` seed 1 on the branch `work/request handler-ask-at`, held off main until it passes 200 seeds.
- **Found at:** 16987a98. Finding 44's fix sent a move on to its actor and left the rest.
- **Found by:** (b) DST, with no fault needed: seed 1, a node's request handler.
- **Wrong:** `intercept` made a machine no one had handed a request handler. An ask about a first move is no `MoveReply`, so it came back an engine error: a person a statement permits, asking about an id with no files, heard `allowed: false`. A first move a guard stops was told as a declaration, so a stranger heard the guard's sentence and how it reads, which the same move at its actor doesn't say. No API scenario reached a node's request handler, since their shells call `sim.send`.
- **Where:** our code.
- **Fixed:** fb8c055f1, policy first, which hands a node's request handler the same authorizer this round's 7dc3cafd2 did, with the same three lines. Finding 56's `ingress_checks_policy_first` is that unit's scenario of it. It costs one authorizer per cold request on an actor with no files.

## 119. A machine no host had handed an authorizer read every field to anyone

- **Scenario:** `a_machine_without_an_authorizer_reads_nothing` seed 1.
- **Found at:** 16987a98.
- **Found by:** (b) DST, with no fault needed: seed 1, a machine with no authorizer.
- **Wrong:** a machine with no authorizer refuses every move, and `AuthorizedRead::mint` with no authorizer let every field through to any caller. So a node whose machine lost its authorizer, as finding 215's did, would have moved nothing and read everything. No scenario read through it, and nothing reached it on the paths that run today.
- **Where:** our code.
- **Fixed:** d5ca7360a, on policy first: no authorizer to ask ends a read as an engine error, as it ends a move. Policy first's `read_of_nothing` already said nothing to a caller where no authorizer can be asked; this is the read of a record that is there.

## 216. A create-app's first answer and its repeat differed (numbered 56 until 13 November, when two findings held it)

- **Scenario:** `one_request_delivered_twice_is_one_move` seeds 0, 1 and 2, with `marks_say_who_makes_an_app` and the rest of `scenarios/read/first-path` answering 503 on the same seeds.
- **Found at:** 266147ac on the branch `work/grants-and-owners-red`, a commit that did not reach main. The seeds may have moved since.
- **Found by:** (b) DST, with no fault needed: a request sent twice by the script, not a duplicated frame.
- **Wrong:** a repeat of a create-app read what it made from the commit, and had been told to say where the app's actors are. Its first delivery wrote its answer by hand and left that out, so the two answers differed, and the route that tells a new app's control actor its first owner had no name to send to.
- **Where:** our code.
- **Fixed:** c900235f, on that branch, and on main since: the first answer says it too.

## 99. A commit kept a caller's key and trace context as whatever came

- **Scenario:** `a_key_and_a_trace_stop_at_their_types` seed 1, and `a_control_key_stops_at_its_type` seed 1.
- **Found at:** c2c12bb48, on seeds 1 to 3 of each.
- **Found by:** (b) DST, with no fault needed: seeds 1 to 3, a caller's key.
- **Wrong:** A key of any bytes within its bound went in a commit, so one with line ends or a control character did, and a control actor took any at all. A trace context was any bytes. So what a caller pasted there reached the log untyped, against S-DOOR-09 and C-03.
- **Where:** our code, `crates/temper-kernel/src/commit.rs` and `control.rs`.
- **Fixed:** this push. A key is a `CallerKey`, refused like a missing one when it is no key, and a trace context a `TraceContext`, a W3C traceparent, and one that is not is ignored as W3C says a receiver does: each in `crates/temper-kernel/src/facts.rs`, read at the commit line itself, and `checks/44-secret-type` holds that.

## 57. Admission refused every bundle: this release's key named a checker that no longer ran

- **Scenario:** none: this is the admission program itself, which the simulator doesn't run. Used as a user, `temper-admission --bundle docs/first-run/spec.qnt --store <dir>` with its pinned tools, `docs/used-as-a-user/user-breaker.md`.
- **Found at:** 1aaa8c75.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user; the simulator does not run admission.
- **Wrong:** it said `admission: will not run: the proof checker is not the one this release's key names`, of every bundle, `docs/first-run/spec.qnt` among them, so no new app could be served on main. `checks/44-serve-runs` and `tools/first-run/run.sh` stop here too. The checker moved to `small-checker-4` (074c4c924) and `small-checker-5` (7cf0dd7fb) with new rules, while `THIS_RELEASE` stayed at 3 and the table's old hash. FIRST-RUN's run at 9f228485 has neither move. `checks/44-admission-no-modes` holds the pair, but `checks/admission-binary/fixtures.rs` adds what it finds to a check already red on another line, and the checks that run it were hours behind.
- **Where:** our code: `PROOF_CHECKER_VERSION` in `crates/temper-ir/src/limits.rs` and `PROOF_CHECKER_TABLE` in `crates/temper-ir/src/verdict_record.rs`.
- **Fixed:** this push: the key names `small-checker-5` and its table, and `CHECKER_RELEASES` has the new row. The next rule added to the table stops admission again until its author moves the key with it.

## 58. An empty record id read as an outage

- **Scenario:** `what_is_no_id_is_no_outage` seed 0, through the production API. Used as a user first, `docs/used-as-a-user/user-first-time.md`: `POST /apps/<id>/tdata/Loan('')/App.lend` and `GET /apps/<id>/tdata/Loan('')` on a running `temper-serve`, 503 each, at d638a821 and again at 18c715b1.
- **Found at:** d638a821. Also at 8fafb5b8, `docs/used-as-a-user/user-breaker.md`: `Tally('')/App.open` 503 `unavailable`, and an id of 5,000 bytes, past `RECORD_ID`'s 1,024, 503 `unavailable` in 100 ms where S-IR-05 wants a typed refusal.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user first.
- **Wrong:** S-IR-05's default says a read on an invalid id is absent with its code before any store is asked, so it never reads as an outage, and a first move naming one is refused with a typed reason. An empty id was told to come back later. The route kept a record's id as text (`record_of` in `crates/temper-api/src/route.rs`), and the API made it an `OpaqueId` by `new`, which gives an invalid one no bytes, so the request the kernel got did not read.
- **Where:** our code.
- **Fixed:** this push: the route parses the id with `OpaqueId::parse`, so what is no id is an undeclared route, and no store is asked. `an_id_is_held_at_its_route`, on the local branch `work/uft-red`, also asks that a read of an id at `RECORD_ID`'s limit answers `no_such_record`, and it answers 503 in the simulator too, red at 1406620b: that waits on finding 59.

## 59. A record id within its limit can't be stored on an OS file system, and the store retries it without end

- **Scenario:** `a_long_id_is_kept_as_a_short_one`, seeds 0 to 3 at 8f8ea759, once the simulated disk refused a name past 255 bytes (finding 61): the id of 183 bytes, whose actor's name is 255, made its tag and kept it through its holder's death, and the id of 184 bytes was told 503 `unknown`. Found first by use, as below, so DST reproduced this and did not find it. Used as a user on a running `temper-serve`: `Loan('<id>')/App.lend` with ids of 150 and 180 bytes answered 200, and with 255 and 300 bytes no answer within curl's 120 s.
- **Found at:** d638a821.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user first, on the host's disk.
- **Wrong:** an actor's directory under `--data` is named by its whole name, here 73 bytes before the id, and an OS file system refuses a name past 255 bytes. So an id past about 182 bytes in that app could never be written, while `RECORD_ID` allows 1024. The node logged `the store gave up on <actor>: File name too long (os error 36)` 270 times for the 255-byte id and 539 for the 300-byte one, for one request each: an error that can't go away was retried as if it could, and the caller heard nothing.
- **Where:** the pinned runtime's naming of an actor's files (`vendor/temperd`), with `RECORD_ID` in `crates/temper-ir/src/limits.rs`.
- **Fixed:** in the push that adds this line, for the disk: `local_segment` in `vendor/temperd/crates/storage/src/local.rs` names an actor's directory by a digest of its name when its segment is past 255 bytes, and keeps every shorter one as it was. With it the scenario passes, ids of 183, 184, 255, 510 and 800 bytes, and six more near 800 under the seed's faults. For the bucket, S3 takes a key of at most 1,024 bytes, and an actor's keys held its whole segment, so an id past about 920 bytes in that app could never be stored in an S3 bucket. wire-reads' push first held an id in an actor's name only up to 800 bytes (`ID_IN_AN_ACTORS_NAME`) and named a longer one by its digest; under decision 135 that went, and `bucket_segment` in `vendor/temperd/crates/ownership/src/lib.rs` keeps every segment of at most 960 bytes as it was and shortens a longer one by a digest of its name, so an actor's name holds any id as decision 135 writes it and no key passes 1,024 bytes. Still open: a store that meets an error that can't go away still tries again as if it could.

## 60. A node with no verdict for an app that has records started its actors again and again

- **Scenario:** none on main. `a_start_with_no_bundle_is_tried_once_an_ask` on the branch `work/realuse-red` passed seeds 0 to 3 at cf137a3ec: each read and move through the authorizer started the actor at most once, so DST did not reproduce this there, with a sender's budget drawn from none, 2 s and 20 s where a production node's ask has 60 s. Used as a user on a running `temper-serve` started with `--app <prefix> <hash> <a directory with no verdict>` for an app with records and a bundle.
- **Found at:** d638a821.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user; DST did not reproduce it.
- **Wrong:** each read or move of one record answered 503, which is right, but each logged `node: the start of <actor> failed: recovery-failed` about 500 times, so a node told of one wrong directory spends its time starting what it can't start.
- **Where:** our code or the pinned runtime: not looked into.
- **Fixed:** open.
## 62. A node gave up on its bucket's answers after 2 seconds while the bucket had answered in milliseconds

- **Scenario:** none: it is between a production node's socket and its core, which the simulator stands in for. Used as a user, `docs/used-as-a-user/user-big-app.md`, with `user-big-app/tap.py` between `temper-serve` and a SeaweedFS bucket, logging each request and answer by time. `checks/44-serve-runs` failed on it too, from 30bd3500d on. `vendor/temperd/crates/runtime/tests/node_listing.rs` holds it now, on OS threads and loopback HTTP: not DST.
- **Found at:** 58fe5099, on `workspace-temper-v2-7` with a load of 20 to 120 on 16 threads. Also at 8fafb5b8 on `workspace-temper-v2-4`, load 80 to 110, `docs/used-as-a-user/user-breaker.md`: every start, at first, after `kill -9`, after SIGTERM and after a bucket's pause, stopped 0 to 8 times before one held, and one restart stopped on 8 tries in a row; a second node's lives stopped the same way. It came in at 30bd3500d, which brought in `Node::has_files`: 26e1ae07, before it, never failed so. It failed as often at a load of 16 to 25 on a laptop, 6 starts in 7, so it was never load.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user, over OS sockets; DST does not run them.
- **Wrong:** a node's start stopped on 1 to 4 tries in 5, with `S3 startup conditional-write probe failed: Stale("...") was told Failed("deadline elapsed")` (and `Create`, `Duplicate`, `Replace`) about 2.2 s after it began, though the tap shows the bucket answered each of the four probe writes within 10 ms; the lease read that follows `Stale` never went out. Once up, about one move in ten took 2.1 to 2.5 s where the rest took 0.1 to 0.4 s: in the one the tap caught, the node sent nothing to the bucket for 2.25 s after a 200 it had been given, then went on. 2.25 s is `REQUEST_MS` (2000) and `RETRY_MS` (250) in `vendor/temperd/crates/ownership/src/lib.rs`. So an answer that came back was not seen by the core before its deadline.
- **Why:** `Node::has_files` ran on a current-thread runtime of its own over the node's one bucket client. `temper-serve`'s first asks list the cluster log's files while the start probes are out, and a request handler lists on every ask after. A connection a listing opened was driven only while a listing ran, so a node call that then took it from the shared pool had its answer arrive on a socket nobody read until its deadline. Instrumented, the probe's call was handed to its task and began, and never returned.
- **Where:** the pinned runtime, `vendor/temperd/crates/runtime/src/node.rs`.
- **Fixed:** this push. A listing waits on the node's own control pool, `Runtime::control_handle`, so the client has one runtime for every call. No deadline moved.

## 63. A timer's fire the policy refused was admitted, and left its record unmoved with no word anywhere

- **Scenario:** `a_fire_its_armer_may_not_make_is_no_bundle` seed 1, red at 9a32f8fef on the branch `work/finding-63`: the install checks themselves admit an invoice app that lets an agent raise one and only a person, or only the platform, make it fall due.
- **Found at:** 58fe5099, used as a user, `docs/used-as-a-user/user-big-app.md`.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user.
- **Wrong:** an invoice's `raise_it` arms `terms_end`, which fires `fall_due`, and the policy let a person make `raise_it` but not `fall_due`. Admission admitted it. At its time the fire acted as its armer, as S-AUTH-07 says, and was refused: the record's position went from 0 to 1, its status stayed `Raised`, `$history` showed one move, and the node's log said nothing. S-AUTH-06 says admission proves every follow-on is permitted for whom it acts as, and rejects a bundle where one is refused, and that a refused fire gets its own denial event linked to its cause. `promises/routes.txt` has S-AUTH-06 as `proven`, from a model of what that proof must say; `docs/MODELS.md` says no check covers it, and admission has no such step. With `fall_due` permitted to a person, the timer moved it at 3000 ms exactly.
- **Where:** our code: admission, `crates/temper-admission` and `temper_check::gate`'s steps; and the read routes, which show no refused fire.
- **What should happen:** refused at admission. S-AUTH-06 says admission proves every follow-on that runs inside the app is permitted for the identity it acts as, "and rejects the bundle when a case is refused or undecided", and S-AUTH-07 says a fire acts as its armer and no app's follow-on ever acts as the platform. At fire time it still meets the authorizer, and a refusal there is journaled, which the commit row does today; S-AUTH-06's own denial event, and a refused fire on a read route, aren't built.
- **Fixed:** held on `work/finding-63`. The fix is one step of the install checks beside the raising proof, `loader_checks/follow_ons.rs`: whoever a permit lets make a move must be permitted each follow-on it runs, with no condition and no forbid that could reach them, or the bundle is refused. With it in, at be4b48d28, the scenario passes three seeds twice beside `an_admitting_verdict_holds_what_a_node_serves`, `a_proposal_may_only_check` and `read_route_returns_authorized_records`, and `checks/49-no-raising` is ok, and `checks/83-authoring-pilot` exits 1: it refuses all three bundles in `checks/authoring-pilot/apps/`, leave's `submit` arming `lapse`, which nothing permits, and orders' `place` and pages' `raise`, whose fires `expire` and `escalate` only `CallerPlatform` may make. That check holds that those bundles are admitted. They have this finding's bug: under S-AUTH-07 none of their timers' fires would ever move. Whether those bundles change, which changes what the pilot's sessions wrote, is Sesh's.
- **A second case, a message's outcome path (12 November):** unikon-count-2 ran a bundle on a running node (its output stayed in a session scratchpad, outside this repo) whose statements permit `ping` and `nudge` but none of the moves their messages' outcome paths name (`ping_applied`, `ping_failed`, `ping_unknown`, `ping_refused`, and `nudge`'s four). Admission admitted it (5b50286f…). Each message was applied, and its sender's path move then took a log position and wrote nothing: `last_end` stayed empty, and the node's log named only the two guard refusals of the run. Read from main's code, not run: `end_message` (crates/temper-kernel/src/commit/delivery.rs) runs the path as a move caused by the message, as the sender's principal, and `commit_journaling` appends a refused move whose cause is no request with `refused` set, so that entry holds the path's action, its `message_outcome` (`sent_at`, `step`, `Applied`), `caused_by` (the sending commit's position) and `refused` (the typed `RefusedFor`), with nothing written. No route lets a person read why: `$history` lists only commits that wrote the record (`AuthorizedRead::as_left_by`), `$commits` is the owner-only read of each row's stored bytes for a verifying tool, and `$events` is not served yet. The held fix's `follow_ons_of` (`loader_checks/follow_ons.rs` on `work/finding-63`) adds every outcome path of a message, so it refuses this bundle at admission too.

## 64. Admission refused every bundle again: the checker's table moved and the key did not

- **Scenario:** none: this is the admission program itself, which the simulator doesn't run. Used as a user, `docs/used-as-a-user/user-big-app.md`, and on its own in `docs/used-as-a-user/user-breaker.md`, whose fix (8fafb5b8) was the same four lines. Two branches each named their checker `small-checker-5`: 57's fix (c858e3447) at its own base, and 7cf0dd7fb with the new rows, and the merge kept one hash.
- **Found at:** ca3fe1f43, the first main commit holding the new rows; seen at 11c17197.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user; the simulator does not run admission.
- **Wrong:** `admission: will not run: the proof checker is not the one this release's key names`, of every bundle, in 3 to 14 s. The rows `int_geq_scaled`, `int_eq_scaled` and `ite-neg-branch` reached the table, so its hash went from `fe9f90dd...` to `363e1314...`, while `this_checker()` stayed `small-checker-5` and `PROOF_CHECKER_TABLE` stayed `fe9f90dd...`. Finding 57 again, as its last line said it would be.
- **Where:** our code: `crates/temper-check/src/checker/table.rs`, `PROOF_CHECKER_VERSION` in `crates/temper-ir/src/limits.rs` and `PROOF_CHECKER_TABLE` in `crates/temper-ir/src/verdict_record.rs`.
- **Fixed:** this push: the key names `small-checker-6` and the table's new hash, and `CHECKER_RELEASES` has the row. What keeps it from coming back is `checks/44-admission-no-modes`, which holds the pair, if the checks run it before a table change lands.

## 65. Every first move on a unique key on a running node answered 503 and left its value held

- **Scenario:** `a_first_create_at_ingress_claims_its_value_once` seeds 0 and 1, red at b5f76e7c with `a create with nobody else asking abandoned claims of its own ... after 7 asks`. Used as a user first, `docs/used-as-a-user/user-big-app.md`.
- **Found at:** 73ee1a47, on a running `temper-serve`. It reads as coming in with fb8c055f1.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user first.
- **Wrong:** `POST .../Customer('asha')/App.sign_up` with a fresh email answered 503 `DispatchTransient`; the customer was not there, and a second sign-up of that email under another id answered 409 `key_held`. The same for a part's SKU: three first moves of three. On an actor with no files, the node's request handler asks the machine on no rows and answers what wrote nothing, and a first move on a unique key writes nothing only because it stops to name its claims. Their ids hold the epoch and position of the actor that will commit it, and the request handler's epoch is 0, the actor's first 1. So the task claimed the value under an id no commit could carry, the actor named another, and the registry said the value was taken by the first, until the task ran out of attempts. In the simulator, where 60 s pass for a claim to be asked about, the create committed only after abandoning its first claim.
- **Where:** our code, `told_on_nothing` in `crates/temper-kernel/src/commit.rs`.
- **Fixed:** c4647466: a reply that names claims goes to the actor, as any move that would write does.

## 68. A handler between a turn and its row was in no drain

- **Scenario:** `a_handler_between_a_turn_and_its_row_is_in_the_drain` seed 0. The board model's `open_work_is_read_after_the_row_moves` found it first, in 26 steps, as its F-1.
- **Found at:** a4b10207.
- **Found by:** (c) the model checker: the board model's open_work_is_read_after_the_row_moves, in 26 steps.
- **Wrong:** `OnNode::adopt` read what was open and returned the row's `Put`, and whatever drives the node does that after the turn. A handler starting between read the old row and was in no drain, so the barrier could pass with its move still to land under the old bundle, which S-CLUSTER-01 forbids.
- **Where:** our code, `crates/temper-host/src/pointers.rs`.
- **Fixed:** this push. The row moves on one turn, what is open is read on the next, and no answer passes before that.

## 69. An actor that started after a deploy read moves by the bundle it was started with

- **Scenario:** `a_repeat_is_read_as_it_was_sent`, seeds 0 to 3. The later version said `says` is a number, and a move of text was refused because `place` was missing, which only the earlier version asks for.
- **Found at:** 911f78ce, once main's merge had an actual deploy reach it. All three nodes had the later bundle's pointer row.
- **Found by:** (b) DST, with no fault needed: seeds 0 to 3, once an actual deploy reached it.
- **Wrong:** a start follows the pointer before `recovered`, and `MachineFrom`'s `recovered` loads the table its host was started with (`load_bundle`). So the table went back to the earlier one while `serving` still named the later bundle.
- **Where:** our code, `MoveMachine::serve_under` in `crates/temper-kernel/src/commit.rs`.
- **Fixed:** dd406550. A machine that has taken another table no longer loads at its start what its host was started with.

## 70. A role an owner gave did not let its first move through a node's request handler

- **Scenario:** `a_role_given_lets_its_first_move_through` seeds 0 and 1, written after use as a user found it.
- **Found at:** use on main b57684eea, by the ports agent's app; reproduced in the simulator at a8f6680d.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: use as a user found it; the scenario was written after.
- **Wrong:** policy first (finding 56) has a node's request handler ask the policy before the step, and `ServedMachine::told_on_nothing` decided with `moves()`, under no grants, where `handle` decides under what the node has adopted (`moves_under_the_grants`). So a person given a role by `POST /apps/<id>/grants` was refused that role's first move on a record with no files, `403 not_allowed`, while moves on records that had files went to their actor and passed.
- **Where:** our code, `crates/temper-kernel/src/served.rs`, since fb8c055f.
- **Fixed:** in the push that adds this line. The authorizer decides under the grants the node has adopted, and until it has adopted any it starts following them and sends the request to the actor, which says it hasn't heard them yet.

## 74. A move's answer names no chain head

- **Scenario:** `a_receipt_names_its_head` seed 0, red at 1406620b, on the local branch `work/uft-red`: `a move's answer names no chain head: {"actor":"...-Note-n1","position":0,"chain_head":"", ...}`. Used as a user on a running `temper-serve` at 18c715b1: every `"mark":"recorded"` and `"mark":"replayed"` answer said `"chain_head":""`, while each read named a head.
- **Found at:** 1406620b. Seen as a user too, on a running `temper-serve` at afc1f0d7 and bc358546 (`docs/used-as-a-user/wire-api.md`), and in `docs/used-as-a-user/user-big-app/runs/`.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user; the scenario's red came from that use.
- **Wrong:** S-LOG-07 says every receipt names the chain head at the position it reflects, so an owner's tool has something to keep. A move's answer goes out through `naming_its_head` (`crates/temper-kernel/src/commit.rs`), which asks `head_at` for the commit's row, and the API's `head_text` reads none. Where the head is lost was not found.
- **Where:** our code.
- **Fixed:** open.

## 75. A node served a version its app's owner was refused, and named the old one

- **Scenario:** none. Used as a user on a running `temper-serve` at 18c715b1.
- **Found at:** 18c715b1.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user.
- **Wrong:** `POST /apps/<id>/bundles` with a second admitted version of an app with records answered 422 `new_version_not_checked_yet`. A node then started with `--app <prefix> <that hash> <its verdicts>` served it: a `renew` the first version's guard refuses went through at position 3, and the next was refused with the second version's sentence. Each answer said `"bundle":"445b391d..."`, the first version's hash. So what a node runs is what its command line names, whatever the app's log says was deployed, and a receipt names a bundle that didn't decide it.
- **Where:** our code: `temper-serve`'s `--app`, and what a node loads beside the app's pointer.

## 76. A program's id that is no text made a person

- **Scenario:** `a_program_id_that_is_no_text_is_no_person` seed 0, in `scenarios/read/real-app-inputs/RED.md`. Used as a user, `docs/used-as-a-user/user-team.md`.
- **Found at:** 63b8ed80, as a user, and again at a2a55cb3 (main's 60f66b38), where the scenario went red.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user first.
- **Wrong:** under a binding that signs people in, a credential its issuer signed whose `client_id` was `7`, `null`, a list or an object was read as the person its subject names, where S-AUTH-02 says no person is the default. On a running node it read every field of a loan only people read, and made `take_out`, which only the borrower in person may make. `text_in` in `crates/temper-kernel/src/presentation.rs` reads a claim that is no text as no claim, so `Authenticator::found` saw no client id. Left as it was: an `agent_kind` that is no text is no kind, which `a_kind_comes_from_its_credential_alone` holds, so a forbid on that kind doesn't reach such a program, though no permit of the kind does either.
- **Where:** our code.
- **Fixed:** in the push that adds this line: a `client_id` that is there and is no text makes no presentation, so the caller hears `401 malformed`.

## 77. A pending decision was taken for what the app doesn't declare

- **Scenario:** none. Used as a user, `docs/used-as-a-user/user-team.md`.
- **Found at:** 63b8ed80, and again at a2a55cb3.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user.
- **Wrong:** `POST /apps/<id>/decisions` took `{"action":"nonesuch","record":"there"}`, `{"read":"Nonesuch","record":"x"}` and `{"action":"ask","record":"not-there"}`, a move its caller may already make, each `200 {"decision":<n>}`. The move route says of the same `nonesuch` "Refused by the app, which declares no nonesuch; nothing in this version would pass. No decision would change this.", so one route files what the other says no decision changes. Nothing answers a decision yet (`docs/NOT-WIRED.md`), so none of these allowed anything.
- **Where:** our code, the decisions route in `crates/temper-api`. Not looked into further.
- **Fixed:** open.

## 78. An id S-IR-05 calls valid can't reach a record through the route

- **Scenario:** a scratch scenario through the production API on production nodes, `scratch_odd_ids` seed 0 at d0945927, a commit off main above fc46a3f0 in the local worktree `dst-fix-coverage-probe`. Not on main, and no scenario on main asks this: every id the route-driven scenarios give is letters, digits, `-` and `_`.
- **Found at:** d0945927.
- **Found by:** (b) DST, with no fault needed: a scratch scenario through the production API.
- **Wrong:** S-IR-05's default says a record id is opaque, and `café 日本語`, `customer:one/two` and `a'b` stay valid. A first move of `Tag('a%27b')`, `Tag('caf%C3%A9%20%E6%97%A5%E6%9C%AC%E8%AA%9E')`, `Tag('customer%3Aone%2Ftwo')` and `Tag('asha%40shop.invalid')` each answered 404 `undeclared_route`, while `Tag('plain')` answered 200. The route names a record's actor `<Set>-<id>` (`actor_name`) and `ActorId::new` takes only letters, digits, `-` and `_`, so `actor_of` gives nothing and the route reads as no route. An app whose ids are emails, or hold a space, a colon or a quote, can make no record.
- **Also shown, the same run:** an id of 1,024 bytes, `RECORD_ID`'s bound, answered 503 `unknown`, as finding 59's open part says: its actor's keys pass S3's 1,024 bytes, which the simulated bucket now refuses as S3 does.
- **Where:** our code: `crates/temper-api/src/route.rs` (`actor_of`), `crates/temper-kernel/src/claims.rs` (`actor_name`), `crates/temper-ir/src/scope.rs` (`ActorId::new`).
- **Fixed:** by decision 135, in the push that adds this line (d4c092db, 7ac456d0 and the merge after them). wire-reads' push had named an id that can't stand in a name, or one past 800 bytes, by a digest (`<Set>-_<sha256>`), which doesn't turn back into its id and moved plain ids starting with `_`; that went. `actor_name` is the one way from a set and an id to an actor's name, and the route, `actor_name_of`, a claim and a send all call it: an id of letters, digits, `-` and `_` that doesn't start with `-` keeps `<Set>-<id>`, and any other is `<Set>--` and its bytes in lowercase hex. Verus proves, in `claims.rs` under `checks/49-core-proofs`, that the name is what `encode_actor_name` says, that a name turns back into its very set and id (`a_name_turns_back`, from `one_name_one_record`), that a plain id keeps the name it had, and that every name is an actor's id. A name too long for a bucket key is keyed by `bucket_segment` (finding 59). With it `any_valid_id_reaches_its_record` passes seeds 0 to 7 twice with the same traces, and `a_long_id_is_kept_as_a_short_one`, `any_id_names_one_actor`, `a_child_is_reached_by_its_id`, `a_conflict_names_the_child_that_holds_a_value` and `a_message_reaches_a_child_of_another_group` still pass. An id that starts with `-` was named `<Set>-<id>` before and is named in hex now, as the decision says, so a record stored under such an id before this is looked for under another name.

## 79. 1,024 connections that send nothing shut every other caller out for 30 s, with no answer

- **Scenario:** `a_caller_past_the_cap_is_told_the_node_is_busy`, seeds 0 to 3 at f7cbab3b, the first commit where the simulator runs the listener a node runs, `take_connections`, on its own connections, with production nodes behind it. Until then it was the listener's OS sockets, which the simulator didn't run. DST reproduced this and did not find it. Used as a user, `docs/used-as-a-user/user-breaker.md`, `user-breaker/e_idle.py`. On OS sockets, a case of `checks/44-listener` on the branch `work/realuse-red` (1,024 silent connections, then a caller with a request) was red at 5723d6ffc on its own assertion: `listener: with 1024 silent connections open, a caller with a request was answered 000:`.
- **Found at:** 8fafb5b8, whose `temper-serve` is main's b57684eea, on `workspace-temper-v2-4`.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user, on OS sockets.
- **Wrong:** with 1,023 connections open and silent, other callers' reads answered 200. With 1,024, which is `REQUESTS_AT_ONCE`, or 1,100, every other caller's connection was closed with nothing written: `ConnectionResetError` or `RemoteDisconnected`, 4 of 4 tries at 1 s and again at 21 s. At 33 s the node had closed all 1,024, past `REQUEST_READ_WITHIN`'s 30 s, and calls answered 200 again. So one client on a bad network that leaves sockets open, or one that opens 1,024 every 30 s, keeps a node from everyone, and a caller can't tell a full node from a dead one. `take_connections` drops a connection past the cap at accept with no answer, and a connection that has sent no byte holds its place as long as one halfway through a request.
- **Where:** our code: `take_connections` in `crates/temper-io/src/listen.rs`, with `REQUESTS_AT_ONCE` and `REQUEST_READ_WITHIN` in `crates/temper-ir/src/limits.rs`.
- **Fixed:** in the push that adds this line, as decision 155 rules: a connection past `REQUESTS_AT_ONCE` hears `temper_api::http::busy()`, a 503 `busy` that names that limit and the reason written for it, with a `retry-after` of `REQUEST_READ_WITHIN` in seconds, and is then closed. No limit changed. Starvation itself is unchanged: silent connections still hold their places for their whole `REQUEST_READ_WITHIN`, which a shorter first-byte deadline would end, and that would be a new limit for Sesh's words.

## 80. An idempotency key past its limit is answered as no key

- **Scenario:** `a_key_past_its_limit_is_refused_as_past_it` seeds 0 to 3, red at 2e6214d32 (`scenarios/read/first-path/RED.md`). Found first by use, so DST reproduced this and did not find it.
- **Found at:** 11c17197 and again at 8fafb5b8, used as a user, `docs/used-as-a-user/user-breaker.md`.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user first.
- **Wrong:** a move with an `Idempotency-Key` of 300 bytes or of 8 KB answered 400 `{"code":"no_idempotency_key"}`, the same as a move with none. The limit is 255 bytes (`IDEMPOTENCY_KEY`), and nothing in `docs/` names it. `key_of` in `crates/temper-api/src/lib.rs` gives no key for an empty one, a second header and one past the limit alike, and the route answers all three as missing, so a client that sent a key is told it sent none. Nothing was done.
- **Where:** our code, `key_of` and its caller in `crates/temper-api/src/lib.rs`.
- **Fixed:** in the push that adds this line. `key_of` tells a key past `IDEMPOTENCY_KEY` from none, and the route refuses it `400 {"code":"key_past_its_limit"}` with the limit as its typed refusal (`refused_by` of kind `limit`, its resource, unit, `most` 255 and why), as it refuses a body past `REQUEST_BODY`. No key, an empty one and a second header are still `no_idempotency_key`. The kernel, which a route no longer hands such a key to, still takes one for no key, and `a_write_without_a_key_is_refused`, which asks the actor with no route, holds that.

## 84. A node of newer main can't read a bucket an older main wrote, and one life of it neither listens nor stops

- **Scenario:** none: the simulator runs one commit's code over its own bucket, and never starts a newer program over what an older one wrote. Used as a user, `docs/used-as-a-user/user-breaker.md`.
- **Found at:** f417f8ad, over a SeaweedFS bucket that `temper-serve` at 8fafb5b8 had written: a cluster, two tenants, two apps, their bundles and a few hundred moves.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: used as a user, over a SeaweedFS bucket.
- **Wrong:** started again with the newer program on the same bucket and disk, the node said `node: a handler of cluster-platform failed: Malformed { reading: "a byte" }` and stopped, twice; its third life wrote that line 614 times in under a minute and neither listened nor stopped, so a supervisor waiting on its exit waits for good. Admission at f417f8ad admitted both apps again under the new key `1-1-6-0-4`, so the bundles were not what failed: the cluster's platform log was. The same program on a new bucket came up first time and served. Which commit between 8fafb5b8 and f417f8ad changed what that log's commits are read as was not bisected; `crates/temper-kernel/src/platform.rs` and the IR's readers moved in that range.
- **Where:** our code, or how a log's commits are read across commits: not looked into further. Whether a development build owes a bucket an earlier one wrote is for the lead; a node that loops on a log it can't read, with no exit, is wrong either way.
- **Fixed:** open.

## 85. Two nodes could seal under one key with the same nonce

- **Scenario:** none yet. Found by reading, in the DST audit of 9 November, because `temper-serve`'s shell runs in no scenario (that audit's finding 1). A scenario is owed with the shell library: two nodes that boot in the same simulated millisecond, red on the old derivation.
- **Found at:** reading main 7bd8c3ea, `Shell::nonce` in `crates/temper-serve/src/main.rs`.
- **Found by:** (e) reading, an audit or a check that is not DST: reading, in the DST audit of 9 November.
- **Wrong:** a request's nonce was a digest of the root key's file, the boot's clock and a count, and left out which node made it. Every node of a cluster seals under the same root key, so two nodes that booted in the same millisecond drew the same nonces in the same order, and the same caller's sealed subject (`identity_ask`) sealed on each could use one nonce twice under one key, which `temper_kernel::seal` says gives both values away.
- **Where:** our code, `crates/temper-serve/src/main.rs`.
- **Fixed:** in the push that adds this line. The nonce is a digest of `nonce`, the root key's file, the node's number, the boot's clock and a count, so it is also never the vault's draw from the same inputs. One node's clock set back to the same millisecond can still repeat one, as `docs/NOT-WIRED.md` says.

## 86. A platform log took a second write under one key, and told another write the first one's receipt

- **Scenario:** `another_move_under_a_key_is_no_second_delivery` seed 0, at 514435c4. An audit of this unit wrote it.
- **Found at:** 514435c4.
- **Found by:** (b) DST, with no fault needed: seed 0 of a scenario an audit wrote.
- **Wrong:** a retry after another move under its key ran again, since a log's fold kept the last commit under a key, and made a second app. The same key, caller and move with other input was told the first receipt and did nothing, since `handle` committed no input and so a commit's digest covered nothing: a rotation read as done while the old keys stayed. S-LOG-11 puts a platform log under the commit rules of any other actor, where either is a typed conflict.
- **Where:** our code, `PlatformMachine::handle`.
- **Fixed:** f0593ea2, on the branch `work/platform-logs-and-apps` and on main since. A commit's digest covers its input, a log's fold keeps the first commit under a key, its own write again is told that commit's receipt, and every other write under that key is `KeyConflict`, before anything else is looked at. A read writes nothing and stays out of it.

## 88. A move with input its action doesn't take, at another actor's record, was refused as no record there

- **Scenario:** at a24e6008, six quint-app scenarios on 65 seeds, each "`<actor>`: scan was refused for NoSuchRecord on the log at ..., and the step says otherwise", or repoint for the registry. They are `a_quint_move_is_what_the_step_says` seeds 22, 40, 47, 51, 63, 85, 98, 104, 113, 146, 150, 177 and 185, and `a_quint_apps_answers_survive_recovery` seeds 10, 22, 29, 40, 43, 44, 47, 51, 63, 85, 98, 100, 104, 106, 113, 146, 149, 150, 168, 177 and 185. They are also `a_quint_apps_rules_hold_on_every_commit` seeds 3, 5, 11, 16, 40, 47, 66, 80, 84, 101, 113, 129, 179 and 184, `a_quint_repeat_gets_its_first_receipt` seeds 16, 56, 72, 84, 113, 129, 139, 175, 184 and 197, `a_quint_timer_fires_on_its_own` seeds 18, 40, 56, 137, 138 and 182, and `a_quint_registry_runs_under_faults` seed 143.
- **Found at:** the checks' `60-dst` at a24e6008, 200 seeds, which keeps no reasons. Every seed replayed at a24e6008 with the line above, and the 16 sampled at 309354f8 did the same. A bisect over main's tips from 9cb95458, where all passed, put the first failing tip at e1d1f34c, at 15:59. The tip before it, 644680db, passes on the same seeds. Within that push, e18eae67 is the first commit that fails: of 9 seeds that pass at its parent 093c0efc, 7 fail there.
- **Found by:** (b) DST, with no fault needed: the checks' 60-dst at 200 seeds, a workload's input.
- **Wrong:** S-COMMIT-04's hold (e18eae67, finding 46) ran in `MoveMachine::decide` before the request's input was read. That hold says a record is held by the actor its id names, or by the log that wrote it. So a move whose input its action doesn't take, at a record of another actor, was refused `NoSuchRecord`, where the one step reads the input first and refuses it `BadInput`. S-VERIFY-05 holds every refusal to what the step says. A probe at a24e6008 shows each case. One is `parcel-23` asked to scan `8:parcel-1first`, parcel-1's label, with an undeclared `no_such_key`. Another is `tooldefinition-143` asked to repoint `repository-54.no-such-child` with `points_at` a list where it takes text.
- **Where:** our code, `crates/temper-kernel/src/commit.rs`.
- **Fixed:** 57f27606, policy first's merge. There `policy_first` reads the input before it asks the authorizer, and the hold comes after both, as in the step. All 65 seeds pass at f69445b1, and the 16 sampled at 57f27606 pass too. Not run: these six scenarios at 200 seeds on main's tip.

## 95. A call that failed was told as unknown

- **Scenario:** `a_failed_commit_says_what_failed` seed 0, every node's disk filling as a first move is about to reach its actor.
- **Found at:** cfe28386, and again at e6b7545b once main had moved.
- **Found by:** (a) DST, with the fault it needed: every node's disk filling.
- **Wrong:** a first move whose commit the store refused was answered `503 {"code":"unknown"}`, which S-COMMIT-02 keeps for what the kernel can't tell, though nothing of it had committed and the runtime said so. `Api::heard` read only a reply, and `temper-serve` gave it a reply or none, so a handler that failed, and a call no handler ran, read as a reply that never came. No answer said what failed.
- **Where:** our code: `Api::heard` and the routes behind it in `crates/temper-api/src/lib.rs`, and `reply_of` in `crates/temper-serve/src/main.rs`, now `src/bin/temper-serve.rs`.
- **Fixed:** this push: `temper-serve`'s `ended_of` hands the API how each ask ended, and a failure is answered `503` with `"failed"` naming its code and `"words"` that code's one sentence. A reply the vault could not carry out is still unknown.

## 97. A child a move made could be reached by no request, and a conflict over its value named no one

- **Scenario:** `a_child_is_reached_by_its_id`, `any_id_names_one_actor`, `a_conflict_names_the_child_that_holds_a_value` and `a_message_reaches_a_child_of_another_group`, seed 1 each, with `a_repeat_must_ask_what_its_first_asked`, `a_read_finds_only_the_record_it_names`, `a_commit_holds_each_follow_on_as_declared` and `a_read_is_decided_for_who_asks` once their ids said SPEC's form. Their lines are in the `RED.md` beside each.
- **Found at:** 0dfb80024 and 740f69ba1, on the branch `work/wire-reads`.
- **Found by:** (b) DST, with no fault needed: seed 1 of each, an id in SPEC's form.
- **Wrong:** the step wrote a child's id as `<length>:<parent><own>`, while the actor name encoder, a send and `actor_of_record` read SPEC's `<parent>.<own>` from the right, so the line an order's move made sat in its order's log under an id nothing could name. Once the step wrote SPEC's form, a read or move of `Line('o1.l1')` was still an undeclared route, and so was any root's id with a dot, since an actor's name can't hold one. A conflict over a value a child held read the holder's id from the claiming actor's name, which is its root's, so it named no one.
- **Where:** our code: `OpaqueId::child` in `crates/temper-ir/src/values.rs`, `crates/temper-kernel/src/claims.rs`, and the routes in `crates/temper-api`.
- **Fixed:** this push. The step writes `<parent>.<own>` and refuses a part with a dot; the actor names a record's actor by its type's parents, and an id that can't stand in a name by its digest; a conflict asks the claiming actor which of its records holds the slot, under that actor's read authorizer.

## 107. Calls nested inside the parser's limit ran it out of its stack at opt-level 0

- **Scenario:** none. `checks/49-quint-parser` built at opt-level 0, which aborted on a stack overflow among its hostile inputs. Its own deep inputs reach it: `f(` and `and(` nested 64 deep, as far as `RECURSION` lets a call nest, each needed 3 MiB on a 2 MiB thread.
- **Found at:** f9b634f6, the temperd merge, where `ws-run` built the check at opt-level 0 (exit 134). On main's tree at db498bde, built at opt-level 0, `checks/49-quint-parser` aborts the same way (exit 134, `thread '<unknown>' has overflowed its stack`), and the same 24 deep inputs overflow there, none at opt-level 1, where the checks build it.
- **Found by:** (e) reading, an audit or a check that is not DST: a check, checks/49-quint-parser, at opt-level 0.
- **Wrong:** `RECURSION` is sized for a 2 MiB stack at up to 16 KiB a level, and a call nested in a call spends two. At opt-level 0 `primary` held every form's locals in one frame of 23,576 bytes, so each nesting of `f(...)` took about 35 KB: `expression`'s 7,224, `primary`'s, and `call_expression`, `items_until` and its closure. The parser overflowed where its limit says it refuses.
- **Where:** our code, `crates/temper-quint-parser/src/parser.rs`.
- **Fixed:** in the push that adds this line. Each form that holds more expressions is read by a function of its own (`block`, `if_chain`, `match_expression`, `parenthesized`, `braced`, `list`, `named`), each proved to end and keep to its depth as `primary` was. At opt-level 0 `primary`'s frame is 4,008 bytes and a nesting of `f(...)` about 17 KB, and none of the deep inputs overflows 2 MiB at opt-level 0 or 1.

## 109. A conflict named the record holding a value to a caller who may read the record but not the value's fields

- **Scenario:** `a_conflict_names_the_child_that_holds_a_value`, seeds 0 to 3 at fe41b492f, told `409 {"code":"key_held","key":"by_sku","by":"o1.l1",...}` by a reviewer program that may read a line's status and not its sku.
- **Found at:** f9dc801c9 (the child-id work, `work/wire-reads`), where a conflict began asking the claiming actor who holds the value. Seen by reading the code for 49-read-authorization, which has been red since 7054a6f68 on `commit::run_who_holds` calling `ActorRecords::ids_of`.
- **Found by:** (e) reading, an audit or a check that is not DST: reading the code; the scenario was written after.
- **Wrong:** `run_who_holds` compared every stored record of the type with the value's slot before the authorizer decided anything, then minted the whole record for the caller. A caller the authorizer lets read a line's status but not its sku was still told which line holds a sku, and so what that line's sku is. It also found the record by scanning the actor's fold, which only `others_of_type` may do.
- **Where:** our code: `run_who_holds` in `crates/temper-kernel/src/commit.rs`, and the claim's bookkeeping in `crates/temper-kernel/src/claims.rs`.
- **Fixed:** this push. A claim carries the record it is for, and the registry actor keeps that record's id with the claim, the one record S-COMMIT-04 holds the value to. A conflict asks the registry actor which record holds the value now (`WhoClaimed`), then asks that record's actor about it alone. That actor compares only what `AuthorizedRead::fields()` lets the caller read. A taken answer and every scenario's text stay as they were, and 49-read-authorization is unchanged.

## 116. A route on the kernel's list was an undeclared route for a handle it couldn't read

- **Scenario:** `an_app_is_described_from_what_it_serves`, every seed of 200 on main.
- **Found at:** 22328ea60, which added `POST /apps/{app}/vault/{handle}`.
- **Found by:** (b) DST, with no fault needed: every seed of 200.
- **Wrong:** `route.rs` read the vault handle with `Name::parse` while it parsed the path, so a segment that can be no name made the whole path an undeclared route, answered before any credential was read. The scenario sends each route on the kernel's list with the parts it can't fill left in, and `{handle}` is one, so a listed route said it wasn't there.
- **Where:** our code.
- **Fixed:** 19f2a4962: the route takes the segment as it came, and a verified caller hears `no_such` of a handle that can be no name, as the platform log says of one no app declares. `checks/44-vault-runs` holds it over HTTP on TCP, beside another tenant's person kept out. Part 2's finding 103 reads the same failure as the scenario's, since it fills no `{handle}`. The lead ruled it the route's: a route on the list answers as declared whatever its segment holds. With this the scenario passes as it is written.

## 124. A refusal written to a caller still sending was lost to the connection's reset

- **Scenario:** `a_body_past_its_cap_is_heard_refused`, seeds 0 to 3 at f9330504, once the simulator's connections reset as an OS network stack does. Found first by `checks/44-listener`, whose case of a body past its cap heard `000` where it should have heard 413, at e7ed3043c. So DST reproduced this and did not find it.
- **Found at:** e7ed3043c, by `checks/44-listener`.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: checks/44-listener, on OS sockets, first.
- **Wrong:** a request whose head declares a body past `REQUEST_BODY` is refused as soon as its head is read, with its caller still sending. The listener wrote the 413 and closed at once. A close with the caller's bytes unread, or with more of them on the way, resets the connection, and a caller that hadn't yet read the answer lost it. Any client would see this too, so the bug was the listener's, and not the check's. The busy line decision 155 gives a connection past `REQUESTS_AT_ONCE` was lost the same way, since it was written with the caller's request unread.
- **Where:** our code, `take_connections` and `one_request` in `crates/temper-io/src/listen.rs`.
- **Fixed:** 345e24e9, from `work/listen-seam`, now on main. After a refusal, the listener ends its writing, and reads and drops what keeps coming until the caller closes or the request's deadline passes, and only then closes. Past the cap, it reads without waiting what has already come before it closes. A caller still sending at that moment can still be reset, which `docs/NOT-WIRED.md` says.

## 114. A request handler gave up on one failed request of the bucket

- **Scenario:** `ingress_retries_a_dropped_listing` seeds 0 to 3 at 3c1ca9d6, red on main's code, and the request handler family at d478c24dd: in 74 of the 123 policy-first seeds of finding 113, a fault had dropped a listing's request or lost its reply, and the caller was told `NeverRan`.
- **Found at:** d478c24dd, by the red owner's run of the request handler family at 80 seeds, split by cause by the DST audit (dst-fix-prod), with the lead's ruling that one transient failure of the bucket should fail no caller.
- **Found by:** (a) DST, with the fault it needed: a dropped listing request or a lost reply.
- **Wrong:** `temperd_storage::names::Listing` ended a listing on its first failed page, and `Node::has_files` asked each page once, so one 503 or one lost reply from the bucket failed a caller's read or move. The S3 client retries nothing, for a conditional write that landed would come back refused, and the storage core asks again for its own requests: the actor listing was the one read of the bucket a node never asked again, though a List writes nothing.
- **Where:** the pinned runtime, `vendor/temperd/crates/storage/src/names.rs` and `vendor/temperd/crates/runtime/src/node.rs`, and the simulated bucket that runs the same listing, `vendor/temperd/crates/dst/src/lib.rs`.
- **Fixed:** this push. A failed page is asked again up to `LISTING_ASKS` (3) times, after 100 ms and then 200 ms, the storage core's first wait: `Node::has_files` waits on its own thread, and the simulated bucket holds the ask until the run's clock passes its wait. `Sim::fail_listings` drops every ask, the asks again too.

## 132. A module call refused past its input ceiling is stored by its amount, and read back against the reader's own ceiling

- **Scenario:** none yet, so no red exists. It needs two builds with different values of `MODULE_CALL_INPUT_CEILING`: one that writes the row and one that reads it back. No scenario runs two builds over one log, and no frozen row in `checks/log-frozen` holds such an ending.
- **Found at:** f72cfaa51, by reading the code while proving how a row spells a record (proof-commit-path, C-12). DST didn't find it.
- **Found by:** (e) reading, an audit or a check that is not DST: reading the code while proving; no scenario.
- **Wrong:** `InputRefusedFor::OverInputLimit(reached)` is made only from `MODULE_CALL_INPUT_CEILING.within(...)`, in `gather`. `ModuleEnded::put` writes only `reached.amount`, and `ModuleEnded::read` builds the rest again by calling `within` on that amount against the reading build's own ceiling (`Limit::within` takes the resource, the limit and the reason from the ceiling). In one build that gives back what was written, so replay agrees with the first run. A log has to read forever, though, and the row doesn't hold the limit it was refused at. If a later build raises the ceiling past a stored amount, `within` passes and the reader refuses the row as "an input past its limit that is not", which stops that actor's fold on every old row of it. If a later build lowers the ceiling, the row reads back naming a limit it was never refused at. Either way the change acts as a change to the row's form with no `LOG_SCHEMA_VERSION` bump, which S-LOG-04 and decision 145 rule out.
- **Where:** our code, `crates/temper-kernel/src/module_call.rs`: `gather` (line 433 at f72cfaa51) makes the ending, `ModuleEnded::put` (line 193) writes the amount alone, and `ModuleEnded::read` (line 216) calls `MODULE_CALL_INPUT_CEILING.within` again. Also `Limit::within` in `crates/temper-ir/src/limits.rs` (line 106).
- **Owner:** the claims builder (`work/claims-code`), whose schema 2 bumps `LOG_SCHEMA_VERSION`.
- **Fixed:** open. Proposed fix: in the next `LOG_SCHEMA_VERSION` bump, the one the claims branch's schema 2 already brings, the row also carries the limit the call was refused at, and the reader rebuilds the refusal from what the row holds, not from its own ceiling. Version 2's frozen rows should then hold such an ending. A red would write a row under one ceiling and read it under a raised one.
## 130. A platform log took another body, or another caller, under a used key as a new move

- **Scenario:** `a_platform_key_with_another_body_is_a_conflict` seed 0 and `a_platform_key_from_another_caller_is_a_conflict` seed 0, over the production API to a tenant's log, red at 1afc3946 on the branch `user/idempotent-retries` (`scenarios/kernel/idempotent-retries/RED.md`). Its first user found it over HTTP on TCP, `docs/used-as-a-user/units.md`. This was the branch's finding 86, a number main gave to another at the same time.
- **Found at:** 1afc3946, main with only those two scenarios added.
- **Found by:** (d) use as a user or a test on OS sockets; DST only reproduced it: its first user, over HTTP on TCP.
- **Wrong:** on `POST /apps`, Ann's second body under her key `k-z` made a second app, and Cara's request under Ann's key `k-w` made one too, each answered 200, not `409 key_conflict`. The API keyed a platform log by the caller's key, path and body, so another body was another key, and the log never saw a key used twice. At 1afc3946 the log also took a key found with another principal as new; finding 86's fix (f0593ea2) has since made a platform log answer anything under a used key but its first write's own repeat `KeyConflict`, which only a key the API sends unchanged can reach.
- **Where:** our code, `job_with` in `crates/temper-api/src/lib.rs`.
- **Fixed:** in the push that adds this line. The API keys a platform log by the caller's key alone, so another body or route under one key is the same key at the log, which compares the rest and answers `409 key_conflict`, committing nothing. A vault write's body still goes into nothing kept.

## 142. A move by a person who made no app was attributed to no one

- **Scenario:** `a_first_move_on_anothers_app_records_the_mover` (S-AUTH-01), seeds 0, 1 and 2 at 3b09c5e09, which is main b8020e13c with only the scenario added: Cara, who never made an app, makes a parcel on Ann's, and the commit her move's receipt names is under an id of which her tenant's log holds no identity record. First seen by the agent-runs builder in `the_outcome_acts_for_the_asker` on the held branch `work/agent-runs-code` at 9dfe1ab63, seeds 1 and 2: Bea, who made no app, starts a run on Ann's app and the run is refused `no_person_named`.
- **Found at:** 9dfe1ab63 (agent-runs), then 3b09c5e09 by the new scenario.
- **Found by:** (b) DST, with no fault needed: a scenario of the agent-runs builder, then its own.
- **Wrong:** a person's identity record, which links the opaque principal id a commit names to that person (S-AUTH-01), was made only after their first app (`heard_owner`, after `create_app`). A person who moved on an app another had made committed under an id no record in their tenant's log linked to anyone, and an agent run they started named no person. By the code, a grant of ownership to them by their subject was refused too (`heard_holder` reads `NoSuch` as `bad_grant`); the scenario stops before that on main.
- **Where:** our code, `crates/temper-api/src/lib.rs` (`heard_app`, `heard_owner`), with the authorizer's standing read in `crates/temper-kernel/src/caller.rs` and `crates/temper-kernel/src/platform.rs`.
- **Fixed:** on the branch `work/caller-identity` (decision 163), landed on main at 67396d1f3 (10 November). The tenant's log says, in the standing the authorizer reads anyway, whether it holds the person's record. A person it doesn't hold has the record made the first time the authorizer verifies them there, before anything they asked goes on: one more ask of that log, once, and none after. Two first requests at once each ask, and the log, deciding one at a time, makes one and refuses the other `already_recorded`, which the authorizer takes as made. A new app keeps its maker's record after it, as before, so a make-app the log refuses still writes nothing (`marks_say_who_makes_an_app`), and it no longer asks when the standing said the record is held.

## 125. A request no machine can read was told the store had failed

- **Scenario:** `failures_hold_a_code_and_a_fixed_sentence` seeds 1 and 2 at d7b834e5 and again at 330587d7, seed 0 at bc7bf72c, all on `work/confirmed-outcomes-audit`.
- **Found at:** bc7bf72c on `work/confirmed-outcomes-audit`.
- **Wrong:** every failure of a handler reached its caller as `Failed { code: Store }`, since a handler's error says only that it failed. So bytes no machine can read, which the store never saw, were told `the store could not answer`, which claims more than the kernel knows (S-COMMIT-02).
- **Where:** our code and SPEC's reading of it: `MoveMachine::handle` in `crates/temper-kernel/src/commit.rs` fails on bytes it can't read, before it reads or writes a row, and the runtime says of any handler's failure only `SendError::Handler`, which `write_is_told` in `crates/temper-kernel/src/outcome.rs` tells as `Store`. S-COMMIT-02 names no code for this case.
- **Fixed:** open, Sesh's question. 7f281cfe had the machine reply `?` and `write_outcome` relabel that reply as `NeverRan`, outside the proof, so a handler that ran and replied was told it never ran: a caller of a write hears never-ran only when no handler ran, and the relabel claimed that for one that did. That is out (work/tls-rework-outcomes, after the rule-11 review of work/confirmed-outcomes-merge 4b9157b5e), and the request is told `Store` again. `failures_hold_a_code_and_a_fixed_sentence` holds the case to a failure in fixed words, with nothing committed, and to no code until Sesh says which. The bytes it sends begin with `n`, so `MoveMachine::handle` reads them as a `WhoHolds`, which fails: the same handler's failure.
## 155. A move could make a child under another record's id, in its own actor, where no request finds it, and beside the record that holds that id

- **Scenario:** `a_spawn_makes_only_its_own_records_child`, seeds 0 to 3 at acd341dc6, each on the invariant on every row, seed 1 as "transition 1287: teaca29d548843eae4646f3be4859ff31-ad43f9971da3f83f9f2c9332a15d2328c-Order-o1, add_line at position 1: it wrote Order-ghost, which is another actor's". Its lines are in the `RED.md` beside it.
- **Found at:** f793732b2 (main), by reading, in the models-round4 unit: plant round 3's EG3-1 on `entity-groups-held` gave that model the rule `a_spawn_makes_only_its_own_child`, which the code lacks. Red at acd341dc6, main's f793732b2 with only the scenario added, on workspace 8.
- **Found by:** (c) the model checker: plant round 3's EG3-1 on `entity-groups-held` gave the model the rule `a_spawn_makes_only_its_own_child`, which the code lacked; the DST scenario was written after, from that rule.
- **Wrong:** S-COMMIT-04 commits a record in the actor its id names, a child of an entity group having an id that includes its parent's, makes a record of another actor by a make, and refuses a move that would give a record an id another record already holds (a create or spawn onto an existing id included) as a typed conflict that leaves every record untouched. Its Why names L2-113, a spawn with a caller-chosen id, as what it avoids. No code checks that a spawn's id is a child of the moving record. `check_spawn` checks only that the spawned type is a child type in the moving record's group (`same_group`), and `site.check(id)` only the id expression's scope. The step's `Effect::Spawn` reads the id, checks only that the moving actor's own table lacks it, and puts the row in that actor's writes. `may_hold` lets an actor hold what its own log wrote, while the actor name encoder (`root_of`, `actor_name_of`) sends a request for a child's id to the actor of the root that id names. So in the scenario's app, whose `Order.add_line` puts a `Line` at `child_id(i.under, "l1")`, o1's move under `ghost`, with no `Order('ghost')`, commits `Line('ghost.l1')` in Order-o1's actor, where a read of it, sent to Order-ghost's actor, never looks. o1's move under `o2`, whose own `Line('o2.l1')` stands in Order-o2's actor, would commit a second `Line('o2.l1')` in o1's, beside it, with no conflict.
- **Shortest run:** `temper-v2 dst a_spawn_makes_only_its_own_records_child --seeds 1`. On main it stops at the first case: the world's check on every row, that a record sits in the actor its id names, fails on o1's commit before its answer comes back. The second case comes after it, so on main it was read, not run.
- **Where:** our code: `check_spawn` in `crates/temper-check/src/loader_checks.rs`, `Effect::Spawn` in `crates/temper-step/src/interpret.rs`, `may_hold` in `crates/temper-kernel/src/commit.rs`, and `root_of` and `actor_name_of` in `crates/temper-kernel/src/claims.rs`, which the actor name encoder reads.
- **Open question, not asserted:** SPEC's words don't plainly rule out a child whose parent record doesn't exist. By reading, not run: a child type's own initial action on `Line('ghost.l1')` goes to Order-ghost's actor, which `may_hold` lets hold it, with no `Order('ghost')`. A create of a child type with no id gets a dot-free id from `created_id(None, None, ..)` (`crates/temper-api/src/lib.rs`, about line 1503), so it is a child with no parent at all, in an actor of its own. Neither is in the scenario. Whether either should be refused is Sesh's to say.
- **Also seen, by reading only:** a spawn onto an id its own actor already holds is refused `409 child_exists`, which names the child's type and not the record that holds the id, where S-COMMIT-04's conflict names that record when its caller may read it. Not run.
- **Fixed:** this push. `commit_journaling` (`crates/temper-kernel/src/commit.rs`) refuses a move that would write a record this actor doesn't hold by its id (`is_actor_of`, the actor its id names), as the new `RefusedFor::ChildOfAnother`, 409 `child_of_another`, naming the record's type; a request's refusal writes nothing and a kernel move's is journaled, as `KeyHeld`'s is. One refusal answers both cases, since the moving actor can't read another actor's rows: so a line under an order nobody made hears the same 409 as one under an id another order's line holds, and neither answer names the record that holds the id, which S-COMMIT-04 asks of a conflict the caller may read (open, with the `child_exists` gap above). The new refusal is a new form of a stored row (a kernel move journals it), so `LOG_SCHEMA_VERSION` moves from 1 to 2 (decision 145; `work/claims-rework`, held for Sesh, brought a version 2 of its own and moves to 3 when it lands): a build of version 2 refuses every row of an earlier version by its version, as it refuses any other, so a bucket written before the move is refused by name and its node stops naming the log and the row, with no migration owed for development buckets. `checks/log-frozen` keeps version 1's rows, adds version 2's, and holds that every refusal a kernel move can journal is a form its version's frozen rows hold; at the red 65c7dfdb8, the new letter at version 1, it failed there (the scenario's `RED.md`).

## 161. A node whose start-up grants ask was lost never heard that app's grants until a caller asked through its own authorizer

- **Scenario:** `a_stream_decides_each_item_when_it_delivers` seeds 0 and 1 ("ann came back after the faults and never heard 10/13"), `a_client_with_no_position_reads_the_list_again` seeds 0 and 2 and `a_wait_is_decided_at_the_position_it_returns` seed 1 ("a move of case-1 was never answered"), all past the seed's faults, which include `AskAnswerLost`. They are live updates' (S-READ-06) scenarios on `work/feat-rework-live`, which pass at its 546d60137, where the simulator still asked on a clock.
- **Found at:** 12b151879 on `work/feat-rework-live` (live updates with `work/feat-rework-grants`' a56c87b00 merged, the first with no timed re-ask), through `ws-run` on ws-7.
- **Wrong:** with no ask on a clock (S-WORK-04, decision 177), a life asks an app's control actor at its start, on a control commit it confirms, and before a caller's request through its own request handler. A life whose start's ask got no answer had adopted nothing, so each machine of that app on it refused what it was asked as "not yet heard" (`GRANTS_NOT_HEARD`), and an actor it held refused every move sent to it from another node's request handler, for good, since nothing asked again.
- **Where:** our code: `temper_host::grants::NodeGrants`, which `temper-serve` and the simulator run.
- **Fixed:** the push that adds this entry: a machine asked something with nothing adopted marks its app wanted (`HeldGrants::need` on `GrantsHere` then; since grants-out, a run that is to decide asks `FindsTables::grants_of` with `wants`, and temper-host's `GrantsHere::want` marks it), and `NodeGrants::wanted` says to ask once for each time; `temper-serve` asks at each turn of its pointers, the simulator at each node's grants turn. With it, the three pass seeds 0 to 19 on `work/feat-rework-live` ce6d5f676 (live updates with the fix, ab254906f, merged). The node asks as it is asked, never on a clock alone.

## 165. A claimed create's task could not tell how its move ended, with every node up and no fault drawn

- **Scenario:** `a_value_given_up_goes_by_the_kernels_own_follow_on` seed 8, with history row 83's `DiskFull` filter taken off as decision 104 ordered: "transition 3522: with no fault drawn, a task could not tell how its move ended". Stream D's restorer r3 found it at 4e557be9f, twice. F ran it again at d5796f5f1, which is main 065bd1af4 with only that restoration (scratch, never pushed): seed 8 failed with the same words, and of seeds 0 to 19 only seed 8 failed. With the filter on, seeds 0 to 59 pass (stream D). D keeps the restored check as the known-failing `a_value_given_up_goes_by_its_follow_on_under_every_fault` (seed 8, in unique-key-claims' `KNOWN_FAILING`) on `work/dstp-d-land-comb`, which is not on main yet.
- **Found at:** 4e557be9f, which is main 8c72881f6 with stream D's restorations and its plants out (decision 183).
- **Found by:** (a) DST, faults on, `DiskFull` needed (restored history row 83): the run has the seed's faults with a full disk among them, and fails after they end.
- **Wrong:** after the faults end, with every node up, the taker's create of the value given up goes through its claimed task (`ClaimedMove`), and the task ends `NoAnswer`. Its caller can't tell whether the move committed, although nothing is left wrong in the cluster. On main, `ClaimedMove::not_heard` ends a task at once with `NoAnswer` when its ask of the actor, the holder, the commit or a confirmation comes to nothing. That this is the end seed 8 meets is by reading: which ask came to nothing is not traced.
- **Where:** our code: `ClaimedMove::not_heard` in `crates/temper-kernel/src/claims.rs`.
- **Fixed:** on the branch `work/claims-rework` (3c14f86af), held for Sesh. There, a task whose ask comes to nothing asks it again until the task's deadline (`not_heard(now_ms)`, `CLAIM_ASK_AGAIN`). The same restoration, applied on that branch's text of the scenario (scratch 4a5951fee, never pushed), passes seed 8 twice and seeds 0 to 19. On 065bd1af4, the main that branch merged, seed 8 fails with these words (above), so the fix is that branch's own commits (ws-5, about 1:43 and 1:59 am, 11 November). Whichever of `work/claims-rework` and `work/dstp-d-land-comb` lands second moves the known-failing variant into its folder's list.

## 170. A holder that took over an actor served it under its node's older pointer, after the actor's log was written under a later deploy

- **Scenario:** `replay_folds_under_the_seeds_faults` seeds 50 to 53 (each runs four seeds from its own, and all four reach seed 53), on main at 627576820 (the continuous lane, "seed 53, transition 7782: ...") and again at e0069c0fb, each "seed 53, transition 7780: a read of o1 at 7 said Name("copied") is None, and its commit stored Int(Int { negative: false, magnitude: [] })", a stored 0. The lines at e0069c0fb are in confirmed-outcomes' `RED.md`.
- **Found at:** 627576820, the first main to carry the scenario (R5, confirmed outcomes judged under faults). The code it fails on is older: the scenario is new there, and nothing else in that landing is code.
- **Found by:** (a) DST, with the fault it needed: a takeover after a deploy, onto a node that had not adopted it yet. Traced with scratch prints (158efdc26, 4843f5b19, never pushed): node 2 held o1 through epoch 6 and committed 0 to 3 under the first bundle; node 1 took it over at epoch 7, its pointer row naming the second bundle, and committed 4 and 5 under the second; node 3 took it over at epoch 8 with its own pointer row still naming the first bundle, and committed 6 (`ArmScaled`) and 7 (`Expired`) under the first. A read of o1 served there held neither field only the second bundle declares.
- **Wrong:** S-EVOLVE-03 has a node that takes over an actor read the pointer from the control actor's log holder once it holds that actor, and serve it "only under the deploy named there or a later one". `ServedMachine::can_serve` (`crates/temper-kernel/src/served.rs`), which the host's start waits on, let a holder serve as soon as its node held any pointer row for the app, whatever deploy that row named, so a node behind on the deploy served an actor whose log a later deploy had already written to, and its moves and reads went under the older bundle (S-COMMIT-05: a newer bundle's stored fields read as absent; S-EVOLVE-02: a record reaches another version only through its converter).
- **Where:** our code: `ServedMachine::can_serve` in `crates/temper-kernel/src/served.rs`.
- **Fixed:** this push. A holder whose log's end names a later deploy (each commit's `control_position`) than its node's pointer row serves nothing yet: it tells its node it waits, and that it wants that position adopted (the board's `Waiting` and `Wants` rows, as it already did with no pointer row at all), and the host's start goes on once the node has adopted it. A log no later deploy wrote to serves at once, as before.

## 171. A move made a child under an id that spells its own actor's name, in its own actor, where the actor name encoder never looks

- **Scenario:** `a_spawn_makes_only_its_own_records_child` seeds 0 to 3 at 017c58569 (finding 155's fix with this case added), each "transition N: ...-Order-o1, add_line at position 1: it wrote Order-Order-o1, which is another actor's". Its lines are in real-app-inputs' `RED.md`.
- **Found at:** 017c58569, finding 155's branch with the red case. On main without 155's check, any child under another record's id is written (finding 155).
- **Found by:** (e) reading: the authorization reviewer's note that the kernel's `is_actor_of` still took a bare-id actor name, read by stream F for where an outside request reaches it; the scenario was written after, red at once.
- **Wrong:** a record is committed in the actor its id names (S-COMMIT-04), and since finding 129 every send and the actor name an app record's actor `<Set>-<id>` (decision 135). `is_actor_of` (`crates/temper-kernel/src/claims.rs`) also took an actor's bare name as its own when it equalled a record's root id. So Order('o1')'s actor, `Order-o1`, took Line('Order-o1.l1'), whose root is Order('Order-o1'), as its own: finding 155's check let the line be committed there, while the authorizer reads that line from `Order-Order-o1`, where it is absent. Any id that spells another actor's actor name did the same, through a move's spawn or a request's own record.
- **Where:** our code: `is_actor_of` in `crates/temper-kernel/src/claims.rs`, which `held_by_another`, `may_hold` and `move_is_for_me` in `crates/temper-kernel/src/commit.rs` call.
- **Fixed:** this push, the third landing (`work/dstp-f-171c`). An app record's actor is the one the actor names, `<Set>-<root id>`, and no other: `is_actor_of` takes only that name. The actors production names bare (an app's control actor, its registry actors, the platform logs) hold no app record and never ask it. Worlds that call an app record's actor by its bare id now hear its moves refused as reaching another actor, which is what a production node would do; those worlds are frozen under decision 189, so their reds are recorded once, in `run/reds.md`. At the second landing (4d9fac8eb against 4ff8d7e4f, `temper-v2 dst all --seeds 1`, ws-4), 284 scenario and seed pairs failed at the fix and passed at the base, in 124 scenarios: 230 say `NoSuchRecord` and 54 follow from those refusals. Two went the other way, this finding's own scenario at seeds 0 and 3. The suite's storm was not among them.
  - **Reverted twice, each time for a caller of the kernel that named a record's actor bare.** First landed at c72439452 and reverted at 1b1dc1a13: admission's seed check (`temper-seeds`, checks/44-serve-runs) ran quint-apps' `table_workload.rs`, which named `note-1` where the actor names `Note-note-1`; that workload names actors at the authorizer since df32888b2. Landed again at df32888b2 and reverted at a11d3a692: checks/45-assertion-backends' report (temper-sim's `assertions/report.rs`, `a_move`; fixed on main by A1-17, 38000c53d) and checks/79-models-of-the-rest (models/stream-tie, "the model's move 0 committed, and the machine said Refused { reason: NoSuchRecord }") named records bare. This landing names stream-tie's order at the authorizer (fe54db04a).
  - **What ran for this landing, on ws-4.** `temper-v2 check --touched-by 8bbc8ce05` at 7cae6b17e, every check whose reads take what this changes, the heavy ones included (3:11 to 6:36 pm): 86 checks, 72 ok, 14 failed. Thirteen of them are red in the checks on main (as the records' answers for each part of the checks say): 44-secret-type, 45-app-input, 47-determinism, 48-scope, 48-typed-ids, 49-a-fire-applies-once, 49-log-checked-at-its-position, 49-messages-between-actors, 49-no-waits-in-a-step, 49-one-log-schema, 60-dst, 71-trace-check-canaries, 83-start-read-idle. The fourteenth, 84-overdue-timers, was this change's, a third caller of the same kind: its driver (checks/overdue-timers) named each ticket's actor bare, so every move was refused ("hold-N ended in 0 fires and 0 give-ups … no other moves were answered"). It names them at the authorizer at f60246024, where 84 passes (578 s). 79-models-of-the-rest and 44-serve-runs pass. Its pre-push found a fourth, 83-start-read-idle's driver (checks/start-read-idle), whose order, idle, due and payment actors were named bare ("could not measure: Hold on order-1 was told Ok(Refused { reason: NoSuchRecord })"), so it measured nothing; it names them at the authorizer at d148b253f, and measures again. The checks `--touched-by` did not take, among them 45-assertion-backends, which broke the second landing and has no reads line, ran alone at f60246024 (6:39 to 7:06 pm): 45-assertion-backends, 45-every-step-looked-at, 49-lean-explorer, 49-lean-translation, 49-module-build, 49-module-compile-pinned, 49-module-proofs, 49-quint-sample-texts, 50-ledger, 74-proof-on-host, 75-models-on-host-beside, 77-proof-on-host-keeps-compaction, 78-proof-on-host-calls-and-the-link, 84-release-integrity and 85-quint-models-on-tlc. All pass but two, both red in the checks on main: 45-assertion-backends, whose report reads "replies=226 owed=226" with the same two broken rules as at 84ce300ca (main c64b9c025 merged), "no run here met a fault of the kind AskAnswerLost" and "... DiskReadsFail"; and 84-release-integrity, on the wasm magic that checks/module-build/build.rs spells out. Left to the checks after the push, under decision 186 and the lead's word: 61-no-unrun-code (about 2.5 hours) and 70-plants, both red on main.
  - Its rule-11 review: run/reviews/work-dstp-f-171c-f60246024.md, none of the four.

## 173. Two records of two types under one id, each sending a message at one place in its log under one key, minted one follow-on key

- **Scenario:** `a_message_from_each_of_two_types_one_id_is_taken_twice` seeds 0 to 3 at 7d054bdc5 (main 0ba8c4d16 with the scenario and its app, `texts/messengers.qnt`), each "a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]", again at ccb5825cc with the scenario judging the desk after the seed's run and its faults, and again at 6fc0ad59a with the desk and its senders read through the shared client under the seed's faults (seeds 0, 2 and 3 on the takes; seed 1 found no read of the desk served in four tries). Its lines are in quint-apps' `RED.md`.
- **Found at:** 7d054bdc5.
- **Found by:** (e) reading: the port-gaps reviewer read that `commit.rs` keys every follow-on by its sender's record id; the scenario was written after, and was red at once.
- **Wrong:** one id may name records of several types, each in an actor of its own (decision 164 (s)), and a caller's key is a key of each actor's own log. A commit's follow-on key was `follow_on_key(request.record, the commit's own key, its position, the step)`, the record's id alone. So Runner('x') and Courier('x'), each sending the desk a message from its first move under one caller key, at one position in their two logs, sent two messages under one key, and the desk took the second as the first's repeat: the courier's message was never taken, and the courier landed as if it had been (S-WORK-05, S-COMMIT-03).
- **Where:** our code: `MoveMachine::commit_journaling` in `crates/temper-kernel/src/commit.rs`, at a commit's follow-ons and at a give-up's message.
- **Fixed:** this push. A move's follow-ons, a give-up's message among them, are keyed by the sending actor's own name (`MoveMachine::sender_of`), which for an app's record is the actor name encoder's `<Set>-<id>` of its type and id, and, on a machine with no host behind it, `actor_name_of` of its record. So two actors never mint one key at one place. A commit stores its keys and nothing derives them again, so commits already written keep theirs. The scenario reads the desk's history and each sender as a caller reads them, through the shared client (`client::ask`) with the seed's faults still on, each read asked again while what it is told may change by asking, so it has no phase without faults and no row in `checks/dst-guards/fault-free.txt`.

## 174. A node unloaded an actor whose outside work was still pending

- **Scenario:** none; the DST measure of `checks/83-start-read-idle` (`checks/start-read-idle/measure.rs`), seeds 11 and 12: "broken: S-CLUSTER-06: seed 11: a node unloaded an actor after 3 attempts with its effect pending", and the same at seed 12.
- **Found at:** `work/dstp-a1-sim-core` fa07480f3 (decision 183, A1's landing 1), once that landing took out the simulator's `Step::Pin` and `Step::Unpin`, which carried a seam's `keep_loaded` to the engine as no production node does.
- **Found by:** (b) DST, with no fault needed: the measure runs with faults off, its far side answering 503 for a few turns, and the actor whose effect waits to be asked again unloads at its idle period.
- **Wrong:** `temper-serve`'s seam does nothing with `NodeSeam::keep_loaded`, since temperd's `Node` offers no pin, so a node unloads an actor while its outside work is pending. `models/kernel/kernel-protocol.md`'s OPEN-2 says a node unloads an actor only when it has nothing pending but its armings (S-CLUSTER-06, S-WORK-03). `docs/NOT-WIRED.md`'s `NodeSeam::keep_loaded` row already listed serve's seam as doing nothing, so the gap was known as not wired; it failed no check until the simulator's stand-in came out.
- **Where:** our code, by temperd's: `temperd_runtime::node::Node` had no call that keeps an actor loaded. Decision 169 said temperd was not v2's to change; decision 188 lets v2 add the call as a patch of its own, offered to Arun in a note kept in the build records.
- **Fixed:** this push, by a patch of v2's own in its pinned runtime (decision 188): `temperd_runtime::node::Node::keep_loaded` sends the engine's own `Input::Pin` or `Input::Unpin`, `temper-serve`'s `NodeSeam::keep_loaded` calls it, and the simulator's seam hands what its node's work said to the engine as the harness's `Step::Pin` and `Step::Unpin`, the same input. `checks/83-start-read-idle` at seeds 11 and 12 was red on the commit before.

## 169. A node that came back took no connection until its start had ended

- **Scenario:** `a_held_request_is_answered_by_its_deadline` seeds 0 to 2 (start-path), on the listener a node runs; first met as `a_request_before_ready_waits_for_its_answer` seeds 0 and 1 on `work/dstp-a1-l3b` 2175ce85f, where a simulated node ran serve's start in serve's order.
- **Found at:** `work/dstp-a1-l3b` 2175ce85f (decision 183, A1), then shown on main's listener at e10f1a038.
- **Found by:** (b) DST, with no fault needed.
- **Wrong:** `temper-serve`'s `run` bound its listener only after its start (the first start's asks of the cluster's log and its wait, its apps' grants asks, its outside work), so a caller of a node coming back had its connection refused and heard that its request never ran, against S-CLUSTER-03: "requests that arrive before then wait for the ready actor's answer or its typed failure". On the listener itself, a request that came was answered at once, whether or not its node was ready.
- **Where:** our code: `crates/temper-serve/src/bin/temper-serve.rs` `run`, and `crates/temper-io/src/listen.rs` `take_connections`.
- **Fixed:** this push. Serve binds and takes connections before its start (`listen_from_now`) and opens a `Ready` once it has ended. `take_connections` holds each whole request until its node is ready, counted under `REQUESTS_AT_ONCE`, and one still held at `REQUEST_READ_WITHIN` hears `not_ready`, a 503 `unavailable` that nothing of it committed, which a caller may ask again under its key (the lead's design, 11 November). What still says nothing of a node's readiness is NOT-WIRED's row "A node's readiness".

## 176. A node-local task's kernel move was read as a write under no key, so a caller gave up on a repeat its log answers by its first receipt

- **Scenario:** `a_follow_on_acts_as_its_cause_stored` seed 2 (caller-identity), on that world moved onto the scenarios' one client (`work/dstp-B2-caller-identity`, first at d49fd87bc, again at 361dc0172): "a kernel move was never answered". On main cdf83ef4a it is green: that world's own caller sent anything again.
- **Found at:** d49fd87bc, B2's move of caller-identity onto the one client (decision 164 (h)), not on main.
- **Found by:** (a) DST, with the fault it needed: the scenario sends `KernelMove { cause: Period { period: 1 } }` through the one client under the seed's faults, its attempt is told it may have run, and the client asks nothing more, since `Asks::of` says a write under no key may not be asked again after "may have run" (B2's triage, 11 November).
- **Wrong:** a kernel move is kept under its cause's key, and its actor's log answers a repeat of the same cause by its first receipt (S-COMMIT-01, S-COMMIT-03): `MoveMachine::run_kernel_move` keys it by `commit_key(cause)`, which is `kernel_move_key`, and answers `log.answering(&key, ..)` as `Replayed`; a conversion's repeat finds its log converted already. `Asks::of`, the kernel's one saying of what a request asks, had no form for a `KernelMove` and read it as a write under no key, so a caller that asks by it gave up on a repeat that production answers safely. temper-serve's `is_of_a_move` reads it as no read either way, so nothing serve decides changed.
- **Where:** our code: `Asks::of` in `crates/temper-kernel/src/asks.rs`.
- **Fixed:** this push. `Asks::of` reads a `KernelMove` as `UnderItsKey`. Red, then green, on ws-9 (11 November): seed 2 at 361dc0172, "a kernel move was never answered"; at 4eebbe537, 361dc0172 with only this change, it passes.

## 177. What the kernel says a granted move asks was "under no key", though it settles one as a write under its caller's key

- **Scenario:** real-app-inputs, the folder whose world asks through the scenarios' one client since 4c7f3a195, at seeds 0 to 3 and its RED.md seeds, on main 538373554 and at the fix: at main 327 runs failed, 52 of them on a 503 `{"code":"unknown"}` (a claimed create's granted move that may have run, never asked again), and 37 passed; at the fix 308 failed, 25 on such a 503, and 56 passed. Among those main fails and the fix passes: a_child_is_reached_after_a_live_deploy seeds 8 and 19, a_create_with_no_id_gets_one_by_its_key seed 1 ("a repeat should have gone through, and got 503 {"code":"unknown"}"), a_path_names_its_actions_record seeds 1, 9, 10 and 12. Workspace 4. Seen first by stream T3 on authorization's `a_commit_writes_only_authorized_records` on its branch (b8715bbf8), "order-script was asked and said the caller's node died", a granted move told it may have run and not asked again.
- **Found at:** 538373554 (the shared client reads `Asks::of` since decision 164 (h)).
- **Found by:** (e) reading, stream T3's, then the runs above.
- **Wrong:** `temper_kernel::asks::Asks::of` is the kernel's own statement of what a request asks of its actor, and so whether a caller may ask it again (S-COMMIT-03). It read a `GrantedMove` (b'g', a move with the claims it was granted) and an `AskedOfASet` (b'j', a move asked of its record's set) as `UnderNoKey`, while `MoveMachine::handle` runs the first through `run_write` and the second as the move it carries, each settled by that move's own caller key. So a client that reads it never asked a claimed create's move again after an answer it may have run, where S-COMMIT-03 answers a repeat under its key with the first receipt. temper-serve reads only whether a request reads, so no node's answer changed.
- **Where:** our code: `Asks::of` in `crates/temper-kernel/src/asks.rs`.
- **Fixed:** this push. A granted move is under its move's key, and a move asked of its set is what the move it carries asks.

## 179. A node that held an app's control actor decided a request under grants older than its own latest commit

- **Scenario:** policy-first on stream F's branch `work/dstp-f-ew20` at 3e7da4a84 (inventory E-W20: policy-first's world on the production served node, its grants followed from the app's control actor, with main c383ac51f merged; held under decision 189 and not pushed). `a_forbid_of_nothing_lets_nothing_through` failed on seeds 0, 1, 2, 3 and 19, each with "transition N: Hold on nothing, by who may must hear that nothing is there: Refused { reason: PolicyRefused, told: Some(TypedRefusal { refused_by: NoStatement, would_pass: Callers { who: [LetThrough { who: Group(GroupRef(Name("staff"))), .. }] }, .. }) }". `a_role_given_lets_its_first_move_through` failed on seeds 0 to 3, 6 to 12 and 14 to 19, each with "Zoe holds the filer role, and her File on filed-N at the authorizer was told Refused { reason: PolicyRefused }". `an_agent_holds_its_persons_grants` failed on seeds 18 and 82, each with "agent-of-fay acting for Some("fay") moving File on cN must apply, and it answered Some(Refused { reason: PolicyRefused })". Each ran under `temper-v2 dst <scenario> --seeds 4` on ws-4, which runs seeds 0 to 3 and each seed policy-first's `RED.md` names.
- **Found at:** 3e7da4a84. The code it fails on is main's: main's policy-first still runs a machine made knowing its table, which follows no grants, so main's runs don't reach it.
- **Found by:** (b) DST, with no fault needed. Traced on seed 0 with scratch prints (53263b005, never pushed) on its one node, which holds the control actor:
  - the node's start asks the control actor and adopts position 0;
  - the first owner commits, and the commit's re-ask adopts position 1;
  - the owner's Give of staff to Bob commits at position 2 (transition 97, 1293 ms), and its re-ask goes out;
  - Bob's Hold is decided at 1293 ms under position 1, before that re-ask's answer is heard, and is refused.

  The shell's ask before the request asked nothing. With the world's fault list emptied (36bbbf5d4, never pushed), seeds 0, 1 and 2 still fail the same way: each decides the Hold under position 1 right after the Give at position 2.
- **Wrong:** under S-POLICY-04 (SPEC 0.3, decision 178), a committed grant change applies to every move and read decided after it is answered, on any node. The exception is a node that doesn't hold the app's control actor: it may decide under the grants it last heard for at most 10 s. A node that holds it gets no such window. Here the one node held the control actor, and the Give was answered at its commit. Even so, the next request was decided under the grants adopted before the Give, for two reasons:
  - the commit's re-ask (`asks_on_a_commit`, which serve's `hear_grants` and the simulator's grants turn both run) was still out;
  - the shell's ask before a request (`asks_before_a_request`) asks an app the node was started with only through `FollowedGrants::next_ask`. That asks only once a machine has needed the grants, so never once the start's ask has adopted them first.
- **Where:** our code:
  - `asks_before_a_request` and `asks_on_a_commit` in `crates/temper-host/src/program.rs`;
  - `FollowedGrants` in `crates/temper-kernel/src/grants.rs` (since grants-out, in `crates/temper-host/src/grants.rs`).

  serve runs the same two functions: `Shell::answer` on each request thread, and `hear_grants` on its commit thread.
- **Fixed:** this push, for a caller's requests on an app the node was started with.
  - When a following's control actor confirms a commit on this node, the following learns that this life of the node holds that actor. Only the holder hears that actor's commits confirmed, and every clone of a `FollowedGrants` shares what was learned.
  - From then on, the shell asks that control actor before every request, whatever the time, and the request waits for the answer, as it waits for any ask before a request.
  - A caller who heard the commit answered asks only after it was confirmed, so the answer holds that commit. That needs three things: the mark was set before the request (case 4 below), the ask was answered (case 2), and no older answer was adopted over it (case 8).
  - A node that hasn't confirmed one asks as before. For most such nodes that means never again after its start (case 5).
  - The cost: a node marked for N apps asks N control actors before every request, whichever app the request is for. A node whose control actor has moved away keeps asking the new holder, across the network.


  With the fix merged onto 3e7da4a84 (61a0c52ae), the same runs answer no PolicyRefused on any seed they took, in any policy-first scenario:
  - `a_forbid_of_nothing_lets_nothing_through` fails on no seed.
  - `a_role_given_lets_its_first_move_through` still fails on seeds 3, 4, 8, 9, 10, 13 and 18. Each says "her File (or Log) ... at the authorizer was told Replayed { position: N }", as seed 13 did before the fix.
  - `an_agent_holds_its_persons_grants` still fails on seeds 0, 3, 18, 110 and 199, each "must apply, and it answered Some(Replayed { position: N })", as seeds 72 and 110 did before.
  - That same Replayed answer now also fails `a_permit_hears_every_refusal` on seeds 0, 3 and 10, and `a_stranger_hears_one_answer_to_a_read` on seeds 4, 16 and 54.

  In each of these, a move that may have run was asked again under its key and answered with its first receipt, and this world reads only `Applied` as applied. The asks made before each request moved those seeds' schedules. E-W20 is frozen under decision 189, so they stay its world's. With the fault list emptied as well (58e83a899, never pushed), `a_forbid_of_nothing_lets_nothing_through` passes on seeds 0, 1 and 2.
- **Still open:** inv_authz's refusal side is to catch these, with this fix reverted as its plant (the simulator inventory in the records).
  1. **Timers and follow-ons.** A timer-fired move or a follow-on decided on the holder after the commit, and before its re-ask's answer is heard, goes under the older grants: neither passes through the shell's ask before a request. Closing it needs a decision-side seam on what a node hands each machine of its grants (`HeldGrants` when this was written; the value `FindsTables::grants_of` hands in before each run since grants-out), which the simulator reaches through temper-host as serve does.
  2. **A lost answer.** If the ask before a request finds no answer, which is a fault, the request is decided under the older grants: an ask that found no answer changes nothing.
  3. **Apps found as the node runs.** An app a node finds as it runs (`LearnedGrants`) is asked before a request only until the node has heard from it. The simulator's ask before a request passes only the unheard ones, so it keeps the mark but never reads it. Serve makes a new following of each on every call, so it doesn't keep the mark at all.
  4. **Serve's first commit after a start.** The first control commit this life confirms reaches `hear_grants` on its commit thread, and its receipt may already have left by then; a request in that window asks nothing new. The simulator's grants turn runs at the end of each top-level step, before the scenario's next request. A commit confirmed in a step taken inside a turn waits for the next turn. So a run doesn't show this.
  5. **A node that doesn't hold the control actor never asks again after its start.** `next_ask` asks only once a machine has needed the grants (`needed()`). A machine needs them only when nothing has been adopted yet, and the start's ask adopts first. So such a node decides under its start's grants for its whole life, where S-POLICY-04 has it ask again once 10 s have passed since it last asked. Stream F takes this next, as its own finding.
  6. **A node that took the control actor over and has confirmed no commit of it in this life.** It holds the actor, but it isn't marked, so it falls under case 5.
  7. **The simulator's own workload requests and held requests** (`request_steps`, `held_requests_turn`) go to the actor without the shell's ask, unlike serve's, so DST doesn't run the fix on them.
  8. **Serve's `heard` checks and then adopts in two steps.** With every request thread on a holder now asking, an older answer can be adopted over a newer one just before a request is decided. This was so before the fix, which makes it more likely. The simulator runs one thread, so DST can't show it.

## 180. The runtime's timers core sent a second scanner write while one was out, when an election read was answered past its deadline

- **Scenario:** start-path's `first_start_records_the_platform_issuer_once` seed 102. On main 1b1dc1a13 it fails with "transition 867: node 1 broke a core rule: 2 scanner writes at once", trace 899c745fba3c6f5b, the same trace as at f2592f90d. temperd's harness checks each core's rules after every step (`validate_cores`).
- **Found at:** f2592f90d, where stream A1 saw it. The scenario is frozen under decision 189, but the rule it broke is the runtime's own. It is the bug Arun's note in the build records holds as its bug 8. v2's patch 946240320 (8 November) fixed it by skipping that election round, and decision 169 dropped that patch with no scenario or seed on record; this is the first run on record that shows it.
- **Found by:** (a) DST, with the fault it needed: node 1's stalls, whose timers the simulator wakes late after each resume. Traced with scratch prints (4f7a1a6d2 and the commit after it, never pushed) on node 1, boot 6:
  - its election read went out at mono 3058, deadline 5058;
  - the node stalled at 44931 ms on the cluster's clock and again at 76961 ms, and each time it resumed its timers woke 77 and then 58 transitions late;
  - the read's answer (found) was heard at mono 27343, before any timer turn had ended it, and the core sent its scanner write, deadline 29343;
  - the timer turn at mono 27410 found the next election due (at 23058), sent a read, heard it found at 27785, and sent a second write while the first was still out.
- **Wrong:** the timers core's own rule, in `crates/timers/src/core/validate.rs`: at most one scanner write at once. An OS process stalled past a request's deadline can hear that request's answer before its timer turn, as the simulated one does, so the order of events is one a node can meet.
- **Where:** the pinned runtime: `Timers::timer` in `vendor/temperd/crates/timers/src/core.rs`.
- **Fixed:** this push, as v2's own patch under decision 188 (`vendor/temperd/VENDORED.md`), and offered to Arun in a note kept in the build records. When the election falls due while a scanner write is out, its read waits until that write's deadline, which that turn's time-outs reach first, so no second write goes out beside one. At the fix, seed 102 passes, and temperd's own timers tests (`cargo test -p temperd-timers`) pass, 76 and 8.

## 181. A node that doesn't hold an app's control actor never asked its grants again after its start

- **Scenario:** read-authorization's `a_read_is_decided_for_who_asks`, on main 22f0ff444 (with stream F's scratch prints, which change no trace).
  - Seed 9: "transition 1784: barb's read of the book heard Found { fields: {Name("barred"): ...". A node that doesn't hold the control actor decided barb's read at 123021 ms under position 0, the grants its start's ask adopted. It had asked nothing before any request. Barb's grant (control position 2) had been answered more than 30 s earlier.
  - Seed 1: "transition 1173: pricer's peek at an entry heard Refused { reason: PolicyRefused }". The same, decided at 109182 ms under position 0, when the holder had heard all six grants by 28228 ms.
- **Found at:** 22f0ff444. The code is older: decision 178 named the window, and `FollowedGrants::next_ask` has always asked only once a machine had needed the grants.
- **Found by:** (a) DST, with the faults it needed. The mechanism needs no fault, but the evidence does: with the scenario's fault list emptied (a scratch never pushed), barb's read comes at about 5 s on every seed from 0 to 19. That is inside the 10 s window, so those runs show nothing against SPEC. On seeds 1 and 9 the seed's faults let more than 10 s pass between a grant and the read. This is open case 5 of finding 179.
- **Wrong:** under S-POLICY-04 (SPEC 0.3, decision 178), a node that doesn't hold the app's control actor may decide a caller's request under the grants it last heard for at most 10 s, "since it asks that control actor again before deciding one once 10 s have passed since it last asked". The shell's ask before a request asked such a node's app only through `FollowedGrants::next_ask`. That asks only once a machine has needed the grants (`needed()`), and a machine needs them only when nothing has been adopted yet. The start's ask adopts first, so such a node decided under its start's grants for its whole life.
- **Where:** our code: `FollowedGrants::before_a_request` in `crates/temper-kernel/src/grants.rs` (since grants-out, in `crates/temper-host/src/grants.rs`), which `asks_before_a_request` in `crates/temper-host/src/program.rs` runs, as serve's `Shell::answer` and the simulator's shell do.
- **Fixed, in part:** this push. Before a caller's request, a node asks the control actor of each app it was started with and hasn't confirmed a commit of, once `GRANTS_ASK_AGAIN` (10 s) has passed since its shell last asked, whether or not a machine has needed the grants. `next_ask`, which only the simulator's timed grants turn calls (serve has none), keeps its condition. At the fix, on seeds 0 to 19 of the same scenario, against main:
  - seeds 1, 9 and 17, red at main, pass;
  - seeds 0, 2, 3, 6, 7, 8, 10, 11 and 12 pass at both;
  - seeds 4, 13, 15, 16, 18 and 19 fail at both, each "book-1 was asked 8 times through an authorizer ... and never answered", which is not this finding;
  - seed 5 fails at both. At the fix, pricer's peek is refused 3.9 s after pricer's grant committed, decided under the answer its node asked for 5 s before. That is inside the window (traced), so the scenario asks more than S-POLICY-04 promises there;
  - seed 14, green at main, fails on the part below.
- **Still open:**
  - **The request is decided where its actor is held, not where it came in.** Traced on seed 14 at the fix: a caller's read came in at node 1, whose shell asked first, and went on to the actor's holder. There `ServedMachine::handle` decided it at 100171 ms under position 0, through the engine's handler, not a timer, a held request or a workload request. That node's last ask, at 29347 ms, had found no answer, and no request came in at it after that. serve is the same: `Shell::answer` asks on the node a request comes in at, and the move goes to its actor's holder, whose grants only requests that come in at it refresh. serve has no timed ask (decision 177), and `asks_on_a_commit` runs only on the control actor's holder. The lead's design: the holder asks before its machine decides, once its time has come. Since `work/restart-503-holder` (finding 189), a holder whose life has adopted none of an app's grants holds a start back until its node has asked and heard them; a holder that has heard them still decides under what it heard until a request that comes in at it, or a commit it confirms, asks again, which is this case, still open.
  - **Since 8522cef22 (1 December), a request handed on to its actor's holder.** The node a request comes in at asks its actor's app's grants at the door, once for that request; the holder, which takes the request from that node's door, asks nothing for it, and hears its app's grants again only when a machine there needs them (`wanted()`, temper-serve.rs). So after more than 10 s with no ask at the holder, the first request handed on to it can be decided under grants older than the window and refused once; the next is decided under the answer that need asked for. Review a Forum post's P2; no red yet.
  - **An ask with no answer.** `due()` moves the time when the ask goes out, so an ask that finds no answer leaves its node on the older grants for another 10 s. Under message loss the bound is not kept.
  - **Apps found as the node runs.** Once one has been heard, it is asked before a request no more, the same fault as this one. In serve its mark of a confirmed commit is lost too, since a new following is made each call.

## 184. A node started no outside work for an app it found in its store as it ran, so that app's module calls and destination calls never ran

- **Scenario:** the suite's `a_storm_holds_every_invariant`, its quiet phase's wait for every module call a held actor's log asked (scenarios/suite/quiet.rs, `inv_modules::every_call_has_an_outcome`), with the calling-module fixture `scenarios/suite/apps/pager.qnt` installed through the front after the nodes boot. Red at seeds 2 and 6 at f09d84ed5 with the fix taken out once (the simulator's node work given no found apps, `finding: None`; ws-7, opt-level 0): "a module call a held actor's log asked had no journaled outcome within 313000 ms, the faults stopped". Those are two of the seeds 0-23 whose storm commits a page's move (seeds 2, 6, 10 and 21, counted on a scratch build on ws-10).
- **Found at:** 81c29172d, by reading, while wiring the suite's module seam (DST findings 184 was reserved then). The code is older: outside work has taken its app list once, at a node's start, since it was built.
- **Found by:** (b) reading; then shown by DST, the quiet phase's wait failing with the fix taken out.
- **Wrong:** S-WORK-07 and S-MODULE-11 say a node runs the outside work of the actors it holds: a module call after its commit, a destination call by its journaled attempt. `temper-serve` loaded an app's modules (`AppModules::load`) and started its outside work (`OutsideWork::new`) only for the apps named on its command line (`bundles_of`). An app a node found in its store as it ran (`stored_in`, `BundleStore.read`) was served IR alone: its actors moved, its commits asked calls and effects, and nothing on any node ran them, so each record waited where its move left it. The simulator's nodes did the same, from `Options::modules` and `Options::outside`'s destinations. Every app installed through the front after boot was such an app.
- **Where:** our code: `temper-serve`'s `bundles_of` and `outside::start`; `temper_host::node_task::OutsideWork::new`.
- **Fixed:** this push. A node's program keeps, for this life, the bundle it found of each app in its store (`temper_host::modules::FoundBundles`, kept by the app's handle in `Given`, written by `table_in`). Its outside work, on a confirmed commit of an actor of an app it has no work for, reads that app's verdict's module lines and artefacts beside it (`temper_host::modules::found_app`, `artefacts_named`, `ModulesStore`), and if it has outside work, loads its modules through the seam (`NodeSeam::load_app`) and starts its work (`OutsideWork::finding_others_by`), once a life for each bundle. Serve and the simulated node both take this one path; serve's own `artefacts_named` is the shared one. Seeds 2 and 6 pass with it at f09d84ed5 (ws-7).
- **Still open:** a newer bundle of an app whose work has started here does not replace its authorizers or modules until the node's next life (NOT-WIRED).

## 195. A module call whose input was a variant around its contract's input record was admitted, and every call of it was given nothing

- **Scenario:** `checks/49-module-input-type` (fixture `checks/module-input-type/`). A record asks two things, so its `Ask` is a sum of one variant per ask, and its module call's input is `AskWork({ n })` where the contract's input is `WorkIn = { n }`. The input its commit stored, read as the kernel reads it to start a call (`DeclaredInputs::of_stored`), gave the module `InputRefused { input: n, why: NoValue }`. A variant around a record of other fields was admitted at load. Red at 0096f4bd1 on `work/unikon-features-input`.
- **Found at:** main 81c29172d, by reading, from module-own-id (11 November). The code is older: the skin lowered a module call's input as written since module calls were built.
- **Found by:** (b) reading; then shown by the check.
- **Wrong:** S-MODULE-04: a call starts from exactly the inputs its contract declares. An apply's follow-ons share one `Ask` type, so a record that asks more than one thing (the skin's own shop, Order's `CallOutside` beside its `RunModule`) can only write its module's input as a variant of `Ask`. The skin lowered that variant as the input, the kernel's `of_stored` reads a record contract's fields only from a record, and every call ended `NoValue`, so the module never ran. Three texts on main wrote the form: checks/quint-skin/shop/shop.qnt (and its copy in scenarios/kernel/quint-apps/texts/shop.rs), checks/policy-sheet/contacts/contacts.qnt and docs/used-as-a-user/user-big-app/module.qnt.
- **Where:** our code: `crates/temper-quint/src/lower_app.rs`, `RunModule`'s lowering.
- **Fixed:** this push. The skin reads the module contracts before any action, and a module call's input is taken as its contract takes it (`input_as_its_contract_takes`): as written where the record's `Ask` is the contract's input type, or the payload of the variant the call names where `Ask` is a sum and that payload is the contract's input type. Any other input is refused, `ModuleInputNotItsContract`, naming the module (checks/quint-skin/refused/module_input_not_its_contract.qnt). No text changes, and what the kernel stores and runs is the contract's input.
- **Also seen:** the own id (decision 193 (a)) was judged on the input as written, before it was taken as its contract takes it. So a call where the record's `Ask` is a sum, handing its module the own id as one whole field of the variant's payload, was refused `OwnIdRead`, though what the module is given is the payload, where the own id stands as 193 (a) allows (`checks/quint-skin/forms/own_id_in_a_sum_module_input.qnt`, red at f8d583016). Fixed in the push that adds this line: `RunModule`'s lowering takes the input as its contract takes it first, then judges the own id there. An input that is not its contract's is refused `ModuleInputNotItsContract` before its own id is judged.

## 185. A write under its caller's key whose try never ran, or stopped before its key was looked up, was answered failed, though an earlier try under its key had committed

- **Scenario:** the suite's storm, `a_storm_holds_every_invariant`, under the suite's audit (scenarios/suite/audit.rs, rule B: "a refused or failed write committed nothing").
  - Seed 2 on stream B's install path (b5aab6040, B's scratch, not on main): "transition 18338: the audit (S-LOG-02, S-COMMIT-02; ...): ...-afbff680e21f79c1d67628aa720e6eab0-Counter-r1: the client heard storm-26 refused or failed, and the bucket holds its move applied at 1: Failed { code: Runtime, ... }".
  - Main's storm, the same words: seeds 14 and 60 at 49f45c68f (stream suite-reads' run); seeds 14, 160 and 167 at 559c695d0 (the plant writer's 200-seed clean run on ws-5).
  - The suite's written schedules (scenarios/suite/schedules.rs) on stream A2's placement branch at ba125bf92 (main e1104a575 merged), its own judge: `a_stale_permit_after_a_commit_moves_the_log_on` seed 27, "the write under c-stale-0-first was told Some(Failed { code: Runtime, .. }), and node 2's log of c-stale-0 holds it at [1]", and `a_takeover_with_an_upload_in_flight` seed 21, the same of c-takeover-0-bump on node 1.
- **Found at:** 49f45c68f, the audit's landing. The code it fails on is older.
- **Found by:** (a) DST, with the faults it needed: a node's death or loss of the actor while a try was out, then a try the runtime never ran. Found by the suite's audit. Traced with scratch prints of each keyed try's end in the client (never pushed); in every seed traced, one or more earlier tries ended unknown (may have run), the last one never ran and was told failed { runtime }, and the move is committed:
  - seed 2 on b5aab6040, storm-26 at node 1: call 287 (transition 9646) "the caller's node died", unknown, its move committed at position 1; calls 295 and 298, "NeverRan(BudgetUsed)", failed { runtime }, the last try;
  - seed 14 at 559c695d0, storm-7: calls 8 and 9 "this node stopped", unknown; call 10 "NeverRan(NoConnection)", failed { runtime }; applied at 0;
  - seed 160 at 559c695d0, storm-8: call 9 "this node lost the actor" and call 10 "this node stopped", unknown; call 11 "NeverRan(Refused(ShuttingDown))", failed { runtime }; applied at 0;
  - seed 167 at 559c695d0, storm-4: calls 4 to 6 "this node stopped", "the caller's node died", "the connection broke", unknown; call 7 "NeverRan(NoConnection)", failed { runtime }; applied at 0;
  - schedules' stale seed 27 at ba125bf92, c-stale-0-first: calls 8 to 10 "the connection broke", "this node stopped", "the caller's node died", unknown; call 11 "NeverRan(NoConnection)", failed { runtime }; held at 1. The schedule asks again under its key and keeps the last try's answer;
  - schedules' takeover seed 21 at ba125bf92, c-takeover-0-bump: calls 3 to 6 unknown ("this node stopped", "the connection broke"); call 7 "NeverRan(Refused(ShuttingDown))", failed { runtime }; held at 1.
  No seed traced had a lone never-ran try whose move committed.
- **Wrong:** S-COMMIT-02: "Every kernel operation that can fail answers a closed typed outcome that never claims more than the kernel knows: a write is refused or failed only when nothing of its move was committed". A repeat under its key is the same move: S-COMMIT-03, "a repeat that matches all three returns the first receipt". A try that never ran tells the kernel only that this try committed nothing; whether its move committed under an earlier try it can't tell, and only a repeat under the key settles that. So "failed" claimed more than the kernel knew. An outside caller of temper-api heard 503 with `"failed":"runtime"`. By reading (the lead's question), the same holds of a handler that fails before its key is looked up, heard failed { store }: `ServedMachine::handle` failed on grants its node had not heard ("this node has not yet heard what this app's control actor holds of its grants") or a bundle it did not hold before the move machine ran, and the move machine failed on its log's read before `run_write`'s `repeat_of`, or in `repeat_of`'s own read. A handler that fails after the lookup found nothing, as a full disk does at the commit, is true of the log it read. An EngineError refusal comes only after a lookup: in the actor after `run_write`'s `repeat_of`, and at the request handler (`told_on_nothing`) only on an actor whose listing shows no files.
- **What SPEC said the other way, which Sesh's yes (decision 192 (c)) changed:** the same sentence of S-COMMIT-02 goes on: "unknown only when the kernel cannot yet tell, which through the seam means a reply the runtime blocked, because its write was not confirmed durable or its holder lost the actor". A try the runtime never ran is not a blocked reply, and this fix makes every keyed never-ran try unknown, a first try with no other included. S-COMMIT-03's default reads "nothing of its move was committed" per attempt for a refusal and lists that reading for Sesh; this reads it across attempts for a failed try. The rule-11 review held this (Q4). The wording the lead takes to Sesh, after "or its holder lost the actor": "or, for a write under its key, a try the runtime never ran or that failed before its key was looked up, since an earlier try under that key may have committed".
- **Where:** our code: `outcome_of_write` and its Verus contract `write_is_told` in `crates/temper-kernel/src/outcome.rs`; the served machine's and the move machine's handlers before the lookup (`crates/temper-kernel/src/served.rs`, `commit.rs`). temper-api's `heard_move` answers through `write_outcome`.
- **Fixed:** on main as bad46f91a (`work/dstp-f-185`), after Sesh's yes to S-COMMIT-02's sentence, decision 192 (c) ("ok ye go"); SPEC's sentence on spec-0.3-unikon as 4cf5602. `write_outcome` takes what the request asks (`Asks`).
  - A write under its caller's key whose call never ran is unknown; under no key it stays failed { runtime }.
  - A caller's write (a move, a conditional move, one asked of its record's set, one with its claims granted) that stops before its key is looked up is answered `MoveReply::BeforeItsKey { why }`, which writes nothing of its move (a conversion its log took first commits, as it does under a refusal): on grants its node has not heard and a bundle it doesn't hold (served.rs), and on its log's read and the lookup's own read (commit.rs). It is heard unknown under a key and failed { store } under none, as a handler's failure was. A message, a timer's fire, a read, an ask and a kernel move still fail there, and come again.
  - A handler that fails after the lookup stays failed { store }: the kernel says what it knows.
  - So a temper-api caller of a move hears 503 `"unknown"` where it heard 503 `"failed":"runtime"` for a try that never ran, and where it heard `"failed":"store"` for one that stopped before its key; it still hears `"failed":"store"` for a commit that failed after the lookup.
  - The contracts change with the code (`write_is_told`, and `MoveReply::of_commit`'s), and `checks/core-proofs/promises.txt` pins `outcome.rs` and `commit.rs` again. A reply, not a refusal: a `RefusedFor` can be journaled in a commit row, and checks/log-frozen moves the log's schema version for a new one; no row holds a `MoveReply`.
  - Every exhaustive match of `MoveReply` gets the new arm: in the kernel (a message's move, which can't meet it, fails if it ever does), temper-sim's report (no commit named), and scenarios, frozen ones included, under the lead's rule that a frozen scenario takes the mechanical edits a production type change forces on it, each judging the new reply no more weakly than that file judges a refused or failed write. Owners told: A1 (report.rs), R15 (inv_grants), B (inv_holder), D (mbt, heavy.rs), C (quiet.rs).
  - Stream B's client and the audit's rule B stay as they are. The storm's open asks (B's storm.rs, B's OK), which its quiet phase asks again until each is decided, take in a keyed ask whose last answer stopped before its key, as they took in the handler failure it was before (the review at 5284fd171).
  - What ran, all on ws-4:
    - Red first: seed 2 on B's b5aab6040 fails with 185's words at transition 18338. With the fix on it (scratch fe0abe998, never pushed), it passes.
    - At 5284fd171 (the code; the review's fixes after it touch only scenario files and a doc comment): the workspace, all targets and both models build, and fmt is clean. Storm seeds 0-63 fail only as main's floor and disk rows do (ten authz_holds "disk I/O error", plus 29 and 61, "the storm committed nothing"), none on 185's words. Seeds 14, 160 and 167, red on main with 185's words, pass. temper-sim's report reads "replies=226 owed=226" with its two broken rules, as at the base 84ce300ca.
    - 49-core-proofs passed at 5284fd171 (473 s), and again at ab7af3948 with a scratch print in one scenario (446 s).
    - The plant, run/unit-notes/f185-plant.patch (both keyed arms of `outcome_of_write` failed again), at ab7af3948 (scratch 03d625e8b): seeds 14, 160 and 167 fail again with 185's words at the transitions above.
    - first-path's `a_failed_commit_says_what_failed`, frozen, with a scratch print of the full-disk answer, at the base and at the fix, seeds 0-63. The 19 seeds that reach that move answer the same at both, but seed 23. Its move never ran, so at the base it was 503 `"failed":"runtime"` and passed, and at the fix it is 503 `"unknown"` and fails, the scenario saying a failed move is "never unknown". The full-disk commit that failed after its lookup answers 503 `"failed":"store"` at both (seeds 11, 12, 17, 26, 32, 35, 42, 52). Seeds 6 and 58 answer `"unknown"` at both. Seeds 9, 10, 20, 21, 33, 37, 38 and 45 answer 200 at both. The other 45 fail before that move; for seeds 0-7 their words are the same at both, and for 8-63 they were not compared. That is the SPEC choice above, in a frozen scenario: for Sesh.
- **For whoever lands 164:** 164's `MoveMachine::undecided` (`work/dstp-f-164` @ 0a0a8491e) answers a caller's write on grants not heard with `RefusedFor::EngineError`, heard failed { policy_engine }, from `ServedMachine::handle` before the move machine looks its key up. That has this flaw. With 185, a caller's write there is answered `BeforeItsKey` instead; 164 keeps its refusal only where 185's reply doesn't reach.
- **Still open, each read again by stream F2 at b64ecb076 (about 9:00 pm, 11 November):**
  - A conversion that fails (`converted_first`) before the lookup: it can, and it's finding 194. A repeat across a deploy writes its record's conversion first, so a full disk fails it though its first commit is under its key. That isn't reachable in production until deploys over a deployed version are.
  - A granted move's routing check (`move_is_for_me`; a set's ask has none): can't today. The claims task sends its granted move to the actor that answered the same move's plain ask with `NeedsClaims`, which the authorizer routed by its record's id, so `may_hold` there was `is_actor_of` on the same request. It fails only if that actor's bundle changed between the two asks so as to put the record in another actor, which needs a deploy over a deployed version (refused today) that moves an action to another record type or regroups a type (S-EVOLVE-02 refuses that for a type with stored records).
  - The platform logs' own writes (`PlatformMachine::handle`): they fail before their key's lookup on the log's read (`Facts::fold`), but no caller is told failed. temper-api answers a platform write that ended with no reply 503 `unavailable`, as it answers one that may have run, and reads none through `write_outcome`.
  - A control actor's (`handle_on_node`, `run_control`): the same. `ControlLog::read` fails before `known_key`, and temper-api answers every control write that ended with no reply `unavailable`. Only the kernel's `write_outcome`, which the simulator's `Event::write_outcome` and the scenarios' client apply to any body, reads such an end as failed { store }. A suite judge that sends keyed control or platform writes would misread it so; production doesn't.
  - The host's steps before `handle`: can't. `following_the_pointer` errs only for a following actor with no pointer row, or one that is no pointer. Its start waited for that row (`can_serve`), a node's life never removes it, and `Pointers::adopt` puts only a reply that read as `ControlReply::Pointer`. A start that failed is refused `NeverRan(Refused(LoadFailed))` by temperd's messaging, which this fix's never-ran arm hears as unknown under a key.

## 186. Admission's records of one bundle differed by operator: the seed program it runs was built with its tree's paths in its bytes

- **Scenario:** none; checks/85-suite-verdicts-are-admissions, new on `work/dstp-B-suite-install`, which holds the
  suite's two held verdict records (`scenarios/suite/apps/{counter,relay}.verdict`) to what the production
  temper-admission journals now.
- **Found at:** d434de99c (`work/dstp-B-suite-install`, on main 81c29172d). The code is older: every check and operator
  that builds the seed program for admission builds it with a plain `cargo build -p temper-sim`.
- **Found by:** (e), the suite-verdict refresh script (run/refresh-suite-verdicts.sh). Its first run, from the ws-8 tree
  (`~/wt/dstp-B-w8`), rewrote both records the ws-9 tree (`~/wt/dstp-B-w9`) had made, on the same sources: their `tool
  seeds development-build <sha256>` line and the policy sheet's row of it (30698bb8… against 71f64236…).
- **Wrong:** admission writes the seed program's sha256 in every verdict it journals (its pinned tools, and the sheet a
  node hands an app's owner, S-POLICY-08). A development build of `temper-seeds` carries the paths of the tree that built
  it (debug info, the build directory), so two operators admitting one bundle with the same tools journal different
  records, against the sameness checks/44-admission-no-modes holds admission to ("the same bytes for the same bundle
  bytes at any path"). A release build was already path-free (checks/release-integrity builds `temper-seeds` with its
  paths remapped).
- **Where:** our code: how the seed program is built for admission's development runs (the checks that run admission,
  and tools/first-run). Admission's tool lock pins it by the release's stamp, not by a sha256
  (`crates/temper-admission/src/tool_lock.rs`), so the lock is unchanged.
- **Fixed, in part:** this push. tools/seeds/pinned.sh builds the seed program as tools/module-compile/pinned.sh builds
  the module compiler: the tree, the registry and the build directory remapped, one codegen unit, no debug info, symbols
  stripped, no incremental build, `SOURCE_DATE_EPOCH=0`, under `env -i`. As a testing tool it keeps its debug assertions
  on in that release build (the lead, 11 November); production's nodes keep their own release build. Check 85 runs
  admission with it first on the search path, and the held records were refreshed from it: only the seed program's
  sha256 changed, in its tool line and its sheet row, and no seed's trace, commits or faults landed. The records made in
  the ws-9 tree pass check 85 in the ws-8 tree, whose refresh then changes nothing: for this build, with debug assertions
  on, run/logs/dstp-B/refresh-ws9-3490d0304.log and refresh-ws8-623c31f7a.log (and for the build before it,
  refresh-ws9-49b5617fc.log and refresh-ws8-a227a756a.log).
- **Still open:** the other places that build the seed program for admission (checks/44-serve-*, 85-vacuity-and-seeds,
  authoring-pilot/admit, admission-binary/structure.rs, tools/first-run) still build it with their tree's paths; and
  checks/44-admission-no-modes does not yet show two trees' builds to be one set of bytes. Both are this finding's own
  commit, after this push.

## 198. A person's keyed resend of a first bundle that had deployed was refused 403 not_allowed, as though nothing of it had committed

- **Scenario:** the suite's storm, `a_storm_holds_every_invariant`, on `work/dstp-B-suite-install` (its install path, through each node's HTTP front and production's shell), at seeds 9 and 14: "POST /apps/<app>/bundles was refused: 403 {"code":"not_allowed"}"; the same line, untraced, at storm seeds 5, 7, 17, 21, 23, 26, 33, 35, 37, 40, 42, 43, 45 and 57 (seeds 0-63 at bdfbd3d2b, opt-level 2, run/logs/dstp-B/storm-seeds0-63-opt2-bdfbd3d2b.log in the records) and at both written schedules' seed 0 (`a_takeover_with_an_upload_in_flight`, `a_stale_permit_after_a_commit_moves_the_log_on`, whose setup goes on until a counter is installed). Seen first on a scratch build of setup tries (3511b3fcc, never pushed) on main 4c4fb1125 and bc8219983 merged; the storm fails a run on any refusal of an install request, since none of them can be refused by a policy the operator chose.
- **Found at:** 29a9cf764 (`work/dstp-B-suite-install` with main bc8219983, owners out). The code it fails on is main's f263ddecb (S-POLICY-09: a proposal is asked of the policy, `ControlRequest::MayPropose`, before the API says anything of the pointer) with owners out (bc8219983: an app has no built-in owner, and once a bundle is served a person may propose only as that bundle's policy permits).
- **Found by:** (a) DST, with the fault it needed: the caller's node lost while the deploy's answer was asked. Traced on seed 9 with scratch prints (c91706561 on ws-8, never pushed): the maker's `POST /apps/da17…/bundles` under the key `storm-9`, through node 1's shell, asked the app's control actor `MayPropose` (permitted: nothing is served yet, and the maker brings the first bundle), `Pointer` (position 0), `Propose` (committed at 1), `EndAdmission` (2) and `Deploy` (3), and then `AnswerOf { deploy: 3 }`, which ended `NotAnswered`, "the caller's node died", told unknown, so the client heard 503. Its resend under the same key, as S-COMMIT-03 lets a client send one, asked `MayPropose` again (not answered on node 2, then answered on node 1): refused, since the bundle the pointer now names permits no person to propose. The client was told 403 not_allowed. The control actor's log, as the bucket's files rebuild it, holds `RecordMaker`, `Propose`, `EndAdmission` and `Deploy` at positions 0 to 3.
- **Wrong:** S-COMMIT-03: a request asked again under its key comes to its first receipt. S-COMMIT-02: an operation "answers a closed typed outcome that never claims more than the kernel knows", and a refusal claims nothing of the move committed. The resend's first try had deployed, and its answer says it was not allowed, so an operator who resends after a 503, as the API's own outcomes tell them to, is told their bundle was refused when it is the one served.
- **Where:** our code: `heard_may_propose` and the step before it in `crates/temper-api/src/lib.rs` (the `AppToChange` route's `MayPropose` ask, added by f263ddecb), which ends the request on the policy's refusal before `heard_pointer_of_proposal` reads the pointer, where a keyed repeat of the same hash already served goes to its first answer (`ask_the_answer`). The kernel's own `propose` and `deploy` look up a repeat under the caller's key before they ask the policy (`crates/temper-kernel/src/control.rs`), so the API's ask comes before the kernel's own order.
- **Not fixed:** stream owners-kernel's (the lead, 12 November): a repeat under its key gets its first receipt before any policy is asked. The storm keeps failing the seeds it reaches, named in `scenarios/suite/RED.md`; nothing in the storm steps around it.

## 187. An actor's wake-up behind an outside effect stayed set after the effect ended, and loaded the actor for nothing

- **Scenario:** `checks/83-start-read-idle`, its `pending_keeps_it_loaded` (S-CLUSTER-06) with the idle look stream suite-reads wrote on `work/c83-settle` (5cd2ea2a3, not on main): once the payment actor has unloaded with nothing left pending, an idle stretch must run it no more. With the stretch that stood for this finding taken out (scratch 8c3816291), seed 11 "ran 2 more times in an idle stretch of 600000 ms" and seed 12 "ran 3 more times", each a kernel wake's `TimerStarted` and the node's `EffectAsk::Next` run.
- **Found at:** 5cd2ea2a3 (suite-reads' run, seeds 11 and 12, within about four minutes of the unload). The code it fails on is older.
- **Found by:** (a) a check's own measure, no fault needed: suite-reads' idle look in 83.
- **Wrong:** S-WORK-01's wake-up is the actor's one wake behind pending work. Once its effect has its outcome nothing is pending, so nothing is due of it. But the wake armed behind the effect stayed set: it fired, `on_wake` found nothing and armed nothing, and the actor's timers entry loaded it once more besides: one cold load per such actor for nothing (S-CLUSTER-06: a node unloads an actor with nothing pending, and nothing should bring it back). Not a SPEC break as written, the wake being due; waste the kernel caused.
- **Where:** our code: `set_wake` in `crates/temper-kernel/src/commit.rs`. A commit that touches outside work sets the wake to `wake_after_commit`, which is none once nothing waits, and `set_wake(None)` did nothing, so the wake armed before stayed.
- **Fixed:** this push. `set_wake(None)` takes the wake-up off (`txn.cancel_timer(WAKE_TIMER)`). Only commits that touch effects, module calls or pending work call it, so a plain move pays for no cancel. At 4dd06f0f0 (c83-settle with the stretch out and this fix, scratch, never pushed) 83 passes, on ws-4. At the fix on main (232b7125a, ws-4) 49-core-proofs passes, and 83 fails only on main's own B-06 seed 11 line ("with ten times the app's other actors a start asked the bucket … gets: 7 … against … gets: 5"), which c83-settle fixes. Suite-reads' c83-settle lands without its first idle stretch, so 83 holds no runs from the unload on (the lead's word).

## 189. A node that found an app in its store after a restart answered that app's first request 503 before hearing its grants, and said the store had failed

- **Scenario:** `checks/44-serve-runs` on `work/restart-503-red`. It now runs `tools/first-run/run.sh` a second time with the later life started with no `--app` (`FIRST_RUN_NO_APP=1`), so the node finds the app in its store after boot, and wants the answers the run with `--app` gives. It is red at main 01d0b90a4 on the 30th answer, the owner's read of the first note after kill -9:
  - with `--app`: 200;
  - with no `--app`: `503 {"code":"unavailable","failed":"store","words":"the store could not answer"}`.
  - The node's log: "a handler of `<tenant>-<app>-Note-first` failed: this node has not yet heard what this app's control actor holds of its grants". Every later answer is the same as with `--app`.
- **Found at:** fd0748d24, in a private port run on the laptop (UniKon's ports, every app installed through the front only): four apps' first read after kill -9 and a restart with no `--app` answered so, and none did with `--app`. Reproduced on `docs/first-run/spec.qnt` at 01d0b90a4 on ws-9. `crates/temper-host/src/grants.rs` and `crates/temper-kernel/src/served.rs` are the same at both.
- **Found by:** (d) a test on OS sockets. DST has not run it.
- **Wrong**, in two parts:
  - **(a) The request isn't held for the grants.** S-POLICY-04 has a node ask the app's control actor before deciding a caller's request, and S-CLUSTER-03 has a request that comes before an actor can answer "wait for the ready actor's answer or its typed failure, never an answer from partly recovered or older state". The node's following says the same for an app it found as it ran: before a caller's ask of one of its actors, ask that app's control actor if nothing of it has been heard yet (`NodeGrants::before_asking`). A node started with `--app` asks at its start and holds requests until that has ended, as NOT-WIRED's readiness row says, so it never shows this. On a found app's first touch in a life, though, the app has no place among those the life found yet, so `before_asking` returns at `let one = &found.get(&app)?.followed;` and nothing is asked. The place is made only when the actor's machine is made (`FollowsGrants::of_app`), after the ask. The machine has adopted nothing, so `ServedMachine::decide_under_the_grants` fails the request and marks the app needed. The next request finds the place, asks, and is decided.
  - **(b) The failure claims a store failure.** S-COMMIT-02: every operation that can fail "answers a closed typed outcome that never claims more than the kernel knows". The shell carries the machine's error as `HandlerFailed`, and `history.rs` maps every `HandlerFailed` to `FailureCode::Store`. So the answer says "the store could not answer" where the store answered, and what was missing was the app's grants.
- **Where:** our code:
  - `NodeGrants::before_asking` and `FollowsGrants::of_app` in `crates/temper-host/src/grants.rs`, which `Shell::ask` in `crates/temper-serve/src/bin/temper-serve.rs` and the simulator's shell (`crates/temper-sim/src/lib.rs`, `asks_before_a_request`) call;
  - `decide_under_the_grants` in `crates/temper-kernel/src/served.rs`;
  - `HandlerFailed => FailureCode::Store` in `crates/temper-kernel/src/history.rs`.
- **Fixed:** part (a), this push: `NodeGrants::before_asking` gives a found app its place on the first ask of any of its actors but its control actor (`found_place`, as `on_commit` gives one on its control actor's commit), so it says to ask that control actor, and both shells wait for the answer before handing on the request. The red, `checks/44-serve-runs` from `work/restart-503-red`, passes with it, on ws-10. Part (b) is not fixed: it stays as finding 125 leaves it, Sesh's open question of what code a handler's failure is told, since the runtime says only that a handler failed. With (a), a request whose actor the node it reached holds no longer meets a machine that has heard nothing of its grants, unless the ask for them itself fails. The other-node case (the rule-11 review of ae9b1642d, its O1): a machine of the app that another node holds decided under that node's place, which this didn't fill, so if that node restarted and found the app, the first request handed on to it failed so. Fixed by `work/restart-503-holder`: a holder's start waits for its app's grants after it follows the pointer (`ActorMachine::hears_its_grants`, temper-host's `UntilItHearsItsGrants`). Its `NodeRow::WaitsForGrants` row names it to its node, which asks once for that start's need (161's mark, marked on its first look only), never per turn. At most one ask a mark sends is out per app (the authorizer's and a commit's own asks apart); a mark found while one is out is kept, and asks once more if that ask ends with none adopted. Whatever adopts the answer wakes it (temper-host's `FollowsGrants::wake_when_adopted`, which keeps each start by its actor; it was `HeldGrants::wake_when_adopted` until grants-out took the waker out of the kernel), and it takes its row, and its own entry alone, off once it goes on or is dropped. Serve starts each ask on a thread of its own, so no app's ask waits behind another's (S-TENANT-05). The simulator's executor polls with a no-op waker and wakes by its schedule, so it holds back a wake of such a start while that start's own entry stands in its app's place (`NodeGrants::holds_a_start_of`): only an adoption takes that entry out, as it wakes it in serve, or the start's own end, which drops it. Its red is `checks/44-serve-two-nodes` (`work/restart-503-other-node-red`, b53918c01, with the platform's grant of the maker's owner role since a61ec2b53, so 42 answers): at the fix `serve-two-nodes: ok`; with no fix the 31st answer, node 1's first read after the restart, is `503 {"code":"unavailable","failed":"store",...}` and node 2's log says a handler of `...-Note-n1` failed, not having heard its app's grants (ws-10). The red shows (b) only while (a) stands, since it compares status codes. Finding 181's last open case, an app found as the node runs and asked before a request no more once heard, is the same following's.

## 194. A keyed write asked again after a deploy that converts its record wrote that conversion first, so a full disk failed the repeat, though its first try's commit was under its key

- **Scenario:** none on main yet. Shown by a scratch probe (stream F2, 118f02ecb, never pushed; run/unit-notes/f194-probe.patch in the records) in deploy-one-node's world (`scenarios/kernel/deploy-one-node/deploying.rs`): a keyed `Open` of an order commits at position 0 under `FIRST`; `CONVERTING`, whose converter takes `Order`, is deployed and answered; the node's disk is filled (`Step::FillDisk(1, Some(0))`); the same body is asked again under the same key. On ws-4 at b64ecb076, seeds 0, 1 and 2 all print: `f2_probe_deployed seed 0: transition 906: PROBE deploy=true first=Ok(Applied { position: 0 }) rows 1->1 repeat told: not answered: Handler("database or disk is full")` (seed 1 at transition 383, seed 2 at 265). The same repeat with no deploy between (`f2_probe_plain`, seeds 0-2) hears `Replayed { position: 0 }`, committed. The red that lands will be a suite schedule on stream evolve-deploy's deploy machinery (decision 189: new tests go in the suite), not this probe.
- **Found at:** b64ecb076. The code is older.
- **Found by:** reading for DST findings 185's open paths (stream F2), then the probe: (a) DST, with the fault it needs placed (a full disk between a deploy's answer and the record's conversion).
- **Wrong:** S-COMMIT-02: "a write is refused or failed only when nothing of its move was committed". A repeat under its key is its first commit's own (S-COMMIT-03), and the first try's commit was in the log. But `run_asked_write` (a move, a conditional move, one asked of its record's set) and a granted move (`'g'`) run `converted_first` before `run_write` looks the key up, so a repeat after a deploy commits the record's conversion in its own transaction. When that write, or the commit carrying it, fails, as on a full disk, the whole try fails: the caller's keyed write ends `HandlerFailed`, heard failed { store } (a temper-api caller: 503 `"failed":"store"`), though its move is committed. `run_write`'s own doc already says a repeat is answered from its entry "before anything reads the move, its If-Match or the bundle now serving (S-COMMIT-03)", and a conversion is the bundle now serving's.
- **Reachable in production:** not yet (the lead, about 9:00 pm, 11 November): the route refuses a new version over a deployed one, so no deploy with converters happens. Stream evolve-deploy is wiring that, and this is reachable once it lands.
- **Where:** our code: `run_asked_write` and `MoveMachine::handle`'s `'g'` arm in `crates/temper-kernel/src/commit.rs`, each calling `converted_first` before `run_write`.
- **The fix, ready, not landed:** a caller's write whose key holds its own commit (`repeat_of` gives `Applied` or `Replayed`) is not converted first. It hears its first receipt and writes nothing. A conflict under its key and a new write convert first as before, so a failure there is true of a log that holds nothing of its move. Answering `MoveReply::BeforeItsKey` when `converted_first` fails would not do: after its first put, an `Ok` reply would commit a torn conversion. It lands right after its red shows, with `checks/core-proofs/promises.txt` re-pinned for commit.rs, 49-core-proofs, pre-push and a fresh rule-11 review.
- **Still open, unreachable today:** a repeat whose lookup found its key can still fail after it, on `naming_its_head`'s read of the head at its position. The simulator's `DiskReadsFail` fails every read of a handler's poll, so `LogSoFar::read` fails first and 185's `BeforeItsKey` answers it; no fault the simulator draws fails that later read alone.

## 196. A converter a Quint spec declares never runs: the loader and the kernel write its version in two forms

- **Scenario:** `scenarios/converters/mod.rs`, `a_record_the_version_before_wrote_takes_its_quint_converter`: held-first's counter, then a second version whose Quint declares a converter from the first's hash, loaded through the one loader; red at 056c83ab06 on seeds 0-2, every counter reading `doubled` 0 after its bump under the second (`scenarios/converters/RED.md`).
- **Found at:** main d30f34746.
- **Found by:** (e) reading, by stream evolve-deploy while wiring a version over a deployed one.
- **Wrong:** a converter's `from_version` names the version it converts from. The loader lowers a spec's `from_version` literal to the hash's own 32 bytes (`crates/temper-quint/src/lower_app.rs`, `literal_hash` and `hash_from_hex`). The kernel compares it with the bytes of the hash's hex text, 64 of them (`crates/temper-kernel/src/commit.rs`, `LogSoFar::fold_commit`: `converter.from_version.as_slice() == commit.bundle.as_bytes()`, where `commit.bundle` is a `String`). The two never match, so no converter a spec declares runs, and a record it should take is read under the new version unconverted (L2-167's silent strand). `scenarios/kernel/deploy-one-node` converts only because it builds its IR in Rust with the hex text's bytes (`FIRST.as_bytes()`).
- **Where:** our code: the loader and the kernel.
- **Fixed:** the kernel reads which converter takes a record through one function, `converter_of` in `crates/temper-kernel/src/commit.rs`, which decodes the bundle hash's text a commit or checkpoint names and compares those bytes with `from_version`, as the loader and the evolution check hold it; the fresh fold (`LogSoFar::fold_commit`) and the fold from a checkpoint (`commit/checkpoint.rs`) both call it. The gate's note that no converter runs (`CONVERTERS_DO_NOT_RUN`) is gone. `scenarios/kernel/deploy-one-node`, which built its converter with the text's bytes, is no longer on main.

## 197. Admission's vacuity named a move by its name alone, so a type's live move was refused as dead where another type declares a move of that name

- **Scenario:** none; the red is `checks/85-vacuity-and-seeds` on three new fixtures in `checks/vacuity-and-seeds/`, each with two record types declaring a move of one name (decision 191 (o)). At 25aeec0bc on ws-3 it failed for `two-adds-one-dead.qnt`, refused naming `add` and the shelf's search, whose `add` is live, and for `two-adds-both-live.qnt`, both live and refused the same way. At a388dd691, after the first fix, it failed for `two-fits-past-budget.qnt`, whose shelf's search stops at its budget: the basis said "refused as a checker defect: ActionNotNamed" (the review of 98e3a2643, finding 1).
- **Found at:** main 1e9689abe.
- **Found by:** (e) reading, by unikon-count-2 recounting UniKon's ports: 12 apps were refused at admission with "action Add has no enabling state".
- **Wrong:** our code. The explorer's facts listed each action by its bare name (`facts_of` in `crates/temper-admission/src/explore_app.rs`), so a report's `never_enabled` held names, and `actions_never_enabled` (`crates/temper-check/src/vacuity.rs`) matched it by name. A search over one type's set, in which the other type's move of that name never fires, listed that name as never enabled, and the match marked this type's live move dead too. Moves are named by (type, name) on main since kernel-names (8b8f0b7d8, S-IR-05); the explorer and vacuity weren't moved.
- **Where:** `crates/temper-admission/src/explore_app.rs` and `vacuity.rs`, `crates/temper-check/src/explorer/search.rs`, `crates/temper-check/src/loader_checks.rs`, `crates/temper-check/src/obligation/sorted_terms.rs`, `crates/temper-check/src/sheet.rs`, and `SeedStepError::NeverEnabled` in `crates/temper-ir/src/errors.rs`.
- **Fixed:** in the push that adds this entry. The explorer names an action by its name, or where another type declares a move of that name too, by its name and its type (`action_label`), in its actions, its branches and its printed input bounds, so `never_enabled`, the union across reports and what vacuity matches each name one move. A search's end names its action by the app's name for it, which the step gives beside the label (`ExploreStep::action_name`, since ac020c024: before it, the name was read back out of the label, which `checks/49-kernel-generic` refused), so a search stopped by a shared-name move's assignments names the move and is no checker defect; that one report line names it without its type, and admission's basis line beside it names it by its type. The refusal names the type then. The other matches of a move by its bare name in admission, temper-check and the explorer that were found: the loader's format-text inputs are keyed by type, name and key; the solver's input constants by type too; the sheet and the vacuity basis name a shared move by its type; a short-lived reply's wire hint, whose `destroyed_by` names a move by its name alone, is refused when two types declare that name, failing closed. The loader's `action_of` and `action_in_actor` look a move up by (type, name) and read the bare name only to choose a refusal's words. Not covered by a fixture: the authorizer mark's refusal, the format-text and solver keys. A move `x` beside one named `x_refused` still gives two branches of one name, as before this change.

## 192. The skin's generator wrote Quint that the pinned Quint refuses where a Msg of one variant names a move of another record's Do of more

- **Scenario:** none; the red is `checks/49-quint-skin` on three fixtures: `checks/quint-skin/forms/minted.qnt` as it was at b8c70c75b (the desk's and the shelf's `Msg = DoWrite({ line: int })`, the note's `Do` of `write` and `rewrite`), and `checks/quint-skin/apps/two_way_entry_first.qnt` and `two_way_note_first.qnt`, an entry and a note that message each other, each `Msg` of one variant naming a move of the other's `Do` of two or three, in both module orders. At c4dcfa794 on ws-3 it failed for exactly those three: "v2 takes it whole and Quint refuses it: Couldn't unify row and empty".
- **Found at:** work/made-ids-minted 59b68bdd1, where 49-quint-skin's Quint refused app_minted.qnt. The generator's `Do<Action>` labels are older.
- **Found by:** (e) a check that is not DST: `checks/49-quint-skin`'s cross-check with the pinned Quint, then probes on ws-3 (made-ids-2's probe2 and probe3; made-ids-3's probe4).
- **Wrong:** our code, the skin's generator. Quint 0.33.0 types the constructor of a sum of one variant as a sum of more variants with that label and payload declared before it, in a module it doesn't import (probe4: `type N = X(int) | Z(bool)` before `type M = X(int)` and `v: M = X(1)` is refused; with M's payload `str`, with M first, or with both of more variants, it passes). The generator names each of a record's moves `Do<Action>` in the `Do` it writes, and a sender's `Msg` names the move it sends by that label with the move's input, so a `Msg` of one variant after its receiver's `Do` of two or more was refused, and two records that message each other were refused whichever came first. v2 read each whole, so the skin took files its cross-check fails (S-IR-02: Quint's tools read the file as it stands).
- **Where:** `write_record_part` in `crates/temper-quint/src/generate.rs`.
- **Fixed:** in the push that adds this entry. Where a label of a record's `Do` is one another module's sum declares too, in its authored part or as the `Do` the generator writes for it, and one of the two sums has one variant and the other more, that `Do`'s variants are `<module>_Do<Action>`, and a `pure def Do<Action>` makes each, so the authored part reads as before; either module order counts. Over the 438 tracked `.qnt` files, the generator's text at the fix is byte for byte what it was at c4dcfa794 for 423 (344 texts and all 79 refusals), and each of the 15 that change has such a label: the three fixtures, `scenarios/suite/apps/relay.qnt`, `checks/one-meaning/bells.qnt`, `checks/authoring-pilot/apps/leave/spec.qnt`, `checks/moves-by-type/three_types.qnt`, `checks/quint-skin/forms/sender.qnt`, three `checks/quint-skin/refused/own_id_*` files, `checks/vacuity-and-seeds/two-fits-past-budget.qnt`, and `scenarios/kernel/quint-apps/texts/` errands, messengers and tallies. Every file reads, or is refused, as it stands the same at both. `quint typecheck` (0.33.0, ws-3, in a scratch run not kept in this repo) refused the old text of 9 of the 15, `Couldn't unify row and empty`: the three fixtures, relay, the leave app, errands, messengers, tallies and `own_id_in_a_message.qnt`; it takes the new text of all 15, and took both texts of the other 6. Each of those tree apps carries no marked part, or one v2 refuses as it stands (`GeneratedPartDiffers`), so 49-quint-skin never gave Quint the text the generator writes for it. Not reached: two authored sums of that shape (probe4's q4 is one), as the generator writes neither.

## 199. The explorer reported a make if missing with no applied path that finds its record there as a refused send

- **Scenario:** none; shown by a probe (a scratch run, never pushed): the production loader and the explorer's search (`explore_rules`) on two apps. In `there3.qnt` a box makes its item if missing with no path for any outcome and may ask again; in `there4.qnt` the make names only a refused path, `on_miss`, the item takes every make, and a rule says a box never misses. At main 980f3e53c on ws-3, `there3.qnt`'s search of the sends of Item and Box ended `SendRefused`, its run start, make, make, then the two makes delivered, the second finding the item there; `there4.qnt`'s `a_box_never_misses` ended `Broken`.
- **Found at:** work/made-ids-stand-in b3533ff48, whose probe log (made-ids-2's probe-there2: a refused send after start, make_ok, make_ok and both makes delivered) the review of 1563dfcdb read as this; shown on its own at main 980f3e53c. The flaw is older.
- **Found by:** (e) reading: the review of 1563dfcdb's cache-key fix (run/reviews/work-made-ids-finds-there-1563dfcdb.md), then the probe.
- **Wrong:** our code. The made-records model (decision 146, `models/kernel/stateright/made-records`) says a make if missing on a record that is there is told it is there and writes nothing; it is no refusal, and it goes back by its applied path. The explorer's queued row held a make if missing only as `on_there`, the applied path it names, so `finds_its_record` (`on_there.is_some()`) took a make if missing that names no applied path for a plain message. When it found its record there, the step marked a refused send where the make has no refused path (S-WORK-12: a send with no path claims none), and where it names a refused path, it went back by that path, so a rule that holds was found false.
- **Where:** `QueuedRow` and `finds_its_record` in `crates/temper-admission/src/explore_app.rs`.
- **Fixed:** in the push that adds this entry. A queued row marks a make if missing by a flag of its own, `if_missing`, in place of `on_there`; one that finds its record there is no refused send and goes back by its applied path alone, none where it names none. The pending's key reads the same answer (`finds_its_record`), so it holds the records for such a row too. At cff733228 (this fix on 980f3e53c), the probe's two searches end `RanOutOfBudget` with no refused send, and `a_box_never_misses` is not found broken.

## 219. A module source that branched on `cfg!` was proved for the host and built for wasm32, so a node could run a branch Verus never proved

- **Scenario:** none; `checks/49-module-proofs`'s refused cases (`checks/module-build/proofs.rs`): a module whose call is `if cfg!(target_arch = "wasm32") { Some(-1) } else { Some(1) }`, under a contract that its answer is at least zero. Red at a289a6cfa on `work/module-cfg`: "Verus's step let through a branch on the target it is built for".
- **Found at:** main 6d354b0b5, by an audit of what the repo claims (13 November), which read it and could not settle it; settled the same day by a run of the pinned Verus 0.2026.10.26 and rustc on ws-2 (not kept in the repo). Verus verified such a source, "2 verified, 0 errors", and its build for wasm32 answered -1 (the built function's LLVM IR is `ret i64 -1`). The code is older.
- **Found by:** (e) reading, an audit or a check that is not DST.
- **Wrong:** S-MODULE-08: admission proves a module with Verus and builds it with the pinned rustc, from one source, and `module_source_text` said that what Verus proved is what rustc builds. Verus runs for the host (`--crate-type=lib`, no target), where `cfg!(target_arch = "wasm32")` is false, and rustc builds for `wasm32-unknown-unknown`, where it is true. A module source may hold no attribute and none of `TRUST_ESCAPES`' words, and `cfg` was not one, so such a module was admitted with its contract proved, and a node running it would answer what its contract rules out.
- **Where:** our code: `crates/temper-admission/src/modules.rs`, `TRUST_ESCAPES`, which `module_source_refusal` reads.
- **Fixed:** in the push that adds this entry. `cfg` is one of `TRUST_ESCAPES`' words, so such a source is refused by name before Verus runs (`ModuleStepFailed::Names("cfg")`). A cfg attribute and `cfg_attr` were refused already, as a source holds no attribute, and the check now has a case of each. `cfg` in a comment, in a string or inside a longer name (`cfg_value`) still passes, since the refusal matches whole words, and the check has a sound source that says it so. An author's `global size_of usize == 8`, the other form that reads the target, is taken by Verus, and the wasm32 build then stops (E0080, "does not have the expected size", in the same run), so admission refuses it already. The plant is the plant writer's, under `plants/S-MODULE-08/`.

## 220. A module source that branched on `line!()` was proved at the line Verus reads and built at another, so a node could run a branch Verus never proved

- **Scenario:** none; `checks/49-module-proofs` (`the_place_is_not_read` in `checks/module-build/proofs.rs`). It reads the line a source's branch sits at in the proof file Verus reads and in the build file rustc builds, around a sound source of the same shape, and sets the branch's bound between the two. Red at 321f22437 on `work/module-places`: "Verus's step let through a branch on line!(), which Verus reads as 13 and rustc builds as 157", with the source `if line!() < 157 { Some(1) } else { Some(-1) }` under a contract of at least zero. The same run admitted a branch on `column!()`; branches on `file!()` and on `module_path!()` were not admitted.
- **Found at:** main 7c6b079ee with 219's fix (be35c29e6 on `work/module-cfg`), by the lead's reading of that fix, 13 November. The code is older.
- **Found by:** (e) reading, an audit or a check that is not DST.
- **Wrong:** as 219, S-MODULE-08: the generated text around a source differs between the proof file and the build file, so a macro that reads where the source sits gives each its own value. `line!()` did, and Verus proved the branch for line 13 while the module built for a node runs line 157's. `column!()` reads the same in both today, since the source starts a line of its own in each; `file!()` and `module_path!()` name each file and crate apart.
- **Where:** our code: `crates/temper-admission/src/modules.rs`, `module_source_refusal`.
- **Fixed:** in the push that adds this entry. A source may not call `cfg!`, `line!`, `column!`, `file!` or `module_path!` (`PLACE_MACROS`): each is refused by name where its word is followed by `!` and a delimiter, and wherever a `use` item names it, from its `use` to its `;`, so none is called under another name (the rule-11 review of 2a11f2a08 found `use core::cfg as c;` with `c!(target_arch = "wasm32")`, and `use core::{line as here};` with `here!()`, each admitted at 2a11f2a08: red at b1b7ae4a8). A module source may still hold a `use` item, as most of the ports' do (`use core::str::FromStr`). As names they are free, so a variable named `cfg` or `line`, or one compared with `!=`, passes, where 219's fix had refused `cfg` as any word; the check holds a sound source of each. The check also holds what 219 rested on: a source's own `global size_of usize == 8` proves and then stops rustc's build for wasm32.

## 221. temper-source pinned a commit's id with the bytes a replace ref put in place of its tree

- **Scenario:** none; `checks/44-serve-app-source`, through `tools/first-run/source.sh`: after the source pins main and main moves, a replace ref in the bare git directory puts main's new tree in place of the pinned commit's (`git replace <pinned>^{tree} main^{tree}`), and the source resolves the pinned commit again. Red at b89fe0b37 on `work/main-green-git-replace` (ws-8): "with a replace ref of its tree, the pinned commit gave other bytes: claimed 4b9730266ba8…, main's new commit 4b9730266ba8…": the pinned commit's id came with main's new commit's bundle.
- **Found at:** main 517d092e6, by the rule-11 review of temper-source's row in docs/TRUSTED-BASE.md (run/reviews/work-main-green-core-pins-f87125418.md, finding 1), 13 November, which showed it with temper-source's own git arguments in a scratch git directory. The code is older (de1dac1ea).
- **Found by:** (e) reading, an audit or a check that is not DST.
- **Wrong:** decision 190: an app source resolves a ref to a pinned ref, whose id is immutable, and that id's bundle bytes. git applies a directory's replace refs (`refs/replace/`) to `ls-tree` and `cat-file` unless told not to, and temper-source did not tell it, so a directory holding one gave other bytes, files no commit of that id holds, under the id it pinned. Admission judges whatever bytes the source says, so nothing unadmitted could be installed, but the pin named a commit whose files were not the ones installed.
- **Where:** our code: `crates/temper-source/src/bin/temper-source.rs`, `GitDirectory::ran`.
- **Fixed:** in the push that adds this entry. `GitDirectory::ran`, the one place temper-source runs git, passes `--no-replace-objects` and `-c core.useReplaceRefs=false` before every command, so git reads each object as stored (the setting since, by git 2.41's source, a git before 2.42 turns replace refs back on under it; the rule-11 review of b82c4c831 read that source and ran no older git). The check also holds that the replace ref was made, so the step can't pass judging nothing. docs/TRUSTED-BASE.md's row says so.

## 206. A rule bound once over a group's root read as one actor's though it reached another root record through a field that held its id

- **Scenario:** `checks/49-paths-nothing-else-runs` (`checks/paths-nothing-else-runs/paths.rs`), on the whole-form fixture's IR: Order bound once as o, with its total read through a lookup of Order keyed by a field of o's (`orders_through_a_field`), beside Order looked up by o itself and Item by a child's id made from o. Red at 680b0f744 on `work/unikon-features-206`: `reach_of` gave `OneActor`, and `verdict_of`, unproven, runtime-enforced; the review's four, red at 57c9bc260; a child two steps below the bound id, red at af767ea48. These cases, with 205's, now run in `checks/43-rule-reach` (`checks/rule-reach/reach.rs`), moved unchanged so the plants name a check that covers S-VERIFY-03.
- **Found at:** main e93126f26, by the rule-11 review of 205's fix (a review kept in the build records), 12 November. The code is older.
- **Found by:** (b) reading; then shown by the check.
- **Wrong:** S-VERIFY-03 and S-VERIFY-06, as in 205: a safety rule is runtime-enforced only where its reads stay inside one actor, and the runtime checks a cross-record rule on one actor's tables, where another order a field names is not there to read. `reach_of_tables` counted binders and keys read, but not what a lookup was keyed by.
- **Where:** our code: `crates/temper-check/src/obligation/questions.rs`, `reach_of_tables`.
- **Fixed:** in the push that adds this line. A rule over one group's tables is one actor's only where one binder ranges over the root's keys and every other read of a table is a lookup of a table written in place whose key is exactly as many ChildId steps over that binder's id as the table is parents below the root: the root's table by the id itself, a child's by one step, a grandchild's by two (`count_binders_over` gathers the reads, `reach_of_tables` judges them). Any other read, a lookup by a field's value, by another type's id or by a chain of another length, or of a table reached through an `if` or a `put`, or a count or a sum (205), makes it across actors. The check holds each (`orders_through_a_field`, `orders_through_a_choice`, `orders_through_a_put`, `orders_by_a_child_id`, `items_by_the_root_id`, `items_two_steps_below`; the last five from the rule-11 reviews, a review kept in the build records and its delta), with Order by its own id and Item by a child's id one step below it one actor's. A record's own liveness rule reads one record and no table, so it stays one actor's by its form. A childless root stays across actors, as before.

## 205. A count or a sum over a group's records, with no binder over its root, read as one actor's, so an unproven one would be held only to each actor's own records

- **Scenario:** `checks/49-paths-nothing-else-runs` (`checks/paths-nothing-else-runs/paths.rs`), on the whole-form fixture's IR: the shop's `item_count`, `large_item_count` and `item_total` count, count where, and add up every order's items (Item is Order's child), and rules built on that IR bind a childless root once, count it, bind Order once and bind Item's keys alone. Red at 1554b05ce on `work/unikon-features-205` (first shown at 5b06ea629 on `work/unikon-features-liveness`). They now run in `checks/43-rule-reach` (`checks/rule-reach/reach.rs`), moved unchanged with 206's.
- **Found at:** main e93126f26, by reading, from the liveness scoping (12 November). The code is older: `reach_of_tables` counted only binders over the root's keys.
- **Found by:** (b) reading; then shown by the check.
- **Wrong:** S-VERIFY-03: a safety rule is runtime-enforced only where its reads stay inside one actor, and a cross-record rule covered by nothing is refused. `reach_of_tables` read a rule over one group's tables as one actor's whenever no more than one binder ranged over the root's keys, so a count, a sum, or a binder over a child's keys alone, with no binder at all, came to `OneActor`. Unproven, such a rule would be runtime-enforced, and the runtime checks a cross-record rule on one actor's tables (S-VERIFY-06, `gets_a_check`), so each order would hold only its own items to the count. The fixture's counts are true and proved, so no verdict on main was wrong; a false or unproven count would have been.
- **Where:** our code: `crates/temper-check/src/obligation/questions.rs`, `reach_of_tables`.
- **Fixed:** in the push that adds this entry. A rule over one group's tables is one actor's only where one binder ranges over the root's keys and no table's keys are read otherwise (`count_binders_over` counts both); anything else is across actors. The check holds the shop's three counts across actors, Order bound once one actor's, and Item's keys bound alone across. A childless root bound once stays across actors, as on main: making it one actor's would let a rule that reaches another of its records through a field holding that record's id read as one actor's (the review, kept in the build records), which is DST findings 206 for a root with children already.

## 202. With requests in flight together, every move's shell asks the one cluster log first, so a fault on it answers all of them 503 and none reaches its record

- **Scenario:** the suite's storm, `a_storm_holds_every_invariant`, on `work/dstp-B-concurrent-front` (the concurrent front: up to the seed's FLYING requests in flight at once at the nodes' fronts), seeds 2 (FLYING 8) and 7 (FLYING 4): "the audit (S-LOG-02, S-COMMIT-02; ...): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 0, reads: 0, unjudged: 379 }" (seed 2; seed 7, 278 unjudged).
- **Found at:** 619cd9364 on that branch, over main ebffd6aee, at opt-level 0 on ws-9; the code it meets is main's.
- **Found by:** (a) DST, with the seed's own faults: partitions, crash-restarts, listeners that hold their callers, drawn per seed (decision 191 (a)), meeting requests in flight together. Traced with scratch tallies over 619cd9364 (never pushed; run/logs/dstp-B/concurrent-tally-*.log in the records): at seed 7 the front answered 31 of the storm's 35 moves `503 unavailable` before its shell asked the record at all, and the other 4 `401 no_credential` (callers with no credential, as the storm sends); every move's shell asks the cluster log first ("no scope" in the tally) and then its tenant's platform log, and 105 of the 163 asks of the cluster log ended with no reply: 21 `NeverRan(BudgetUsed)`, a node's listener holding its callers to their deadline (`Sim::told_while_held`, as temper-api's `not_ready`), 28 with no connection, 31 the caller's node dead, 18 the connection broken. At seed 3, which passes at FLYING 4, 13 of 99 did. Seed 2 likewise: 23 moves answered 503 with no ask of their record, 8 `503 unknown`, and the 9 asks that reached a record all ended with no reply.
- **Wrong:** nothing that SPEC states, so it is held for Sesh as a property, not a bug. Each answer is true: a 503 says to try again, and each caller does, under its key, by the one client's rule for 60 s. The quiet phase would ask each again once the faults stop, but it does not run on a seed whose audit floor failed (`a_storm` in scenarios/suite/mod.rs), so that these moves go through once the faults stop is not shown here. But every request needs the cluster log's holder before anything of its own, so a fault on that one actor, or a node holding its callers, fails every request in flight there at once, and a storm whose moves are in flight together under such a fault commits nothing. On the seeds 0-63 of 619cd9364, 25 of the 37 seeds with two or more requests in flight held no receipt after the storm, against 3 of the 17 that drew one (8, 20 and 43, which fail so on main too, with the same traces).
- **Where:** production's shell (`crates/temper-api`), which asks the cluster log and the tenant's platform log before a move's record; and how a node's listener holds its callers while it isn't ready (`Sim::held_at_its_node`, after temper-api's `not_ready`).
- **Not fixed:** for Sesh to judge (the lead, 12 November): whether a node may answer a move from what it last heard of the cluster log, or the storm's callers should spread their requests. The storm keeps the seeds it fails, in `scenarios/suite/RED.md`'s "The storm committed nothing"; nothing in the storm steps around them.
- **In part (step 1, the lead's call; ClusterScope by the lead's reading of decision 198 (b)):** `work/cluster-pairs` @ 918c1b220, on main since. A node keeps, for its life, the cluster log's found claim of a tenant's pair, at the position it was read at (`caller::NodeClaims`, under a cluster scope that checks/48-scope holds to it), so once a node's process has heard a pair's claim found, its authorizer no longer asks the cluster's log of that pair (a first ask that fails is asked again, and a pair no tenant claimed is asked every time). Nothing of a tenant's log is kept: the binding, the standing and the app are still read live on every request, so that log is still each tenant's one point of failure. Design and its safety trade-off: run/unit-notes/finding-202-design.md in the records; review run/reviews/work-cluster-pairs-918c1b220.md. No red is shown yet: the written schedule that cuts off only `cluster-platform`'s holder while moves are in flight is another author's, and not on main.
- **In part (step 2, decision 200; the claimed tenant's scope by the lead's reading of it):** `work/tenant-window` @ 821cf7144. A node also keeps its tenant platform log's found answers: the binding, the standing and the app. It keeps them only for the tenant of a claim it keeps, and stamps each with when the node heard it, on the node's monotonic clock. It answers from a kept one only while temper-host's `heard_within_the_window` says it was heard within the 10 s window. A write, a refusal or a Gone heard from that log ends what was kept of it before, and an answer read before that end is not kept after it (`caller::HeardOfTheTenant`, under the tenant's scope). The red seeds were traced at the tip with scratch prints (c56a14c76 and 642b58a63, never pushed; run/logs/tenant-window/ in the records):
  - Seed 1 still fails the audit's floor, at transition 37119; main cd80dd9cb fails it at 36209. Of its 137 tries, 87 were answered `503 unavailable`, 9 `503 description_not_held`, 24 200, 10 404, 6 403 and 1 422.
  - The 87 unavailable tries stopped at: the cluster log 34 times (30 at the claim), the tenant's log 37 times, the control actor 13 times and the record once. Two more stopped at a write's read-back. Only 7 of the tenant's log's 37 were re-asks of a fact heard more than 10 s before.
  - The claim is asked that often because the nodes reboot: 38 times over 4 nodes in seed 1, so 137 tries met 42 lives. Each life starts with nothing kept, as a process does. The front dropped none of the 287 platform replies it heard.
  - Seed 1 could not meet the floor even with every ask answered, because its storm never makes a record. Its only 4 moves were the pager's `ask_again` on ids no `ask` made. Three were refused NoSuchRecord and the fourth was answered 503, so no move could commit. That is the storm's mix of moves, not the shell, and the lead gives it to B.
  - Seed 25 still installs nothing, at transition 24248, as at main. Its setup gives up after its one 40-request try while the nodes reboot every few minutes: 32 reboots over 3 nodes. Of its 73 tries, 53 were answered `503 unavailable`, 27 of them at the claim's first ask after a reboot. No tenant fact was past the window. The lead gives this one to B too.
  - Another schedule meets the same 503 class. log-position's scratch run (fd9020f23, never pushed, on ws-3) of `a_fire_on_the_rows_a_new_holder_inherited` at seeds 7 and 12 saw 24 of the waits' 26 asks answered `503 unavailable`, and each cost its try about 60 s of the run's clock. The schedule needs an open and a poke inside the 30 s before a wait's lapse is due. Over seeds 0-88 the waits were installed on only 8 seeds, and no try placed the race (scenarios/suite/RED.md on work/log-position; run/unit-notes/log-position.md in the records).
  - No red of the window itself is shown. The independent plant writer's written schedule, which cuts off a tenant's log while moves are in flight (`moves_go_past_a_cut_off_tenant_log`, work/tenant-log-red @ fa2846fef, off main), placed no race at seeds 0-15 on main or on step 2. Most of its seeds installed no counter under the faults, so it is not landed (run/unit-notes/suite-coverage.md in the records).
  - Seed 2 red then green, against main with B's audit fix (12d937200), fresh runs in one ws-run and one log (run/logs/tenant-window/red-green-seed2-12d937200-edb5c928d.log in the records). At 12d937200 it fails the audit's floor at transition 27492: `Judged { receipts: 0, refusals: 6, reads: 248, claim_nothing: 11, unjudged: 194 }`. At edb5c928d, this step with 12d937200 merged, it passes (trace 9672361f81b7001d), and its audit judged 4 receipts.
  - The storm over audit A's 15 seeds (0-3, 5, 8, 9, 13, 14, 18, 22, 25, 27, 34, 61), at 12d937200 and at edb5c928d, in one log (run/logs/tenant-window/storm-tally-12d937200-edb5c928d.log). The counts come from a scratch print applied to both and never committed (storm-tally-scratch.patch beside it).
    - At 12d937200: no seed passes, 12 install nothing, and 1, 2 and 27 fail the audit's floor. 3,774 of 4,035 front answers are 503 (93.5%). 3 seeds install an app (3 apps in all). 205 of 1,003 install requests go through, and no client write commits.
    - At edb5c928d: seed 2 passes, 11 install nothing, and 1, 3 and 27 fail the floor. 3,981 of 4,399 front answers are 503 (90.5%). 4 seeds install an app (21 apps in all). 338 of 1,202 install requests go through, and 4 client writes commit, all at seed 2.
    - 8 of the 15 (8, 9, 13, 14, 18, 22, 34, 61) run the same at both, transition for transition: none of their tries met a tenant fact the node had heard within the window.
- **C-05 after step 2 (the lead's call):** `work/claim-by-stage`. Step 1 left 49-kernel-generic red, and step 2 carried it: the kernel compared an actor's name with the literal "cluster-platform" to tell the actor name encoder's first ask. Now the actor name encoder's first ask is known by its stage (`VerifyingAsk::asks_whose_issuer`), which the shell hands to `NodeClaims` (`Asking::asks_whose_issuer`, in `asked_or_kept`). checks/48-scope holds those three fns whole (`CLAIM_ASK_FNS`), so which ask's answer a node keeps for its life is in text the check holds. Left for a later landing, from the review of 8e32dc21a: hand `NodeClaims` the actor name encoder's `VerifyingAsk`, or a value the kernel makes from it, in place of the actor, the body and a bool, so the three can't come apart.

## 204. A give of a grant its holder already holds was written as a second row and answered 200, where SPEC's reading says it changes nothing and is refused

- **Scenario:** the suite's storm, `a_storm_holds_every_invariant`, on `work/dstp-B-suite-grants-2` (B's grant step: the platform gives and takes an approver, or an undeclared role, through the front), seed 40 at transition 13084: `POST /tenants/<t>/apps/<a>/grants {"issuer":..,"subject":"person-1-of-<t>","approver":true}` was told 200 at a position, where the front had told the platform before that person 1 held that approver grant.
- **Found at:** 27b9e2383 on that branch, over main 393cb08de, at opt-level 0 on ws-10 (trace 5791c42549315103; run/logs/dstp-B/grants-green-40-63.log in the records). The code it meets is main's.
- **Found by:** (b) DST, with no fault needed: two gives of one approver grant to one person, the first told 200. The grant step's review (run/reviews/work-dstp-B-suite-grants-2-d73f35adf.md) read it in the code first: `give` in crates/temper-kernel/src/control.rs asks `refuses_giving`, which refuses only an erased holder or a grant the bundle can't give, and never whether the holder holds the grant already.
- **Wrong:** S-POLICY-03, as Sesh read it (decision 157, from the `grants` model): "giving a grant its holder already holds changes nothing and is refused as no change, rather than written as a second row". The kernel writes the second row and the platform is told the grant was given.
- **Where:** our code: `give` and `refuses_giving` in crates/temper-kernel/src/control.rs; and temper-api's grants routes, whose outcomes (`GRANT_OUTCOMES`) name no refusal for no change, so the API had no answer to give for it until the fix.
- **Fixed:** by owners-kernel at 16aab258c, on main in e93126f26: `refuses_giving` refuses a give of a grant its holder holds, as given, as `ControlRefusal::NoChange`, which temper-api answers 422 `no_change`. `grants_held_as_told` (scenarios/suite/inv_grants_told.rs, main 1a7461577) holds it: a no_change refusal of a held grant keeps it held, and a give committed while it is held breaks. Red: storm seed 40 breaks grants_held_as_told at a61827266 on `work/dstp-B-grants-told`, at transition 19556 (B's run on ws-10, run/logs/dstp-B/grants-told-green-a61827266.log in the records), and owners-kernel's own run there on ws-8 broke the same. Green: owners-kernel reports seed 40 passes at 7b44199f6, a61827266 merged with 16aab258c, on ws-8; that run's log is not in the records, so the green is its word. Both ran a61827266's invariant, not main's. At a6e228cd0 (the same branch with main 63b44c207 merged and no fix; run/logs/dstp-B/grants-told-green-a6e228cd0.log), seeds 23 and 40 fail the audit's floor at its look after the storm (finding 202's class) with no repeat give committed, so neither reaches it.

## 207. A node's first start ended with the platform issuer unrecorded, so the node served and refused the platform as an unknown issuer

- **Scenario:** the suite's storm, `a_storm_holds_every_invariant`, seed 109, on main at 1a7461577 (ws-3): `POST /tenants was refused: 401 {"code":"unknown_issuer"}`, the platform's first install request, under the issuer every node is configured with. The claims schedule (`two_waiters_keep_their_order_through_a_takeover`, on work/claims-land at f3b5bb581) fails seed 109 the same way, at transition 494, 24.6 s into the run.
- **Found at:** claims-land's seed search for the claims schedule at 96-127, on 12 November. Traced on two scratch prints over f3b5bb581 that are never pushed (9ef7366dd and 199af1ee9 on scratch/claims-land-109-trace): the cluster log, and each node's first start as the simulator drives it.
- **Found by:** (b) DST, with a clock fault. What the trace showed:
  - Node 3 asked the cluster log to record the platform issuer at 336 ms, and heard no answer, with its wall clock at 30,181 ms and its monotonic clock at 16,848 ms (its wall ran ahead).
  - `FirstStart::heard` set its next ask for the wall clock's 31,181 ms. temper-host's `Starting::next` then waited `BOOT_ASK_AGAIN` (1 s) on the monotonic clock.
  - When the wait ended, node 3's wall clock was back at 18,067 ms, so `FirstStart::next_ask` had nothing to ask yet. Since the start had already waited once, `Starting::next` took that as nothing left to do and ended the start, with no issuer recorded. Node 3's program opened its listener's ready.
  - Node 3 then held `cluster-platform` at epoch 4. Its log held no commit, and the bucket held only snapshots of no commit. So the platform's `POST /tenants` read no platform issuer (`PlatformRefusal::NoSuch`), which `heard_whose` in crates/temper-kernel/src/caller.rs answers as `CallerRefusal::UnknownIssuer`, a 401.
- **Wrong:** S-CLUSTER-02. A cluster's very first start records the platform issuer that operator configuration names. Here a node's first start ended without recording it, and the node served. Every platform request it took was then a definite 401 for an issuer it was configured with. SPEC's Avoids names this as "a fresh routed-mode Temper that never provisioned its boot tenant, so every call got 401". It is also S-COMMIT-02's class: what the node can't tell yet is answered as a refusal, where it should be a 503.
- **Where:** our code:
  - `Starting::next` in crates/temper-host/src/start.rs ends the start (`done`) whenever, after one wait, `FirstStart::next_ask` has nothing to ask. It does so even while `FirstStart` is still waiting to ask again.
  - `FirstStart::heard` in crates/temper-kernel/src/start.rs sets `ask_after_ms` on the node's wall clock (`ProgramSeam::now_ms`, the wall clock in temper-serve and in the simulator).
  - The wait runs on the monotonic clock in the simulator, and as a sleep in temper-serve (`Node::wait_ms`). So a production node whose wall clock steps back during that wait ends its start the same way.
- **Fixed:** by main-green at f860f352d. `FirstStart` keeps no time now. An ask that came to nothing holds the next one until the node's own wait to ask again (`BOOT_ASK_AGAIN`, the monotonic clock in the simulator and a sleep in temper-serve) is told as passed (`NodeStarts::waited`). `Starting::next` is done only once `NodeStarts::owes_an_ask` says the start owes the log no ask, so it no longer waits one more `BOOT_ASK_AGAIN` after the log answers with its issuer. Serve and the simulator both drive this one `Starting`, and the platform-tie model drives `NodeStarts` as before: the one time it passed for each boot fed only `ask_after_ms`, so it passes none now.
  - Red: storm seed 109 at 3137156d1 (main 89b91e419 with this row), on ws-7: `POST /tenants was refused: 401 {"code":"unknown_issuer"}`, trace ffb09fa31c669ee5 (run/logs/main-green/207-seed109-red-3137156d1.log in the records).
  - After the fix: seed 109 at f860f352d, on ws-7, has no 401. It runs to transition 117597 and fails as the suite's known class (scenarios/suite/RED.md, "Nothing installed under the seed's faults"): `160 requests, 6 through, 8 still to go (next Some(App(0, 1))), the last answered 503`, trace 072c762261670ee7 (run/logs/main-green/207-seed109-green-f860f352d.log). So seed 109 is still red, for that class's reason.

## 208. What the kernel says a commit range asks was a write under no key, though it reads an actor's commits and changes nothing

- **Scenario:** the suite's storm, `a_storm_holds_every_invariant`, on `work/dstp-B-reads` at 0dfe204f6 (B's read step: a person reads one of its tenant's apps through a node's front, by production's GET routes, a record's `$commits` among them), seeds 3 and 4: `grants_reach_in_time` broke at transition 31173 (seed 3), "...-Page-r6 answered by node 1: it is a write in a form this file doesn't judge, so it can never be judged", and at 26841 (seed 4) the same of a Wait record.
- **Found at:** 0dfe204f6 over main 1a7461577, on ws-9 (run/logs/dstp-B/reads-0dfe204f6.log in the records). The code it meets is main's.
- **Found by:** (b) DST: a GET of a record's `$commits` through a node's front; that no fault is needed for it is read from the code, not shown by a run with none.
- **Wrong:** `temper_kernel::asks::Asks::of` is the kernel's own statement of what a request asks of its actor (finding 177). The `$commits` route's ask of the actor is a `CommitRange` (b'G', crates/temper-kernel/src/chain.rs: an owner's read of a range of the actor's commits, S-LOG-07, S-READ-03), which changes nothing, and `Asks::of` had no arm for it, so it read as `UnderNoKey`, a write. So production's shell took it for a move (`is_of_a_move`, crates/temper-api/src/shell.rs) and told its node it heard one, which temper-serve only logs; the suite's audit sent it to its write rules, which count it unjudged as naming no key; and grants_reach_in_time, which fails closed on a write in a form it doesn't judge, broke on a read (inv_policy's `judge_heard` fails closed the same way by its code; no run here shows it).
- **Where:** our code: `Asks::of` in `crates/temper-kernel/src/asks.rs`.
- **Fixed:** this push. A commit range asks nothing, as a read of a record and a page of its history do. Red then green: at 0dfe204f6 seeds 3 and 4 break as above; with only this line added (scratch dd3366f0f, which also prints each read's answer on stderr; run/logs/dstp-B/reads-208-fix-dd3366f0f.log), seed 4 passes (trace 67269acf387655bf), and seed 3 runs past the step it broke at to the audit's floor at transition 59015 (finding 202's class), so grants_reach_in_time's last look did not run there.

## 209. A node cut off from its app's control actor keeps deciding callers' requests under the grants it last heard: S-POLICY-04's 10 s window counts from the last ask sent, not the last answer heard

- **Scenario:** `a_grant_revoked_while_its_holder_is_cut_off`, and beside it `a_grant_revoked_while_its_holders_wall_clock_steps_back`, the same race with the cut-off node's wall clock stepped back during the cut (scenarios/suite/grants_cut_off.rs). Each installs the guarded counter by the storm's own setup with the seed's faults held, and begins them before its first try (`Run::start_set_up_before_the_faults`, decision 207), so every try is under the faults. Set up under the faults from the first step instead (grants_wait.rs's `run_of`), the first schedule at seed 1 at 2968bd8ec (main 3608afaee with the schedule) on workspace-temper-v2-2 never reached the race: "nothing tested: nothing installed under its faults: seed 1's setup made 1 tries at the install path, each of up to 80 requests, and installed no app of the schedule's own through the front, so no caller asked anything of one: try 1: 80 requests, 35 through, 12 still to go (next Some(AppKey(0, 3))), the last answered 503", transition 107174, trace c37913332520a0d4 (run/logs/main-green/209-red-2968bd8ec.log in the records), and no seed of 1-8 installed it.
- **Found at:** the lead's reading of crates/temper-host/src/grants.rs, on 12 November, from main-green's design note for finding 202 (run/unit-notes/finding-202-design.md, "One difference from grants"). Main 3608afaee holds the code.
- **Found by:** (e) reading. The schedules were written after it, by a red writer working apart from the fix, and DST showed it once their setup ran before the faults (below).
- **Wrong:** S-POLICY-04, until the barrier lands (decision 178): "a node that doesn't hold the app's control actor may decide a caller's request under the grants it last heard for a named window of at most 10 s". `FollowedGrants::due` counts that window from the last ask sent, and an ask that finds no answer changes nothing (`FollowedGrants::heard`). So a node cut off from the control actor's holder, but not from the bucket, keeps deciding under the grants it last heard for as long as the cut lasts, and a grant taken back meanwhile is honoured there well past 10 s. The schedules hold that node to the window. A stop that only a taken-back grant permits, decided permitted on that node more than 10 s after the last answer it could have heard, is a break. The second schedule measures those 10 s on the run's own time, with the node unpaused so that its monotonic clock runs with the run's, never on its wall clock.
- **Where:** our code: `FollowedGrants::due` and `FollowedGrants::before_a_request` in crates/temper-host/src/grants.rs, whose comment says so: "an ask with no answer leaves the older grants in place for that long again". The same comment begins "The node that decides the request may be another, its actor's holder": the window is held only at the node whose authorizer asks before a request (`Sim::asks_before_a_request` asks for the authorizer, `from`), and the record's holder that decides the request asks nothing for it (DST-FINDINGS 181's open case). Placing the race shows why that half matters here. Before a move's record, the shell asks the app's control actor which bundle serves it (`ControlRequest::Pointer`, `heard_app_to_move` in crates/temper-api/src/lib.rs). So under the cut, a move sent to the cut-off node's own front is answered 503 before its record is asked. The cut-off node decides callers' requests only as their record's holder, for requests that came in at another node's front, which is how the schedules send their stop. So the fix holds the window where a caller's request is decided, on its record's holder (`ServedMachine::past_its_window`), and not only at the authorizer that asks, which here is not the node that decides.
- **Red, then fixed:** the red needed the setup before the faults (decision 207). On main's code with the schedules on the shared start (`work/main-green-209-red` @ 07560bd10, main 19faf29d3, ws-2), every seed of 1-8 installed the counter with the faults held, each request asked once, and seeds 3 and 6 break in both schedules, the race placed: "node 1 decided person 1's stop of cut-0-race under key cut-0-race-stop permitted (runs [(14510, 424580, 1)] (transition, ms, node), replies [Applied { position: 1 }] ...), under the stopper grant whose take the platform was told committed at 407158 ms on the run's clock" (seed 3, first schedule, trace be99416891d2ed02; seed 6 a80909037337c679; the second schedule's seed 3 dbb9aea72b4a59bc and seed 6 b31c146d54acaa2c). Seeds 1, 2, 4, 5, 7 and 8 placed no race (nothing tested). A first red at seed 1, trace 38ec6ae6876c7676, came at 12283d2a9 on an earlier setup that ended the simulator's faults only after the start's first pass had run under them. Fixed in the push that adds this line: a node decides a caller's request under its grants only while the ask its adopted answer answered was sent within the window on its own monotonic clock (decision 210), temper-host's `heard_within_the_window`, the rule decision 200's platform-log window uses, now counted from that ask too (`FindsTables::grants_in_their_window`, read with the run's one clock sample, `HandlerTxn`); past it the request is answered before its key (`ServedMachine::past_its_window`), and a node whose answer is past its window asks again (`GrantsHere::want`). At the fix (`work/main-green-209` @ 1881db74f, and at e6c227a86 with the judge's adopted states held to each whole answer's window, the delta review's B2, ws-10 both times), seeds 3 and 6 pass in both schedules, the same traces at each (2f2322cdac2893ca, f28bcc933736c5cd; d2aabfa32021311f, b3d5e4be03472500), and the other six place no race. `grants_reach_in_time` judges the window on the deciding node's own monotonic clock, from the ask of each answer that node's life heard, held to every change its client heard committed before that ask; inv_authz's 2 x ALLOWED_CLOCK_SKEW margin is gone. A hand-break on the fix (scratch b3577ff9b on 1881db74f, and the same on e6c227a86: a node decides under its grants up to 100 windows past the ask, the first schedule's own break left out) breaks that judge at seeds 2, 3 and 6, the same traces on both ("... was decided past its window: no run of it was within 10000 ms on its node's monotonic clock of the ask of an answer of ...-control that node's life heard", seed 3 trace 6f1fc4df939141d4). The exact boundary, 10 000 ms passing and 10 001 breaking, is production's `<=` alone, held by reading, not by a run; across a pause the window is not judged on the run's clock, since until the barrier S-POLICY-04 bounds staleness only on the node's own clock (the judge's head, DST-CLAIMS' S-POLICY-04 row). Logs: run/logs/main-green/209-red-green-handbreak-07560bd10-1881db74f.log and 209-green-handbreak-e6c227a86.log in the records.

## 211. An effect queued behind its record's others ended unknown with no attempt sent, its first attempt refused for coming past its destination's keeps-keys time

- **Scenario:** the suite's storm, `a_storm_holds_every_invariant`, on `work/inv-outside-starts` at 26fd30045 (inv_outside's at-least-once rule; each tell asks `brief`, `queried`, `once`, `bare`, `brief`), seed 6: "transition 24164: effects_that_may_repeat_say_so (S-DOOR-12) broke: …-Tell-t66 on node 2 at position 30: effect b5ed9219e3c6438de8a25e7c76dfbf5bb1db8d5e1a6001c2b6944f7e0b745fc4 to brief comes to Unknown with no attempt begun: every outside effect a committed move asks for reaches the egress adapter at least once, unless every attempt it may make was journaled by a holder lost before its send" (run/logs/inv-outside/ in the records).
- **Found at:** main 3dab27b27's storm. A count at seed 6 (a scratch print over ec25809e6, never pushed) found that three of the seven `brief` effects came to Unknown with no attempt begun. Each was the fourth of its tell, behind `queried`, `once` and `bare`, and came to Unknown 14.7 s, 22.3 s and 68.4 s after its asking commit by the commits' clocks. Four more were never begun by the run's end. The rule-11 reviewer of work/inv-outside-starts at 940bb49a3 saw it first, from a plant's catch (run/reviews/work-inv-outside-starts-940bb49a3.md, note 1).
- **Found by:** (b) DST, with no fault needed. A record's effects go one at a time, so an effect queued behind others comes to the head of its queue after its destination's keeps-keys time has run out, counting from its asking commit.
- **Wrong:** S-DOOR-12: "every outside effect a committed move asks for reaches the egress adapter at least once … unless every attempt it may make was journaled by a holder lost before its send". Its keeps-keys time "bounds resends", and S-WORK-07 bounds the retries ("is retried … up to a stated bound … inside the time the destination declares its target keeps keys"). `begin_attempt` asks `may_begin_at(now)` of a first attempt too. That counts `resend_window` from the asking commit: the shorter of the destination's keeps-keys-for and EFFECT_RETRY_WINDOW. On false, `finish_effect` journals the outcome Unknown with no attempt started. So the effect reaches no egress, and no holder was lost.
- **Where:** our code: `begin_attempt` in crates/temper-kernel/src/commit.rs, and `WaitingEffect::may_begin_at` and `resend_window` in crates/temper-kernel/src/effects.rs.
- **Fixed:** in the push that adds this line, which merges work/inv-outside-starts under the fix. `begin_attempt` asks `may_begin_at` only of a resend (`attempt > 1`). The window never stops a first attempt, however long it waited behind its record's other effects. What the target keeps keys for and the effects' retry window, which sits inside the dedup window, bound resends only, counted from the asking commit as before (S-DOOR-12, decision 164 (j)). Whether keeps-keys should count from the first attempt's start instead is held for Sesh.

## 122. A move that changed a unique key's value committed a follow-on its step never made

- **Status:** fixed, on `work/claims-122`, landing with this entry.
- **Scenario:** admission's seed check (`temper-seeds`, run through `fill` and `seed_input`), which holds each commit's follow-ons to the step's own. A sample app of the same shape, an account whose email is a unique key (`checks/vacuity-and-seeds/accounts-122.qnt` on scratch branches that never land), fails seed 23 of seeds 1-30 on main's code (scratch/claims-land-122-repro at 1d6760b38): "trace 3f3e45fab7bb9444 commits 21 transition 5127: Account-account-7 on node 1, at 2: rename committed follow-ons that differ from the step's: [GiveUp { to: Id { record: Account, id: registry-Account-by_email } ...". The shape is a record whose first move leaves its key's field at its default, and a later move that gives the field a new value.
- **Found at:** a port's run of its own seeds outside this repo. The UniKon app xecca2c5ad0b fails admission's seed check on it, so it can't be admitted.
- **Found by:** (b) DST, through the seed check's step comparison.
- **Wrong:** when a move changes a unique key's value, the kernel puts the message that gives the old value back to the key's registry actor among the commit's follow-ons, beside the ones the step planned. A commit's follow-ons are then no longer the step's own, so a check that holds them to the step refuses the commit (S-COMMIT-04, S-WORK-05).
- **Where:** our code: `commit_journaling` in crates/temper-kernel/src/commit.rs pushed `give_up_message` (crates/temper-kernel/src/claims.rs) onto `stored.follow_ons`.
- **Fixed:** on main at `2478d2feb`, from `work/claims-122`. The give-up is a claim fact, `GivesUp` (`ClaimFact::GivesUp` in crates/temper-kernel/src/claims.rs), in the same commit. It sits at its place after the step's follow-ons, under its own key, and is sent again from there until applied (S-WORK-05): `commit_journaling` pushes it onto `stored.claims`, and `LogSoFar::follow_work` (crates/temper-kernel/src/commit/delivery.rs) reads it into the actor's pending work through `give_ups_in` and `give_up_message`. So a commit's follow-ons are the step's alone. The log schema moves to version 5, with rows frozen from a build of it (checks/log-frozen/5-*.rows). The suite's `inv_timers_messages` reads each give-up from its claim fact, so it still orders a sender's give-ups with its other messages.
- **Red, then green:** the sample app above, through the seed check, at seeds 1-30. On main's code (scratch/claims-land-122-repro at 1d6760b38), seed 23 fails as quoted. With the fix (scratch/claims-122-repro at 5acd98c3f, the fix at 08cef8a64 plus only the sample app; workspace 5, 13 November), all 30 pass, seed 23 among them (trace 3c1c466751c0ab79, 24 commits).

## 225. A move an intent ran, or a message's unknown end ran, lost the wake-up for the work its commit asked

- **Scenario:** none in the suite: no app the storm installs asks an intent at all, so the storm reaches no intent's run, and no move that an intent ran and that asks more (docs/DST-CLAIMS.md, S-WORK-09 and S-WORK-15). `checks/49-messages-between-actors`' program on the production machine (`checks/messages-between-actors/chain.rs`, on `chain.qnt`) shows it in three cases. A chain's start asks its step by an intent, and the step, which that intent runs, asks the finish. A note's message to its desk goes unanswered past its bound and ends unknown, its path `lost` runs, and lost asks the settle by an intent. A ring asks the dial by an intent, and the dial asks an outside call. With main's `run_work` (at 9cd6a9629, its delivery.rs as at 16cbce6f3) the program prints "the finish, asked by the step, a move an intent ran, stays pending or was never queued, and never runs", "the settle, asked by the lost path's move, run by a message's unknown end, stays pending or was never queued, and never runs" and "the dial, a move an intent ran, asked an outside call, and the machine left no wake-up while it waits", and exits 1; with this push's first fix (19bba6b6d, the intent branch alone), the last two (records: run/logs/group-reads-204/intent-wake-red-green.log for the first case at 16cbce6f3, in the step's earlier words, and intent-wake-red-green-2.log for all three).
- **Found at:** main 4de3ee4bd, by group-reads-204 (decision 204 (c)), whose fixture's seat, made to take by a task's intent, asks its parent's noted, which never ran on the production machine through a seam. The review of the first fix (run/reviews/work-intent-wake-204-278c669ff.md, must-fixes 1 and 2) found the other two.
- **Found by:** (e) a check that is not DST, on the production machine through a seam, with the check's step written after.
- **Wrong:** S-WORK-05: "a log holder of the sending actor delivers it after the commit"; S-WORK-01: while an effect waits, the actor wakes again, so a holder that stops still leaves something for a takeover to see. `MoveMachine::run_work` (`crates/temper-kernel/src/commit/delivery.rs`) worked out `left`, whether other work was pending, before it ran an intent or ended a message past its bound, then made that run's commit, and then set the wake-up from `left` alone. The run's own commit had set a wake-up for the work it asked (`wake_after_commit`), and with nothing else pending before, `set_wake(None)` took it back in the same transaction. A new intent stayed in the log, pending, until something else woke its actor, and so did a message such a move asked; an outside call or a module call such a move asked kept no wake-up while it waited.
- **Why it got past:** S-WORK-05's route is proven, and `49-messages-between-actors` proves its messages protocol (Verus over a hand-written model of the host, and the messages model), not this code: neither reaches the kernel's wake bookkeeping, `set_wake` (commit.rs) as `run_work` calls it, and both leave liveness out (docs/MODELS.md). The storm, the check's program part, has no app that asks an intent. The defect dates from 232b7125a (finding 187's fix, 12 November): before it, `set_wake(None)` did nothing, so the wake-up a run's commit set stayed, and from then on `None` cancels.
- **Where:** our code: `run_work` in `crates/temper-kernel/src/commit/delivery.rs`.
- **Fixed:** in the push that adds this entry. Both of `run_work`'s branches end in `wake_for_what_is_left`, which reads the log once after the run and keeps a wake-up while work, an outside effect or a module call is pending there, the run's own commit's among them. At the tip the program passes all three cases. No fixture here stops a holder: the ring's case shows the wake-up a takeover would need, which main's `run_work` took back, and not a takeover itself. Reading the log again after each run is a second fold of it, as the review notes; the commit already knows whether it left work, should that cost show.

## 228. A tell's second attempt to `brief` began, by the judge's lower bound, 12,106 ms after the first look that saw its asking commit, past the 10,000 ms its target keeps keys

- **Scenario:** `a_storm_holds_every_invariant` seed 4, at fd400c4c6 (`work/dstp-B-setup-first`, decision 207: the storm installs its apps before any fault), trace 8ca599a00dccc715, transition 16599, on ws-8.
- **Found at:** fd400c4c6, the first run of storm seeds 0-63 with the setup before the faults.
- **What the judge saw:** `effects_run_after_the_commit` (S-WORK-07) broke: "the outside world heard attempt 2 of td48f3ce7a954f0458dbd04ed6106a417-a3d92be969ed8b3ed50740072bc68abda-Tell-t102's effect 0db2d0484df9a3d44e8b66da119864585b6ae496c66975fd6ec9b9bad32f9409 to brief, begun no earlier than its 1000 ms deadline before: 12106 ms, on a clock with no skew, after the first look that saw its asking commit as the bucket holds it: past the 10000 ms its target keeps keys (or the dedup window)".
- **Found by:** (a) DST, with the faults it needed: the bucket's faults held the runtime's reply to a resend's start for seconds.
- **Where:** our code, traced on a scratch print never landed: `attempt_once` in crates/temper-host/src/node_task.rs sent a resend whenever the runtime's reply to its start came back, and `begin_attempt` in crates/temper-kernel/src/commit.rs checked `may_begin_at` only at the start's commit. At seed 4 the reply to the start of attempt 2 of the tell's first `brief` came 8.6 s after node 2 asked for it, behind the runtime's ownership check under the bucket's faults, so the attempt went out 14.5 s after its asking commit on node 2's own clock, past the 10 s its target keeps keys. The judge read it right: from every anchor (the asking commit, the target's first sight of the key, the node's own clock) the send was past 10,000 ms.
- **Fixed:** on main since `c5b29c386`, from `work/resend-window-228` (073ca90a2, efe62fa15, bfb5382fc, ccf0e1d04, 2c4c7b448; reviews run/reviews/work-resend-window-228-e11a9fb9c-efe62fa15.md and run/reviews/work-resend-window-228-delta-efe62fa15-b15783d1d.md). A resend's go-ahead carries `window_left`, what the window of what its target keeps keys for and the effects' retry window has left at its start's commit time, and `attempt_once` sends nothing once more than that has passed since it asked to begin, read just before the send on whichever of its node's clocks counts more: the monotonic one, which a step back of the wall clock does not move, or the wall clock, which keeps moving while the node is paused. That attempt ends transient, as nothing sent does, so the kernel ends the effect unknown: S-WORK-07 retries only "up to a stated bound … inside the time the destination declares its target keeps keys (S-DOOR-12), after which the effect ends unknown". A first attempt carries none, so the window never stops it (decision 164 (j)). Red then green, at the code that lands (2c4c7b448), on ws-5: storm seed 4, exit 1 at e11a9fb9c (trace 8ca599a00dccc715, transition 16599) and exit 0 at 2c4c7b448 (e0eab510d5c94d5d); storm seed 55, exit 1 at 3108a7723 (6ddb58fcd3d75c3a, transition 57357, 10,547 ms) and exit 0 at 2c4c7b448 (6a80bf40b505b62c); storm seed 45, exit 1 at main-green-209's 59a8cc8ad (9f7e2408826ea818, transition 125309, 10,186 ms) and exit 0 with this code on it (dd11b0468, a scratch merge never pushed: c734849fac849e0f). plants/S-WORK-07/a-resends-window-counts-from-its-own-start.patch (on `work/resend-window-plant` at ef783ca00 until it lands), applied on 2c4c7b448, fails seed 55 on this line again (transition 57357, 10,547 ms). At seed 4 with the first form of the fix (073ca90a2), the last `brief` of two tells was still sent as a first attempt, 61.3 s and 36.0 s after its asking commit, by a scratch print never landed.
- **Judged since:** ba33aad73, the storm's judge `effects_run_after_the_commit` holds every attempt the outside world hears past the first to the window of what its target keeps keys for, from the effect's first ask, whether or not an earlier attempt was heard. On b6171eaa8's code with this fix taken out (a scratch build, never pushed), storm seed 55 breaks on it at transition 56929 ("heard attempt 1 ... held as attempt 2 ... 11006 ms ... past the 10000 ms its target keeps keys"), before this finding's own line at transition 57357; with the fix in, seed 55 passes (300 s a seed, ws-3; records: run/logs/storms/raw-window-rg.txt).
- **Left open:** the window is still counted from commit times at the start. A takeover onto a holder whose clock is behind the asker's goes through the start check (`begin_attempt`'s `may_begin_at`) and the `window_left` it hands on, both counted on commit times, so a resend can begin, and be sent, late in true time by up to the difference between the two clocks. The simulator's skew puts each node's clock within 4,000 ms either way (`WIDEST_SKEW_MS`), so two holders can differ by 8,000 ms, against the 1,000 ms of `brief`'s deadline the judge allows. A seed with such a takeover inside a resend's window can still show this finding's line. On the sending node, a pause and a step back of its wall clock together, while the reply to the start is held, also go uncounted. Finding 236 is one such edge: a node whose wall clock crept ahead stamped an effect's asking commit in the future, and once its clock went back a resend began 17.4 s after the ask (`a_commit_after_its_new_holders_clock_steps_back` seed 1, at the window-judge stream's scratch commit 9a187f64a); its fix, the window counted on the node's monotonic clock handed to the kernel, waits on Sesh's yes to that SPEC change (run/held-for-sesh.md, 14 Nov, 1:57 PM, in the records), and is not on main. Since 13c57ea68 the simulator holds a creeping clock within SPEC's stated skew (`ClockAhead` at most `WIDEST_CREEP_MS`, 22,000 ms, ahead), which changes the creep only at a 20 s lease and leaves 236's 13,333 ms at a 10 s lease as it was (read from that landing's message, not run here).
- **Reading taken** (the lead, on the review's should-fix 2): attempt 1 is journaled by a holder lost before its send, the new holder journals it unknown, attempt 2 begins inside the window, and its go-ahead comes once the window has run out, so nothing is sent and the effect ends unknown with nothing at the egress adapter. S-DOOR-12's exception holds there ("unless every attempt it may make was journaled by a holder lost before its send"): its keeps-keys time "bounds resends", and S-WORK-07's resends end "inside the time the destination declares its target keeps keys (S-DOOR-12), after which the effect ends unknown", so a resend with no time left is no attempt the effect may make. `keyed` finding no key's value (crates/temper-host/src/node_task.rs) already ends a start that way, with nothing sent.
## 231. The one loader admitted a spawn under an id that names another record as its parent

- **Scenario:** none in the suite: no app the storm installs spawns a child. `checks/49-group-reads`' program (`checks/group-reads/fixtures.rs`, `spawns_under_its_own_id`) loads `checks/group-reads/hall.qnt` with its hall's room spawned under `child_id(i.under, i.part)`, another hall's id, and under `child_id(child_id(v.id, i.part), i.part)`, its own room's. At 03f57e3f2 the one loader admits both, and the check's `MoveMachine`, which has no host behind it, stores Room "h2.x" and Room "h1.x.x" in h1's actor, so the check exits 1 (records: run/logs/spawn-parent-204/spawn-red-03f57e3f2.log). On a hosted actor, finding 155's `ChildOfAnother` refuses both writes at commit (`held_by_another`, from `commit_journaling`, in `crates/temper-kernel/src/commit.rs`): by reading, not run here.
- **Found at:** main a1a013eeb, by group-reads-204, from the three-level review (run/reviews/work-group-three-levels-eaa6b76be-ed4bc1740.md, should-fix 4).
- **Found by:** (e) reading, not DST: the review read it, and the check's case was written red after.
- **Wrong:** S-COMMIT-04: a record is "committed in the actor its id names", "a child of an entity group having an id that includes its parent's". `check_spawn` (`crates/temper-check/src/loader_checks.rs`) held a spawn to a child type of the spawning record's group and to nothing of its id, and the step's Spawn takes any id. Since finding 155 the hosted kernel refuses such a write, so what this left was a bundle admitted with a move no hosted node commits, and an explorer that disagreed with the kernel: it files a written record by the id's first part (`group_id`, `crates/temper-admission/src/explore_app.rs`), so, by reading and not run, it would explore h2.x in h2's group and h1.x.x in h1's, where the kernel refuses each. A machine with no host would store it, and no production code builds one (`temper_policy::machine_for` has no callers).
- **Why it got past:** every tracked app and port spawns under `child_id(v.id, part)`, which the skin lowers to `Binary(ChildId, This, _)`. Finding 155's scenario put a line under another order's id against the kernel; no check tried another key against the loader.
- **Where:** our code: `check_spawn` in `crates/temper-check/src/loader_checks.rs`.
- **Open:** an intent onto a child type's first move under `child_id(i.under, ...)` is still admitted: `check_follow_on`'s Intent arm checks the action, the group and the input, not the target's id, and `step_named` only counts the id's parts. The hosted kernel's `ChildOfAnother` is what holds it today (docs/NOT-WIRED.md).
- **Fixed:** on main since a4f1271d6, from work/spawn-parent-204. `check_spawn` refuses a spawn as SpawnsNonChild unless its id is `child_id(v.id, part)` (`Binary(ChildId, This, _)`) and the spawned type's parent is the spawning record's type; its refusals before that, of a type with no parent and of one outside the group, stand as they were, and the id's scope is checked before its shape.

## 233. A node's vault drew an earlier life's keys and nonces again when it booted at that life's wall ms

- **Scenario:** `a_life_begun_where_its_last_life_began`, written after the review, and its judge `a_nonce_seals_under_a_key_once` (scenarios/suite/schedules.rs, scenarios/suite/inv_nonces.rs). Red on main's tip, at 97187c84e (the judge and the schedule alone on main d72520d1d, the schedule in a form that set up its apps before its faults; that form waits for Sesh, run/held-for-sesh.md), run alone as `temper-v2 dst` runs a seed (`env -i`, an empty directory), seeds 0-23 on ws-3 and ws-4 (records: run/logs/boot-draws/rg6-a-97187c84e-00d3c21d1.log and rg6-b-...): seed 2 fails at transition 14019, trace 07c522257d359e8e, "a_nonce_seals_under_a_key_once (S-DOOR-03) broke: the store was sent two sealings under the data key of teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/app that hold one nonce, cbad4ef834f5ed92cba3700d: /vault/vault/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/app/life_0_first/22 and then /vault/vault/teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/app/life_0_second/23, whose bytes differ, so each value can be read from the other", and seed 3 the same at transition 31583, trace 7e8686ac531f1dd5, for `life_10_first` at 31 and `life_10_second` at 32.
- **Found at:** main d72520d1d, by the rule-11 reviews of `work/serve-draws` (run/reviews/work-serve-draws-0e9e79865.md, note 2, and run/reviews/work-serve-draws-e2f1a33a1.md, notes B and C, in the build records). That landing moved serve's draws into temper-host, so the simulator ran them for the first time.
- **Found by:** (e) a review; the judge and the schedule were written after it, and showed it red.
- **Wrong:** S-DOOR-03: each value is "sealed ... under an encryption key from the cluster's key table"; section 0: "sealing is a core function of value, key and a nonce the shell supplies"; `temper_kernel::seal::Nonce`: "a nonce used twice under a key gives both values away". serve's `run` read `boot = Node::now_ms()`, its wall clock once its node had started, and keyed three draws on it: `VaultDraws::new(seed, node, boot)`, from which the vault draws every data key it makes and every nonce it seals under (`Vault::drawn_key`, `drawn_nonce`); `request_nonce(seed, node, boot, count)`, the shell's nonce for each request, which names an identity record's platform key and seals the person's subject (`Integration::identity_ask`); and `Jitter::of_a_boot(seed, boot)`, which left out the node as well. A wall clock repeats a millisecond when an operator or a time server puts it back, when a machine is restored, or when two starts fall in one ms, and a life that began at an earlier life's ms drew that life's sequence again from its first draw. Its first value sealed under an app's data key took the nonce that life's first value there took (ChaCha20-Poly1305 under one key and one nonce gives away the two plaintexts' XOR, and Poly1305's one-time key, so a tag can be made for any bytes); a data key it made took that life's key bytes and wrapping nonce under the root key; and its requests' nonces repeated that life's, so an identity record's platform key could meet another person's. Two nodes of one root booting in one ms drew one backoff jitter.
- **Why it got past:** until d72520d1d the simulator drew the vault's randomness from a seed stream of each life and the jitter from a stream of each node, so no run could repeat a draw, and serve's own derivation was never run. No judge looked at nonces.
- **Where:** our code: `run` in crates/temper-serve/src/bin/temper-serve.rs, which keyed the draws on the boot's wall ms, and `VaultDraws`, `request_nonce` and `Jitter` in crates/temper-host/src/lib.rs, which took that as a life.
- **Fixed:** on main since 918d8fba9, from work/boot-draws. serve draws each life's number once as it boots, from this host's randomness as its TLS draws its own (`temper_egress::vault::drawn_on_this_host`, rustls's standard provider's `secure_random`, the operating system's), and keys all three on it; until the fix forward a6735953f and 19355c0d3 (on main since db6043ed8) it drew from `temper_sdk::determinism::rand::random`, which 47-determinism refused in serve (`structure_harness_reach`: the list names no `temper_sdk` for temper-serve; heavy, at 918d8fba9, ws-6) and 43-no-issuer read as a draw at boot (after each landing, at 9bea4a197, ws-1), and 43-no-issuer passes at d663ceb1a (ws-1); the fix forward's 8-byte buffer in temper-egress's vault.rs is a bare number 46-limits refuses there: it passed at 9bea4a197, before the buffer came in, and was red after each landing from d663ceb1a to cf9a2325c (ws-1); since bbbf169cc the buffer is `0_u64.to_be_bytes()`, the same eight zero bytes, sized by the u64 they are read back as, and 46-limits passes after each landing at bbbf169cc, ddb34530c and 461772916 (ws-1); the simulator gives each life of each node its own from the run's seed (`Sim::a_life_drawn`), and reads no clock for it. `Jitter::of_a_life` takes the node. Green at 00d3c21d1 (97187c84e with this fix and its plant file), the same seeds and hosts: seeds 2 and 3 pass, traces 30e55285407c2a91 and 89ffd6f2b7dfffdf, the schedule saying it placed the race on each (node 1's two lives began at 600297 ms on its clock, stepped back 7716 ms between them; node 3's at 1956883 ms, 6954 ms), and every other seed ends as it did at 97187c84e. Seeds 4 and 16 passed in both builds with the schedule saying it placed its race, so at those two the main build's repeated draws did not show as one nonce heard twice; that was not traced, and the schedule's reading of the ms a life began at is the node's clock just after its boot is taken, not the ms its program read. Seeds 0, 5, 8, 10, 12, 15, 20 and 21 failed in both builds on the schedule's own boot of a node the seed's faults had lost for good ("node 4 was lost for good, and it booted"), and the rest placed nothing in 12 tries. The form that lands sets up under the seed's faults, as the other written schedules do, and crashes and boots its node with nothing between; at 5068c5c26 it placed the race on seed 2 of 0-15 and passed there, 13 of those seeds installing nothing under their faults (records: run/logs/boot-draws/tip-5068c5c26.log). Every other scenario ends as it did: run/storm-compare.sh, the fix (edb35f6f3) against the judge and the schedule alone (c0b72b8a9), storm seeds 0-31 and 4 seeds of every other scenario on ws-10 and ws-8, gives the same exit on all 76 and the same last line on each but three storm seeds that pass in both, whose audit counts moved by up to 6 reads; the trace moved on 72, every scenario's but `the_log_models_traces_replay_on_the_cluster`, which seals nothing, draws no backoff and asks through no front, as a run moves wherever a value or a key is sealed, a request's nonce is drawn (its identity record's key and sealed subject) or a backoff is drawn (records: run/logs/storm-compare/edb35f6f3-c0b72b8a9-20261114T164626Z.txt). Plant: plants/S-DOOR-03/a-nodes-vault-draws-alike-in-every-life.patch, by plant-boot-draws, which has `VaultDraws` leave out the life it is given, so every life of a node draws one sequence. On 5068c5c26 with it applied, every seed of 0-15 fails on `a_nonce_seals_under_a_key_once`, in its setup, where nodes restart under the faults (records: run/logs/boot-draws/plant-5068c5c26.log).
- **Left open:** the life's number is 64 bits of the operating system's randomness, so two lives share one in 2^64; what a node draws is a digest under the root key's seed, which keeps it secret, so the number need only be new to each life. A process resumed twice from one snapshot taken after its boot still repeats its draws, which nothing a node reads can tell. The simulator gives each life its number from the seed, so no run can show serve's own draw repeating: a serve that drew its life some other way, from a clock again, would show in no scenario (the review, run/reviews/work-boot-draws-edb35f6f3.md). The pinned runtime's own boot (`Process::boot` in vendor/temperd/crates/runtime/src/node.rs) is still its wall ms as it starts, where temperd-ownership's `Process` says each restart must take a fresh boot identity (`boot::Raise`, a counter in the bucket); that is the runtime's, for its maintainers, and is not changed here.

# Part 2: bugs in the DST harness itself

## 243. Every node, life and seed drew the same randomness, seed 0's first value, afresh at every poll

- **Scenario:** `what_a_node_draws_is_its_own` (`scenarios/draws/mod.rs`), seed 0 at 23ced4fb: node 1's second draw of its first life was its first (scenarios/draws/RED.md). Seeds 1 and 2 failed the same way, on the same value, 0x99ec5f36cb75f2b4.
- **Found at:** the DST audit of 21 November 2026 (§2.4 of the audit plan in the build records), reading the harness's three scopes, then this scenario's red commit.
- **Found by:** (b) DST, with no fault needed.
- **Wrong:** the harness scoped a fresh `Config::seeded(0)` around every handler poll (`exec.rs`), every clock sample (`Host::now`) and every turn on a node's clock (`Cluster::on_its_clock`). So whatever a node's code drew through the SDK, a random value or a seeded collection's hash keys, was the same first value on every node, in every life, under every seed, and the same again on the next poll. Nothing in production draws through the SDK yet, so no run went wrong by it; code that did (a nonce, a jitter, a seeded map's order) would have agreed across nodes and lives where no machine does. And outside a node the SDK drew from the machine (`SystemEntropy`), where a clock read there already panicked.
- **Where:** the simulator's harness, `vendor/temperd/crates/dst`.
- **Fixed:** this push. Each boot keeps one `Config::seeded(stream_seed(draw_seed, "node {n} life {boots}"))` with the node's clock in its `Host` (`Host::sources`), and all three scopes use it, so draws go on from poll to poll. The run's `Tuning::draw_seed` is a stream of its seed. Outside a node, a draw or a seeded collection's hash keys panic (`NoEntropyHere`, `forbid_clocks_and_entropy_outside_a_node`), as a clock read does.

## 237. The plant tool read a storm plant whose own judge broke at the run's end as missed

- **Scenario:** `a_storm_holds_every_invariant`, its clean seeds 0, 1, 3 and 4, with S-DOOR-03's plants `a-value-is-put-at-a-version-no-commit-sealed` or `a-value-is-sealed-with-no-associated-data` in, and seeds 1, 3 and 4 with `a-value-is-sealed-under-a-key-only-its-node-holds` (seed 0 there cut short by the audit): `values_sealed_at_their_version` broke first, at the run's end, and the plant tool recorded each plant missed, "cut short by" the whole failed line.
- **Found at:** the first full 70-plants record since 11 November, at `d07334995`, a run split over ws-4 and ws-10 and merged into ws-6's plant records (run/logs/plants-shares/d07334995148-20261114T221255Z/ in the build records), by reading it (the fix's landing message, `471198332`).
- **Wrong:** since `7b464801e` (11 November) the storm says a break its end look finds as `<invariant> (<covers>) broke at the run's end: ...` (scenarios/suite/storm.rs), and the plant tool's `broke` and `what_broke` read only `) broke: `. So a storm plant whose own judge broke first at the run's end read as missed, though its own judge had caught it. Nothing in production was wrong; the plants' records were.
- **Where:** the plant tool, `tools/temper-v2/src/plant.rs`.
- **Fixed:** `81f36e607`, with the plant runner's case table at `1a07ac0ab`, on main at `e3593b4e8`. `BROKE` names both forms, and a break is its invariant's when its name, then its covers, then either form's words begin the failed seed's words, as before. At `81f36e607` (main `d941ed695` and the reader's change), on ws-7, `temper-v2 plant` records each of the three caught by `a_storm_holds_every_invariant` on the clean tree's seeds 0, 1, 3 and 4, the record's same seeds (run/logs/storms/plants-end-81f36e607.log in the build records). The case table (`judged_cases`, which 50-ledger runs) gains four cases of the run's-end form: its own invariant caught, another's missed, one quoted inside another's words missed, and one in a crashed seed's text missed; 80 cases, exit 0, at `1a07ac0ab` on ws-7 (run/logs/storms/plants-end-checks-1a07ac0ab.log). Not run for this line: which other plants recorded since 11 November broke first at the run's end; 70-plants' next whole record says, and it has not finished on ws-6 since then.

## 229. The audit held a wait's failed answer against a commit a later try under its key made, since it names a commit's maker only when told Applied

- **Scenario:** `a_storm_holds_every_invariant` seed 38, at fd400c4c6 (`work/dstp-B-setup-first`, decision 207: the storm installs its apps before any fault), trace 0dd1da7f1fa116a6, transition 13734, on ws-8; traced by the lead's seed-38 tracer.
- **Found at:** fd400c4c6, the first run of storm seeds 0-63 with the setup before the faults.
- **What the judge saw:** the audit after the storm (S-LOG-02, S-COMMIT-02), its rule B: "teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-r6: the client heard storm-102 refused or failed, and the bucket holds its move applied at 0: Failed { code: Store, reflects: Reflects { actor: \"teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-r6\", position: None } }".
- **Wrong:** production answered right. Tries 107, 111 and 113 under storm-102 each failed on node 1's full disk after their key lookup found nothing, and rolled back (`RolledBack { left: [] }`), with no other try under that key out at the time, so each was told `Failed { code: Store }`, nothing of its move committed. Try 116 (call 715) made the commit at position 0 and was told `Unknown`, its asking node's lease having run out; try 121 was told `Replayed { 0 }`. The audit holds a failed answer against every applied commit under its key but one a later ask was told `Applied` at (`made_later`; read from scenarios/suite/audit.rs:225-236, not from the trace), so a commit whose maker was told `Unknown`, and whose next ask was told `Replayed`, was held against the failed tries before it.
- **Node 1's disk:** the tracer's prints (scratch/trace-seed38 at 4cc950888, never to land; run4.err, kept in the records as run/logs/dstp-B/trace-seed38-run4.err) show no disk step on node 1 between `FillDisk(1, Some(4096))` at T9861 and try 116's commit there at T10653 (durable at T10675), the next being `FailDisk(1, 204)` at T10703: the seed's fill did not clear on a schedule of its own before that commit, which ran under the same 4,096 bytes of room the three tries before it failed in. Why it fit where they had not is not traced.
- **Seen again, 21 November:** at main 8014fdec4e, follow-ons seed 116 (trace 88e97421f44fa726) and the commits storm's seeds 38 (8c760e85d521cbc0) and 100 (e7aafec634a6e22d). Each fails rule B with `Failed { code: Store }`, and each is this finding. Traced by v2-baseline with prints that lived only in a sandbox's working tree, never committed: each event of the failing actor, and at rule B every ask under the failing key. With the prints, each seed's trace is the one it has without them.
  - Seed 116, Desk-r0, key storm-37: call 666 committed `commit/0` and rolled back (`left: []`, T29870-T29876), and was told `Failed { code: Store }` ("database or disk is full", may not have run) at T29882. Call 680 did the same at T29959-T29978. Call 687, sent at T30189, started on node 3 at T30241, committed position 0 at T30249, and was told `Unknown` ("this node lost the actor") at T30309. Call 697 never ran and was told `Unknown`.
  - Seed 38, Counter-r1, storm-35: call 484 rolled back at T15721 and was told `Failed { code: Store }` at T15733. A later try (sent T15840, started T15878) committed position 4 at T15980, and its call 488 was told `Unknown` ("this node stopped") at T15922.
  - Seed 100, Counter-n7, storm-120: call 2293 rolled back at T100247 and was told `Failed { code: Store }` at T100253. A later try (sent T100470, started T100475) committed position 5 at T100480, and its call 2303 was told `Unknown` ("this node stopped") at T100765.
  - On all three, each try that may have run started once, and the committing run started after its own try was sent. The runs carry no call id, so a late copy of a failed try's frame is not ruled out by these prints, which is this finding's caveat.
  - Seed 97 of the commits storm, Counter-n6, storm-44, traced the same way: call 918 rolled back and was told `Failed { code: Store }`. Call 926 was told `Unknown` at T37076, and a run on epoch 5 committed the key's position at T37270.
  - These seeds went red at 41cd8150a3 (index passes on the index's holder) and, for 116, stayed red through the tip. The bisect is in the Forum (temper-v2 thread). That commit changes which node does an index pass, not a write's outcome, so it moved these seeds onto this finding's shape.
- **Where:** the audit, `made_later` in `Audit::look` (scenarios/suite/audit.rs).
- **Fixed:** in the push that adds this paragraph (task t-v2-dst-seams; decision 188 seam, VENDORED.md). Each run now names the client's call it serves. The messaging core keeps each arrival's name on the network: the frame's `sender_node`, `sender_boot` and `sequence`, or this node's own for a send that arrives here. The harness keeps each client's send under that name as it sends it (`Cluster::call_of_arrival`). temper-sim's `Event::Committed` names the call and the rows the run wrote, bytes and all. Rule B (`made_later`, scenarios/suite/audit.rs) excuses a commit under a failed answer's key only when every run that wrote the row the bucket holds at that position, byte for byte, served the call of an ask under the key sent after the failed answer's end, whatever that ask was told. A run of the failed try's own call, a late copy of its frame among them, is held against it, and so is a run whose call can't be told. Nothing is excused by timing. The bytes matter: on every-invariant seed 123 and commits seeds 116 and 185, an earlier try's run on a node that was then lost had written the same position, and the bucket holds the later try's row. Shown at arni main b3bc3b6f17, seeds 0-199 twice of the commits, follow-ons and every-invariant storms, on Tensorlake boxes. Seeds 38 and 116 (follow-ons) pass. Seed 97 goes on to `a_log_has_no_gap` (finding 6). Every other seed ends as before with the same trace (549 pass on both trees), and every replay is equal. `plants/S-COMMIT-02/its-own-try-told-failed-after-it-applied.patch` fails rule B on 14 of commits seeds 0-15 on both trees; on the other two, other invariants fail first. Seed 100 is no longer this finding's at b3bc3b6f17: it fails `a_log_has_no_gap` first.
- **Not covered:** a commit whose node stopped before it reported it has no `Event::Committed`, so `made_by` does not hold its run. If the failed try's own run committed the row the bucket holds and its node then stopped, and a later ask's reported run wrote that position byte for byte, the commit is excused. A row carries its commit time (the holder's clock, or the actor's last commit time when that is later; `CommitRecord::commit_time`), and the simulated front sends an empty trace context, so the two rows are equal only when both runs' clocks were behind the actor's last commit. Raised by v2-dst-sim's review (Forum a Forum post).

## 226. The effects judges read a log's `tail-from` row from the bucket as a commit, so a run whose effects log reached position 32 failed

- **Scenario:** `a_storm_holds_every_invariant` seed 54, from main 036447c3e to 14d8963e0: "transition 32351: effects_run_after_the_commit (S-WORK-07) broke: ...-Tell-t87 in the bucket: row 33 does not decode: MachineError(Malformed { reading: "a commit row's schema version" })" (`scenarios/suite/RED.md`'s tail-from section). Also seed 16 at f78996eb0 with `plants/S-AUTH-02/the-tenant-header-names-the-tenant.patch` in: Tell-t82's row 33, at transition 59856.
- **Found at:** main 9dd4631e2, by suite-commit-log's storm runs at 1ac455b11. Reading every bucket row as a commit was already there at 517d092e6. The tenant-window landing (036447c3e) moved seed 54's run onto it: seed 54 passes at ae2a7d481 and at each main commit tested before it, and fails at 036447c3e (build records: run/logs/triage-storm54/r1-9dd4631e2-run.log).
- **Found by:** (b) DST, with no fault needed: the kernel writes the row at every 32nd commit, faults or none, and the storm failed on it. No run tried it without faults.
- **Wrong:** the harness, not the node. The kernel's `append_commit` stores a read model's row, `tail-from`, beside the commits at every 32nd position (`read_models::store_rows_of`, `LOG_TAIL_COMMITS`, S-CLUSTER-06): a position's 8 bytes, with no schema version, under no `commit/` key. The bucket's rebuilt rows (`Observed::bucket_rows`, and `Snapshot::rebuilt` at the end: temperd's `replay::restorable_rows`) are every row of the actor's `_temperd_kv` in key order, so a log at position 32 rebuilds to `commit/...00` through `commit/...32` and then `tail-from`. inv_outside's `decode` read each row it was handed as a `CommitRecord`, and its five bucket reads handed it every row, so the first bucket read of an effects-asking actor's log past position 32 broke the run. A node's log reached `decode` held to `commit/` already (`Observed::log_rows`), and the suite's other readers of these bucket rows keep only `commit/` rows: the audit's `log_of`, inv_grants' `confirmed` and inv_reads' end look. So a correct run failed, and nothing after that step was judged.
- **Shown:** a scratch build of 9dd4631e2 whose error names the row (never pushed) read key "tail-from", value 8 bytes [00, 00, 00, 00, 00, 00, 00, 20], 34 rows. Seed 54 at 14d8963e0 fails, and passes with 1f927ceee's `inv_outside.rs` on the same commit (build records: run/logs/triage-storm54/rg2-1f927ceee-run.log). At 2ab2ae1e6 and 1f927ceee, seeds 0-63 give the same trace, end and effects-judge counts, and none reads a `tail-from` row at 2ab2ae1e6 (rg-1f927ceee-run.log and rg2-1f927ceee-run.log). Seed 16 with the S-AUTH-02 plant fails on Tell-t82's row 33 under the old judge and passes under the fixed one (rg3-seed16-plant-run.log). On that seed the planted run was failed by this bug, not by `a_caller_acts_in_its_issuers_tenant`.
- **Where:** the suite: `scenarios/suite/inv_outside.rs` (`decode`, and its bucket reads in `open_holders`, `EffectsRunAfterTheCommit::check`, `EffectsRunAfterTheCommit::rebuilt` and both judges' `at_the_end`).
- **Fixed:** 1f927ceee, in the push that adds this entry. The five bucket reads go through `bucket_log`, which keeps the rows under `LOG_PREFIX` and decodes those, as `Observed::log_rows` and the suite's other bucket readers do; a row under `LOG_PREFIX` that does not decode still breaks the judge. Not judged: the `tail-from` row itself (S-CLUSTER-06), which no suite judge holds.

## 224. The suite's front drew its shells' nonces from a seed stream, and asked a node's grants before every ask, where serve derives each nonce and asks the grants once a request

- **Scenario:** none failed on it. Shown by what moved at the change (below).
- **Found at:** main 029f2f542, and audit A at 6d354b0b5.
- **Found by:** (e) reading: audit A's row 6 (a) and (b) (records: run/audit-13-nov/A-simulator.md).
- **Wrong:** the harness, not the node, in two ways.
  - (a) The front (`scenarios/suite/front.rs`) drew each try's nonce from a seed stream of its own and gave the shell that one nonce each time it asked, at `Api::begin` and again at `changed_under` after a held status wait. Serve's shell derives each nonce as a SHA-256 of the root key's seed, its node, its boot and how many came before, a new one each time it asks. So DST never ran serve's derivation.
  - (b) The simulator asked a node's grants, both `NodeGrants::before_a_request` and `before_asking`, before every ask a shell made, through the authorizer or past it (`Sim::call`, `Sim::send`). Serve asks `before_a_request` once for each HTTP request (`Shell::answer`), `before_asking` before each ask through the authorizer (`Shell::ask`), and nothing before an ask of a log (`ask_the_log`).
- **Shown:** on audit A's 15 storm seeds, with main fa243372b before and the change after (records: run/logs/call-id-pairing/row6-before-after-3863218e3.log), every trace moves, and the tally of endings stays the same: 1 pass (seed 1), 10 "nothing tested" and 4 on the audit's floor. Seed 1's audit judged other reads (578 before, 575 after), and seeds 2 and 14 hit the audit's floor at other transitions. No run here reaches a grants ask that the change moves: the storm's apps read no grant (seed 1's `grants_reach_in_time` judged 0 moves under a policy that reads a grant), and `a_start_waits_for_its_apps_grants` seeds 0-2 install nothing either way. The type the simulator then gave the beginning's result (b343dd54a, `Begun`) moved no trace on seeds 0, 1, 2, 13, 14 and 61 (run/logs/call-id-pairing/row6-verify-a0518bba3.log). Nothing judges the nonces: no judge holds that they never repeat.
- **Where:** the suite and the simulator: `scenarios/suite/front.rs` (`OnNode::nonce`, `OnNode::begun`, `Front::send`), `crates/temper-sim/src/lib.rs` (`Sim::before_a_request`, `asks_of_the_grants`, `Sim::call`, `Sim::send`, `NodeView::boot_ms`) and `node_work.rs`. Production: serve's derivation moved unchanged into `temper_host::request_nonce`, which serve's shell and the front both call.
- **Fixed:** in the push that adds this entry. The front gives a request held to its deadline `temper_api::http::not_ready`, which temper-api gives once and serve frames. Each try begins only in the life of its node it came to, and its nonces are derived under that life's boot (the rule-11 review, run/reviews/work-shell-as-serve-59b157bb8.md, M1 and S1): a try whose node's life ended before or as its request began hears nothing, as serve's caller hears a dropped connection. Not fixed: a shell whose node's life ends after its request has begun goes on asking and can still answer, where serve's shell dies with its process. Not fixed, and declared instead (AGENTS.md, docs/DST-CLAIMS.md): no suite scenario runs the listener (`temper_io::listen::take_connections`) or the HTTP framing, row 6 (c).

- **Since 8522cef22 and the fix after it (1 December, task t-v2-node-list-stall):** `before_a_request` asks nothing, and serve and the front ask only the asked actor's own app's grants, at `before_asking`, at most once for a request, at the first of its asks through the door (`FollowedGrants::first_for`, keyed on the request's span). 8522cef22 alone asked before each ask through the door on the node that holds the app's control actor (review a Forum post's P1). RED.md's entry for this finding, protected, says what held at fa243372b.

## 223. The seed check took the record a commit moved only for a request or a fire, so a timer an intent's commit armed failed its seed

- **Scenario:** admission's seed run of `checks/vacuity-and-seeds/intent-arms.qnt`, a chime whose pull asks for an intent whose move, `wind`, arms the `spring` timer, seed 1, at 9e0d3eebf (main 14d8963e0 with the fixture): "seed 1 failed at transition 275, trace 7b95cd9fb4fa5597: Chime-chime-1 on node 2, at 3: spring names an arming at 2 that no commit there made". Position 2 is the wind, the intent's commit.
- **Found at:** main 14d8963e0. The arm of `moved_by` that gave no record has been there since 3f412a5f7.
- **Found by:** (e) reading, once admission refused an app the ports stream ported (kept outside this repo) with a line of the same form at its seed 1 ("<timer> names an arming at <n> that no commit there made"), where an intent after a failed run arms the timer. Then shown on the fixture above.
- **Wrong:** the harness, not the node. `Watching::moved_by` (`scenarios/suite/seeds/watching.rs`) gave the record a commit moved only for a request (what the workload sent) or a timer's fire (what its arming moved), and none for any other commit. `fire_behind` takes the record a fire moves from its arming commit's, so a fire whose arming was an intent's commit found none there, and the seed failed. The kernel arms that timer on the record the intent's move moved (`fire_of`, `armed_by.record`), the one the step writes first. So admission refused an app for the seed check's own fault.
- **Where:** the suite's seed check, `scenarios/suite/seeds/watching.rs` (`moved_by`), which the seed program (`crates/temper-sim/src/bin/temper-seeds.rs`) compiles in.
- **Fixed:** in the push that adds this entry. A commit that is neither a request nor a fire takes the record it writes first, as the kernel reads a log (`follow_work` in `crates/temper-kernel/src/commit/delivery.rs`: a move writes its own record first); a request and a fire take theirs as before. `checks/85-vacuity-and-seeds` holds the fixture admitted. At c84dde8a6 that check passes, the fixture admitted and every other fixture's line as at 9e0d3eebf (build records: run/logs/seed-intent-arming-red-9e0d3eebf.log, run/logs/seed-intent-arming-green-c84dde8a6.log). Not shown: a timer armed by a message's, a module's or an effect's answer, or by an intent `on` a child, which the fixture has none of (its intent moves its own record), and the ported app itself, which was not run here. Left open: the intent's own commit is still not compared with the step (`move_behind` counts it as delivered), so a fire is held to the record that commit wrote first, and until the push that brings `checks/vacuity-and-seeds/intents-and-a-child.qnt` nothing compared that record with the one the asking commit named. Since that push, a commit of an intent, a message's outcome, a module's answer or an effect's answer that names its asking commit (`caused_by`) is held to it: its first row's type and id must be the record that commit named (an intent's child, or else the record the asking commit moved, of the type it wrote first), and a kernel commit moves none. That first row is compared with the asking commit, not with the step: its fields, the rows past it, its input and its follow-ons are compared with nothing. Still held to nothing: whether a delivered move goes through or is refused (a refused one writes nothing, so it is never compared), a received message's commit (it names no commit of its own log), and, for a message's outcome or a module's or an effect's answer, whether the asking commit asked for such a thing (only an intent's key is matched against the asking commit's follow-ons). Shown with a scratch kernel defect, never landed, that writes an intent's commit's own record last: main's seed check admits the fixture on it (build records: run/logs/seed-delivered-red-defect-191500edc.log), this push's refuses it at seed 1 ("build wrote Cell hive-1.a first, and the commit at 1 that asked for it named Hive hive-1", run/logs/seed-delivered-fix-on-defect-852b8d77a.log), and on the clean tree it is admitted beside every other fixture and held record of the two 85 checks (run/logs/seed-delivered-checks-678f6f966.log). That red covers only an intent on its own record: an intent on a child, a message's outcome and a module's or an effect's answer ran only on a clean kernel.

## 222. The storm's client paired each end with an ask by its bytes, so two shells asking one actor the same bytes took each other's ends

- **Scenario:** `a_storm_holds_every_invariant` seeds 1, 2, 5 and 9 of audit A's 15 (0-3, 5, 8, 9, 13, 14, 18, 22, 25, 27, 34, 61), at 002d824c9: main's pairing, held against each call's id. Seed 1: "transition 22655: the client paired the end of call 552, which ask 311 went as, with ask 310, by its actor and bytes". Seed 2: call 745, ask 545's, paired with ask 544, at transition 24391. Seed 5: call 1335, ask 425's, with ask 426, at transition 62606. Seed 9: call 121, ask 49's, with ask 50.
- **Found at:** main 029f2f542, by call-id-pairing.
- **Found by:** (e) reading: audit A's row 16 (records: run/audit-13-nov/A-simulator.md). Then shown by a run (records: run/logs/call-id-pairing/row16-redgreen-924825f34.log).
- **Wrong:** the harness, not the node. `Judge::heard` (`scenarios/suite/storm.rs`) paired an end with an ask in flight by the ask's actor and bytes, then the node the end came back to, then the earliest sent, or else the last such ask already ended in that transition. `client::send_now` dropped what `Sim::call` gave back, and neither said the call's id, which every end carries (`Event::Answered`'s `call`). So two shells asking one actor the same bytes could take each other's ends, and an end that came after its ask's time ran out could be taken for a later ask of the same bytes. Each shell's next step, and every judge that reads `heard`, read the result.
- **Shown:** with the pairing held against the call ids, it differed on 4 of the 15 seeds. Main itself ran on those 4. On the other 11 the red stands for main, since it runs as main unless it fires. On seeds 5 and 9 the runs are the same with the fix: the same trace and ending as main, so the swap changed nothing the shells did. On seeds 1 and 2 the run changed. Seed 1 passes both ways, but its judges read other asks: at main `one_holder_at_a_position` judged nothing and the audit judged 4 receipts; with the fix the first judged 1 answer and the audit 5 receipts. Seed 2 fails the audit's floor both ways, at transition 32078 at main and 33341 with the fix. The 11 other seeds give the same trace at 002d824c9, main's pairing with the check, and at the fix.
- **Where:** the suite: `scenarios/suite/storm.rs` (`Judge::heard`, `Judge::sent_as`), `scenarios/suite/front.rs` (`Front::send`), `crates/temper-scenarios/src/client.rs` (`send_now`), and the simulator's `Sim::call` and `Sim::send`, which now say the call's id.
- **Fixed:** in the push that adds this entry (924825f34, and the review's fix after it). The client pairs each end by the call its ask went as. An end heard while its ask is being sent, before the call's id has come back, is held until the id says whose it is, and then goes among that transition's ends by the moment it was heard, so the heard log keeps the order the ends were heard in (the rule-11 review, run/reviews/work-call-id-pairing-80e06f572.md, must-fix 1). The end of a call no ask in flight went as is no one's: a late end of an ask whose time ran out, or the end of an ask a node's outside work made, whose asker is a caller too. `Sim::call` now says the call's id, not whose authorizer took the call (finding 108): that answer's one reader, `whose_authorizer_for`, went with decision 204 (a), and an end's `node` still names that authorizer's node.

## 210. inv_authz's authz_holds judged a write under no grants when no node served its app's control log, so a write a grant let through broke it

- **Scenario:** `a_grant_revoked_while_its_holder_is_cut_off` seed 1, at main with the grants-cut-off schedules (work/main-green-209-red @ a21807049): "transition 23681: authz_holds () broke: …-Counter-cut-1-proof on node 4 at position 1: stop by Principal { kind: Person, … } wrote Counter cut-1-proof, and the real authorizer authorizes that write there under none of its control log's 1 grant states".
- **Found at:** a21807049, by main-green, which traced it (run/logs/main-green/210-trace-seed1-3fe056442.log, scratch/main-green-210-trace @ 3fe056442, never pushed).
- **Found by:** (a) DST, the schedule's seed 1. The trace prints only looks at which the longest control log was empty: at first node 3 held the control actor with an empty log, and at the later looks, the break's among them, no node held it ("controls held: None"). So `control_log_of` gave an empty log, and the write was judged under the one state it gives, no grants. No look in the trace read a control commit, so that a grant let the write through is inferred, not shown.
- **Wrong:** the harness, not the node. `control_log_of` (`scenarios/suite/inv_authz.rs`) said it returns `Err` when the longest control log isn't known, but returned an empty log when no node served one now. A write a grant may have let through then had only the no-grants state to be judged under, and authz_holds broke.
- **Where:** the suite: `scenarios/suite/inv_authz.rs` (`control_log_of`, `authz_holds`, `AuthzHolds::look`).
- **Fixed:** in the push that adds this entry. `control_log_of` says when no node serves the control log now (`None`), and authz_holds still judges each write under the states it knows, no grants among them. Only a write that no known state lets through, while no node serves its control log, waits unread (`Stopped::Unread`). The next look that reads that log judges it, and the run's end (`at_the_end`) breaks on one still unread after the quiet phase. A write that needs no grant is judged as before, so an app whose control actor no node ever loads defers none of its writes that need no grant. At a21807049 with this fix merged (53fdedd3e, which also brings main's commits since f3e0775fa), seed 1 no longer breaks authz_holds at transition 23681. The run stops at that same transition on policy_holds, over its guarded table's missing row for a Person's `stop` of a Counter from `Counting`, which is inv_policy's, not this entry's. So that the deferred write is judged at a later look, or at the run's end, is not shown (run/logs/suite-refusal/210-red-a21807049.log, 210-green.log). Left as before: a node serving an empty control log counts as serving one.

## 201. The audit held a shell's failed try against its key's commit, though its caller was told the commit (in Part 1 until 13 November)

- **Scenario:** the suite's storm, `a_storm_holds_every_invariant`, seed 11 at f09d84ed5 on `work/unikon-features-calls` (the pager installed through the front), at the audit's look after the storm, rule B ("a refused or failed write committed nothing"): "Page-r1: the client heard storm-64 refused or failed, and the bucket holds its move applied at 0: Failed { code: Store, ... }".
- **Found at:** f09d84ed5, by the storm's seed scan for module calls' landing.
- **Found by:** (a) DST, with the fault it needed: a disk I/O error in a handler. Traced on a scratch build (6394f16af on ws-10, prints in the storm's `Judge` and `Run::the_callers`, never pushed):
  - at transition 11365, node 1's handler for Page-r1's first move, under the key storm-64, failed with `Handler("disk I/O error")`, which a shell's write outcome reads as `Failed { code: Store }`;
  - the shell asked again under storm-64, and at 11522 node 3 answered `Applied { position: 0 }`;
  - the front answered its caller 200, at position 0. The caller was never told the failure.
- **Wrong:** the audit's rule B takes each of the shell's asks as an answer the client heard (`Judge::heard`), so the first try's failure is held against the commit its own retry made. Its one exception, "a later ask under its key told Applied at that very position", counts only at the look after the quiet phase, not at the look after the storm. S-COMMIT-02 is about what a caller is told, and this caller was told the commit. The kernel and the shell told the caller no more than they knew.
- **Where:** the suite's audit (`scenarios/suite/audit.rs`, rule B and `made_later`), the storm's harness. Neither module calls' code nor the kernel's outcomes. The pager makes it reachable: a page's first move took the disk fault.
- **Fixed:** f364c90c2 (the concurrent front's landing, under decision 191 (n)): the later-ask exception counts at both looks, a later ask under the key, sent after the failed answer's end was heard, told `Applied` at that very position. Rule B still judges every refused or failed answer the kernel gave, so a retry told `Replayed` onto a commit the failed try made still fails it (S-COMMIT-02's "every kernel operation"; judging only what a caller was told was a loosening, and was taken back before the landing). Red then green on one base: seed 11 at f09d84ed5 is red as above (trace 30a99d0291ad46ae, transition 12047), and green with only that exception's change over it (scratch c5b656f02, never pushed; trace b8f96ac3faa45865), both on ws-9 at opt-level 0 (run/logs/dstp-B/finding-201-seed11.log in the records). On main seed 11 passes at both c64b2f138 (trace 7a3736ddb879b17e) and f364c90c2 (2f9c1ddf01f323c3): the merges after f09d84ed5 moved its draw off the fault, so main has no red of it to turn green.

## 200. The simulator let the run's clock stand in for the wall clock of a node with no process

- **Scenario:** `a_storm_holds_every_invariant` seed 37, trace step 8520: node 1's process is gone by the time its authorizer would decide a caller's request, and the authorizer read the run's clock (635185 ms) in its place.
- **Found at:** main 744ad35ca.
- **Found by:** (e) reading: the inventory's E-L6 row (the simulator inventory in the records), the pointer turn's clock, and the lead's wall_on job. Then shown by a run.
- **Wrong:** the simulator, not the node. `Sim::wall_on`, which the authorizer, a start's asks, the following of grants and a node's program read, and the pointer turn's `NodeReads::now_ms` each read `cluster.now_on(node)` themselves. Each let the cluster's run clock stand in when the node had no process. A production node reads its clock (`Node::now_ms`, `Now::sample`) only from a process, and one with none decides nothing.
- **Shown:** a scratch diagnostic, never pushed, that prints each read of a node's clock with no process and its caller (run/logs/sim-core-4/wall-on-diag-*.patch, run by wall-on-redgreen.sh). At main 744ad35ca, seed 37 has one, the request handler's (run/logs/sim-core-4/wall-on-red-storm-37-at-main-744ad35ca.log). At this fix, the request handler finds no clock at the same step, and its caller hears the connection go (wall-on-green-storm-37-at-fix-5ae20412b.log). The trace hash and the verdict are the same at both: node 1's listing had already failed, so the clock that stood in decided nothing there. Once main had moved the storm's requests onto stream B's front, the same scenario and seed again, at main f364c90c2 and at this fix merged with it (65bf03031): at main, 14 reads by request handlers whose node had no process, each with the run's clock standing in (the first at trace step 10835, node 2); at the fix, the same 14, each taking the no-process path; the trace hash (fe3261ceaf72e18d) and the verdict (main's own red there, the audit's at transition 24154) the same at both (run/logs/sim-core-4/wall-on-red-storm-37-at-main-f364c90c2.log, wall-on-green-storm-37-at-merge-65bf03031.log). A first form of the diagnostic, with no caller named, ran at main on the storm at seeds 0 to 63, the schedules at 0 to 7 and the sample at 0 to 2, and was stopped once it had shown the case: in the 52 runs that had ended, callers of `wall_on` read a clock with no process 180 times, and the pointer turn's `now_ms` none.
- **Where:** the simulator: `crates/temper-sim/src/lib.rs` (`wall_on`, `OnThisNode`, `World::nodes`).
- **Fixed:** in the push that adds this entry. A node's wall clock is its view's, `NodeView::wall_ms`, the one read of it: `World::node` makes a booted node's view (`World::nodes` uses it), and `wall_on` is that view's clock, `None` for a node with no process. A request handler whose node has no process by the time it would decide decides nothing, and its caller hears the connection go (`NeverRan(NoConnection)`), as one whose node died with its listing out does. A request whose node has no process went with its ended life. A node with no process takes no program turn, pointer turn or grants turn's look. The pointer turn's facts take the node's clock as they are made, which no step moves while they are read.

## 191. At a stopped node's exit, the harness's `fired` skipped the harm an earlier step had left, which `landed()` still counted

- **Scenario:** none; shown by a run with a scratch diagnostic (below). 41 of 143 runs have a case, among them `a_child_is_reached_by_its_id` seed 0 (trace step 2246: a `SplitApart` on node 2 at step 2245, then node 2's exit) and `a_platform_fact_is_recorded_once` seeds 0 to 2.
- **Found at:** main a61c864c4 (fix A, the cut of an exit's records, on main). The skip itself is older: the exit's crash set `landed_seen` to the list's end from its first commit.
- **Found by:** (e) reading: the second rule-11 review of fix A (run/reviews/work-sc3-land-ab-code-d72fde689.md), and the review of 33b57b6fd before it (its point 1). Then shown by a run.
- **Wrong:** the simulator, not the node. In a step, `watch_before` can push a `Harm::SplitApart` through `cluster.harmed` (`crates/temper-sim/src/watch.rs`, the cut census) before `harms_before` is taken. At a stopped node's exit the step then set `landed_seen` to the end of the harness's list before `note_landed`, so that split never reached `fired`, the open windows' counts or anything read from them, while `landed()` counted it. The two counts of one run's harm disagreed, and `fired` said less harm landed than did.
- **Shown:** a scratch diagnostic, never pushed (run/logs/sim-core-4/exit-split-diag-9f52e1c19.patch), prints, at each exit step, the records pending from before it and `fired` for their kinds before and after `note_landed`. It ran on ws-7 on the storm at seeds 0 to 63, the two schedules at 0 to 7 and the 21-scenario sample at 0 to 2 (143 runs; run/logs/sim-core-4/exit-split-diag.sh). At main a61c864c4: 133 exits with a `SplitApart` pending, in 41 runs, and in each `fired` for `Partition` did not move ("Partition fired 17 -> 17"). At this fix (523703918, the same diagnostic as 4a1f6e242): the same 133 exits, each pending record counted ("17 -> 18"). Every run's exit code and trace hash is the same at both, so the fix moves only the harness's counts.
- **Where:** the simulator: `crates/temper-sim/src/lib.rs`, the step's end (`exits_own`, `rolls_own`, `note_landed`).
- **Fixed:** in the push that adds this entry (572a3f1f7, on work/sc2-exit-follow-2). An exit's crash cuts only its own records off the list and leaves `landed_seen` where it was, so what an earlier step left still reaches `note_landed`. The roll's own stop still skips to the end: that half stays open (run/unit-notes/new-dst-design.md, the fired-vs-landed row).

## 190. The simulator gave each node's egress no cluster API names, so S-DOOR-07's refusal of a call to the cluster's own API never ran in DST

- **Scenario:** none yet. The red is the plant writer's plant, which takes the egress adapter's ClusterApi refusal out (`crates/temper-egress/src/egress.rs`, `RefusedFor::ClusterApi`). The storm catches it once it names an API host for its nodes and an app of its run declares a destination at that host. That step is B's, once sim-vault's outside world for the storm is on main.
- **Found at:** main 912ea82b5, by reading `crates/temper-sim/src/node_work.rs` (row A1-18, kernel-owners', for decision 191 (h); the lead's check, 11 November).
- **Found by:** (e) reading, not a DST run.
- **Wrong:** the simulator, not the node. temper-serve hands each app's egress this cluster's own API names, as its operator gives them (`--api-name`, each held to `temper_egress::cluster_api::host_alone`; `OnThisHost::of`, `Egress::new(.., request handlers, &refused)`). So the request handler refuses an app's call to any of them as `cluster_api`, on every hop (S-DOOR-07, decision 191 (h)). The simulator made each node's request handler with no names (`Egress::new(client, request handlers, &[])`). So no node's outside work in a DST run could reach that refusal, and no run could catch it taken out: a stand-in above the I/O boundary.
- **Where:** the simulator: `crates/temper-sim/src/node_work.rs` (`NodesWork::on_node`), and `Options` in `crates/temper-sim/src/lib.rs`.
- **Fixed:** in the push that adds this entry.
  - `Options::api_names` holds the operator's API names, for every node. At the run's start each is held to `host_alone`, as serve holds `--api-name`, and a name that is not a host alone fails the start, as serve refuses to serve.
  - Each app's authorizer is made with them, as serve's is. There are none by default, as when serve is given none.
  - The deploy-time refusal (`temper_kernel::deploy::destination_naming_own_api`) is not part of this. It is held (docs/NOT-WIRED.md, promises/held.txt).

## 178. The assertion library saw a reply under its caller's name for the actor and its release under the simulator's, so a reply a current holder let go broke a_reply_comes_only_from_a_current_holder

- **Scenario:** `a_storm_holds_every_invariant` (the suite's storm, decision 189) at 522869136 (`work/dstp-B-suite-tenants`, stream B's storm of two or three tenants), red at seeds 2, 4, 5 and 7 of 0 to 7 (ws-8): "a_reply_comes_only_from_a_current_holder is broken: a caller of t00000000000000000000000000000001-a00000000000000000000000000000001-Counter-r0 got a reply to "…start…", which no check let go from a current holder" (seed 2, transition 877). Every one is a counter of tenant 1's app 1, on a `start` its caller heard `Applied { position: 0 }`.
- **Found at:** 522869136, by the suite's storm, seed 2; traced by the triage of the suite's first red (triage-t1), 11 November, with a scratch print (never pushed): the start ran on node 1 under epoch 1, its outcome waited behind ticket 1 with the start's body, and node 1's ownership check let ticket 1 go on a read that found node 1 the owner (`Released`, `found_own` true). Then the caller's `Answered` came. Stream B read the cause first, from the code.
- **Found by:** (a) DST, the suite's storm, seed 2.
- **Wrong:** the harness, not the node: the holder was the current one, and the library said it was not. The simulator hosts one tenant and app of its own, `RUN_APP` (t…01-a…01-), and tells what a holder does (`Started`, `Finished`, `Released`, `Restored`) under the actor's name with that scope taken off (`scenario_name`). A caller's `Answered` keeps the name the caller gave, and the storm names tenant 1's app 1's actors in full, as the kernel writes them. The library keys what a check let go by actor and request, so the release went under `Counter-r0` and the reply under `t…01-a…01-Counter-r0`, and the two never met. `a_restore_holds_every_answered_write` read its answered writes under the same caller's name, so for those actors it held a restore to none of them: a false red in one property and a pass for nothing in the other.
- **Where:** the simulator, `crates/temper-sim/src/assertions/simulator.rs` (`show_event`, `Event::Answered`).
- **Fixed:** in the push that adds this entry. A reply is seen under the name the holder's events give the actor, `scenario_name(runtime_name(..))`, whichever way its caller wrote it. The same storm with this change on top of 522869136 (scratch, never pushed), seeds 0 to 7 on ws-8: none red, where 2, 4, 5 and 7 were.

## 175. The simulator's pass drew the seed's faults on every tick, and off the seam brought no node back and ended no stall

- **Scenario:** `messages_land_in_their_senders_log_order`, red at 19 of seeds 0 to 19 on main cdf83ef4a, where its script's setup failed first ("Stick on Sink-k-together never reached its log: it holds []" at seed 0). With the setup asked by the one client on a scratch commit (8c4b18053, never pushed), 13 of the 20 failed later, after 20 minutes of `sim.pass` with the sinks freed: "Sink-k-together was freed and sent two messages, and its log holds ["Stick", "Free"]" (seeds 0, 1, 2, 5, 6, 8, 9, 10, 12, 15 and 18, and `Sink-k-apart` at 3 and 17).
- **Found at:** cdf83ef4a (the pass's draws are a5a8b009a's), by the triage of main's reds (triage-t2), 11 November. A scratch print of each node at the end of that 20-minute pass (8665b0e34: main with the setup asked by the one client and the print, never pushed) showed no node up at seeds 0, 2, 3 and 4, and only node 1, stalled, at seeds 1 and 5.
- **Found by:** (a) DST, with the seed's faults drawn in a wait.
- **Wrong:** the simulator, not the node. Since a5a8b009a each tick of `Sim::pass_where` draws a fault with its `Advance` and with each node's `Timer`, as the schedule draws one between its moves. The schedule also pairs its faults with its recoveries: `Move::Revive` boots a node that is down, and `Move::Resume` ends a stall. `pass_where` takes neither unless the run is on the seam, where it supervises. So a node a fault took down in a pass stayed down, and a stalled node stayed stalled, until the pass ended. A 20-minute pass is 1,200 ticks of 1 s, each drawing at least once, so it ended with the cluster down and nothing able to run. A production deployment's supervisor restarts a crashed process, and a stall ends. A pass under faults was therefore a fault-free path of another kind: nothing could go wrong because nothing could happen. `wait_out_an_answer` already supervises as its ticks pass.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs` (`Sim::pass`, `pass_where` and `pass_at_the_stores_pace`).
- **Fixed:** 532238bb7 (stream C, on main at 4ae0a56a8): on each tick of `pass_where` and `pass_at_the_stores_pace`, while the run's faults are on, a pass boots a node a fault took down, replaces one that has stopped, and resumes a node a wait's fault stalled once the stall has lasted a lease; nodes the script itself took down or stalled are left as they were. Stream C's run of `messages_land_in_their_senders_log_order` at seeds 0 to 19 on ws-3: 20 red before, 15 after, none of them the cluster-down end.

## 167. A drawn fault handed a restore torn bytes as if whole, which no production node's bucket client does

- **Scenario:** start-path and kernel scenarios, green on main, red under the TornRead kind stream C drew for a night: `a_start_checks_read_authorization` 0, `a_stored_file_that_does_not_read_ends_its_start` 1, `first_start_records_the_platform_issuer_once` 2, `ingress_lists_only_the_requested_actors_files` 0, `ready_means_recovered` 1, `boot_with_a_corrupt_record_and_a_malformed_bundle` 0, `a_start_that_panics_stays_in_its_app` 0, `a_bad_row_fails_its_own_start` 1 and 2, `a_configured_value_that_differs_is_reported_not_applied` 0, `a_first_ask_that_fails_is_asked_again` 4: "<actor> on node <n> reports Failed CorruptRecord, and nothing the script did to it says so".
- **Found at:** a3b3738a5 (`work/dstp-c-waits`) and 2a43d7c6c (`work/dstp-c-kinds-main`), landing runs at the checks' seeds; read as a fault no production system has by the temperd hunt (upstream ede7e3153) and by stream C, 11 November.
- **Found by:** (e) reading: stream C first took it for a runtime bug (a torn read of an actor's file in a restore becomes `FileUnreadable` in `vendor/temperd/crates/storage/src/local.rs`, which v2's kernel makes a final `StartFailure::CorruptRecord`). The temperd hunt then read upstream, which unloads the actor and restores it afresh on its next message, and whose bucket client fails a cut body.
- **Wrong:** the simulator, not the node. The harness's `Step::TearRead` hands a restore's GET back as `Found` with half its bytes. A production node reads the bucket through `temperd_s3`, whose `get` takes the body with `object.body.collect().await` (aws-sdk-s3): a body cut short of its length fails there, and the storage core hears `Response::Failed`, never torn bytes as data. A restore reads its files from the bucket, not the local disk, and a local disk's torn data is a torn write after a power loss (TornWrite) or a changed byte (DiskCorrupted), both drawn already. So TornRead drew a failure no production node meets, and its reds said nothing about one.
- **Where:** the simulator: the TornRead kind on `work/dstp-c-kinds-main` and `work/dstp-c-waits`, never on main.
- **Fixed:** in the push that adds this line: TornRead is gone from the kinds before either branch lands. A GET whose body is cut is a failed read, which StoreReplyLost's lost and dropped requests already draw. The host-conformance kit's own TornRead condition (S-LOG-06, `KitFault::TornRead`) draws the same `TearRead`; whether the kit should keep it is Sesh's question, in stream C's morning notes.

## 103. A scenario of the API's routes fills no `{handle}`, so it has failed since the vault's route was listed

- **Scenario:** `an_app_is_described_from_what_it_serves` seeds 0 and 1, at c1a212c1, 4ead8576 and 2b2acc31, with `POST /apps/{app}/vault/{handle} is on the list and undeclared: 404 {"code":"undeclared_route","names":"POST /apps/1/vault/{handle}"}`.
- **Found at:** 22328ea6, which lists `POST /apps/{app}/vault/{handle}` in `KERNEL_ROUTES`, read from the code; seen failing at the three commits above.
- **Wrong:** the scenario asks each listed route with its placeholders filled, and fills `{tenant}`, `{app}`, `{proposal}`, `{owner}` and `{readable}`, not `{handle}`. So it asks for a vault key named `{handle}`, which `Name::parse` in `post_route` refuses, and reads the route as undeclared though it is declared. The route is not wrong. Whether this scenario fails in the checks' dst part was not looked up.
- **Where:** the scenario, `scenarios/read/api-and-install/an_app_is_described_from_what_it_serves.rs`, which only its writer may edit.
- **Fixed:** by finding 116's route change (19f2a4962), which the lead ruled the route's, not the scenario's: a listed route answers as declared whatever its segment holds, so the scenario passes as it is written.

## 104. A scenario wrote a number with a leading zero and expected it taken

- **Scenario:** `a_read_gives_what_a_move_takes` seeds 0 to 2, at c1a212c1, before it reached main: `a write again, once the faults are over should have gone through, and got 400 ... WrongType`.
- **Found at:** c1a212c1, its first run past its first assertion.
- **Wrong:** under faults it wrote `0` and then thirty digits as its first record's kept `total`. No number is written that way, and `Int::from_decimal` rightly refuses it, so the scenario's own expectation was wrong.
- **Where:** the scenario.
- **Fixed:** 599358fd, before it reached main: each record's digits start at 1, and its red was taken again, at 599358fd and then at d45e66b8.

## 108. A scenario judged a node lost for good by what another node's request handler said

- **Scenario:** `a_failed_listing_does_not_report_absence` seed 1, trace `b5ef6c56b62ec5fd`, in the after-each-landing part of the checks at 1762198d, ff9d9256, c2ed155c and aa644185, with `transition 1043: node 2 is cut off from the bucket, so no listing of nothing-1 can have ended, and its request handler told a read Some(Absent { reflects: Reflects { actor: "nothing-1", position: None } })`. At 0136937c, main just before the latest temperd landed, the same part passed it on seeds 0 to 2.
- **Found at:** 29e686ab, the merge that brought the latest temperd to main. It fails there the same way, with the same trace. That merge changes neither `Sim::call` nor the scenario. The pinned runtime's new steps change what seed 1 draws, and so the seed now reaches this.
- **Wrong:** round 1 found node 2 cut off and asked its request handler to read `nothing-1`. Node 2 was lost for good at 117,383 ms with that listing still out, so that ask was told nothing, which is right. The round's second ask was also of node 2, and it went to node 1, because `Sim::call` gives a call asked of a node lost for good to the first node up. Node 1 was not cut off, so its listing ended with no files and its "absent" was right. `says_nothing_of_it` then checked whether node 2 was cut off, not the node whose request handler answered. No request handler behind a cut said "absent". Prints on a build of 29e686ab that never lands (cd7eedc5 and 10507701) showed this: the cut on nodes 2 and 3 from 86,534 ms, node 2 lost and not returning at 117,383 ms, and the next call asked of node 2 going to node 1, whose listing went out and ended at 117,383 ms.
- **Where:** the scenario, `scenarios/kernel/start-path/a_failed_listing_does_not_report_absence.rs`, which only its writer may edit. Its writer is gone, so the lead gave it to the agent that found this.
- **Fixed:** e5057742. `Sim::call` now says whose egress adapter took the call, `starting.rs`'s `whose_authorizer_for` passes that on, and the scenario judges that node by its own cut. A node lost for good is still asked, as an outside caller asks it. The red of seed 1 on main is at 7b559cf3, from a run at 65caae3f. The fix changes the scenario's own file, so that red can't join a green, and the scenario counts for nothing until it has a red of its file as it now stands.

## 87. The chain's floor met a seed that drew no fault that brings a holder back

- **Scenario:** `the_chain_stays_whole_across_restarts` seed 36: "no holder came up on a log a caller had a head of: Reached { receipts: 145, repeats: 40, reads: 34, ranges: 34, walks: 298, restores_with_a_head: 0, tails_replaced: 0 }".
- **Found at:** the checks' `60-dst` at a24e6008, 1 seed of 200. Replayed at a24e6008, 309354f8, 57f27606 and f69445b1, the same each time. The scenario came to main at a524e9bb, so no commit before it can say.
- **Wrong:** a run has to bring a holder back on a log a caller had a head of before it has said anything of a chain through a recovery, and that floor is right. A probe at f69445b1 shows what the seed drew in its 4,000 steps: 2 stalled holders, 2 delayed, 2 duplicated and 1 reordered message, 1 lost store reply, 1 corrupted upload, 6 full disks and 1 clock skew. There was no crash, takeover, torn write or lost fsync, so no actor was ever restored. Nothing in any chain was wrong. The run simply never met what its floor asks for.
- **Where:** the scenario, `scenarios/kernel/log-chain/chained.rs`.
- **Fixed:** in the push that holds this line. A run goes on under the same seed's schedule, faults and all, for at most three more runs of its steps, until a holder has come back on such a log. A seed that met it already goes no further. Every floor and check stands. Both chain scenarios took a new red at fdeb9747, with the chain's line broken for one commit, and seed 36 passes at 56a3ae8f.

## 73. The simulator's node asks its grants again only on a clock, where a production node asks on each control commit

- **Scenario:** `a_role_given_lets_its_first_move_through` seeds 0 to 4, red on main: "Zoe holds the filer role, and her File on filed-814 at the authorizer was told Refused { reason: PolicyRefused }" at b5e932b4. The trace has moved since its red at a8f6680d, since the authorizer now reads the node's own life (`Cluster::given_of`).
- **Found at:** b5e932b4, on `work/deploy-board`.
- **Wrong:** `temper-serve`'s `follow_grants` asks an app's control actor for its grants again on each commit of it that the node confirms. The simulator's grants turn (`a_grants_turn_on_each_node`) asks only on `FollowedGrants::next_ask`, once `GRANTS_ASK_AGAIN` has passed, so at the authorizer a role given since is read under the grants from before it. The simulator's start and grants turns are a copy of what serve does, as are `LearnedGrants` in both, which follow the grants of an app a node found in its store as it ran.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs`. A fix that asks again on each confirmed control commit was written (e5c89821, on `work/deploy-board`) and not landed, since it grows the copy. dst-fix-prod is replacing the copy with serve's own shell, and this goes with it.
- **Fixed:** 48289031d (11 November): `temper_host::grants::NodeGrants`, one following of a node's grants that serve and the simulator both run, asks again on each control commit the node confirms (`NodeGrants::on_commit`), and the simulator's own grants turn is gone. Not rerun for this line: whether `a_role_given_lets_its_first_move_through` passes is its newest answer on main's to say.

## 66. The scenarios of unique keys and of the route never went through a node's request handler

- **Scenario:** every scenario in `scenarios/kernel/unique-key-claims` and `scenarios/read/real-app-inputs`.
- **Found at:** 73ee1a47, by finding 65.
- **Wrong:** `Run::call` in `accounts.rs` and the route's world in `real-app-inputs/world.rs` hand each ask to `Sim::send`, straight to the actor. A production node's route sends each through `intercept`, which the simulator has as `Sim::call`. So no scenario of a claim met the request handler, and finding 65 went through all of them.
- **Where:** the scenarios.
- **Fixed:** in part: `Run::authorize` and the scenario of finding 65. The others still send to the actor.

## 71. No scenario put a node's request handler under the grants its node follows

- **Scenario:** none caught finding 70.
- **Found at:** use on main b57684eea.
- **Wrong:** the scenarios of a request handler on an actor with no files (`start-path`, `ingress_checks_policy_first`) serve apps whose policy reads no grant. Every scenario with grants gave its machine a constant `Authority` by `MoveTable::policy`, which a node never does. So the path that runs in production, a node following its app's control actor and its request handler deciding under that, was never run with a grant in it.
- **Where:** the scenarios, not the simulator, which does follow an app's grants on a node.
- **Fixed:** `a_role_given_lets_its_first_move_through` gives the role through the app's own control actor and moves at a node's request handler. That scenarios build their own request handler and grants at all is the DST audit's finding 3, an audit kept in the build records and not this file's finding 3, which dst-fix-prod has.

## 61. The simulated disk takes a file name of any length

- **Scenario:** none. Found from finding 59, which the host's disk showed and no seed can.
- **Found at:** d638a821.
- **Wrong:** an OS file system refuses a name past 255 bytes with `File name too long`, and `simdisk` takes any name, so no scenario can reach what a long record id does to a node.
- **Where:** the simulator's disk, `vendor/temperd/crates/simdisk`.
- **Fixed:** 8f8ea759. The disk refuses a part of a path past 255 bytes, in a write, a directory's making and SQLite's open, with what the OS says, and the simulated bucket refuses a key past 1,024 bytes, as S3 does.

## 67. The simulator's driver ran no handler between a node's turn and its work

- **Scenario:** `a_handler_between_a_turn_and_its_row_is_in_the_drain`, with finding 68.
- **Found at:** the board model's F-1, `models/kernel/stateright/board`, on `work/deploy-board` at 33a9ffb9. No scenario could.
- **Wrong:** `node_turns_while_any_works` applied a turn's work at once, with no handler between. A production node's driver is a thread of its own (`temper-serve`'s `keep_running`), and its board a call away, so a handler can start there. So a rule that rests on a turn and its work being one step held only here. It also let two asks of a pointer be out at once, which `temper-serve` can't, and that is the model's F-2.
- **Where:** the simulator.
- **Fixed:** this push. When a turn would move a row, the node's executor goes on for what the seed draws, and `Sim::when_a_row_moves` holds a script's request for that moment. An ask's reply now says what it is from before, so two out can't clear what the node wants.

## 11. The simulator's wake hid finding 1

- **Scenario:** `timer_is_delivered_while_set` seeds 53 and 95, once an audit made the wake go where release sends it.
- **Found at:** ca704542.
- **Wrong:** the simulator routed a wake to the holder, a route the release runtime doesn't have, so the timer scenarios passed.
- **Where:** the simulator.
- **Fixed:** f8431cc9.

## 12. The audit judged a send by the wrong run's reply

- **Scenario:** `a_log_replays_as_the_run_did` seeds 187, 192 and 194. Later `faults_stay_on_through_an_install_and_a_roll` seed 53 and `rare_steps_are_judged` seeds 1 and 2.
- **Found at:** 801f9157, the first run of the checks on main.
- **Wrong:** a frame that arrives twice runs a relay twice, and each run sends its own copy. The audit kept only the last run to send each message, so it failed a released send because the second run's reply was still waiting. The runtime did nothing wrong.
- **Where:** the simulator, in the harness's audit.
- **Fixed:** a0cf4622. Since d58fcf1e a frame no longer runs a relay twice, so nothing tried reaches this now: with the old audit put back, 100 seeds each of `rare_steps_are_judged`, `a_log_replays_as_the_run_did` and `answers_hold_under_heavy_load` all pass.

## 13. A script's lost node could be gone for good

- **Scenario:** `machine_faults_outlast_a_restart` seed 4, 66 of 200 seeds.
- **Found at:** 257e97c6.
- **Wrong:** a node a script lost for its own purposes drew "gone for good" from the seed, so the script's boot of it was refused.
- **Where:** the simulator.
- **Fixed:** c6ceb303.

## 14. The Takeover fault sent a move to the wrong actor

- **Scenario:** not recorded. About 0.2% of seeds failed.
- **Found at:** not recorded. 8331edb2 is the commit before the fix.
- **Wrong:** the fault sent the workload's next request to whichever actor was restoring. A move on one record landed in another actor's log, and the next move on that record found no such record.
- **Where:** the simulator.
- **Fixed:** 855f8714.

## 15. The Takeover fault still re-aims every other request

- **Scenario:** the workload in `scenarios/tenant/platform-logs-and-apps`, seed not recorded.
- **Found at:** not recorded. It showed on the platform machine's first run, written up in 028b845d.
- **Wrong:** a platform request is not a move on its own actor, so 855f8714 doesn't cover it. An answer could come from another tenant's log, which gave a false "a deleted tenant's binding was read". A relay in `fault_list` hit the same thing, in 12a1b097.
- **Where:** the simulator.
- **Fixed:** in the first-path push: a request that names its actor whole is never re-aimed. Before it, `two_tenants_race_for_one_pair` seeds 108 and 134 saw one tenant's binding request committed in another tenant's log. 028b845d worked around it: the workload reads an answer only from the log it asked.
- **Also fixed:** for a platform request, 07ce9d8b, on the branch `work/platform-logs-and-apps` and on main since, which keeps it on the log it names. The workload's way around it, 028b845d, is gone, and an answer from any other log now fails its run. Any other request a move's check doesn't recognise, like the relay in `fault_list`, is still re-aimed, so that part is open.

## 16. A timer storm's third node had nobody looking after it

- **Scenario:** the timer storm over Messaging, on the timer branch: 4 of a soak's 5,000 seeds, as e3fd89f44's message says. Seeds not recorded.
- **Found at:** not recorded. 11000f90 is the commit before the fix.
- **Wrong:** a storm on two nodes booted a third that nothing looked after, so one left shutting down kept the scanner's record and its actors for good.
- **Where:** the simulator, in the harness's storm.
- **Fixed:** e3fd89f4. The storm over Messaging and this fix in it both went at 868853bea, with upstream's main as it is (decision 169; `vendor/temperd/VENDORED.md`, "Dropped, because they fix temperd"), so nothing in the tree runs that storm now.

## 17. A simulated disk kept shared memory after its directory was removed

- **Scenario:** `answers_name_their_actor_and_position` seed 90.
- **Found at:** 855f8714, which moved that seed's schedule onto it.
- **Wrong:** a connection that couldn't finish closing on a full disk left its `-shm` behind, keyed by path. Every database later restored under that name on that node read it and failed with a disk I/O error, so the actor could not load there again. An OS file system removes `-shm` with the directory.
- **Where:** the simulator, in the simulated disk.
- **Fixed:** ec833cf7, then dropped at 868853bea with upstream's main as it is (decision 169; `vendor/temperd/VENDORED.md`, "Dropped, because they fix temperd"), so `SimDisk::remove_all` leaves a file's shared memory behind again: open upstream. Its regression scenario is `holder_serves_again_once_its_disk_has_room`, which fails on any seed at e681db7e, before the fix. Not rerun for this line.

## 18. The assertion library credited a repeat with a write that a lost tail had named

- **Scenario:** a scratch run of 16 clients over 16 of commit-core's orders, seed 1, which retried under the same key, at 9a9b5fbd on `scratch/load-measure`. Not on main: it was the experiment that led to the driver. No scenario on main can reach it, since none sent one body twice until the driver.
- **Found at:** 9a9b5fbd.
- **Wrong:** `a_restore_holds_every_answered_write` said `o10 restored at epoch 30 without write commit/00000000000000000007, answered in epoch 26`, and no caller was told of that commit. A write is named by its position, and `made_for` kept what each request had ever made, across epochs. A lost tail had held `Hold/c6-126` at position 7, and in epoch 26 `AddLines/c2-124` filled that position with a commit no caller heard of. When a repeat of `Hold/c6-126` was refused and its reply was let go, the library credited it with position 7, as if that commit's receipt had gone out. The event trace shows the restore held every position actually answered.
- **Where:** the simulator, in the assertion library.
- **Fixed:** b342050b. What the newest holder's restore holds is what is left of what requests made, so `made_for` forgets the rest. A write a caller was in fact told of stays owed: the property judges the restore before anything is forgotten, and `checks/45-assertion-backends` still breaks it on its planted runs.

## 19. The assertion library credited one reply with another run's write of the same request

- **Scenario:** at 5229417a, `commit_holds_the_whole_move` seed 165, `kernel_commit_is_one_append_as_the_platform` seed 64 and `a_delivery_fires_only_a_live_due_arming` seed 152.
- **Found at:** 5229417a. Earlier runs of the checks may have met it too: a repeat that commits twice reaches this, and the seeds move.
- **Wrong:** `a_restore_holds_every_answered_write` said a restore had lost a write no caller was told of: `h2 restored at epoch 2 without write commit/00000000000000000002, answered in epoch 1`, `k1 restored at epoch 3 without write commit/00000000000000000004, answered in epoch 1` and `faulted-ticket restored at epoch 3 without write commit/00000000000000000007, answered in epoch 2`. The library keeps what a reply lets go by actor and request body, in `ended` and `let_go`. A frame that arrives twice runs one body twice, each run commits at this commit, and the reply to one run is credited with both runs' writes. The other run's commit can still be unstored when a crash takes it.
- **Where:** the simulator, in the assertion library.
- **Shown:** with a print of `let_go` at each reply, h2's reply `Applied { position: 1 }` is credited with commits 1 and 2, k1's `Applied { position: 2 }` with commits 2 and 4, and faulted-ticket's `Applied { position: 6 }` with commits 6 and 7. In those three runs no caller was told positions 2, 4 or 7. With ec833cf7, finding 17's fix, added at 5229417a, all three fail with the same trace, so that disk bug isn't the cause. With the `made_for` changes of finding 18 (b342050b, 918c5666) added at 5229417a, all three still fail, because the property judges a restore before it forgets anything.
- **Also seen:** at d69b3f55, on a branch before S-COMMIT-03, `cause_is_in_every_request`, `engine_error_on_a_fire_is_journaled`, `erroring_statement_is_never_skipped`, `exhausted_budget_is_an_engine_error` and `over_large_request_is_an_engine_error`, 7 of 36 seed runs. In the one seed traced, `exhausted_budget_is_an_engine_error` seed 4, a duplicated request committed `commit/3` and `commit/4`, the first run's reply was credited with both, and a restore held `commit/3`, the one actually answered. With S-COMMIT-03 on main and each ask under a key of its own, all 13 of those authorizer scenarios pass 200 seeds, at 66b219f5. That shows the authorizer's scenarios no longer reach it, not that it is gone.
- **Also seen:** at d69b3f55, on a branch before S-COMMIT-03, `cause_is_in_every_request`, `engine_error_on_a_fire_is_journaled`, `erroring_statement_is_never_skipped`, `exhausted_budget_is_an_engine_error` and `over_large_request_is_an_engine_error`, 7 of 36 seed runs. In the one seed traced, `exhausted_budget_is_an_engine_error` seed 4, a duplicated request committed `commit/3` and `commit/4`, the first run's reply was credited with both, and a restore held `commit/3`, the one actually answered. With S-COMMIT-03 merged and each ask under a key of its own, all 13 of those authorizer scenarios pass 200 seeds, at d76d5dd7. That shows the authorizer's scenarios no longer reach it, not that it is gone.
- **Not shown:** why the three seeds pass at main's tip. S-COMMIT-03's dedup, which landed after 5229417a, should stop a repeat from committing again, and a move's second run then writes nothing, but the schedules moved too. No one has run these three seeds at 5229417a with dedup alone added.
- **Fixed:** 00569c7a, under finding 29: `ended` keeps what each run of a request left, oldest first, and a check lets go only the run it releases, so a reply can no longer be credited with another run's write. Finding 20 still stands of itself.
- **Reached again:** `a_commit_holds_each_follow_on_as_declared` seed 131, at f12e7d63 on branch `dev/dst-strength-seed-131`: `f1 restored at epoch 4 without write commit/00000000000000000001, answered in epoch 3`. The reply credited there said `Refused`, and the commit is the duplicate run's. So a first run that writes nothing reaches this too, with no restore involved in making it, as finding 20 shows. Scenarios that came of `docs/DST-STRENGTH.md` leave duplicated frames out until this is settled, unless they ask for one themselves. Since d58fcf1e a copy of a frame runs nothing, so a copy no longer reaches this and that seed passes.

## 29. The assertion library credited a reply with a later run of its request

- **Scenario:** `answers_hold_under_heavy_load` seed 176 at 9ddc2246 on `scratch/heavy-try`, 1 of 200 seeds. No scenario on main could reach it before this one, since it takes one body running twice in one epoch.
- **Found at:** 9ddc2246.
- **Wrong:** `a_restore_holds_every_answered_write` said `load-0 restored at epoch 4 without write commit/00000000000000000003, answered in epoch 2`, and no caller was told of that commit. On one holder, `FinishLine/c6-25` ran and was refused, and a repeat of it ran after the line existed and committed at position 3. The library kept what both runs made under one entry, so the check that let the first run's refusal go also let go position 3, which was not yet durable. The node died before it was, and losing it was legal.
- **Where:** the simulator, in the assertion library.
- **Fixed:** 00569c7a. A holder's entry keeps each run's writes in the order its runs ended, and a check lets go only the run it releases. With one run to a body, which is every scenario before the driver, it says what it said before. `checks/45-assertion-backends` still breaks it on its planted runs.
- **Reached on the Quint path:** 9 of 280 runs of private ports through `scenarios/kernel/quint-apps`' path, at seeds 1 and 2, before 00569c7a. In all 9 the "lost" write was at a position no reply had told any caller, by that scenario's own restore check, and all 9 pass with 00569c7a on the same schedule. None was a lost answered write.

## 26. A drive could never end while a disk stayed full

- **Scenario:** `every_asked_effect_reaches_egress` seeds 34, 147 and 229, in this unit's first runs of it.
- **Where:** `Sim::pass_where`. It drove every step of work between ticks of time, and finding 25's loop has no end with no time passing, so a run that had done nothing wrong failed as wedged.
- **Fixed:** `Sim::work_of_a_tick`, in the push that adds this line.

## 27. A wake delivered to its own node read as crossing a cut

- **Scenario:** `every_asked_effect_reaches_egress` seeds 436 and 752, in this unit's first runs of it.
- **Where:** `watch.rs`, `crosses_the_line`. Scans on two sides of a cut can each hold a wake of one entry, and the check read the first it found, not the delivering node's own, so a run that had done nothing wrong failed with "DeliverWake crossed a partition".
- **Fixed:** the check now holds it to all of that entry's wakes, in the push that adds this line.

## 30. A roll going when the faults ended left a node draining for good

- **Scenario:** `ready_means_recovered` seed 51.
- **Found at:** on the way to S-CLUSTER-03's green, on a commit that did not reach main. The seed may have moved since.
- **Wrong:** `Sim::quiet` says every node ends up serving, and a roll's moves are made only by the seed's schedule. A roll that had drained node 1 when the faults ended never stopped it. With node 2 lost for good, every read sent through node 1 was refused as `ShuttingDown` for the rest of the run, until its budget ran out.
- **Where:** the simulator.
- **Fixed:** in the push that holds this line: `quiet` takes a roll under way to its end, by the roll's own moves.

## 31. A node that woke in quiet with its lease gone stayed stopped

- **Scenario:** `first_start_records_the_platform_issuer_once` seeds 6 and 8. Before that, `moves_run_under_the_hash_their_position_named` seeds 10, 31 and 32 of 40, at 6ea10c0b on the branch `unit/deploy-one-node`, fixed there at e20e62c6.
- **Found at:** on the way to S-CLUSTER-02's green, on a commit that did not reach main. The seeds may have moved since.
- **Wrong:** `Sim::quiet` replaced what had stopped and then let time pass. A node that woke from a stall with its lease long gone looked at it only during that time, and stopped, so nothing replaced it, and every ask sent through it was refused as `ShuttingDown`.
- **Where:** the simulator.
- **Fixed:** in the push that holds this line: `quiet` replaces what has stopped again after that time passes, as `deploy-one-node`'s simulator does.

## 217. A scenario's "nothing tested" line fails by chance on a run of seeds (numbered 34 until 13 November, when two findings held it)

- **Scenario:** `full_disk_stays_full_through_a_restart` seeds 107 and 108.
- **Found at:** the checks at 29baab93, and again at 229d3186. Which seeds it meets moves with the schedule.
- **Wrong:** each seed looks at itself and the next 7, and fails with `no restore looked for an answered write` if none of the 8 runs restored an actor over a write it had answered. Nothing is missing from any restore. Counted at 229d3186 over seeds 0 to 199, 109 of 200 runs have no such restore, and seeds 107 to 115 are nine of them in a row, so only the two looks that start at 107 and 108 meet nothing else.
- **Where:** the scenario.
- **Not shown:** how often a run of the checks meets it. If the runs are independent, about 0.7 runs of that kind fall in 200 seeds, so about half of all runs of the checks would, on an estimate and not a count. It passed on runs of the checks before 29baab93 and may do so again when a schedule moves.
- **Fixed:** in the push that holds this line: the scenario looks at 16 runs for each seed, with the same assertions, under a new red. All 200 seeds pass at fe229fce, each twice. On the rate counted above that is about one run of the checks in 200, an estimate.

## 43. The timers' heavy scenario's floors fail by chance on a run of seeds

- **Scenario:** `timers_fire_once_under_heavy_load` seeds 835 and 962 at ff96bf73, and seeds 567, 705 and 868 at c66f35bb and at 0815ff12.
- **Found at:** 1,000 seeds at ff96bf73. Which seeds it meets moves with the schedule.
- **Wrong:** a look runs at most 3 seeds and fails if they fall short of a floor per run, and the floors were set over 200 seeds. Nothing is missing from any log. Counted at c66f35bb over seeds 0 to 1,002, `answered` has a median of 463 a run and a floor of 280, and its worst three in a row come to 788 against the 840 they need. Seed 567 fell short on fires alone, 134 of 141, and seed 868 on receipts and fires.
- **Where:** the scenario.
- **Shown:** those counts, replayed through a look's rule, fail on exactly the seeds and floors the actual run did. Replayed with a look of at most 4 seeds, 2 of 1,000 still fail, and with at most 5, none. A probe with `MOST_SEEDS` at 5, every floor as it stands and a 40-minute watch passed 1,000 of 1,000 through `temper-v2 dst` at c66f35bb and at 0815ff12.
- **Fixed:** on Sesh's ruling, a look of this scenario runs at most 5 seeds, every floor as it stands, under a new red at ee220399. The 20-minute watch stays, and with finding 50's ceiling no seed of 1,000 comes near it. Its floors, which 3dd5cb99 and ce22a7db had lowered to fit bad seeds, are back at ANSWERED 320, RECEIPTS 160 and KILLED_IN_RECOVERY 11 at 141ddbbe, and none of 1,000 seeds fails on them.
- **Also met:** `answers_hold_under_heavy_load` seeds 114 and 115 at 982abebf, the same way: their three seeds answered 167 and 186 a run, against a floor of 190. Its looks stay at 3 seeds as ruled, and its floors stand. The runs of the checks at 7be71e1a and a24e6008 failed on seeds 39, 114 and 115 of it, both before the ceiling: at 7be71e1a they answered about 187, 142 and 160 a run over 3 seeds, under the floor of 190, and nothing in a log was lost. It now runs 4 times the bucket's ceiling (finding 50), 28,000 steps and 128 last asks, and at 7410524e none of 1,000 seeds fails, those three among them.

## 218. An image read in one run changed what the next run wrote to disk (numbered 44 until 13 November, when two findings held it)

- **Scenario:** none of v2's: each of its scenarios runs in a process of its own. temperd's own `a_seed_reproduces_the_same_run` and `a_saved_schedule_replays_exactly_after_a_json_round_trip`, and the same pair for the execution, messaging and timer storms, under `vendor/temperd/scripts/run_tests.py`.
- **Found at:** a9623912, by an audit of temperd's own tests. 109c8e2c brought it in: `a_seed_reproduces_the_same_run` passes on its parent, 700285c8, and fails on it.
- **Wrong:** the memo of images read, added to make a sweep cheaper, outlived its run. A second run of a seed in one process, or a replay of it, wrote other bytes to its disks. Its trace and its notices were the same, so nothing that compares those saw it. The likely reason is that a read through a database draws on SQLite's one random generator, so a run that found an image already read drew less and wrote other salts. A new run forgetting the memo is the only change that made all eight pass. A run in a fresh process was never touched: at a9623912 with no fix, seeds 0, 7 and 41 of the first storm, three fresh processes each, gave the same disks every time.
- **Where:** the simulator, in the harness.
- **Fixed:** 50f08cb0.

## 53. The seed's faults could not reach an actor listing

- **Scenario:** `a_failed_listing_does_not_report_absence` seed 0.
- **Found at:** cd57ccf9, by an audit reading `Sim::call`. On record at fad711fa.
- **Wrong:** `Sim::call` read `stored_keys` with no step, and failed only on a script's `fail_listings`, so a partition or a lost reply never touched a listing. A node cut off from the bucket told a read of an actor with no files it was absent, which a production listing could not have said. So the request handler's "never absent" had been checked only when a script asked.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs`.
- **Fixed:** this push. A listing behind a cut sits where it is, as any request of the bucket does, and the seed's schedule goes on until it can end. On a node that dies with one out, it asks again when the node is back.

## 106. An actor listing in the simulator was code no node ran

- **Scenario:** `a_drawn_fault_reaches_an_actor_listing` seeds 0 to 3 at 4299ad59, and the DST review's R-7.
- **Found at:** ddf7b982, 3663cb3e and 1ee9bdc6, by the DST review reading `Sim::call`.
- **Wrong:** after finding 53 `Sim::call` still took `has_files` from `stored_keys`, and rules of its own said what a listing did behind a cut and when its node died, and that a node holding an actor needs no listing. No request reached the simulated bucket, so no fault drawn could reach a listing but a cut, and `listings_fail` was a flag read in the same place.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs`.
- **Fixed:** this push. A production node has asked through its request handler since 30bd3500. Both now go through `temperd_storage::names::Listing` and `temper_host::intercept::intercept`, and each page is a request of the bucket: `Node::has_files` on a production node, `Step::ListFiles` in the simulator, where the seed carries, loses or drops it. `listings_fail` now drops that request. What a caller does when a request handler has failed is the caller's own, in `Run::authorize`.

## 50. The simulated bucket serves about 30 requests a simulated second, however many wait

- **Scenario:** `timers_fire_once_under_heavy_load` seed 995 at ff96bf73 and seed 255 at 0815ff12, both on a lease of 3 seconds, which fail on a 20-minute watch. The same stops on seeds 8, 9 and 20 of earlier shapes.
- **Found at:** 9ddc2246, where it first failed a seed. It was held in "Not sure" as overload or the clock until this entry.
- **Wrong:** a bucket request waits for a random pick among those outstanding, and time moves per transition, so the simulated bucket is one server for the whole cluster. It has a fixed ceiling, and a request's wait grows with the queue. A lease of 3 seconds gives up on a request at 600 ms, which about 17 outstanding requests reach, and then a node stops. The release runtime has no such queue: `carry_out` spawns each request as a task of its own, and lease and owner requests run on a control runtime kept apart from transfers (`vendor/temperd/crates/runtime/src/lib.rs`).
- **Shown, the ceiling:** at ca4cc1c5, over 200 seeds, a busy bucket served 24 to 31 requests a simulated second on every lease and in every stretch after the faults, whatever the demand. A request waited 35 ms with at most 1 outstanding when it was sent, 77 ms with up to 4, 267 ms with up to 9 and 499 ms with up to 19, on a lease of 3 seconds.
- **Shown, the stops follow the queue:** on seed 995 at ff96bf73 every one of the 9 stops in the 20-minute watch came within 11 seconds of a scan's burst of 14 or more wakes, and none of the 12 bursts of 10 or fewer was followed by one. `load-0-3`'s wakes at 352, 399, 459, 577, 818 and 1,300 seconds fall in those bursts, because tickets that failed together double their backoff together. Node 2 did nothing to earn it.
- **Shown, the dose:** the same 54 seeds at ca4cc1c5, all on a lease of 3 seconds, watched for 60 minutes, with each ordinary move of time after the faults divided by k, so the ceiling rises by k, an idle cluster's jumps to its next timer stay, and the run under faults is the same run. All passed. The patch is on the local branch `scratch/clock`, and it never landed.

| k | Requests a simulated second, busy | Stops a run: last asks, watch, last looks | Last arming ended after the asking stopped, minutes: median, p90, most |
|---|---|---|---|
| 1 | 29 to 30 | 15.3, 3.4, 23.9 | 11.6, 15.7, 18.0 |
| 2 | 55 to 61 | 1.0, 0.2, 0.1 | 9.2, 11.0, 13.3 |
| 4 | 98 to 123 | 0.8, 0, 0 | 8.9, 9.9, 10.3 |
| 8 | 163 to 249 | 0.7, 0, 0 | 8.8, 9.9, 10.3 |
| 32 | 324 to 1,030 | 0.7, 0, 0 | 8.9, 10.0, 10.4 |

- **Shown, the watch:** over seeds 0 to 999 at ca4cc1c5, 263 on a lease of 3 seconds, watched for 60 minutes: the last arming ended 11.6 minutes after the asking stopped at the median, and 21.0 at most, on seed 255, the only one past the 20-minute watch. On seeds 200 to 999 with k at 4, the most was 10.9. On leases of 10 and 20 seconds, over seeds 0 to 199, the most was 12.3. Earlier schedules reached further: seed 995 at ff96bf73 ended at 35.2 minutes, with `load-0-3` firing at 26.4, and passes on a 40-minute watch, as 1,000 of 1,000 seeds did at c66f35bb and at 0815ff12. A 40-minute watch covers this ceiling, and nothing else here needs it.
- **Shown before this, a probe that holds time:** at c66f35bb over seeds 0 to 199, with time kept from moving while a bucket request waits once the faults have ended, stops after the faults fell from 2,061 to 39 on a lease of 3 seconds, from 48 to 5 on 10, and from 20 to 8 on 20.
- **What's left at every k:** about 0.7 stops a run, in the last asks just after the faults end, and it does not move with k. Traced at k 16 over 30 seeds on a lease of 3 seconds: 18 stops, all within 6 seconds of the faults ending. 8 came as `Sim::clocks_agree` put a skew right with no time passing, which moved a wall clock past the lease it had, and a node stops there as it should. 3 woke from a stall with their lease gone. 2 were still behind a partition. The other 5 were on 2 seeds, with 10 to 36 requests outstanding and no lease request among them, and nobody has traced those further. None came later, so none is load.
- **Not shown:** what a production bucket does. No run here had one. At this load the stops are gone by about 120 requests a second, and a production bucket's published rates are in the thousands a second per prefix, so this load doesn't reach a collapse of one. A far larger load, such as thousands of actors woken by one scan, hasn't been tried, and neither has a slow production bucket.
- **Where:** the simulator.
- **Fixed:** 7410524e, for the heavy scenarios: `Options::bucket_ceiling`, 1 by default so no other schedule moves, divides each ordinary move of time. Both ask for 4, about 120 requests a simulated second, the least at which the stops above went, and still far under a production bucket. Every other scenario keeps the old ceiling, so what they see of a busy bucket is still this.
- **Shown, with it:** 1,000 seeds of each at 7410524e, each with its floors as first set: none failed. `answers_hold_under_heavy_load`, at most 3 seeds a look, took more than one on 14. `timers_fire_once_under_heavy_load`, at most 5, took more than one on 127. Seeds 114 and 115 of the first, and 567, 705, 868, 255 and 995 of the second, pass. Stops after the faults fell to about 0.5 a run. The last arming ended 12.6 minutes after the asking stopped at most, so the 20-minute watch stands.

## 72. The turn audit reads an overdue timer's pace as a broken turn

- **Scenario:** `timers_fire_once_under_heavy_load` at ad900b58 on main, 25 of 200 seeds: 17, 20, 30, 31, 34, 42, 48, 56, 58, 65, 70, 94, 96, 106, 108, 116, 133, 136, 137, 141, 145, 157, 161, 169 and 184. And `a_follow_on_acts_as_its_cause_stored` seed 18 from 81a1efcd, which quint-reds bisected to the push that brought the pace. Each says `two messages ran in a row on <actor> while a timer was due`.
- **Found at:** ad900b58 for the first, the first commit with both 7410524e, the bucket's ceiling for heavy scenarios (finding 50), and e2f2b16b, the pace for overdue timers (B-10). With only the ceiling, at 7410524e, 1,000 seeds passed. 81a1efcd for the second.
- **Wrong:** B-10's pace lets a node start at most 8 of an app's overdue fires a second, and as e2f2b16b says, a timer it turns away lets a waiting message go first. The vendored turn audit, `vendor/temperd/crates/dst/src/timers_audit.rs` `turns`, still holds that a message and a due timer take turns, so it fails the run when a turned-away timer's actor runs its second message.
- **Shown:** with prints in the pace and the core, at ad900b58. Seed 58: a node came back, and timers 25 to 43 seconds overdue on 8 other tickets started in its first 403 ms. The ninth, `load-0-0`'s, was turned away by the rate, and its messages ran. Seed 94: the same, 8 starts between 1,732 and 2,395 ms. Seed 18 of the other: one overdue `nudge` started 8 times in one millisecond, each rolled back on a full disk, and its retry with it, the loop of finding 25. So in every case the pace counted actual starts, and no run that found nothing due was among them: the guess that those eat the rate was wrong.
- **Where:** the simulator, in the vendored harness's audit, which e2f2b16b didn't change.
- **Fixed:** 1bb6f546, on Sesh's yes at decision 138: "DST's timer audit allows a message to go first only where the node's own record says the pace held that timer back (`let_by_pace`), and a timer starved with no pace still fails, as on `work/pace-audit`." In 1bb6f546 the core says for itself when the pace let a message by (`View::let_by_pace`), and the audit allows that one turn and no other. With it, both heavy scenarios pass 200 seeds and seed 18 passes. 03525ac9 plants a timer starved with no pace behind it (`plants/S-WORK-03/messages-always-go-ahead-of-a-due-timer.patch`), and `temper-v2 plant S-WORK-03` says `timers_fire_once_under_heavy_load` caught it. The scenario's load stays as it is.

## 81. The simulator's authorizer counted another actor's files as its own

- **Scenario:** `ingress_lists_only_the_requested_actors_files` seed 0.
- **Found at:** 4812b81e, by an audit of the simulated outside world against the production one.
- **Wrong:** `Sim::call` answered an actor listing from `Cluster::stored_keys`, which read every key under `actors/<actor>` with no slash and took any that parsed as a file, whoever's it was. A production node's request handler (`Node::has_files`, `vendor/temperd/crates/runtime/src/node.rs`) asks the bucket for one page under `actors/<actor>/e`. So beside `alone-next`, which has files, a read of `alone`, which has none, went to the actor and claimed it in the simulator, where a production node answers it absent with no claim (S-CLUSTER-02). `Sim::stored_files`, which scenarios read as the truth of what the bucket holds, and `rot_stored_files` read the same way, so a scenario could count, or rot, a neighbour's files as an actor's own.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs` and `vendor/temperd/crates/dst/src/lib.rs`.
- **Fixed:** this push. Each reads under the actor's own folder, and the actor listing is one page under `names::list_prefix`, as the production request handler asks. Still open: the listing takes no fault from the seed but a partition, and `fail_listings` is a script's stand-in, until the node's core asks the listing itself (one-executor).

## 83. 47-determinism's structure lints read nothing above a crate with a finding

- **Scenario:** none. A check went blind. It showed when module-node planted `temper_egress::client::ClientError` in `temper-serve` to test its row, and no run of `checks/47-determinism` named it.
- **Found at:** main 001d8e01, where the structure lints named `resume_unwind` in `temper-io` (from c1a38c88a) and a `HashMap` in `temper-policy`, and nothing in any crate above either.
- **Wrong:** under `DETERMINISM_STRUCTURE` the driver forbids every structure lint, so a finding fails its crate. cargo compiles nothing on a crate that failed, `--keep-going` or not. So from the first commit with either finding, `temper-serve`, `temper-host`, `temper-sim`, `temper-egress`, `temper-scenarios` and every other crate above `temper-io` or `temper-policy` went unlinted, and the check named only the four findings below them. Its comment said one crate's finding "does not hide another's", which held for crates side by side, not above. `checks/20-lint` had the same shape the same day: clippy stopped at `temper-egress`, and then at `temper-quint`, and lints above each showed only once that crate passed. That check is unchanged here.
- **Where:** the check, `lint_structure` in `tools/temper-v2/src/determinism.rs`.
- **Fixed:** this push. Each crate with a finding is built by plain rustc on the next pass, behind a wrapper whose path names that set, and the passes go on until one finds no crate it had not judged. cargo keeps a crate's output apart by that path (cargo 1.95, the linter's toolchain: two wrappers gave two `-C metadata` hashes of one crate, and going back to the first rebuilt nothing), so a plain build is never taken for a linted one. Shown on ws-10 with `temper-io`'s `resume_unwind` kept and a `HashMap` planted in `temper-serve`. Main's check named 4 structure findings (`temper-io` 1, `temper-policy` 3) and nothing of `temper-serve`; it failed on the plant only through its determinism half. The new check names 490, the plant at `temper-serve/src/main.rs:795` among them, and the same 490 again on a second run over the kept build. Without the plant, and with `temper-io` fixed, it names 485: `temper-egress` 11, `temper-host` 47, `temper-policy` 3, `temper-scenarios` 325, `temper-serve` 23 and `temper-sim` 76, which no run had read. Their owners are in the red-owner's `run/reds.md`. A red run now costs a check of the workspace's crates for each level of crates that fail.

## 89. Two status scenarios held a new app asleep, and its control actor had just taken its first owner

- **Scenario:** `a_status_says_what_each_app_stands_as` and `a_wait_on_a_status_costs_nothing`, seeds 0 and 1, each failing with `... should read asleep, and reads {..."state":"ready",...}`, the new app held by node 2 or 3.
- **Found at:** 25bb8935, by `git bisect` from 929406f8 (passes) to 7060662c (fails), each step `dst <scenario> --seeds 2` on both: 80d7476f and 6fd7dbb4 pass, 8c4c2155 and 25bb8935 fail. 25bb8935 is the merge that first put the branch `work/grants-and-owners-red` beside these scenarios. The branch's own commits don't have them, so bisect could only skip them, and of those only dd4e2b5e makes the route ask the control actor anything. 7f6d26e6 comes after 25bb8935.
- **Wrong:** the scenarios read an app just made as asleep. Since dd4e2b5e the route that makes an app tells its control actor its first owner, a grant move on that actor's log (S-POLICY-09), and answers only once it has, so the control actor is loaded when the maker hears the app is made. S-CLUSTER-07 says an app is ready once its control actor is loaded, and B-07 asks an actor to cost nothing only once it has had no request for the stated idle period. No SPEC entry says a new app is asleep. With only the route's ask taken out of main's tip, at a4d6746a, 7bfb9f0a and 7157fc2a, a new app reads asleep again.
- **Where:** the scenarios.
- **Fixed:** this push, under a new red at 7157fc2a: a new app reads ready under no bundle, its maker taking her own ownership is refused `last_owner`, which only a first owner on its control actor's log gives, and once its idle time has passed it reads asleep with no node holding it. The route and `state_of` did not change.

## 98. The assertion library's report sent the kernel's moves to actors their records don't name

- **Scenario:** `checks/45-assertion-backends`, the kernel's machine on seeds 0 to 15, red on main at 11c171973 with `a_restore_holds_every_answered_write said nothing of the kernel's own machine` and `the library holds 0 of 0 replies' own writes as owed`.
- **Found at:** e18eae673, where S-COMMIT-04 holds a move's record to its actor.
- **Wrong:** the report's workload in `crates/temper-sim/src/assertions/report.rs` sent a move on `note-<n>` to actor `a`, `b` or `c`. Since e18eae673 the move machine refuses such a move as naming no record, so every move of the kernel's machine there was refused, no reply rested on a write, and the property that judges a restore against answered writes heard nothing of the kernel's machine. A restore of it that lost an answered commit would have passed.
- **Where:** the harness, the assertion library's report.
- **Fixed:** 7e08b0e21. Each move names the note of the actor it goes to, and the one action opens it, so the first move there makes it and each later one writes it again. At 0b2a32f4e, the same code, the kernel's machine gave 174 replies on its 16 seeds, each held as owed, and the property heard it 55 times.

## 105. The simulator ran a caller's task and a node's own work on the wall clock

- **Scenario:** none failed by it. `a_stranger_hears_one_answer_to_a_move` seeds 0 and 1, run in separate processes on main at 489cd1b1a, ten one after another and twenty at once under a load of 30 on 16 cores, gave one trace a seed in every process, and the same after this fix. Every scenario at seed 0 with this fix gives the trace main's checks gave at 0136937c4, and the guard below fired in none.
- **Found at:** the lead's reading of the simulator, after other answers were reported from one seed in other processes.
- **Wrong:** `Sim::run_task` polled a caller's task, and the outside-work turn ran `NodesWork::turn`, under no node's clock, while dst's executor polls a handler under its node's. Under no scope the SDK's clock is the machine's, so a `Now::sample` they reached, such as `HandlerTxn::new`'s, would have read wall-clock time, which no seed drives.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs`, and dst's cluster, `vendor/temperd/crates/dst/src/lib.rs`.
- **Fixed:** this push. Both run under their node's clock (`Cluster::on_its_clock`, the scope the executor uses), and `Sim::start` installs a default clock that panics, so anything that reads a clock outside every node's scope ends the run and reads no wall-clock time.

## 245. The log judge left out the client's second ask under a key, and broke on the commit it made

- **Scenario:** `commits_and_logs_hold_through_a_storm`, seeds 7, 40 and 167 at 00e08560 (v2-baseline's run also has seed 94 at its base 94703e95d and these three at 8014fdec4e, a Forum post). `every_move_checked_at_its_position` broke: "a request not decided at its position". At seed 7 (transition 22406), node 2's Counter r1 `bump` at position 1: the step writes count 1, and the commit holds 2. At seed 40 (transition 15748), node 1's Counter n1 `start` at position 0: the step writes count 4, and the commit holds 5.
- **Found at:** 21 November 2026, on v2-dst-sim's box (Tensorlake, 16 CPUs), triaging the unowned class focus-temper-v2 handed on (a Forum post).
- **Found by:** (b) DST: a seed's run under the commits storm's faults.
- **Wrong:** the judge, not the kernel. The storm's `a_key_again` asks a key the client used before with the same action and one more as its input: a bump by one more, a start from one more. It prefers a key that committed, and falls back to one that didn't. When the first ask never committed (lost before its key), the second commits under that key, rightly. `requests_of` (scenarios/suite/inv_log_position.rs) looks for the moves the client sent under the commit's key in what it has read so far, and reads the client's asks again (`read_asks`) only when it found none. It held the first ask, so it never read the second, still in flight, and ran the step on the first ask's input. The module's head says "if several asks carry that key with other moves, the commit holds if it is the step's for one of them". The code tried only the ones it had read.
- **Shown:** with `requests_of` reading the asks every time (one line, on the box only, never committed), seeds 7, 40 and 167 pass. Seed 94 at the base was not rerun.
- **Where:** `scenarios/suite/inv_log_position.rs`, `Walks::requests_of`.
- **Fixed:** in the push that adds this line. `requests_of` reads the client's asks before it looks, every time, so a key's later ask with other input is among the moves a commit under it is run against. Red at 1373ff934 (a build of it with only the receipts line added on stderr, box mnazut0vepsd14x8xxb0f): seed 7 at transition 23205 (node 2's Counter r1 `bump` at position 1), seed 40 at 15748 (node 1's Counter n1 `start` at position 0) and seed 167 at 49598 (node 4's Counter n3 `bump` at position 1), each "a request not decided at its position". With the fix, the three pass. The judge still breaks on a commit that matches no ask: a scratch plant on the fix (never committed) that makes a bump's step write one more than its amount is caught at seeds 7, 40 and 167 and at every commits seed of 0-15, "at its position the step writes ... and its commit holds ...". Seed 94 at v2-baseline's base was not rerun.

## 251. The S-WORK-03 judge held armings from commits their node never confirmed, and broke when those commits left every log

- **Scenario:** `commits_and_logs_hold_through_a_storm` seeds 1 and 50 and `follow_ons_hold_through_a_storm` seeds 1 and 2, at e37dcf96d and 1373ff934 (scenarios/suite/RED.md had their lines). `due_armings_end_with_nothing_asking` broke: a `Wait` record's `lapsing` timer armed at position 0, due during the storm, had not ended by the end of the quiet phase's pass with nothing asking.
- **Found at:** e37dcf96d, where the judge landed red. Traced by v2-kernel at main 51d642bc with scratch prints in temperd's timer core, the storm's event hook and the judge's look, never pushed (a Forum post).
- **Found by:** (a) DST: the storm's faults (a node losing the actor before it confirmed the commit).
- **Wrong:** the judge, not the timers. On commits seed 1, node 4 commits Wait-r0's position 0 (`open`, arming `lapsing` due at 117,669 ms) at 87,669 ms. No CommitConfirmed comes for it, and its caller is told `Unknown("this node lost the actor")`, may have run. The scanner's wake loads the actor, which restores a database with no timer, and node 4's log of it is empty from then on. The judge keeps every arming a look saw in any node's log, so it kept this one, which no confirmed commit made. Follow-ons seed 1 (Wait-r2) has the same shape. The timer core, the scanner and the wake each did their part.
- **Where:** `scenarios/suite/inv_due_armings.rs`, `at_the_end`.
- **Fixed:** in the push that adds this entry. An arming is held to the pass only if the bucket, as the end look's snapshot rebuilds it, holds the commit that made it: the commit at its position arms its timer for the same due time (`armed_in_the_bucket`). An actor the snapshot did not rebuild, or whose files don't read, is still held, and the break says so. At the fix (box hsypod6ra4nznz52ut75k), follow-ons seeds 1 and 2 and commits seed 50 pass, and commits seed 1 fails first on finding 6's class, as on main. v2-dst-claims' plant a-wake-of-an-unloaded-actor-is-dropped still breaks the judge on follow-ons seeds 4 and 5, each with the bucket holding the commit that armed it. Every-invariant seed 2, red at main 78a9cbbe17 the same way (a `Wait` record's `lapsing` armed at position 0, never confirmed; it put 49-log-checked-at-its-position, 49-a-fire-applies-once, 49-messages-between-actors and 72-trace-check-against-the-model at exit 2), passes at the fix. Over seeds 0-63 of the storm of every invariant, the commits, follow-ons and tenants storms at the fix with main 78a9cbbe17 merged (box zc84ej9ok2pz96u9yjzer), no seed is red that main passes, and nine of main's reds pass: every-invariant 2 and 15, commits 20 and 50, follow-ons 1 and 2, tenants 2, 11 and 19.
- **Held where the bucket can't say:** only the bucket's own word drops an arming: files that rebuild to no database of the actor, a log that ends before the arming's position, or another commit at that position. A log that starts past the position (trimmed below a checkpoint) or skips it, and a row there that reads as no commit, hold the arming. A probe build of 7bab6a179a ran follow-ons seeds 0-5 with plants/S-WORK-03/a-wake-of-an-unloaded-actor-is-dropped.patch in, and 1-2 without it (box iit5yb7yzc6pceexmr8em, 22 Nov). Every arming the judge dropped was at a position holding another commit, the same with and without the plant, and the plant broke the judge on seeds 4 and 5, as at the base. The plant runner's miss at this head comes from its four clean seeds, now 0-3 since seeds 1 and 2 pass; the judge is not hiding the plant.
- **Measured with it, not landed (fix 3 of the storm audit, lever (c), pressing):** a caller the front told nothing under the faults asked its move again under its key at its next request (local branch press, 9a99b9008b, never pushed). Over seeds 0-63 of the storm of every invariant, the commits, follow-ons and tenants storms at b656a0e3a with and without it (box zc84ej9ok2pz96u9yjzer), the seeds that committed anything under the faults did not rise (30 and 34, 45 and 47, 40 and 38, 33 and 35), while the commits under the faults rose 26-39% in all (92 and 66, 408 and 320, 104 and 78, 120 and 94), the storm's writes about doubled, and the 256 seeds took 29% longer (340 s and 264 s). Pressing adds commits only where some already go through; a seed with none commits nothing through its fault windows however often it is asked. So asking harder is not the lever for reach under faults: the schedule's down windows are (lever (a), or the streams' crash storms v2-dst-sim measured, a Forum post). The lead's ruling, 22 Nov (a Forum post): not landed.

## 253. The tenant judge never credited an index copy's source, so an index copy of a record naming another tenant broke it

- **Scenario:** `a_storm_holds_every_invariant` and `tenants_and_sign_in_hold_through_a_storm` with the S-TENANT-07 reach (the storm, as its faults begin, has the second tenant's runner send a run naming the first tenant's desk by its whole runtime name). At the reach's commit, `no_tenant_crossed` broke on the second tenant's index on 15 of every-invariant seeds 0-7 and tenants seeds 0-7: "...-index on node 1: its commit at 0 names tenant eaca29d5..., which no request sent to it, its name or a message it took named" (every-invariant seed 1, transition 9842). Storm seed 19, which v2-dst-sim's streams change reaches at d030e103 (a Forum post), is the same class.
- **Found at:** 21 November 2026, at the reach's commit on main bfba4245e9, on box hsypod6ra4nznz52ut75k (Tensorlake, 16 CPUs).
- **Found by:** (a) DST: the reach step's request under the storm's faults, traced with a scratch print in the judge (never committed).
- **Wrong:** the judge, not the index. d62f99da0 narrowed ccded723e's rule (an index commit may name what any row of its app named) to each copy's source, read by `source_of`, and that had two errors. (1) `source_of` looked for the source among the copy's top-level fields. temper-kernel's `copy_of` writes a copy as a kernel record holding `of`, `id` and `row`, and the source (`FED_FROM`) sits inside `row`, so no source was ever found. (2) The index names a source as the actor named itself in the rows it answered, within its app (`Runner-r0`), and `copied_into` skipped every source not starting with the app's prefix. With both fixed, a third case showed up at a later commit: the index's own entries saying where an actor's files stood (`stored-<actor>`) name the actor, and the second tenant's desk is named by the first tenant's id. That is right, because the runtime scoped the name under the second tenant, but the judge credited no such entry. Main's index then wrote those entries as `index_place` facts (3d59cf719d), and with the reach its lists answered with the desk's record: an index's answer names what its app's records hold, and the judge credited only requests to the index itself.
- **Where:** `scenarios/suite/inv_tenant.rs`, `source_of`, `stored_at_of`, `given` and `Carried::copied_into`.
- **Fixed:** in the push that adds this entry. `source_of` reads the source from the copy's `row`. `copied_into` takes an app-local name as this app's actor, takes a whole runtime name only if it is of this app (one of another scope is no source), and credits an `index_place` entry with what its actor's name names, as an actor's own name is credited to its own commits. `given` credits an index's answer with a request sent before it to any actor of its app, as its lists answer with its app's records. With the reach, every-invariant seeds 0-15 and 19 and tenants seeds 0-15 pass (33 of 33); with main 78a9cbbe17 merged, every-invariant and tenants seeds 0-63 all pass (box zc84ej9ok2pz96u9yjzer). No plant shows the narrowed index rule failing yet. v2-dst-claims' S-TENANT-07 plant (a record id taken as a whole runtime name at the send) is for the messages rule, which the reach now drives on every seed.

# Not sorted

## 232. Not sure: a key's other write with input its action does not declare is refused as bad input, not as the key's conflict

- **Scenario:** `commits_and_logs_hold_through_a_storm` at 514cd8ea1 (a 7a scratch, never landed), whose key-again step asked another action under a key the client had heard commit, carrying the first move's input unchanged: a start's `from_count` on a bump, a bump's `amount` on a stop. Seen by the recovery stream on seeds 2, 14 and 48 of 0-63 at 514cd8ea1 with main merged, and on 12 seeds with finding 6's fix in (5df2668e3), as its report to the lead of 14 November gives them; no log of those runs is kept in the records, and the one kept at 514cd8ea1 (run/logs/storms/plant7a-clean-514cd8ea1.log) cuts each line before its reason and mixes in another marking's reds. 7a lands with that change taken back.
- **What it showed:** the kernel refused such a write `BadInput { why: "InputRefusal { key: \"from_count\", reason: Undeclared }" }`, so it checked the input against the action before it looked the key up in the log's dedup index; the suite's audit then held that refusal to the first move's commit under the same key ("the client heard storm-26 refused or failed, and the bucket holds its move applied at 0"), which is the audit reading one key as one write, not a commit the refused write made.
- **The open question:** S-COMMIT-03 says "a repeat that matches all three returns the first receipt ... before any check of a pinned bundle hash or If-Match ... the same key with a different action, params or principal is a typed conflict; duplicates are decided from the dedup index of the log of the actor the write reaches". It names the checks a repeat comes before (a pin, If-Match), and not the input's own check. Should a write under a key that committed, whose input its action does not declare, be answered the key's typed conflict (the key first), or refused as bad input (the input first), as the kernel does?
- **What it means for the suite:** nothing it judges rests on the answer today: the key-again step asks another write only with input its own action takes, so the kernel reaches the dedup and answers the conflict, and the audit's exception for another write's commit under a key is for a refusal as the key's conflict alone (scenarios/suite/audit.rs). A write refused as bad input under a committed key is held to the bucket as any refusal is.
- **Where it would sit:** Part 1 if S-COMMIT-03 means the key first; Part 2 if the input may be checked first, and then the audit's doc says so.
- **Fixed:** open.

## 230. Not sure: an app's held status read came back short while the app was asleep, in the storm's setup with the simulator's faults held

- **Scenario:** the storm's setup before its faults (decision 207), storm seed 9 at fd400c4c6, traced on a scratch print of each install answer that did not go through (43577f318, never to land), trace e08357744cc26f59, on ws-2 (kept in the records as run/logs/dstp-B/setup-trace-seed9-43577f318.log).
- **What the trace shows:** the setup asked 100 requests of the install path and 98 went through; the two asked again were reads of a deploy's adoption, `Adopted(0, 1, 3)` (the relay) at transition 4065 and `Adopted(0, 3, 3)` (the waits) at transition 4179. Each was answered `{"version":"…","app":"…","tenant":"…","readable_name":"relay","state":"asleep","failed_actors":[],"bundle":null,"adopted_through":null,"next_due_ms":null,"nodes":[]}` (the waits' the same, `"readable_name":"waits"`), and the next read of each said the app was adopted. The simulator's faults were held until the setup ended; the outside world's own seeded failures were then still on (from the commit that lands this, they are held too). The other 63 seeds of 0-63 asked each request once.
- **The open question:** should a held status read (`?after=`) of an asleep app hold until the app is adopted, or answer at once, as it did here?
- **What SPEC says (read from SPEC, S-CLUSTER-07, not from the log):** the platform "can read through the kernel's API … one typed status per app, giving … its state, read from the index and each node's loaded list (asleep while none of its actors is loaded, starting, serving while some of its actors are loaded and its control actor is not, ready once its control actor is (S-CLUSTER-03) …) …, the bundle hash it serves, … and can wait on a change of that status instead of polling (S-WORK-04)". It says an asleep app's state is `asleep`, and that a wait ends on a change of that status. It does not say whether an asleep app's status names the bundle it serves, or whether the read should hold until a node adopts it.
- **The Part 1 reading (read from SPEC):** S-CLUSTER-07 lists "the bundle hash it serves" among every app's status fields and excepts no asleep app, so an asleep app's status that names no bundle (`"bundle":null`) would be production's to fix; and if the read should hold, a client that needs a second read is polling (S-WORK-04).
- **Where it would sit:** Part 1 if production should hold the read, or name the bundle an asleep app serves; Part 2 if the setup's second ask is the right reading.
- **Seen since (14 November):** traced at storm seed 33, on a scratch print of every setup answer over the setup as it first asked each request once (run/logs/storms/seed33-trace.log in the records; at main 422462e97 only seed 33 of 0-63 asked any request twice, run/logs/storms/setup-asks-main-422462e97-64.txt): four of its 18 adoption reads came back `"state":"asleep","bundle":null,"adopted_through":null`, and each was the setup's first, plain read (`GET /status/<app>`, no `?after=`), made after its deploy was answered with `"nodes_confirmed":false` and before any node adopted the app; each one's next read, the wait on the status's change, said adopted. So a plain read answered the status as it was, and no held read answered before its change. The storm's setup now asks each request once (`SETUP_ASKS_EACH` 1), with an adoption's plain read, answered, counted as no failed ask, so its wait is that read's one ask (scenarios/suite/RED.md, "A plain status read before the adoption"). Each wait's answer named the bundle with `"adopted_through":3`, as every adopted app's status did, asleep or ready (run/logs/storms/seed33-green.log). Left of this entry: whether an app no node has adopted yet should name no bundle (S-CLUSTER-07's field list). The outside-work storm (on main since 2ceef1253) fails seed 60 at 67806429d on this class (ws-5): the pager's adoption read was answered plainly `"state":"ready","bundle":null,"adopted_through":null` with node 2 listed, then its wait on the status's change was answered by the app going to sleep, `"state":"asleep","bundle":null`, no node listed, and that wait was the read's one ask, so the setup failed naming it (scenarios/suite/RED.md, traced on a scratch print never to land: run/logs/storms/outside-seed60-trace.log in the records). Whether the setup may wait again on a change that is not its adoption is held with this question.
- **Fixed:** open.

## 42. The simulator's node under the seam served before its first snapshot

- **Scenario:** `ready_means_recovered` seed 0, and every scenario of `scenarios/kernel/start-path`, each by a line saying `is reported ready on node <n> under epoch <e> with no first snapshot stored`.
- **Found at:** d6cd195c.
- **Wrong:** `start_after_snapshot: !sim.options.seam` ran a holder's start hook, and then callers' handlers, with its first snapshot still on its way, for any machine on the seam. No node of ours asks for that: S-CLUSTER-03 says the first snapshot comes first. So a run with the seam on never saw what a production machine's start does.
- **Where:** the simulator.
- **Fixed:** this push. A machine says what it starts on, `ActorMachine::STARTS_ON_ITS_FIRST_SNAPSHOT`, and all of ours say so. S-LOG-06's kit keeps its sample machine, which does not, since `kit_restore_starts_from_a_first_snapshot` stages that window on purpose. It passes both before and after.

## 101. A proposal in a start-path scenario named no bundle

- **Scenario:** `a_read_of_no_control_actor_claims_nothing` seeds 0 and 1, told `Refused { reason: NotABundle }`.
- **Found at:** the keeper's run at a21ed3ef, after 41c584967 made a control actor refuse a bundle that is no hash, as decision 102 asks. The last `dst all` before that push ran at e6435c7d, before this scenario came in by a merge, and the push's final merges had none.
- **Wrong:** Its proposal named `a-later-bundle` on `bundle-of-orders`, neither a hash. The scenario's input was what was wrong, and the refusal stays.
- **Where:** the scenario, `scenarios/kernel/start-path/a_read_of_no_control_actor_claims_nothing.rs`, and `starting.rs`.
- **Fixed:** this push. Both name a hash. It failed again on what it is about at c2c12bb48, with `told_on_nothing` taken out, and that commit's lines are in its `RED.md`. While it failed, nothing after its proposal step ran, the look under faults included.

## 96. Once every node's disk had room again, the platform logs never ran again

- **Scenario:** `a_failed_commit_says_what_failed` as it stood at 27aa5363, before its retry came out, seeds 0, 1 and 2: every node's disk fills (`Step::FillDisk(node, Some(0))`) as a move is about to reach its actor, every node gets its room back (`Step::FreeDisk`), 25 simulated seconds pass, and the same request goes again under its key, up to five times with 25 s between.
- **Found at:** 27aa5363, on all three seeds. Seed 0 again at f616b093, with what each ask heard printed, on a scratch commit never pushed (dd65ff2a).
- **Wrong:** once the disks had room, the first ask of the tenant's platform log ended `NeverRan` on each of its four tries, and so did every ask of `cluster-platform` after the one that answered just after the disks were freed. That went on for the 450 simulated seconds the scenario waited, so every request was answered `503 {"code":"unavailable"}` and the app could not be used again. Which `NeverRan` it was was not printed.
- **Where:** the scenario. It filled each disk with `Step::FillDisk(node, Some(0))`, which sets the simulated disk's room, and freed it with `Step::FreeDisk(node)`, which clears only the flag `Step::NoRoom` sets (`free_disk` in `vendor/temperd/crates/dst/src/conditions.rs`; `fill` and `set_full` in `simdisk`). So no disk ever had room again, and the asks that ended `NeverRan` were asks of logs on full disks. No product code was at fault.
- **Fixed:** found in the push that adds this line, by a probe never pushed (a28beda0f): with `Step::FillDisk(node, None)` as the free, `the_platform_logs_run_again_once_disks_have_room` (on the branch `work/realuse-red`, red at cf137a3ec with `Step::FreeDisk`) passed seeds 0 and 3 whole: the same move under its key committed at position 1, a new app and a new tenant went, and so did the part under the seed's faults. Seeds 1 and 2 stopped on the simulator's watcher, `node 1's full disk ended before its time`, since the script's free ended a full disk the seed had drawn. Still open: two steps that each say a disk has room again and undo different fills, which let this be taken for the runtime's.

## 110. A script's setup asks were asked among the scenario's own requests

- **Scenario:** `reads_and_guards_require_authorization` and `a_read_is_decided_for_who_asks`, 111 of their 160 seeds (80 each) at d478c24dd, each failure tagged with where it came from on a scratch commit never pushed (ef78ca45b). In 94, a request the scenario drew while a setup ask was out was judged as if the script had run: NoSuchRecord 44, Absent 25, ReadRefused 8, PolicyRefused 8, `CouldNotRun { why: "NoSuchKey" }` 7, and Found 2, a read by bob before any time had passed and one by barb before her Forbid grant was given. In 17, the script's own ask was decided under grants its node had heard before the owner gave them, since a drawn request had made it ask for them in the middle of `owner_gives`, and a node asks again only after `GRANTS_ASK_AGAIN`: ReadRefused 12, PolicyRefused 4, and barb's Found with `barred`. Decision 141's bound allows those 17. S-POLICY-04's barrier, which no node has yet, would not. The red owner's run at the same commit failed the same seeds.
- **Found at:** d478c24dd, by the red owner's run of the authorizer family at 80 seeds, split by cause by the DST audit (dst-fix-prod).
- **Wrong:** since finding 106, `Sim::call` takes the seed's steps while its request handler lists, and those steps draw the scenario's own requests. `until_answered` handed the scenario to that call inside its `Hearing`, which passed `next_request` through, so the request handler scenarios' random reads and peeks landed in the middle of the script that has the owner give the grants, opens the record and adds its line. None was a request handler deciding from a lagging listing: no request handler answered absent while the bucket held its actor's files.
- **Where:** the scenarios' setup helper, `crates/temper-scenarios/src/grants.rs`.
- **Fixed:** this push. While a setup ask is out, the scenario draws no request of its own. The seed's faults still come.

## 111. A setup ask never answered let its script go on

- **Scenario:** `reads_and_guards_require_authorization` seed 41, where 6 setup asks went unanswered and the script failed later on "with no fault drawn, only 17 reads and 2 peeks were answered", and `a_read_is_decided_for_who_asks` seed 36, where 10 went unanswered and it failed after its faults phase on "the armed fire never came". Both at d478c24dd, tagged on ef78ca45b, as in finding 110.
- **Found at:** d478c24dd, by the same split.
- **Wrong:** `asked_until_answered` took an ask that none of its 8 tries got answered as done, so a move the script stood on, such as the one that opens the record, could go unmade, and what failed was something after it, or nothing.
- **Where:** the scenarios' setup helper, `crates/temper-scenarios/src/grants.rs`.
- **Fixed:** this push. Such an ask fails the script where it stands, and says so.

## 112. A setup ask's waits ran no supervisor, so a node that had stopped was asked to the end

- **Scenario:** `a_read_is_decided_for_who_asks` seeds 4, 7, 16, 25, 29, 34, 39, 41, 51, 55, 59, 60 and 77, and `reads_and_guards_require_authorization` seeds 4, 16 and 67, at bffec57d4 (fb8f5e625 on main), each failing on finding 111's "was asked 8 times through an authorizer, with time passing between, and never answered". Seed 7 of the first and seed 4 of the second were traced, try by try, on a scratch commit never pushed (49ca70df).
- **Found at:** bffec57d4, once finding 111 made an ask never answered fail where it stood. Before that, a seed like the first's seed 7 passed with its ask unanswered.
- **Wrong:** `until_answered` waited between tries with `Sim::pass`, which moves work and timers along and supervises only on the seam. A node that a drawn fault left stopped, booted but shutting down, stayed that way through every wait, and as the first node up it was asked each time: six tries in a row heard `NeverRan(Refused(ShuttingDown))`. An outside caller waits on a cluster whose supervisor goes on replacing what has stopped, as the seed's own schedule does.
- **Where:** the scenarios' setup helper, `crates/temper-scenarios/src/grants.rs`, and `Sim::supervise_now` beside `Sim::pass`.
- **Fixed:** this push. Each wait ends with the supervisor's turn, and the next try asks a node up.

## 131. A timer step left the look at the timers the pace owed due at once

- **Scenario:** `a_personal_value_leaves_only_by_a_declared_destination` seeds 231 and 239, in the checks' new seeds at 27cbd5f4e and again at 185388dfa: "node 1 still asks for a timer after one ran: execution Some(0), ownership None, storage None".
- **Found at:** 27cbd5f4e. It holds `ee80d348d`, from which the simulator passes an actor's fire pace on, so B-10's pace runs in DST.
- **Wrong:** the pace (e2f2b16b) turns an overdue timer away while its group has `at_once` runs out, and only a look at the timers asks it again. When one of those runs or held replies ends with a timer waiting, `Paces::ended` asks for a look at once. A timer step takes the core's look first, `Execution::timer` calling `Paces::looked`, and the rest of the step comes after: the node's own timer, the timers' look, and what follows from each. So a run of the group that ended later in that step asked for a look the step had already taken, and the step ended with a timer due at once. The vendored harness fails a run for that. On a production node the core thread steps a due timer at most once a millisecond, so the timer turned away started a millisecond late.
- **Shown:** with a print of what the core held due after that step, on a scratch commit that didn't land: at both seeds the one due thing was the pace's look, `look_at_ms: Some(0)`, with the app's group at `out: 0` and no longer waiting.
- **Where:** the vendored runtime, `Engine::step` in `vendor/temperd/crates/execution/src/engine.rs`, with `Paces` in `crates/execution/src/core/pace.rs`.
- **Fixed:** this push. A timer step that would end owing the pace a look takes it before it ends: the core and the timers look again (`Execution::owes_a_look`). A look is owed only after a run or reply the group counted ended, and a run started in a step ends in a later one, so a step looks again only finitely often. A run in which no timer step ended owing one, which is every run the harness passed, goes as it did.

## 134. The simulator dropped a request handler's ask across a cut from the bucket

- **Scenario:** `ingress_retries_a_dropped_listing` seed 228, on `work/start-path-asks-again` at b6560f039 (main's request handler code and simulator), "Drop(Request handler(RequestId { process: Process { node: 2, boot: 1 }, sequence: 23 })) crossed a partition". The simulator stopped the run, and no assertion failed.
- **Found at:** b6560f039, by the DST audit (dst-fix-prod), running start-path at seed 228 from the checks' continuous lane.
- **Wrong:** `Sim::actor_listings` took `Step::Drop` of a request handler's first ask as soon as the ask was made, for `fail_listings` and for `drop_next_ingress_ask` (finding 114). Its node was cut off from the bucket by a partition the seed drew, and a step that crosses a cut is refused, so the run ended on the harness's own error. A request behind a cut goes nowhere until the cut lets it go.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs`.
- **Fixed:** this push. A drop the scenario asked for is taken once the request may cross, unless the bucket has answered it by then. With no cut, nothing changes.

## 143. A skew past the largest signed wall clock overflowed the harness

- **Scenario:** the live-updates unit's `a_time_off_the_calendar` (on its own branch), which skews a node's wall clock by `i64::MAX` milliseconds after the run's clock had moved on: "attempt to subtract with overflow" in `Step::SkewWall`, seeds 0 to 5. The cases `a_skew_past_the_largest_signed_wall_is_counted_and_comes_back` and `a_wall_clock_at_the_top_of_its_range_stays_there` in `vendor/temperd/crates/dst/tests/clock_skew.rs` show it alone.
- **Found at:** the live-updates unit's trial on main's harness, 10 November.
- **Wrong:** `Step::SkewWall` counted what it moved a clock by as `skewed as i64 - wall as i64`. A wall clock past `i64::MAX` milliseconds turns negative under `as`, so the subtraction overflowed and the run stopped where a node's clock had been asked to read past the calendar. The skew a restart keeps was added with a wrapping `fetch_add`, and `Cluster::advance` moved every wall clock with one too, so a clock a skew had put at the top of its range wrapped round to zero as time passed. No seed's own faults reach it: `temper-sim` draws a skew of at most `WIDEST_SKEW_MS` either way.
- **Where:** the simulator, in the vendored harness, `vendor/temperd/crates/dst/src/lib.rs` and `crates/dst/src/conditions.rs`.
- **Fixed:** 15b39d419, then dropped at 868853bea with upstream's main as it is (decision 169; `vendor/temperd/VENDORED.md`, "Dropped, because they fix temperd"), so it is open upstream: `Step::SkewWall` subtracts `as i64` again (`vendor/temperd/crates/dst/src/lib.rs`), and the two cases above went with it. What the fix did: what a skew moved by is counted as an `i128` and saturates into an `i64`, the skew a restart keeps saturates, and time passing stops a wall clock at `u64::MAX`. A run whose clocks never came near the top goes as it did.

## 149. The simulator dropped a request handler's ask of the bucket while its node was stalled

- **Scenario:** `a_read_of_no_platform_log_claims_nothing` seeds 315, 331, 336, 354, 393, 405 and 408: "response delivery to paused node".
- **Found at:** 93c99fd1b, at seeds 240 to 439 (dst-more-seeds), and once more on the same commit with the same traces.
- **Wrong:** a scenario that says each actor listing fails (`Sim::fail_listings`) has `Sim::actor_listings` drop each of the request handler's asks of the bucket, by a `Step::Drop` it takes itself while the listing is out. It checked that the ask was unanswered and that no cut held it, not that its node was running. The seed's schedule goes on while a listing is out, and had stalled the node, and the harness delivers no outcome to a stalled node's request, a drop included (`Cluster::deliver`; its own steps never offer one, `Cluster::deliverable`), so it refused the step and the run failed on the simulator's word. Since finding 114 a request handler asks a lost page again, so a listing stays out longer, and finding 134 moved the drop into the loop for a scenario's one dropped ask too. No production code decided anything wrong.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs` (`Sim::actor_listings`).
- **Fixed:** a stalled node's ask is dropped once the node runs again, and until then the bucket does not take it (`Sim::held_for_its_drop`, in the steps work and the seed's schedule may take), since it is lost on its way; the rest of the seed's schedule goes on. Dropping it later alone was not enough: on a first try the bucket answered the stalled node's ask meanwhile, and the scenario's read, whose listing was to fail, was answered. Only a run that would have failed this way takes a different step.

## 150. The simulator's pass took an actor's due timer only when another wakeup came

- **Scenario:** `a_stopped_rule_refuses_every_move` seed 305: "a fire that would break the rule came due, and no commit of it says the rule refused it".
- **Found at:** 93c99fd1b, at seeds 240 to 439 (dst-more-seeds), and once more with the same trace. It fails the same on `work/dst-further-seeds`, whose fix for seed 103 (finding 136) reads the owner's log.
- **Wrong:** a scratch print of the tally's node each second of the bell's wait (never pushed) showed the bell due at the node's 1891542 ms. A second before, the node's next wakeup was the bell's, 1000 ms away; a tick later the node's timers named none for it, since they leave out an actor already due as told (`Timers::next_wakeup_ms`), and the next was 5666 ms away. `Sim::pass_where` takes a node's timer only when its next wakeup reads 0 after a tick, so it took none, and the bell fired after the scenario's 5 seconds past it. A node's core thread takes its timer when its wait for the next wakeup times out, whatever that wakeup reads as by then (temperd's runtime `core_thread`), and the harness's own `pass_with` takes one each tick. So under `pass` an actor's timer came only with some other wakeup, a few seconds late as a rule, and past a scenario's margin when the other wakeup was far.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs` (`Sim::pass_where`).
- **Fixed:** a node whose wait for its next wakeup runs out within a tick takes its timer at that tick's end. Runs whose pass crossed an actor's due timer now fire it in the tick it came due, so their traces change.
- **Traces that changed, and why:** compared on 9308d0367 against main 93c99fd1b's run of every scenario at seeds 240 to 439 (dst-more-seeds): every scenario at 240 to 259, and the scenarios of shards 1 and 2 of 80 at 240 to 439, 11,279 scenario-seeds in all. No seed that passed on main fails here, and only `a_stopped_rule_refuses_every_move` 305 went from failing to passing. 2,024 traces changed, in 194 of the 419 scenarios; the other 225 scenarios (6,315 scenario-seeds) are as on main. At the checks' seeds (60-dst on 9308d0367 against main's after-each-landing run at 3b33c62b1), 203 of 1,382 traces changed, every failing seed is one main fails, and 305 passes. The fix adds one thing only, a `Step::Timer` at the end of a tick of `Sim::pass_where` for a node whose next wakeup, read before the tick, fell inside it and no longer reads 0 after it: an actor's due timer, which now fires that tick (as at seed 305), or a wakeup the tick's own work already ended, where the timer step finds nothing due, as a core thread's timed-out wait would. Each changed trace first differs at such a step: a pass, or `Sim::quiet`, which ends in one, crossed a node's wakeup. Changed (seeds changed / seeds compared): `a_409_on_a_timers_entry_loses_no_timer` 3/21, `a_bad_row_fails_its_own_start` 2/23, `a_binding_lists_its_agents_kinds` 7/24, `a_body_past_its_cap_is_heard_refused` 7/24, `a_call_cut_off_runs_again_and_ends_once` 15/21, `a_caller_cannot_take_a_kernel_key` 13/21, `a_caller_past_the_cap_is_told_the_node_is_busy` 3/24, `a_caller_the_policy_refuses_hears_only_that` 8/22, `a_child_is_reached_after_a_live_deploy` 2/22, `a_child_is_reached_by_its_id` 13/21, `a_commit_holds_each_follow_on_as_declared` 14/22, `a_configured_value_that_differs_is_reported_not_applied` 2/24, `a_conflict_names_the_child_that_holds_a_value` 20/24, `a_control_key_stops_at_its_type` 3/24, `a_copied_frame_changes_no_answer` 17/22, `a_create_with_no_id_gets_one_by_its_key` 6/22, `a_decision_names_the_positions_it_read` 10/21, `a_delete_destroys_each_key_once` 6/21, `a_deleted_app_is_gone_for_good` 13/21, `a_deleted_tenant_is_gone_for_good` 12/22, `a_delivery_fires_only_a_live_due_arming` 15/21, `a_failed_listing_does_not_report_absence` 3/22, `ingress_uses_its_nodes_own_clock` 2/24, `a_fire_commits_its_writes_and_follow_ons` 14/22, `a_fire_is_checked_at_the_position_it_fills` 13/21, `a_fire_is_decided_under_every_fault_but_a_bad_disk` 20/21, `a_fire_is_one_append_of_the_whole_move` 13/21, `a_fire_no_statement_permits_changes_nothing` 13/21, `a_fire_takes_what_its_arming_stored` 15/23, `a_fire_that_arms_itself_keeps_firing` 14/22, `a_first_ask_that_fails_is_asked_again` 9/24, `a_first_version_is_compared_with_nothing_stored` 6/21, `a_follow_on_acts_as_its_cause_stored` 12/22, `a_forbid_names_its_statement` 5/24, `a_forged_claim_changes_nothing` 5/24, `a_full_store_reports_failed_and_delays_no_one` 1/23, `a_give_up_is_one_commit_of_its_arming` 14/22, `a_guard_reads_an_agents_kind` 9/24, `a_head_in_an_answer_is_the_logs` 6/24, `a_kernel_commit_holds_its_time_due_and_bundle` 13/21, `a_kind_comes_from_its_credential_alone` 4/24, `a_kind_on_the_list_is_read_and_no_other` 8/24, `a_long_id_is_kept_as_a_short_one` 6/24, `a_message_reaches_a_child_of_another_group` 7/21, `a_message_reaches_its_receivers_actor_name` 13/21, `a_move_reads_what_its_app_declares` 7/24, `a_move_whose_position_moved_runs_again` 13/21, `a_node_asks_its_grants_again_by_its_own_clock` 2/24, `a_node_with_no_bundle_serves_only_the_control_actor` 9/21, `a_page_at_the_windows_edge_says_so` 10/21, `a_page_shows_authorized_reads` 7/22, `a_page_stops_where_its_decision_was_made` 57/201, `a_page_the_store_cannot_serve_is_retryable` 7/21, `a_path_names_its_actions_record` 7/24, `a_platform_fact_is_recorded_once` 7/21, `a_platform_log_keeps_its_commit_time` 5/21, `a_platform_move_takes_only_what_it_says` 8/21, `a_program_id_that_is_no_text_is_no_person` 2/21, `a_proposal_may_only_check` 8/21, `a_query_that_does_not_settle_lets_the_resend_go` 13/21, `a_quint_app_answers_its_own_tenant` 7/21, `a_quint_fuse_past_any_deadline_gives_up` 14/22, `a_quint_message_reaches_another_actor` 13/21, `a_range_of_commits_is_an_owners_alone` 3/21, `a_read_gives_what_a_move_takes` 3/22, `a_read_is_decided_for_who_asks` 12/22, `a_read_of_no_control_actor_claims_nothing` 1/22, `a_read_takes_what_the_subset_lets_it` 3/21, `a_refusal_says_what_to_do_instead` 9/21, `a_refused_artefact_stops_its_app_alone` 2/21, `a_refused_page_says_why` 6/22, `a_repeat_comes_before_if_match_and_a_pin` 9/22, `a_repeat_gets_its_first_receipt` 6/21, `a_repeat_is_read_as_it_was_sent` 10/24, `a_request_before_ready_waits_for_its_answer` 13/22, `a_request_says_what_it_was_built_for` 4/21, `a_rotated_key_stays_rotated` 12/21, `a_route_says_what_a_refusal_says` 6/21, `a_rule_refuses_what_would_break_it` 13/21, `a_start_that_panics_stays_in_its_app` 1/23, `a_state_and_a_guard_say_what_would_pass` 2/24, `a_status_stays_typed_under_faults` 1/21, `a_stopped_rule_refuses_every_move` 201/201, `a_stored_bundle_that_reads_serves_beside_one_that_does_not` 1/22, `a_stored_file_that_does_not_read_ends_its_start` 2/21, `a_stuck_call_delays_only_its_own_record` 19/24, `a_token_acts_in_its_issuers_tenant_alone` 9/21, `a_value_given_up_goes_by_the_kernels_own_follow_on` 26/201, `a_value_is_claimed_through_the_route` 15/24, `a_wrong_value_moves_nothing` 11/24, `actor_that_cannot_run_delays_only_its_own_timers` 17/21, `all_or_nothing` 13/21, `an_admission_ends_once_by_its_verdict` 8/21, `an_answer_is_stored_and_no_restart_runs_it_again` 17/21, `an_app_is_described_from_what_it_serves` 3/21, `an_ask_files_one_decision` 5/24, `an_early_delivery_keeps_the_timers_retries` 14/22, `an_input_option_takes_what_it_holds` 6/24, `an_input_with_no_value_starts_no_call` 5/21, `an_intent_that_cannot_run_yet_is_not_lost` 13/21, `an_outage_is_no_verdict_on_a_credential` 9/21, `answered_writes_are_in_every_later_restore` 5/24, `answers_name_their_actor_and_position` 9/22, `any_id_names_one_actor` 17/21, `any_valid_id_reaches_its_record` 7/28, `armings_end_under_every_fault` 6/22, `at_most_once_is_never_sent_twice` 21/21, `authorize_answers_each_move_and_writes_nothing` 5/21, `boot_with_a_corrupt_record_and_a_malformed_bundle` 3/23, `caller_text_moves_no_key` 8/21, `caller_text_stops_at_its_type` 8/23, `cause_is_in_every_request` 14/21, `confirmed_moves_survive_losing_any_node_and_its_disk` 16/21, `crash_between_every_pair_of_writes` 8/21, `egress_a_redirect_asks_what_its_status_says` 1/21, `each_answer_takes_its_own_path` 13/21, `each_destination_holds_its_own_deadline` 13/21, `each_log_names_its_head_on_a_receipt` 3/21, `each_value_stays_with_one_record_under_faults` 10/21, `each_way_a_call_fails_takes_its_path` 7/21, `effect_key_is_stored_and_kept_on_every_attempt` 13/21, `effect_leaves_only_after_its_commit_is_confirmed` 8/21, `effect_that_cannot_apply_is_refused_by_name` 8/22, `engine_error_on_a_fire_is_journaled` 16/21, `every_asked_effect_reaches_egress` 11/21, `every_call_ends_once_the_faults_end` 19/22, `every_call_is_a_fresh_instance_on_any_node` 11/21, `every_follow_on_ends_once_under_faults` 5/21, `every_repeat_carries_its_label` 21/21, `every_row_of_the_table_is_held` 8/21, `every_view_of_a_platform_log_holds_its_rules` 22/22, `failed_receiver_is_never_a_refusal` 13/21, `fan_out_is_not_cut_at_an_invented_limit` 13/21, `final_outcome_is_never_performed_again` 8/21, `first_start_records_the_platform_issuer_once` 3/23, `follow_ons_keep_keys_of_their_own` 13/21, `history_is_the_log_and_not_memory` 5/21, `history_route_walks_a_records_pages` 8/21, `ids_are_the_kernels_and_never_come_back` 11/22, `kit_barrier_tells_adopted_or_cannot_reply` 21/21, `kit_drain_hands_actors_on` 1/22, `kit_late_write_is_in_the_first_snapshot` 2/23, `kit_list_reads_one_page` 2/23, `kit_machine_commits_a_give_ups_outcome` 19/21, `kit_membership_and_placement` 2/21, `kit_point_in_time_read_and_actor_from_image` 3/22, `kit_restore_is_a_whole_prefix` 1/23, `kit_restored_write_still_sends_its_message` 10/23, `kit_send_waits_for_its_commit` 1/23, `kit_start_hook_reads_the_pointer_where_it_is_held` 2/22, `kit_task_hears_a_timer_runs_commit` 9/21, `kit_task_hears_each_confirmed_commit` 1/22, `kit_timer_run_waits_behind_the_fence` 1/22, `kit_unload_or_pin` 1/21, `log_with_a_live_arming_has_its_timer` 9/21, `lost_nodes_timers_fire_with_nothing_asking` 2/22, `machine_faults_outlast_a_restart` 9/22, `marks_say_who_makes_an_app` 7/21, `message_no_receiver_answers_ends_unknown` 21/21, `messages_land_in_their_senders_log_order` 1/21, `moves_run_under_the_hash_their_position_named` 2/21, `new_holder_journals_a_start_with_no_end_unknown` 21/21, `no_later_start_adds_a_move` 3/24, `no_statement_says_who_would_pass` 2/24, `only_a_person_makes_an_app` 10/21, `outcomes_tell_the_truth_under_faults` 23/24, `past_the_window_a_repeat_is_new` 10/21, `platform_facts_live_in_their_logs` 10/21, `read_route_returns_authorized_records` 5/23, `readable_names_are_per_owner` 8/21, `ready_means_recovered` 1/23, `refusal_behind_a_success_is_journaled` 13/21, `refused_intent_and_fire_are_journaled_with_their_cause` 13/21, `replay_folds_what_was_stored_under_a_newer_bundle` 13/21, `retried_request_repeats_no_follow_on` 21/21, `retries_end_inside_every_window` 13/21, `retry_wakes_by_a_seam_timer_through_a_restart` 8/21, `stalled_reader_delays_no_follow_on` 21/21, `status_query_settles_an_unknown_before_any_resend` 13/21, `the_cap_and_the_forbid_with_cedar` 83/204, `the_chain_stays_whole_across_restarts` 6/25, `ingress_answers_under_the_apps_own_bundle` 3/22, `authorization_holds_under_faults` 7/21, `the_key_table_does_what_a_commit_names` 4/21, `the_platform_logs_run_again_once_disks_have_room` 7/20, `the_pointer_moves_from_its_head_under_faults` 5/24, `timer_out_of_retries_ends_in_a_journaled_give_up` 5/22, `timers_fire_after_every_node_restarts` 4/22, `two_tenants_race_for_one_pair` 4/22, `under_faults_each_call_ends_once` 11/21, `what_is_no_id_is_no_outage` 3/21, `what_is_outside_the_subset_is_refused_by_name` 5/21, `who_may_do_what_is_one_closed_table` 8/21, `work_outlives_the_caller_who_hung_up` 22/22.
- **Also seen, by reading only:** the runtime's own loop has a narrower form of this. When a message's handling runs past a timer's due moment, the next wait is read after it, and the due actor is left out of it; the busy look every `BUSY_TIMER_LOOK_MS` asks for a next wakeup of 0, which a due actor never gives. Not run.

## 151. The simulator's node asks had no limit, so no run could lose an ask's answer

- **Scenario:** `a_nodes_ask_ends_at_its_limit` (S-WORK-07), seeds 0 to 3: the one holder of a record asks the start of an effect's attempt while its disk writes nothing for 70 s, and after that its outside work's ask had still not ended, where a production node's ends may-have-run at 65 s. The dst-unowned unit met the same gap first, as X-4 (147), and stood a scenario's hook (`Sim::lose_the_answer_to_a_nodes_next_begin`, held on `work/dst-unowned-x4`) in for it.
- **Found at:** reading `Node::ask` beside the simulator's asks, on main 93c99fd1b, 10 November.
- **Wrong:** a production node asks for its outside work, its pointers, its start and its grants through `Node::ask` (`vendor/temperd/crates/runtime/src/node.rs`, and `temper-serve`'s `OnThisHost::ask`, `keep_the_pointers`, `ask_at_start`, `adopt_grants`): the core goes on with the send for `ASK_WITHIN_MS`, 60 s, and the asker waits `ASK_WITHIN_MS + HEAR_ITS_END_MS`, 65 s, for its end, then hears `MayHaveRun`, and an end that comes later reaches no one. The simulator sent those asks with no budget (`retry_ms: None`, or one drawn of none, 2 s and 20 s for the outside work's), so a refused ask ended at once with `NeverRan(BudgetUsed)` where a production one goes again (read in Messaging's core, `send` and `wait_or_end`, not shown by a scenario), and it waited for their end forever, so no run could lose an ask's answer while its holder stayed the same, and nothing a production node does once an ask ends unknown ran in a run unless the holder changed or died.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs` (`node_work`, `outside_turns_of`, `a_start_turn_on_each_node`, the grants' turn, `send_step` for a request at the authorizer, and `event`'s `Output::Finish`).
- **Fixed:** this push, in the simulator alone: temperd is not v2's to change (decision 169), and `Node::ask` keeps its numbers to itself (`ASK_WITHIN_MS`, `HEAR_ITS_END_MS`, private in `temperd_runtime::node`), so temper-sim states them beside where it uses them, naming where they come from, and `checks/46-ask-limits-are-the-nodes` holds its copies to the runtime's (its plant `plants/C-04/the-simulators-ask-budget-drifts.patch`). Each ask a node of a run makes, its outside work's, pointers', start's, grants' and a request's at its authorizer (`Sim::send`, which a production node's `Shell::ask` makes through `Node::ask`), is sent as `Node::ask` sends it, `send_with_budget(call, actor, body, None, ASK_WITHIN_MS)`, in place of no budget or one drawn from none, 2 s and 20 s. An asker whose node's clock passes `ASK_HEARD_WITHIN_MS` with no end heard, once that node's due timers have run, hears what `Node::ask` says then, that a handler may have run: the outside work `AskFailed`, a pointer, start or grant no reply, and a caller `NotAnswered` with `may_have_run`. A later end reaches no one. A seed can draw `FaultKind::AskAnswerLost`, at weight 10 and 20 in a recovery, a third of `MessageLost`'s, since each lost answer is waited out for its asker's 65 s: at `MessageLost`'s 30 and 60, `60-dst` took 41% longer than on main, at 10 and 20 about 25% (measured on one quiet workspace). It has one node's ask out now end, whenever its end comes, with no one to hear it, and time passes a tick at a time, every node's work going on and the seed's faults drawn on each transition as ever, until its asker's limit runs out on its own clock; another answer lost meanwhile is only late, and a last look waits it out. A caller whose answer came too late, and whose node then died, hears that its node died, as `callers_gone` tells a caller with nothing heard. That no late answer reaches the outside work is `a_nodes_ask_ends_at_its_limit`'s to hold, and `plants/S-WORK-07/a-late-answer-reaches-the-outside-work.patch` is its plant.
- **Since (11 November, decision 188):** the two numbers are the runtime's own. v2's patch 019b0c311 made both public, and temper-sim named them in `temperd_runtime::node` (f258f6ed9), so it holds no copy. A later v2 patch moved both to `temperd_messaging::retry`, beside the send they budget, which `Node::ask` takes them from, so temper-sim names them there (`pub const ASK_WITHIN_MS: u64 = temperd_messaging::retry::ASK_WITHIN_MS;`, and `ASK_HEAR_ITS_END_MS` as `HEAR_ITS_END_MS`) and needs no link to the runtime. `checks/46-ask-limits-are-the-nodes` now holds that temper-sim names each that way and states neither itself, and pins the runtime's two numbers, so a change to one comes with a change to the check under rule 11. Its plant is re-cut on that form. What is still v2's own is the asker's wait: `waited_out`, `wait_out_an_ask` and `asks_out_of_time` re-do `Node::ask`'s `recv_timeout` (inventory A1-9).

## 152. The runtime's core thread took an actor's due timer only when another wakeup came, once its deadline passed during other work

- **Scenario:** none of v2's: the simulator reads each node's wait before every tick (finding 150), so it never loses a deadline this way. Red as two tests of the vendored runtime with its clock in hand: `an_overdue_timer_no_step_has_told_is_a_wakeup_at_once` in `vendor/temperd/crates/timers/tests/core.rs`, and `a_deadline_that_passes_while_other_work_runs_is_a_wakeup_at_once` in `vendor/temperd/crates/dst/tests/timers.rs`, on the production engine under temperd's harness.
- **Found at:** cd977ac11, by reading (150's "also seen"). Red at afa242140: 30 ms past the deadline, with no timer step since, the timers core read 14,970 ms to its next wakeup and the engine 2,270 ms.
- **Wrong:** `Timers::next_wakeup_ms` left out every actor whose earliest deadline had passed, on the reading that a step had told it. Only a timer step (an `Effect::Due` for each due actor) or a load, commit or empty run of that actor tells it. The runtime's `core_thread` steps the timers when the wait it read before the deadline runs out, and while results keep coming it looks every `BUSY_TIMER_LOOK_MS` (50 ms) but steps only on a next wakeup of 0. A result that ended that wait before the deadline, with the core thread still at work when it passed, left both reading the wakeup after it, where the due actor was missing: its timer waited for the node's next other wakeup (a lease renewal, the scan, a request's limit), unless the actor committed meanwhile.
- **Where:** the vendored timers core, `vendor/temperd/crates/timers/src/core.rs` (`Timers::next_wakeup_ms`), which `vendor/temperd/crates/runtime/src/lib.rs` (`core_thread`) reads through `Engine::next_wakeup_ms`.
- **Fixed:** c7b6549fa, then dropped at 868853bea with upstream's main as it is (decision 169; `vendor/temperd/VENDORED.md`, "Dropped, because they fix temperd"), so it is open upstream, and the two tests above went with it. What the fix did: each loaded actor carries `told`, set where a `Due` goes out for it and cleared where its earliest deadline is set, and an overdue actor not told is a wakeup of 0, so the core thread's look and its wait both take it. A told one still asks for nothing, so no timer step ends with a timer due at once.

## 239. A node kept up to 10,000 actors loaded whatever files its process may open

- **Scenario:** `a_node_holds_more_records_than_its_open_files` (`scenarios/files/mod.rs`), seed 0 at b389b0ae: the
  nodes' disks refused 144 opens for a full file table of 112, 18 actors loaded on one node (scenarios/files/RED.md).
- **Found at:** the staging node, 21 November 2026, 06:21Z: temper-serve crash-looped "taking a connection (too many
  open files)" at about 11,000 records during a 10,000-record import. Each loaded actor's database keeps 7 files open
  (3 SQLite connections, each with the database and its log, and one file of shared memory: /proc/<pid>/fd on the
  node, and docs/execution.md's 70,024 files for 10,000 actors), and the node may open 65,536. Not by a DST run: the
  simulator's disk had no file table until this scenario's red commit.
- **Wrong:** S-CLUSTER-06 says a node's cost follows pending work, not data. A node's engine kept up to its default
  10,000 actors loaded, a number of its own, so 7 x 10,000 files outgrew the 65,536 its process may hold, and from
  then on it could open no store, accept no connection, and start no actor.
- **Where:** `temperd_runtime::node` (`Node::start_hearing`, which took `Config::of_a_node()` as it was), and the
  engine's `loaded_limit`.
- **Fixed:** 51d5c258, and the push answering review rv-de2db938. A node reads its file table's soft limit
  (`/proc/self/limits`) and shares it out: its requests' connections (`REQUESTS_AT_ONCE`, held by the listener), its
  bucket's (`BUCKET_CONNECTIONS`, held by the node's store), its handlers' outside calls'
  (`OUTSIDE_CONNECTIONS_AT_ONCE`, held by `OsNetwork`), its own files (`NODE_OWN_FILES`), and the rest to its actors,
  keeping no more loaded than those files hold at `temperd_storage::FILES_PER_LOADED_ACTOR` (8, with the rollback
  journal a new database holds while it is made a log-keeping one) each (`Config::of_a_node_holding`), never more
  than the default's 10,000: under 65,536, (65,536 - 2,048) / 8 = 7,936. Past that the engine puts out the idle
  actor it used least recently, so the records a node holds are bounded by its disk. The simulator's node is
  configured the same way under its file table, which now counts the file of shared memory from an actor's first map
  of it to its last unmap. The listener backs off and takes connections again after a full file table in `accept`,
  where it had ended its serve.

## 238. A feed lost with its node leaves a record's last move out of its app's index

- **Scenario:** `lists_match_single_reads` seed 4, on branch `v2-index/dst` merged with the index's commit (the
  scenarios binary lists it once Sesh signs its main.rs line). Red at 85231ff8 before the index existed; still red
  after it, on this.
- **Found at:** Track B's first green run, 21 November 2026, by prints in the feed (never landed): a node heard the
  lapse of wait `lw-4-0` (a timer's fire, its log's position 1), asked the wait's actor for its rows, and its life
  ended before the feed reached the index. The index kept the copy at position 0 (`Waiting`) through every later round,
  while a single read said `Lapsed` at 1. A lapsed wait has no move left, so no later feed repairs it.
- **Wrong:** S-READ-04 says the index is fed by reliable messages, one per commit that changes a row, and a feed that
  ends unknown is followed by a fresh one. The feed here is each node's work off its handlers (`IndexFeed` in
  `temper_host::node_task`), which dies with its node.
- **Where:** `crates/temper-host/src/node_task.rs` (`IndexFeed`, `fed`), `crates/temper-kernel/src/commit/index.rs`.
- **Fixed:** this push, by catching the index up from the records' logs, which is also the backfill of records older
  than the index. Each copy keeps the position it was caught up to, and the index keeps, per actor, the newest file of
  that actor's log it has caught up from (`StoredAt`, rows of the index actor's own log, `crates/temper-kernel/src/
  commit/index.rs`). Each node keeps a pass for each app its board says it serves (`OutsideWork::serves` in
  `temper_host::node_task`), 10 s after its work begins and every 5 minutes after (`INDEX_PASS_AFTER_START`,
  `INDEX_PASS_EVERY`), and a pass lists nothing unless the node holds the app's index then (`files_for_the_index`), so
  one node in the cluster passes over an app. A commit of the index under an epoch the app's passes here did not begin
  under begins them again (`OutsideWork::heard`), so a node that took the index up from its checkpoint passes 10 s
  later, not at the next 5 minutes of passes that found it held elsewhere. A pass lists the app's actors' files in the
  bucket, asks the index which of them it is behind on (`behind_ask`), a page of 1,000 at a time, asks those actors for
  their rows, and feeds them (`S` feed), 64 asks at once. A lost feed is repaired by the next pass, and a pass that
  finds nothing behind asks no record. Live feeds still go one per batch of heard commits, so a move costs about one
  index row. The work off a node's handlers now begins once at its start (`Node::run_off_handlers`, vendor/temperd), so
  a node no commit comes to still makes its passes; the simulator begins it the same way.
  - Red: `a_list_catches_up_with_no_move_left` (scenarios/lists/converges.rs, written for this) and the lists
    scenarios as review rv-3be0f6e3 tightened them, at the scenario commit before the code (scenarios/lists/RED.md).
  - Green: seeds 0-7 on v2-index2's build sandbox, 21 November 2026. At the commit where every node passed over
    every app it served: `a_list_catches_up_with_no_move_left` passed 0, 1, 3, 4, 5, 6 and 7, caught up 25-41 s after
    the faults end (red at the scenario commit on 1, 2, 3, 4 and 6, the index holding waits at position 0 or not at all
    while their reads say 1), and seed 2 caught up in 25 s and then failed `authz_holds` at the run's end on an index
    log a disk I/O error left unread, the class scenarios/suite/RED.md holds for the storm; `lists_match_single_reads`
    passed 0, 1, 3, 4, 5, 6 and 7 (red at the scenario commit on 0, 1, 2, 3, 4 and 6 for rows behind their reads, and
    on 7 for finding 229's shape), and seed 2 failed the audit's rule B after the quiet, finding 229's shape. At the
    commit where only the node holding the index passes (41cd8150): `a_list_catches_up_with_no_move_left`,
    `lists_match_single_reads` and `a_wait_answers_the_move_it_waits_for` each pass all of seeds 0-7; seed 2's two
    failures above, in classes of their own, are not met on this schedule, and are not fixed by it.

## 240. The storm of every invariant restarts nodes every few seconds, so nothing waits out a caller's window under it (open)

- **Question:** is `EVERY_INVARIANT`'s fault mix (`Focus::NONE` in `Options::weighted_for_a_storm`) one a cluster can
  be held to for liveness while it lasts, or only for safety? Sesh and Rita's answer for now (hub chat, 21 November
  2026): safety under it in every round, liveness only after it (`Sim::quiet`), within a stated bound.
- **Found at:** the lists unit's scenarios set up before the faults (`Run::start_set_up_before_the_faults`, review
  rv-3be0f6e3), on main de2db938 and with the index's catch-up, 21 November 2026, on v2-index2's build sandbox
  (Tensorlake, 16 CPUs), by prints of each try of a held read and its poke (never landed):
  - seed 4, `a_wait_answers_the_move_it_waits_for` (trace 2e32555e9cdda720): 292-373 s into the run nodes 1 and 2
    were on their 41st to 43rd and 47th to 49th lives, a restart every 6-7 s on average since the run began; every
    try of the held read and of the poke printed went to node 1, 2 or 3 and ended 503 or with its node's life, so
    after its 60 s (`ASK_WITHIN_MS`) the caller's last answer was 503;
  - seed 5, the same scenario (trace 0f154833a1c480fa): node 3 went from its 190th life to its 206th in 82 s
    (1,660-1,742 s in), one restart every 5 s, and node 4 from its 216th to its 253rd;
  - over seeds 0-7, on main's code and with the index's catch-up alike: the held read was answered with the poke on
    1 seed of 8, and `lists_match_single_reads`' list never caught up within twelve rounds on any, 6 of them with a
    page unanswered in the last round.
- **Why it may be wrong:** each crash family is drawn on for 3 seeds in 4 and weighed 1, 2 or 4 times its kinds'
  weights, every node at once, for the whole run. A production node restarts after a deploy or a failure, not every
  few seconds for hours. Under such a mix no request can be held to an answer, so a scenario that asks one under it
  fails for the mix, not for the code (the lists unit's three did, red on main's code and the fix the same).
- **Where:** `crates/temper-sim/src/lib.rs` (`Options::weighted_for_a_storm`, the crash family's weights and the rate
  each step draws a fault at); `scenarios/suite/storm.rs` (`EVERY_INVARIANT`).
- **Fixed:** not a fix: the question is Sesh's. Meanwhile the lists unit's scenarios judge safety in every round
  under the faults and liveness after `Sim::quiet`, each quiet a row in checks/dst-guards/fault-free.txt.

## Not sure

- **227. `made_keys_in_the_table`**, `a_commit_after_its_new_holders_clock_steps_back` seed 2. First seen at c1d3c8b0c (run as 1fd15f4e6, the same tree), trace 0a9b6fecffc5e362, transition 17314, the clock stepped back at try 0 on node 3 (records: run/logs/clock-back/clock-back-clean-and-planted-1fd15f4e6.log). At the run's end, the app the platform log answered Applied at position 4 of its tenant's log has no data key on the store ("nothing holds /suite-cluster/keys/...-/app").
  Replayed at abf3c24ac: main's b6d39fa39 with prints that were never landed, and the schedule's try loop written out by hand. Trace 87c59873ab413c08, ending at transition 50612, the clock stepped back at try 6 on node 2 (records: run/logs/clock-back/made-keys-replay-seed2-abf3c24ac.log). The same seed fails the same way there, on the same app at the same position, but the trace differs from the first sighting. The same trace and transition come without the prints at 26951de46, whose tree is b6d39fa39's (clean seed 2 in run/logs/clock-back/clock-back-final-26951de46.log), so the prints changed nothing in the run. The first three bullets below describe the 87c59873ab413c08 run, as its log shows it:
  - The platform log answered the shell's ask for the make Applied at 4 (the client's ask 51, for caller 10). The store heard one request for `/vault/suite-cluster/keys/...-a817f9f16c50bfa575fc7386e2c991657-/app`, a GET, and no PUT from any try. Whether the GET's answer came back and a PUT went out and was lost on the way isn't shown. Caller 10 was told 503 on each of its three tries.
  - Much later, a shell asking for another caller (92) was answered Applied at 4 again. The store heard nothing more for that key, and caller 92 was told 503 on each of its tries. The prints show only the make asks, so whether caller 92's carry-out began at all isn't shown.
  - No caller whose make came back Applied for that app was told 200. At the end nothing was in flight at the fronts ("in flight at the fronts 0"), and no key was stored.

  The next two bullets are read from SPEC and the code, not from the log:
  - SPEC (S-LOG-04) has a committed move name the key-table change it makes, and the key's object sits outside every actor; it names no carrier. In the code, the shell answering the caller carries the key out after the commit and before it answers (crates/temper-api/src/shell.rs: `answer` at :61 is the only caller of `carried_out` at :121; crates/temper-egress/src/vault.rs `carry_out`). So nothing in the code carries out a committed make's key but a shell answering an ask of it.
  - The suite's quiet phase (quiet.rs `settle`, :99) sends each install-path request left with no answer again under its key, a person's make of an app among them. The schedules in schedules.rs, the clock-back's among them, end at `Run::ended` with no quiet phase. grants_wait.rs's written schedule takes it (scenarios/suite/mod.rs, `then_quiet`). No quiet phase ran on this schedule, so what it would have done isn't seen.

  Not settled here, and so under "Not sure": a committed make whose key is stored by no carry-out, while no caller asks again, could be the kernel's to carry out on its own (Part 1, our code: shell.rs's `answer` and `carried_out`); or `made_keys_in_the_table` could be holding a run to more than SPEC promises, and should count only makes a caller was told succeeded (Part 2, inv_vault.rs); or the clock-back schedule could take the suite's quiet phase, as grants_wait.rs's does. scenarios/suite/RED.md has its line.
- **`one_handler_at_a_time`**, every seed from 0 to 199, first listed at fd857a42. A stalled node and its replacement each ran the same actor. No code changed: 3d5a9abc changed the promise to one handler per node. So the code or the promise may have been wrong, and the record doesn't say which.
- **`replaced_holder_work_stays_invisible`**, every seed from 0 to 199, first listed at fd857a42. A replaced holder's write was visible after a restore. No code changed here either: 3d5a9abc changed the promise to allow it until the next owner's first snapshot. Same doubt.
- **`answered_writes_are_in_every_later_restore`**, seeds 119, 163 and 170 at 257e97c6, "node not booted". Fixed in the simulator at c6ceb303. That commit calls it the simulator's mistake, and the report from the same work says the wrong assumption is in the scenario.
- **`rows_stay_and_fires_are_checked_at_their_positions`**, seed 3 under faults, on its first run on production code, on a checkout not on main. Its author blamed the scenario's own rule, since a node that has just claimed an actor can show a blank database while it restores. The author inferred that from the code and did not trace it.
- **`kit_point_in_time_read_and_actor_from_image`**, seeds 0 and 1 at 9b336fa on branch `unit/host-conformance-kit`, failing trace check G-RECHECK. Never diagnosed. The author guessed the trace check doesn't see a write to the bucket. It passed on 3 seeds at 1fa6436 with no record of why.
- **`kit_failed_timer_run_commits_nothing`**, seed 0 at 9b336fa, failing trace check S-COMMIT-01. Seed 6 at c80210b failed the same check in `kit_late_write_is_in_the_first_snapshot`, `kit_timer_is_delivered_while_set`, `kit_membership_and_placement` and `kit_send_to_another_apps_actor`. Never diagnosed: the author said it could be the scenario, the trace check or the pinned copy.
- **`audit_split_owner_stays`**, 20 of 20 seeds, an auditor's scratch scenario at f2d01c76, not committed. An elected scanner that reaches the bucket but not its peers keeps its record, so timers on the other nodes' unloaded actors don't run until the split ends. The auditor called it a limit and not a regression.
- **`timers_fire_after_every_node_restarts`**, seed 58 and seed 34 on the timer branch's schedules, seed 838 on main at 095d54a9, and **`lost_nodes_timers_fire_with_nothing_asking`**, seed 179 on the timer branch, seed 1386 on main at 095d54a9. "Had not fired", with the fire in the log. Traced on seed 58: the fire commits, the next timer run starts in the same step and holds the database, a crash lands inside that run, and nothing brings the actor back, so `Watching` in `tickets.rs` never reads the row. About 1 run in 400. Seeds 0 to 199 miss it on today's schedule, and it can come back when a schedule moves. It came back: `lost_nodes_timers_fire_with_nothing_asking` seed 184, on the checks at 29baab93 and again at 229d3186, said node 1 lost `l2` and no other node fired it. Traced at 229d3186: node 3 takes `l2` by its wake entry at 60474 ms and commits the fire at 60924 ms, and `CrashInWork` lands on node 3 at 74704 ms. Every read of `l2` from the fire until the end of the run gets nothing, and asked at the end its log holds the request and one fire, with one delivery, so the fire happened and the watch could not see it. Not shown on this seed: what held the database between the fire and the crash. Since the push that holds this line, that scenario and `timer_out_of_retries_ends_in_a_journaled_give_up` read what no view saw from the log itself, as `timers_fire_after_every_node_restarts` already did, so a view that can't be read fails none of them. `actor_that_cannot_run_delays_only_its_own_timers` and `timer_fires_on_an_unloaded_actor` still read `first_fire_ms` from views, with no crash in their faults to my reading, and `log_with_a_live_arming_has_its_timer` needs a view, since only one shows the timer beside the arming. It came back again: seeds 184 and 865 at ff96bf73, and 567 and 822 at c66f35bb, each with one fire in the log, from before anything asked. On seed 184 at ff96bf73, `l1` on the same node shows the window: reads got nothing from its fire's commit at 61,368 ms until a later run that wrote nothing at 74,704 ms, and then read both rows. Since 77ab99d2 the scenario reads the fire from the log, as `timers_fire_after_every_node_restarts` does, and it passed 1,000 of 1,000 at 0815ff12.
- **`a_restore_holds_every_answered_write`**, in `a_fire_is_one_append_of_the_whole_move` seed 106 and `a_delivery_fires_only_a_live_due_arming` seed 131 on the timer branch, and in `commit_holds_the_whole_move` seed 165 and `kernel_commit_is_one_append_as_the_platform` seed 64 on main at 52a52618. Traced on the first: a copied frame ran one request twice, the first run's check let go, and the second run's write, not yet in the bucket, was counted as answered, because what a request made is kept by request and not by run. So a false alarm in the assertion library. Not seen since main's d58fcf1e runs a frame once.
- **`audit_stopped_drain`**, an auditor's scratch scenario at f2d01c76, seed not recorded, not committed. A drained node with its process up swallows wakes too, and this also fails with the wake looped back as the runtime came. The auditor didn't count it, because a production drain ends when the process exits, and the report still lists it as open.
- **`a_status_says_what_each_app_stands_as`** and **`a_wait_on_a_status_costs_nothing`**, seed 1, at a4a5738b and 3e69e273, which hold main's code as it was then, and again at bc358546: a new app with no bundle reads `"state":"ready"` where the scenario says `asleep`, its control actor loaded by the first owner's write. Not looked into, so the record doesn't say whether the code or the scenario is wrong.
- **`an_app_is_described_from_what_it_serves`**, seed 1, at the same commits: `POST /apps/{app}/vault/{handle} is on the list and undeclared: 404 {"code":"undeclared_route","names":"POST /apps/1/vault/{handle}"}`. Not looked into either.

## 82. The simulator's nodes took part in Messaging, which no production node did

- **Scenario:** `a_quint_message_reaches_another_actor` seed 1, as a node runs one (`Options::as_a_node_runs`), which passed with the router in place, so its red had to take the router's delivery out (`scenarios/kernel/quint-apps/RED.md`).
- **Found at:** f09a56e9c, writing that scenario. `docs/NOT-WIRED.md` already said a production node dropped `Event::Deliver`.
- **Wrong:** every simulated node runs the router and its transport, while `temperd_runtime::node::Node::start` started the engine alone, and its event loop dropped what a handler sent. So each scenario where a handler sends passed on a path no production node ran, `as_a_node_runs` among them, which reads only `seam` and `waits_for_its_lease` from what a node is.
- **Where:** the simulator's claim to run nodes as a node's program does: `Options::as_a_node_runs`, `crates/temper-sim/src/lib.rs`. The code that was missing was the node's.
- **Fixed:** this push, by the node: it starts the router and its transport over mutual TLS, and `temper-serve` won't start without its Messaging port and certificate, so the two now run the same path. `docs/used-as-a-user/wire-way-in.md`.

## 102. The simulator's authorizer read the cluster's clock and not its node's

- **Scenario:** `ingress_uses_its_nodes_own_clock` seeds 0 to 3, red at 663fe99c with the request handler's clock as it was for one commit.
- **Found at:** the DST audit (dst-fix-prod), reading `Sim::call` beside `temper-serve`'s `Shell::ask`.
- **Wrong:** `Sim::call` handed `intercept` the cluster's `elapsed_ms`, while a production node's request handler reads `Node::now_ms`, its own wall clock, and a handler in the simulator reads its own node's. So a skewed clock never reached a request handler: one let through a first move its node's clock had put past its guard, and the actor it started refused the move on that clock, having been claimed for nothing.
- **Where:** the simulator, `crates/temper-sim/src/lib.rs`.
- **Fixed:** 8488b837, on main at 14b6cb57. The start and grants turns read the cluster's clock until ebd168ea1, which hands them their node's, as `Node::now_ms` is on a production node: red at 9e9fa2a67, `a_node_asks_its_grants_again_by_its_own_clock` seeds 0 to 3, a node that asked its grants again after the wait passed on the cluster's clock and before it did on its own.


## 129. A send from an actor named by its id alone went to its receiver's id alone, a path no node takes

- **Scenario:** the shared-id red, a bare-named message to an id two types share, on `work/scenarios-naming` at 62be959b2 (scenarios-naming writer). `two_quint_types_sharing_an_id_stay_two_records` (lang-146) passes without the fix, since its tour is asked as the actor names it, `Tour-x`.
- **Found at:** reading `name_to_send_to` in `crates/temper-kernel/src/claims.rs` while writing that scenario (lang-146), and building the make (lang-code). Not by a DST run.
- **Wrong:** a sender whose actor was named by its record's id alone, as the scripts and workloads of the kernel's scenarios name actors, sent every message to its receiver's id alone. No node does that: the actor names every actor `<Set>-<id>`, and a node's actors send as the actor names them. So the simulator delivered on a path no node takes, and in that world two types sharing an id shared one actor, a ticket and a pass under one code written into one log.
- **Where:** `name_to_send_to`, which `MoveMachine`'s delivery calls for every message and give-up.
- **Fixed:** on main, from `work/lang-names` with `work/scenarios-naming` (merged at 77445d6e9): every send goes to `actor_name_of` of its receiver's type and id, and a registry actor keeps its one name. It moved the scenarios below, which asked the receiver by its id alone and waited for the message there; `work/scenarios-naming` (687cac0f8) asks each as a node is asked, with its red at 62be959b2, and lands with the fix. Each failed at seed 0 at 2fd0cacbc with the fix and the old text:
  - `commit_holds_the_whole_move` (`scenarios/kernel/commit-core/commit_holds_the_whole_move.rs`), seed 0: transition 143: Shipment-s1 on node 1, Told at position 0: its commit wrote a record of another actor: ["Shipment s1"]
  - `a_fire_is_checked_at_the_position_it_fills` (`scenarios/kernel/commit-core/a_fire_is_checked_at_the_position_it_fills.rs`), seed 0: transition 163: Shipment-s1 on node 1, Told at position 0: on the state at the position it fills it writes [WrittenRecord { record: Name("Shipment"), id: OpaqueId(Shipment-s1, 11), fields: {Name("created"): Time(Time(Int { negativ ...
  - `refusal_behind_a_success_is_journaled` (`scenarios/kernel/messages-between-actors/refusal_behind_a_success_is_journaled.rs`), seed 0: transition 1668: d-closed was sent one message, and 0 commits decide it: ["Stock", "Close"]
  - `failed_receiver_is_never_a_refusal` (`scenarios/kernel/messages-between-actors/failed_receiver_is_never_a_refusal.rs`), seed 0: transition 1319: o-waits sent d-broken a message at 1, and after 300000 ms no handler has run it: nothing tried
  - `message_no_receiver_answers_ends_unknown` (`scenarios/kernel/messages-between-actors/message_no_receiver_answers_ends_unknown.rs`), seed 0: transition 45743: with no answer it should have ended unknown on its path, and it ended Some(Refused { reason: NoSuchRecord }) in Bounced
  - `fan_out_is_not_cut_at_an_invented_limit` (`scenarios/kernel/messages-between-actors/fan_out_is_not_cut_at_an_invented_limit.rs`), seed 0: transition 1809: d-spread-0 was sent one message, and its log decides 0
  - `work_outlives_the_caller_who_hung_up` (`scenarios/kernel/messages-between-actors/work_outlives_the_caller_who_hung_up.rs`), seed 0: transition 5116: a sender journaled Some(Refused { reason: NoSuchRecord }) of a message to d-ready, and d-ready's log says None under its key
  - `retried_request_repeats_no_follow_on` (`scenarios/kernel/messages-between-actors/retried_request_repeats_no_follow_on.rs`), seed 0: transition 2920: one write retried three times sent d-ready 0 messages: ["Stock"]
  - `stalled_reader_delays_no_follow_on` (`scenarios/kernel/messages-between-actors/stalled_reader_delays_no_follow_on.rs`), seed 0: transition 1448: a sender journaled Some(Refused { reason: NoSuchRecord }) of a message to d-ready, and d-ready's log says None under its key
  - `every_follow_on_ends_once_under_faults` (`scenarios/kernel/messages-between-actors/every_follow_on_ends_once_under_faults.rs`), seed 0: transition 8729: f0 journaled a refusal from d-ready, which nothing here can refuse
  - `messages_land_in_their_senders_log_order` (`scenarios/kernel/messages-between-actors/messages_land_in_their_senders_log_order.rs`), seed 0: transition 6097: k-together was freed and sent two messages, and its log holds ["Stick", "Free"]
  - `a_stopped_rule_refuses_every_move` (`scenarios/kernel/quint-apps/a_stopped_rule_refuses_every_move.rs`), seed 0: transition 1374: a message that would break the rule came, and no commit of it says the rule refused it
  Six more failed in that run, and fail the same on main at 55e36af99, five with the same trace, and at the tip of `work/lang-code`, which sends by type and id only a make: `ingress_checks_policy_first`, `a_read_is_decided_for_who_asks`, `a_role_given_lets_its_first_move_through`, `a_stranger_hears_one_answer_to_a_move`, `a_stranger_hears_one_answer_to_a_read` and `an_app_is_described_from_what_it_serves`, so this fix is not what moves them.

## 127. A scenario dropped what its random runs found

- **Scenario:** `corrupted_disk_keeps_answered_writes`, through `known_failing_facts_still_fail`, seed 0 at 95df8e98.
- **Found at:** the DST audit (dst-fix-judges), reading `at_random`'s `let (sim, _) = run_seed(..)`.
- **Wrong:** the scenario's half at random runs up to 16 seeds of disk damage and crashes until the damage lands. It threw away each run's failure and asked only that the damage landed. So whatever such a run broke went unsaid, and only the scripted half's failure was recorded. With the failures kept, seed 0 at 95df8e98 failed at random, at transition 621, on the trace check: "stage is broken: file 3 of Hold { holder: Holder { node: 2, boot: 2 }, actor: …-c, epoch: 2 } was built holding commit 9, and its pages hold Some(8)". That is the known-failing fact itself, a damaged database's file reaching the bucket with what its owner never committed, caught earlier than the harness's audit catches it. On main at 546d413f, seeds 0 to 23 failed only in the scripted half, all on "TXID 4's rows hash to 81efd7d14ddddc62, and its owner's to Some(8cd708bc9078b615) at commit 3". No random run failed there.
- **Where:** the scenario, `scenarios/host/conformance/corrupted_disk_keeps_answered_writes.rs`. The runtime's own fault behind it is still the known-failing fact in `scenarios/host/conformance/KNOWN-FAILING.md`.
- **Fixed:** this push. A random run's failure is the scenario's ending. `KNOWN_FAILING`'s `fails_with` holds each way a fact is recorded to fail, and today that is one way for this fact. `known_failing_facts_still_fail` takes any listed way and no other, with a new red where the audit is taken out.

## 241. A node let its app's grants run out while it was being asked, and refused callers' requests before their key

- **Scenario:** `grants_kept_current_while_asked` (`scenarios/hotpath/mod.rs`), seeds 0, 1 and 2 at e2f23e64: with
  the faults over and the control actor up, a counter held by a node that holds neither the control actor nor the
  bumps' authorizer, bumped once a second, had 1 to 3 asks in 23 to 28 refused before their key, "this node last asked for
  its app's grants more than their window ago" (scenarios/hotpath/RED.md).
- **Found at:** the staging node, 21 November 2026 (v2-r2bench, r2-benchmark-2026-11-21.md): 68 reads answered
  `503 failed:store` and 353 moves `503 unknown`, 5-7% of cold reads and 20% of the moves on a hot record under 64
  writers, each with that sentence in serve.log, though nothing was written. Not by a DST run: no scenario asked a
  node's machines steadily for longer than the window while its own authorizer was idle.
- **Wrong:** S-POLICY-04 says a node "asks that control actor again before deciding one once 10 s have passed since it
  last asked". A node asked again only at its own authorizer when that authorizer's own 10 s had passed, or after a machine found
  the window already over (`GrantsHere::wanted_now`, which sent only with none adopted or none in the window). So a
  request through another node's request handler, or one whose handler ran after the window ended (a cold start's ~1 s, a hot
  record's queue), was refused, and the ask came after the refusal.
- **Where:** `temper_host::grants::GrantsHere::wanted_now`.
- **Fixed:** the green commit after b59a87e6. Each machine's run that decides under its app's grants already marks the
  app wanted; the node program's next turn now asks the control actor once `GRANTS_ASK_AHEAD` (5 s, half the
  window) has passed since the ask of what it adopted, so the answer has the other half to arrive before any request it
  decides would find them past the window. A node no one asks still asks nothing (S-WORK-04, decision 177): the ask
  comes from a machine being asked, never from a clock.
- **Not changed:** a request that finds the grants past their window, when no ask could answer in time (the control
  actor down or cut off), is still refused before its key, and a keyed move refused so is still told unknown, as
  S-COMMIT-02 prescribes for "a try ... that failed before its key was looked up". needs-sesh.md, W-hotpath, says what
  naming that cause in the answer would need.

## 242. A pass after a restart took up again every record it had ever asked, and the last records of an app never caught up

- **Scenario:** `a_pass_after_a_restart_asks_only_what_moved` (`scenarios/lists/restarts.rs`), seed 0 at a677750c:
  five settled waits, every node restarted three times with no move between, and after the second start "a pass took
  up 5 of the 5 waits again", each a new epoch of files (scenarios/lists/RED.md). Seed 1 passed.
- **Found at:** the staging node, 21 November 2026 (v2-index2, the 8-writer kill -9 run of
  r2-benchmark-2026-11-21.md): eight records `sep-00000` to `sep-00007`, the last of the bench app's 10,134 in name
  order, stayed one move behind in the index from 18:24 to past 18:51, across two deploys. The bucket showed why: after
  the 18:27 deploy 9,024 bulk records, none of them moved, got a new epoch's snapshot (from 18:38:58), one take-up each;
  the pass walking them was still going when the next restarts came (18:43, 18:47), and each began the walk again from
  the first name. Not by a DST run: no scenario restarted a cluster more than once with the index caught up.
- **Wrong:** S-READ-04 says a pass asks the actors the index is behind on. The index kept, per actor, the newest file
  the listing named before the ask, and the ask itself takes the actor up: its new holder writes a snapshot as the first
  file of its epoch before its first reply (S-STORE's rule for a new holder). So at the next start that snapshot was
  newer than the place kept, every record the index had ever been fed by a pass read as behind, and each was taken up
  again: a take-up and a snapshot PUT per record per restart, in name order, longer than the deploys apart.
- **Where:** `crates/temper-kernel/src/commit/index.rs` (`run_feed`, the place kept), and the listing in
  `temper_host::node_task::files_for_the_index`.
- **Fixed:** this push. A record's rows now carry the epoch its holder answered under (`ActorRows::epoch`, from the
  ask's own `Txn::epoch`), and the index keeps the later of the place listed and that epoch's first file (`FIRST_TXID`,
  the snapshot before the first reply), so the take-up's own snapshot never reads as behind; a later move is a later
  txid and still does. Green on seeds 0-3 on the commit after, with `a_list_catches_up_with_no_move_left`,
  `lists_match_single_reads` and `a_wait_answers_the_move_it_waits_for` green on seeds 0-3. Also a listing that a page
  or an owner record of went unanswered is no listing (`None`), and the pass lists again after `INDEX_PASS_RELIST`,
  never taking a short listing for the whole; temperd's own `facts::listed`, which `stored_under` and `standing` read,
  still returns what it had when a page fails; under decision 169 that goes to its author as a report, not a patch here. No scenario shows that one red: the simulator's store
  answers every read a node makes of it (`OnThisNode::of_store`), so its listings never fail.
- **Measured live:** the staging node, 21 November 2026 (v2-hotpath, read only, Forum a Forum post). Before
  the fix, after 2,000 imports and three kill -9s on 3d43b848, temper-serve sat near 95% CPU with nothing asked and a
  lone move waited 27 s: that was this walk. In c989007c's first life, whose stored places were still the old ones,
  the node rebuilt about 2,000 actors' local stores a minute (1,993 of 1,994 in one minute's look were the bench
  app's records), at 95-105% CPU with 2 requests in 10 s and RSS rising from 3.1 to 5.8 GB. After the next kill -9 on
  c989007c (20:01:03), none in 3.5 min past the first pass, CPU 0-0.4%, RSS 305 MB.

## 244. A scenario asked the install path under its faults and ended with a person's vault write applied but not yet carried out

- **Scenario:** `a_pinned_ref_names_one_commit` (`scenarios/lists/sources.rs`), seed 1 at ab4b06c4: the run's own
  invariant `values_sealed_at_their_version` (S-DOOR-03) broke at transition 20013, a person's vault key applied at
  commit 9 with no value sealed at version 9. Seeds 11 and 14 broke `made_keys_in_the_table` the same way.
- **Found at:** v2-dst-seams's sweep of main (Forum a Forum post), 21 November 2026.
- **Wrong:** decision 207 has every written schedule set up before its faults, and leaves the install path under faults
  to the installs storm, which ends through the quiet phase. This scenario was the last caller of `Run::start`, which
  asked the install path with the seed's faults on, and it stopped asking once a deploy was asked. On seed 1 the log
  applied the vault write at 9, the shell's `ReadCommit` at 9 ended `MayHaveRun`, so the write was not carried out and
  its caller was answered 503; the caller's repeat under the same key, which the log's de-duplication answers with the
  same Applied position and so seals, was never asked. The run then ended through `Run::ended`, with no quiet phase, and
  the end look judged a write its caller had not yet repeated. The kernel did what S-DOOR-03 says: an applied write
  whose carrying out fails answers 503 and is carried out when its caller asks again.
- **Where:** `scenarios/lists/sources.rs` (its start), and `Run::start` in `scenarios/suite/storm.rs`.
- **Fixed:** this push. The scenario starts through `Run::start_set_up_before_the_faults` (its subject is a ref, not
  installing), and is listed among that start's held ends in checks/dst-guards; `Run::start`, with no caller left, is
  deleted. Seeds 0-15 on the same build: seeds 1, 5, 7, 8, 9, 10, 11, 13 and 14 of this scenario went from red to
  green, and no other scenario's result changed (the 15 scenarios that end through `Run::ended`, seeds 0-15).
  The gap the run found stays in the design: between a 503 and its caller's repeat, a key's version names a value no
  one sealed. Closing it needs the seal before the commit, named by the caller's key; that is a decision for S-DOOR-03,
  not a patch here.

## 246. No simulated run reaches a module call's deadline stop, as a simulated module computes in no time (open, by decision)

- **Found by:** task t-v2-dst-faults, 21 November 2026, reaching the deadline under `FaultKind::DestinationsSlow`
  (4c2f8d711d). A destination answers a calling module's call 6 to 10 s late. The 4 seeds of 0-15 first said here were
  the fault's windows, not its landings; and the keyed app's destination then declared 5 s (keyed.qnt), as the
  pager's does, so a late answer ended the egress call at that deadline, and no module waited one out. Since the
  review fixes of 4c2f8d711d and a99c00f55d the keyed app's declares 15 s, so its module waits out each late answer,
  and a late answer lands only when a receive meets it still to come: on `outside_work_holds_through_a_storm` seeds
  0-31 (arni main 990735e4ff with the fixes) it landed on 8 seeds (1, 2, 4, 6, 11, 14, 24 and 29), and all 32 passed.
- **Why:** S-MODULE-09's deadline counts what a module computes. `temper_wasm`'s egress call sets the epoch deadline
  again at each reply, so a destination's wait never counts, by design. A module's computing runs inside one poll of
  its run, and the run's clock moves only between polls, so no tick of its node's deadline clock
  (`temper_host::outside`, on the run's clock since 10608ddbff) lands while it computes. Only a node on a real clock
  reaches the stop, where a `memory.fill` loop costs real time for few instructions.
- **Not changed (focus-temper-v2, a Forum post):** the stop is claimed on serve's real clock only (docs/DST-CLAIMS.md).
  A judge instead holds that no simulated module call ends past its deadline, which catches a deadline that counts a
  destination's wait (handed to v2-dst-claims with its plant).
- **The route if one is ever wanted:** give calling and pure runs a fuel yield interval (wasmtime's
  `fuel_async_yield_interval`), so a long computation yields to its executor every so many instructions, and add a
  fault where the run's clock moves between two polls of a computing module (a node too slow for its work). That
  changes production, as serve's runs would yield too. Take it when something shows a heavy module holding a runtime
  worker, not to buy reach.

## 247. A node's own asks found its app's grants past their window when no caller had asked for longer, and were refused

- **Scenario:** `grants_kept_current_while_asked` (`scenarios/hotpath/mod.rs`), seeds 0, 1 and 2 at 95e39a67: with the
  faults over, three counters of the guarded app started through the front and then no caller at any authorizer for two
  periods of the index's passes; 2 of the 5 asks heard then of actors their asker held, each pass's ask of the app's
  index, were "not decided: ... -index asked on node 1: Handler(\"this node last asked for its app's grants more than
  their window ago\")" (scenarios/hotpath/RED.md).
- **Found at:** the staging node, 21 November 2026 (v2-hotpath, Forum a Forum post): 26 such refusals in one life
  of c989007c, 20 of them a bench app's bulk records a pass asked for their rows and the rest the apps' index actors.
  Not by a DST run: the grants scenario's tail kept a caller asking once a second, and no scenario watched what a node
  asks for itself while no authorizer is asked.
- **Wrong:** S-POLICY-04 says a node "asks that control actor again before deciding one once 10 s have passed since it
  last asked". A node asked again only before a caller's request at its authorizer (`NodeGrants::before_a_request`,
  `before_asking`) or once a machine had already found the window over (DST-FINDINGS 241's mark). The outside work's
  asks (`OnANode::ask`: an index's passes, which ask the index what it is behind on, each record it is behind on for
  its rows, and the index again with the feed) went straight to the node, so after a quiet longer than the window each
  300 s pass's first ask found the grants past it. A refused ask of the index left the pass's page of 1,000 actors, and
  a refused feed 64 records' rows, to the next pass five minutes later, with their take-ups done again.
- **Where:** `temper_host::outside::OnANode::ask`.
- **Fixed:** the green commit after this entry's RED.md. The outside work holds the life's `NodeGrants`, the authorizer's
  own following (`outside::Held::grants`), and each of its asks first waits (`outside::under_current_grants`) while
  `NodeGrants::waits_before_its_own_ask` says this life has adopted none of the actor's app's grants or sent the ask of
  what it adopted `GRANTS_ASK_AHEAD` (5 s) or more ago. Each look marks the app wanted, so the node program's next turn
  at its pointers asks the control actor by the same path as DST-FINDINGS 241's mark, at most one ask out per app; the
  ask looks again each `POINTER_TURN_EVERY` and waits no longer than the window, after which it goes on and is refused
  as S-COMMIT-02 has it. It goes by the window alone, not before every ask as a node holding the control actor does
  before a caller's request (DST findings 179, about what a caller who heard a grant change answered reads next; the
  node's own work has no such caller). Green on seeds 0-11, with the `grants_reach_in_time` invariant judging every
  step.
- **Not changed:** an ask handed on to another node, the actor's holder, is decided under that node's grants: DST-FINDINGS
  248.

## 248. A holder no authorizer had asked for longer than the window refused what another node handed on to it

- **Scenario:** `grants_kept_current_while_asked` (`scenarios/hotpath/mod.rs`), seeds 0, 2, 3, 8, 9 and 11 at
  335bf8ff, the commit where its second tail fails on an ask refused on the holder it was handed on to as on one
  refused where it was asked: 1 to 10 of a pass's asks of counters held on another node were "not decided: ...
  Handler(\"this node last asked for its app's grants more than their window ago\") (handed on: held on node N)"
  (scenarios/hotpath/RED.md). Seeds 1, 4, 5, 6, 7 and 10 handed nothing on in the quiet.
- **Found at:** DST-FINDINGS 247's green, by its note: the second tail counted these and did not fail on them.
- **Wrong:** S-POLICY-04 holds of the node that decides: it "asks that control actor again before deciding one once
  10 s have passed since it last asked". A holder runs what another node hands on to it with no step of its own first:
  the authorizer's `before_a_request` and `before_asking` run on the node the caller reached, and a holder's machine that
  finds its grants past the window refuses and only then marks them wanted (DST-FINDINGS 241). So the first ask after
  a quiet longer than the window that reaches a holder through another node, a caller's through another authorizer or a
  pass's, is refused before its key though the control actor is up, and the caller is told unknown. On one node (the
  staging node today) the authorizer and the holder are the same and the authorizer's ask covers it.
- **Where:** `temper_host::Hosted::handle`, which ran a caller's request at once under what its node held, and
  `temper_kernel::served::ServedMachine::past_its_window`, which refuses it.
- **Fixed:** a caller's request waits as a start does (`UntilItHearsItsGrants`, now with `Look::Request`). The kernel says
  whether it would be refused so (`ActorMachine::waits_for_its_grants`: it writes the actor's `WaitsForGrants` row and
  marks the app wanted, so the node program's next pointer turn asks); the host waits until its node hears them within
  the window, for one window (`GRANTS_ASK_AGAIN`) at most, then reads its clock again and runs the request, which is
  refused before its key as before if none came. `GrantsHere::heard` wakes every wait at an ask's end whatever it came
  to, so the window is looked at again with no timer of its own, and the simulator holds a wait's wakes as it holds a
  start's. Green on seeds 0-11.
- **Measured:** with a print at the wait's end (not committed), over seeds 0-11, 24 requests waited and none ran to
  the window: 22 went on at the same millisecond of the simulator's clock they came in at (read as the program's ask
  and its answer taking steps but no time there; not traced further), one after 327 ms and one after 1,996 ms.
- **Not changed:** DST-FINDINGS 247's own asks still wait by looking every pointer turn (`outside::under_current_grants`)
  rather than on this wake: the outside work runs on the node program's tasks, not as a handler, and an ask's end comes
  within a turn or two of the mark, so the wake would save at most that.

## 249. An index counted only its copies toward its next checkpoint, so places piled up past it, and every take-up of the index folded them all

- **Scenario:** `an_index_checkpoints_its_places_too` (`scenarios/lists/checkpoints.rs`): eight settled waits, every
  node restarted five times, after each start one list, so a node takes the index up and its passes run, and every
  wait read once (a read takes it up under a new epoch, so the next pass writes its place with no copy); the commits
  after the latest checkpoint of the index's log as the bucket holds it, all but the last, must write fewer entries
  than a checkpoint would hold now (scenarios/lists/RED.md).
- **Found at:** the staging node, 21 November 2026 (v2-index2, tracing the first list after a restart and the node's
  memory, at ab4b06c4): within 10 s of the pass first taking the index up after a start, temper-serve's RSS went from
  25 MB to 1.54 GB, with no request asked of it, and the first list took 19-47 s. The index's database, copied off the
  node and read: 3,518 commits; the last checkpoint, commit 1939, 9.3 MB, held the 12k copies; after it, 1,579 commits of
  about 60 KB, about 600 places each and no copy, the passes' places from before DST-FINDINGS 242's fix. Not by a DST run:
  no scenario fed an index more places than it holds entries with no move between.
- **Wrong:** the index's own design (its module's "How it starts") is that a checkpoint is written once what was written
  since the last is as much as it would hold, so a start folds at most about twice the index. `IndexView::fold_on`
  counted copies alone toward the next checkpoint, and `checkpoint_due` compared that with the copies alone, so a commit
  of places never brought a checkpoint nearer, and a quiet app's index never wrote another: each take-up of the index
  folded every place since, here about 950,000.
- **Where:** `crates/temper-kernel/src/commit/index.rs`, `IndexView::fold_on` and `IndexView::checkpoint_due`.
- **Fixed:** this push. Places count as copies do, and a checkpoint is due once the entries written since the last,
  copies and places, are as many as it holds, a copy for each record and a place for each actor. An index whose log
  already holds more than that writes a checkpoint with its next commit. `entries_of` reads a commit of the index's log
  as its fold does, for the scenario.
- **Not changed:** a loaded record actor still holds three SQLite connections of 256 KiB page cache each
  (`vendor/temperd/crates/storage/src/db.rs`), about 0.75 MB, until it idles out after 300 s; a first pass over an index
  with no places, a backfill, takes up to the node's cap of actors (7,936 here) at once.

## 250. A list of an app whose index had no files was answered empty at the authorizer, and no node took the index up

- **Scenario:** `a_list_after_reads_lists_what_is_stored` (`scenarios/lists/after_reads.rs`): eight settled waits, every
  node restarted, every wait read once before any list, then a list past that start's first index pass and one period
  must hold all eight (scenarios/lists/RED.md).
- **Found at:** making DST-FINDINGS 249's red real (v2-index2, 21 November 2026): with the reads before the first list,
  no node ever held the index, and every list answered `{"rows":[],"several_actors":true}` with eight waits stored.
  With the list first, the index was taken up and caught up.
- **Wrong:** an authorizer decides what is asked of an actor with no files on no rows, and answers what leaves nothing with no
  claim (`temper_host::intercept::intercept`, `told_on_nothing`; SPEC S-CLUSTER-02's default for a read on an unloaded
  actor). An index list writes nothing, so on an index with no files the authorizer answered it with an empty page. But an
  index is a view of its app's records, caught up from their logs by passes that a node begins only when it takes the
  index up (`temper_host::node_task`, `heard` of the index's epoch). An index with no files has caught up with nothing,
  and its empty page told the caller that an app with records holds none, at every list, for as long as no move fed it.
  The order in the scenario only decides whether the authorizer has read its app's pointer yet: before it has, what is asked
  goes to the actor, which is why a list straight after a start took the index up.
- **Where:** `crates/temper-kernel/src/commit.rs`, `CommitMachine::told_on_nothing`.
- **Fixed:** this push. An app's index is never told on nothing: whatever is asked of it goes to the actor, and its
  take-up begins the pass. S-CLUSTER-02's default speaks of a record's read and a move on an unloaded actor; the index is
  a view (S-READ-04), so no record is made by it and the SPEC is unchanged.
- **Not changed:** why the setup's own moves never fed the index in this scenario (it held no files before the restart
  in every order tried) is not traced; the pass is what catches the index up, and it now begins.

## 252. A node that took an app's index up with no commit of it passed over the app only five minutes later

- **Scenario:** `a_pass_after_a_restart_asks_only_what_moved` (`scenarios/lists/restarts.rs`), its late phase, seeds 1,
  3, 6, 7, 8, 10 and 11 at cc82ae29: one wait more opened and settled, every node stopped at once as the settle is
  answered (so its feed went with its node), started again, single reads of that wait only until each node's first
  pass had listed, then one list that takes the index up. 70 s after that list the list still held the wait at its
  open (position 0, `Waiting`) while its single read was settled at 1 (scenarios/lists/RED.md). Seeds 0, 2, 4 and 5
  passed there: a pass begun at the start listed after the take-up by its timing. Seed 9 fails before the late phase
  ("the run's clock stood still after start 0"), at main too.
- **Found at:** finding 3's pointer change (W-hotpath) and v2-dst-sim's streams patch, whose schedules failed
  `lists_match_single_reads` 6, 15 and 33, `a_list_catches_up_with_no_move_left` 2 and `grants_kept_current_while_asked`
  2 against main. A trace (prints, not committed) found no pass on the index's holder that listed any actor on the
  failing runs, against 4 to 8 on main's; v2-index2 suggested a red where the take-up writes nothing.
- **Wrong:** S-READ-04 has the index caught up from the logs by a node that holds it. A node began an app's passes
  from its board (`OutsideWork::serves`), on every node that serves the app, and again from a commit of the index under
  an epoch they had not begun under (`OutsideWork::heard`). A pass lists nothing where the index is not held, and
  waits `INDEX_PASS_EVERY` (300 s) after. So a node whose passes began while the index was held elsewhere or nowhere,
  and that then took the index up for a list or a read, which commits nothing to it, passed only at the next 300 s: a
  feed lost with its node stayed lost for up to five minutes on the node that held the index.
- **Where:** `temper_host::node_task::OutsideWork`, and what a node's program tells it: serve's run off its handlers
  and the simulator's `outside_work`.
- **Fixed:** `OutsideWork::took_up`: a start of an actor here that ended well says this node holds it under that
  epoch, and for an app's index it begins the app's passes unless they began under that epoch, as an index commit did
  (`heard` now calls it). serve's node tells it each start that ended well from its start hearing (`TakenUp`, which
  wakes the work's next turn); the simulator tells it each `StartEnded` that ended well, before that step's commits.
  Both tell only once the work runs off the handlers, as a commit is told. Green on seeds 0-8, 10 and 11, caught up
  10-22 s after the take-up.
- **Measured:** the sim's outside work takes turns only while the run moves: in the red's first form, which waited
  with nothing in flight, the passes begun at the start had not listed 83 s after it, listed only after the take-up,
  and caught it up (so main passed). The red keeps the run busy with single reads of the wait, which ask no index.
- **Not changed:** a pass still lists nothing where the index is not held and waits `INDEX_PASS_EVERY` after that;
  with this, a take-up begins a pass of its own, so that wait no longer leaves a holder without one. A take-up under the
  epoch the passes began under (the index unloaded and loaded again in one holding) does not begin them again.

## 255. An index kept its whole log, so on staging its database reached the runtime's cap and every feed to it failed

- **Scenario:** `an_index_keeps_no_log_before_its_checkpoint` (`scenarios/lists/trims.rs`): eight settled waits, every
  node restarted five times with a list, a read of every wait and the index's passes after each start, as
  `an_index_checkpoints_its_places_too` drives it; the index's log as the bucket holds it must keep no commit before its
  latest checkpoint, and its entries must be at most twice what that checkpoint holds and the last commit's
  (scenarios/lists/RED.md).
- **Found at:** the fresh-start live check of c02f57aea5 on staging (v2-index2, 22 November 2026). serve.log has
  `node: a handler of ...-a355f8d6390339f1a1f3eedebad6b2350-index failed: database or disk is full` 860 times under
  990735e4 from 00:30Z and 807 times in the first 15 minutes of c02f57aea5. The node's disk had 25 GB free; that index,
  Axia's (app 355f8d63, 199 records), had a database of 256 MiB, temperd's cap on one actor's database
  (`temperd_storage::Config::max_db_bytes`, SQLite's `max_page_count`). Its log held 601 commits and 264.7 MB, its
  largest checkpoint 4.4 MB, about 22 KB a record (637 commits and 266.9 MB on 22 November at 04:15Z, still at the cap).
  With every feed failing, no place was recorded and each pass took up the same actors again; at 04:15Z, 38 of its 199
  rows were behind their records, the earliest by a move of 01:15Z. The node held about 3,200 actor databases open,
  3.45 GB RSS and 100% CPU at +900 s with almost no requests. The bench app's index (app 9b52e913, 12,045 records) is
  not at the cap: at 04:15Z its database was 81.9 MB, its log 3,666 commits and 72.0 MB, its largest checkpoint
  12.9 MB, about 1.1 KB a record. Both indexes keep every checkpoint's files in the bucket (Axia's 688 files,
  4.9 GB). An earlier draft of this entry called Axia's index the bench app's.
- **Wrong:** a take-up of the index folds its log from the latest checkpoint (`IndexView::read`), but nothing takes out
  a commit before it, and each checkpoint writes every copy and every place again. The log grows by a whole index at
  each checkpoint, and since 249 a checkpoint comes once the entries after the last are as many as it holds.
- **Where:** `crates/temper-kernel/src/commit/index.rs`, `run_feed` and `checkpoint_due`.
- **Fixed (22 November 2026, Sesh and Rita's yes on W-SPEC-LOG-10):** every commit of an index takes out, in its own
  transaction, what is left of its log before its latest checkpoint, this commit's if it is one (`run_feed`,
  `taken_out_before`), so a crash keeps both or neither. Every commit, not only a checkpoint, so a log already at the
  cap, as Axia's is, is trimmed by its next commit whatever it is: the commits before the one it follows go first, so
  it has their room. A checkpoint is due once the commits since the last write `INDEX_CHECKPOINT_AFTER` (10, in
  `temper-ir`'s limits with its reason) times what the index holds. S-LOG-10 now says its window holds for every log a
  reader can ask for, and a kernel-run view's log may drop its entries and older snapshots in the store before its
  latest committed checkpoint; S-READ-05 never reads a view's log. The suite's `a_log_has_no_gap` lets an index's log
  start past 0 only at a checkpoint, the one its last commit names, and `every_move_checked_at_its_position` lets a
  held index lose the rows before it, the rows left judged from there: without that it broke on seeds 0-3 of both
  checkpoint scenarios at the fix, "a row moved or vanished once written". temper-sim's
  `a_restore_holds_every_answered_write` broke the same way ("restored at epoch 23 without write commit/0…"): a
  commit's sighting now carries the checkpoint its row names (`kept_from`, read by the simulator's rig), and a write
  before the latest checkpoint an answered commit named is owed no more; the checkpoint's own write still is, which its
  second hand-written case holds, and `ForgetsItsLog`, which names none, still breaks it. A plant that takes the log out
  one row too far (`taken_out_before(from.saturating_add(1).min(position), txn)` for the second take-out in
  `MoveMachine`'s index commit) breaks `an_index_keeps_no_log_before_its_checkpoint` on seeds 0-3 at 3110f0977d, each
  first by `a_log_has_no_gap` ("its log starts at position 1, which is not its latest checkpoint"; box
  bkdzm3kq80nhvi2lsky9j, run by hand). It is not under plants/: S-LOG-10's route is proven, and `a_log_has_no_gap`
  names no promise yet, so 50-ledger can count it against nothing, and its writer wrote the scenario. It is handed to
  v2-dst-claims, which keeps the plant set, to file once that invariant names a promise. The checkpoint scenarios start 24 times, so a
  second checkpoint comes at the new trigger, and hold it to 10 times and 1 + 10 times what the index holds. A log
  already past the cap is staging's case only: no scenario can plant one (below).
- **Changed (9 December 2026, Task a Forum post):** only a checkpoint takes out the log before it. Every
  commit looking read every commit since the latest checkpoint and that checkpoint's whole index, values and all, to
  find nothing: 20.6% of the platform node's CPU at 87b34f4, with each list of the index waiting behind it. The case
  every commit was for, a log already at the cap, is a checkpoint's since 27 November (one is due once the log reaches
  half the cap), and 17 days of every commit trimming left no log of a live index untrimmed.
- **Left:** the store keeps every snapshot file an actor ever wrote, since temperd's storage never deletes an object
  (`vendor/temperd/crates/storage`), and a database never shrinks once its pages are freed, so each snapshot of
  Axia's index stays at its 268 MB high-water mark. Dropping the files before an actor's newest snapshot is a
  storage change of its own.
- **The checkpoint's size:** at the trigger since 249 a checkpoint writes as many entries as were written since the
  last, about 2 rows per move against Rita's target of about 1 (decision 5 of 20 November). A trigger at k times the
  index's entries gives 1 + 1/k rows per move, and a trimmed log holds about (1 + k) checkpoints: at k = 10, 1.1 rows per
  move, and the 256 MiB cap holds a checkpoint of about 24.4 MB (268,435,456 / 11). That is about 48 MB of log for
  Axia's 4.4 MB checkpoint, under the cap until about 1,100 records of its 22 KB, and about 142 MB for the bench
  index's 12.9 MB checkpoint, under the cap until about 22,800 records of its 1.1 KB. Past that size, the answer is
  incremental checkpoints.
- **The log's form changed with it (22 November 2026):** an index's places and checkpoints are typed facts now
  (`Fact::IndexPlace`, `Fact::IndexCheckpoint`), and its copies keep the form they had (`copy_of`; a copy holds an
  app's values, which checks/44-secret-type rightly refuses in a fact, so where its maker may stand is Sesh's). A
  log written before reads as its copies with no place and no checkpoint: the fold leaves out the two old forms alone,
  a kernel record holding only an actor, an epoch and a transaction, or only a position (`written_before_facts`), and
  refuses any other record it does not know. That old form is covered by staging only, not by DST: neither temper-sim
  nor the vendored harness can plant a row or a file in an actor's store, and a change of form made once is not worth
  new harness machinery (focus-temper-v2, a Forum post). The staging proof: readyz holds for 10 minutes after the
  ship, the bench index's first list counts 12,045 and its rows match the list taken before it (index position 3640,
  sha256 dc98be63...), and one checkpoint of the new form follows the first pass. It held on 3d59cf719d (22 November):
  0 of 600 readyz samples failed, with one temper-serve throughout; the first list's 12,045 rows were the same as the
  before-list's by id; and the bench index's commit 3665 is its first new-form checkpoint, right after old-form 3664, so
  an old-form log is read and carried on in place. The bench index was not rebuilt (focus-temper-v2,
  a Forum post).

## 257. The runtime caps an actor's database at 256 MiB, and no reason is written next to the cap

- **Scenario:** none: the cap is a setting, not a behavior a seed reaches; this records it under No Arbitrary
  Blockers, as focus-temper-v2 asked (a Forum post). Seen on staging, where Axia's index reached it (255).
- **Where:** `vendor/temperd/crates/storage/src/lib.rs:55`, `Config::default`'s `max_db_bytes: 256 << 20`, whose only
  words are "A transaction that would grow the database past this fails". `crates/storage/src/db.rs:1065` turns it
  into SQLite's `max_page_count`, so the write that would pass it fails "database or disk is full". temperd's
  `Storage::max_actor_bytes` (`crates/temperd/src/system.rs:159`) sets it per node; temper-serve does not, so the
  vendored default holds on every node. Nothing in `crates/temper-ir/src/limits.rs` names it.
- **What it also sets:** the deadline of every read from the bucket. `request_ms` (`crates/storage/src/core.rs:119`)
  gives a get the time to move a file of `max_db_bytes` at `SLOWEST_BYTES_PER_MS` (4 KiB a millisecond), about 65.5 s
  on top of the base, whatever the file's size, and temperd-postgres's `DEFAULT_LARGEST_FILE` (`crates/postgres/src/
  lib.rs:32`) copies the same 256 MiB for the same reason. A snapshot file (`<txid>.snapshot`) is one put
  (`Operation::put_checked`, `core.rs` `upload`) of the whole database, so the cap is also the largest single object
  an actor uploads.
- **Wrong:** no reason is written for 256 MiB, so nobody can say whether a larger app, or an index such as Axia's, may
  have more, and what that would cost.
- **Inference, not written anywhere:** the constraint behind the cap is likely the restore. A restore reads the newest
  snapshot whole before the actor serves, and every read waits for a file this large, so the cap bounds one restore's
  time and one object's size (R2's single put takes at most 5 GiB). If that is the reason, the limit belongs beside the
  others as a `Limit` with `Reason::Resource` naming it, and the snapshot bytes are a cost of their own: Axia's index
  kept 688 files, 4.9 GB, for 199 records, about 18 times its database (255).
- **Fixed (22 November 2026, W-db-cap):** the cap is `temper_ir::limits::ACTOR_DATABASE`, the same 256 MiB, with its
  reason as `Reason::Resource`: a snapshot is one put of the whole database, a restore reads it before the actor
  serves, and each store read is given time for a file this large. temper-serve hands it to the vendored runtime
  (`NodeSettings::actor_database_bytes`, a VENDORED.md row), which sets `max_db_bytes` from it. The cap counts every
  page of the file, free ones too (SQLite's `max_page_count`), and a database never shrinks: pages a trim frees are
  reused under it. Measured with SQLite 3.53.2 at a 2,560-page cap: a database full at 2,551 pages took, in one
  transaction, a delete of all but its last row and a row 4 times the size, and 30 commits after it, with its page
  count still 2,551.

## 258. A node said nothing of its index's take-ups and passes, so a node at 100% CPU could not say what its passes did

- **Scenario:** `a_node_says_its_index_passes` (`scenarios/lists/passes.rs`): eight settled waits installed with the
  seed's faults held, the faults ended, then every node started again five times with a list, a read of every wait and
  the index's passes after each start, as `an_index_checkpoints_its_places_too` drives it. What the nodes said must
  name a take-up of the index under at least as many epochs as there were starts, and at least one round of its passes,
  each round's counts holding together (behind at most listed, feeds through at most feeds made) (scenarios/lists/RED.md).
- **Found at:** the fresh-start live check of c02f57aea5 on staging (v2-index2, 22 November 2026; 255). The node sat at
  100% CPU at +900 s with almost no requests while every feed to Axia's index failed, and serve.log had no line that
  could say whether its passes were taking the same actors up again and again.
- **Where:** `OutsideWork::heard` (`crates/temper-host/src/node_task.rs`) begins the index's passes again when the index
  commits under a new epoch, and `catch_up` lists, asks the actors behind and feeds the index each round, without a
  word to whoever runs the node. The sim's `DeskIo::say` (`crates/temper-sim/src/node_work.rs`) dropped what a node
  said, so no scenario could read it.
- **Fixed:** `NodeSeam::tell`, which `OnANode` hands to the new `NodeIo::tell`: a typed view (S-OBSERVE-01, S-DOOR-09),
  a what and fields that are names and numbers only, which serve says in the view's own text (`what label=value…`)
  through `say`, one of its declared inputs: serve may not name temper-io's `log` (44-admission-out-of-serve), and
  widening that list is Sesh's. `catch_up` tells, for each round that listed anything, one view,
  `index: a round of its passes`, with `tenant`, `app`, the `epoch` a take-up began the passes under (none for the
  passes a node's start began), `round`, `listed`, `behind` (each one asked for its rows), `feeds` and `through`. A
  take-up is a round 1 under a new epoch, so a second view for it would say nothing the rounds do not (check 81's
  budget, focus-temper-v2, a Forum post). The sim keeps each view's one
  line (`Sim::node_said`). Counting the take-ups and rounds a minute on staging tests the claim behind c02f57aea5's
  100% CPU. No OTLP exporter is wired yet (temper-egress's `TelemetryWriter` has no caller), so the log's view writer
  is where these reach.
- **Not in the view:** the log position. The index's commit answer and the Behind reply carry none, so the view names
  the epoch; a position would need the Behind reply to carry one.
- **Gap, not fixed here:** no check flags a kernel log line written outside the telemetry path, though S-OBSERVE-01
  says no other kernel code writes one. temper-host already writes plain text through `NodeIo::say`: `intercept.rs`
  ("a listing of ... failed") and `outside.rs` (two lines), and serve writes those to its log. They are breaches a
  later change fixes, with a check that fails on a stray line, as S-OBSERVE-01's planted defect asks.

## 282. A status wait on a node that held nothing of its app heard only that node's adoptions, so it ran to its hold's end

- **Scenario:** `a_status_wait_hears_its_apps_adoption` (`scenarios/status/mod.rs`, decision 221, task
  t-v2-dst-liveness): a tenant's person makes an app and deploys its first bundle, and the platform reads its status at
  a node that holds none of its actors and, while that read says it is not adopted through the deploy, waits there on
  its change (`?after=`), as the install path's caller does. Three tries under the seed's faults, each status read held
  to S-CLUSTER-07's ceiling; then, with the faults stopped, tries until one's first read finds the app unadopted, whose
  wait must be answered adopted through the deploy within half of `STATUS_WAIT_HELD`. With no fault the control actor's
  node adopts within one pointer turn, before any read elsewhere can see it unadopted, so each tail try holds that
  node's pointer turns for one ask's wait (`Sim::hold_pointer_turns`), as serve's one pointer thread is held behind
  another app's unanswered ask; the waited marks reach the board through `Sim::put_on_the_board`.
- **Found at:** `a_storm_holds_every_invariant` seed 117 at 0bdfe60c, the quiet phase's 109 s bound: a status wait
  answered only once its 60 s hold ran out, though the status it read had moved within the second.
- **Wrong:** S-WORK-04 holds a status read `?after=` its version until the status changes. A held wait is woken by a
  start or commit on its own node, or by an adoption its own node's pointers make. Only the control actor's node has the
  app on its board as wanted (`run_control`), so only it adopts a deploy at once; a node that holds nothing of the app
  never turns toward its pointer, and a wait held there heard nothing until its hold ended. With the fix built but its
  waited mark not taken by the turn (a scratch edit, never pushed), seeds 0-7 of the scenario fail, each wait answered
  after 63-126 s on the run's clock.
- **Where:** `crates/temper-host/src/pointers.rs` (what turns a node toward an app's pointer),
  `crates/temper-serve/src/bin/temper-serve.rs` and `crates/temper-api/src/shell.rs` (`hold_until`),
  `crates/temper-kernel/src/status.rs` (`reading_of`).
- **Fixed:** this push. A held status wait puts a `waited:<app>` row on its node's board as its hold begins, only once
  the route has checked that its caller may read that app's status (the platform acting in the tenant, or the tenant's
  `MayRead`), so no other caller can cause one (decision 221's (b)). The node's next pointer turn takes the row like
  every other signal row, and asks the app's control actor for its pointer once, as a node that is behind does; nothing
  of the mark outlives that one ask, so the app is served there only as long as an adopted app idles (decision 221's
  (a)). The adoption wakes the wait, as the node's own adoptions did: no poll and no new message kind. A status read
  names, for an app no node in its report holds, the later of the control's pointer (what the control actor's node
  adopted) and this node's own served position, and that is never past what the control actor recorded, since a node
  adopts only a pointer the control actor gave it (decision 221's (c), held by the scenario's ceiling). With the fix,
  seeds 0-15 pass, each wait answered after 2.1-8.5 s; the storm's seed 117 passes.
- **Not changed:** a wait begun before its deploy commits is still woken only by its own node's moves: its mark asked
  once, before the deploy, and the node asks again only when behind. The client's flow is covered: deploy answered,
  then read, then wait. `STATUS_WAIT_HELD` and the quiet phase's 109 s bound are unchanged. A node's timers can be taken
  late by the run's schedule even with no fault on, so its lease can lapse under a tail try (seed 4); a try whose wait
  was asked at another node too, or whose node's life ended under it, is counted as not reached. A first build of the
  scenario failed seed 9's `made_keys_in_the_table` at the run's end, an app made under the faults with no data key
  on the store, while a make told no end was not asked again; the scenario now asks each such make again under its key
  once the faults stop (S-DOOR-03, as in 244), and seed 9 passes. Whether that make was applied and told 503 was not
  traced.

## 261. The pinned-ref scenario judged an unavailable answer as a wrong one, so a seed whose node was still starting failed

- **Scenario:** `a_pinned_ref_names_one_commit` (`scenarios/lists/sources.rs`, U-SOURCE-01, decision 190): refs judged
  before anything is asked of an app (each refused `claimed_hash_differs` or `malformed_source`), a whole ref beside
  its own claim, and the journaled case, whose signed deploy of a ref is read back by its proposal's position.
- **Found at:** seed 180 on a clean tree (v2-dst-claims, for v2-source): "a pinned ref naming a commit's id cut short
  was answered 503, not refused malformed_source: `{"code":"unavailable","failed":"runtime","words":"the runtime could
  not answer"}`". The combo's 60-dst at fa69ec7370 (box c9aafmvxacrhi4uk56n53, 22 November 2026) also showed seed 5 of
  the journaled case told 503 or nothing on all 20 asks.
- **Cause, seed 180:** the front's `temper_api::http::not_ready` (`scenarios/suite/front.rs`, the held request whose
  node's start had not ended, S-CLUSTER-03): its node was starting again after a crash, so `Api::begin`, which refuses
  `malformed_source` in `read_of` before any job, ask or actor, never ran. The API's other runtime-failed answers
  (`failed(code)` of a history, read or write outcome) come after actors a request refused in `read_of` never reaches,
  so no check that needs no runtime runs after one that does: honest unavailability, not a boundary-order bug.
- **Cause, seed 5:** the faults. Each 40-step stretch between asks drew 12 to 57 partitions and 1 to 7 crash-restarts
  with lost nodes, store timeouts and a slow network, and every ask was told 503 or nothing; with the faults ended
  (`Sim::faults_end`, a scratch run), the first ask deployed and the proposal read back admitted with its ref.
- **Wrong:** the scenario, not the kernel. Each refusal case took its first answer under the faults, a 503 included,
  and the journaled case was held to an end under them, where t-v2-dst-liveness (Sesh and Rita, hub chat, 21 November
  2026) judges safety under the faults and liveness after them, within the quiet phase's bound. The journaled case's
  read-back was also refused `not_allowed` on every seed: the waits app permits no `ChangesOfApp(AppReadProposals)`,
  which a served version's policy alone grants (27cc54d17d).
- **Fixed:** this push. Every case asks until an answer ends it, neither a 503 nor a proposal still under way: `ASKS`
  times under the faults, then `ASKS` times more once the run is quiet, and a run whose fronts end none of those fails
  as not live. The first answer that ends a request is judged at once, faults or not. The journaled case's version adds
  its person's `AppReadProposals` (`apps::edited`). At 38449b64c0 seeds 0-5 and 180 pass.
- **Plant:** `plants/U-SOURCE-01/a-pinned-ref-proposal-is-never-served.patch`: a proposal naming a whole pinned ref is
  answered 503 every time. Seeds 0, 1 and 4 fail at 38449b64c0, the whole ref told no end at any front under the faults
  and once quiet.

## 269. S-COMMIT-01's clock plant went uncaught, because the commits storm seldom places the race it needs and the clock-back schedule places it on no seed

- **Plant:** `plants/S-COMMIT-01/a-commit-is-stamped-with-its-holders-clock-alone.patch` stamps every commit with its
  holder's clock alone, not the later of that clock and the actor's last commit time. It breaks
  `commit_time_moves_only_forward` (`scenarios/suite/inv_commit.rs`) only when a later commit of a record runs on a
  holder whose clock reads behind that record's last commit time: a clock stepped back, or a takeover by a node that
  is behind.
- **Found at:** v2-hotpath's plant runs (Forum a Forum post, 22 November 2026). At main 0bd69c0a28 the plant
  was "missed by commits_and_logs_hold_through_a_storm: on the clean tree's seeds 0, 3, 4 and 5", passing on each with
  the plant in (box hkf5zbll6sh2irfeo1qyo). At b80775fe4c, in `plant all`, it was missed on clean seeds 0-3.
- **Cause: reach.** The plant's check has been the commits storm since 5c63b80382. That storm places the race on few
  seeds: `checks/storm-reach/floors.txt` holds it to "a new holder's clock stepped back, placed 9 of 64" (decision 208).
  The plant tool judges a storm plant on the first `checks/plant-clean-seeds` (4) of `checks/dst-seeds`' seeds that pass
  clean. At 9 in 64, four seeds more often than not include none that places the race, so the plant passes on all four.
  The judge is real; it is not reached on the seeds the plant is judged on.
- **Not the way back:** pointing the plant at `a_commit_after_its_new_holders_clock_steps_back`
  (`scenarios/suite/schedules.rs`), the schedule that places the race by design, does not work at main. At 0bd69c0a28
  (box d8v8jxv5izz429yky2js0, v2-dst-claims), seeds 0-7 all end "in 12 tries, none placed its race ... nothing tested"
  (c-clock-11's start told None, its bump after the takeover told None, or no node serving its start beside another),
  as scenarios/suite/RED.md records at 3c86d2ed29. A scenario red on the clean tree cannot judge a plant.
- **Fix, owned by v2-dst-suite (suite storm, suite-commit-log; focus a Forum post):** the commits storm places the
  clock-back race as a scheduled step, as decision 208's other races are, so every seed the plant tool takes reaches it.
  No floor is lowered. Until it lands, the plant form this entry lands with (f843e91a0c, focus-temper-v2
  a Forum post) lets the plant name seeds that reach its case, judged beside the clean seeds, once a reach run at
  main says which seeds place the race. The clock-back schedule placing nothing is its own red, with v2-dst-seams' lines
  in scenarios/suite/RED.md.

## 277. A deploy retried under its own key was answered as another request's deploy, so it never heard its proposal

- **Scenario:** `a_pinned_ref_names_one_commit` (`scenarios/lists/sources.rs`, U-SOURCE-01, decision 190), its journaled
  case: a signed deploy of a whole pinned ref, read back by its proposal's position.
- **Found at:** main 77e1f89be6, on 27 of 200 seeds (17 23 26 37 42 65 82 85 87 91 96 115 120 121 124 128 131 138 141
  143 148 168 169 170 185 190 192; v2-dst-claims, box b5mi6ab88wbq5hjm4mgba): "a whole pinned ref's deploy was not told
  its proposal and its ref", the answer done at position 3 with no `proposal` and no `source`.
- **Cause:** `Api::heard_pointer_of_proposal` (temper-api) answers a request whose bundle the pointer already names
  straight from the deploy's answer, with no proposal: decision 190's answer to a bundle another request deployed. A
  request's own retry got that answer too. Under the faults an earlier try under the same key proposed, admitted and
  deployed, and its answer was lost; the next try, from `asked`'s asks (seed 17: eight 503s, then the answer) or inside
  one ask from the front's own tries under the same key (seed 23, `begin_tries`), found the pointer at its own bundle.
  A probe printing each ask's answer (box 91cmsnhb7o23fykqiq54i) saw both. Seeds 0-5 and 180, the gate's, all pass.
- **Wrong:** the API. A retry under the same key must hear the first try's answer, so a client whose answer was lost
  could never read its proposal back.
- **Fixed:** the control actor's `ControlRequest::ProposedUnder`, a read that journals nothing: the latest proposal this
  principal journaled under one of the request's own keys, its first proposal's and one for each it made again after an
  admission ended unknown (attempts 0 to `PROPOSALS_OF_ONE_REQUEST`, which the decoder bounds). The API asks it when the
  pointer names the bundle: a proposal found is the retry's own; `NoSuchProposal` keeps decision 190's answer; anything
  else is unavailable. The journaled case now asks its deploy again under its key (the same proposal and ref), has a
  second person send it under the first's key (no proposal), and proposes the deployed bundle under another key (no
  proposal), so each path runs on every seed. A first cut asked attempts 0 to 3 only; seed 92 at b0af0ab4c8 showed a
  proposal made under attempt 4.
- **Plants:** `plants/U-SOURCE-01/a-retry-hears-no-proposal.patch` (the API answers a retry as another's deploy),
  `a-proposal-lookup-ignores-the-key.patch` and `a-proposal-lookup-ignores-the-principal.patch` (the lookup by the
  principal alone, or by the keys alone).
- **Gate:** box tqaknn8n43oe2ky3sv2u3, all 200 seeds of `checks/dst-seeds`: main 77e1f89be6 red on the 27 above; the
  fix at 77cb9bf23d green on all 200; each plant red on all of seeds 0-19 (the retry plant at b0af0ab4c8 on seed 17 by
  the first deploy's own line, its faults losing the answer as at main, and by its own line on the other 19).

## 279. A V1 record brought in through its import action lost the times V1 kept of it

- **Scenario:** `a_v1_record_comes_in_once_with_its_own_times` (`scenarios/migrate/imports.rs`, S-EVOLVE-05, S-COMMIT-03),
  v2-migrator's import part adopted whole: twelve cards brought in through the cards' import action with the first move,
  entry and last move times V1 kept, cut off by a node restart, five imports whose times V1 could not have kept, the
  run resumed, then, with the run quiet, one more open card entered Open long ago, and the run a third time.
- **Found at:** the red 47a89e40d5 on main 1d18b3197f, on all of seeds 0-19 (box n7smg79ciws3pk1wn4x7o):
  `commit_time_moves_only_forward` (S-COMMIT-01) broke at the first import, its record stamped `created` and `updated`
  at the commit's time where its ask carried first move 1000 and last move 5000.
- **Cause:** the step stamped an import as any first move, at its commit's "now" (`blank_record` and `Writes.now` in
  `temper-step` `transition`), and a timer on the record's status counted from that "now" too, so an overdue V1 card
  became due a whole wait after it came in. Nothing refused an import whose times no V1 record has (an entry before
  its first move, a last move after the move bringing it in).
- **Wrong:** the step, and the kernel's boundary. SPEC's import default lets an import action alone set a record's
  first and last move times, and its commit arms the timers its state declares as V1 would have them due.
- **Fixed:** the step asks an import's three times of what it runs over (`Asked::Imported`, each side answering from
  the import's inputs, so temper-check's model of the move follows): the record is created at `first_at`, written at
  `last_at` (its `updated` and every write's stamp), and a status's timer counts from `entered_at`. Before the step,
  `move_of` refuses an import whose `first_at`, `entered_at`, `last_at` and the move's own time are not in that order,
  as `bad_input` naming the time (`InputRefusalReason::OutOfOrder`, `out_of_order`).
- **Scenario fix on the way:** under the faults an ask could be told `not_ready` on all twenty tries (seeds 0-12 of 200
  at 43d5120e22), and an overdue card's late was held back by a node down (seed 4: 140 s after it came in), which a
  timer counted from now also gives. Both are liveness, so, as t-v2-dst-liveness asks, an ask goes on once the run is
  quiet, and the card whose late is judged comes in with the run quiet: due at once, it must go late within half its
  timer, where a timer counted from now takes the whole of it.
- **Plants (caught by hand; the tool's verdict waits on the authz_holds class):** on branch
  `v2-host/imported-times-plants`, not on main, since `temper-v2 plant` answers error for each until the scenario
  passes all 200 seeds: `plants/S-EVOLVE-05/`: `an-import-is-created-now`, `an-import-is-written-now`,
  `an-imports-timer-counts-from-now` (each time dropped back to now), and `an-entry-before-the-first-move-comes-in`,
  `an-entry-after-the-last-move-comes-in`, `an-import-after-now-comes-in` (each link of the refusal removed).
- **Gate:** box n7smg79ciws3pk1wn4x7o: the head green on 198 of 200 seeds; seeds 76 and 110 red by `authz_holds` at the
  run's end (a log a disk I/O error left unread), the class scenarios/suite/RED.md holds for Sesh, so they are RED.md
  lines here. Each plant applied by hand red on all of seeds 0-19 at 62c9e754cc: the timer plant by its own line, the
  two entry plants by theirs on 17 and by `commit_time_moves_only_forward` on 3, the other three by that invariant. The
  plant tool answers error for each, as a scenario outside the suite's storms must pass all 200 seeds without the plant
  first, so they land once Sesh's authz_holds ruling lets it. 60-dst at the head: no red that main's lacks.

## 280. A wake retried after a failed run comes a scan late, so an unloaded timer can be about two scans late against B-10's one

- **Seen at:** fires seed 156 at b31ecaf413 (`a_retired_app_fires_and_calls_nothing`, trace c8d261e938cd0e33, v2-files'
  box-only trace 77d0c83a12, box h3b2yurhmfuh6dtuarpjh, 23 November 2026), and reproduced directly on `arni/main`
  (`f4f52ac3b0`) in `a_failed_first_wake_fires_within_one_scan` (`scenarios/timers/mod.rs`, seeds 0, 1 and 2 at red
  commit `692cf86fc9`), `vendor/temperd/crates/timers/tests/core.rs`
  (`a_failed_first_wake_retries_on_the_next_scan_even_when_that_listing_answers_faster`) and
  `vendor/temperd/crates/dst/tests/wakes.rs` (`a_failed_first_wake_fires_within_one_scan_even_when_its_listing_was_slow`).
- **Mechanism:** `vendor/temperd/crates/timers/src/lib.rs:44,48,49` sets `scan_ms: 60_000`, `rewake_ms: 60_000`,
  `rewake_cap_ms: 600_000`. `Timers::start_listing` (`vendor/temperd/crates/timers/src/core.rs:727`) sets
  `self.scan.next_at = now.mono_ms.saturating_add(self.config.scan_ms)` (`t0 + 60_000`) when the `List` request is sent.
  `Timers::listed` (`core.rs:797-804`) sets `Rewake { at: now.mono_ms.saturating_add(wait), wait }` (`t0 + L1 + 60_000`)
  when the `Listed` reply is handled after listing latency `L1`. The next scan starts at `t0 + 60_000` and answers at
  `t0 + 60_000 + L2`. Whenever `L2 < L1` (by even 1 ms; 350 ms in seed 156: mono 82289 vs 81939), `r.at > now.mono_ms`
  (`core.rs:777`) holds and `listed` hits `Probe::WakeBackedOff`, skipping the entry until scan 3 (`~2 * WAKE_SCAN_EVERY`
  late against B-10's one scan). The same drift applied to doubled retries (`Some(r)`, `core.rs:784`).
- **Fixed (W-temperd-direct, `t-v2-temperd-timer-280`):** `Scan::started_at` records `now.mono_ms` in `start_listing`,
  and `listed` measures `Rewake::at` from `rewake_from = if now.mono_ms < self.scan.next_at { self.scan.started_at } else
  { now.mono_ms }` for both first wakes and retries. A failed first wake now retries on the next scan within one
  `WAKE_SCAN_EVERY`, repeated failures still double up to `rewake_cap_ms` (600 s), and a slow listing past `scan.next_at`
  still backs off from `now.mono_ms` so it cannot busy-loop.
- **Plant:** `plants/S-WORK-03/a-failed-first-wake-retries-a-scan-late.patch` restores `now.mono_ms.saturating_add(wait)`
  in `Timers::listed` and is caught by `a_failed_first_wake_fires_within_one_scan`.

## 284. Admission refused every app with an upload move, since its explorer handed no move stored bytes

- **Scenario:** `a_file_reads_back_as_it_went_in` (`scenarios/files/upload.rs`, S-READ-08, task t-v2-value-splice): the
  filer (`scenarios/suite/apps/filer.qnt`), whose two record types are each made by one move that takes a file's stored
  bytes (`KeyStoredBytes`), installed through the front.
- **Found at:** the scenario's red at fcb726c784 on main f4f52ac3b0, all of seeds 0-15 on box W1: admission refused the
  filer, "action attach has no enabling state within the explorer's bounds, and no witness was given ... 1 states, 2
  moves tried, 0 generated", so the run never reached its uploads.
- **Wrong:** admission. The explorer gives each move it tries the server values a request's kernel would, and its
  `server_values` gave no stored bytes, which only an upload route's kernel has. A key a move takes from them
  (`ServerSource::StoredBytes`) then had no value (`InputRefusalReason::NoServerValue`), so no such move was ever
  enabled and the vacuity check refused the bundle. No app with a file could be admitted at all.
- **Fixed:** the explorer hands every move it tries the stored bytes of an empty file, as an upload route's kernel hands
  what it stored; a move that takes none never reads them. At the fix (box W2, its explorer as at the commit that adds
  this entry), check 85's refresh journals the filer admitted, and every one of seeds 0-15 goes on to its uploads, which
  the next unit serves.

## 290. A handler that spilled into a log SQLite reset, then rolled back, read as damage on a disk no fault changed

- **Seen at:** temperd's `storms_keep_the_audit_clean_and_reach_every_protocol_path` (`vendor/temperd/crates/dst/tests/storm.rs:67`),
  seed 115, red at main since the vendored tests built again (aee7569a7e; scenarios/hotpath/RED.md, eb29459a0d), and as
  `temperd-dst storm 115 1000` and `temperd-dst soak 400 1000` at 12a8dc9f50: "this database read back what this process
  never wrote to it: the log reads as 0 committed frames, and SQLite wrote 4".
- **Mechanism:** account/42's writer committed with 4 frames in the log, and the capturer copied and checkpointed all 4.
  A handler then wrote enough to spill 76 frames past the 256 KiB cache. SQLite took that as its chance to reset the log
  (new salts), and the handler rolled back, so no commit called the WAL hook: the writer still held 4, while the log now
  held 76 frames, none of them committed. The next `acquire` held the read to the writer's 4 and found damage. The
  database file held every commit (they were all checkpointed before the reset), so nothing was read back that the
  process never wrote. `Capturer::held_to` (decision 216) named the case in its doc comment and let it cost a restore,
  but the storm judges damage on a disk no fault changed as a bug.
- **Fixed (W-temperd-direct, `t-v2-main-green`):** a rollback of a handler that wrote marks the writer's count as one SQLite
  may have reset (`Writer::log_may_be_reset`, cleared by the next commit the hook counts). `held_to` then also takes a log
  that has no committed frame and began after the one before it was copied whole (`Capturer::began_copied`, set as
  `note_log` sees new salts). SQLite resets only once every frame is checkpointed, and the capturer lets only frames it
  copied be checkpointed, so any other count still reads as damage. `temperd-dst soak 400 1000`: base fails at seed
  115; with the fix all 400 pass, every one of the 23 `REACHED` paths is reached, and the probes never taken are exactly
  `NEVER_TAKEN`'s 17.

## 291. A keyed write whose handler failed on the store was told failed, though an earlier try under its key had committed

- **Scenario:** `commits_and_logs_hold_through_a_storm` (`scenarios/suite`, S-COMMIT-02), the storm's audit of what the
  client heard against the bucket.
- **Found at:** P1(d) b049ccea23 (finding 286), seed 2 alone of seeds 0-15, transition 19507 (box 38cawlq3ried8fss1ndre;
  proof 45265053543): Wait-r0's storm-25 was told `Failed { code: Store }` on call 323, but call 250 had already
  committed its row; the asks under its key were 250, 292, 301 and 323. Main bc22253f47 passed all 16 seeds.
- **Trace:** (box p1h, `--steps` and `--faults` at P1(d)) call 250 committed on node 2. The retries 292, 301 and 323
  went to node 1, which, having confirmed a commit of the actor, listed none of its files (P1(d)). `FailReads(1)` at
  steps 8374-8376 met 323's handler as it loaded the actor, so the call ended `HandlerFailed`.
- **Cause:** `outcome_of_write` (temper-kernel `outcome.rs`) told `HandlerFailed` as `Failed { code: Store }` whether or
  not the write was keyed. A failed handler left the actor as it was, so this call committed nothing, but an earlier try
  under the same key may have: the case DST-FINDINGS 185 settled for a keyed call that never ran or ran before its key.
  The arm is on main too; P1(d) only made it likelier, since a fault that once met the listing first, and ended as a
  call that never ran, now meets the handler.
- **Wrong:** the kernel. S-COMMIT-02 tells a write failed only when nothing of its move was committed.
- **Fixed:** a keyed call whose handler failed is told `Unknown`, as a keyed one that never ran is; an unkeyed one is
  still told `Failed { code: Store }`. The `write_is_told` spec block says the same.
- **Plant:** `plants/S-COMMIT-02/handler-failed-under-a-committed-key-told-failed.patch` removes the keyed arm. The
  audit catches it on `commits_and_logs_hold_through_a_storm` seed 2 (box p1k), which passes without it; under
  `a_storm_holds_every_invariant` it is caught on none of the 200 seeds of `checks/dst-seeds` (boxes p1t and p1u). So
  the audit declares S-COMMIT-02 on the commits storm too (scenarios/suite/audit.rs, owner suite-commit-log, Rita's yes
  in hub chat, 24 Nov 2026 04:35Z), and the plant counts there.

## 281. A start that failed on its app's bundle claimed, restored and wrote two snapshots on every ask

- **Scenario:** `a_failed_start_costs_nothing_per_ask` (`scenarios/suite/failed_starts.rs`, S-TENANT-05): the
  storm's written-schedule run, its suite's apps installed before the seed's faults. Under the faults the first
  tenant's person makes an app at a node's front; once the tenant's log said it made it and its data key is on the
  store, every node up is restarted holding bytes for the app that read as no bundle, as a node reading a newer IR holds
  an app admitted under an older one. The person then proposes a bundle to its control actor through each node's front
  in turn, a lease apart. No ask, nor a lease after the last, may claim the actor; an ask the authorizer answered ends in the
  authorizer's typed view of the app.
- **Found at:** the staging node, 23 November, on an app admitted under IR 17 on a node reading IR 18: 120 asks that
  could only be refused wrote 240 snapshots, 423 MB, and its actors' epochs went from e9 and e10 to e70. Axia's vault
  showed 1,292 failed starts, about 437 snapshots per record; Scan-weekly 508 keys and 78 MB (some of Scan-weekly's
  may be the timer scanner's wakes, which this fix does not reach).
- **Cause:** nothing remembered the failure and nothing before the actor knew it. Each ask went to the actor, whose
  start claims an epoch, restores and writes its first snapshot, then fails in its hook; its close forces a second. An
  actor with no files went to the authorizer's start path anyway: a control actor hands a proposal on (`needs_authorization`).
- **Wrong:** the node. A start that fails on what the node holds fails whatever it is asked, so each ask's claim and
  snapshots are cost with no use, and each claim takes the actor's epoch up for nothing.
- **Fixed:** the request handler answers it (`Intercept::FailsAtItsStart`), from memory alone, files or none:
  `served::fails_at_its_start` is true when the node's held bundle of the app reads as no bundle and the actor would
  serve under it, that is the control actor, an app whose pointer the node does not follow, or a pointer row naming that
  held bundle. With no pointer row the ask goes on to the actor, as a pointer naming another bundle does, since that
  bundle may read. Wasm modules the node refused at its build load as `HeldBundle::modules_refused`, which reads as no
  bundle, so they are covered. A first cut answered only an actor with files; the control actor's first proposal still
  claimed it.
- **Not fixed here, the same class:** a pointer naming a bundle the node won't load (`RecoveryFailed`), a stored bundle
  that decodes as no bundle after a deploy, `CorruptRecord`, grants never adopted, and the timer scanner's wakes. These
  go to the general fix, a close that writes no snapshot when nothing committed since its restore (vendored storage
  `node.rs`), for Arun (`build/run/for-arun.md` row 26). Serving the app again on the same node needs a new node life:
  `ServedMachine::serves` marks the bundle unreadable for the control actor too, and `recovered` refuses before the
  control branch, so no deploy reaches it there (W-ir17-upgrade-red's needs-sesh entry).
- **Plants:** `plants/S-TENANT-05/a-first-ask-of-a-failing-start-is-claimed.patch` (the authorizer answers only an actor with
  files, as the first cut did).
- **Gate:** box p1r (yhszd2esoh58cl1m45jku): the red at cfeb92d18e fails on all of seeds 0-7 by its claim line (seed 0:
  after ask 3 of 200, epoch 1 and 1 snapshot), none on "nothing tested"; the fix, with the plant file and this entry
  beside it, passes all of seeds 0-31; the plant fails on all of seeds 0-7 by the same line. `ASKS` is 200, since at 40
  seed 10's faults kept every proposal from an authorizer (each ask ended as a fault did: the connection broke, the node
  stopped, the caller's node died), so the run said "nothing tested" there.

## 292. The hook verifier named an undeclared route by its path under the app, not by the request's own path

- **Scenario:** `a_cluster_upgraded_from_the_release_before_serves_its_apps` (S-EVOLVE-04), seeds 0 to 2, at the merge
  of main into the hook verifier (bc3b74924b, verdicts refreshed at 2f0020a0dd): the unsigned delivery to the IR 17 hooked
  app's `/hooks/bumped` was answered 404 `{"code":"undeclared_route","names":"POST /bumped"}` where IR 17 answered 404
  `undeclared_route` naming `POST /tenants/<t>/apps/<a>/hooks/bumped`.
- **Cause:** the authorizer answered a path its app's bundle declares no route at with the route path it looked for, under
  the app's `hooks/`, while the shell names an undeclared route by the method and the request's own path. A route read
  from IR 17 is read as dropped, so the upgraded cluster's authorizer had no route there and said so in words of its own.
- **Wrong:** the authorizer. An undeclared route is one answer wherever it is decided, so a caller learns nothing from it of
  whether the hook verifier or the shell turned it away, and a cluster upgraded in place answers as the release before.
- **Fixed:** the delivery keeps the request's path (`Hooking::asked`), which the authorizer's undeclared-route answer names.
- **Gate:** box ncypu0mus44ip21lk0w4g, the red above on seeds 0, 1 and 2; the fix's seeds in the hooks-ring-5 gate.

## 293. A caller's Idempotency-Key could collide with a hook's reserved key

- **Scenario:** `a_delivery_moves_once_per_event` (S-DOOR-05, S-COMMIT-03), seeds 0 to 15 at 25859c541e (scenarios/hooks/RED.md): a verified delivery was answered 409 `key_conflict`, not recorded or replayed.
- **Cause:** a caller's Idempotency-Key could collide with a key the hook verifier reserves for a hook's move.
- **Wrong:** the API. A key the authorizer reserves belongs to the hook's move, never to a caller's request.
- **Fixed:** `key_of` refuses a caller's key under the authorizer's prefix (`HOOK_KEYS`), `400 reserved_idempotency_key`; the authorizer's own key is not read from a request, so it is not refused.
- **Gate:** box 6i26pvwahg9a1r297t1it, the red above; the fix's seeds in the hooks-ring-6 gate.

## 294. The hook verifier's ignored answer was not JSON

- **Scenario:** `a_delivery_no_move_takes_is_ignored` (S-DOOR-05), seeds 0 to 15 at 25859c541e (scenarios/hooks/RED.md): a delivery of an event no move takes was answered 200 `{"outcome":ignored,"route":opened}`.
- **Cause:** the authorizer wrote the answer's two values into the object raw, where every other answer quotes a text value (`quoted`).
- **Wrong:** the authorizer. A provider reads the outcome of what it delivered, and that answer could not be parsed.
- **Fixed:** both values are quoted.
- **Gate:** box 6i26pvwahg9a1r297t1it, the red above; the fix's seeds in the hooks-ring-6 gate.

## 295. A node ran an evolved app's module calls on the work of the version it first took the app up under

- **Scenario:** `an_evolved_apps_module_answers_on_a_running_node` (S-EVOLVE-10), seed 5 at d7d0a3f0cb (scenarios/lists/RED.md), seed 7 too: an app deployed as held-first's counter, with 16 counters started under it, then evolved to the pager with its calling module; every page ended `Failed`, where the module's answer moves it to `Answered`.
- **Cause:** `OutsideWork::heard` pushed an app's outside work only while the node had none for it, loading the authorizers and modules of the bundle it found then. A node that took the app up under the first version kept that work for its life, so the second version's module calls found no module loaded (`CouldNotCall`). Production: a production node, 27 November 2026, every module call of TemperPaw after its evolves.
- **Wrong:** the host. A move runs under the bundle its app serves, and so do the module calls it asks.
- **Fixed:** each node's outside work follows the bundle its board's adopted Pointer row names (`OutsideWork::pointed`, `follow_the_pointer`), loading that bundle's integrations and modules before an actor's commit is heard; a bundle a deploy refused is never pointed at, so it never runs. Plant `plants/S-EVOLVE-10/outside-work-keeps-the-first-bundle.patch`.
- **Gate:** the red above; the fix green on seeds 0 to 15 (warm-pool trial on the same code, evolve-green-try a98da5e664).
- **By construction (focus, Forum a Forum post, accepted):** a refused deploy's bundle and a bundle whose module files are not readable yet have no red of their own, since the first needs a deploy race and the second a fault in the simulator's artefact reads. Neither has a path to running. The board's adopted Pointer row is the only way outside work picks a bundle: `OutsideWork::pointed` sets `serving` from `served_on_board` alone (`crates/temper-host/src/node_task.rs:1020`), `follow_the_pointer` takes its bundle from `serving` and returns with none (`node_task.rs:1108`), and `Finding::loads` is the one caller of `NodeSeam::found_bundle` (`node_task.rs:977`); a Pointer row is written only by a deploy the control actor journaled (`ControlReply::Pointer`, `crates/temper-host/src/status.rs:57`), never by one it refused. A bundle whose artefact was not read is `Loads::Unread` (`found_app`'s `unread`, `crates/temper-host/src/modules.rs:431`), which leaves the work over no authorizers with no bundle recorded (`node_task.rs:1121`), so the next commit heard loads it again rather than refusing it for the node's life.

## 296. A new record on a node that adopted its app's pointer before a later deploy went under the earlier one

- **Scenario:** `an_evolved_apps_module_answers_on_a_running_node` (S-EVOLVE-10) seed 35 at 7e7f9530b3, with 295's fix: page 4 refused 404 `undeclared_action` naming `ask` after the app's status said it was adopted through pager-over-held. Placed on every seed by `a_new_record_goes_under_the_deploy_its_node_has_not_read` (S-EVOLVE-03).
- **Traced** (replay at 43f810e56f, a scratch print): node 1, the control actor's, adopted pager-over-held at position 6; node 2 held counters only and kept held-first at 3 to the run's end; the status that read 6 named node 1 alone; page 4's first try met node 1 unable to answer (`NeverRan(NoConnection)`), its next went to node 2, which took the new actor up and ran its first move under held-first (`RefusedFor::UndeclaredAction`).
- **Cause:** a start waited for its node to adopt a later deploy only when its log was written under one (`can_serve`, finding 170). A log nothing is written to has none, so it served under whatever its node last adopted; and nothing makes a node read the pointer again, as a deploy commits only the app's control actor (pointers.rs: beyond one node, S-CLUSTER-01).
- **Wrong:** the front, which read the deploy before the move and sent none, and the holder's run and door, which had none to hold the move to. S-EVOLVE-03: a holder serves only under the deploy the control actor names or a later one.
- **Fixed:** a route's write carries the position of its app's control log its front read the pointer at (`Conditional::under`, temper-api `move_under`), a read the front makes before every move (`AppToMove`, then `PointerOfMove`), and so does every other ask a front builds of a move after reading the pointer: an upload's decide step and an authorize's (`AskedMove::under`), a hook's move (`Checking::under`), and the commit a claimed move asks once it holds its claims (`GrantedMove::under`); a repeat-only ask reads only its key and is built under none. A holder that serves an older deploy runs nothing of it: its door hands it on (`ServedMachine::told_on_nothing`), and its run stops it before its key and writes the position in its node's `NodeRow::Wants`, which the node's pointer turn reads as behind and asks the control actor of (`ServedMachine::behind`, `handle_on_node`), so the caller's ask again finds it read. A machine that follows no pointer, and a control actor's own requests, are behind nothing. An upload's ask held back so ends with no answer, which its front reads as unavailable, so its caller asks again. An authorize's is not a write, so its stop has no typed answer (`MoveMachine::before_its_key`): its ask ends with no reply, so its front answers 503 unavailable (S-READ-02; a 200 with `"unknown": true` before t-v2-authorize-200-with-nothing-decided), never a refusal and never one under the older deploy, and the caller's next authorize finds the pointer read. No case asks an upload, an authorize, a hook's move or a claimed move through a node left behind, and no plant zeroes their `under`: only a new record's route write is held to it (Opus re-check 9bd764d1). Nothing waits at the holder, so a node that can't reach the control actor holds no run for it, and the front's own read of the pointer fails first there: the request is told to ask again, after an ask's whole wait (finding 298). Serve's start hook asks to be woken before it looks, as the node's turns take rows off on their own thread. It adds no barrier and no deploy broadcast, so it decides nothing of S-CLUSTER-01. The status's `adopted_through` is said at the field to be of the answering node's report alone. Plants `plants/S-EVOLVE-03/a-new-record-serves-under-its-nodes-old-pointer.patch` (the run's stop) and `a-door-answers-a-write-under-its-nodes-old-pointer.patch` (the authenticator's).
- **Cost:** no ask more: the front read the pointer before every move already, and the position rides in the ask it sends (eight bytes). A holder reads the head of a write's form once more per request. A write built under a deploy its holder has not read costs its caller one more try, and, through an integration, a claim of the record's actor on that holder, which takes it up only to say so (the authorizer can't tell its node to read).
- **Wire:** `Conditional` ('c'), `AskedMove` ('a') and `GrantedMove` ('g') each gained `under` with no reader for the form before it. Each is asked and never journaled, stored or put in a delivery: `Conditional` and `GrantedMove` are encoded only by `ClaimedMove::ask_actor` and `ask_holder` (`crates/temper-kernel/src/claims.rs`), a front's write task that dies with its node, and `AskedMove` only by the front itself (temper-api `move_under`, `decide_upload`, `authorize_next`); the shell asks each through temperd's `Node::ask`, which holds an ask in memory (`send_with_budget`; nothing in `vendor/temperd/crates/messaging` writes it to storage); a delivery carries a `MoveRequest` and its sender's `control_position` (`crates/temper-kernel/src/commit/delivery.rs`), never one of these; and a commit keeps a move's key and trace context, not its form. Every V2 deployment runs one node per sandbox and restarts as a whole, so no node on an older kernel hears the new form (focus-temper-v2, 27 November); the decoder says so.

## 297. A record with a log on a node that adopted its app's pointer before a later deploy goes on under the earlier one

- **Scenario:** 296's trace: node 2's counters 4 and 11, started under held-first, stay under held-first after pager-over-held is adopted at the control actor's node, as nothing asks node 2 to read the pointer again; a move of theirs there is decided under held-first.
- **Cause:** a node reads its app's pointer at its first start of the app, when a log was written under a later deploy than it holds (finding 170), when a status wait is held on it (decision 221), and since 296 when a caller's write was built under a later deploy than it serves. A move no caller asks (a timer's, a message's, the kernel's own) and a read carry no deploy, and a deploy commits only the control actor.
- **Not fixed:** this is the barrier beyond one node, S-CLUSTER-01, which waits on Sesh's answer (focus-temper-v2, Forum a Forum post: (C), Sesh's). 296 fits under any answer: it only stops a caller's write going under a deploy older than the one its front read.

## 298. A request that needs a control actor its node can't reach is told to ask again only after an ask's whole wait

- **Scenario:** `a_new_record_goes_under_the_deploy_its_node_has_not_read`'s cut case, at 99c90ba37f (an authorizer's read of the pointer given up at 27.5 s, since dropped for 296's fix): on seeds 0 to 15 the page through the node cut off from the control actor's was told to ask again after 61.1 to 62.7 s. A probe that gave up the authorizer's grants ask too (scratch d5a14c0c60) still took 61.3 to 62.4 s, and the shell's asks it listed ended on one: the front's own read of the app's pointer (`AppToMove`, then `PointerOfMove`), not answered.
- **Cause:** every ask a node sends waits `ASK_WITHIN_MS` (60 s) and `HEAR_ITS_END_MS` (5 s) more for its end (`vendor/temperd/crates/messaging/src/retry.rs`, `Node::ask`), and a request that needs a control actor asks it before anything else. A caller's tries last as long as one ask does (`crates/temper-scenarios/src/client.rs`), so a node that can't reach the control actor leaves its caller no try after the first.
- **Not fixed:** the bound is the vendored runtime's, which changes only by a decision (169). Recorded at focus's word (27 November); the cut case holds the answer retryable, never final, and sets no time on it.

## 299. An index's checkpoint counted entries while the cap on its database counts bytes

- **Scenario:** `an_index_checkpoints_by_bytes_too` (S-READ-09), seeds 0 to 2 at 66dce5445b (scenarios/lists/RED.md): after 24 jots of about 16 KiB, the 24 commits after the index's checkpoint at 0 held 400,358 bytes against a 17,264-byte checkpoint, past the 172,640 its next checkpoint is due at by bytes.
- **Cause:** `IndexView::checkpoint_due` counted entries only, against `INDEX_CHECKPOINT_AFTER` times what the index holds, and an index's commits are copies of whole records, so the records that move most and are largest filled the log before ten times the entries were written. On Rita's node (a production node, 27 November) three indexes reached `ACTOR_DATABASE`, 256 MiB: ae184af6's 13.4 MB checkpoint was followed by 240 MB in 1 h 39 min, 810 of its commits copies of one World record of 120-300 KiB, and every feed to them failed "database or disk is full" with the disk 39% used.
- **Wrong:** the kernel. A limit counted in one unit guarded a resource counted in another.
- **Fixed:** one rule for an actor's checkpoint, `log::checkpoint_due`, which the index keeps now and record actors keep from the next head (300): due when none is written, when the commits since hold `INDEX_CHECKPOINT_AFTER` times the checkpoint's entries or its row's bytes, or when the checkpoint and the commits since reach `CHECKPOINT_ROOM`, half of `ACTOR_DATABASE`. The trim behind it runs first in the checkpoint's own transaction, so a full index takes its first checkpoint on its next feed.
- **Gate:** the touched-by gate at the landing head.

## 300. A record actor's log was never taken out, and every move folded all of it

- **Scenario:** `an_actor_s_log_stays_within_its_checkpoints` (S-COMMIT-03), seeds 0 to 2 at 66dce5445b (scenarios/lists/RED.md): after 40 jots of about 16 KiB, one wait's log kept 42 commits of 684,659 bytes, past the 204,948 that 12 times its largest row allows.
- **Cause:** only an app's index kept a checkpoint (299). A record actor's log grew by every move, each commit holding its whole record, and `LogSoFar::read` folded every commit of it on every move. On Rita's node (a production node) a World actor wrote 4,023 commits in 18 hours on 26 November, `next_play` and `play_popped` 120-180 KiB each, until its database reached `ACTOR_DATABASE` and every move failed "database or disk is full"; before that each move read about 250 MB.
- **Wrong:** the kernel. S-LOG-10's compaction was specified and modelled but never built (promises/held.txt).
- **Fixed:** every actor a move machine runs but its app's index keeps a checkpoint by the index's rule (`checkpoint_due`): a read-model row `checkpoint/<position>` beside the log, holding the whole fold (each record with the bundle that wrote it, timers, the dedup entries inside the window, claims, pending intents and messages, outside effects and module calls). The commit that is due one takes every commit and checkpoint before it out first, in its own transaction, and a fold starts from the latest checkpoint. The rows taken out stay in the bucket's transaction files. A history page whose log now starts past where it began names that position and says the moves before it were taken out (S-READ-05). The judges that held only an index's log may start past 0 now take a record actor's log starting at its one checkpoint, and catch a trim that stores none (v2-actor-db-cap-judges).
- **Gate:** the touched-by gate at the landing head.

## 301. An actor whose rows are past one ask was never fed to its app's index again

- **Scenario:** `a_list_catches_up_with_an_actor_past_an_ask` (S-READ-04), seeds 0 to 3 at the red commit (scenarios/lists/RED.md): a wait given six notes of 800,000 characters by its pens' messages, each well under a request's body, is listed at 5 while its single read is at 7, 15 minutes after its last move, and the index's passes tell `too_long=1`; the small wait moved beside it is listed where its read is. `a_record_no_feed_can_carry_is_said`: a note of two texts of 2,400,000 characters is never fed and no node says so.
- **Cause:** a node asks each actor the index is behind on for its rows (`rows_of`) and packs the answers into feeds that each fit one ask (`feeds_within`, `ASK_BODY`, 4 MiB). An answer longer than that went into no feed: it was counted `too_long`, put back as failed and asked again on every pass, with nothing said but the count. On Rita's node (a production node) Seed's session actor, a session with its turns and tool calls, passed it at 20:39Z, and its records' lists and `$count` stopped while single reads stayed live.
- **Wrong:** the host and the index's feed. A limit on one message was applied to the whole of an actor.
- **Fixed:** the host splits an answer longer than `ROWS_PART` (half of `ASK_BODY`, so a feed of one part with its framing and a pass's listed name and place always fits) into parts, each with the same actor, position, epoch and chain head and a run of its records (`index::RowsAnswer::kept`); every part but the last goes as `RowsPart`. The index takes a part's records as it takes rows, and only the last part moves the actor's place, so an actor is never placed past records it was not fed. A pass that has a feed holding a part of an actor refused sends no later feed holding a part of it. A single record no part can carry stays `too_long`, and the node says `index: rows no feed can carry` naming the app's index, the actor and the bytes, once per batch. What a part writes into the index's log is the commit it always was (copies and places), so a release before this reads it; `RowsPart` lives only in a feed, and no feed outlives its release: each sandbox and bucket runs one temper-serve, its messaging bound to 127.0.0.1 (`deploy/node/serve.sh:58`), killed whole by `deploy/node/put.sh:25` before the new release starts, and temperd keeps no request across a crash (`vendor/temperd/crates/temperd/src/requests.rs:7-8`). A deploy of several nodes or a rolling one (S-CLUSTER-01) would need a release before this to refuse a feed holding `RowsPart`, not read it as no rows, which in a pass's feed would set the actor's place without its records.
- **Gate:** the push gate at the merged head (v2-kernel's B1 report).
## 302. A wake waited on by asks at once was told under each of them

- **Scenario:** `a_wake_is_told_once` at eb155dfc0e (scenarios/wake_once/RED.md): five reads of a sleeping desk at the front of the node that holds it, three together and two 5 ms later. On seeds 0 to 7 the desk's restore was told under two to five of the reads, each under a span of its own.
- **Cause:** `ToldStep::tell_the_ask` told a wake under every ask whose time, from its authorizer to its end, held the wake's claim, and each ask read the same latest wake of its actor. An ask that came while the first was still at the authorizer, or while the claim waited for room, held the claim too.
- **Fixed:** the node hands an actor's latest wake out once (`Woken::told_within`), to the first ask to end whose time holds its claim, and forgets it. The message that began a wake heads its actor's mailbox and runs first, so its ask ends first of all that waited on that wake.
- **Known gaps (S-OBSERVE-04):** "ends first" holds where asks end in the order their runs do, as on one node with its replies told one at a time. In serve, replies released in one batch race across connection threads, so an ask that only waited can take the wake its first ask began. An ask handed on from another node reads its authorizer node's `Woken`, so the holder's own ask that waited on the wake can take it. A wake begun by a timer, or by a message with no ask, has no ask that began it: one that waited takes it, or it waits in `Woken` until the actor unloads. No code covers these yet.

## 303. A wake built again after a run rolled back was told again

- **Scenario:** `a_wake_is_told_once` at 524d6e9153 (scenarios/wake_once/RED.md), its second part: a sleeping wait's close and read begun together at the front of the node that holds it, with that node's disk left with no room from the wait's build until the close's run ends. On seeds 0 and 1 the wait's restore was told twice, under the close and under the read. Seeds 2 and 3 passed at the red.
- **Cause:** `Core::built` pushed `Effect::Woke` every time an actor reached Ready, the rebuild after a message run rolled back or a timer failed (`Stage::Rebuilding`) among them, with the wake's claim and restore times and a new ready time. The events thread put it back into `Woken`, so the next ask whose time held the claim took the same wake again (finding 302's defect by another way in).
- **Fixed:** `built` pushes `Effect::Woke` only when the stage it leaves is `Building`: a rebuild keeps the activation, its claim and its restore, so it is no new wake.

## 304. The told-once scenario took two actors' wakes for one, and set its rollback case up too early

- **Scenario:** `a_wake_is_told_once` at 352dbbbe01, on the plant runner's 200 clean seeds: red on 59, 73, 87, 137, 150, 160, 188 and 197 ("told 2 times"; 73, 87, 160 and 188 in its first part, the rest in its second), and on 117 ("nothing tested").
- **Cause, the eight:** the scenario's own key. It held a wake to be told once by its node, its stage and its start, and one request's shell asks one actor after another (its app's control actor, its tenant, then the record), so the next actor's wake can begin in the millisecond the last one's stage did. In each of the eight, the two asks named are of one trace, the second beginning as the first ends, each with a wake of its own whose other stages' times differ. No wake was handed out twice: `Woken::told_within` removes what it hands out, and `Core::built` hands one out per build that leaves Building.
- **Cause, 117:** the case was not set up. The wait's first build on its holder sat in Building from 124.2 s to 154.1 s, its start waiting (its node's board held the start's waiting row), until both asks' 30 s ran out, its start failed and it closed; the read's try at another node woke it again, built at once. No run of the wait opened, so the disk never filled, and `in_its_hook` (Building or Rebuilding) passed that fresh build for a rebuild. Why the first start waited 30 s in a quiet run was not traced; it is not told-once's.
- **Fixed in the scenario:** the run keeps the actor of each ask it tells in a trace (`Sim::asked_of`), and the key is node, actor, stage and start; the disk fills once a run of the wait holds its slot, after its wake is handed out, and the case needs `Rebuilding` itself seen (`NodeView::rebuilding`). Plants S-OBSERVE-04/a-handed-out-wake-kept (finding 302 taken back) and a-rebuild-tells-its-wake-again (302 taken back) are caught by the changed scenario. 117 still says nothing tested.

## 305. A pass took up again every record its node had put out idle, with nothing moved

- **Scenario:** `a_pass_leaves_an_idle_actor_it_caught_up` (S-READ-09, `scenarios/lists/idle.rs`), seeds 0 to 3 at 6886dd2c6c (scenarios/lists/RED.md): five settled waits, no move and no restart. After a pass has caught all five up, passes take all five up again within three periods (seed 0: newest epochs 2 to 4), and 2 or 3 of each seed's 3 rounds find an actor behind.
- **Found at:** a production node, 30 November 2026 (v2-kernel): in one app (27,905 actors) and another (1,221) every round of one node life had behind equal to listed with every feed through, and the first had 60,000 to 78,000 take-ups an hour. In a later life of its index (epoch 66) rounds 1 and 2 listed 28,711 and 28,854 and found 28,086 and 28,229 behind, all but 625 each time; round 2's 452 feeds all got through (a Forum post). Not by a DST run: `a_pass_after_a_restart_asks_only_what_moved` (242) goes round this in its first start, which it does not judge, and stops its nodes before the records taken up again are put out.
- **Cause:** `Node::close` (`vendor/temperd/crates/storage/src/node.rs`) stored a final snapshot at every close, also when its actor had written nothing since its take-up's first snapshot. A pass's ask takes an actor up under epoch E, and 242's fix keeps its place as (E, 1). Five minutes later its node puts it out idle and the close stores (E, 2), so the next round that finds it put out reads it as moved and takes it up under a later epoch, and so on.
- **Wrong:** the store's close. The index takes a newer file for a commit, and that file held none. The index can't tell it by its name from a due snapshot that holds a commit whose feed was lost, so no rule over the names would be safe.
- **Fixed:** a close whose newest file is already a stored snapshot of every commit stores no other (vendor/temperd/VENDORED.md). An actor with commits since its newest snapshot still gets a final one, so a pass may take it up once more after that close, and then no more.

## 306. An app's index ran its bundle's converters on its copies, writing a converted record into its own log

- **Scenario:** `a_record_the_version_before_wrote_takes_its_quint_converter` (S-COMMIT-05, `scenarios/converters/mod.rs`), seeds 1, 3 and 4 at 7de7b52091, the first run once 196's fix let a converter a spec declares match: `commit_time_moves_only_forward (S-COMMIT-01) broke` on the app's `-index` actor, whose commit wrote `Counter converted-0`, made at that commit's time, with the counter's own created stamp.
- **Found at:** this scenario's green run, 1 December 2026 (v2-converter-hash). Latent until 196 was fixed, since no converter a spec declares had ever matched.
- **Found by:** (a) a DST scenario, its judges at every step.
- **Wrong:** an index's commit holds copies, and its fold holds each copy as the record it copies (`index::copied`), with the bundle the copy was fed under. A copy fed under the version before was then one this bundle's converter takes, so the index's machine ran the conversion as one of its own commits (`MoveMachine::converted_first`), writing a plain record of the app's type into the index's log, as no move may.
- **Where:** our code: the kernel's machine (`crates/temper-kernel/src/commit.rs`, `MoveMachine::conversions`).
- **Fixed:** an app's index converts nothing: `conversions` takes no record on the index actor. A copy shows a converted record once the record's own actor's conversion commit is fed to the index; before that, a list reads the copy as its converter maps it (finding 309).

## 307. A list showed a field a later version added blank on a record put before it

- **Scenario:** `a_list_shows_a_new_fields_start_on_an_untouched_record` (S-READ-02, `scenarios/lists/new_fields.rs`), seeds 1 to 3 at a0735208c2 (scenarios/lists/RED.md): two books put under the shelves' first version; under the second, where a book's `grade` starts at 7, the list of books shows `grade` none on both while a read of each by its id shows 7.
- **Found at:** staging, 1 December 2026: an app's list showed `watchers` and `cleared` blank on Targets untouched since the deploy that added them, where a read of one by its id showed their starts.
- **Found by:** (a) a DST scenario, its judges at every step, after the staging report.
- **Where:** our code: the kernel's index (`crates/temper-kernel/src/commit/index.rs`, `candidates_of`, `IndexView::stored`, `MoveMachine::run_rows_ask`).
- **Cause:** the index's copy of a record holds the fields its actor stored, and `run_list`, `run_events` and the list's filter and order read the copy as it stood, where a record's own read fills each field it never stored with its start under the bundle it reads under (`under_this_bundle_fields`). The actor's answer of its rows (`run_rows_ask`) sent each record with its starts already filled, under the bundle it then served, so a copy sent so kept that start through a later version's other one; only a child record, which shares its parent's actor, is sent so while untouched, and the suite's judges can't yet take one up.
- **Wrong:** the index. The copy is right to hold only what was stored, as a checkpoint does (`checkpoint_row`).
- **Fixed:** the index fills each field a copy never held with its start under the bundle the list is read under, in the candidates its filter and order read and in the rows the door lets through, by the one rule a record's read uses; `run_rows_ask` sends only the fields each record's last commit wrote (`wrote_as`).

## 308. The status list waited for the take-up of every app no node held, so a fresh life answered none for two minutes

- **Scenario:** `a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors` (S-CLUSTER-03, `scenarios/status/fresh_life.rs`), written from the cause below. It failed on seeds 0 to 2 at aa90d50ca1, the scenario with the fix taken out (`scenarios/status/RED.md`). That run was made after the fix had landed, so it is not claimed as what found this. The phase under the seed's faults was added after that run, which shows nothing of it. With the fix in, that phase is red on main: it says "nothing tested" on seeds 5, 8, 9, 10 and 13 of 0 to 15 at 8d44a531f7 (warm pool job v2-status-stall-20261201T042855Z-96711), and on 0, 5, 8, 9, 10, 13 and 15 at 42e1c76f5c. It says so on seeds 0, 5, 8, 9, 10 and 13 of 0 to 15 at 846cee98ee. Every count of the list was 0 on each. No held wait on the list counted, or the one app's reads and waits did not show every count. At 846cee98ee, on those six seeds, 910 reads and waits were told nothing, leaving out held waits the scenario ends itself. Each went to a node that was down or whose start had not ended (finding 313). Another 582 were told 503, 251 of them by nodes whose start had ended, all 251 plain `unavailable`. What their asks were told, and why a 503 here is not always one a production caller could be shown, is in finding 313.
- **Found at:** a production node, 1 December 2026: after the deploy of e279a3a011 at 02:48:24Z, reads of `GET /status` were cut off by their callers at 24 to 40 s, where the life before answered one in 0.3 to 1 s. `/healthz`, `/readyz` and the apps' reads were answered. Again after the restart to 47770b4e8a at 03:02:15Z, for about a minute.
- **Found by:** (d) use as an operator, and the node's own log.
- **Where:** our code: temper-api's status routes (`crates/temper-api/src/status.rs`, `reported` and `next_pointer`).
- **Cause:** a read of the list asked the control actor of each app no node held for what its node had adopted (`ControlRequest::Adopted`), each ask sent once the one before it was answered. An ask takes up its actor. In a fresh life nearly every app is held by none, so a read took up nearly every app's control actor, one after another. In that life's log they were taken up almost entirely in turn from 02:48:33Z to 02:50:23Z, about 1.5 to 2.5 s each, in the order the list asks them, and the first read answered 200 was the one after the last. None of them waited for a place to load in, so it was neither the take-up queue nor the core loop. Both earlier lives read, 30 November at 19:05Z and 19:11Z, show the same. So does the next one: a production node restarted to 47770b4e8a at 03:02:15Z on 1 December. From 03:02:21.5Z nearly every control actor's take-up began about 0.2 s after the one before it ended, none waiting for a place to load in. The last ended at 03:03:16.351Z, and the two reads then waiting, begun at 03:02:54Z and 03:03:06Z, were both answered at 03:03:16.410Z. The one begun at 03:03:06Z still said eight apps were asleep, one was starting and nine had no bundle, though every take-up had ended: the list's report of what the node holds is taken before the asks. Only the eight were asked, as the starting one counts as held; that what they answered named no bundle is inferred from the list. So the stall and the last missing bundle end together because the read does the take-ups, not because it waits for the start's. A wait on the list (`?after=`) also had the node's one pointer thread ask each app's control actor in turn (decision 221).
- **Wrong:** the list. Decision 198 (d) gives an app's status the version its control record names where no node serves it; dd3311c04c, which built that, asked for the list's apps too, and 86fda3d5ef answered the whole list 503 if any of those asks failed.
- **Fixed:** a read of the list asks no control actor, and answers from the platform's logs and what the node says of itself. A wait on the list has the node ask none. `GET /status/{app}` still makes its one ask, and its wait the node's. What the list leaves out for it, and what it can still wait for, is in docs/NOT-WIRED.md.
- **Aimed at nodes whose start has ended** (bf149fb275, the fix taken out, not on main, so it is no red of main's): 12 of seeds 0 to 15 fail S-CLUSTER-03 (warm pool job v2-status-stall-20261201T050715Z-10599). Seeds 5, 9, 10 and 13 say "nothing tested: no node took work in 20000 steps": at each look, the two nodes ever up had begun and their start had not ended. In the last 20,000 steps, with the stop reasons printed (e63c8136a9, bf149fb275 with main merged, and the same traces; job v2-status-stall-20261201T053004Z-89153), these lives ended:

  | Seed | Lives ended | Startup probe stopped the node | `lease expired` | A step the seed drew |
  |---|---|---|---|---|
  | 5 | 520 | 283 | 23 | 189 |
  | 9 | 669 | 481 | 45 | 124 |
  | 10 | 674 | 466 | 44 | 135 |
  | 13 | 510 | 285 | 41 | 152 |

  The probe stops are temperd's startup check of the store (`probe_result`, `vendor/temperd/crates/ownership/src/lease.rs`), 80 to 88% of the ends the seed did not draw. Such a life lasted a median of 11 to 14 steps. 6 to 15 more a seed stopped on one failed store request, which only the startup's lease read stops on (`lease_read`, the same file). The rest had other lease reasons (5 to 9) or no stop recorded (5 to 10). It is the crash loop v2-deploy-served found (a Forum post, card t-v2-startup-check-stops-on-one-store-failure), and v2-kernel ruled that these seeds wait on that card if they match (a Forum post). The probe's reason does not say which answer it got: a failed request, or a reply it did not expect. That a start would end on these seeds without those stops is not shown.

## 309. A list showed a record the version before wrote as that version left it, where its converter maps it

- **Scenario:** `a_list_shows_a_record_as_its_converter_maps_it` (S-EVOLVE-03, S-LOG-03, `scenarios/converters/mod.rs`), seeds 0, 1 and 2 at 27dfd18ca5 (scenarios/converters/RED.md): after the version whose converter sets `doubled` to twice a counter's count is deployed, and before any move on a counter, the counters' list showed each with no `doubled`, where a read of the counter by its id converts it.
- **Found by:** (a) a DST scenario, written for step 2 of t-v2-index-copies-converted-fields (v2-converter-lists, 1 December 2026), from the same report.
- **Wrong:** a copy in an app's index holds what its record's actor last sent, and a deploy sends nothing, so a copy its actor sent under the version before stays in that version's shape until a move on its record writes the conversion and its actor sends it again (306). The index's list, filter, order and page of changes read the copy as it stood. SPEC: "every read before then sees the record as the converters map it and writes nothing" (S-EVOLVE-03), and an index holds "a record not yet converted after a deploy held as its converters map it" (S-LOG-03).
- **Where:** our code: the index actor (`crates/temper-kernel/src/commit/index.rs`): an actor's rows named no bundle per record, and no read of a copy converted it.
- **Fixed:** an actor's rows name, for each record, the bundle its last commit wrote it under (`LogSoFar::wrote_as`), and the copy's source keeps it; a copy kept before reads as written under the bundle of the index's commit that wrote it. Every read of a copy (the filter and order of a list, the rows the door lets through, a page of changes) goes through `IndexView::as_read`, which fills each field the record never held with this bundle's start and, if a converter of this bundle takes a record of that type from that bundle, runs it over the copies of the record's actor, as that actor converts it before its next move, and keeps nothing. A converter is an expression, not a module call, so no cache: a read converts each copy it reads, and the conversion's `updated` stamp is the read's time, as a read by id gives it.

## 310. An actor at its cap started its timer's run in the look at the timers that stopped its node

- **Scenario:** `an_actor_at_its_cap_gives_a_slot_no_one_comes_for_to_its_timer`, seed 0, transition 5495, with and without F1 (v2-actor-db-cap's report, via focus): "Serving is broken: ... started a run, and the node stands at None". Its red in the vendored harness: `a_cap_wait_that_ends_in_the_look_that_stops_the_node_starts_no_run` (`vendor/temperd/crates/dst/tests/timers.rs`) at 550fce30d4.
- **Found by:** (a) a DST scenario.
- **Wrong:** one `Engine::step` on `Input::Timer` queued ownership's look, then the core's, then the timers'. Ownership stopped the node, but the core's `Event::Stopped` went to the back of the queue, so the core's own look ran first, and `timer_for` (added with the cap wait, ecfc271212) ended the cap wait and started the due timer's run after `Stopped` was already out.
- **Where:** our code, the vendored engine (`vendor/temperd/crates/execution/src/engine.rs`, `Input::Timer`), with v2's own cap patch in `core.rs` `timer_for`.
- **Fixed:** `Input::Timer` steps the node first and hands its outputs on before it queues the core's and the timers' looks, so a stop or a lost actor reaches both before they look. The vendored harness now fails any step that starts a run on a node after its `Stopped`.

## 311. A node let an actor go before it told the caller the answer that actor had given

- **Scenario:** `lists_match_single_reads` (S-READ-02, `scenarios/lists/mod.rs`), seed 100 at b5b8c5ccd8 (scenarios/lists/RED.md), and at 59bcf842fa, 487045cf17 and 55fdc459a2 before it: the trace check broke G-ACK at transition 57468, "node 1 told a caller Says { error: true, ... }, and no answer that passed a check says so".
- **Found at:** main's own runs, 1 December 2026 (v2-index-defaults, a Forum post); traced by v2-gack-seed100.
- **Found by:** (a) a DST scenario, its trace check at every step.
- **Where:** the vendored runtime's messaging router (`vendor/temperd/crates/messaging/src/router.rs`, `Router::step`).
- **Cause:** a handler hit a full disk and rolled back, its rebuild could not write, and in one step Execution released the held error reply (`Release`, then `Reply`), stored the actor's last file and evicted it (`Evicted`). The router queues a `Reply` for messaging's core and passes every other engine output straight out, so the eviction left before the caller's `Finish`: the trace check's `Unload` dropped the answer the `Recheck` had just let go, and the caller then heard it. On a live node the owner hears `Unloaded` before `Finished` for a call into that actor, and an engine step queued behind could load the actor again before its let-go was said.
- **Wrong:** the router. The answer had passed its check; Execution said it before the let-go, and the router reversed them.
- **Fixed:** when an engine step lets an actor go (`Evicted`, `HandedOff`, `Unload`), the router first carries out what that step queued before it, its sends and then its answers, so the let-go follows them as Execution said them (vendor/temperd/VENDORED.md).

## 312. A deploy answered Committed waited behind the older life's store reads before any node served it

- **Scenario:** `a_new_version_takes_writes_within_a_second_while_its_store_is_slow` (S-EVOLVE-03, `scenarios/status/slow_reads.rs`), seeds 1 to 3, set up by focus's ruling on decision 207 (only its own setup moves held, every deploy it measures under the seed's faults, every node's 64 loads to read full at version 1's Committed); its failing line at the red commit, with the fix taken out, is in `scenarios/status/RED.md`. The earlier red (2232e1b672, 1643 ms) was measured with no loads out, so it doesn't count.
- **Found at:** a production node, 1 December 2026: an app's deploy at 03:06:50Z was answered 200 and never served; writes under it got 503 "this node serves an older deploy" until the node was rolled back at 03:18:55Z. One pointer turn there took 152 s.
- **Found by:** (d) use as an operator, and the node's own log.
- **Where:** our code: the node's pointer turns (`crates/temper-host/src/pointers.rs`) and serve's driver of them (`crates/temper-serve/src/bin/temper-serve.rs`).
- **Cause:** a turn at the node's pointers read the store for its look at an older life and its pass's listing before it handed out any ask or swap, each read waiting behind the node's loads, so a deploy, which waits on three turns (the ask, its reply, the swap), waited on those reads. 445637bcc7 moved the reads to a reader of their own; the turn after a pointer reply still began a `POINTER_TURN_EVERY` later, and a new deploy's pass asked the listing again.
- **Fixed:** the store reads go to the node's pointer reader and no turn waits on them (445637bcc7); a turn whose pointer reply has come begins the next at once, a pass keeps the listing an older pass asked, and serve's driver exits the node if its reader is gone (this entry's green commit).
- **Seed 0's setup** (note for v2-kernel, a Forum post): before the ruling, with the counters started under the seed's faults, seed 0's setup got no answer for 77 of 96 counters across 8 asks each, and its nodes booted up to 9,045 times. Whether that fault density is beyond what a seed should draw is open, and would be its own finding.

## 313. A status request sent to a node still starting can be held for the listener's 30 s and then told 503

- **State:** open, and no defect is settled. It is written down so that sending the scenario's requests to nodes whose start has ended (finding 308) doesn't hide it.
- **Scenario:** `a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors` (`scenarios/status/fresh_life.rs`), its phase under the seed's faults, at 846cee98ee, on the six of seeds 0 to 15 that said "nothing tested" (0, 5, 8, 9, 10 and 13; warm pool job v2-status-stall-20261201T044652Z-79806). Its other phase asks long after its node's start has ended, so this scenario does not judge the first read after a restart.
- **Found by:** (a) a DST scenario.
- **What a read or wait gets when its node is still starting, or down (4 of them):** of 1,272 (leaving out held waits the scenario ends itself), 910 were told nothing, as their node's life ended first or it was down. 331 were told 503 and 31 were told 200. Of the 503s, 122 were `failed: runtime`, each after 30 s or more on the run's clock, up to 98.9 s. The other 209 said only `unavailable`. Each counts as still starting by how its node was as it began, so a start may have ended before its answer. No request to a node whose start had ended was told nothing, but for held waits the scenario ends itself. That does not show those nodes lived: the suite's front can go on to answer 503 for one that died, as below.
- **What the asks of the 582 503s were told** (e496fb43a9, the same six seeds, whose totals are the same 910 and 582): the 122 `failed: runtime` had no ask, which fits a request held before its shell begins. Of the 251 plain ones from nodes whose start had ended, the asks that failed were the cluster log's in 153, a tenant log's in 93, the control ask's in 3, and both of the last two in 2. Of the 209 at nodes still starting, they were 69, 134, 3 and 3. A list is not answered 503 for a tenant's log alone, but names it in `unread_tenants`. For the 110 lists and waits on it whose only failed asks were tenants' logs, what is left in the code is the node's own reports: the shell answers 503 when it has none. That is read from the code, as the output shows no reports.
- **Some of those 503s are the front's, not the product's.** The suite's front (`scenarios/suite/front.rs`) ends a request whose node's life ended before its shell began, or in a held wait on the status. It does not end one whose shell waits on an ordinary ask. That ask is told `the caller's node died` if the node that sent it died, the shell goes on, and its caller can be shown a 503. (Finding 315 ends such a request; these counts are from before it.) In production the process and its connection are gone, so the caller hears nothing. Of the 460 plain 503s, 231 had an ask told so: 110 from nodes whose start had ended and 121 at nodes still starting. Corrected: this entry said an ask goes out from another node if the request's own takes no work. It doesn't. The front sends each ask from its request's own node (`Front::send`), and only a node lost for good has its asks sent from the first node up (`Sim::call_in`, `Sim::send`). So in each of the 231 the node that died was the request's own, unless that node was lost for good, which was not counted.
- **Where the 30 s comes from:** `REQUEST_READ_WITHIN` (`crates/temper-ir/src/limits.rs`, 30,000 ms). The listener holds a whole request until its node's start has ended (`held_for_its_node`, `crates/temper-io/src/listen.rs`). At that deadline it answers `temper_api::http::not_ready`, a 503 `unavailable` with `failed: runtime` (decision 184, finding 169). That those 122 are this answer is inferred from their body and their wait, as the output doesn't name it. The deadline is on the node's own clock, which stands still while the node is paused, so a wait can be longer on the run's clock. How much of each wait that explains was not measured.
- **Against the status bound:** it isn't the 25 s `fresh_life.rs` judges (`ANSWER_WITHIN_MS`, the shortest read the production node's clients gave up at). It is 5 s longer. Focus asked that after a restart `/status` answers 200 within its normal bound from the first request, and gave no number. A start that takes over 25 s would break the 25 s bound even if its request is then answered 200. Decision 184 lets a start that never ends be told 503 at 30 s. How long the production node's starts take was not measured.
- **Not shown to be the production node's 503s:** in the 31.4 s outage of 1 December, Caddy's log has no `/status`: `put.sh` had stopped Caddy. That the 503s at about 10 s were the host's ingress giving up is inferred. Nothing shows whether those reads would have been held by a node still starting.
- **Open questions for focus** (v2-kernel, a Forum post): no scenario for a starting node is built until these are ruled on, as one with no faults may pass on today's code.
  - (a) The hold's limit is 30 s, but the production node's clients gave up as early as 25 s. A request held for longer than its caller waits ends as that caller's timeout, not as the typed failure S-CLUSTER-03 and decision 184 promise. Which number is wrong?
  - (b) Must the limit hold on the run's clock? Waits of up to 98.9 s fit a deadline on the node's clock, which stands still while the node is paused. That is not measured. If it must, that ruling gives the red: a request held past the limit under a pause.
  - (c) How long the production node's start takes is not measured. What its `/status` read that was answered 200 in 9.1 s waited for, after the two 503s at about 10 s, is not known either.
- **Also seen, not a verdict:** the seeds' faults are dense. Partitions covered 47 to 71% of this phase on those six seeds. On the two seeds whose step times are reliable (9 and 10), the median life was about 0.6 s on five of the six nodes. The seed draws are as they were.

## 314. A node sent storage requests after ownership stopped it, in the same look at the timers

- **Scenario:** the vendored storms, under the harness check of c854749bcd (branch storage-stop) that fails any `IoId::Storage` send after a node's `Stopped`. On the warm pool at c854749bcd: 13 of 330 tests in the free lane of temperd-dst and temperd-testing failed: storm, execution_storm, timers_storm, wakes_storm, messaging_storm, and temperd-testing's storm and release_storm. Lines: `seed 0: node 3 sent a storage request after it stopped` (six tests), `seed 0: node 1 ...` (two), and `seed 45: node 1`, `seed 41: node 3`, `seed 3: node 2`, `seed 20: node 1` and `seed 12: node 2`. The sweeps stopped at their first such seed: `soak 4000 1000` at seed 45, `soak-execution 2000 1500` at seed 0, `soak-timers 1200 2000` at seed 0, `soak-wakes 600 2000` at seed 0, `soak-messaging 4000 1500` at seed 12.
- **Found by:** (b) review (Opus review of 57f35a618d), then the storms above.
- **Wrong:** `Node::step` on `Input::Timer` queued ownership's look and then storage's. Ownership stopped the node and queued storage's `Stopped` behind storage's own look, so storage's look first ran its expired requests and ended backoffs, and sent the retries (a list, a fetch, an upload, a read-back) after `Stopped` was already out. The same order as finding 310, one layer down.
- **Where:** our code, the vendored storage node (`vendor/temperd/crates/storage/src/node.rs`, `Input::Timer`).
- **Fixed:** `Input::Timer` steps ownership first and routes its effects before it queues storage's `Timer`, so a stop or an unload reaches storage before storage looks. Storage's `Stopped` clears its actors and pending requests, so its look then sends nothing.

## 315. The suite's front answered a request after its node's process had ended

- **Scenario:** every suite scenario whose node's process ends under a request at its front. A new suite invariant, `a_request_is_answered_in_its_nodes_life` (`scenarios/suite/inv_answered_in_life.rs`), judges it and names no SPEC ID. At 909580b6d6, with the front unfixed, it fails 196 of the 352 runs of every scenario on seeds 0 to 3, in 59 of 88 scenarios (warm pool job v2-status-stall-20261201T061250Z-3099). Lines are in scenarios/suite/RED.md and scenarios/status/RED.md.
- **Found by:** (a) DST output: the asks of the status scenario's 503s (finding 313).
- **Wrong:** the suite's front, not the product. It ended a request whose node's process ended before its shell began, or in a held status wait, but not while its shell waited on an ordinary ask. The shell went on, and its caller could be shown an answer: in the 44 runs on seeds 0 to 3 whose result or trace the fix changes, the first such answer was a 503 in 41 and a 200 in 3. In production the process and its connection are gone, so the caller hears nothing.
- **Where:** `scenarios/suite/front.rs`, `Front::turn`.
- **Fixed:** before it polls a request's shell, the front ends the request, with nothing heard, if the process it came to has ended or its node was down when it came. Asks that process's shells had made and the front had not sent are dropped. Asks already sent still have their ends judged. This replaces the two special cases. The held wait's went by the node's vault, so it did not end a wait in a run with no vault (read from the code).
- **What it changes** (34541de829 against 1d71350e46): on seeds 0 to 3 of every scenario, 308 of 352 runs are the same and nothing goes from pass to fail. 41 pass on both with another trace, 2 fail only on main, and 1 fails on both with another trace. Of the 81 seeds past 3 that a RED.md names, 72 are the same and 9 pass on both with another trace. The judge fails none of the fix's runs. So most runs it fails with the front unfixed keep their trace with the fix. Why was not traced.
- **Open, not this finding's fix** (card t-v2-single-read-misses-new-field-start): on 34541de829, `a_list_shows_a_new_fields_start_on_an_untouched_record` seed 0 (trace c2af299818b375fd, transition 64907) fails S-READ-02: "the single read of kept shows grade None, where this version gives it 7". With the fix, seed 0 passes on another trace (b4c853b7fefd2651), which does not show that failure is gone. With the front unfixed, the judge stops that seed at transition 13902, so whether the front's wrong answers led to the failure is not known. Replay it at 34541de829. It is not finding 307, where the list was wrong and the single read was right: here the last round stopped at the single read, which it reads first, so it never read the list, and whether the list was right is not shown. The other run that failed only on main, `a_list_shows_a_record_as_its_converter_maps_it` seed 0, said "nothing tested" there. Why it now passes was not traced.

## 316. A node stopped at a claim, and a cleanup its engine step had already queued started a run after the stop

- **Scenario:** `temperd-dst soak-wakes 600 2000` seed 108 (`node 2 started a run after it stopped`), on main since the run-start check of finding 310, and `soak-timers 1200 2000` seed 404 (`node 3 ...`), which finding 314's new order moved onto the same path. A diagnostic build (22ae88f0fd, never for main) printed each failing step. Seed 108: input `Done(Built)` for account/42, just woken; the core says `Woke` and `WakeTaken`; ownership, handling a claim for account/44 in the same step, says `Stopped("lease expired")` and then `Unload` account/44 ("this node is not accepting messages"); then the engine emits `StartLibrary` `Cleanup` for account/42's wake entry, and at once `Cancel` of that work. Seed 404 is the same for poison/timer with account/42 claimed. Pinned as `a_stop_at_a_claim_over_the_router_starts_no_run_its_step_had_queued` (wakes_storm) and `a_stop_at_a_claim_starts_no_run_its_step_had_queued` (timers_storm).
- **Found by:** seed sweeps past the storms' own seeds (60 for wakes_storm, 120 for timers_storm), while checking finding 314.
- **Wrong:** ownership stops a node at any input that finds its lease run out, here a claim (`claim`'s `stops_at_expiry`). The engine queued the core's `Stopped` and the timers' `Stopped` at the back of its work queue, behind core work queued earlier in the step for the woken actor, so the core started that actor's cleanup run first and fenced it only when `Stopped` came. Finding 310 fixed this order for a stop in a look at the timers only.
- **Where:** our code, the vendored engine (`vendor/temperd/crates/execution/src/engine.rs`, `owner_effect`).
- **Fixed:** `owner_effect` puts the timers' and the core's `Stopped` at the front of the engine's queue, so work queued before the stop meets a stopped core and stopped timers, as work from a later step does, and starts nothing. This is what `leaseStop` in `models/execution.qnt` already says: the stop fences every actor in one step, and nothing starts unless the node is live.

## 317. A hold's pass: its settled mark can step back, it costs a turn per actor, and older binaries cannot read its cause

- **Scenario:** none; no scenario reaches any of the three. Read from the code of the K1 hold barrier (702294064f, b7772fb00d, 3bd0e3e854) by two Opus reviews.
- **Found by:** (e) review.
- **Wrong:** three costs of the barrier that answers a hold or serve only once every actor of the app has committed under it (S-EVOLVE-15), none of which makes an answer wrong:
  - The node's `Settled` mark can step back. With a hold at one position and a serve at a later one both in flight, a tell of the hold again just before the node writes the serve settled starts a fresh pass at the hold, which ends by writing the hold's position. Callers of the serve are told to wait, and the serve's pass runs over every actor again. One fix: keep the highest position settled on the node, and take no `Settle` at or below it.
  - A hold's pass asks one actor per turn of the node's pointers, so its answer waits at least a turn for each actor of the app.
  - `KernelCause::Hold` is written with a new tag, `h`, which a binary from before 702294064f does not read: a node of an older release that reads such a commit in an actor's log fails to read the log.
- **Where:** our code, `crates/temper-host/src/pointers.rs` (the pass) and `crates/temper-kernel/src/commit.rs` (the cause).
- **Fixed:** open. No work now (v2-kernel, a Forum post).

## 318. A record a write in flight at the hold makes, on a node that heard nothing of the hold, can fire its timer while its app is held

- **Scenario:** none reaches it. `a_card_brought_in_as_its_app_is_held_fires_no_timer` (branch v2-host/k1-in-flight-red at 05673a03af, not landed) holds an app with no card while eight bring-ins are in flight, and passes on seeds 0 to 7: on seeds 0 and 2 none of the eight came in, and on seed 1 three did, at about 204 to 218 s, while the hold was answered at 2195 s, so none raced the hold.
- **Found by:** (e) review (Opus review of 702294064f), card t-v2-held-app-new-record-timer-fires.
- **Wrong:** a hold is answered once its pass has reached every actor of the app it listed (S-EVOLVE-15). A write is built under the pointer its front read from the control actor, and a node with no pointer row for the app reads it before it starts a new actor. So a record's timer can fire while its app is held only if all four hold: the write read the pointer before the hold committed; its record's actor lands on a node that holds an older pointer row for the app and none of the actors the pass asks, such as the node that runs only the app's index actor, which the pass leaves out, or one whose actor of the app moved away; the move reaches that node after the pass took its listing; and the timer comes due before anything has that node read the pointer.
- **How it could be shown:** a written schedule with only what the suite has: one card brought in, so the index actor starts; a card id whose actor is placed on the index's node and no listed card's, as grants_wait's `placed` picks counters by node; its bring-in begun, due soon, driven until its front holds the pointer, its ask to that node held back with `Run::drive_one`; the hold asked and answered; the ask let through; and no late before the serve.
- **Where:** our code, `crates/temper-host/src/pointers.rs` (the pass) and `crates/temper-kernel/src/served.rs` (`waits_while_held`).
- **Fixed:** open (a Forum post asks v2-kernel whether to build the schedule now or leave it behind S-CLUSTER-01).

## 319. A restarted node's writes waited behind another app's starts, which held every load place while they waited for that app's pointer

- **Scenario:** `a_write_is_answered_while_other_apps_wait_for_their_pointers` (S-CLUSTER-03, `scenarios/status/waking_apps.rs`), seeds 0 to 3; its failing lines at the red commit are in `scenarios/status/RED.md` (the write told 200 after 31.6 to 32.2 s, past its 20 s).
- **Found at:** a production node, 1 December 2026: after the restart at 13:33:40Z (a put of 12b8218153), about 280 actors of six apps whose pointers the node had not adopted were woken at 13:34:41Z. The largest app was served, but its new records' loads were queued 62 to 131 s, no write was answered from 13:35 to 13:37 (Caddy logged status 0 at 20.0 s, the callers' limit), and 282 starts were cut off at the hook limit (a Forum post).
- **Found by:** (d) use as an operator, and the node's own log.
- **Where:** the pinned runtime, `vendor/temperd/crates/execution/src/core.rs` (`Slot::loading`), with our activation hook (`crates/temper-host/src/lib.rs`, `UntilItCanServe`) and the node's pointer turn (`crates/temper-serve/src/bin/temper-serve.rs`, `keep_the_pointers`).
- **Cause:** an actor in its activation hook held one of the node's 64 load places. Each woken start waited in its hook for its app's pointer; the node's pointer turn gets that pointer by asking the app's control actor, whose load queued behind those same starts. Only the 30 s hook limit freed the places, and every other app's loads, writes among them, queued behind the turnover.
- **Fixed:** an activation hook holds no load place, as a rebuild already held none; `models/execution.qnt`'s `LOADING_STAGES` matches (this entry's green commit).

## 320. The timers audit stopped a message the core rightly started ahead of a retry run at the size cap

- **Scenario:** job15 at c22d477cf4 (warm/submits/v2-actor-db-cap-20261130T121134Z-54882 and -121132Z-54514): `an_actor_at_its_cap_gives_reads_and_due_timers_turns` seed 0, transition 3278, and `an_actor_at_its_cap_lets_a_delete_sent_again_past_due_timers` seed 3, transition 1088, each "a message started on ...-Shelf-full ahead of a retry run".
- **Found by:** (b) DST, with no fault needed: the full-size at-cap scenarios.
- **Wrong:** at its size cap an actor's core gives messages turns with all it owes itself (dfd1de822e), so after its own turn a waiting message goes ahead of a retry run or a due timer. The timers audit had no such rule and rejected that message.
- **Where:** the harness, `vendor/temperd/crates/dst/src/timers_audit.rs` (`audit_turns_message`, `turns`).
- **Fixed:** 8f22154562 (F1, on main at 8713ef1a95): the audit excuses that message turn only while the actor is marked at its cap and its last turn there was its own. Its Opus review (t-v2-f1-fix-forward) found the audit allowed that turn without requiring it; F1's fix-forward adds the requirement from the core's report of its choice (`View::cap_choice`).

## 321. A restore to before an actor's cap failure kept its mark, so its first real write after it didn't end its waits

- **Scenario:** none on main. Read in the code by the Opus review of F1 (8713ef1a95, finding 3); the core test `a_restore_to_before_the_commit_a_mark_belongs_to_clears_the_mark` holds it.
- **Found by:** (e) review.
- **Wrong:** a mark at an actor's size cap remembers the commit its run failed at, and only a commit past it counted as a write. After a storage failure and a restore to an earlier commit (commits past it never stored), a real write at the next commit was not past the mark, so the actor waited again and its messages were refused, though a write had committed. The core lowered the mark's commit only after that first commit, and the audit copied the comparison.
- **Where:** the pinned runtime, `vendor/temperd/crates/execution/src/core/cap.rs` (`Caps::committed`), and the harness, `vendor/temperd/crates/dst/src/timers_audit.rs` (`cap_turn_ended`).
- **Fixed:** on v2-host/f1-fix-forward (t-v2-f1-fix-forward): a mark belongs to its commit, and the engine tells the core the commit each restore took the actor to (`Event::Restored`). A restore to before the mark's commit clears it, in the core (`Caps::restored`) and in the audit (`cap_restored`, from storage's committed sequence).

## 322. A fault that changed one old row of an actor's database hid every write a later commit there made

- **Scenario:** admission of an app (bundle 5f2fe14dcd73f8ea53ce2f37ea98af402a91bd4a4b6d99c4f5299d23e657b4a6) at 16a9d2fca, seed 2, transition 15740, trace e4dff852a54699ee: "a_restore_holds_only_what_a_commit_made is broken: Sector-sector-32 restored at epoch 3 with write commit/00000000000000000004, which no commit made".
- **Found by:** (b) DST, the app seeds admission runs (S-VERIFY-10).
- **Wrong:** a `DiskCorrupted` fault on node 3 (transition 5439) changed the bytes of `commit/00000000000000000000`. The node's own reads never met that row, so it kept committing. At transition 6301 a timer's commit made `commit/00000000000000000004` and went in (6318). 82add396a held the harness's read of a commit on its way, on such a node, to what the process wrote, for the whole read: the changed `commit/0` failed it, so the commit showed no rows and `Shown.made` never learned `commit/4`. The epoch-3 restore at 15740 held `commit/0` to `commit/4` from the bucket, a whole prefix of what was committed, and the judge called `commit/4` a stray. The kernel did nothing wrong: before 82add396a the same commit's read, held to nothing, gave the changed `commit/0` and failed at 6301 instead.
- **Where:** the harness, `vendor/temperd/crates/dst/src/exec/trace_facts.rs` (`Cluster::rows_of_commit_on_its_way`).
- **Fixed:** on v2-dst-restore-commit (t-v2-dst-restore-commit): on a node whose disk a fault changed, each row is held to what the process wrote. A row whose bytes it never wrote is left out, and every other row, this commit's own among them, still reads.

## 323. An actor at its size cap refused reads and writes that fit for seconds, and its scheduler ran a priority lane against the timer model

- **Scenario:** `cap_rolls_back` (`scenarios/cap_rolls_back/mod.rs`); its `RED.md` holds the seed and line.
- **Found by:** (e) review, Audit 3 of PR #544, then (b) DST: `cap_rolls_back` is red at the commit before the fix.
- **Wrong:** after one write failed at the cap (`FailureKind::AtItsCap`), the core made the actor wait 2 s, doubling to 300 s (`core/cap.rs`). For that time it refused every message as wire reason 11, a read or a small write that fits as much as another over-cap write, and once the wait ended it let one thing through and then decided between messages, retries and due timers by its own turn rule, ahead of what `timer_firing.qnt` allows. The timers audit carried two exceptions for that rule, and the core grew events (`StorageFailed`, `Restored`) and a report (`cap_choice`) only to keep the wait right. The failure it rationed was already a plain rollback: the store kept its last commit, nothing unloaded and nothing restored. What made a production node's workers spin was each rebuild reading a release-1 actor's whole log, which the start's tail read (S-CLUSTER-06) and the checkpoint the next move at the cap writes (S-LOG-10, `checks/49-actor-at-its-cap`) now bound.
- **Where:** the pinned runtime, `vendor/temperd/crates/execution/src/core.rs` and `core/cap.rs`, with its threads in `engine.rs`, `runtime`, `messaging`, `storage`'s cap flag and the harness's `timers_audit.rs`.
- **Fixed:** on v2-h6-delete-cap-scheduler (t-v2-h6-delete-cap-scheduler, Rita's direction; focus's design OK, a Forum post): `cap.rs` and everything that kept it are gone. A write past the cap rolls back as any failed run does, the instance is rebuilt once as `models/execution.qnt` requires, and the next message or timer runs at once in its ordinary turn. The timers audit holds its rules with no exception. Reason 11 stays unused on the wire, read as `MailboxFull` from an older node.

## 324. A disk fault between rollback and its report read as a write left behind by the rolled-back run

- **Scenario:** `runs::Runs::left_by` (`a_failed_run_leaves_no_write`, S-COMMIT) after `Step::CorruptDisk` / `Step::CorruptDiskBytes` flips a byte of an already-committed row between `Work(Rollback)` and `Report(RolledBack)`.
- **Found by:** (b) DST (`temper-seeds` under injected disk corruption, reproduced on a synthetic `TestActor` cluster with `CorruptDiskBytes` before `Report(RolledBack)`).
- **Wrong:** `Cluster::rows_now` read every row through `Slot::observe_unheld` without checking `Cluster::disk_changed(node)`. When an injected disk fault flipped a byte in a previously committed row between a run's start and `Report(RolledBack)`, the rolled-back run had undone its own uncommitted writes cleanly, yet `rows_now` returned the older row with its corrupted bytes. Because that `(key, corrupted_bytes)` pair differed from the uncorrupted `(key, committed_bytes)` recorded in `began`, `Runs::left_by` falsely blamed the rolled-back run for leaving a write behind.
- **Where:** the harness, `vendor/temperd/crates/dst/src/exec/trace_facts.rs` (`Cluster::rows_now`, sharing `rows_from_writer` with `Cluster::rows_of_commit_on_its_way`).
- **Fixed:** on `kernel/rows-now-held-read`: when `Cluster::disk_changed(node)` is true, `Cluster::rows_now` uses the same per-row held read (`rows_from_writer`) as `Cluster::rows_of_commit_on_its_way`, filtering out rows whose bytes do not match what the process wrote while still returning every row the process actually wrote (so a genuine leftover write on a `disk_changed` node is still caught).

