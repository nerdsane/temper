# The suite's reds

Decision 189: a red the suite finds is a finding, and it stays in the checks with its cause. Nothing in the storm, its
invariants or its bounds was changed to step around any of them.

The storm's red lines in B's sections below are its red seeds at 3108a7723, setup-first's landing candidate
(`work/dstp-B-setup-first`, decision 207, with main e58e930bb merged), from the scenarios binary run as `temper-v2 dst`
runs it (`env -i`, an empty directory), seeds 0-63 through run/ws-run on ws-2
(run/logs/dstp-B/setup-first-tip-storm-0-63.log in the records): each red seed this file had a line for, seed 55, and
229's seed 38 at fd400c4c6, where it was red. There, of seeds 0-63, 37 passed, none installed nothing, 26 held no
receipt after the storm and seed 55 failed `effects_run_after_the_commit` (228's class, below); main e58e930bb beside
it, on ws-10, had 22 passed, 34 installed nothing and 8 held no receipt, the ends status draws' base c28a0cf2e had. Of
the storm seeds this file had lines for (0, 1, 4, 13, 22, 33, 34, 38 and 61), 0, 1, 4 and 38 pass at 3108a7723, and 13,
22, 33, 34 and 61 hold no receipt. Before setup-first, at 9a6830b89 (made-ids on main 96ad8e0bf), 21 passed, 34
installed nothing and 9 held no receipt; at a94723abc (made-ids on main 12d937200), 15 passed, 37 installed nothing, 11
held no receipt and seed 33 failed `grants_reach_in_time` (below), where main 12d937200 beside it had 10 passed, the
same 37 installing nothing with the same traces, 16 holding no receipt and seed 60's quiet phase leaving an install
request with no answer. The background checks' continuous run of 0-63 names the rest.

Before the draw, at 365411652 (`work/dstp-B-suite-install`, ws-9, opt-level 0), seeds 0-63 gave 39 passed, 17 installed
nothing, 7 failed the audit's floor, and seed 44 had no ending within two hours. Traces don't depend on the opt-level:
at bdfbd3d2b, seeds 0, 1 and 2 gave fed4b647c0850b41, a22feeaf6d0264e9 and 1b586bcdd94658a6 at opt-level 0 on ws-9 and
the same three at opt-level 2 on ws-8 (run/logs/dstp-B/ in the records).

## The commits storm and disk corruption (decision 209, DST-FINDINGS 6)

The commits and logs storm (`commits_and_logs_hold_through_a_storm`, decision 208's storm 1; storm.rs
`COMMITS_AND_LOGS`) draws disk corruption among its disk's faults, as decision 209 asks (`Focus::corrupts_disks`).
Finding 6's fix is on main (6c4355918, decision 216): the storage holds each read of the rows it owns to what its own
process wrote, so a changed byte a node reads is kept as a failed read and not taken for its write (DST-FINDINGS 6,
"Fixed"). What stays red is the latent class the recovery stream traced and holds for Sesh (run/held-for-sesh.md, 14
Nov, 11:33 AM New York, its seeds 30, 48 and 50 among them): a judge's read of a node's copy of a log met a byte a
landed fault changed, so the judge keeps that log until that same copy reads again, as every failed read is kept; a copy
production never reads again is never restored there, so `a_log_has_no_gap` breaks at the run's end. Production never
served or stored the changed bytes (that row's "Why it is safe"). Its question for Sesh is whether a judge may let go of
such a copy once a copy restored from the bucket has read at a later owner epoch, or else a periodic scrub; the storm's
end onto a blank disk does not clear it (seeds 2 and 14 with it merged, the same row). Until Sesh answers, the three
seeds stay red with this cause. Nothing in the storm, its judges or its bounds steps around it.

Seeds 0-63 at 91537d884 (7a, main 6c4355918 merged), each bounded at 300 s, run as `temper-v2 dst` runs a seed with
`--coverage`, at opt-level 1 (run/logs/storms/7a-final-91537d884-64.log in the records, each seed's stderr kept on
workspace-temper-v2-5): all 64 ended within the bound, the longest in 99 s. 61 passed. 3 failed `a_log_has_no_gap` at
the run's end, the latent class: 30 and 50 on cluster-platform's log, 48 on a counter's, each "its log read back what
that node never wrote". No seed ended any other way. Seed 1, red on the audit's key conflict before d0feebf0a's order
proof for either write (run/logs/storms/seed1-keyconflict-red-green.log), passes.

Its reach floors over those 64 seeds (checks/62-storm-reach's reader, when it lands, over the same files:
run/logs/storms/reach-commits-storm-91537d884-64.txt in the records): CrashInCommit landed on 6 seeds (23, 39, 42, 51,
53 and 60; 7 times, by the seeds' coverage lines on workspace-temper-v2-5, ~/logs/storms/c-91537d884/), the same 6 as at
a1db72c52 before finding 6's fix. Its floor of 25 of 64, measured when the install path's first commits ran under
faults, is not this storm's to hold, by the lead's ruling under decision 213 (14 November), a ruling and no change of
code: over seeds 0-7 on a scratch print (329cbb740, never to land, over work/crash-in-commit's fcf2c3da8, the crash
armed for the next commit job, which was not landed; the harness's commit jobs are the same), each of the 359 crashes
run inside a commit job found the job landing no write on the simulated disk and the disk not run out, so it came after
the commit and not inside it (run/logs/storms/cic-diag-tally.txt in the records; of the 33 run inside install jobs, 16
came between two of the job's writes). Neither decision 213's per-kind factor (withdrawn) nor a crash armed for the next
commit job, its write drawn below that node's last commit's, raised it (1 of 40 finished seeds, work/crash-in-commit,
not landed). The floor goes with the installs storm (the design's 7e), where the install path's commits run under faults
again, and 7e does not land without it; until it is on main, CrashInCommit's 25 of 64 is met nowhere. This storm's floor
is on new records under its faults instead: made on 64 of 64 seeds and told committed on 32 of 64 (154 in all), and
CrashBetweenWrites on 40 (the floors were set from the measure: 61 and 31 at a1db72c52, 39 at 57d1a8578,
checks/storm-reach/floors.txt on work/storm-reach 8e7adac4f, which lands after this).
`a_read_holds_its_log_at_its_position`, one of this storm's home judges, judged no read on any of the 64: its floor of 1
seed is not met. The counter's policy has no read statement, so its default deny refuses every read the storm asks
(run/logs/storms/reads-judge-redgreen-8cb3d163b.log in the records; the counter's read statement waits for Sesh,
run/held-for-sesh.md, 14 Nov, 10:49 AM), and with the waits beside the counter, whose persons may read a Wait, it judged
reads on 12 of 64 seeds at ee3f26ed4, a scratch merge of the next landing's ffd98fc3d with finding 6's 68eea5bff
(run/logs/storms/reach-commits-storm-ee3f26ed4-64.txt). The other floors hold: a write committed under faults on 48
seeds (319 in all), key-again's other input on a committed key on 46 and another action on 45, key reuses judged on 51,
and each other home judge judging on all 64.

Its plants on those 61 clean seeds at 91537d884 (the same log), each with the plant applied and nothing else changed:
plants/S-COMMIT-02/a-key-conflict-that-commits-anyway.patch (and its copy under plants/S-COMMIT-03/, the same diff) is
caught on 33 (2, 3, 4, 6, 8, 11, 12, 14, 15, 16, 19, 20, 24, 25, 26, 29, 35, 37, 38, 40, 41, 42, 45, 46, 49, 51, 52, 53,
54, 56, 57, 58 and 61), 32 by `a_repeat_gets_its_first_receipt` (a log holds one key at two positions) and 1 by the
audit, and missed on the other 28; plants/S-COMMIT-03/a-key-reused-with-other-params-is-a-new-write.patch
(plantwriter-2's) is caught on 48, 30 by `a_repeat_gets_its_first_receipt` and 18 by the audit, and missed on 13;
plants/S-DOOR-03/a-nodes-vault-draws-alike-in-every-life.patch is caught on 18 by `a_nonce_seals_under_a_key_once` (5,
8, 9, 18, 24, 25, 33, 35, 37, 41, 45, 49, 51, 53, 55, 58, 59 and 60). plants/S-COMMIT-02/a-failed-listing-reads-as-no-
files.patch, filed against the storm of every invariant, is missed on all 61 (why, not traced: its case is a read of a
record that exists answered absent, and the counter's policy refuses every read this storm asks; the waits landing,
below, asks reads its policy answers, and misses it too).

The same writer's plant that compares a repeat without its action was missed on all 19 clean seeds at 3e0a4eda3
(run/logs/storms/plant7a-2-3e0a4eda3.log): the storm never asks that plant's case, another action with the same input
under one key, since the key-again step sends input its own action takes and no two of the counter's actions take one
input (with the input carried over unchanged, the kernel refused it as bad input before the key's dedup: DST-FINDINGS
232). S-COMMIT-03's own defect needs an app with two such actions in this storm, which the waits landing, below, gives
it.

At main c02f57aea5 (and at 875bf247af, the rule B fix of DST-FINDINGS 229 merged with it, the same trace 21f63f885e94f0d5
twice at each) commits storm seed 116 is this class by another judge: a judge's read of Counter-n1's log on node 1 met
a disk I/O error, that copy is never read again before the run's end, and `door_holds` says the writes it holds were
never asked of the door. Held for Sesh with seeds 30, 48 and 50 (v2-baseline's line, 22 Nov; the class's question is
Sesh's). It passed at b3bc3b6f17 with the rule B fix, so the main commits since moved the seed onto this class. Rita's
guarded rule (hub chat, 23 Nov 2026, Track A) clears a kept copy only when its node unloaded it because its storage
failed: seeds 30, 48 and 50 pass at main and so left this file, and 116 stays here, since node 1 never unloaded that
copy (v2-hotpath's trace, Forum a Forum post); a plant that counts every copy that left as unloaded so turns it
green. Rita's lease-lost rule (hub chat, 23 Nov 2026) also clears a copy that left because its node stopped, once
another node holds the actor at a later epoch; 116 stays under it too, as a crash, not a stop, ended node 1's process
while it was releasing Counter-n1 (epoch 1, boot 1), and node 2 holds it at epoch 2 (a probe of each ownership effect on
box n72s5tzgs3xsumqot8qmy, 23 Nov). Whether a crash counts as a stop is Rita's question (focus, Forum a Forum post).

scenario=commits_and_logs_hold_through_a_storm seed=116 commit=c02f57aea5371de74ce337245eeb6dea24593b7f assertion=transition 93169: door_holds () broke at the run's end: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-Counter-n1 on node 1: its log never read again before the run's end, so the writes it holds were never asked of the door: disk I/O error (1 log(s) unread in all)

At the simulator's due-timer fix (an ordinary clock move never passes a due timer: sim-due-timers 0b40e960ac), whose step draw moves every trace, storm seed 116 is this class again by another judge: the control actor's copy on node 2 does not read after the storm's disk faults (77 `DiskCorrupted` and 23 `LostWithDisk` among node 2's harms, all before step 68,064), it is never read again before the run's end, and `a_log_has_no_gap` says what it holds was never judged (v2-wake's trace on box j26j1ky2mohiesxqqep7a, 24 Nov).

scenario=commits_and_logs_hold_through_a_storm seed=116 commit=0b40e960ac1728e86d3d0a3b190119494e3c2b7a assertion=transition 79488: a_log_has_no_gap () broke at the run's end: teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-control on node 2: its log never read again before the run's end, so what it holds was never judged: teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-control on node 2: its log does not read: malformed database schema (_temperd_timers) (1 log(s) unread in all)

## The waits beside the counter (S-COMMIT-03's own defect; work/commits-two-actions)

The commits storm's tenant installs the waits beside its counter (work/commits-two-actions), whose moves all take no
input, and the key-again step asks a wait's committed move again under its key as a sibling action with the same, empty,
input (a settle for a poke, a poke for a settle or an open, a close for a reopen and a reopen for a close), so
S-COMMIT-03's key compared with its action is what tells it from a repeat. Its make is at 1,500 (storm.rs
`COMMITS_KINDS`): with the waits in, more of a make's asks were answered 503 before they reached the kernel, nearly all
on the API's ask of the tenant's platform log left unanswered under the faults past decision 200's window
(run/logs/storms/trace3-*.log in the records; why that ask goes unanswered more often is not traced, and the question is
on run/board.md, Sat 14 Nov, 11:50 am).

Seeds 0-63 at 26069ecda (main 32cc28d58 merged, finding 6's fix in), opt-level 1, 300 s each
(run/logs/storms/waits-final-26069ecda-64.log): all 64 ended within the bound, the longest in 99 s. 61 passed. 28, 34
and 59 failed `a_log_has_no_gap` at the run's end in the latent class above ("its log read back what that node never
wrote", held for Sesh by the 11:33 AM row). Its reach floors all hold, 16 of 16
(run/logs/storms/reach-commits-storm-26069ecda-64.txt): `a_read_holds_its_log_at_its_position` judged reads on 9 of 64
seeds (16 in all); makes told committed under the faults on 39 (166 in all), CrashBetweenWrites on 43, a write committed
under faults on 47, key-again's other input on a committed key on 39 and another action on 44, key reuses judged on 44.
CrashInCommit landed on 3 seeds (41, 53 and 60), its floor the installs storm's.

Its plants on those 61 clean seeds (the same log): plants/S-COMMIT-03/a-key-compared-without-its-action.patch
(plantwriter-2's, S-COMMIT-03's own defect) is caught on 14 (0, 3, 6, 16, 18, 21, 23, 24, 26, 35, 38, 39, 40 and 62) by
`a_repeat_gets_its_first_receipt`, under one Wait key a receipt for one write and a receipt for its sibling action at
the same position; plants/S-COMMIT-02/a-key-conflict-that-commits-anyway.patch on 27, all by
`a_repeat_gets_its_first_receipt`; plants/S-COMMIT-03/a-key-reused-with-other-params-is-a-new-write.patch on 43, 25 by
`a_repeat_gets_its_first_receipt` and 18 by the audit; plants/S-DOOR-03/a-nodes-vault-draws-alike-in-every-life.patch on
18 by `a_nonce_seals_under_a_key_once`. plants/S-COMMIT-02/a-failed-listing-reads-as-no-files.patch is missed on all 61
here too (its case is the door's listing of an actor's files failing, and in this storm it never fails: a scratch count
at 26069ecda, never to land, saw 0 failed listings at the door over the 64 seeds against 1,817 that found no files,
run/logs/storms/listing-trace-waits.log; which fault would fail it, if any the harness draws, is not traced). A plant no
storm reaches is a judge that cannot fail there: this one waits for a storm shape that fails the door's listing.

The audit's second proof of a key conflict (audit.rs `another_writes`): a refusal that reflects the commit's position or
a later one, its reflected position held first to the rebuilt log (S-LOG-02), with another write's receipt at that
position heard at any time. Seed 33 needs it: the move's own write, asked again in the quiet phase, was refused as the
key's conflict before the key-again step's write, which held the key, was heard to commit; red at ee3f26ed4 and green at
282d6454c on one trace (run/logs/storms/two-actions-282d6454c-64.log). A scratch plant that tells a key's conflict as
decided on the log one commit before its last is caught on seed 33 and passes the other 61 clean seeds there; it is not
filed, since no SPEC ID names a reply's reflected position as its decision's (docs/DST-CLAIMS.md; the question is on
run/board.md, Sat 14 Nov, 11:25 am).

scenario=commits_and_logs_hold_through_a_storm seed=28 commit=26069ecda assertion=transition 124963: a_log_has_no_gap () broke at the run's end: teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-control on node 1: its log never read again before the run's end, so what it holds was never judged: teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-control on node 1: its log read back what that node never wrote: this database read back what this process never wrote to it: the committed files under [99, 111, 109, 109, 105, 116, 47] read 4 rows, and 6 were written there (1 log(s) unread in all)
scenario=commits_and_logs_hold_through_a_storm seed=34 commit=26069ecda assertion=transition 38762: a_log_has_no_gap () broke at the run's end: cluster-platform on node 2: its log never read again before the run's end, so what it holds was never judged: cluster-platform on node 2: its log read back what that node never wrote: this database read back what this process never wrote to it: the committed files under [99, 111, 109, 109, 105, 116, 47] read its row 2 under key [99, 111, 109, 109, 105, 116, 47, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 50] with a value this process never wrote there (1 log(s) unread in all)
scenario=commits_and_logs_hold_through_a_storm seed=59 commit=26069ecda assertion=transition 14552: a_log_has_no_gap () broke at the run's end: cluster-platform on node 1: its log never read again before the run's end, so what it holds was never judged: cluster-platform on node 1: its log read back what that node never wrote: this database read back what this process never wrote to it: the committed files under [99, 111, 109, 109, 105, 116, 47] read 1 rows, and 3 were written there (1 log(s) unread in all)

## Nothing installed under the seed's faults

The storm installs its apps through each node's HTTP front, as an operator does: a tenant, its issuer, an app and its
bundle, each a keyed request through production's shell and the one client's tries. Its setup makes one try at the
install path (`SETUP_TRIES`), of up to the seed's drawn number of requests with the start's own pass inside it, under
the seed's faults. If it installs no app it fails "nothing tested: nothing installed under its faults", naming the try,
never a pass. More tries are held for Sesh (`work/dstp-B-suite-setup-tries`; run/held-for-sesh.md in the records).

At these seeds the faults never let the install path through. Seed 13, traced (scratch prints, c91706561 on ws-8, never
pushed): a cluster of 3 nodes, and at each of its six tries' ends at most two up ([3], [3], [1], [1, 3], [1, 3], then
none); partitions fired about 750 to 1,000 times a try (5,110 in all), crash-restarts about 50 a try, and the cluster
platform log's holder changed some 536 times (its owner epoch 145 to 681), over about five hours of simulated time. So
this is decision 179's fault rates, not production. With up to six tries on scratch builds, seeds 13, 16 and 24
installed nothing in six, and 15, 18, 19, 27 and 28 nothing within 45 minutes (run/logs/dstp-B/ in the records).
Since the per-seed draw and the minority cuts (ebffd6aee), seven of the seeds the background checks ran there install nothing, where
17 of the same 27 did at 365411652: 13, 18 and 27 still do, 9, 22 and 34 moved here from the audit's floor, and seed 0
moved here at ebffd6aee ("80 requests, 12 through, 6 still to go", trace 02850e11c5e1ad86), having passed at 28ad08a22,
before the draw and the cuts; no run sets the draw apart from the cuts there. The other 14 install and pass. The seeds
the background checks did not run at ebffd6aee (3, 5-7 and the rest of 0-63) are their continuous run's to name: B's run of the same
traces (c9e357e89) has seed 3 on the audit's floor, with no line here yet.

At 9a6830b89, 34 of seeds 0-63 install nothing, the setup's class, which more tries would meet (`SETUP_TRIES`, held for
Sesh); made-ids draws only once the setup is over, and at a94723abc the 37 seeds that installed nothing had main
12d937200's traces. Of the seeds named here, 8, 25 and 61 install nothing at 9a6830b89, where at ebffd6aee they failed
the audit's floor (below), and 14 passes.

From decision 207 (`work/dstp-B-setup-first`), the storm asks its install path before any fault, as temperd's own storm
starts from ready actors, so no storm seed installs nothing. At 3108a7723 every seed's setup of 0-63 went through with
the seed's faults held, the outside world's seeded failures among them: each request was asked once, but at seed 33,
where 4 of its 147 were asked twice (`SETUP_ASKS_EACH`: two asks of a request in all, the start's own pass among them).
At fd400c4c6, with the outside world's failures still on in the setup, seed 9 asked two adoption reads twice
(DST-FINDINGS 230). The setup now asks each request once (`SETUP_ASKS_EACH` 1): with every fault held, a request not
through on its first ask fails the seed, an adoption's plain read of the status answered not counted (the section
below). The class stays the written schedules': their setups ask the install path under the seed's faults (`Run::start`,
`Run::start_holding`), and their lines here and in 60-dst say so. No schedule's subject is installing under faults: that
is the installs-under-faults storm's, which the reshape design holds and which is not built yet. It must exist before
every written schedule's setup is before its faults, or nothing would ask the install path under faults. The cut-off
schedules (grants_cut_off.rs, DST-FINDINGS 209), whose subject is a grant's window, set up before their faults
(`Run::start_set_up_before_the_faults`, decision 207, Sesh's confirmation of 13 November); the schedules C-09's row
names still ask the install path under them. The storm's lines this section held, at 1be88eb66, are gone with the class.

What the storm's faults reach falls with it (run/logs/dstp-B/setup-first-coverage-3108a7723-vs-e58e930bb.log in the
records): the install path, 98 or 147 requests a seed, now runs with the faults held, so the storm's faulted stretch is
shorter (2.76 million transitions over seeds 0-63 at 3108a7723, against 4.84 million at main e58e930bb, and 0.97
million against 1.77 million over the 30 seeds that installed at main). CrashInCommit lands on 3 seeds against 25,
TornWrite 149 times against 460, Takeover 252 against 914, and the outside world's failures on 41 seeds against 60;
StoreConflict rises, 28 seeds against 15. The focused storms and the installs-under-faults storm win this reach back,
each with a reach floor the lead set from main's numbers; the storm's STEPS stay as they are.

Since task t-v2-dst-setup-first (Sesh and Rita, hub chat, 21 November), every written schedule sets up before its
faults (`Run::start_set_up_before_the_faults`: grants_wait.rs's `run_of` and schedules.rs's five starts, beside
grants_cut_off.rs's and the lists unit's three), and the install path under faults is the installs storm's
(`storm::INSTALLS`, scenario installs_hold_through_a_storm): from its first step, under the seed's faults, its callers'
moves, the seed's schedule and the install path's own install and deploy steps, then the quiet phase holds every
request of the path the faults left to go through, and asks each counter the path installed a make of its own. Over
seeds 0-199 of the change over main 94703e95d (the scenarios binary as `dst` runs it, 16 seeds at once on one
16-CPU Tensorlake sandbox), no scenario of the suite ended "nothing installed under its faults", and the installs storm
passed 199: its seed 117 is red after healing, an adoption of the install path, `Adopted(2, 3)` under its key storm-36,
one of 6 pending, not through within the quiet phase's 109,000 ms (transition 254132), not traced yet. The lists
unit's two scenarios still ended so on 10 seeds there, at main's code before the lists unit's setup-first landed.
At seed 0, CI's smoke (`dst all --seeds 1 --twice`) gave each scenario a trace of its own but two pairs: the lists
unit's two, at main's code before its setup-first, and grants_cut_off.rs's two (890768d2fe9500a2 at main as here),
whose schedules share their setup and their tries' streams up to the race, which none of seed 0's three tries placed
("cut-0-proof's start was told None"). The schedules now fail on their own subject: none placed its race (the race
schedules' placement, task t-v2-dst-races), on seeds where main had them end in setup.

## A plain status read before the adoption (the setup's asks, DST-FINDINGS 230)

The storm's setup asks each request of the install path once, with every fault held, the outside world's seeded failures
among them (`SETUP_ASKS_EACH` 1; it was 2 from decision 207's landing, which let any request a second ask). An
adoption's read is two by its form: a plain read of the status as it is, and, while no node has adopted the deploy, a
wait on the status's change (`?after=`, S-WORK-04); the plain read, answered, is no ask that failed, and the wait is the
read's one ask (`Run::install`). Main 422462e97 with the 2, seeds 0-63, each run until its setup's note
(run/logs/storms/setup-asks-main-422462e97-64.txt in the records, read from each seed's kept stderr): 63 seeds asked
each request once, seed 9 among them (98 asked, 98 through); seed 33 asked 151 and 147 went through. At 693fb4f3f, the 1
on that main with every read counted, seeds 0, 1, 2 and 9 set up as on main, and seed 33 failed its setup on its
teller's adoption read (`Adopted(0, 5)`; run/logs/storms/setup-asks-once-693fb4f3f-c.log). Traced on a scratch print of
every setup answer over 693fb4f3f's setup (abd8209f2, never to land; run/logs/storms/seed33-trace.log): seed 33's 18
adoption reads were all plain reads answered 200, and four of them, the teller's of tenant 0 (transition 6392), tenant
1's counter and waits, and tenant 2's relay, said `"state":"asleep","bundle":null,"adopted_through":null`, the other 14
adopted through the deploy's position 3, asleep or ready. All 18 deploys were answered with `"nodes_confirmed":false`,
and these four reads said no node had adopted the app yet. With the plain read counted as no failed ask (the fix, with
the same print), each one's wait said adopted, and seed 33 set up with 151 requests asked and 147 through, as at main,
and seeds 0, 1, 2 and 9 as before (run/logs/storms/seed33-green.log, scratch 8df89a407 over the fix); each of the four
waits said `"adopted_through":3` and named its bundle, as every adopted app's status did, asleep or ready. So the read
that came back asleep was the setup's first, plain one, which answers the status as it is, not a held read answering
before its change; the 403 the failure named was the last refused key write the path heard, as it should be refused
(`not_allowed`). No seed is red on this: with an adoption's plain read counted as no failed ask, seed 33 sets up as on
main. DST-FINDINGS 230 keeps its one question for Sesh, whether an app no node has adopted yet should name no bundle.

## The storm committed nothing (B, the suite's base)

The audit (scenarios/suite/audit.rs) keeps its strict floor: a storm whose look after the storm holds no receipt to the
bucket fails, since an audit that judged no receipt has shown nothing. At these seeds the storm installed an app but
made only a few moves, and none committed. Traced on scratch 486649b79 (prints over 7f91982b1, never pushed) at seeds 9,
22 and 61, and at seed 0, which then failed so too: each move ended unknown, failed for its runtime, unanswered, refused
by the app's rules or for no such record (seed 9 asked 1 move, seed 61 4, three refused by the policy and one for no
such record, seed 22 9 and seed 0 13). Seeds 8, 14, 25 and 34 are not traced. The fix is the storm's: at least one
committing request after its first install (B's, next).

With requests in flight together (the concurrent front: FLYING 2, 4 or 8 of them at once), this class grows, and it
is still the seed's faults, not a wrong answer (DST-FINDINGS 202). On seeds 0-63 of 619cd9364 on
`work/dstp-B-concurrent-front` (a print over it, never pushed; run/logs/dstp-B/concurrent-green-619cd9364-print-storm-0-63.log
in the records): 23 passed, 13 installed nothing, and 28 held no receipt after the storm, 25 of them among the 37
seeds that had two or more requests in flight, and 3 (8, 20 and 43) among the 17 that drew one, which fail so on main
too with the same traces. Traced at seeds 2 (FLYING 8) and 7 (FLYING 4): every move's shell asks the cluster log and
its tenant's platform log before its record, those asks fail together under the faults for every request in flight,
and the front answers nearly every move 503 before its record is asked (seed 7: 31 of 35, the other 4 401 for callers
with no credential). Each caller tried again under its key for 60 s, by the one client's rule, and none got
through. The quiet phase, which asks each again once the faults stop, does not run once the audit's floor has failed
(mod.rs's `a_storm`), so whether these moves commit then is not shown.

At 1be88eb66, the status draws (B's) on main 545917022, the red lines above are redone, each seed in the class it had at
9a6830b89; seeds 2 and 14, which passed at 9a6830b89, hold no receipt there, as they do at main 545917022 itself, so
main's own moves since took them there, not the status draws. Of seeds 0-63 there 22 passed, 34 installed nothing and 8
held no receipt (2, 9, 14, 34, 36, 37, 51 and 58), seed for seed the ends main 545917022 has; the 34 that install
nothing have main's traces. Seed 6 passes at both (11 receipts there, 7 at main); it held no receipt, at transition
22409, on suite-tenant-auth's run at e60b278ae (covers-e60b278ae.log in the records), a tree with more than main
545917022's. The seeds' runs: run/logs/dstp-B/status-draws-storm-0-63.log in the records.

At 209's head e6c227a86 (main 19faf29d3 merged), storm seeds 9 (trace 9a1534e2f3f8bcc2) and 25 (1533de64bf23f299)
hold no receipt where main 19faf29d3 passes them, and seeds 14 and 46 pass where main holds none: 209 moves every seed
that asks a tenant's log or a grant, and the class is the seed's faults on its moves, as above. Of seeds 0-63, 35 pass
there and 37 at main, 21 on the same trace (run/logs/main-green/209-storm-0-63-e6c227a86-vs-19faf29d3.log in the
records); no other seed changes its class.

The storm's fix (made-ids, B's): a move but a make is drawn on a record the client heard one of its moves commit on, or
on one slot beside those (a record asked of and not heard made, or a fresh one), and a make names a record of its type
no one made yet. At a94723abc, made-ids on main 12d937200, 11 of seeds 0-63 failed so (1, 4, 15, 19, 27, 31, 38, 46, 51,
59 and 63), where main 12d937200 had 16: those and 2, 7, 12, 39 and 40, which passed there. At 9a6830b89, with the door
listing merged, 9 fail so (9, 11, 34, 38, 40, 50, 51, 57 and 59), and seed 2, red so since 823b8a8b7, and seed 1 pass.

Seeds 2 and 27 at main 6d354b0b5, and 2 and 11 at e08bbcb25, failed the audit with "the client heard an answer
reflecting position 0, and ...'s files in the bucket rebuild to no database" (run/audit-13-nov/A-simulator.md in the
records, its finding 11): the audit read a platform log's reply as a record read's. Its fix (12d937200) reads the reply
by its own form; at 12d937200 seeds 2 and 27 hold no receipt instead and seed 11 passes, and at 9a6830b89 seed 2 passes
and seed 27 installs nothing.

At 3108a7723, with the setup before the faults, 26 of seeds 0-63 hold no receipt after the storm (5, 10, 13, 14, 17,
18, 20, 22, 23, 26, 27, 31, 32, 33, 34, 36, 44, 46, 47, 48, 49, 50, 51, 52, 61 and 63), against 8 at main e58e930bb
beside it, whose 34 seeds that installed nothing install there. Of the 26, 19 installed nothing at main, 14, 34, 36
and 51 held no receipt there too, and 23, 33 and 50 passed there; main's other four that held none (2, 9, 37 and 58)
pass. Every one of them installed its apps, and the storm's moves under its faults committed nothing the client heard;
the logs show only `receipts: 0`, and no trace at 3108a7723 is taken, so whether this is DST-FINDINGS 202's class there
is not shown. At fd400c4c6, the outside world's failures still on in the setup, 24 held none. The seeds' runs:
run/logs/dstp-B/setup-first-tip-storm-0-63.log in the records.

At main d200f3060 and ad6cde0d8, seeds 0-15 hold no receipt on 5, 9, 10 and 13 and pass on the other 12, traced with
prints over d200f3060, never landed (run/unit-notes/storm-no-receipt.md and run/logs/storms/no-receipt-* in the
records; seed 10 traced only to its 300 s bound). In 5, 9, 10 and 13 no storm move reached a decision: each try was
dropped, its node's process ending with the request in it, or answered 503 at the door's asks before its record (the
cluster log, the tenant's log, now and then the control actor's pointer read), but one 401 in seed 13 and two record
asks in seed 5 that ended with no reply. Seed 5 was the front's: `Front::send` started an ask's time before `Sim::call`
asked the node's grants and listed the actor's files, so storm-101's record ask, handed on at 592847 ms after passing
every door ask, ended unheard that millisecond and its shell answered `503 {"code":"unknown"}`. From d4a0fd707 an ask's
time runs from the hand-off, as serve's `Node::ask` counts it after `Shell::ask`'s grants ask and listing, and seed 5
passes (trace cb1984ccd6370ef8, 6 receipts; run/logs/storms/front-ask-bound-red-green-d4a0fd707.log in the records,
where of seeds 0-15 only 5 and 6 move, and 6 passes at both); the same ask is answered Applied at position 0
(no-receipt-experiment-seed-5.log, a scratch commit with the same trace). Seeds 9 and 13, and 10 by its partial trace,
are the seed's faults: each draws the crash family (CrashRestart, CrashInCommit, CrashBetweenWrites, NodeLost) at x4
and asks few moves, about 2, 7 and 6 request steps, where seed 8, also at x4 with about 15, and seed 19, at x4 with
about 21, pass; with that family off or at x1, seeds with 2 to 8 request steps pass. In seeds 0-15, passing ones too,
nodes stopped on "S3 startup conditional-write probe failed" 4 to 967 times a seed. In 5, 9 and 13, 121 of 195, 121 of
234 and 72 of 147 of those stops came while a partition cut the node from the bucket, and none of passing seed 11's 83.
The pinned runtime stops a process whose probe gets any answer it does not expect (vendor/temperd ownership's
`probe_result`, and runtime node.rs's exit on `Event::Stopped`), temperd's docs and its own DST restart it as a
supervisor would, and SPEC asks no node to wait in its process, so the stop and the restart are as SPEC and temperd say.
Two things there need a run: the simulator restarts a node with no time between lives, and 22, 14 and 30 of those
stops in 5, 9 and 13 came as a probe write's 2 s ran out while another cut or a full disk held, when the scheduler
advances the clock faster (C-09's scheduling).

scenario=a_storm_holds_every_invariant seed=13 commit=3108a772397ea2225c9aa99cbf186a9d74b01503 assertion=transition 16755: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: AuditCounts { receipts: 0, refusals: 0, reads: 316, claim_nothing: 0, unjudged: 224 }
scenario=a_storm_holds_every_invariant seed=22 commit=3108a772397ea2225c9aa99cbf186a9d74b01503 assertion=transition 49020: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: AuditCounts { receipts: 0, refusals: 0, reads: 536, claim_nothing: 0, unjudged: 348 }
scenario=a_storm_holds_every_invariant seed=33 commit=3108a772397ea2225c9aa99cbf186a9d74b01503 assertion=transition 40206: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: AuditCounts { receipts: 0, refusals: 0, reads: 737, claim_nothing: 0, unjudged: 445 }
scenario=a_storm_holds_every_invariant seed=34 commit=3108a772397ea2225c9aa99cbf186a9d74b01503 assertion=transition 23587: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: AuditCounts { receipts: 0, refusals: 0, reads: 507, claim_nothing: 0, unjudged: 330 }
scenario=a_storm_holds_every_invariant seed=61 commit=3108a772397ea2225c9aa99cbf186a9d74b01503 assertion=transition 19035: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: AuditCounts { receipts: 0, refusals: 0, reads: 494, claim_nothing: 0, unjudged: 320 }
scenario=a_storm_holds_every_invariant seed=9 commit=d4a0fd707948bc8b49ff670a7ddb343c3edef3b3 assertion=transition 23556: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: AuditCounts { receipts: 0, refusals: 0, reads: 338, claim_nothing: 0, unjudged: 243 }
scenario=a_storm_holds_every_invariant seed=10 commit=d4a0fd707948bc8b49ff670a7ddb343c3edef3b3 assertion=transition 51899: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: AuditCounts { receipts: 0, refusals: 0, reads: 541, claim_nothing: 0, unjudged: 360 }

## A tell's resend past its destination's keys window (DST-FINDINGS 228)

At fd400c4c6 (decision 207's setup before the faults), storm seed 4 failed `effects_run_after_the_commit` (S-WORK-07):
a tell's second attempt to `brief` began 12,106 ms after the first look that saw its asking commit, past the 10,000 ms
its target keeps keys. At its base, status draws c28a0cf2e, the seed passed with 19 receipts, and at 3108a7723 it
passes with 20. Not traced here (the lead's tracer has it); DST-FINDINGS 228 says what the judge saw.

At 3108a7723 storm seed 55 fails so, trace 6ddb58fcd3d75c3a: a tell's third attempt to `brief` began 10,547 ms after the
first look that saw its asking commit, on a clock with no skew, past the 10,000 ms its target keeps keys. At main
e58e930bb the seed installed nothing. Not traced here; the lead passes it to 228's fixer.

scenario=a_storm_holds_every_invariant seed=55 commit=3108a772397ea2225c9aa99cbf186a9d74b01503 assertion=transition 57357: effects_run_after_the_commit (S-WORK-07) broke: the outside world heard attempt 3 of td48f3ce7a954f0458dbd04ed6106a417-a3d92be969ed8b3ed50740072bc68abda-Tell-t111's effect 3f3acf3feaf51b786af15b8424d3942bbdad50cc4e5ed52c7dedd99ef02f83a0 to brief, begun no earlier than its 1000 ms deadline before: 10547 ms, on a clock with no skew, after the first look that saw its asking commit as the bucket holds it: past the 10000 ms its target keeps keys (or the dedup window)

At 209's head, work/main-green-209 @ 37a9ab457 (209 on main a77e60e32: the grants' and tenant log's windows counted from
the ask, decision 210), each seed run alone as `temper-v2 dst` runs one (opt-level 2, `env -i`, an empty directory), two
runs break on the effects judge (records: run/logs/main-green/209-storm-0-63-37a9ab457-vs-a77e60e32.log and
209-green-and-handbreak-37a9ab457.log):

a_storm_holds_every_invariant seed 45 (trace 9f7e2408826ea818): transition 125309: effects_run_after_the_commit (S-WORK-07) broke: the outside world heard attempt 3 of tc26797726ef2b8f45b31cad3db72bf11-a0baf36da0a8823162aa310707dc9c04c-Tell-t105's effect dc404fdefaaf8b8b... to brief, begun no earlier than its 1000 ms deadline before: 10186 ms, on a clock with no skew, after the first look that saw its asking commit

a_grant_revoked_while_its_holder_is_cut_off seed 5 (trace 3b1c724547dc5584): transition 46419: effects_run_after_the_commit (S-WORK-07) broke: the outside world heard attempt 2 of t477862f94645b399ad82be029b0f462d-acaca4f7d71918bc33262362056950926-Tell-t463's effect 09b5abc0f0fca171... to brief, begun no earlier than its 1000 ms deadline before: 10088 ms, on a clock with no skew, after the first look that saw its asking commit as the bucket holds it: past the 10000 ms its target keeps keys (or the dedup window)

Main a77e60e32's seeds 0-63 show no such break; seed 45 passes there on another trace, since 209 moves every seed that
asks a tenant's log or a grant. Both are DST-FINDINGS 228's class (the lead's reading, 14 November): a resend the host
sends past its target's keys window, since the window is checked only at the start's commit and the go-ahead came late.
It is the effect worker's, not the grants' window, and does not block 209. 228's fix is to turn both traces green.

At 209's final head, e6c227a86 (main 19faf29d3, setup-first, merged), storm seeds 15 and 40 fail so where main
19faf29d3 passes them, and seed 45 passes at both (run/logs/main-green/209-storm-0-63-e6c227a86-vs-19faf29d3.log in the
records): seed 15 (trace 959681e6676e56fa) a tell's attempt 2 to `brief` begun 10,949 ms after the first look that saw
its asking commit, seed 40 (trace 6522836c0e282eb4) attempt 3 at 10,231 ms, each on a clock with no skew, past the
10,000 ms its target keeps keys. The first cut-off schedule's seed 5 places no race there and passes the effects judge.

## A failed answer held against a commit a later try made (the audit's, DST-FINDINGS 229)

At fd400c4c6 storm seed 38 fails the audit's rule B: a wait's open under storm-102 was told `Failed { code: Store }`,
and the bucket holds its move applied at position 0. Traced (the lead's seed-38 tracer): production answered right,
three tries failing on node 1's full disk and rolling back with nothing committed, and a fourth, told `Unknown`, making
the commit, which a fifth was told `Replayed`; the audit's `made_later` names a commit's maker only when it was told
`Applied`. DST-FINDINGS 229 (Part 2); the judge's fix is its own landing (decision 208), whose log runs fd400c4c6's
tree with and without it. At c28a0cf2e the seed passed with 2 receipts, and at 3108a7723 it passes with 19; the line
below is fd400c4c6's, where it was red.

The judge's fix (task t-v2-dst-seams, v2-baseline): each run names the client's call it serves, and rule B excuses a
commit only when every run that wrote the bucket's row there served a later ask's call under the key (DST-FINDINGS
229, "Fixed"). Its plant is plants/S-COMMIT-02/its-own-try-told-failed-after-it-applied.patch.

scenario=a_storm_holds_every_invariant seed=38 commit=fd400c4c6882ef5210642043463c12a89471cca6 assertion=transition 13734: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-r6: the client heard storm-102 refused or failed, and the bucket holds its move applied at 0: Failed { code: Store, reflects: Reflects { actor: "teaca29d548843eae4646f3be4859ff31-afa17baaed1e118a5fd67fec683635861-Wait-r6", position: None } }

## A move no node showed again (`grants_reach_in_time` at the run's end)

At a94723abc (made-ids on main 12d937200) seed 33 failed at the run's end, where main 12d937200 passed it with 15
receipts: `grants_reach_in_time` (inv_grants.rs) kept a move it never judged, a desk's open (Desk-r0) answered by node 2
naming position 0 of the desk's log. Traced by main-green at a94723abc (scratch prints, scratch/main-green-trace33 at
000164483, never to land): position 0 was in the log of the desk's holder, node 3; then node 3 stopped holding the desk,
and for the last 573 looks no node held Desk-r0 or its app's control actor, while the bucket held the desk's log. So the
move stayed not shown (`Unread::NotShown`), and `at_the_end` passes over only a move first taken up at the last two
looks. No production fault: the judge has no look at a log no node holds. Its fix is the judge's (main-green's): at the
run's end, judge such a move against the bucket's confirmed log, rebuilt as the audit's look after the quiet phase
rebuilds it, which judges more, not less. At 9a6830b89, with the door listing's draws, seed 33 passes (12 receipts), so
this class has no seed of 0-63 there.

scenario=a_storm_holds_every_invariant seed=33 commit=a94723abc620125799ff06141b86461b1cc3e93c assertion=transition 78744: grants_reach_in_time () broke at the run's end: tf3599d8fca3e7ae5df18367b81649965-a4e637b8bf2206f644f24d12ed0ea4ffb-Desk-r0 answered by node 2 (open_desk by Principal { kind: Person, id: OpaqueId(96a945e7b1bd41472d97964111d5ce67c65b4224d723ef40bc584b88f90e4ca1, 64), acting_for: None, agent_kind: None }) was never judged before the run's end: no node that decided or holds tf3599d8fca3e7ae5df18367b81649965-a4e637b8bf2206f644f24d12ed0ea4ffb-Desk-r0 shows its log as far as position 0, which its reply names (1 move(s) unjudged in all)

## A keyed resend of a first bundle that had deployed was refused (DST-FINDINGS 198, owners-kernel's)

The maker's `POST /apps/<app>/bundles` deployed on its first try, whose answer was lost when the caller's node died; its
resend under the same key was told `403 {"code":"not_allowed"}`, because temper-api asks the policy now served
(`MayPropose`) before it reads the pointer. The storm's setup fails a run on any refusal of an install request. The
written schedules' setup at seed 0, which goes on until a counter is installed, meets it too. Seen, after owners out was
merged, at 16 storm seeds of 0-63 at bdfbd3d2b (5, 7, 9, 14, 17, 21, 23, 26, 33, 35, 37, 40, 42, 43, 45 and 57) and at
both schedules' seed 0 (the schedules' pre-push at bdfbd3d2b); traced on seed 9 (DST-FINDINGS 198). owners-kernel's
fix (3b1074f1a) lands after this, and the full run at the landed commit names its seeds.

A gap this shows: no invariant judges the front's answer to a keyed request against what its key committed. The audit's
rule B (a refused or failed write committed nothing, S-COMMIT-02) reads the client's asks of records, and the front's
HTTP answers to control and platform writes are not among them. That is the storm's next step (front-moves: the front's
answers as the client's), after which rule B can judge them.

## The written schedules' placement (a2-placement's)

At seed 1 both schedules install their counter in their setup's first try and then fail to place their race: "in 3
tries, none placed its race" (pre-push at bdfbd3d2b, at opt-level 0). On main they fail at seed 1 too, another way. No
red line of these is here yet: the full run at the landed commit gives them. Stream a2-placement's branch fixes
placement and merges this.

two_writes_to_one_record_from_two_nodes_at_once (B's, with the concurrent front) fails the same way at f364c90c2's
after-each-landing run, at its seeds 0-2: seed 0 installed nothing, and at seeds 1 and 2 none of its 3 tries placed its
race, the last "c-two-2's start was told None", as both older schedules' seed 1 there. It says "nothing tested" when
its race isn't placed, never a pass.

a_wait_settled_before_its_timer joins them at seed 1 after sim-vault-2's landing A (23829527e), whose install path asks
two more requests of each made app after Whom and so can move a storm start's draws: the background checks'
after-each-landing run at 63b44c207 says "in 3 tries, none placed its race; the last: w-settled-2's open was told None:
nothing tested", where bcd3888a7 had seed 1 green and seeds 0 and 2 red. Which change moved it is not shown: the
platform's vault route (owners-kernel's) landed in the same span, and no run between them splits the two. It is the
placement class above, not a broken promise (the lead, 12 November).

## Slow seeds

At opt-level 0 a seed whose setup installs nothing is slow, since each install request runs the client's whole holds
under faults: at 365411652, seed 51 took about an hour (501,872 transitions) and seed 15 about 48 minutes (632,016
transitions, 40 requests), seed 39 about half an hour.

Seed 44: no ending within two hours at 365411652 (stopped at 2 h 0 min, which the dst tool counts as a crash, not red).
A timed run of it on a scratch build whose setup took up to six tries (7294eed5a on ws-9, never pushed; its log,
run/logs/dstp-B/seed-44-timed-7294eed5a.log in the records, stops at 34 minutes, when the workspace was needed) shows
where that run's time went, and it is no loop: 34 minutes all in setup, one or two of five nodes up, 35,804 s simulated,
587 asks heard, and each 40,000 looks of the judge slower than the last (114, 269, 424 and 584 s), since the invariants
judge every heard ask at every look: door_holds took 1,024 s of 2,020, a_later_answer_sees_a_receipt 574 s and
no_tenant_crossed 210 s. So it is the draw, as above, and a per-look cost of the invariants that grows with what was
heard.

## An index's folded rows (`no_tenant_crossed`'s commits, task t-v2-dst-liveness)

Since every storm's quiet phase asks again each storm write whose caller was told nothing (3d43b8483), the storm of
every invariant's seed 19 fails `no_tenant_crossed` on an app's index actor: its commit names a tenant no request sent
to the index named. The request was a person of another tenant naming this one (callers_across.rs
`AnotherTenantsPersonNamingThis`, told 503 under the faults and asked again in the quiet phase); its record's own
commit carries that tenant's id as the request gave it, and is judged by that request. The index takes its rows by
its node's feed from its own app's records (S-READ-04: `IndexFeed` and the catch-up pass in temper-host's
node_task), asks that are not the one client's and commits no message caused, so the judge's `commits` held the
row it folded to none of the paths it knows, and broke. v2-index2 read the feed's code and found no row an index takes
but its own app's records' (Forum a Forum post). The red is the judge's, not production's. Run as `temper-v2
dst a_storm_holds_every_invariant --seed 19 --seeds 1` on a 16-CPU Tensorlake sandbox, at main 3d43b8483:

scenario=a_storm_holds_every_invariant seed=19 commit=3d43b848332027b317d90b693db7c85ed26bf6f0 assertion=transition 56091: no_tenant_crossed () broke: td48f3ce7a954f0458dbd04ed6106a417-a9cc59f2d4527bf5fc9a37d2ddbcaf51a-index on node 3: its commit at 2 names tenant eaca29d548843eae4646f3be4859ff31, which no request sent to it, its name or a message it took named, and it is tenant d48f3ce7a954f0458dbd04ed6106a417's

Green: `commits` holds an app's index to its app's records together (`Carried::folded_into`): a tenant an index row
names is one some row kept of another actor of its app names, on any node, and nothing else, so a row folded from
another app's records, or one no record's kept rows name, still breaks it. The same push gives `answers` the path
`commits` had: an answer may name a tenant a request the client sent that actor up to it named, a request's text the
actor holds coming back in a later answer; tenants storm seed 100, unmasked by the first fix, broke there on a
runner's answer naming the desk an earlier move gave it. With both, seed 19 above passes, and over seeds 0-199 on one
16-CPU Tensorlake sandbox at main 3d43b8483 with the fix, the tenants storm passed 200, where 190 did at main
94703e95d (9 broke on an index's commit, 1 on policy_holds), and the storm of every invariant 199: its seed 198 fails
on a module call with no journaled outcome after healing, which no run before main's tip held.

## The node keeps no vault (sim-vault, S-DOOR-03)

At 4ac4a967e the storm has one outside world with the operator's store and tells each node of its vault and root key, but
no simulated node keeps a vault: the front's shell says it keeps none, so a person's write of their own per-user key is
never sealed and is answered 503 under its key every time, and the install path never goes through. From the scenarios
binary that `temper-v2 dst` runs, at that commit, on ws-3 (opt-level 0, `env -i`, an empty directory):

scenario=a_storm_holds_every_invariant seed=3 commit=4ac4a967eb0a4db7ed4d1d48bae4e53de49f02d8 assertion=transition 41192: a request of the install path the storm left with no answer had not gone through within 193000 ms, the faults stopped
scenario=a_storm_holds_every_invariant seed=5 commit=4ac4a967eb0a4db7ed4d1d48bae4e53de49f02d8 assertion=transition 17488: a request of the install path the storm left with no answer had not gone through within 193000 ms, the faults stopped

At that commit the storm gave `Options::outside`, which turns the simulator's seam on; a later commit (ebb8a3cf6) gives
the vault the store's world itself, so the seam stays off, as serve runs its node. Neither red's cause is the seam: no
node kept a vault. Seed 3 passes at ebb8a3cf6 (trace 2dc25ce9a386ed2c), where each node's life keeps the production vault and
the shell carries out on it. On the base this branch had then (744ad35ca, before 198's fix 43ec1e0c7), seeds 0 and 1
at eede64c9c and seeds 2 and 5 at ebb8a3cf6 ended on `POST /apps/<id>/bundles was refused: 403` (DST-FINDINGS 198, as B
read it), and seed 4 installs nothing (the draw, above), so none of those counts here. After main 28ad08a22 was merged
(12feef44d), seed 3 passes (trace 6e3c763e128bf811) and seed 0 ends on the audit floor ("its look after the storm held no
receipt to the bucket"), the kind "The storm committed nothing" above; seeds 1, 2, 4 and 5 were not run there.
After main f364c90c2 (module calls and the concurrent front) was merged, seed 3 ends on that audit floor too (trace
86128eada474460d), as main f364c90c2 does on its own (trace f669df5e37758357; B, ws-9): seed 3 draws FLYING=4, which
is DST-FINDINGS 202's class above. Seed 0 there passes the setup with the vault and ends on the audit floor, where main's
installs nothing. So no seed of these stands as the vault's own red or green after that merge; the one red-then-green is
seed 3 at 4ac4a967e and 12feef44d.

## A made app with no data key on the store (`made_keys_in_the_table` at the run's end; clock-back's, DST-FINDINGS 227, replayed, whether a bug open)

`a_commit_after_its_new_holders_clock_steps_back` seed 2 placed its race and then failed at the run's end on another
invariant. This is the scenarios binary's line, run as `temper-v2 dst` runs it (opt-level 2, `env -i`, an empty
directory), at 1fd15f4e6, whose tree is the clock-back schedule's at c1d3c8b0c (records:
run/logs/clock-back/clock-back-clean-and-planted-1fd15f4e6.log), trace 0a9b6fecffc5e362:

a_commit_after_its_new_holders_clock_steps_back seed 2: transition 17314: made_keys_in_the_table () broke at the run's end: the app t124b1606ae8ba24fce646592a1506a6d-a817f9f16c50bfa575fc7386e2c991657-control made at 4 of t124b1606ae8ba24fce646592a1506a6d-platform has no data key on the store: nothing holds /suite-cluster/keys/t124b1606ae8ba24fce646592a1506a6d-a817f9f16c50bfa575fc7386e2c991657-/app, so nothing sealed under it opens anywhere

The client heard an app made at position 4 of its tenant's platform log, and at the run's end the operator's store
holds no data key for that app (S-DOOR-03: a made app's key is in the key table). It is a red of its own, not the
schedule's race: `commit_time_moves_only_forward` passed the placed commit on that seed, and seeds 6, 16 and 19, which
placed the same race, pass. The replay below gives the course of events; whether it is a bug is open (DST-FINDINGS 227).

Replayed at abf3c24ac (b6d39fa39 with prints never landed), seed 2, trace 87c59873ab413c08, transition 50612, another
trace than the 0a9b6fecffc5e362 above; the same trace comes without the prints at 26951de46, b6d39fa39's tree
(DST-FINDINGS 227 says how). The platform log answered the make Applied at 4 for two callers' requests. The store heard
one GET for the app's key and no PUT, and each caller was told 503. Nothing asked the make again after caller 92's
ask. Read from the code, not seen: the suite's quiet phase sends such a request again under its key (quiet.rs
`settle`), and the schedules in schedules.rs end with none.

## The inherited-fire schedule places no race yet (log-position's)

a_fire_on_the_rows_a_new_holder_inherited (schedules.rs) never placed its race at its first commits: on the scenarios
binary run alone (`env -i`, an empty directory, opt-level 0, by run/ws-run on ws-7, ws-3 and ws-8), at 0f78f2707 (three
pokes, three tries) for seeds 0-43 and at 7fdd03bd4 (one poke, twelve tries) for seeds 1, 7, 12 and 44-88, none of the
70 runs that ended (68 seeds) passed. Most ended "nothing tested: nothing installed under its faults ... installed no
waits" (the storm's own setup, above): the waits were installed on 8 of them (1, 7, 12, 45, 46, 56, 63, 86). On those,
every try said "the takeover wasn't placed: w-moved-<n>'s open (or poke) under <key> was told None", or, at 56 and 86,
"node not booted" (its own crash of a node an earlier try had crashed, fixed at ff783d1cb, which stops only a running
holder and brings it back after each try). A scratch run that printed the front's answers (fd9020f23, never pushed,
ws-3) saw 24 of 26 of the waits' asks at seeds 7 and 12 answered `503 {"code":"unavailable"}`, each costing a try about
60 s of the clock, against a lapse due 30 s after its open: the "first ask after a reboot" class of DST-FINDINGS 202. No
red line of it is here: no `temper-v2 dst` run of it is recorded, and its race not placed is no broken promise. Its
seeds wait on the waits answering in the suite (B's made-ids fix, or a2-placement's placement).

## What the door listing costs two seeds (sim-honesty's)

From work/sim-door-listing (f8bd81ddf) on, a simulated node's door keeps production's `WithFiles` (`Node::has_files`'s
rule, now in `temperd_execution::facts`), so it lists no actor its life has seen a file of, where it listed on every
ask before. Each listing it no longer makes is a bucket request the seed's faults no longer meet, and the draws move
with them, so a seed's run is another run. On the storm's 15 background seeds at 12d937200, nothing installed went from
12 seeds to 9 (VENDORED.md's facts row has the numbers). Two seeds do worse, and nothing that judges changed for it:
- `a_storm_holds_every_invariant` seed 27: before, at 12d937200 with stderr-only measure prints (ca0f6ce06, never
  landed; its trace is the background's at 6d354b0b5), it installed one app and ended at transition 63732 on the
  audit's "held no receipt to the bucket", trace 32dfa4461334afe0. After (1f2ca4ff3, the same prints on f8bd81ddf) it
  installs nothing: trace fc9f143912327c70, transition 126888, "nothing tested: nothing installed under its faults:
  seed 27's setup made 1 tries at the install path, each of up to 160 requests".
- `a_wait_settled_before_its_timer` seed 1: before, at ca0f6ce06, it passes, trace bb81acab36d75e11. After, it
  installs no waits: trace 38ae0a656bf54513, transition 309631, "nothing tested: nothing installed under its faults:
  seed 1's setup made 1 tries at the install path, each of up to 80 requests, and installed no waits through the
  front", at 1f2ca4ff3, and the same at 4b854e94b, b87060c43 and 4cff306fb, the three items after it.
  `a_fire_on_the_rows_a_new_holder_inherited` seed 1 sets up the same waits by the same draws, so it ends the same
  way after (38ae0a656bf54513), where before it installed them and ended "in 12 tries, none placed its race"
  (91fc1b8e4c6d8393, transition 197201).
Both are red as "Nothing installed under the seed's faults" above is red: the run tested nothing, and says so.

## Ends paired by their bytes (call-id-pairing's, audit A row 16, DST-FINDINGS 222)

Until 924825f34 the storm's client (`Judge::heard`) paired each end with an ask by the ask's actor and bytes, then the
node the end came back to, then the earliest sent. 002d824c9 held that pairing against the call each ask went as
(`Sim::call` and `Sim::send` say the call's id from then on) and failed the run where they differed. On audit A's 15
seeds, at main 029f2f542, it failed on four (run/logs/call-id-pairing/row16-redgreen-924825f34.log in the records):
- `a_storm_holds_every_invariant` seed 1: "transition 22655: the client paired the end of call 552, which ask 311 went
  as, with ask 310, by its actor and bytes", trace b4d758592116de00.
- seed 2: call 745 (ask 545's) with ask 544, transition 24391, trace 9e10528338af2158.
- seed 5: call 1335 (ask 425's) with ask 426, transition 62606, trace 260cf9e589a4fb8b.
- seed 9: call 121 (ask 49's) with ask 50, trace a621435601cf0577.
924825f34 pairs by the call's id. Seeds 5 and 9 then end as at main, with main's traces (efbe9e70aadda1c6, "nothing
tested", and 145d963159ede393, the audit's "no receipt to the bucket"). Seed 1 passes at main (dc02c6d65100dd21) and
with the fix (a27390af0fb3fbf9). Seed 2 fails the audit's floor at main (e645aa884212e2f1, transition 32078) and with the
fix (ac3e435fd1a81750, transition 33341). The other 11 seeds give the same trace at 002d824c9 and 924825f34.

The rule-11 review of 80e06f572 (run/reviews/work-call-id-pairing-80e06f572.md, must-fix 1) found by reading that an
end heard while its own ask was being sent went onto the transition's ends only once the call's id came back, behind
ends heard after it, so the heard log could leave the order its ends were heard in, which inv_durable holds. 80e144136
failed the run where that happened; on the same 15 seeds, with main 942707b50 merged, it happened on none
(run/logs/call-id-pairing/row16-order-redgreen-8fb3d1f7d.log in the records), so no run here shows it. From 8fb3d1f7d an
end goes in by the moment it was heard, and the 15 seeds give the same trace there as at 80e144136.

## Serve's nonces and serve's order of grants asks (call-id-pairing's, audit A row 6, DST-FINDINGS 224)

From the change after fa243372b, the front's shells take each nonce from `temper_host::request_nonce`, as serve's do,
and a node asks its grants as serve's does: `before_a_request` once as each request begins (`Sim::before_a_request`),
`before_asking` before each ask through the door, nothing before an ask of a log. The nonces seal other bytes, so every
seed's trace moves. On audit A's 15 seeds the endings keep their kinds: seed 1 passes, seeds 0, 3, 5, 8, 13, 18, 22, 25,
27 and 61 install nothing, and seeds 2, 9, 14 and 34 fail the audit's floor, seed 2 at transition 29211 where it was
33341 and seed 14 at 25946 where it was 26246 (run/logs/call-id-pairing/row6-before-after-3863218e3.log in the records).

## The effects judge read a log's tail row as a commit (inv_outside's, triage-storm54; fixed at 1f927ceee)

From the tenant-window landing (036447c3e: decision 200's 10 s window, finding 202's step 2) to 14d8963e0, the
storm's seed 54 ended at transition 32351 on effects_run_after_the_commit (S-WORK-07): "...-Tell-t87 in the bucket:
row 33 does not decode: ... a commit row's schema version". The red was the judge's, not production's. It is fixed at
1f927ceee, where the effects judges read the bucket's commit rows only.

- The writer. Row 33 is that actor's `tail-from` row. The kernel's one commit path (`append_commit` in
  crates/temper-kernel/src/commit.rs) stores it by `read_models::store_rows_of`, in the commit's own transaction, at
  every 32nd position (LOG_TAIL_COMMITS, S-CLUSTER-06), beside the commits under `commit/`. It holds a position's 8
  bytes and no schema version, as read_models.rs writes it.
- The reader. Before 1f927ceee, inv_outside's `decode` read each row it was handed as a CommitRecord. A node's rows
  reach it held to LOG_PREFIX already (`Observed::log_rows`). Its five reads of the bucket handed it every row the
  bucket rebuilds to: four in effects_run_after_the_commit (`open_holders`, a holder's look, `rebuilt` and the run's
  end) and one in effects_that_may_repeat_say_so's end. Those rows (`Observed::bucket_rows`, and `Snapshot::rebuilt`
  at the end) are temperd's `replay::restorable_rows`: every row of the actor's `_temperd_kv`, in key order. So once
  a log holds position 32, its rows are `commit/00000000000000000000` to `commit/00000000000000000032`, and then
  `tail-from` at row 33. The audit's `log_of`, inv_grants' `confirmed` and inv_reads' end look read the same rows and
  keep only LOG_PREFIX's.
- The row as read. On a scratch build of 9dd4631e2 whose error names the row (never pushed), seed 54 fails at the
  same transition with the same trace: key "tail-from", value 8 bytes [00, 00, 00, 00, 00, 00, 00, 20] (position 32),
  34 rows, the last three keys "commit/00000000000000000031", "commit/00000000000000000032" and "tail-from".
- The fix. 1f927ceee sends the five bucket reads through `bucket_log`, which keeps the rows under LOG_PREFIX and
  decodes those, as `Observed::log_rows` reads a node's log and as the audit, inv_grants and inv_reads read these same
  bucket rows. These judges judge commits, and `tail-from` is no commit. A row under LOG_PREFIX that does not decode
  still breaks them.

The landing did not bring the bug in: `decode` read the bucket's rows the same way at 517d092e6. It moved seed 54's
run onto a bucket read of Tell-t87's log past position 32. The old judge broke on any bucket read of an actor asking
effects whose log had reached position 32, so it passed a seed only where no such read came. Seed 54 alone (`env -i`,
an empty directory, opt-level 0), on main's commits, in one run on ws-7 through run/ws-run
(run/logs/triage-storm54/r1-9dd4631e2-run.log in the records):
- passes at 517d092e6 (trace df3959eda2200135); at e24179bf4 (the door listing), d9e3fab7a and 96ad8e0bf
  (5e9e173febf06f9f); at 8f0cbdd87, after inv_outside's starts and finding 211's fix (713c4414ada1f6cc); and at
  2f229acfe and ae2a7d481 (ffa8e6c24b919a8a);
- fails as above at 036447c3e (1f0338a419404340), and at 9dd4631e2 with the same trace.
At main 14d8963e0, `temper-v2 dst` on ws-8 failed seed 54 with that same assertion at transition 32351, trace
8a609823c6ff1125 (run/logs/triage-storm54/dst54-14d8963e0-run.log in the records). Its red line is not kept here: this
push fixes the class, and on main seed 54 no longer reads Tell-t87's log from the bucket past position 32.

Red, then green, the storm's binary run alone as above at opt-level 1, by run/ws-run on ws-7, one log each (in the
records, run/logs/triage-storm54/). Each trace is the named commit's: serve's nonces (the section above) moved every
seed's trace on main after them, and inv_outside.rs is the same there as at 2ab2ae1e6.
- Seed 54 (rg2-1f927ceee-run.log). At 14d8963e0 it fails as above, trace 8a609823c6ff1125, the trace `temper-v2 dst`
  gave there at opt-level 2. With inv_outside.rs as 1f927ceee holds it, on 14d8963e0, it passes, trace
  6664114a840014c7: effects_run_after_the_commit judged 11 effects, 12 attempts and 6 outcomes over 86 bucket
  rebuilds, and effects_that_may_repeat_say_so 11 effects' labels and 14 attempts and queries. That is the fix's own
  file: inv_outside.rs is the same at 14d8963e0 and at 2ab2ae1e6, the fix's base on main (1f927ceee's grandparent;
  the commit between changes only RED.md). At 2ab2ae1e6 seed 54 no longer reads Tell-t87's log from the bucket past
  position 32, and it passes there and at 1f927ceee with one trace, c7af8dc67cfa321b. Its run moved between
  14d8963e0 and 2ab2ae1e6, where the storm's pairing of ends by call id (DST-FINDINGS 222) and job 4's seed answers
  landed; which of them moved it was not bisected.
- Seeds 0-63 at 2ab2ae1e6 and at 1f927ceee (rg-1f927ceee-run.log: audit A's 15 and 54; rg2-1f927ceee-run.log: the
  other 48). All 64 give the same trace and the same end at both, and the effects judges' counts are the same at both
  on each of the 17 that pass: 11 effects judged on seed 54, 25 on 16, 40 on 23, 47 on 35 and 12 on 37, and none on
  the other 12. 34 seeds install nothing and 13 hold no receipt to the bucket, as above. At 2ab2ae1e6 no seed failed
  on a row that does not decode, so none read a `tail-from` row there.
- Seed 16 with plants/S-AUTH-02/the-tenant-header-names-the-tenant.patch, at f78996eb0 (rg3-seed16-plant-run.log).
  The second plant writer met this class there, at 61de4d1e2: f78996eb0 with three plant files added. With the old
  judge it fails at transition 59856, "...-Tell-t82 in the bucket: row 33 does not decode: ... a commit row's schema
  version", trace 12b8f5a66e0e82c3. With the plant and 1f927ceee's inv_outside.rs it passes, trace 7c0e5644133ebc55,
  with effects_run_after_the_commit judging 25 effects. So on seed 16 it was this class that failed the planted run,
  not a_caller_acts_in_its_issuers_tenant, which passes there having judged 1149 asks, 1 try naming another tenant.
  Without the plant, seed 16 passes there under either judge, trace f06814e0f5b50b65.

## A life begun where its last life began (DST-FINDINGS 233)

`a_life_begun_where_its_last_life_began` (schedules.rs) and its judge, `a_nonce_seals_under_a_key_once` (inv_nonces.rs),
were written over code that already existed, after the serve-draws reviews named it (run/reviews/work-serve-draws-*.md in
the records). Red at 97187c84e, the two of them alone on main d72520d1d, in a form of the schedule that set up its apps
before its faults, run as `temper-v2 dst` runs a seed (`env -i`, an empty directory), seeds 0-23 at opt-level 1 on ws-3
and ws-4 (run/logs/boot-draws/rg6-*-97187c84e-00d3c21d1.log in the records):
- seed 2, transition 14019, trace 07c522257d359e8e: "a_nonce_seals_under_a_key_once (S-DOOR-03) broke: the store was
  sent two sealings under the data key of teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-/app that
  hold one nonce, cbad4ef834f5ed92cba3700d: .../app/life_0_first/22 and then .../app/life_0_second/23, whose bytes
  differ, so each value can be read from the other";
- seed 3, transition 31583, trace 7e8686ac531f1dd5: the same, at `life_10_first`/31 and `life_10_second`/32.

Green at 00d3c21d1, the fix on that commit: seeds 2 and 3 pass (30e55285407c2a91, 89ffd6f2b7dfffdf), each with its race
placed; seeds 4 and 16 placed it and passed in both builds.

That form's set-up-before-the-faults start (an entry in checks/dst-guards/guards.py's HELD_ENDS) and its writes asked for
as long as a lease were named by their delta review (run/reviews/work-boot-draws-delta-edb35f6f3-488916566.md) and wait
for Sesh (run/held-for-sesh.md). The form that lands sets up under the seed's faults, as the other written schedules do,
and asks each write up to `TRIES` times. At 5068c5c26 it placed the race on seed 2 of 0-15 and passed there, and 13 of
those seeds installed nothing under their faults (run/logs/boot-draws/tip-5068c5c26.log). Its plant,
plants/S-DOOR-03/a-nodes-vault-draws-alike-in-every-life.patch, on 5068c5c26 fails every seed of 0-15 on this judge, in
their setups, where nodes restart under the faults and every life of a node then draws alike
(run/logs/boot-draws/plant-5068c5c26.log).

In the background checks' after-each-landing 60-dst at 08325faba (and at 1c563c3e3), both holding 918d8fba9, seeds 0
and 1 of 0-2 end "nothing tested: nothing installed under its faults", the class of "Nothing installed under the seed's
faults" above, which the other written schedules that set up under faults share, and seed 2 passes, its race placed
and judged by `a_nonce_seals_under_a_key_once` and `values_sealed_at_their_version`. That is what this schedule does
from 5068c5c26 until its set-up-before-the-faults start, held for Sesh, lands, as the cut-off schedules' does.

## The tenants and sign-in storm (decision 208's storm 4, 7d; work/storm-tenants)

`tenants_and_sign_in_hold_through_a_storm` installs the relay and the ledger in each of two or three tenants, two or
three people each, before its faults. Its grant step gives and takes the ledger's clerk role, which the ledger's policy
lets post an entry, and every move of an entry is decided by a policy that reads a grant, so it is the one storm where
`grants_reach_in_time` can fail (audit row 12, run/audit-14-nov/dst-recheck.md in the records). One post in two is
asked by the person the client last heard given or taken the clerk role there (`BY_A_CLERK_ONE_IN`), and one heard
change of that role in two is followed by time past the grants' window and that person's post (`CLERK_POSTS_ONE_IN`,
`CLERK_WAIT_MS`).

Seeds 0-63 at b41c850d7 (main 1a02bacbc merged), opt-level 1, 300 s each, on ws-2
(run/logs/storms/tenants-b41c850d7-64.log in the records): 62 pass, the longest in 98 s, and 42 and 53 fail
`policy_holds` (below). Its 26 reach floors hold (reach-tenants-b41c850d7-64.txt), set by the rule from seeds 0-31's
counts (reach-tenants-b41c850d7-0-31.txt). `grants_reach_in_time` judged moves under a policy that reads a grant on all
62 (2,219 in all), `grants_held_as_told` gives and takes on 50. No seed is red on DST-FINDINGS 179 or 181, which
inv_grants' header expects once a grant changes a decision.

Its plants on the 62 clean seeds (the same log): plants/S-POLICY-04/a-grants-window-four-times-as-long.patch
(plantwriter-7d's: a node decides under the grants it last adopted for up to 40 s from that answer's ask) is caught by
`grants_reach_in_time` on 44, each as a move decided past its window, and by no other judge first; the same 44 at
23ac41e14, one commit before main's merge (run/logs/storms/plants-7d-window-tenants-*.log). A grants change not
followed, a node keeping its life's first answer while the later ones keep its window open
(run/logs/storms/plants-7d/a-grants-change-not-followed.patch, plantwriter-7d's re-cut), is caught on none, each trace
the clean one's: a scratch count over seeds 0-15 at 23ac41e14 (temper-host's adoption printed, never to land;
run/logs/storms/tenants-grants-adoptions-23ac41e14.log) found 393
first adoptions and 1,056 later answers adopted, 8 of them with changed grants, so a node rarely hears a changed grant
within one life here, and no post is decided under one it held before the change. It stays in the records until a
storm reaches it.

`one_holder_at_a_position`, the other judge of audit row 12, is shown failing on the commits storm by
plantwriter-7d's run/logs/storms/plants-7d/a-new-holders-first-write-reads-its-log-one-row-short.patch: first on 18 of
that storm's 61 clean seeds at main bbbf169cc's code, and other judges first on 25 more
(run/logs/storms/plants-7d-holder-v1-commits-*.log). Its IDs are routed `proven`, so it is kept in the records, not
filed (inv_holder.rs).

A repeat's receipt judged under its record's later state (held for Sesh, run/held-for-sesh.md, 14 Nov, 4:28 PM): seeds
42 and 53 fail `policy_holds` on an amend heard `Replayed`, "where the ledger table refuses it under every grant state
and record state it may have been decided under (… still_draft, holds of no posted entry …)". The amend committed while
its entry was a draft; the entry was then posted; the amend was asked again under its key and answered its first
receipt, as S-COMMIT-03 says a repeat is. The judge holds a heard answer to the record's states since the look before
its ask (inv_policy.rs `states_since`), which for a repeat's receipt are those after the commit it names. A post after
every heard clerk change brings more posted entries, so these two seeds reach it. Judging a repeat's receipt by the
state before its first commit would pass what the judge failed before, so it waits for Sesh.

A judge's answers rule stricter than its commits rule (latent; held for Sesh, run/held-for-sesh.md, 14 Nov, 3:35 PM):
at a026624e1, an earlier shape of this storm, seed 21 failed `no_tenant_crossed` at transition 31171: a `$history` read
of a runner, `Runner('r0')` in tenant 6f57…, answered the runner's row, whose `desk` field holds `teaca29d…-Desk-r1`, the
desk of another tenant an earlier `send_run` of the same runner named (the relay's runners name another tenant's desk
one time in `ONE_IN`). The judge's commit rule lets a log hold text a request brought in ("A caller may give an id that
holds another tenant's name"), but its answer rule lets an answer name only what its own request named, so the read
broke it. Nothing crossed tenants: the runner's own tenant wrote the text and read it back. Traced by a scratch print
of the read's request and reply (scratch afb2939e1, never to land). Letting the answer rule take what the commit rule
takes would pass what the judge failed before, so it waits for Sesh. At b41c850d7 no seed of 0-63 draws it; one that
does stays red with this cause.

## 84-release-integrity: hosted workflows and the line image's base (W-84-hosted and W-line-image, held for Sesh)

checks/84-release-integrity is red on main, at 84932a2032 (the base of the whole-set compare of de00471496, 22 Nov),
with four lines: its HOSTED rule refuses every file under `.github/workflows/` whether or not it
can publish, so ci.yml and deploy.yml are each red; deploy/deploy.sh's `gh run download` reads as publishing outside a
commit where every check passed; and tools/line-image/Dockerfile's FROM names no digest. The rule's change (refuse a
hosted file only when it can publish) is W-84-hosted, and the digest-pinned base is W-line-image, both waiting on Sesh.
Until then 84 is this known red at both trees of a compare, not a new one.

check=84-release-integrity commit=84932a2032 lines="names an image by no digest: FROM tensorlake/cas/ubuntu-minimal; .github/workflows/ci.yml is run by a hosted machine; .github/workflows/deploy.yml is run by a hosted machine; deploy/deploy.sh publishes outside a commit where every check passed"

## 85-suite-verdicts-are-admissions: three held verdicts are not what admission journals (v2-dst-seams's)

checks/85-suite-verdicts-are-admissions is red at e2795435e1 (v2-baseline-ruleb with main 78a9cbbe17 merged, which
changes nothing under scenarios/suite/apps or crates/temper-admission), on a box from temper-v2-tools-b420c2058de6ecbb
with module_compile built from the tree, 22 Nov: pager.verdict, keyed.verdict and teller.verdict each say "its sheet
lines differ" from what admission journals on their .qnt now, while pager.artefact and keyed.artefact still match byte
for byte and the other five apps' verdicts match. They are the three 0bdfe60ca2 re-recorded. v2-dst-seams owns it
(a Forum post); until it is fixed it is a known red at both trees of a compare, not a new one.

check=85-suite-verdicts-are-admissions commit=e2795435e1 lines="scenarios/suite/apps/pager.verdict: its sheet lines differ; scenarios/suite/apps/keyed.verdict: its sheet lines differ; scenarios/suite/apps/teller.verdict: its sheet lines differ"

## Check 72's clean run and C-11's plant (audit row 1's class)

checks/72-trace-check-against-the-model runs `dst a_storm_holds_every_invariant --seeds 4`, seeds 0-3 of the storm of
every invariant, and only the trace check's own word counts there: any other failure is a crash of the check (exit 2),
which catches no plant. Storm seed 2 holds no receipt for the end audit (this file's "The storm committed nothing"
class; the background checks' 60-dst at 32cc28d58, docs/WHAT-IS-BUILT.md), so 72's clean run exits 2 and
plants/C-11/timer-row-after-the-commit.patch can't be judged by it (the lead's reading of 70-plants at main, 14 Nov;
this landing ran neither). 72's own rules name no other seed set, so it waits on that class (audit row 1): until the
big storm's seed 2 passes, or 72 names a focused storm, as the design's landing 9 has it ("checks/49-* and 72 name the
focused storms"), under its own review.
## The outside-work storm (decision 208's storm 3, 7c)

`outside_work_holds_through_a_storm` installs one tenant's pager, keyed app and teller before its faults, and its
callers ask tells, pages and jobs under them. Seeds 0-63 at 67806429d (main 20eca1a7c beneath), opt-level 1, 300 s each,
on ws-5 (run/logs/storms/outside-67806429d-64.log in the records): 63 pass, the longest in 215 s, and seed 60 fails its
setup (below). Each seed's trace is the one it had at 46cc355ac, the same storm over the tenants storm's branch. Its 25
reach floors hold (run/logs/storms/reach-outside-46cc355ac-64.txt), set by the rule from seeds 0-31's counts there
(reach-outside-46cc355ac-0-31.txt). Its effects judges judge on all 63 seeds that pass: `effects_run_after_the_commit`
holds attempts and resends the outside world heard to their window on each, and `effects_that_may_repeat_say_so` holds
the effects' labels and journals, where the storm of every invariant's seed 2 judged nothing of either (docs/DST-CLAIMS.md).

Its plants on the 63 clean seeds at 67806429d, each caught by its own judge on every seed it failed (the same log):
plants/S-WORK-07/an-at-most-once-call-is-sent-again-after-a-transient-answer.patch on 61 (all but 14 and 49) and
plants/S-WORK-07/resends-go-on-past-what-the-target-keeps-keys-for.patch on 62 (all but 49), each by
`effects_run_after_the_commit`; plants/S-DOOR-12/an-unknown-is-sent-again-without-its-status-query.patch on 61 (all but 49
and 63) and plants/S-DOOR-12/may-repeat-only-when-sent-without-a-key.patch on 63, each by `effects_that_may_repeat_say_so`.
At 404ec877e, the same storm over the tenants storm's branch, they were caught on the same seeds.

Seed 60, a held status read answered on a change that is not the adoption (DST-FINDINGS 230's class): the setup's last
request, the pager's adoption read (`Adopted(0, 2)`), read the status plainly first and was answered `"state":"ready",
"bundle":null,"adopted_through":null` with node 2 listed, then waited on its change (`?after=`), and the change it was
answered with was the app going to sleep, `"state":"asleep","bundle":null,"adopted_through":null`, no node listed. That
wait is the read's one ask (`SETUP_ASKS_EACH`), so the setup failed, naming it. Traced by a scratch print of the setup's
adoption reads (scratch 4bacbed00, never to land; run/logs/storms/outside-seed60-trace.log in the records). The read was answered as S-WORK-04 says,
on a change; whether an app no node has adopted yet should name no bundle is DST-FINDINGS 230's question for Sesh, and
whether the setup may wait again on a change that is not its adoption is the setup's bound, held with it.

## Home judges counted under the faults (the 7b follow-up, work/floors-under-faults)

Each storm that sets up before its faults says, once its steps drain, what each invariant judged from the faults'
beginning to the storm's end (`note: seed <n> judged under faults: ...`, storm.rs `Judge::judged_since`), so neither the
setup's work before them nor the quiet phase's after counts; checks/storm-reach/reach.py reads it as `faulted:`. Beside
every floor the four storms held before, each kept as it was, each home judge but `the_key_stays_inside`, which judges
at the run's end alone, gains a floor of what it judged under the faults, at seeds 0-31's count asked of 0-63 (the
lead's rulings on 7b's delta review, 14 Nov, with every floor before kept): the commits, follow-ons and outside-work
storms' from 06ad6a2fe (run/logs/storms/reach-faulted-commits-06ad6a2fe-0-31.txt, -follow-ons- and -outside- beside it,
in the records), the tenants storm's from 540811a39 (reach-faulted-tenants-540811a39-0-31.txt), 128 floors in all. Over
the four storms' seeds 0-63 at 540811a39 (main 7b48d5832 merged), 300 s each, ws-5, every one of them holds (those
seeds, reach-faulted-all-540811a39-64.txt, read by this landing's reader: reach-floors-128-540811a39.txt), and check 62
at the landing's own tree holds them (its commit message gives the run). Red there, each in a class above: the commits
storm's 28, 34 and 59 (`a_log_has_no_gap`), the tenants storm's 42 and 53 (`policy_holds` on a repeat's receipt, held
for Sesh) and the outside-work storm's 60 (its setup, DST-FINDINGS 230's class); the follow-ons storm passes 64 of 64.

The follow-ons storm gains `every_move_checked_at_its_position`'s fires half as a floor of its own (12 of 64),
S-LOG-01's judge on fires at home there. Seven plants written for its home judges are kept in the records, not filed
(run/logs/storms/plants-7b/). Two are of `dst` IDs: plantwriter-7b's S-COMMIT-03
a-messages-key-is-worked-out-again.patch, a follow-on's key worked out again from its parent's key and step rather than
read from its commit, breaks `messages_in_their_senders_order` first on 20 of the 64 clean seeds at 540811a39 (7 of
0-31), and S-COMMIT-04 a-message-makes-the-record-it-names.patch, a message to a record nobody made running its type's
initial move on it, breaks `records_begin_with_their_first_move` first on 11 of them (4 of 0-31), every one a seed where
the first plant broke too (run/logs/storms/follow-ons-plants-540811a39.log in the records). Neither breaks its judge on
seeds 0-3, the clean seeds the plant tool judges a storm plant on (tools/temper-v2/src/plant.rs `clean_seeds`), so
filed, each would be recorded missed by 70-plants and keep its ID's row from counting; they wait for a cut that breaks
there, or a ruling on how many clean seeds a storm plant gets. Five are of judges whose IDs are routed `proven` or
`structure` (S-WORK-01 once, S-WORK-02 and S-LOG-01 twice each), which a suite covers line can't name: on the follow-ons
storm at 308c0a8c7 (seeds 0-31) and b92b72d8a (32-63) each broke its own judge first (plants-7b-1-308c0a8c7.log,
plants-7b-2-b92b72d8a.log), and the-fold-reads-two-rows also broke `a_later_answer_sees_a_receipt` first on 2 seeds.

CrashInCommit's floor of 25 of 64 is still met nowhere on main (the commits storm's section above): it is the installs
storm's (7e), which waits on Sesh's answer to run/held-for-sesh.md's 5:03 PM row. The focused storms floor it at what
each reached: the follow-ons storm at 3 of 64, kept here, the outside-work storm at 5 and the tenants storm at 2. With
the failed-listing fault merged (d398be555) the follow-ons storm reaches it on 1 seed of 64, below its 3, so that fault
lands only with Sesh's answer to the 7:18 PM row. Its last measures: the commits storm 6 of 64 at 91537d884 and 3 of 64
at 540811a39 (0 of 0-31 there); the follow-ons storm 6 of 64 at 9cb089004 and at 540811a39; the installs storm 13 of 32
at 3f7f94753.

## A refused admission's end carries its rule lines and its caller is not told the rule (verdict_end.rs, S-VERIFY-02)

At c78a6a7c1 a person's first bundle whose verdict rejects the counter's rule `count_stays_positive` is refused, but its
caller is told only the control actor's "its verdict does not admit it": the whole verdict's `refused_at` is empty when
a rule refused it, and the API passed that on. The end of its admission carried the rejected rule's line and the pinned
tools, which checks/85 holds no production crate to name (Forum a Forum post). From `temper-scenarios --run` at
that commit, on W-kernel-a's build box (opt-level 0):

scenario=a_refused_admission_names_its_refusal seed=0 commit=c78a6a7c154c5413e54b15c065fc57dac437bec6 assertion=transition 26389: the caller of a bundle whose verdict rejects count_stays_positive was told 422 {"code":"refused_by_admission","why":"its verdict does not admit it"}, not refused_by_admission naming the rule
scenario=a_refused_admission_names_its_refusal seed=1 commit=c78a6a7c154c5413e54b15c065fc57dac437bec6 assertion=transition 10565: the caller of a bundle whose verdict rejects count_stays_positive was told 422 {"code":"refused_by_admission","why":"its verdict does not admit it"}, not refused_by_admission naming the rule
scenario=a_refused_admission_names_its_refusal seed=2 commit=c78a6a7c154c5413e54b15c065fc57dac437bec6 assertion=transition 13248: the caller of a bundle whose verdict rejects count_stays_positive was told 422 {"code":"refused_by_admission","why":"its verdict does not admit it"}, not refused_by_admission naming the rule

## The nothing-asking pass held armings no confirmed commit made (the judge's, DST-FINDINGS 251)

The S-WORK-03 judge's reds this section held (commits storm seeds 1 and 50, follow-ons seeds 1 and 2, at e37dcf96d and
1373ff934) were the judge's. Each arming it held to the quiet phase's pass with nothing asking came from a commit its
node made and never confirmed, its caller told it may have run; the node then restored the actor without it, so it left
every log, and nothing had to end it (v2-kernel's trace, a Forum post). The judge now holds an arming only if the
bucket holds the commit that made it at the run's end (inv_due_armings.rs `armed_in_the_bucket`). There, follow-ons
seeds 1 and 2 and commits seed 50 pass, and v2-dst-claims' plant a-wake-of-an-unloaded-actor-is-dropped still breaks the
judge on follow-ons seeds 4 and 5. Commits seed 1 then fails first on finding 6's class (`a_log_has_no_gap`, held for
Sesh), as it does on main d030e1037 (box mnazut0vepsd14x8xxb0f, the same transition on both):

scenario=commits_and_logs_hold_through_a_storm seed=1 commit=d030e10378862a4373ce77057a7bee167a201f1f assertion=transition 61838: a_log_has_no_gap () broke at the run's end: teaca29d548843eae4646f3be4859ff31-platform on node 2: its log never read again before the run's end, so what it holds was never judged: teaca29d548843eae4646f3be4859ff31-platform on node 2: its log read back what that node never wrote: this database read back what this process never wrote to it: the committed files under [99, 111, 109, 109, 105, 116, 47] read its row 1 under key [99, 111, 109, 109, 105, 116, 47, 48

Every-invariant seed 2 broke the judge the same way at main (a Forum post, seeds 0-15 traced the same twice), a Wait record's arming of `lapsing` at position 0 that no confirmed commit made; with the fix it passes, and seeds 0-63 of
the four storms of mine show no new red against main (box zc84ej9ok2pz96u9yjzer):

scenario=a_storm_holds_every_invariant seed=2 commit=78a9cbbe17e9cbbdec3e852ccf06c0f4231ba4c9 assertion=transition 35481: due_armings_end_with_nothing_asking (S-WORK-03) broke at the run's end: t6f575988fc751ff919085bfa62d6c733-a5660c42b8f301037853f8fe727ccff0f-Wait-r0's arming of lapsing at position 0, due at 2121841, had not ended by 2904016, the end of the quiet phase's pass with nothing asking, which held each arming due by 2615016: it ended first at 2979994; at the run's end a node holds t6f575

## Two reach floors main misses over its seed set (checks/62-storm-reach, seen at main 78a9cbbe17)

checks/62-storm-reach at ae8b3d71f4 held 145 of its 147 floors. The two it did not hold are main's: each storm's seeds
0-63 at main 78a9cbbe17, read by main's reader with those floors alone, give the same count on the same seeds (box
zc84ej9ok2pz96u9yjzer, v2-dst-suite, 22 Nov). A floor is over the seed set, not one seed: each line names seed 0, the
set's first, and the count over seeds 0-63. The cause of each is not traced. Owner of both: v2-dst-sim (the races and
the schedule's streams), until the lead says otherwise.

scenario=commits_and_logs_hold_through_a_storm seed=0 commit=78a9cbbe17e9cbbdec3e852ccf06c0f4231ba4c9 assertion=reach floors over seeds 0-63: commits_and_logs_hold_through_a_storm reach:a new holder's clock stepped back, placed: reached on 1 of 64 finished seeds (floor 9 of 64): BELOW its floor; 1 in all, on seeds 53 (owner v2-dst-sim)
scenario=outside_work_holds_through_a_storm seed=0 commit=78a9cbbe17e9cbbdec3e852ccf06c0f4231ba4c9 assertion=reach floors over seeds 0-63: outside_work_holds_through_a_storm faulted:the_key_goes_where_bound: reached on 4 of 64 finished seeds (floor 5 of 64): BELOW its floor; 5 in all, on seeds 16, 42, 54, 56 (owner v2-dst-sim)

## Seeds red at main 3c86d2ed29 with no line before (60-dst, v2-baseline's landing gate, 22 Nov)

60-dst at main 3c86d2ed29 (box anopqear8xq5pqdb7htq6) and at the merged head 7314531e30 (box gr4nvyxicj9chdqgzx29a),
29 scenarios, seeds 0-2 and each seed a RED.md names, gave the same trace on every seed both ran. These seeds failed at
both and had no line in any RED.md; they are main's. The race scenarios end "none placed its race ... nothing tested":
their races are not placed, the class "The inherited-fire schedule places no race yet" above names, and now a
`temper-v2 dst` run of them is recorded. Owner: v2-dst-seams for the race scenarios (focus-temper-v2, a Forum post)
and for the tenants storm's seed 2, a keyed ask left with no answer past the faults; v2-wake, which owns timers, for
the every-invariant storm's seed 2, S-WORK-03's due-timer class ("A due timer of an actor no ask loads" above); and
v2-kernel, the W-temperd-254 disk work, for the commits storm's seed 2, finding 6's held class (the commits storm and
disk corruption, held for Sesh).

scenario=a_takeover_with_an_upload_in_flight seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 16461: in 3 tries, none placed its race; the last: c-takeover-2's start was told None: nothing tested

scenario=a_takeover_with_an_upload_in_flight seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 10292: in 3 tries, none placed its race; the last: c-takeover-2's start was told None: nothing tested

scenario=a_takeover_with_an_upload_in_flight seed=2 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 13341: in 3 tries, none placed its race; the last: node 1's upload of the write under c-takeover-2-bump had landed before it could be held: nothing tested

scenario=a_stale_permit_after_a_commit_moves_the_log_on seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 16461: in 3 tries, none placed its race; the last: c-stale-2's start was told None: nothing tested

scenario=a_stale_permit_after_a_commit_moves_the_log_on seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 10292: in 3 tries, none placed its race; the last: c-stale-2's start was told None: nothing tested

scenario=a_stale_permit_after_a_commit_moves_the_log_on seed=2 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 13341: in 3 tries, none placed its race; the last: node 1's upload of the write under c-stale-2-first had landed before it could be held: nothing tested

scenario=two_writes_to_one_record_from_two_nodes_at_once seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 15659: in 3 tries, none placed its race; the last: c-two-2's start was told None: nothing tested

scenario=two_writes_to_one_record_from_two_nodes_at_once seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 10268: in 3 tries, none placed its race; the last: c-two-2 was started, and no node serves its start once with another node beside it: nothing tested

scenario=two_writes_to_one_record_from_two_nodes_at_once seed=2 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 13672: in 3 tries, none placed its race; the last: the two bumps' asks of c-two-2 were never in flight at once: the first's [(1568, 1573)], the second's [(1577, 1578)], as sent and ended: nothing tested

scenario=a_start_waits_for_its_apps_grants seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 72231: in 20 tries, no request waited at a start for its app's grants while its node could not have heard them: nothing tested (try 0: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 5: 1 requests sent, their asks ended {"decided": 1}, 2 starts begun there, its stops {"S3 startup conditional-write probe failed": 1}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 1 not placed: no counter started through nodes [2, 3] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1], but the control actor's, Some(1); try 2 not placed: no counter started through nodes [2] (["committed", "no end", "committed", "no end"], held by [Some(2), Some(1)]) was held by a node up, [], but the control actor's, Some(1); try 3: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 2: 1 requests sent, their asks ended {}, 0 starts begun there, its stops {"S3 startup conditional-write probe failed": 5}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 4 not placed: no counter started through nodes [2] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [], but the control actor's, Some(2); try 5 not placed: no counter started through nodes [1] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [], but the control actor's, Some(2); try 6 not placed: no counter started through nodes [1] (["committed", "no end", "no end", "no end"], held by [Some(2)]) was held by a node up, [1], but the control actor's, Some(2); try 7 not placed: no counter started through nodes [1] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [2], but the control actor's, Some(2); try 8 not placed: no counter started through nodes [1] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2], but the control actor's, Some(2); try 9 not placed: no counter started through nodes [1] (["committed", "no end", "no end", "no end"], held by [Some(2)]) was held by a node up, [1, 2], but the control actor's, Some(2); try 10 not placed: no counter started through nodes [1] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2], but the control actor's, Some(2); try 11 not placed: no counter started through nodes [1] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1], but the control actor's, Some(2); try 12 not placed: no counter started through nodes [1] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [2], but the control actor's, Some(1); try 13 not placed: no counter started through nodes [2] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2], but the control actor's, Some(1); try 14 not placed: no counter started through nodes [2] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [2], but the control actor's, Some(1); try 15 not placed: no counter started through nodes [2] (["no end", "committed", "no end", "no end"], held by [Some(1)]) was held by a node up, [1, 2], but the control actor's, Some(1); try 16 not placed: no counter started through nodes [2] (["no end", "no end", "committed", "no end"], held by [Some(1)]) was held by a node up, [2], but the control actor's, Some(2); try 17 not placed: no counter started through nodes [1] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [], but the control actor's, Some(2); try 18 not placed: no counter started through nodes [1] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1], but the control actor's, Some(2); try 19 not placed: no counter started through nodes [1] (["committed", "no end", "no end", "no end"], held by [Some(2)]) was held by a node up, [1, 2], but the control actor's, Some(2))

scenario=a_start_waits_for_its_apps_grants seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 84502: in 20 tries, no request waited at a start for its app's grants while its node could not have heard them: nothing tested (try 0: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 3: 1 requests sent, their asks ended {"unknown": 1}, 0 starts begun there, its stops {}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 1: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 2: 1 requests sent, their asks ended {"unknown": 1}, 1 starts begun there, its stops {"S3 startup conditional-write probe failed": 8, "request timed out": 1}, 1 of 2 looks found a start in its hook, could hear from 14343; try 2: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 1: 1 requests sent, their asks ended {}, 0 starts begun there, its stops {"S3 startup conditional-write probe failed": 1, "could not establish the node lease": 1}, 0 of 1 looks found a start in its hook, could hear from 18224; try 3: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 4: 2 requests sent, their asks ended {"unknown": 1}, 1 starts begun there, its stops {"S3 startup conditional-write probe failed": 3}, 0 of 1 looks found a start in its hook, could hear from 22135; try 4 not placed: no counter started through nodes [2, 3, 4] (["no end", "committed", "no end", "no end"], held by [Some(1)]) was held by a node up, [1, 2], but the control actor's, Some(1); try 5 not placed: no counter started through nodes [2, 3, 4] (["no end", "no end", "committed", "no end"], held by [Some(2)]) was held by a node up, [3, 4], but the control actor's, Some(1); try 6 not placed: no counter started through nodes [2, 3, 4] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [], but the control actor's, Some(1); try 7: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 3: 2 requests sent, their asks ended {}, 2 starts begun there, its stops {}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 8 not placed: no counter started through nodes [1, 3, 4] (["no end", "no end", "no end", "committed"], held by [Some(2)]) was held by a node up, [1, 2, 3, 4], but the control actor's, Some(2); try 9 not placed: no counter started through nodes [1, 3, 4] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [3, 4], but the control actor's, Some(4); try 10: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 2: 1 requests sent, their asks ended {"unknown": 1}, 1 starts begun there, its stops {"lease expired": 1}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 11 not placed: no counter started through nodes [1, 2, 3] (["no end", "no end", "no end", "committed"], held by [Some(2)]) was held by a node up, [1, 2, 3, 4], but the control actor's, Some(2); try 12: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 4: 1 requests sent, their asks ended {"unavailable": 1}, 3 starts begun there, its stops {"S3 startup conditional-write probe failed": 1, "could not establish the node lease": 1, "lease expired": 1}, 1 of 3 looks found a start in its hook, could hear from 54858; try 13 not placed: no counter started through nodes [2, 3, 4] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2, 3], but the control actor's, Some(1); try 14 not placed: no counter started through nodes [2, 3, 4] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2, 3, 4], but the control actor's, None; try 15 not placed: no counter started through nodes [1, 2, 3, 4] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [2, 3, 4], but the control actor's, None; try 16 not placed: no counter started through nodes [1, 2, 3, 4] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2, 3, 4], but the control actor's, Some(1); try 17 not placed: no counter started through nodes [2, 3, 4] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2, 3, 4], but the control actor's, None; try 18: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 2: 1 requests sent, their asks ended {"unknown": 1}, 4 starts begun there, its stops {"lease expired": 1}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 19 not placed: no counter started through nodes [1, 2, 4] (["committed", "no end", "no end", "no end"], held by [Some(4)]) was held by a node up, [1, 2, 3, 4], but the control actor's, Some(4))

scenario=a_start_waits_for_its_apps_grants seed=2 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 55592: in 20 tries, no request waited at a start for its app's grants while its node could not have heard them: nothing tested (try 0: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 2: 1 requests sent, their asks ended {"unknown": 1}, 1 starts begun there, its stops {"S3 startup conditional-write probe failed": 1}, 0 of 1 looks found a start in its hook, could hear from 14642; try 1: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 1: 1 requests sent, their asks ended {"unavailable": 1}, 0 starts begun there, its stops {"S3 startup conditional-write probe failed": 4}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 2: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 1: 1 requests sent, their asks ended {"unknown": 1}, 0 starts begun there, its stops {"S3 startup conditional-write probe failed": 5}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 3 not placed: no counter started through nodes [1, 2, 3] (["no end", "no end", "no end", "committed"], held by [Some(2)]) was held by a node up, [1, 2, 3], but the control actor's, Some(2); try 4 not placed: no counter started through nodes [1, 3] (["no end", "no end", "committed", "no end"], held by [Some(3)]) was held by a node up, [1, 2, 3], but the control actor's, Some(3); try 5 not placed: no counter started through nodes [1, 2] (["no end", "no end", "committed", "committed"], held by [Some(2), Some(2)]) was held by a node up, [1, 2, 3], but the control actor's, Some(2); try 6 not placed: no counter started through nodes [2, 3] (["committed", "no end", "no end", "no end"], held by [Some(1)]) was held by a node up, [1, 2, 3], but the control actor's, Some(1); try 7: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 3: 2 requests sent, their asks ended {}, 0 starts begun there, its stops {"S3 startup conditional-write probe failed": 1}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 8 not placed: no counter started through nodes [2, 3] (["no end", "no end", "committed", "no end"], held by [Some(2)]) was held by a node up, [], but the control actor's, Some(2); try 9 not placed: no counter started through nodes [1, 3] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2, 3], but the control actor's, Some(2); try 10 not placed: no counter started through nodes [1, 3] (["committed", "no end", "no end", "no end"], held by [Some(2)]) was held by a node up, [], but the control actor's, Some(2); try 11 not placed: no counter started through nodes [1, 3] (["no end", "no end", "committed", "no end"], held by [Some(1)]) was held by a node up, [1, 3], but the control actor's, Some(1); try 12 not placed: no counter started through nodes [2, 3] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2, 3], but the control actor's, Some(1); try 13: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 2: 1 requests sent, their asks ended {"unknown": 1}, 1 starts begun there, its stops {}, 0 of 1 looks found a start in its hook, could hear from 43150; try 14 not placed: no counter started through nodes [2, 3] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [1, 2, 3], but the control actor's, Some(1); try 15: 0 waited at a start, 0 dropped while waiting, 0 while another waited; node 1: 1 requests sent, their asks ended {"unavailable": 1}, 1 starts begun there, its stops {"S3 startup conditional-write probe failed": 2, "lease expired": 1}, 0 of 1 looks found a start in its hook, could hear from 18446744073709551615; try 16 not placed: no counter started through nodes [1, 2] (["no end", "no end", "no end", "no end"], held by []) was held by a node up, [2, 3], but the control actor's, Some(3); try 17 not placed: no counter started through nodes [1, 2] (["committed", "no end", "no end", "no end"], held by [None]) was held by a node up, [1, 2, 3], but the control actor's, Some(3); try 18 not placed: no counter started through nodes [1, 2] (["no end", "committed", "committed", "no end"], held by [Some(1), Some(1)]) was held by a node up, [1, 2, 3], but the control actor's, Some(1); try 19 not placed: no counter started through nodes [2, 3] (["no end", "no end", "no end", "committed"], held by [Some(1)]) was held by a node up, [1, 2, 3], but the control actor's, Some(1))

scenario=a_wait_settled_before_its_timer seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 17092: in 3 tries, none placed its race; the last: w-settled-2's open was told None: nothing tested

scenario=a_wait_settled_before_its_timer seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 11596: in 3 tries, none placed its race; the last: w-settled-2's open was told None: nothing tested

scenario=a_grant_revoked_while_its_holder_is_cut_off seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 19587: in 5 tries, none placed its race: nothing tested (try 0: cut-0-proof's start was told None; try 1: cut-1-proof's start was told None; try 2: the give was told 503 {"code":"unavailable"}; try 3: the give was told 503 {"code":"unavailable"}; try 4: the give was told 503 {"code":"unavailable"})

scenario=a_grant_revoked_while_its_holder_is_cut_off seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 13349: in 3 tries, none placed its race: nothing tested (try 0: the two fresh counters are held by (Some(3), Some(3)) and the control actor by Some(2) (by node 4 at the give): no one node up but the control actor's holds both; try 1: cut-1-proof's start was told None; try 2: cut-2-proof's start was told None)

scenario=a_grant_revoked_while_its_holders_wall_clock_steps_back seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 19587: in 5 tries, none placed its race: nothing tested (try 0: cut-0-proof's start was told None; try 1: cut-1-proof's start was told None; try 2: the give was told 503 {"code":"unavailable"}; try 3: the give was told 503 {"code":"unavailable"}; try 4: the give was told 503 {"code":"unavailable"})

scenario=a_grant_revoked_while_its_holders_wall_clock_steps_back seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 13349: in 3 tries, none placed its race: nothing tested (try 0: the two fresh counters are held by (Some(3), Some(3)) and the control actor by Some(2) (by node 4 at the give): no one node up but the control actor's holds both; try 1: cut-1-proof's start was told None; try 2: cut-2-proof's start was told None)

scenario=a_fire_on_the_rows_a_new_holder_inherited seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 24907: in 12 tries, none placed its race; the last: the takeover wasn't placed: w-moved-11's open under w-moved-11-open was told None

scenario=a_fire_on_the_rows_a_new_holder_inherited seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 21566: in 12 tries, none placed its race; the last: the takeover wasn't placed: w-moved-11's open under w-moved-11-open was told None

scenario=a_fire_on_the_rows_a_new_holder_inherited seed=2 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 20871: in 12 tries, none placed its race; the last: the takeover wasn't placed: w-moved-11's open under w-moved-11-open was told None

scenario=a_commit_after_its_new_holders_clock_steps_back seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 24976: in 12 tries, none placed its race; the last: c-clock-11's start was told None: nothing tested

scenario=a_commit_after_its_new_holders_clock_steps_back seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 19348: in 12 tries, none placed its race; the last: c-clock-11's start was told None: nothing tested

scenario=a_commit_after_its_new_holders_clock_steps_back seed=2 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 21832: in 12 tries, none placed its race; the last: c-clock-11's start was told None: nothing tested

scenario=a_life_begun_where_its_last_life_began seed=0 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 25130: in 12 tries, none placed its race; the last: the life begun again wasn't placed: no node but 4 is up: nothing tested

scenario=a_life_begun_where_its_last_life_began seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 29086: in 12 tries, none placed its race; the last: the life begun again wasn't placed: node 3 left its life Some(51) while the write of life_11_first went on: nothing tested

scenario=a_life_begun_where_its_last_life_began seed=2 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-dst-seams assertion=transition 13401: in 12 tries, none placed its race; the last: the life begun again wasn't placed: no node but 2 is up: nothing tested


scenario=commits_and_logs_hold_through_a_storm seed=2 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 owner=v2-kernel assertion=transition 26191: a_log_has_no_gap () broke at the run's end: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-index on node 1: its log never read again before the run's end, so what it holds was never judged: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-index on node 1: its log read back what that node never wrote: this database read back what this process never wrote to it: the committed files under [99, 111, 109, 109, 105, 116, 47] read 0 rows, and 1 were written there (1 log(s) unread in all)

Of the three storm seeds, every-invariant seed 2 and the tenants storm's seed 2 pass at 7bab6a179a, with DST-FINDINGS
251's fix (the section on the nothing-asking pass above) and the S-TENANT-07 reach, so their lines went with that
push; the commits storm's seed 2 stays red there, on the same trace as main.

## A plant main's every-invariant storm misses (S-COMMIT-02, seen 22 Nov)

plants/S-COMMIT-02/a-failed-listing-reads-as-no-files.patch (`a_storm_holds_every_invariant`) is missed at main's
storm traces: at b69cfd3fa6 (7314531e30 with the receipts line fix and the S-WORK-04 re-cut, neither of which moves a
trace) the plant runner's clean seeds are 0, 1, 3 and 4, the storm passes with the plant in on 0, 3 and 4, and seed 1
fails first on a grants POST answered 404 `no_such` (box iit5yb7yzc6pceexmr8em, v2-dst-suite). Before the receipts
fix, every such seed read as cut short, so this miss could not be told from a catch. At 7bab6a179a, whose storm traces
differ through the S-TENANT-07 reach, seed 1 catches it. Owner: v2-dst-claims, which owns the plant set
(focus-temper-v2, a Forum post).

## Plants follow_ons_hold_through_a_storm misses at main (S-AUTH-07, seen 22 Nov)

push.rs's plants for a change to scenarios/suite/inv_due_armings.rs include the two S-AUTH-07 plants judged by
`follow_ons_hold_through_a_storm`, plants/S-AUTH-07/a-delivered-move-is-journaled-as-the-platform.patch and
plants/S-AUTH-07/a-message-is-asked-of-the-door-as-the-platform.patch (`policy_holds`). Both are missed at the base
7314531e30 (clean seeds 0, 3, 4 and 5) and at 7bab6a179a (clean seeds 0-3): the storm passes with each plant in on
every seed tried, so no seed asks the plant's case, a follow-on whose commit names the platform (box
iit5yb7yzc6pceexmr8em, v2-dst-suite). A gap in main's judge or its reach, not traced. Owner: v2-dst-claims, which owns
the plant set (focus-temper-v2, a Forum post).

## 61-no-unrun-code: no verdict on a box, and past a box's hour (v2-dst-claims)

checks/61-no-unrun-code can give no verdict on a Tensorlake box: the 14 serve and vault checks it runs say "docker is
not here", so what only they reach reads as unrun, and a script that did not pass makes that exit 2. It also overruns a
3600 s box: at the combo 8fd1abdc5c (box 5396ck18hrp2hy965qhzl, 22 Nov, 16 cores) it had run its 90 scenario runs and
93 of its 98 scripts when the box's hour ended, and its coverage build and llvm-cov never began. Its own header gives
86 minutes on one 4-core slot. Until it runs where docker is, in time, it is measured nowhere a landing waits on. Owner:
v2-dst-claims, who owns the checks' reach (focus-temper-v2, a Forum post).

check=61-no-unrun-code commit=8fd1abdc5c lines="no verdict: docker is not here for 14 of its scripts, and it ran past the box's 3600 s"

## Main's storm seed 1: a log never read again (the commits storm and disk corruption's class; v2-dst-suite's)

22 November 2026, v2-index2, Tensorlake build sandbox, at main 3c86d2ed29, for v2-land's gate (owner: v2-dst-suite, this
file's). Seed 1 of `commits_and_logs_hold_through_a_storm` breaks `a_log_has_no_gap` at the run's end, a log read
back what its node never wrote and was never read again, the class of seeds 30, 48 and 50 above (DST-FINDINGS 6), and
the same at v2-land's head on 7314531e30, at the same transition. Seed 2, the same class, is in v2-baseline's section above.

scenario=commits_and_logs_hold_through_a_storm seed=1 commit=3c86d2ed29c14b7fe73e54356e26d1bd1468f947 assertion=transition 61838: a_log_has_no_gap () broke at the run's end: teaca29d548843eae4646f3be4859ff31-platform on node 2: its log never read again before the run's end, so what it holds was never judged: teaca29d548843eae4646f3be4859ff31-platform on node 2: its log read back what that node never wrote: this database read back what this process never wrote to it: the committed files under [99, 111, 109, 109, 105, 116, 47] read its row 1 under key [99, 111, 109, 109, 105, 116, 47, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 49] with a value this process never wrote there (1 log(s) unread in all)

At main 90bbed400b both seeds still break the same way, at the same transitions: seed 1 at 61838 on a tenant's platform
log and seed 2 at 26191 on an app's index log, each one that read back what its node never wrote and was never read
again (box f61djf49kg81zt0aogu1r, v2-land's gate, 22 Nov; the trace ids differ from 3c86d2ed29's as the binary does).
The disk-corruption class above, whatever actor's log the storm's fault lands on, so seed 2's index is no index
finding; owners as at 3c86d2ed29: seed 1 v2-dst-suite, seed 2 v2-kernel.

scenario=commits_and_logs_hold_through_a_storm seed=1 commit=90bbed400b8ed68136aead26bb76d8747a672d6c assertion=transition 61838: a_log_has_no_gap () broke at the run's end: teaca29d548843eae4646f3be4859ff31-platform on node 2: its log never read again before the run's end, so what it holds was never judged: teaca29d548843eae4646f3be4859ff31-platform on node 2: its log read back what that node never wrote: this database read back what this process never wrote to it: the committed files under [99, 111, 109, 109, 105, 116, 47] read its row 1 under key [99, 111, 109, 109, 105, 116, 47, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48

scenario=commits_and_logs_hold_through_a_storm seed=2 commit=90bbed400b8ed68136aead26bb76d8747a672d6c owner=v2-kernel assertion=transition 26191: a_log_has_no_gap () broke at the run's end: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-index on node 1: its log never read again before the run's end, so what it holds was never judged: teaca29d548843eae4646f3be4859ff31-a06f975a03c365100fee98037f396bc42-index on node 1: its log read back what that node never wrote: this database read back what this process never wrote to it: the committed files under [99, 111, 109, 109, 105, 116, 47] read 0 rows, and 1 were written there (1 lo

## temper-source's remote copy: no check reaches it (main's; v2-kernel's)

`GitDirectory::copied` (crates/temper-source/src/bin/temper-source.rs:63), the bare HTTPS clone the source program
makes of a remote repository with the operator's credentials file before it resolves a pinned ref there, runs in no
check: llvm-cov counted it 0 in the coverage of the combo's nine at cf08ce56e3 (proof6, run 45047933000), where
`resolve` beside it counted 5. checks/44-serve-app-source, the one check that runs temper-source, names local
directories only, so `remote` is never set. Its refusals (a ref that is not a whole commit id, no redirect, HTTPS only,
each object checked) are unproven until a check serves a pinned ref from a remote over HTTPS. It is main's, as the
code is, and holds no landing. Owner: v2-kernel, who holds 261, the source path (focus-temper-v2, Forum
a Forum post, 22 Nov).

## A start that fails on its bundle is claimed on every ask (DST-FINDINGS 281; v2-hotpath's)

`a_failed_start_costs_nothing_per_ask` at its scenario commit, before the door's fix: on every seed the control actor
of an app whose bundle no node can read is claimed by a proposal, as `temper-v2 dst a_failed_start_costs_nothing_per_ask
--seed 0 --seeds 8` printed it there on a clean tree (box p1r, yhszd2esoh58cl1m45jku):

scenario=a_failed_start_costs_nothing_per_ask seed=0 commit=cfeb92d18e3b030dbb85f05e25114ce133f32af2 assertion=transition 16060: after ask 3 of 200, the control actor of an app whose bundle no node can read was claimed: its owner record names epoch Some(1), and the bucket holds 1 of its files, 1 of them snapshots, for a start that could only fail
scenario=a_failed_start_costs_nothing_per_ask seed=1 commit=cfeb92d18e3b030dbb85f05e25114ce133f32af2 assertion=transition 10117: after ask 2 of 200, the control actor of an app whose bundle no node can read was claimed: its owner record names epoch Some(1), and the bucket holds 1 of its files, 1 of them snapshots, for a start that could only fail
scenario=a_failed_start_costs_nothing_per_ask seed=2 commit=cfeb92d18e3b030dbb85f05e25114ce133f32af2 assertion=transition 13506: after ask 1 of 200, the control actor of an app whose bundle no node can read was claimed: its owner record names epoch Some(2), and the bucket holds 1 of its files, 1 of them snapshots, for a start that could only fail
scenario=a_failed_start_costs_nothing_per_ask seed=3 commit=cfeb92d18e3b030dbb85f05e25114ce133f32af2 assertion=transition 13508: after ask 1 of 200, the control actor of an app whose bundle no node can read was claimed: its owner record names epoch Some(1), and the bucket holds 1 of its files, 1 of them snapshots, for a start that could only fail
scenario=a_failed_start_costs_nothing_per_ask seed=4 commit=cfeb92d18e3b030dbb85f05e25114ce133f32af2 assertion=transition 9708: after ask 3 of 200, the control actor of an app whose bundle no node can read was claimed: its owner record names epoch Some(1), and the bucket holds 1 of its files, 1 of them snapshots, for a start that could only fail
scenario=a_failed_start_costs_nothing_per_ask seed=5 commit=cfeb92d18e3b030dbb85f05e25114ce133f32af2 assertion=transition 16425: after ask 19 of 200, the control actor of an app whose bundle no node can read was claimed: its owner record names epoch Some(1), and the bucket holds 0 of its files, 0 of them snapshots, for a start that could only fail
scenario=a_failed_start_costs_nothing_per_ask seed=6 commit=cfeb92d18e3b030dbb85f05e25114ce133f32af2 assertion=transition 10284: after ask 4 of 200, the control actor of an app whose bundle no node can read was claimed: its owner record names epoch Some(1), and the bucket holds 1 of its files, 1 of them snapshots, for a start that could only fail
scenario=a_failed_start_costs_nothing_per_ask seed=7 commit=cfeb92d18e3b030dbb85f05e25114ce133f32af2 assertion=transition 14224: after ask 1 of 200, the control actor of an app whose bundle no node can read was claimed: its owner record names epoch Some(3), and the bucket holds 0 of its files, 0 of them snapshots, for a start that could only fail

## A request answered after its node's process ended (the front's, DST-FINDINGS 315; v2-status-stall's)

The front polled a request's shell after the process it went to had ended, so its caller could be shown an answer. The
judge is `a_request_is_answered_in_its_nodes_life` (inv_answered_in_life.rs), a suite invariant that names no SPEC ID.
What `temper-v2 dst <scenario> --seed 0 --seeds 4` printed for seeds 0 to 2 at 909580b6d6, the judge with the front
unfixed, on the warm pool (job v2-status-stall-20261201T060813Z-9749), 1 December 2026. Each exited 1. At that commit the
judge fails 196 of the 352 runs of every scenario on seeds 0 to 3 (job v2-status-stall-20261201T061250Z-3099):

scenario=a_storm_holds_every_invariant seed=0 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=transition 13930: a_request_is_answered_in_its_nodes_life () broke: try 150 at node 1's front, POST /apps/9cc59f2d4527bf5fc9a37d2ddbcaf51a/tdata/Runner('r0')/App.send_run, was answered 503 after its node's process ended: it went to process Some(1) of the node, and None was up when it was answered
scenario=a_storm_holds_every_invariant seed=1 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=transition 11494: a_request_is_answered_in_its_nodes_life () broke: try 110 at node 2's front, GET /apps/d4be8763d294d810ce2944d9aa2793d/tdata/Page('r2'), was answered 503 after its node's process ended: it went to process Some(1) of the node, and None was up when it was answered
scenario=a_storm_holds_every_invariant seed=2 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=transition 13528: a_request_is_answered_in_its_nodes_life () broke: try 153 at node 2's front, POST /apps/68e3256467b4d1874a35e0f8b5956b5/tdata/Counter('r1')/App.start, was answered 503 after its node's process ended: it went to process Some(1) of the node, and None was up when it was answered
scenario=tenants_and_sign_in_hold_through_a_storm seed=0 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=transition 9287: a_request_is_answered_in_its_nodes_life () broke: try 72 at node 2's front, POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/6f975a03c365100fee98037f396bc42/grants/take, was answered 503 after its node's process ended: it went to process Some(24) of the node, and None was up when it was answered
scenario=tenants_and_sign_in_hold_through_a_storm seed=1 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=transition 3631: a_request_is_answered_in_its_nodes_life () broke: try 37 at node 1's front, POST /apps/6f975a03c365100fee98037f396bc42/tdata/Desk('r0')/App.open_desk, was answered 503 after its node's process ended: it went to process Some(1) of the node, and None was up when it was answered
scenario=tenants_and_sign_in_hold_through_a_storm seed=2 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=transition 10225: a_request_is_answered_in_its_nodes_life () broke: try 70 at node 3's front, POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/ede208a4adf2cf6fe88350b08f783444/grants/take, was answered 503 after its node's process ended: it went to process Some(17) of the node, and None was up when it was answered
scenario=installs_hold_through_a_storm seed=0 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=a_request_is_answered_in_its_nodes_life () broke: try 6 at node 3's front, POST /tenants/10421e25a0cd8f0ea5b592d9a8d7b508/issuers, was answered 503 after its node's process ended: it went to process Some(2) of the node, and Some(3) was up when it was answered
scenario=installs_hold_through_a_storm seed=1 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=a_request_is_answered_in_its_nodes_life () broke: try 11 at node 2's front, POST /apps/6f975a03c365100fee98037f396bc42/bundles, was answered 503 after its node's process ended: it went to process Some(2) of the node, and None was up when it was answered
scenario=installs_hold_through_a_storm seed=2 commit=909580b6d6cd7c5bd9d76aa0f015c6b2b9edd029 assertion=a_request_is_answered_in_its_nodes_life () broke: try 13 at node 1's front, POST /apps, was answered 503 after its node's process ended: it went to process Some(10) of the node, and None was up when it was answered

## A lookup of a person by subject read as whom the caller was verified as (inv_who's, v2-roles-from-records's)

`a_move_records_its_caller` (inv_who.rs) took every ask of a person's standing a try's shell made, until it asked
anything else, for its caller's verifying. A route asks the same of the same log to find who a person the request names
by subject is (`Authenticator::ask_of_subject`: a give's holder, a record's `User` input). Where the node decided the caller
under a standing it kept (decision 200), the try asks no verifying, so its first ask of a standing was that lookup, and
the judge held the move, rightly made for the caller, to the person the body named. The judge's false positive, ruled a
judge red by focus-temper-v2 (a Forum post). What `temper-v2 dst a_bound_pass_gives_no_role_by_a_record
--seed 0 --seeds 8` printed at 861d079797, arni/main baea115b39 with only that scenario's file and its main.rs lines
(byte for byte F1's red, a5e475b0ae), on the warm pool (job v2-roles-from-records-20261201T084827Z-61872), 1 December
2026. Seeds 0, 1, 2, 4, 5 and 6 broke it; seeds 3 and 7 failed first on the scenario's own S-POLICY-09 assertion, F1's:

scenario=a_bound_pass_gives_no_role_by_a_record seed=0 commit=861d0797970aed06cb9d94010c48cf58c9ddace7 assertion=transition 21138: a_move_records_its_caller (S-AUTH-01, S-AUTH-08) broke: try 182's shell asked add of teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-by-a-pass as one whose credential's subject person-0-of-eaca29d548843eae4646f3be4859ff31 was verified as {("teaca29d548843eae4646f3be4859ff31-platform", OpaqueId(ef99b8f92b1a1864282a3a7d1b94a2e051620bd91b5309fbc21b8110a520ea68, 64))}, acts as Principal { kind: AgentForPerson, id: OpaqueId(306757c063f089496ab978659c6fc33b583cd27b5ce79bc2489e988ed274297f, 64), acting_for: Some(OpaqueId(a1ee79ea3232594e3884c999dabb668c1c0bb026654acbf09e6c80ab11fd57e1, 64)), agent_kind: Some(Name("fixer")) }
scenario=a_bound_pass_gives_no_role_by_a_record seed=1 commit=861d0797970aed06cb9d94010c48cf58c9ddace7 assertion=transition 9844: a_move_records_its_caller (S-AUTH-01, S-AUTH-08) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-by-a-pass on node 1: its commit at 0 is a request under add-1, whose credential's subject person-0-of-eaca29d548843eae4646f3be4859ff31 was verified as {("teaca29d548843eae4646f3be4859ff31-platform", OpaqueId(6781de2ebccdf53fdb153bf2f60e12b0ade9cf3ac3f4b51303349f868a4e5657, 64))}, acts as Principal { kind: AgentForPerson, id: OpaqueId(0da38e4448fa31bcad94c58f087f8f2b2747f8d74c732f4d48445306170008f1, 64), acting_for: Some(OpaqueId(afb083041bea3df6269c9b82b88a51590e911b73bde5462f89ae681c5a10fa46, 64)), agent_kind: Some(Name("fixer")) }
scenario=a_bound_pass_gives_no_role_by_a_record seed=2 commit=861d0797970aed06cb9d94010c48cf58c9ddace7 assertion=transition 13613: a_move_records_its_caller (S-AUTH-01, S-AUTH-08) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-by-a-pass on node 1: its commit at 0 is a request under add-2, whose credential's subject person-0-of-eaca29d548843eae4646f3be4859ff31 was verified as {("teaca29d548843eae4646f3be4859ff31-platform", OpaqueId(bb8f1d63eec538c4e972886ab1796b8c2dca44605b24ad0a5d2449a1fc46549f, 64))}, acts as Principal { kind: AgentForPerson, id: OpaqueId(7970e4f8ec6dd581b8585ac005803f48affcb2b9413e95d48a92cec53f5491a3, 64), acting_for: Some(OpaqueId(12b4c2e5609473e13e7d0f577e95bd54d96e9c2ab63ff2fe4cb647bda90f0473, 64)), agent_kind: Some(Name("fixer")) }
scenario=a_bound_pass_gives_no_role_by_a_record seed=4 commit=861d0797970aed06cb9d94010c48cf58c9ddace7 assertion=transition 10059: a_move_records_its_caller (S-AUTH-01, S-AUTH-08) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-by-a-pass on node 1: its commit at 0 is a request under add-4, whose credential's subject person-0-of-eaca29d548843eae4646f3be4859ff31 was verified as {("teaca29d548843eae4646f3be4859ff31-platform", OpaqueId(a5e96df6eb6af9893839f48571d5401ca5171f5809723862472cc67479b9d315, 64))}, acts as Principal { kind: AgentForPerson, id: OpaqueId(b704ec827557d0bbc6b9b45281742a155ac9e4c8a1062fd1f5abd0116bbba610, 64), acting_for: Some(OpaqueId(703dcb1e851075a23b107167ac6865c0ded3d62f10c4fb2cce7ef1fd205f6ad6, 64)), agent_kind: Some(Name("fixer")) }
scenario=a_bound_pass_gives_no_role_by_a_record seed=5 commit=861d0797970aed06cb9d94010c48cf58c9ddace7 assertion=transition 18447: a_move_records_its_caller (S-AUTH-01, S-AUTH-08) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-by-a-pass on node 1: its commit at 0 is a request under add-5, whose credential's subject person-0-of-eaca29d548843eae4646f3be4859ff31 was verified as {("teaca29d548843eae4646f3be4859ff31-platform", OpaqueId(24cf673fba9fd16fe371e446471141caafe520abe387127fd0d94d2ebb19ef95, 64))}, acts as Principal { kind: AgentForPerson, id: OpaqueId(b4e7102ba950bf454cf5cfc2c2e4d35637a48b57750aa9693a77c3db8522e00f, 64), acting_for: Some(OpaqueId(14431640b5640d6da10ba2fd4c8665857059655e59896cce336de020462b09ca, 64)), agent_kind: Some(Name("fixer")) }
scenario=a_bound_pass_gives_no_role_by_a_record seed=6 commit=861d0797970aed06cb9d94010c48cf58c9ddace7 assertion=transition 14369: a_move_records_its_caller (S-AUTH-01, S-AUTH-08) broke: teaca29d548843eae4646f3be4859ff31-a64d4b0eb7c3da6f4df2b4ee6c47e43cf-Founder-by-a-pass on node 1: its commit at 0 is a request under add-6, whose credential's subject person-0-of-eaca29d548843eae4646f3be4859ff31 was verified as {("teaca29d548843eae4646f3be4859ff31-platform", OpaqueId(36d50620f4318c1e70d7ab69ca3b6c09a8d95be2eb9c147cf161ccfe7ac1b945, 64))}, acts as Principal { kind: AgentForPerson, id: OpaqueId(da0ef9c0577fa8f4e708e2964272da2778c818a6f71e59d516ef9771550449d6, 64), acting_for: Some(OpaqueId(a762e69466b6ca8f77f231098b1abc0da7964a03d8dd4038583efcd3438b3ba9, 64)), agent_kind: Some(Name("fixer")) }
