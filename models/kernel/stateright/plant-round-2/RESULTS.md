# The second independent plant round

10 November 2026. This is the round `docs/MODELS.md`'s row C-11 says is still owed: plants on the `on-host` models and on the models beside the kernel's that MODELS.md marks "(new)", by agents that wrote none of them. Until now each new model's rules had been taken out only by its own author (`races`). `../plant-round/` is the first such round, on 8 November, on `on-host/log`, `on-host/timers` and `barrier-on-host`; this one follows its form.

Each plant is chosen by reading the model's README, RESULTS, source and the SPEC rows it covers, and aims at what those rows promise, not only at the rules the author lists. Each is one of five kinds: a rule taken out, a guard weakened, two steps reordered, a message dropped, a bound lifted. `plants.py` holds the harness and `plants/<model>.py` each plant as its exact edit to a scratch copy of `models/kernel/stateright`, so no model's folder changes. No model was changed by this round; what it found goes to the lead.

**How to read the tables.** A number after a property is the length of the shortest run that breaks it: the full search finds which properties fail, and each one that fails is searched again with the `small` crate's shortest-run search (`--stop=`), since Stateright's own search does not always print a shortest run. "NOT CAUGHT" means a complete search with every property holding. A stopped search or a memory cap is no result, and none is counted as a catch or a miss. A control is the model with no plant, at the size its plants use; a control with a bound lifted is "lift a bound" on the model as it stands.

**What ran.** Every run below ran on a workspace, never on the laptop, through `ws-run` (its run slots), with an address-space cap (`ulimit -v`, since `systemd-run` has no user bus there), one search thread and a 20-minute limit per search. Each section names its workspace, time and commit.

## In short

(written once every batch is in)

## compaction

S-LOG-10 (an entry leaves the log only behind a durable snapshot and the columnar copy, readable for the window, compaction on a load or a wake-up) and S-COMMIT-03's shared window. workspace-temper-v2-9, 10 November, 02:51 to 02:53 UTC, the first fourteen at `08c45d4c7` and the last two at `61c7ebda0` (they differ only by those two plants).

| Plant | What it removes or weakens (SPEC row) | Size | Caught by (shortest steps) |
|---|---|---|---|
| `control` | nothing | `default` | holds, 1,822 states |
| `control-three-moves` | nothing | `three-moves` | holds, 10,650 states |
| `control-bounds-lifted` | lift a bound: MAX_TIME 5, CRASHES 2, WINDOW 3 | `three-moves` | holds, 55,245 states |
| `compact-behind-the-copy-on-its-way` | guard weakened: compaction counts a columnar copy still being written as held (SPEC's planted defect for S-LOG-10) | `default` | `the_columnar_copy_holds_what_left_the_log` (7) |
| `compact-behind-the-snapshot-on-its-way` | guard weakened: compaction counts a snapshot still being written as durable (S-LOG-10) | `default` | `every_confirmed_move_reads_from_the_log_or_a_snapshot` (7) |
| `columnar-copy-counts-at-its-start` | guard weakened: the copy counts as held once its write begins, and a crash leaves that (S-LOG-10, "the columnar copy holds it") | `default` | **NOT CAUGHT** (1,656 states) |
| `snapshot-index-misses-its-newest-key` | a snapshot's dedup index drops the newest key it covers (S-COMMIT-03) | `default` | `a_repeat_in_the_window_gets_its_first_receipt` (4) |
| `history-window-one-tick-short` | bound: compaction takes an entry one tick before its window ends (S-LOG-10, S-READ-05) | `default` | `a_move_in_the_window_reads_from_the_log` (8) |
| `dedup-keeps-keys-past-the-window` | bound lifted: dedup answers a repeat from its first receipt past the window (S-COMMIT-03) | `default` | **NOT CAUGHT** (1,822 states) |
| `wake-up-cleared-when-nothing-to-take` | the author's early draft, put back: a wake-up that finds nothing yet clears itself (S-LOG-10, S-WORK-01) | `default` | `at_rest_nothing_outlasts_the_window_in_the_log` (9) |
| `crash-loses-the-wake-up` | message dropped: a crash loses the wake-up (S-WORK-01) | `default` | `at_rest_nothing_outlasts_the_window_in_the_log` (9) |
| `wake-up-set-behind-the-newest-entry` | reorder: each commit moves the wake-up to its own entry, not the oldest | `three-moves` | `at_rest_nothing_outlasts_the_window_in_the_log` (9) |
| `next-wake-up-skips-the-oldest-left` | reorder: after a wake-up the next is set for the entry after the oldest left | `three-moves` | `at_rest_nothing_outlasts_the_window_in_the_log` (10) |
| `next-wake-up-set-from-before-the-compaction` | reorder: the next wake-up is set from where compaction started, not where it ended | `three-moves` | NOT CAUGHT, explained (10,832 states) |
| `a-wake-up-never-fires-a-load-does` | step taken out: no wake-up fires, only loads compact (S-LOG-10, B-07) | `default` | `at_rest_nothing_outlasts_the_window_in_the_log` (8) |
| `a-load-never-compacts` | step taken out: a load does not compact, only a wake-up does (S-LOG-10) | `default` | **NOT CAUGHT** (1,822 states) |

**Findings.**

- **C-1. What the columnar copy durably holds has no ghost.** `columnar-copy-counts-at-its-start` lets a host count the copy as held from the moment its write starts; a crash then loses the write, and compaction takes entries the copy never got. `the_columnar_copy_holds_what_left_the_log` reads `columnar_to`, which is the host's own belief, so it holds. The snapshot has what the copy lacks: with `what_is_durable_is_what_a_crash_leaves` out, a crash puts `snapshot_to` back to what was stored, so the loss shows. SPEC's planted defect for S-LOG-10 is "let compaction drop log entries before the columnar copy confirms it holds them", and "confirms" is exactly what this model cannot tell from believes. The model needs a ghost `columnar_sealed_to`, set only by `FinishColumnar` and kept across a crash, read by `the_columnar_copy_holds_what_left_the_log` in place of `columnar_to`, and a rule for the copy like the snapshot's.
- **C-2. "Past the window a repeat is new" is not read.** `dedup-keeps-keys-past-the-window` answers a repeat from its first receipt forever, and nothing fails. The witness `a_repeat_past_the_window_is_new` is reached, but it reads no repeat: it is true once any entry is older than the window. MODELS.md's S-COMMIT-03 row cites "past the window a repeat is new (`compaction`'s ... witnesses)". S-COMMIT-03: "compaction keeps that index for the one 30-day window dedup shares with history reads (S-LOG-10), after which a repeat is treated as new". The model guards one side of the shared window (`one_window_for_dedup_and_history` keeps dedup from being shorter) and not the other. It needs `Repeat` enabled past the window and a property that a repeat past the window is not answered from the index (or, if Sesh reads "may apply again" as allowed rather than promised, a witness that such a repeat is taken as new, so the witness's name is true).
- **C-3. The load half of "compaction runs when an actor next loads, or by a wake-up" is unguarded.** `a-load-never-compacts` changes nothing a property reads, because `at_rest_nothing_outlasts_the_window_in_the_log` leaves loads out of what "at rest" waits for, so the wake-up alone keeps it. That is sound for an idle actor. It means a host that never compacts on a load passes; for a busy actor whose wake-up is late or lost, nothing bounds the log. If SPEC means the load trigger as a promise, the model needs a property such as "after a load, no entry both guards allow to go is still in the log". If it is only a cost, nothing is owed. For the lead to decide.
- `next-wake-up-set-from-before-the-compaction` is explained: it can only set the next wake-up for an entry at or before the oldest left, so the wake-up comes early and finds nothing more; an early wake-up costs a wake-up, not a promise. Its sibling `next-wake-up-skips-the-oldest-left`, which sets it late, is caught.

## board

S-VERIFY-02, S-EVOLVE-03 and S-EVOLVE-10 on one node, S-CLUSTER-02's start and S-CLUSTER-01's one-node form: the pointer, the row handlers read on `ctx.board()`, the drain, an older life, the answer. The README's findings F-1 to F-4 are the author's and are not counted again. workspace-temper-v2-3, 10 November, 02:56 to 03:00 UTC, at `938ec8d04` (this branch's `61c7ebda0` plus `plants/board.py`). Each search on one thread, but `control-two-asks` and the two-deploys plant on four.

| Plant | What it removes or weakens (SPEC row) | Size | Caught by (shortest steps) |
|---|---|---|---|
| `control` | nothing | `default` | holds, 7,699 states |
| `control-restart` | nothing | `restart` | holds, 22,471 states |
| `control-two-from-one-base` | nothing | `two-from-one-base` | holds, 24,274 states; the 4 witnesses the author's RESULTS lists as not reached there (it has no moves) are not reached |
| `control-two-actors` | nothing, at a size the model has and no check runs | `two-actors` | holds, 10,369 states |
| `control-two-asks` | nothing | `two-asks` | holds, 977,774 states |
| `control-bounds-lifted-work` | lift a bound: two actors, two reads | `default` ACTORS=2 READS=2 | holds, 382,301 states |
| `control-bounds-lifted-restarts` | lift a bound: two restarts, no plant | `restart` RESTARTS=2 | **fails with no plant:** `a_position_never_goes_back_along_an_actors_log` (30), `no_move_lands_under_old_rules_after_the_answer` (32). The model's, not the protocol's: finding B-1 |
| `a-move-takes-its-bundle-at-landing` | reorder: the position read at the start, the bundle at landing (S-EVOLVE-10) | `default` | `each_move_runs_under_what_the_pointer_named` (22) |
| `drain-counts-only-moves` | rule narrowed: the drain skips open reads (S-CLUSTER-01, S-POLICY-04) | `default` | `a_read_after_the_answer_is_under_the_new_rules` (24) |
| `drain-ends-once-a-write-has-landed` | guard weakened: a handler leaves the drain once its write lands, before its reply (S-CLUSTER-01) | `default` | `a_read_after_the_answer_is_under_the_new_rules` (24) |
| `drain-ends-at-the-reply-before-the-write-lands` | guard weakened: the drain takes a reply as the end with the write still on its way ("can still land") | `default` | `no_move_lands_under_old_rules_after_the_answer` (25), `a_read_after_the_answer_is_under_the_new_rules` (26) |
| `answer-once-adopted-not-once-drained` | guard weakened: answered at adoption, before the drain passes (S-CLUSTER-01, S-EVOLVE-03) | `default` | `no_move_lands_under_old_rules_after_the_answer` (23), `a_read_after_the_answer_is_under_the_new_rules` (23) |
| `a-deploys-signal-to-its-node-is-lost` | message dropped: the deploy handler's word to its node (S-EVOLVE-03) | `default` | `the_row_catches_up_with_no_one_asking` (18) |
| `restart-loses-the-older-lifes-owner-records` | message dropped: a restart forgets which actors the old life held (S-CLUSTER-01's default) | `restart` | `no_move_lands_under_old_rules_after_the_answer` (27) |
| `the-older-life-settles-at-a-claim-before-its-snapshot` | guard weakened: the old life's actor counts as settled once claimed, before its first snapshot | `restart` | `no_move_lands_under_old_rules_after_the_answer` (30) |
| `a-handler-starts-before-its-actors-first-snapshot` | guard weakened: a handler starts on a claimed actor before its first snapshot (section 0, S-CLUSTER-02) | `restart` | `a_position_never_goes_back_along_an_actors_log` (27) |
| `a-restart-keeps-the-older-lifes-row` | step taken out: the new life serves the old row without reading the pointer (S-CLUSTER-02) | `restart` | `the_row_catches_up_with_no_one_asking` (20) |
| `writes-land-out-of-their-handlers-order` | reorder: an actor's writes land in any order (S-VERIFY-02) | `default` | `a_position_never_goes_back_along_an_actors_log` (24) |
| `the-control-actor-serves-before-its-snapshot` | guard weakened: the control actor serves before its first snapshot (section 0, S-VERIFY-02) | `restart` | `the_pointer_moves_only_from_its_parent` (11), `the_row_catches_up_with_no_one_asking` (20) |
| `a-move-replies-before-its-write-lands` | rule taken out: a reply before its write lands (S-LOG-02) | `restart` | NOT CAUGHT, explained (28,048 states) |
| `the-node-takes-a-signal-while-an-ask-is-out` | guard weakened: with an ask out, the turn still takes a signal (S-EVOLVE-03) | `default` | NOT CAUGHT, explained (7,836 states) |
| `the-node-takes-a-signal-while-an-ask-is-out-two-deploys` | the same | `two-deploys` | NOT CAUGHT, explained (202,245 states) |
| `starts-wait-while-a-deploy-is-unanswered` | step added: no handler starts from a deploy's landing to its answer, a freeze (S-EVOLVE-03, S-VERIFY-02) | `default` | **NOT CAUGHT** (5,922 states) |
| `variant-window-across-lives-restart` | not a plant: section 0's restore window kept across lives (B-1) | `restart` | holds, 22,899 states |
| `variant-window-across-lives-two-restarts` | the same, at two restarts | `restart` RESTARTS=2 | holds, 125,867 states, every witness reached |
| `variant-window-across-lives-two-restarts-without-the-window` | the same, with `a_restore_stops_at_the_first_snapshot` out | `restart` RESTARTS=2 | 4 properties fail (13 to 31), so the variant still needs the rule |

**Findings.**

- **B-1. Past one restart the model reports failures the host can't have.** With RESTARTS=2 and no plant, two properties fail. Life 0 leaves a write on the wire; life 1 stores its first snapshot of that actor; a second restart clears the per-life `Actor::snapshot` flag, so `LateLands` lands life 0's write in life 2. On section 0's host the restore takes the newest area that holds a snapshot, life 1's, so life 0's file is in no later restore. The variant in `plants/board.py` keeps, per actor and for the control actor, the newest life whose first snapshot is stored, and tags each late write with its life; it holds at two restarts with every witness reached, and still fails without the author's restore rule. So the fault is the model's bookkeeping, on the side of too many runs, not too few: nothing it holds is weakened, but a chain of two failures can't be checked with it, the same reach the barrier review found missing in `barrier-on-host`. The model needs that per-actor fact in place of the flag. In the same code, `Restart` with no tail overwrites `control.late` with `None`, which drops an older life's late control entry.
- **B-2. "No gap" has no property.** S-EVOLVE-03: the barrier "stops no new move", and "reads and moves continue across the deploy with no gap"; S-VERIFY-02: the app "serves its old hash with no gap while admission runs and across the flip". A freeze, with no handler allowed to start from a deploy's landing to its answer, passes every property and keeps every witness: `a_move_commits_while_a_deploy_waits_for_its_answer` is reached by a move that started before the landing. The model needs a property that while a deploy is unanswered, `Start` stays enabled on any actor with its first snapshot stored, a row and budget left (read through `next_state`, as `at_rest` is), or at the least a witness that a handler starts after a deploy landed and before its answer.
- `a-move-replies-before-its-write-lands` is explained: the handler leaves `open` at the reply and its write never lands, so nothing under old rules lands after the answer. "A reply only once its write is durable" is S-LOG-02, which `node-core`'s `every_ok_reply_is_durable` holds; the drain's half of the same mistake is caught (`drain-ends-at-the-reply-before-the-write-lands`).
- `the-node-takes-a-signal-while-an-ask-is-out`, at both sizes, is explained: each ask keeps its own `from_before_a_hearing` (the F-2 fix), so what was heard wanted is kept, and taking turns while an ask is out is safe. It is the guard F-2 made unnecessary.

Not run: the ties, `races`, any plant at `two-asks`, and plants at two restarts on the variant.

## grants

S-POLICY-03, 04, 05, 09, 10 and 11 as entries of the control actor's log: who may change the owners and give a role, what an approval is bound to, who may approve, what a node may decide under. workspace-temper-v2-4, 10 November, 02:57 to 03:02 UTC, at `fb39f6bd9` (this branch's `61c7ebda0` plus `plants/grants.py`). Each search on one thread, but `control-long` and `control-lease-bounds-lifted` on four. Each control's state count is the author's. A row marked `+probe` is the same plant with one property added in the scratch copy: the property SPEC's words ask for, offered as a proposal, not a change to the model. Witnesses the author's RESULTS lists as not reached at a size are not reached there; no other witness moved but where a row says so.

| Plant | What it removes or weakens (SPEC row) | Size | Caught by (shortest steps) |
|---|---|---|---|
| `control`, `control-two-versions`, `control-lost-tail`, `control-adoption`, `control-lease` | nothing | each named | holds: 32,187, 44,213, 200, 1,622 and 7,688 states |
| `control-long` | lift a bound: four entries at the door | `long` | holds, 873,559 states |
| `control-lease-bounds-lifted` | lift a bound: three changes, both leases lapse, a lost tail | `lease` ENTRIES=3 LEASES_LOST=2 TAILS_LOST=1 | holds, 289,814 states |
| `last-owner-counted-with-the-erased` | guard weakened: the last-owner guard counts an erased owner's row (S-POLICY-09) | `default` | **NOT CAUGHT** (32,203 states); `+probe`: `probe_no_move_takes_the_last_live_owner` (6) |
| `a-member-deploys` | guard weakened: a member with no owner grant moves the served version (S-POLICY-05, S-POLICY-10) | `default` | **NOT CAUGHT** (35,473 states); `+probe`: `probe_each_deploy_was_an_owners` (2) |
| `a-member-makes-a-link` | guard weakened: a member makes an anyone-with-the-link grant (S-POLICY-11, S-POLICY-03) | `default` | **NOT CAUGHT** (35,641 states); `+probe`: `probe_each_link_change_was_an_owners` (2) |
| `a-member-takes-a-role` | guard weakened: a member revokes another person's role (S-POLICY-03, 04) | `default` | **NOT CAUGHT** (32,637 states); `+probe`: `probe_each_role_taken_was_by_an_owner` (4) |
| `the-approver-is-never-called` | message dropped: the approver is never called, and its answers still commit (S-POLICY-10) | `default` | **NOT CAUGHT** (13,979 states); `+probe` (4), and the probe fails with no plant in too (4) |
| `approval-bound-to-the-content-at-its-ask` | an approval checked against what was live at the ask, not at the answer (S-POLICY-05's planted defect) | `two-versions` | `each_approval_took_effect_on_what_it_was_shown` (6) |
| `platform-records-an-owner-beside-one-live-owner` | bound off by one: the platform records an owner while one live owner remains (S-POLICY-09, S-AUTH-03) | `default` | `each_change_of_owners_was_a_current_owners` (2) |
| `an-erased-owner-still-acts` | guard weakened: the door lets an erased owner's pseudonym act (S-POLICY-09) | `default` | `each_change_of_owners_was_a_current_owners` (4), and four more (4 to 6) |
| `a-lost-change-stays-in-the-doors-view` | message dropped: a lost commit stays in the door's memory (S-POLICY-04's planted defect, L2-105) | `default` TAILS_LOST=1 | `each_change_of_owners_was_a_current_owners` (4), and five more (4 to 6) |
| `fold-forgets-a-revocation` | the shared fold keeps a revoked role (S-POLICY-04's projection) | `default` | NOT CAUGHT, explained |
| `answer-counts-a-read-served-not-heard` | reorder: the barrier counts a read once served, before the node adopted it (S-POLICY-04, S-CLUSTER-01) | `adoption` | `no_node_decides_under_what_an_answered_change_replaced` (5) |
| `renew-before-adopting-the-read-on-its-way` | reorder: a lapsed node renews before it adopts its caught-up read (S-POLICY-04) | `lease` | `no_node_decides_under_what_an_answered_change_replaced` (8) |
| `renew-one-change-behind` | bound off by one: renews one change behind the log (S-POLICY-04, S-CLUSTER-01) | `lease` | `no_node_decides_under_what_an_answered_change_replaced` (7) |
| `renew-caught-up-to-what-is-answered` | guard weakened: renews once every answered change is adopted, not every committed one (S-POLICY-04's words) | `lease` ENTRIES=3 | NOT CAUGHT, explained (58,724 states) |
| `hear-renews-a-lost-lease` | the author's early draft, put back: any reply heard renews a lapsed lease (S-CLUSTER-01) | `lease` | `no_node_decides_under_what_an_answered_change_replaced` (8) |
| `the-barrier-never-answers` | step taken out: no change is ever answered (S-POLICY-04) | `lease` | no property fails; only the witness `a_change_is_answered_with_a_node_behind_it_lost` goes unreached. Explained below, and it is G-6 |

**Findings.**

- **G-1. An approver's answer commits with no call to the approver, in the model as it stands.** With no plant, the probe `each_approver_answer_follows_its_call` fails in 4 steps: an ask, it lands, then `ByApprover { decision: 0 }` and it lands, with no `AskApprover` before it. The model proposes `ByApprover` for any decision at any time. S-POLICY-10: a request "first goes to the app's approver", and "the answer is journaled under the approver's version and the input hash". The model needs a guard on the step, `ByApprover { decision }` only for a decision in `approver_asked`, and that property.
- **G-2. The last live owner can be taken once any owner has been erased.** First gives ownership to Second, First is erased, Second takes Second's own ownership: 6 steps with the guard counting an erased owner's row, and nothing fails, because `a_live_app_has_an_owner_unless_its_last_was_erased` excuses any `Erased` entry in the log, not only the erasure that left no live owner. S-POLICY-09: a change "never removes the last owner". The property should excuse only an erasure of the last live owner, or a property per `TakeOwner` should say that before it `from` was not a live owner or two were live.
- **G-3. Nothing reads who moved the served version.** A member's deploy passes. S-POLICY-05: a change "takes effect only as a committed grant or the approved change"; S-POLICY-10: the standing policy changes "only by an owner's move". The model needs `each_deploy_was_an_owners`. Decision 134 (an agent acting for a person holds that person's grants at the policy door) widens who counts here, and the model's door still refuses an agent: the property should be written to that reading.
- **G-4. Nothing reads who made a link grant.** A member's link passes. S-POLICY-11: "a move that policy allows makes such a grant"; S-POLICY-03: no principal gives "a grant that policy does not allow". `no_one_gave_what_they_may_not_give` reads only `GiveRole`; it should read `GiveLink` too.
- **G-5 (minor). Nothing reads who revoked a role.** Taking a role away raises no one, so S-POLICY-03's proof doesn't need it, but it is still a grant change that must be "a move that policy allows" (S-POLICY-03, 04). The same property, extended to `TakeRole` and `TakeLink`.
- **G-6 (minor). Nothing says a change is ever answered.** That is `barrier-on-host`'s "each change is answered", and here a stuck barrier shows only as one witness unreached at `lease`; at `adoption` that witness is unreached anyway, so a stuck barrier there shows nothing. A witness per size that some change is answered, or a cycles check as `barrier-on-host` runs, would read it.
- `fold-forgets-a-revocation` is explained: the door and the properties share `fold`, so a mistake in the projection is invisible to the model, as its README says. `models/grants-tie`, which reads `grants_in` back against the code, is what would catch it (not run here).
- `renew-caught-up-to-what-is-answered` is explained: a renewed node behind a committed but unanswered change holds that change's answer back, since `may_answer` waits for it, so "applies to every move and read decided after it is answered" still holds. SPEC's "every change committed meanwhile" is stronger than that promise needs here.

Not run: the ties, `races`, and any plant at `long`.

## permitted-follow-ons

S-AUTH-06 (what admission's proof of a follow-on has to say, over a family of bundles) and S-AUTH-04 (the door at fire). Decision 157's reading is the author's and is not counted again. workspace-temper-v2-3, 10 November, 02:57 to 02:59 UTC, at `dbf05a7be` (this branch's `61c7ebda0` plus the two plants files). A row marked `+proposed` is the plant with a candidate property or step added in the scratch copy, to show that the fix catches it; each candidate also holds on the model with no plant (`proposed-properties-hold`, 35 states, and 54 with a role given back; the owner-revocation step, 75).

| Plant | What it removes or weakens (SPEC row) | Size | Caught by (shortest steps) |
|---|---|---|---|
| `control` | nothing | `default` | holds, 16 states; `a_revoked_member_takes_the_declared_path` not reached, as at the author's `default` |
| `control-revocation` | nothing | `revocation` | holds, 35 states |
| `control-bounds-lifted` | lift a bound: REVOCATIONS=3 | `revocation` | holds, 35 states: the same space, since a role can be revoked only once (P-4) |
| `obligation-dropped` | SPEC's planted defect: admission drops the follow-on obligation, so L2-045's bundle is admitted | `default` | `what_is_admitted_runs_its_follow_on_for_each_armer` (1) |
| `obligation-asks-only-the-member` | guard weakened: a bundle anyone may arm is checked for the member alone ("any principal the policy lets arm") | `default` | `what_is_admitted_runs_its_follow_on_for_each_armer` (1) |
| `door-ignores-a-revocation` | guard weakened: at fire the door doesn't read what the armer holds now (S-AUTH-06, S-AUTH-04) | `revocation` | **NOT CAUGHT** (32 states; a witness goes unreached); `+proposed` (3) |
| `door-reads-the-grant-as-it-was-at-arming` | reorder: the door decides at arming and applies it at fire | `revocation` | **NOT CAUGHT** (44 states); `+proposed` (3) |
| `refused-fire-leaves-the-record-armed` | rule out (`undecided_is_refused`) and a refused fire with no path leaves the record armed, not marked Stuck ("never leaves its record stuck") | `revocation` | **NOT CAUGHT** (67 states); `+proposed` (2) |
| `declared-path-step-dropped` | message dropped: a fire the door refuses is lost, so the declared path is never taken | `revocation` | **NOT CAUGHT** (32 states; a witness goes unreached); `+proposed` (2) |
| `owner-armed-bundles-need-no-path` | guard weakened: admission asks for a declared path only where a member can arm | `revocation` | **NOT CAUGHT** (47 states); with an owner's grant revocable, `a_refused_follow_on_leaves_no_record_stuck` (3) |
| `door-at-fire-asks-the-arming-statement` | guard weakened: at fire the door asks the arming statement, not the follow-on's (S-AUTH-04) | `revocation` | NOT CAUGHT, explained |
| `a-refusal-is-journaled-only-for-a-revocation` | a refusal at fire is journaled only when the role was revoked (S-WORK-09) | `revocation` | NOT CAUGHT, explained |
| `a-role-comes-back` | lift a bound, no plant: a role revoked and given back | `revocation` REVOCATIONS=2 | holds, 54 states |

**Findings.**

- **P-1. The door at fire is not read.** S-AUTH-06: "at fire time the follow-on still passes the one door". `no_follow_on_goes_through_with_no_permit` reads a ghost that only the branch for the removed rule sets, so a door that ignores a revocation, or applies at fire what it decided at arming, passes. Proposed: the fire sets a ghost from the grants it meets, and `a_follow_on_passes_only_with_the_role_it_needs_at_fire` says a passed fire had `pass.lets(who)` and, for a member, the role held at fire. It catches both plants in 3 steps.
- **P-2. "Stuck" is read from a label, not from the record.** S-AUTH-06: a refused follow-on "never leaves its record stuck, unable to move again although its state has an outgoing action". A refused fire that leaves the record armed, or a refusal path that is lost, is never labelled Stuck, so `a_refused_follow_on_leaves_no_record_stuck` holds. Proposed: `an_armed_record_is_moved_by_its_fire`, that the status is never Stuck and an armed record's fire gives it another status. It catches both in 2 steps.
- **P-3. An owner's grant is never taken back.** Decision 157 reads that a path is needed "since a grant can be taken back between arming and firing", and the model takes back only a member's role, so admission excusing owner-armed bundles from a declared path is not caught. Proposed: a step that takes back an owner's grant (another owner removes them, as in `grants`). With it the plant is caught in 3 steps and the model holds without it.
- **P-4 (minor).** REVOCATIONS above 1 changes nothing, since nothing gives a role back; `a-role-comes-back` shows the model holds when one can.
- `door-at-fire-asks-the-arming-statement` is explained: in an admitted bundle the follow-on's statement allows everyone the arming statement allows, and the policy doesn't change between arming and fire here. A redeploy between them is S-POLICY-04's barrier, not this model's.
- `a-refusal-is-journaled-only-for-a-revocation` is explained: in this family a revocation is the only way a fire can be refused.

## module-review

S-VERIFY-08's review step, with S-VERIFY-01 and S-EVOLVE-12: a pass on each module, a rejection final, no reviewer a typed refusal, each answer stored through replay, re-admission and a new reviewer. The README's two readings for Sesh (decision 157) are the author's and are not counted again. workspace-temper-v2-3, 10 November, 02:59 to 03:05 UTC, at `dbf05a7be`. `+proposed` rows as above; each candidate holds with no plant (373,148 states, or 746,296 with the reviewer-gone step). Each control's state count and unreached witnesses are the author's.

| Plant | What it removes or weakens (SPEC row) | Size | Caught by (shortest steps) |
|---|---|---|---|
| `control`, `control-one`, `control-two-reviewers`, `control-three` | nothing | each named | holds: 373,148, 3,614, 338,636 and 24,011 states |
| `control-bounds-lifted` | lift a bound: two crashes, two reviewer changes | `one` CRASHES=2 REVIEWER_CHANGES=2 | holds, 21,493 states |
| `control-new-verifier-refuses` | nothing, at a size edited in the copy so the new verifier's steps refuse bundle 0 | `default`, edited | holds, 373,148 states; `a_readmission_under_another_reviewer_keeps_the_stored_review` not reached there |
| `a-silence-reads-as-a-pass` | guard weakened: a deadline's silence gives no reason ("no reviewer ... reachable refuses it with a typed reason"; #181) | `default` | `an_admitted_bundle_has_a_pass_on_each_module` (7), `a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason` (7) |
| `a-silence-goes-unsaid-beside-a-rejection` | a refusal naming a rejection leaves out that another module went unanswered | `default` | `a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason` (7) |
| `approval-passes-a-refusal-for-no-reviewer` | guard weakened: an approval may pass a refusal for no reviewer (S-VERIFY-01, "counted as failed") | `default` | `an_admitted_bundle_has_a_pass_on_each_module` (6) |
| `approval-passes-a-refusal-a-step-made` | guard weakened: an approval may pass a refusal a deterministic step made | `default` | `no_bundle_a_deterministic_step_refused_is_admitted` (8) |
| `end-waits-only-for-asks-in-flight` | reorder: admission ends before a module is asked ("a pass ... on each module") | `default` | `an_admitted_bundle_has_a_pass_on_each_module` (3), and three more (4 to 5) |
| `a-rejection-is-final-only-under-its-reviewer-version` | a rejected module is asked again once a new reviewer version is configured ("final for that proposal") | `default` | `no_proposal_the_reviewer_rejected_is_admitted` (10) |
| `a-crash-forgets-the-start` | message dropped: a crash loses admission's journaled start, and the proposal begins again | `default` | `no_proposal_the_reviewer_rejected_is_admitted` (11) |
| `replay-asks-again-after-a-silence` | a replay or re-admission asks again where the stored answer is a silence ("never ask again") | `default` | `replay_and_readmission_ask_the_reviewer_nothing` (8), `a_replay_comes_to_the_verdict_first_reached` (8) |
| `the-deadline-never-fires` | message dropped: the deadline's Nothing never comes | `default` | **NOT CAUGHT** (119,780 states; a witness goes unreached); with a reviewer that can go for good, `at_rest_every_proposal_has_ended` (5) |
| `readmission-keeps-the-old-verdict` | rule out: a background re-admission keeps the first verdict and runs nothing new (S-EVOLVE-12) | `default` | **NOT CAUGHT** (373,148 states) |
| `readmission-keeps-the-old-verdict-new-verifier-refuses` | the same, where the new verifier's steps refuse the bundle | `default`, edited | **NOT CAUGHT** (373,148 states); `+proposed` (9) |
| `ends-unknown-while-its-holder-runs` | guard weakened: an admission is journaled unknown, so refused, while its holder still runs (S-VERIFY-01) | `default` | **NOT CAUGHT** (1,113,156 states); `+proposed` (3) |

**Findings.**

- **R-1. Nothing makes the deadline necessary.** S-VERIFY-08: "no reviewer configured or reachable refuses it with a typed reason". The model's reviewer can always still answer, so `at_rest_every_proposal_has_ended` never needs the deadline's Nothing, and taking the deadline out shows only as a witness unreached. Proposed: a step `ReviewerGone`, after which only the deadline answers. With it the plant fails in 5 steps.
- **R-2. No size lets a new verifier's steps refuse anything.** S-VERIFY-08 and S-EVOLVE-12 promise background re-admission under the new verifier. Every size has `steps_pass [[true,true],[false,false]]`, so a verifier change never changes a step's verdict, and a re-admission that runs nothing new passes; it passes too at a size where the new verifier refuses bundle 0, since `a_readmission_refuses_only_for_the_new_verifier` reads only the other direction. Proposed: a size with `[true,false]`, with its own witness pins (one witness is unreached there), and `a_readmission_refuses_what_the_new_verifiers_steps_refuse`, which catches the plant in 9 steps.
- **R-3 (minor). A proposal can end unknown while its holder still runs.** S-VERIFY-01 refuses a bundle "only for a false or unproven claim or a failed gate step", and a start ends unknown when it has no end. Ending a running admission unknown refuses a good bundle, and no property reads it. Proposed: `a_proposal_ends_unknown_only_once_its_holder_changed`, a ghost set at `EndsUnknown` while the life that began it is current. It catches the plant in 3 steps.

## How to run it

On a workspace, from a checkout of this branch:

```sh
ws-run bash -c 'ulimit -v 12000000; MEM_GB=10 python3 -I models/kernel/stateright/plant-round-2/plants.py <model> [plant ...]' plants
```

The trailing word `plants` makes `ws-run` skip the build-output seed and the compile cache. Each plant's whole printout is in `~/.local/state/plant-round-2/out/<model>/` on the workspace.
