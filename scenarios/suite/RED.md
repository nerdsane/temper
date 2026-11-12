# The suite's reds

Decision 189: a red the suite finds is a finding, and it stays in the gate with its cause. Nothing in the storm, its
invariants or its bounds was changed to step around any of them.

The red lines below are the storm's seeds 0-63 at 365411652 on `work/dstp-B-suite-install`, as `temper-v2 dst` printed
each failure on a clean tree through `ws-run` on ws-9, at opt-level 0: 39 passed, 17 installed nothing, 7 failed the
audit's floor, and seed 44 had no ending within two hours (below). That commit's setup is this landing's (one try of
the seed's drawn budget, the start's own pass inside it), but it is before main's owners out (bc8219983), the later
merges of main, and finding 198, so the landing commit's own lines replace these from the full run on main at the
landed commit, which follows. Seeds 0-2 of the landing commit itself run in its pre-push before it lands.

That full run is at opt-level 2, as a seed whose setup installs nothing takes up to an hour at opt-level 0. A run's
traces don't depend on it: at bdfbd3d2b, seeds 0, 1 and 2 gave fed4b647c0850b41, a22feeaf6d0264e9 and
1b586bcdd94658a6 at opt-level 0 on ws-9 and the same three at opt-level 2 on ws-8 (run/logs/dstp-B/ in the records,
storm-seeds0-2-opt0-bdfbd3d2b.log and storm-seeds0-63-opt2-bdfbd3d2b.log). That opt-level 2 run, of a setup with up to
three tries and with owners out merged, ended: 27 passed, 16 refused at the install path as DST-FINDINGS 198 says, 14
installed nothing in three tries, 6 failed the audit's floor, and seed 44 had no ending in five hours.

## Nothing installed under the seed's faults (the draw; stream C's per-seed draw is next)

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
Stream C's per-seed draw (decision 191 (a)) and its minority cuts, which keep a majority connected, are built and wait
on this landing, and then these seeds are measured again.

scenario=a_storm_holds_every_invariant seed=4 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 218138: nothing tested: nothing installed under its faults: seed 4's setup made 160 requests of the install path, of its 160, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=13 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 23933: nothing tested: nothing installed under its faults: seed 13's setup made 40 requests of the install path, of its 40, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=15 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 632016: nothing tested: nothing installed under its faults: seed 15's setup made 40 requests of the install path, of its 40, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=16 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 50796: nothing tested: nothing installed under its faults: seed 16's setup made 80 requests of the install path, of its 80, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=18 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 80273: nothing tested: nothing installed under its faults: seed 18's setup made 80 requests of the install path, of its 80, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=19 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 106686: nothing tested: nothing installed under its faults: seed 19's setup made 80 requests of the install path, of its 80, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=24 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 25677: nothing tested: nothing installed under its faults: seed 24's setup made 40 requests of the install path, of its 40, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=27 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 105458: nothing tested: nothing installed under its faults: seed 27's setup made 160 requests of the install path, of its 160, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=28 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 96201: nothing tested: nothing installed under its faults: seed 28's setup made 80 requests of the install path, of its 80, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=29 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 104871: nothing tested: nothing installed under its faults: seed 29's setup made 40 requests of the install path, of its 40, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=39 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 242403: nothing tested: nothing installed under its faults: seed 39's setup made 80 requests of the install path, of its 80, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=41 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 140831: nothing tested: nothing installed under its faults: seed 41's setup made 40 requests of the install path, of its 40, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=51 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 501872: nothing tested: nothing installed under its faults: seed 51's setup made 160 requests of the install path, of its 160, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=54 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 27343: nothing tested: nothing installed under its faults: seed 54's setup made 40 requests of the install path, of its 40, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=55 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 64132: nothing tested: nothing installed under its faults: seed 55's setup made 40 requests of the install path, of its 40, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=59 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 58071: nothing tested: nothing installed under its faults: seed 59's setup made 80 requests of the install path, of its 80, and installed no app through the front, so no caller asked anything
scenario=a_storm_holds_every_invariant seed=60 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 115669: nothing tested: nothing installed under its faults: seed 60's setup made 80 requests of the install path, of its 80, and installed no app through the front, so no caller asked anything

## The storm committed nothing (B, the suite's base)

The audit (scenarios/suite/audit.rs) keeps its strict floor: a storm whose look after the storm holds no receipt to the
bucket fails, since an audit that judged no receipt has shown nothing. At these seeds the storm installed an app but
made only a few moves, and none committed. Traced on scratch 486649b79 (prints over 7f91982b1, never pushed) at seeds 9,
22 and 61, and at seed 0, which then failed so too: each move ended unknown, failed for its runtime, unanswered, refused
by the app's rules or for no such record (seed 9 asked 1 move, seed 61 4, three refused by the policy and one for no
such record, seed 22 9 and seed 0 13). Seeds 8, 14, 25 and 34 are not traced. The fix is the storm's: at least one
committing request after its first install (B's, next).

scenario=a_storm_holds_every_invariant seed=8 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 28708: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 14, reads: 0, unjudged: 193 }
scenario=a_storm_holds_every_invariant seed=9 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 16509: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 1, reads: 0, unjudged: 215 }
scenario=a_storm_holds_every_invariant seed=14 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 27050: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 0, reads: 0, unjudged: 250 }
scenario=a_storm_holds_every_invariant seed=22 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 17306: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 6, reads: 0, unjudged: 123 }
scenario=a_storm_holds_every_invariant seed=25 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 15033: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 10, reads: 0, unjudged: 185 }
scenario=a_storm_holds_every_invariant seed=34 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 31636: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 1, reads: 0, unjudged: 245 }
scenario=a_storm_holds_every_invariant seed=61 commit=3654116520877570f2cb9927395892d4ef3a6e5e assertion=transition 8061: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 4, reads: 0, unjudged: 111 }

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

## The node keeps no vault (sim-vault, S-DOOR-03)

At 4ac4a967e the storm has one outside world with the operator's store and tells each node of its vault and root key, but
no simulated node keeps a vault: the front's shell says it keeps none, so a person's write of their own per-user key is
never sealed and is answered 503 under its key every time, and the install path never goes through. From the scenarios
binary that `temper-v2 dst` runs, at that commit, on ws-3 (opt-level 0, `env -i`, an empty directory):

scenario=a_storm_holds_every_invariant seed=3 commit=4ac4a967eb0a4db7ed4d1d48bae4e53de49f02d8 assertion=transition 41192: a request of the install path the storm left with no answer had not gone through within 193000 ms, the faults stopped
scenario=a_storm_holds_every_invariant seed=5 commit=4ac4a967eb0a4db7ed4d1d48bae4e53de49f02d8 assertion=transition 17488: a request of the install path the storm left with no answer had not gone through within 193000 ms, the faults stopped

At that commit the storm gave `Options::outside`, which turns the simulator's seam on; a later commit (ebb8a3cf6) gives
the vault the store's world itself, so the seam stays off, as serve runs its node. Neither red's cause is the seam: no
node kept a vault. Seed 3 passes at ebb8a3cf6 (trace 2dc25ce9a386ed2c), where each node's life keeps the real vault and
the shell carries out on it. On the base this branch had then (744ad35ca, before 198's fix 43ec1e0c7), seeds 0 and 1
at eede64c9c and seeds 2 and 5 at ebb8a3cf6 ended on `POST /apps/<id>/bundles was refused: 403` (DST-FINDINGS 198, as B
read it), and seed 4 installs nothing (the draw, above), so none of those counts here. After main 28ad08a22 was merged
(12feef44d), seed 3 passes (trace 6e3c763e128bf811) and seed 0 ends on the audit floor ("its look after the storm held no
receipt to the bucket"), the kind "The storm committed nothing" above; seeds 1, 2, 4 and 5 were not run there.
