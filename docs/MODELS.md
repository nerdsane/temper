# Which SPEC row has a model, and what that model holds

Sesh: "good job on the models ... finish it everywhere". This goes through SPEC row by row: for each promise about order, races, crashes, or more than one actor or node, and for each row with route `proven`, is there a model under `models/` that really holds it? A model says the design is right to a stated size, and a proof says it for any size. Neither says the program does what the design does. Only the ties below speak to that.

**How to read it.** "Holds" names what the model's own check says, by the names its properties use. "Gaps" is what the row promises and no model reads. A row can be held here and still be open on the ledger: what counts is `temper-v2 status`, and this page moves no number.

Results named here ran on a workspace on 9 November 2026, and each is pinned by the check named beside it.

## The models

Each new model has a `README.md` saying what it leaves out and how the code is tied, and a `RESULTS.md` saying what its runs found. Each rule of a new model is removable, and `races` takes each out in turn and prints the shortest run that breaks what it keeps.

| Model | Where | Holds | Checked by | Plants |
|---|---|---|---|---|
| Log, with the fence at the reply | `kernel/stateright/on-host/log`, and `log` beside it | One holder per epoch, answered commits in every later restore, late writes out of restores, one commit per key | `73`, `75`, `76` | 20 race models; `plant-round`, `plants/C-11` |
| Timers | `on-host/timers`, `timers` | A fire applies once and only while live, never early against stored time, next due time, at rest none live | `73`, `75`, `76` | 15 race models; `plant-round` |
| Messages | `on-host/messages`, `messages` | M-1 to M-5, at most once in the receiver, in log order, at or after the sender's position, L-4 | `75` | 12 race models |
| Claims | `on-host/claims`, `claims` | One value and one grant use per holder, releases, S-2's first receipt, L-1 to L-9 | `75`, `76` | 19 race models |
| Calls, with calling modules' runs | `on-host/calls`, `calls` | E-1 to E-6, decision 29's rules, L-5. X-3 fails, on purpose: F3 | `75`, `76` | Race models |
| Barrier for moves and for reads, on one flat adoption per node | `barrier`, for a store that fences | BR-0 to BR-2s, L-7 | BASELINE only | None here |
| Barrier on a host that fences at the reply | `barrier-on-host` | No move written after the answer under old rules commits, no reply and no read under old rules after it, each change answered, S-CLUSTER-01's one-node guard | `73`, `76` | `plant-round`, `plants/C-11/answer-once-the-up-nodes-acked.patch` |
| Index actor and hash chain | `index-chain` | R-1 to R-6, F-1, F-2, T-0 to T-3 | `79`, at its smaller sizes; `check_all.sh` for the rest | `--without=<rule>`, 14 of 18 pinned by `79` |
| Isolation | `isolation` | 14 promises and 6 direct invariants on two tenants of two apps, no faults | `79`, at 3 moves; `run.sh` at 4 | 58 rules out, pinned by `79` |
| Log and timers in Quint, with TLC | `kernel/quint` | The same properties, for comparison (`COMPARISON.md`) | `85`, at the default sizes and the ports' `small`; `--larger` for the rest | 21 rules out, pinned by `85` |
| Kernel proof for any size | `kernel/verus/on-host`, and `kernel/verus` for a store that fences | Each actor's safety core, messages at most once, one holder per unique value, one spend per use, calls out only after confirmation, compaction's rule | `74`, `77`, `78` | `kernel_on_host_plants.py`, `plants/C-11` |
| Trace tie | `trace-tie` | The trace check's copy of the protocol against the log model, both ways | `72` | `71` |
| **Policy first** (new) | `kernel/stateright/policy-first` | What a caller hears, and in what order: decision 99, a repeat, a used key, a stale pin, a task's first ask. Walked against the real machine under its Cedar door, 11 of its 13 rules | `79`, and `models/policy-first-tie` in it | 13 rules out; 11 out of the walk |
| **Board** (new) | `board` | One node's swap and drain under `ctx.board()`, and an older life. Two findings | `79` | 13 rules out |
| **Grants** (new) | `grants` | Who may change the owners and give the role, what an approval is bound to, what a node may decide under. Walked against the real control actor and `FollowedGrants`, 6 of its 19 rules | `79`, and `models/grants-tie` in it | 19 rules out; 6 out of the walk |
| **Module run** (new) | `module-run` | A run's journal past what `calls` holds: a request that differs, most calls, a claim per call, cancel, erasure, a removed destination, a late outcome | `79` | 12 rules out |
| **Pending work** (new) | `pending-work` | S-WORK-17's retry, cancel and fail, racing what they name | `79` | 9 rules out |
| **Node core** (new) | `node-core` | The runtime's own stepping of one actor on two nodes (decision 125): one live run on a node, a run from its node's database, Ok only once durable, no durable commit written over, one node serving, a message's effect and an arming's at most once, never early, every send answered | `79` | 12 rules out |
| **Effect slots** (new) | `effect-slots` | One in flight per record, each record's in log order, a child's own slot. One finding | `79` | 4 rules out |
| **Other apps** (new) | `other-apps` | S-WORK-06's two ends with faults: the sender's refusal, the receiver's schema and door, a deleted sender | `79` | 8 rules out |
| **Chain bound** (new) | `chain-bound` | S-WORK-16's count, walked back from causes | `79` | 7 rules out |
| **Stream** (new) | `stream` | The stream, a wait, a page of history and a preview, each decided when it goes | `79` | 12 rules out |
| **Upload** (new) | `upload` | S-READ-08's naming, move and sweep. One finding, pinned failing | `79` | 8 rules out |
| **Refusal counts** (new) | `refusal-counts` | S-OBSERVE-07's one commit a period, each key once, what a crash can lose | `79` | 5 rules out |
| **Restore cut** (new) | `restore-cut` | S-LOG-12's move-back, against a search of every whole cut | `79` | 6 rules out |
| **Compaction** (new) | `compaction` | S-LOG-10's order: a snapshot, the columnar copy, the window, a wake-up. One reading for Sesh | `79` | 7 rules out |
| **Conversion** (new) | `conversion` | Records, timers and intents across a deploy, and Quarantine | `79` | 10 rules out |
| **Erasure** (new) | `erasure` | A key destroyed across nodes, what the answer waits for, a restore | `79` | 7 rules out |
| **Telemetry** (new) | `telemetry` | One event per commit from the log | `79` | 6 rules out |
| **Platform** (new) | `platform` | A pair across tenants, a rotation's barrier, ids, a vault's compare-and-set, one first start | `79` | 7 rules out |
| **Roll** (new) | `roll` | One node at a time, new kinds once every node can read them, joining. The thinnest | `79` | 6 rules out |
| **Entity groups** (new) | `entity-groups` | One actor for one id, whoever reads it: the step, the door and a send, a root's dot and a digest in a name, and a conflict naming a child | `79` | 6 rules out |
| **Permitted follow-ons** (new) | `permitted-follow-ons` | What S-AUTH-06's proof has to say, over a family of bundles. One reading for Sesh | `79` | 4 rules out |
| **Module review** (new) | `module-review` | S-VERIFY-08's review step: a pass on each module, a rejection final, no reviewer a typed refusal, each answer stored through replay, re-admission and a new reviewer. Two readings for Sesh | `79` | 9 rules out |

`79` is `checks/79-models-of-the-rest`. It keeps a pass under the hash of what it reads at HEAD (`models/`, `scenarios/`, `crates/`, `vendor/`, its lists, the locks and the toolchain), so a commit that changes none of them runs nothing again (decision 116); one that does runs it all, about 11 minutes on a quiet workspace and 25 at a load of 100 to 170. `checks/48-explorer-search`, `49-lean-*` and `49-core-proofs` hold the explorer and the core's code: those are proofs under `proofs/` and not models here, and they answer other rows.

`85` is `checks/85-quint-models-on-tlc`. It runs the Quint models under TLC on every gate run: each at its default size to a complete pass with every property, each rule taken out, 10 of the log model's and 11 of the timers', and caught by the property its `RESULTS.md` names, each witness reached, and the two ports at Stateright's `small`, all pinned in `checks/quint-models/results.txt`. TLC reads compiled modules checked in under `kernel/quint/tla`, since `quint compile` needs Apalache, which Quint fetches from GitHub and the gate's machines don't have: hashes tie them to the Quint text, and where Quint and Apalache are both on the machine the check compiles again and compares. `COMPARISON.md` is still what the models are for, and C-11's default keeps them as they are. `barrier` and the older folders of `messages`, `claims` and `calls` run under `on-host` and `BASELINE.md` only.

## Rows that need a model

Every row with route `proven` is here, and every row whose promise is about order, races, crashes or more than one actor or node.

| Row | Route | Model | What it holds | Gaps |
|---|---|---|---|---|
| S-IR-03 | proven | None: `checks/47-ir-encoding-proof`, a Verus proof | The round trip for any value | No order or race in it, so a model adds nothing |
| S-VERIFY-01 | qa | `board` | A proposal's start with no end ends unknown | The gate's steps are QA's, and a model has none of them |
| S-VERIFY-02 | dst | `board`, `barrier-on-host`, `messages` M-5, proof `each_decision_follows_its_sender` | Moves only to an admitted hash from its parent, each move under what the pointer named at its position, the position never back | Across nodes the old hash's service with no gap is read only as a witness |
| S-VERIFY-03 | proven | None: `checks/43-small-checker`, `49-lean-checker`, `48-explorer-search` | Proofs of the checker and the search | Verdict code has no plant (`promises/held.txt`). What a liveness proof may assume is `timers` L-3, `messages` L-4, `calls` L-5 |
| S-VERIFY-08 | dst | `module-review`; `grants` by shape | A pass from the configured reviewer on each module, a rejection final with its reasons and passed by no approval, no reviewer configured or reachable a typed refusal, a pass never over a step's refusal, replay and re-admission asking nothing whatever reviewer is configured, a start with no end unknown | Nothing on `main` runs review: a bundle naming modules is refused before it, and `module-build-and-review` brings it. **Two readings for Sesh** in its README: a rejection is final for its proposal and not its bundle, and an answer counts under the version it was asked of |
| S-COMMIT-01 | dst | `log`, `timers` NX-1, proof `lemma_times`, `entity-groups` | One append holds the whole move, commit time never back, a child in its one group's log | A group's parent going while a child's move is on its way |
| S-COMMIT-02 | dst | `log`, `calls` E-5, `policy-first` | Refused or failed only with nothing committed, unknown when it can't tell, refused writes nothing | A read that fails is DST's: no race in it |
| S-COMMIT-03 | dst | `log`, `claims` S-2, `calls` S-2a and S-2c, `messages` S-2m, `policy-first`, `compaction` | A repeat gets its first receipt, ahead of the policy and of If-Match, whatever the grant has come to; in its window that holds once the entry has left the log, from the index a snapshot keeps, and past the window a repeat is new (`compaction`'s `a_repeat_in_the_window_gets_its_first_receipt` and its witnesses) | Follow-on keys, the caller's and the kernel's keys kept apart, and a key scoped to the actor it reaches are a key's shape, which DST holds (`a_key_belongs_to_the_actor_it_reaches`). Nothing on `main` compacts, so the window's half has no code to tie yet |
| S-COMMIT-04 | dst | `claims`, proof `each_slot_is_held_by_one_record`, `policy-first`, `entity-groups` | The claim's protocol, each attempt decided again at its position, an id naming one actor, a conflict naming its holder | A value under an erased key no longer counting |
| S-COMMIT-05 | dst | `log`, proof `lemma_fold_on`, `conversion` | A restore folds what is stored, and work reaches a new version only by its converter | Module answers in a fold |
| S-LOG-01 | proven | `log`, `claims` S-1a, `calls` S-1a, proof `valid_at` | Each append checked against the state at its position | `checks/49-log-checked-at-its-position` holds the code |
| S-LOG-02 | dst | `log` SC-5r, proof | Confirmed survives any one node's loss, and a later owner's snapshot can confirm | None the model can reach |
| S-LOG-03 | dst | `index-chain` R-1 to R-3 | A row is its log at its position, positions forward, a minimum position honoured | Snapshots and caches other than the index |
| S-LOG-06 | dst | Each of the above assumes its facts; `node-core` models the runtime's own stepping of them | `node-core`: one handler at a time per actor on a node, leases and takeover, a fence, a check at the bucket, a timer's arming, under crashes and failed runs | Its kit tests the runtime. `node-core` is tied to no code until the runtime's one core exists (decision 125), so until then no model can catch a runtime that breaks a fact; one actor, no skew |
| S-LOG-07 | qa | `index-chain` T-0 to T-3 | A tamper shows against a kept head, anchors name every actor | QA reads it live |
| S-LOG-08 | dst | `erasure`, `restore-cut` | No reply holds the value after the answer, the key's object gone first, a read on its way holding up the drop, a restore destroying each listed key | What's sealed under it, the 90 days, index tokens |
| S-LOG-10 | proven | Proof, by `checks/77-proof-on-host-keeps-compaction`; race models under `log`; `compaction` | The rule for any size, and to a size the columnar copy's order, the window and the wake-up | `77` names S-LOG-10 now, by its route, and the row is held (`promises/held.txt`): nothing on `main` compacts, so SPEC's planted defect has nowhere to go. The `compaction` unit owes the code, its scenario and the plant. **A reading for Sesh** in `compaction`'s README: an entry stays in the log for its whole window |
| S-LOG-11 | dst | `platform`, `claims` by shape | A rotation's barrier, a decision naming what it read, a pair across tenants, ids | One commit per step: the fence is `claims`' |
| S-LOG-12 | dst | `restore-cut` | The move-back, as far as it must and no further, against every whole cut; the interval; the live log untouched | An export, a re-pin, what a commit rests on being more than one thing |
| S-WORK-02 | proven | `timers` SC-4, S-5a, proof `each_timer_fires_at_most_once`, `theorem_fire_is_not_early_in_true_time` | Once, while live, never early | None the model can reach |
| S-WORK-03 | dst | `timers` L-3, proof `theorem_a_delivered_timer_ends` | Fires or gives up | Quarantine's exception, firing through a deploy and through compaction |
| S-WORK-04 | dst | `stream` | A wait decided at the position it returns | Its cost, which is a budget: zero commits, reads and wake-ups |
| S-WORK-05 | proven | `messages` M-1 to M-5, L-4, proof `each_message_is_decided_at_most_once` | At most once, in order, refusal committed, outcome back | Batches and pipelined writes (`RESULTS.md`, not covered) |
| S-WORK-06 | dst | `other-apps`, `messages` at `o0` (M-6), `isolation` | Reaches only by a message, refused at the sender when deleted, checked against what it serves now, decided by the receiver's door, a refusal committed, a deleted sender's outcome counted | A pinned contract, foreign ids and a re-pointed alias, which only `isolation`'s walk has, with no faults |
| S-WORK-07 | dst | `calls` E-1 to E-6, proof, `effect-slots` | After confirmation, stored key, at most once, query before resend, each ends; one in flight per record, each record's in log order, a child's own slot | **Open:** X-3 in `calls` (F3, for Sesh), and `effect-slots` says what the code does. **`main` holds one slot per log, not per record: finding below.** Backoff, bound, decoding and turns across destinations are in no model |
| S-WORK-09 | dst | `timers`, `messages`, `calls`, `chain-bound` | Each follow-on ends in a journaled outcome, none dropped at the bound | Budgets and the count by cause |
| S-WORK-12 | proven | None: `checks/48-explorer-follow-ons`, `49-lean-explorer` | Delivery as `may_go_next` says | The search is proof's, not a model's |
| S-WORK-15 | dst | `timers`, `messages`, `calls`, by their shape | Sent only from what is confirmed | A caller hanging up is DST's |
| S-WORK-16 | dst | `chain-bound` | The bound between sent calls, a refused call counting on, a later fire starting again, the fan-out | Budgets, an app's tighter bound, what a refused follow-on's path does next |
| S-WORK-17 | dst | `pending-work`, `module-run` for a run | Only a logged move removes work, each ends once, a retry keeps its key and its bound, a cancel of a call sent ends unknown | A status query settling a cancel; who is permitted is one word |
| S-CLUSTER-01 | dst | `barrier-on-host`, `barrier`, `board` for one node, `roll` | No move or read under old rules after the answer, a takeover in place of an ack, on one node the swap and drain, one node at a time, joining | Renewals; a roll under faults |
| S-CLUSTER-02 | dst | `log`, `board` | A first snapshot before a first reply, a start waits for this life's first read, never older than its last commit | Across nodes: what stops a takeover by a node whose row is older than the actor's last commit |
| S-CLUSTER-03 | dst | `log` S-4, `timers` NX-2 | Loaded before serving | Resuming intents and runs at a start |
| S-CLUSTER-05 | proven | Proof by `74`, `78`; `on-host` models by `75`, `76`, `barrier-on-host` | Its whole statement, as C-11 labels each | One reader of `barrier-on-host` is owed (C-11's default) |
| S-TENANT-07 | dst | `isolation`, proof `theorem_tenants_stay_apart` | Nothing crosses a tenant, and an app reaches another only by a message | Install, failure, restart and budget in `isolation`'s list of what it leaves out |
| S-TENANT-09 | dst | `isolation`, `erasure`, `platform` | A delete writes in no other, the id retired, and the window before its answer | A tenant's delete, of which `isolation` has none |
| S-AUTH-02 | dst | `platform`, `claims` by shape | A pair bound in one tenant, a binding only with its claim | What a credential verifies |
| S-AUTH-06 | proven | `permitted-follow-ons`, and only for what the proof must say | Over 18 small bundles, what is admitted runs its follow-on for each armer and leaves no record stuck | **No check covers this row.** It's admission's proof of each real bundle, and a model can't stand for that: the `follow-on-identity` unit owes the check, as a step of admission that proves it of each bundle. **A reading for Sesh** in its README |
| S-AUTH-07 | dst | `isolation` | A follow-on acts as who armed it, with what that person holds when it fires | With no crash: `a_follow_on_acts_as_its_cause_stored` is DST's |
| S-POLICY-01 | dst | `barrier-on-host` | The old statement decides nothing once the deploy is answered | Node's door following a deploy, `board`'s row |
| S-POLICY-03 | proven | `grants`, `isolation`, `checks/49-no-raising` | The role only from who may give it, ownership only as S-POLICY-09 allows | A role is one role in `grants`, and the raising proof per bundle is `49-no-raising`'s. A library follow-on giving a grant, and the approver's envelope past its kinds |
| S-POLICY-04 | dst | `grants`, `barrier-on-host`, `claims` U-1 to U-4, `module-run` | Only what the log holds decides, a revocation applies once answered, a lease comes back only caught up, one spend per use, a claim per call | |
| S-POLICY-05 | dst | `grants` | Who approves, an approval bound to what it was shown | A forbid in the served bundle |
| S-POLICY-06 | qa | `policy-first` | Decision 99, and one pending decision per caller | Its typed fields and remedy, which QA reads |
| S-POLICY-09 | dst | `grants`, `isolation` | A live app has an owner unless its last was erased, only then the platform's, and no rule keys on a role called owner | Install: who the first owner is |
| S-POLICY-10 | dst | `grants` | An answer journaled once, no ask about owners or of its own | The envelope past its kinds, its largest budget and expiry, what an owner is told |
| S-POLICY-11 | dst | `grants` | A link never counts toward an approval, and its revocation is any grant change | The value itself: minted once, a digest kept, in no event |
| S-READ-02 | dst | `index-chain` R-5 | A list holds what single reads return | Offered moves |
| S-READ-03 | qa | `policy-first` | If-Match after a repeat | The rest is QA's |
| S-READ-04 | budget | `index-chain` F-1, F-2, R-4 | Feeds only from changes and unknowns, at rest the index matches | The numbers are the budget's |
| S-READ-05 | dst | `stream` | A page stops at its decision, each next one decided again, both walked against the real pages by `stream-tie` | The window's edge |
| S-READ-06 | dst | `stream` | No item after an answered revocation, log order per actor, a reconnect with no position told so | More than one client or delivering node |
| S-READ-08 | dst | `upload` | Bytes count once a commit names them, swept only past the window, read before and after their move | **Finding F-1** in `upload`: a committed upload's bytes can be swept |
| S-MODULE-06 | dst | `module-run`, `calls` D29-4 | The spec's table picks the move, a late outcome moves nothing unless a guard holds, and is journaled | One candidate here |
| S-MODULE-08 | proven | None | | No check covers it. It's Verus per module at admission, so no model stands for it: the `module-build-and-review` unit owes the check, with its plant |
| S-MODULE-11 | dst | `calls` runs, D29-1 to D29-5, proof, `module-run` | No call before the commit, replay from the journal, one send per start, a request that differs sends nothing, a run ends once, by a cancel or an erasure too | A reply's byte bound, sealing, a run under a takeover (`calls`) |
| S-DOOR-03 | dst | `platform` | A write commits only on the version it read | Who may write; what sealing binds |
| S-DOOR-04 | dst | `calls` D29-2a, E-2 | The same key on every retry | The service's own side is QA's |
| S-DOOR-12 | dst | `calls` E-4, E-6, X-1 | At most once wins, query before resend, nothing begun after a journaled done | Retention time and a key's expiry |
| S-DOOR-13 | dst | `stream` | A preview decided at delivery, none from a node that can't reply, none journaled | A body's bound; a break's outcome |
| S-EVOLVE-02 | proven | `conversion`, and only for what the proof must keep | A version that says nothing of a state the old allows is refused | **No check covers this row.** It's admission's proof of each version, and a model can't stand for that: the `evolution-check` unit owes the check, as admission's evolution step |
| S-EVOLVE-03 | dst | `board`, `barrier-on-host`, `conversion` | One pointer from its parent, the answer's wait, conversion by its own commit, no record written by a deploy | The background pass as a step of its own |
| S-EVOLVE-04 | dst | `roll` | A new entry kind only once every node can read it, going back ends with one | What a release really changes: its entry waits for a previous release to exist |
| S-EVOLVE-06 | qa | `messages` M-6 | A sender and a deploy at delivery | The importers' edge landing after the importer's deploy |
| S-EVOLVE-10 | dst | `board`, `barrier-on-host`, `messages` M-5, `conversion`, `module-run` | Each move under one bundle at its position, forward only, each converter in turn, a late fire under what's served, a removed destination refused | A pinned request's refusal |
| S-EVOLVE-15 | dst | `conversion` | No move, fire or intent but its release, an intent refused naming Quarantine, an outcome held, a release to a valid state | A hold on the app, by S-EVOLVE-15's default; a run's pause |
| S-OBSERVE-03 | dst | `telemetry` | One event per confirmed commit, re-sent under its id, with no commit of its own and no delay to a move, an outage losing none | What's in it |
| S-OBSERVE-07 | dst | `refusal-counts` | One commit a period, each key once, only a crash loses a count | Causes, and a refusal from another tenant |
| C-11 | proven | Every model above | This page | `promises/held.txt` holds this row. An independent plant round on the `on-host` models and on these new ones is still owed |
| C-12 | proven | None: `checks/49-core-proofs`, `49-lean-*` | The core's code | Its own not-yet list |
| B-01 | budget | `log` SC-5r, proof | No confirmed move lost, by design | The number is the simulator's |

## Rows that don't need a model

Their promise is a shape, a type, a parse or a number, with nothing about order or who goes first, so a model would restate the code. `S-IR-01`, `02`, `04`, `05`, `06`; `S-VERIFY-04`, `05`, `06`, `07`, `10`; `S-LOG-04`, `05`; `S-WORK-01`, `08`, `10`, `14`; `S-CLUSTER-04`, `06`, `07`, `08`; `S-TENANT-01`, `02`, `03`, `04`, `05`, `06`, `11`; `S-AUTH-01`, `03`, `04`, `05`, `08`, `09`, `11`; `S-POLICY-02`, `07`, `08`; `S-READ-01`, `07`; `S-MODULE-01` to `05`, `09`; `S-DOOR-01`, `02`, `05` to `11`; `S-EVOLVE-01`, `05`, `07`, `08`, `11` to `14`, `16`; `S-OBSERVE-01`, `02`, `04`, `06`; `C-01` to `C-10`, `C-13` to `C-17`; `B-02` to `B-15`.

Three of those lean on a model of something else, and say so: `S-TENANT-05`'s containment on S-WORK-03's "one unreadable actor delays only its own", which `timers` doesn't read and DST does; `S-WORK-10`'s missed fire, which is a pure function and one timer; and `S-EVOLVE-11`, which is an admission and then what `conversion` holds.

## How the code is tied

A model is a design. These are the only ways the program is held to one, and most of the new models have only the last two.

| Tie | What it is | Which models | What it can't see |
|---|---|---|---|
| A walk of the real code | A tie compiles its model's own source beside our crates, takes seeded walks of the model's steps, and asks each of the real machine over rows in memory at the `Txn` seam, in `79`, which runs each tie `checks/models-of-the-rest/walks.txt` names. `models/board-tie` walks `board`'s control steps against the real `ServedMachine`: whether a row was written, what the pointer names, how each admission stands. `models/policy-first-tie` walks `policy-first` against the machine a node makes for an app's actor, under the real Cedar door: what each caller hears of a write, an ask and a read, and what each step wrote. `models/grants-tie` walks `grants` against the real control actor and each node's `FollowedGrants`: what each change wrote or refused, `owners_in`, `grants_in`, the decisions waiting, and what each node has adopted and decides under. `models/stream-tie` walks `stream`'s history steps against a record's and the control actor's `ServedMachine`, under the real Cedar doors, and the node's `FollowedGrants`: moves written and landed, the grant in the log and on the node, and each page, refused or not, where it reflects and what it holds. Each rule `walks.txt` names is taken out of the model in turn, and the walk must then find the two apart | `board`: `only_an_admitted_bundle_deploys`, `a_deploy_commits_only_from_its_parent`, `a_start_with_no_end_ends_unknown`. `policy-first`: 11 of its 13, all but `one_decision_waits_per_caller` (the control actor's) and `a_receipt_shows_what_may_be_read_now` (a receipt on `main` has no body). `grants`: `only_an_owner_changes_the_owners`, `no_kernel_rule_keys_on_a_role_called_owner`, `the_last_owner_is_never_taken`, `the_platform_records_an_owner_only_then`, `a_role_is_given_only_by_who_may_give_it`, `a_node_keeps_the_newest_it_heard`; erasure, approvals, links and the barrier aren't on `main`. `stream`: `a_page_stops_at_its_decision`, `each_page_is_decided_again`; the stream itself, the wait, previews and the barrier aren't on `main` | No faults, no takeover, and no scenario: what each tie's README leaves out. Tried with guards taken out of the code on a scratch commit: each RESULTS.md says which fail it |
| The trace check | `crates/temper-sim/src/protocol.rs` judges each step the program takes, and `checks/72` walks it against the log model's own source | `log`, by `models/trace-tie` | `scenarios/sim/trace_check/README.md:51`: G-DEDUP, G-FP, G-FRESH, G-CP, G-WAKE, `fold` and `Request`'s answers aren't judged yet. `dst-one-path` owns that |
| One check over proof, model and program | `checks/49-a-fire-applies-once`, `49-messages-between-actors` and `49-log-checked-at-its-position` each run the proof, the model and a scenario of the real machine, for one row | `timers`, `on-host/messages`, the proof | That the scenario and the model mean the same rule: a reader's. It's what `S-WORK-02`, `S-WORK-05` and `S-LOG-01` have. The new models' `proven` rows should go this way when their code lands |
| A scenario named for the rule | `checks/models-of-the-rest/ties.txt` names the scenario on `main` that holds a rule, and `79` fails if either name stops standing | 14 rules of the new models | The check reads names, and what's in the scenario is the reader's |
| Named in the README | The README names the code each rule stands for, on `main` or on the branch that brings it | All the new ones | Only a reader can check it |

So `log`, three rules of `board`, eleven of `policy-first`, six of `grants` and two of `stream` are walked against the program, and each new model's README says what it has. These stand on code on `main`, so they're where the next walks are worth writing, and each is being written: `board`'s row against `temper_host::pointers`, which landed with `deploy-board`, and `platform`'s bindings against `claim_pair`.

Of the new models' rules (172 in all, with `module-review`'s 9), 22 are walked (`walks.txt`) and 20 have a scenario named (`ties.txt`), with 8 of them in both, so 34 are tied to the program in one of those two ways. The rest have none, most because their code isn't on `main` yet: each README says which unit brings it. **That's the biggest gap on this page**, and only those units close it.

## What the models found

| Where | What | Who |
|---|---|---|
| `board` F-1 | On a real node a handler can read the old row after the drain has read what is open, and land under the old bundle after the answer. `temper-serve`'s turn reads open work, then writes the row, on its own thread. The simulator's driver can't show it | The `deploy-board` unit: small |
| `board` F-2 | Under the simulator's driver a stale reply can clear what the node wants, so its row stays behind. A real node can't reach it, since it waits for each ask, so the two drivers differ | The `deploy-board` unit: small |
| `effect-slots` | `EffectsSoFar` keeps one effect in flight per log, where S-WORK-07's default gives a child record its own slot, so on `main` a child waits behind its parent's stuck call. `docs/NOT-WIRED.md` had this open pending a model: without `each_record_has_its_own_slot` is what `main` does, and `a_stuck_call_delays_only_its_own_record` fails | The `outside-effects` unit, with a scenario |
| `policy-first`, in the model | Walked against the real machine, the model called a pin stale on a log with no commit, which S-READ-03 doesn't and `run_write` doesn't. Fixed in the model, with a third key so a fresh write meets a stale pin at its sizes | Done: the model, `results.txt` and `RESULTS.md` |
| `upload` F-1 | A committed upload's bytes can be swept if its move to its name hasn't run within the window, as for an actor failed or held that long | Sesh: a SPEC change, three ways out in the README |
| `compaction`'s reading | S-LOG-10's "history from the log or the columnar copy" and "read only by the operator's tool" fit only if an entry stays in the log for its whole window. The model takes that | Sesh: a reading |
| `permitted-follow-ons`' reading | An admitted bundle needs a declared path for a follow-on refused at fire time, since a grant can go first | Sesh: a reading |

## What ran

On 9 November 2026, on a workspace, each at the commit its `RESULTS.md` names. `checks/79-models-of-the-rest` ran on all 19 new models, on `index-chain` and on `isolation`: 59 sizes, with the new models' 163 rules, `index-chain`'s 14 and `isolation`'s 58 taken out, and walked `board` against the real control actor. All of it passed at `254e2c6bb`, in 9 min 29 s of wall clock (8 min 56 s of CPU) on a shared workspace, with the models and `temper-kernel` built from cold there. That is about what it adds to a gate run. Larger sizes than the check's ran where a README says. No plant agent has tried the new models, so each rule's removal is the author's own, as the older models' first rounds were: C-11's row stays held for that, and `promises/held.txt` is unchanged by this.

`checks/85-quint-models-on-tlc` ran on the Quint models and the ports at `404c2b467` on workspace 4: 38 TLC runs, each verdict and count what `checks/quint-models/results.txt` says, with each model compiled again offline and found the same as what is checked in. At `51abedf4f`, the next commit, it took 345 s of wall clock and 636 s of CPU at a load average of about 95 on the workspace's 16 cores. The per-commit loop runs every check but `61` and `70`, and nothing in the gate skips a check whose inputs didn't change, so `85` keeps a pass under the hash of what it read, as `77` does (decision 116): this check, `results.txt`, the Quint text, the modules, the TLC and its jar. A commit that changes none of those runs no TLC; one that changes any runs all 38 again, about 6 minutes at that load. Its larger sizes ran only on 8 November, by hand, as its `RESULTS.md` says.

The walks of the real code ran on 9 November on workspaces 7 and 10, at loads of 100 to 170 on 16 cores. `79` passed with `board-tie`, `policy-first-tie` and `grants-tie` at `44805ed02` (1,465 s) and with the first two at `74c9cf488` (1,534 s), on clean trees, and each tie's walk, with each rule `walks.txt` names taken out in turn and found, passed again at `c2b1b6526` after main moved. Eight guards taken out of the code, one at a time on a scratch commit, each failed `policy-first-tie`, and six each failed `grants-tie`: each model's `RESULTS.md` says which and what the walk printed. `stream-tie`'s agent ran `79` to a pass at `52fbe6d4e` on workspace 4 (585 s), and took guards out of `run_history` and `FollowedGrants::heard`, each failing it; its `as_left_by` cut taken out alone changed nothing, since `run_history` reads a page's decision and its rows from one transaction (`stream`'s `RESULTS.md`).

Not run: an independent plant round; the Quint models' larger sizes, `85 --larger`; `index-chain`'s `actors` and `full` sizes and four of its rules, which take a minute or more each; `barrier` for a store that fences, whose results stand from `BASELINE.md`. The Verus proof wasn't changed.
