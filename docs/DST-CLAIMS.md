# What the DST suite holds, promise by promise

Written Fri 13 Nov 2026, 11:19 am New York (decision 204 (a)).

The rows of S-COMMIT-01, S-COMMIT-03, S-COMMIT-04, S-COMMIT-05, S-LOG-03, S-LOG-08, S-LOG-11 and S-LOG-12 were updated Fri 13 Nov 2026, 4:49 pm New York, from main's tree and the hand-break runs each row names.

Decision 204 (a) retired every scenario outside `scenarios/suite`, with the test apps, plants and canaries only they used. This list replaces them. It covers each of the 71 SPEC promises whose route is `dst` (`promises/routes.txt`; SPEC is kept outside this repo, at `TEMPER_V2_SPEC`), and says what in the suite holds that promise now. It is unfinished on purpose: most rows are not covered yet, and each one says so.

Everything here was read from main's tree and from the runs recorded when each plant was filed. Nothing was rerun to write it. A plant is named by its file under `plants/<ID>/`, and an invariant by the name its failure line gives it.

## How a row is read

- **covered**: a suite invariant names the promise in its `covers()` and in its covers line. A plant of the promise's own planted defect, written by a stream other than the invariant's owner (`by:`), was caught with that invariant breaking first on the failed-seed line. Nothing on record limits the claim to part of the promise.
- **partly**: as covered, except that the record limits the claim to part of the promise. The row says which part is missing.
- **not covered yet**: anything else. That includes a claim that no plant of the promise's own defect has earned, and an invariant that judges the promise in its code but names nothing in `covers()`.

Even a covered row counts in `temper-v2 status` only while the storm passes its seeds at main's tip, and the storm has red seeds (`scenarios/suite/RED.md`).

## Counts

| State | Promises |
|---|---|
| covered | 1 |
| partly | 4 |
| not covered yet: judged only by the deleted scenarios | 35 |
| not covered yet: named by no scenario, old or new | 31 |
| **all `dst` promises** | **71** |

Of the 66 not covered yet, 3 carry a suite claim that no plant of their own defect has earned (S-LOG-02, S-AUTH-07, S-EVOLVE-03). Another 13 are judged in suite code that claims nothing (S-COMMIT-01, S-COMMIT-03, S-COMMIT-04, S-LOG-02, S-LOG-03, S-TENANT-07, S-AUTH-01, S-AUTH-02, S-AUTH-08, S-POLICY-01, S-POLICY-04, S-MODULE-11, S-DOOR-02; S-LOG-02 is in both).

## Covered

| ID | Promise | Judge | Plant caught |
|---|---|---|---|
| S-DOOR-03 | One vault per tenant | `values_sealed_at_their_version` (`inv_vault.rs`) | All four by the plant writer: SPEC's own defect, `a-value-is-sealed-with-no-associated-data`, and its variant, `a-value-is-sealed-under-a-key-only-its-node-holds` (caught at seeds 1, 3, 4, 6 and 11 of 0-15 on d84ec4ba7). Also `a-vault-key-write-is-not-asked-of-the-policy` and `a-value-is-put-at-a-version-no-commit-sealed`. SPEC's one-node-disk variant can't be reached: the vault keeps nothing on a node. `made_keys_in_the_table` claims this promise too; its own plant was missed and isn't on main. |

## Partly

| ID | Promise | Judge and plant caught | Missing |
|---|---|---|---|
| S-COMMIT-02 | Outcomes never claim more than the kernel knows | `a_later_answer_sees_a_receipt` (`inv_durable.rs`). Plant `a-failed-listing-reads-as-no-files` (SPEC's own defect: a store read error read as absent) broke first at 9 of seeds 0-63 on 3f3f44dea. | Only a store read error read as absent, and receipts seen by later answers, are judged. 4 plants were retired with the old scenarios. |
| S-WORK-04 | Nothing polls | `a_deploy_asks_once` (`inv_deploy.rs`). Plant `a-deploy-asks-its-answer-again-until-it-comes` (a wait as a repeating ask) was red at seed 41 on 96192753a. | Only a deploy's ask for its barrier answer is judged. Not judged: SPEC's other case, a day-long wait on an unchanging record costing no commits, reads or wake-ups. |
| S-WORK-07 | Outside effects run after the commit, through the egress door | `effects_run_after_the_commit` (`inv_outside.rs`). Plant `an-at-most-once-call-is-sent-again-after-a-transient-answer` (SPEC's at-most-once variant) was caught at storm seed 6 on cbd4663fa and 6e9dcbaff. | The row's main defect can be planted only at the reply fence, where temperd's audit breaks first. Not judged: at least once, typing an answer by its status, decoding, and fairness across destinations. 1 plant was retired with the old scenarios. From 404fd12e2 on, a pass counts for this row only on the seeds where the judge judged one or more events. At the fresh 60-dst there, storm seed 2 was the one of seeds 0-2 to pass, and this judge judged nothing on it, so the row doesn't count: the storm's outside calls don't reach the judges yet. |
| S-DOOR-12 | Effects that may repeat say so | `effects_that_may_repeat_say_so` (`inv_outside.rs`). Plants `may-repeat-only-when-sent-without-a-key` (SPEC's own defect) and `an-unknown-is-sent-again-without-its-status-query` were caught at storm seed 6 on cbd4663fa and 6e9dcbaff. | SPEC's third variant, an attempt after the done answer, is judged but not planted. The policy sheet's label and the consequence class aren't judged. The status query is held as journaled, not as sent. From 404fd12e2 on, a pass counts for this row only on the seeds where the judge judged one or more events. At the fresh 60-dst there, storm seed 2 was the one of seeds 0-2 to pass, and this judge judged nothing on it, so the row doesn't count: the storm's outside calls don't reach the judges yet. |

## Not covered yet: judged only by the deleted scenarios

Each of these had at least one covers line in a scenario that decision 204 (a) retired, and no suite judge whose claim a plant of its own defect has earned. The "old" column counts the retired scenarios' covers lines that named the promise.

| ID | Promise | What holds it now | Old | Plants retired |
|---|---|---|---|---|
| S-VERIFY-02 | The serving pointer moves only to an admitted hash | nothing in the suite | 14 | 0 |
| S-VERIFY-05 | One meaning, in one step | nothing in the suite. `checks/49-one-meaning` and `checks/49-quint-walks-the-step` hold it by structure, not by its `dst` route | 11 | 1 |
| S-COMMIT-01 | One move, one commit record | no claim. `commit_time_moves_only_forward` (`inv_commit.rs`) judges its commit time: in each log, each commit's time is no earlier than the one before, and each record it writes has that time as its updated stamp and the time of its first write as its created stamp. `covers()` is empty, and no plant by another hand is filed. A hand-break that stamps a move with its holder's clock alone broke it at seeds 0-3 on a6985d3b0. Not judged: one append per move, the whole move in that one commit, a move changing only its own actor's records, no fact written after the append, and a spawned child in its parent's commit (no storm app declares an entity group) | 15 | 9 |
| S-COMMIT-03 | Retries return the first receipt | no claim. `a_repeat_gets_its_first_receipt` (`inv_commit.rs`) judges it, with `covers()` empty: no key is in two commits of one log, and every receipt heard under one key on one actor names one position, for one write, whose commit is there. A hand-break that skips the dedup lookup, so each repeat runs as a new move, broke it at seed 35 of 6, 11, 35, 54 and 56 on 1ac455b11. At 56 the storm's own repeat check in its quiet phase broke first, 6 passed, and 11 and 54 failed as the clean tree does. SPEC's own defect, a key compared without its action, needs a write asked under another write's key, which the storm doesn't draw yet. Not judged: the params digest, If-Match or a pin before the repeat check, and a caller's key equal to a follow-on's. Before decision 204 (a), `the_log_models_traces_replay_on_the_cluster` and `quiet.rs`'s settle caught `a-repeat-is-looked-up-under-a-kernel-key` (200/200 and 52/200), but that plant isn't on main. The own-defect plants `a-repeat-compared-without-its-action` and `a-message-id-from-its-parent-key-and-step-alone` were missed at 200 seeds on d9bcedf07 | 24 | 4 |
| S-COMMIT-04 | Records are created only by their initial action | no claim. `records_begin_with_their_first_move` (`inv_commit.rs`) judges it, with `covers()` empty: a record first appears in its log only under its type's initial or opening action, or as a spawn of its action, an initial action never commits onto a record its log holds, and a refused commit writes no record. No plant by another hand is filed. A hand-break of SPEC's get-or-create defect passed seeds 2, 6, 11, 16, 35, 54 and 56 on a6985d3b0: the storm begins few records, so that defect isn't caught yet. A hand-break that lets an initial action run onto a held record broke `commit_time_moves_only_forward` first, on the created stamp it rewrote, at 6, 16, 35 and 54 of the same seeds (2 failed as the clean tree does, 11 and 56 passed), so this judge was not the one named. Not judged: the caller's answer, unique keys and their registry claims (no storm app declares one), a make's id, and one id on two types. The claims judges are on an unlanded branch | 28 | 0 |
| S-COMMIT-05 | Replay folds stored facts | nothing. SPEC's planted defects need a deploy that moves an action's target, or a conditional follow-on: the storm deploys one version of each app, and no storm app declares a conditional follow-on | 10 | 3 |
| S-LOG-02 | Confirmed means it survives losing any one node and its disk | The audit (`audit.rs`, owner dstp-B) claims it. The plant writer's `a-platform-read-names-the-next-position` is caught at storm seed 16, but it is not SPEC's defect for this row (a receipt sent before its commit is on the bucket) or its variant, so the claim isn't earned. `a_later_answer_sees_a_receipt` judges the row in its code, with no claim. The own-defect plant `a-receipt-goes-once-the-commit-is-on-local-disk` fails every seed, but first on the simulator's own judges | 6 | 2 |
| S-LOG-03 | Derived state matches the log at the position it names | no claim. `a_read_holds_its_log_at_its_position` (`inv_reads.rs`) holds each record read the client heard answered to its actor's log at the position the answer names, with `covers()` empty. On 1ac455b11 it held no read at seeds 1, 6, 35 and 56: no record read the client heard there was answered found or absent at a position. So a hand-break that names a record's position one too early passed at 6, 35 and 56. SPEC's planted defects can't be planted yet: they need a delete, and a read that names a minimum position, and no storm app deletes a record and the kernel's `ReadRequest` names no minimum position. Not judged: history and list answers, index rows, and views over several actors | 1 | 0 |
| S-LOG-06 | The runtime meets the seam under one conformance kit | nothing. The kit this row names, `scenarios/host`, was retired with the old scenarios: it ran a stand-in actor, and 101 of its phases drew no faults with no SPEC reason. None of SPEC's nine host facts has a conformance scenario now. The pinned runtime does not keep four of them yet, each an open finding in `docs/DST-FINDINGS.md`: 3 (the barrier's signal that a node can no longer reply), 4 (the lost-ownership signal), 5 (a start hook that stores the first snapshot) and 6 (answered writes on a disk that returns what no one wrote). Nothing on main checks that those four still fail, so the runtime coming to keep one would go unseen. The node transport's fact never had one: SPEC gives it to a `qa` check on a multi-process cluster | 70 | 0 |
| S-LOG-08 | Erasure destroys the user's key and leaves no readable copy | nothing. `made_keys_in_the_table` waits for a storm step that erases. The kernel has an erasure move (`erase_user`), but no storm step erases a user and no storm app declares a personal field | 1 | 0 |
| S-LOG-11 | Platform and tenant records have a log too | nothing. SPEC's planted defect needs an issuer key rotation and a restart after it, and the storm binds each issuer once and rotates none | 12 | 0 |
| S-WORK-03 | Due timers fire even when nothing else happens | no claim. `each_arming_ends_once` holds only "at most once" | 13 | 1 |
| S-WORK-09 | Every follow-on ends in a journaled outcome | no claim. `each_call_ends_once` holds only "at most once" | 12 | 0 |
| S-WORK-15 | Follow-on work runs from the log, never from the request | nothing | 4 | 0 |
| S-CLUSTER-02 | One start path that adds no move | nothing | 14 | 1 |
| S-CLUSTER-03 | Ready means recovered, per actor | no claim. `a_later_answer_sees_a_receipt` and `quiet.rs` name it | 9 | 0 |
| S-TENANT-04 | Reaching a limit is a typed, visible refusal | nothing. No declared limit is driven to its edge | 3 | 0 |
| S-TENANT-05 | Failure stays in its actor or app | nothing. The storm draws no corrupt record (`DiskCorrupted` is off in it) and installs no malformed bundle | 9 | 0 |
| S-TENANT-09 | Tenant and app ids are opaque, and a deleted one is gone for good | no claim. `no_tenant_crossed` may judge it. The storm deletes and renames no tenant or app, and only person 0 makes apps, so neither SPEC's defect nor a variant is reached. A judge of a delete must allow decision 200's 10 s window and no more | 10 | 0 |
| S-AUTH-01 | Every move records who, for whom and why | no claim yet. `a_move_records_its_caller` (`inv_who.rs`) judges it in its code: each commit's and each shell's move ask's principal and acting_for, by what its cause says it is, against whom its try verified; what `/api/authorize` told a person; and each follow-on in an app's records whose cause a look read, against that cause. Its path for a move a node decided under an answer it kept (decision 200's 10 s) is held on the node's monotonic clock, in the order the node's shells took answers: in the landing's runs it held such moves on the storm's green seeds 1, 6, 35 and 54, and broke on seeds 6, 16, 35 and 54 with production's window widened to 20 s by hand (never landed), at 11.4 to 15.2 s, and on seed 6 with a node keeping its answers past a write of that log it had taken (never landed). The storm's callers across (`callers_across.rs`) send SPEC's `X-Acting-For` header, and the independent plant writer's plant of that defect waits for them to land. No storm app has a field named `acting_for`, so that variant is not reached | 6 | 0 |
| S-AUTH-02 | Callers are verified against tenant-bound issuers | no claim yet. `a_caller_acts_in_its_issuers_tenant` (`inv_acts_in.rs`) judges it in its code: a tenant's caller's try asks nothing of another tenant, reads its own pair's binding only where the cluster log's claim names it, is not done when it names another tenant, and a pair is bound in one tenant. The callers across send another tenant's person, an `X-Tenant-Id` naming another tenant, and a second tenant's binding of one pair; plants of those defects wait. Not judged: a body or a field that names another tenant, verification's typed refusal or "unavailable" as such, and a raw credential reaching a module. Not drawn: two tenants binding one pair at once, a binding not marked as signing people in, and an agent of a binding not marked as managing apps calling delete-app | 15 | 1 |
| S-AUTH-03 | Platform names stay out of tenant reach | nothing. The storm admits only its own apps' bundles, none naming a platform hook or a reserved route | 3 | 0 |
| S-AUTH-05 | The policy request is a typed record the kernel builds | no claim. `policy_holds` may judge it. `an-app-is-asked-of-the-door-as-a-person` was caught 124/200, but it isn't the row's own defect. The own-defect plant `a-records-fields-go-into-the-context` is written and not run: the storm doesn't install the ledger yet | 11 | 1 |
| S-AUTH-07 | Follow-ons act for their cause, or as the app | `policy_holds` (`inv_policy.rs`) claims it, but the claim isn't earned. The plant on main, `a-message-is-asked-of-the-door-as-the-platform`, broke first on 152 of 200 at 2b469f000, but it isn't the row's defect. The own defect, a recovered timer re-armed as the platform, is written as `a-timer-re-armed-as-the-platform` on an unlanded branch, and not run. `a_move_records_its_caller` judges each follow-on in an app's records whose cause a look read against that cause, with no claim. The defect needs a timer that fires after a restart | 2 | 0 |
| S-AUTH-08 | Caller kinds are closed and visible to policy | no claim yet. `a_move_records_its_caller` judges it in its code: a request's principal is a kind a credential gives, and no credential of an issuer other than the platform's asks as the platform. The storm sends agents acting for its people, and the callers across send a person whose subject starts `service:`; that plant waits | 12 | 0 |
| S-AUTH-11 | Engine errors never permit | nothing. No over-deep request that a permit would allow, and no policy whose evaluation runs out of budget | 13 | 0 |
| S-POLICY-01 | One default-deny policy set per app, inside its bundle, replaced whole | no claim. `door_holds` and `policy_holds` judge the bundle a commit names. The own defect can't be reached while production refuses a second version | 11 | 0 |
| S-POLICY-04 | Authority changes only by journaled moves and is read from the log | no claim. `grants_reach_in_time` judges it in its code. `a-grant-change-never-reaches-a-running-door` was missed: no grant changes a decision until the ledger's roles join | 3 | 0 |
| S-POLICY-09 | Who may change an app is policy | nothing. `policy_holds` doesn't judge the control actor. `the-platforms-key-write-skips-the-apps-decision` was caught by `values_sealed_at_their_version`, and is held, since nothing claims this row | 2 | 0 |
| S-READ-02 | Lists and offered moves match single decisions, and reads write nothing | nothing | 2 | 0 |
| S-READ-05 | History pages are capped at their decision | nothing | 7 | 0 |
| S-DOOR-08 | The door checks what it connects to | nothing | 12 | 1 |
| S-EVOLVE-03 | A deploy flips one pointer, from the parent it was admitted against | `a_deploy_asks_once` claims it beside S-WORK-04 (decision 191 (o)), but the claim rests on S-WORK-04's plant. No plant of its own defect runs against the suite: a deploy that reloads every record and refuses reads until done, or one that converts every record inside the deploy move | 15 | 2 |
| C-09 | The simulator runs the production program under faults | nothing in the suite. `checks/47-sim-runs-production` and `checks/60-no-phase-without-faults` hold parts of it by structure | 42 | 20 |
| C-17 | The simulator is checked on every run | nothing in the suite. `checks/60-dst` holds part of it by structure, and `dst --twice-first` runs seeds twice, but no plant shows that catching anything. Its stand-in plant, a HashMap in a retired scenario's own actor, went with that scenario and with `47-determinism`'s exception for it | 2 | 0 |

## Not covered yet: named by no scenario, old or new

No covers line named these, in the retired scenarios or in the suite.

| ID | Promise | What holds it now |
|---|---|---|
| S-VERIFY-08 | Module review is a required step of the install gate | nothing |
| S-LOG-12 | An app's data is one unit: copies, a restore that builds a new app, an export | nothing. No restore or export exists yet (`docs/NOT-WIRED.md`, restore-and-export), and no copy to a second place
| S-WORK-06 | Other apps are reached only by messages | nothing. No cross-app message is delivered yet |
| S-WORK-10 | Cron is a next-time function over pinned time-zone rules | nothing |
| S-WORK-16 | Follow-on chains end between outside calls | nothing |
| S-WORK-17 | Stuck work can be retried, cancelled or failed by a logged move | nothing |
| S-CLUSTER-01 | Plain nodes form a working cluster on their own | nothing claimed. `one_holder_at_a_position` names other rows |
| S-TENANT-02 | Names belong to their app | nothing. The storm's six apps declare six different type names, so SPEC's defect (a registry keyed by tenant and bare type name) changes nothing it can see. It needs a second app in one tenant that declares a type another of its apps declares |
| S-TENANT-03 | Per-app budgets under operator ceilings | nothing. No storm draw sets or reaches a per-app budget, and admission sees only the storm's own bundles |
| S-TENANT-06 | Parsers are bounded and fail closed | nothing. No seeded deep input through install, query, request or webhook |
| S-TENANT-07 | Tenants never see or change each other | no claim. `no_tenant_crossed` judges it in its code, with `covers()` empty. `a-request-naming-another-tenant-is-let-in` and `an-apps-first-answer-claims-its-tenants-other-apps` were missed, since the storm's requests don't pass the caller door. `a_caller_acts_in_its_issuers_tenant` judges a request's asks staying in its issuer's tenant, with no claim, and the callers across now send requests across tenants. SPEC's own defect, judged by one seed run twice with only one tenant's inputs changed, can't be reached: no suite scenario compares two runs, and how one would waits for Sesh (SPEC section 18) |
| S-TENANT-11 | Work is bounded by its owner and by progress | nothing. No restore over a slowed or stalled network is driven |
| S-POLICY-05 | An approval comes from a person or the app's approver, bound to what it allows | nothing |
| S-POLICY-10 | The app's approver answers approvals, and never sets itself | nothing. The grant step gives and takes approvers, and `grants_held_as_told` claims nothing |
| S-POLICY-11 | Anyone with the link is a grant | nothing |
| S-READ-06 | Streams and waits are decided at delivery | nothing |
| S-READ-08 | A file's bytes enter through one upload route, and a move names them | nothing |
| S-MODULE-06 | The spec, not the module, turns an answer into a move | nothing |
| S-MODULE-11 | A calling module is a durable function the kernel runs after the commit | no claim. `door_calls_journaled_once` and `sends_once_a_journaled_start` judge it, with `covers()` empty. No plant filed |
| S-DOOR-02 | Secret values stay inside | no claim. `the_key_goes_where_bound` and `the_key_stays_inside` (`inv_keys.rs`) judge it, with `covers()` empty. No plant filed |
| S-DOOR-04 | Connection services sit behind the door | nothing |
| S-DOOR-05 | Webhooks are verified, deduplicated and answered with the outcome | nothing |
| S-DOOR-13 | A stream goes straight to the client, and only its final result commits | nothing |
| S-EVOLVE-04 | Kernel, IR and verifier releases are versioned and rollback-safe | nothing |
| S-EVOLVE-10 | Each move runs under one version; in-flight work crosses a deploy through the converter | nothing |
| S-EVOLVE-11 | Undo and rollback go through admission and never change a record's values | nothing |
| S-EVOLVE-12 | After a verifier change, apps are re-admitted in the background and keep serving | nothing |
| S-EVOLVE-15 | What Quarantine means | nothing |
| S-OBSERVE-03 | One wide event per unit of work, matching its record | nothing |
| S-OBSERVE-04 | Traces follow the causal chain | nothing |
| S-OBSERVE-07 | Refused requests are counted in the control actor's log once per period | nothing |

## Beside the `dst` list

- **The trace check** (C-11, route `proven`) still judges every step of every run, the storm's included. Its own four scenarios were retired with the rest: they ran a stand-in actor, and their covers lines named C-11 by `dst`, a route C-11 doesn't have. Retired with them were `checks/71-trace-check-canaries`' guard sweep and fact sweep, and the 50 canaries that ran on those scenarios or on the host kit. So nothing now shows that each of its guards can fail, or that each fact it judges arrives in a run. 71 keeps the two canaries on `checks/72-trace-check-against-the-model`'s walk of the copy against the log model. 72 now runs the storm under the trace check. Its plant, `plants/C-11/timer-row-after-the-commit.patch`, is held to the storm from now on.
- **Proven rows whose program part was a retired scenario.** `checks/49-a-fire-applies-once` (S-WORK-02), `checks/49-messages-between-actors` (S-WORK-05) and `checks/49-log-checked-at-its-position` (S-LOG-01) now run the storm, each counting only its own invariant's break: `fires_only_live_armings`, `messages_in_their_senders_order` and `every_move_checked_at_its_position`. A seed that fails any other way leaves the check unanswered (exit 2). None of the three invariants has a plant of its row filed against it. The two S-LOG-01 plants were retired with the old scenarios, because the storm has not been shown to place their race.
- **Suite catches on rows whose route isn't `dst`** can't become a `dst` covers line. On branches, `a_log_has_no_gap` caught `a-commit-that-leaves-work-keeps-the-next-position` 150/200 (S-LOG-01), and `messages_in_their_senders_order` caught `a-copy-is-looked-up-under-its-outcomes-key` 13/200 (S-WORK-05). Neither plant is on main. A catch counts for its row only through the proven check's program part. 49-log-checked-at-its-position counts `every_move_checked_at_its_position` alone, so S-LOG-01's one suite catch, by `a_log_has_no_gap`, isn't counted by its check.
- **Seven retired plants could be re-aimed at the suite.** Each was retired with its scenario, and a suite invariant already claims its row. None has been run against the suite. S-COMMIT-02 has four, for `a_later_answer_sees_a_receipt`: `a-copy-of-a-frame-runs-again`, `a-failed-read-answers-absent`, `a-failed-read-makes-an-empty-log` and `a-row-that-does-not-read-is-passed-over`. S-WORK-07 has one, `a-late-answer-reaches-the-outside-work`, for `effects_run_after_the_commit`. S-EVOLVE-03 has two, `a-key-answers-any-move` and `an-older-holder-reads-as-clean`, for `a_deploy_asks_once`. Each is in git history at 12d937200, under `plants/<ID>/`. Filing one again adds a plant, and it counts only if that invariant breaks first on the failed-seed line.
- **Plants retired on rows outside the `dst` list**: 7 of the 58. C-02 lost 1 (it exercised `47-determinism`'s exception, which went with its file) and C-07 lost 1 (it patched a retired scenario's phase). S-IR-02 lost 3, on the retired `49-quint-sample-texts`, and S-LOG-01 lost 2. The other 51 are counted in the rows above.
- **Three `qa` promises** were named only by retired scenarios, whose lines said `route = "dst"` and so never met the `qa` route: S-EVOLVE-01, S-POLICY-06 and S-READ-03.
