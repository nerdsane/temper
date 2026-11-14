# The suite's reds

Decision 189: a red the suite finds is a finding, and it stays in the checks with its cause. Nothing in the storm, its
invariants or its bounds was changed to step around any of them.

The red lines below are the storm's red seeds at main ebffd6aee, as the background checks' after-each-landing `60-dst` printed them (seeds
0-2 and each seed this file named before; run/logs/dstp-d/storm-reds-ebffd6aee.txt in the records, from the background checks'
log). That commit has the storm's per-seed fault draw (95731eef8, decision 191 (a)) and its minority bucket cuts
(ebffd6aee, the lead's ruling of 11 November), which moved every seed's faults. Of the 24 seeds this file named at
365411652, 10 are still red there (8, 9, 13, 14, 18, 22, 25, 27, 34 and 61) and 14 pass (4, 15, 16, 19, 24, 28, 29, 39,
41, 51, 54, 55, 59 and 60); seed 0, not named before, is red. The background checks' continuous run of 0-63 names the rest.

Before the draw, at 365411652 (`work/dstp-B-suite-install`, ws-9, opt-level 0), seeds 0-63 gave 39 passed, 17 installed
nothing, 7 failed the audit's floor, and seed 44 had no ending within two hours. Traces don't depend on the opt-level:
at bdfbd3d2b, seeds 0, 1 and 2 gave fed4b647c0850b41, a22feeaf6d0264e9 and 1b586bcdd94658a6 at opt-level 0 on ws-9 and
the same three at opt-level 2 on ws-8 (run/logs/dstp-B/ in the records).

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

scenario=a_storm_holds_every_invariant seed=0 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 58527: nothing tested: nothing installed under its faults: seed 0's setup made 1 tries at the install path, each of up to 80 requests, and installed no app through the front, so no caller asked anything of one: try 1: 80 requests, 12 through, 6 still to go (next Some(Deploy(0, 1))), the last answered 503
scenario=a_storm_holds_every_invariant seed=9 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 112346: nothing tested: nothing installed under its faults: seed 9's setup made 1 tries at the install path, each of up to 80 requests, and installed no app through the front, so no caller asked anything of one: try 1: 80 requests, 8 through, 4 still to go (next Some(Deploy(1, 1))), the last answered 503
scenario=a_storm_holds_every_invariant seed=13 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 26014: nothing tested: nothing installed under its faults: seed 13's setup made 1 tries at the install path, each of up to 40 requests, and installed no app through the front, so no caller asked anything of one: try 1: 40 requests, 5 through, 4 still to go (next Some(App(1, 0))), the last answered 503
scenario=a_storm_holds_every_invariant seed=18 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 101024: nothing tested: nothing installed under its faults: seed 18's setup made 1 tries at the install path, each of up to 40 requests, and installed no app through the front, so no caller asked anything of one: try 1: 40 requests, 5 through, 4 still to go (next Some(App(1, 0))), the last answered 503
scenario=a_storm_holds_every_invariant seed=22 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 178408: nothing tested: nothing installed under its faults: seed 22's setup made 1 tries at the install path, each of up to 160 requests, and installed no app through the front, so no caller asked anything of one: try 1: 160 requests, 8 through, 6 still to go (next Some(App(2, 0))), the last answered 503
scenario=a_storm_holds_every_invariant seed=27 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 27287: nothing tested: nothing installed under its faults: seed 27's setup made 1 tries at the install path, each of up to 40 requests, and installed no app through the front, so no caller asked anything of one: try 1: 40 requests, 7 through, 5 still to go (next Some(App(1, 1))), the last answered 503
scenario=a_storm_holds_every_invariant seed=34 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 30163: nothing tested: nothing installed under its faults: seed 34's setup made 1 tries at the install path, each of up to 40 requests, and installed no app through the front, so no caller asked anything of one: try 1: 40 requests, 9 through, 6 still to go (next Some(Deploy(1, 1))), the last answered 503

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

At ebffd6aee seeds 8, 14, 25 and 61 fail so; seeds 9, 22 and 34 now install nothing (above), and seed 0, traced here
before, does too.

scenario=a_storm_holds_every_invariant seed=8 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 64179: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 0, reads: 0, unjudged: 461 }
scenario=a_storm_holds_every_invariant seed=14 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 11607: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 1, reads: 0, unjudged: 145 }
scenario=a_storm_holds_every_invariant seed=25 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 20507: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 3, reads: 0, unjudged: 248 }
scenario=a_storm_holds_every_invariant seed=61 commit=ebffd6aee89fa027a4a55bf1d7a8388a82b089d2 assertion=transition 72692: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 0, reads: 0, unjudged: 532 }

At 823b8a8b7 (outside-door's landing of S-DOOR-10, which adds the keyed app to the storm) seed 2 fails so too, where
it passed at 89b91e419, the commit before it. The background checks' after-each-landing run at 823b8a8b7 shows no other
seed newly red against 89b91e419. The keyed app's install requests and its request kind shift the seed's draws, and
this seed now falls in this class. Run once at 823b8a8b7, through ws-run:

scenario=a_storm_holds_every_invariant seed=2 commit=823b8a8b7045c5142029aa5c064f581bfc3298f4 assertion=transition 21906: the audit (S-LOG-02, S-COMMIT-02; S-LOG-02 in part: a confirmed commit is in storage): its look after the storm held no receipt to the bucket: Judged { receipts: 0, refusals: 0, reads: 0, unjudged: 322 }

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
After main f364c90c2 (module calls and the concurrent front) was merged, seed 3 ends on that audit floor too (trace
86128eada474460d), as main f364c90c2 does on its own (trace f669df5e37758357; B, ws-9): seed 3 draws FLYING=4, which
is DST-FINDINGS 202's class above. Seed 0 there passes the setup with the vault and ends on the audit floor, where main's
installs nothing. So no seed of these stands as the vault's own red or green after that merge; the one red-then-green is
seed 3 at 4ac4a967e and 12feef44d.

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
At main 14d8963e0, `temper-v2 dst` on ws-8 printed the line below, trace 8a609823c6ff1125
(run/logs/triage-storm54/dst54-14d8963e0-run.log in the records).

Red, then green, the storm's binary run alone as above at opt-level 1, by run/ws-run on ws-7, one log each (in the
records, run/logs/triage-storm54/). Each trace is the named commit's: serve's nonces (the section above) moved every
seed's trace on main after them, and inv_outside.rs is the same there as at 2ab2ae1e6.
- Seed 54 (rg2-1f927ceee-run.log). At 14d8963e0 it fails as above, trace 8a609823c6ff1125, the trace `temper-v2 dst`
  gave there at opt-level 2. With inv_outside.rs as 1f927ceee holds it, on 14d8963e0, it passes, trace
  6664114a840014c7: effects_run_after_the_commit judged 11 effects, 12 attempts and 6 outcomes over 86 bucket
  rebuilds, and effects_that_may_repeat_say_so 11 effects' labels and 14 attempts and queries. That is the fix's own
  file: inv_outside.rs is the same at 14d8963e0 and at 2ab2ae1e6, 1f927ceee's parent. At 2ab2ae1e6 seed 54 no longer
  makes that read, and it passes there and at 1f927ceee with one trace, c7af8dc67cfa321b. Its run moved between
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

scenario=a_storm_holds_every_invariant seed=54 commit=14d8963e0820a63bacfe48d1d5bc494596aaf2de assertion=transition 32351: effects_run_after_the_commit (S-WORK-07) broke: teaca29d548843eae4646f3be4859ff31-a7993ddda98ea052ab8754bd52bdf9b74-Tell-t87 in the bucket: row 33 does not decode: MachineError("Malformed { reading: \"a commit row's schema version\" }")
