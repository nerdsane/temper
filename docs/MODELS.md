# Models and proofs: what each states, what it checks, how far

Sesh, decision 204 (b): the models and proofs must state the design correctly, check the right properties, and check anything at all; a model that is wrong can go, as long as we say we need a model for it and don't have one; unfinished is fine, as long as it is clear what is done, what isn't and what's next. This page is that account, as of 13 November, after the audit of main `6d354b0b5` (in the build records, `run/audit-13-nov/F-models-proofs.md`) and the landings that followed it.

**How to read it.**
- *Bounded* means a complete search of every state at the size named, and says nothing past that size. *Any size* means a Verus or Lean proof, and covers only what its theorems state, over the steps it models.
- *Design it states* is what the model says the system does. Where the code or SPEC differs, the row says so.
- *Known limits* are what it leaves out, what it can't see at the sizes the checks pin, and properties that hold by construction.
- A model says nothing about the code. Only the ties (below) hold code to a model, and they are thin.
- What counts toward a SPEC row is `temper-v2 status`. Nothing here moves it.

## First, plainly

- **The kernel's own code is barely proved.** 36 of `crates/temper-kernel`'s about 1,070 executable functions sit inside its 14 Verus regions (`/*@ verus! { @*/` to `/*@ } @*/`). Counted on 13 November twice, by the regions' braces and by their marker lines, from `fn` tokens: 36 inside either way, of 1,066 or 1,068 executable functions in all; the 45 spec and proof functions inside the regions, written in `/*@ @*/`, are counted apart, and 1,113 is every `fn`. The commit path is not proved: `commit_move`, `append_commit`, `to_row` and the fold are outside the marks, and `commit_move` builds give-ups between proved calls. There is no proof of the writer fence in any crate.
- **No plant has ever shown a core proof failing.** No patch under `plants/` names `checks/49-core-proofs` or `checks/47-ir-encoding-proof`. The kernel proof over the host (`checks/74`) has one plant that runs, `plants/C-11/reply-fence-gone-past-generation-3.patch`, caught on 12 November.
- **Liveness is checked only at rest.** The model checks' liveness properties (L-2q, L-3q, L-4, L-5, L-8 and the like) say "every state with no enabled step meets the goal", which never judges a run that loops forever. Only `barrier-on-host` and `barrier-on-host-asks-held` have a cycles row, and only Quint's `timers.qnt` has a temporal property under fairness. The Verus proof has one step of L-3. So C-11's three facts an app's liveness proof may assume, and S-CLUSTER-05's "a running node eventually serves the actor", have no check over runs.
- **Many rule-out races only show that a switch exists.** By a reading of every rule and property in the 26 models check 79 runs with `races` (13 November; read, not run), 87 of their 269 races fail, with the rule taken out, a property that restates the guard the rule adds, reads a flag only the rule-out branch sets, or reads the switch itself. Such a race shows the switch exists, not that the design needs the rule, so it is not counted here as a check of its rule; the table under *Rule-out races* names each. 32 more properties hold by the model's own step code with no rule able to reach them: they guard edits to the model, not the design, and 7 of them are the only catch of a planted bug from a plant round. The five kernel mechanism models have no rule-out of the main model at all: their race crates are separate machines.
- **Plants that no check runs are records, not checks:** the 50 proof plants and 11 restore plants in `models/kernel/verus/on-host/kernel_on_host_plants.py`, every model's `plants.py`, plant rounds 1 to 4 under `models/kernel/stateright/plant-round*`, and the Lean checker's plants under `proofs/lean/checker/plants/`. Their results are kept by hand.
- **The model and proof checks run in the background checks after each landing**, not before a push, and a red there stops no push: `tools/temper-v2/src/background-only.txt` lists 73, 75, 76, 79, 85 and every check named `*proof*`, and the three `49-*` checks of proven rows take longer than pre-push's 60 s, so it leaves them to the background too. Several keep a pass under a hash of what they read (74, 77, 78, 79, 85 and the proof part of the three `49-*` checks), so a green may be a kept pass from an earlier commit with the same inputs.

## Which check runs what

| Check | Runs |
|---|---|
| `73-models-on-host` | `barrier-on-host` (with cycles), `log` and its races, `on-host/timers-held` and its races |
| `74-proof-on-host` | `verus/on-host`: the proof with what S-CLUSTER-05 and C-11 ask of it, the restore, the witness runs (26) |
| `75-models-on-host-beside` | every model under `stateright/on-host/` at its fast sizes, with races |
| `76-models-on-host-every-rule` | the sizes 75 can't reach for claims and calls; `barrier-on-host`, `on-host/log`, `on-host/timers-held`, so a plant of them can be caught at a plant's bench |
| `77`, `78` | `verus/on-host` again, with compaction's and calls' theorems |
| `79-models-of-the-rest` | every other model under `stateright/`, `models/isolation`, the six ties under `models/` (`walks.txt`) and the names in `ties.txt` |
| `85-quint-models-on-tlc` | `quint/` and `quint-held/` under TLC, with each rule taken out |
| `72-trace-check-against-the-model` | `models/trace-tie`: the simulator's trace check against `stateright/log` |
| `49-a-fire-applies-once` (S-WORK-02) | `verus/on-host` with its theorems, `on-host/timers-held` at two-armings and its races, one scenario |
| `49-log-checked-at-its-position` (S-LOG-01) | `verus/on-host` with its theorems, three scenarios |
| `49-messages-between-actors` (S-WORK-05) | `verus/on-host` with its theorems, `on-host/messages-held` at reply-slice and three second values, scenarios |
| `49-core-proofs`, `47-ir-encoding-proof`, `49-module-proofs`, `49-lean-*`, `48-explorer-*`, `43-small-checker`, `82-proof-budget` | the proofs of the core crates and the Lean developments (below) |

Runs no check: `stateright/timers` (since 13 November; `quint/timers_port.qnt` ports it), `stateright/module-run-moves-held`, the fair-cycle searches the core models have (`--check=fair`, in `timers-held`, `claims`, `claims-held`, `messages`, `messages-held`, `calls`, `calls-held`), `stateright/run.sh`, `BASELINE.md` and the plant rounds.

## The kernel's mechanism models (C-11), on the host that fences at the reply

`models/kernel/kernel-protocol.md` is the protocol text these follow. It is written with the store fencing an old epoch at the append as its first value; the host v2 runs, which fences at the reply, is its FENCE's second value (`RecheckOwnerBeforeReply`, sections 2.2 and 4.9). The text has not been rewritten for that host. Every race crate under these models (`races/`) is a separate scripted machine of 1 to 34 states for one rule, a counterexample record and not the main model with a rule out.

| Model | Design it states | What it checks | How far | Known limits | Run by |
|---|---|---|---|---|---|
| `on-host/log` (and `log` one level up, the same logic) | One actor's log: one holder per epoch, a commit only at the next position, a reply only after the holder reads its epoch again with the write durable, restores from the host's files (S-LOG-01, S-LOG-02, S-CLUSTER-05) | SC-1, SC-5r, SC-2r, SC-3, S-4, R-1; L-2q at rest; X-1 pinned failing on purpose (the seam's first wording, F-L1); 8 witnesses | Bounded: two-nodes, 1,864,604 states | A move's only check is dedup by key, so S-LOG-01's guard at its position can't be stated. No commit time. No cycles row. Epoch stays at 3 or under at the checked size. Two copies of one model | `on-host/log`: 75, 76, and `plants/C-11/reply-fence-gone.patch` (caught 12 November). `log`: 73, and 72 through `models/trace-tie` |
| `on-host/timers-held` | Timers on that host: arm, fire only while live and due, replace, cancel, give up, the next due time, takeover, with a ghost of every confirmed write (S-WORK-02, S-WORK-03, S-CLUSTER-05) | SC-4, S-5a, NX-1, NX-2, SC-5t (every confirmed write in every later restore), L-3q at rest while a node runs; 11 witnesses | Bounded: two-armings 1,722,965; three-nodes 3,099,969, and 3,233,036 with client moves at any time (`CLIENTS_STOP=0`); small-two 176,875 | G-DUE reads the node's clock, where the code reads commit time. No checked size has two live armings and a cancel or a replace together. The fair search of L-3 (`--check=fair`) runs in no check. `49-a-fire-applies-once` runs only two-armings, where nothing is cancelled or replaced | 73, 75, 76, `49-a-fire-applies-once` |
| `stateright/timers` | The first timers model, one level up | As `timers-held` without SC-5t | Bounded | Misses plant round 2's TM-1, TM-2 and S-5(b) | None since 13 November; `quint/timers_port.qnt` ports it |
| `on-host/messages`, `on-host/messages-held` | Messages between actors: sent from the sender's confirmed view in its log order, decided once at the receiver's position, refusals committed, the outcome back (S-WORK-05). `-held` adds MU-1 (no decision after the sender journaled the message unknown) and merges that ask the step | M-1 to M-5, S-2m; L-4 at rest; `-held` also MU-1, and a `G_RECHECK=out` row where M-3, M-4 and S-2m fail as meant | Bounded: 5,684,209 (default, symmetry); 960,416 at reply-o0; `-held` 9,008,106 at reply-w0m1 and 1,759,994 with G_RECHECK out | At the pinned reply-slice every message is refused, so no check searches a message being applied. M-6 is never pinned with its rules in. W-M4 is pinned `any`, so M-4 can go vacuous unseen. No makes. MU-1 assumes every clock within the skew. In `on-host/messages` the search's merges hide a G-RECHECK plant | `messages`: 75. `messages-held`: 75, `49-messages-between-actors` |
| `on-host/claims`, `on-host/claims-held` | Claims of unique values and grant uses through a registry actor, a repeat's first receipt, one spend per use (S-COMMIT-04, S-COMMIT-03, S-POLICY-04). `-held` adds U-5 (a Bind only of a carried claim, read off the logs) and S-2h | 24 safety properties; L-1 to L-9 at rest | Bounded: 1,022,423 (default, one claimer); 76's sizes with a second claimer, 8,014 to 249,352, with no crash and no drop | A pending claim blocks serving; SPEC and the code keep the actor serving and try again (claims.rs:4-7, 1517). It answers `taken` while a slot is only claimed, where SPEC says that claim waits. U-1, U-3, U-4, S-1c, S-2e, S-2g and LS-1 say nothing at 75's one claimer, and 76 reaches them only with no crash and no drop. LS-1 reads stage's own lease flag. S-3 over a restore is pinned failing as a diagnostic. L-4 and L-9 are pinned nowhere. CL-3's plant passes every size. The CL-2 size (25,102,272 states) is not pinned | 75, 76 |
| `on-host/calls`, `on-host/calls-held` | Outside calls only after confirmation, at most once by a stored key, a query before a resend, every call ends; calling modules' runs D29-1 to D29-5 (S-WORK-07, S-DOOR-12, S-MODULE-11). `-held` adds X-4, E-5 on a page with more, and a status query that may hang | E-1 to E-6, D29-1 to D29-5; L-5 at rest; X-3 pinned failing (F3, a choice for Sesh) | Bounded: reply-s1 1,557,354; reply-d1 218,584; `-held` 1,929,660 and 212,009; 76's reply-run-and-call 941,757 | A holder never loses its go-ahead (cut 15), where the code can (node_task.rs:479, then commit.rs:2978-2986), so X-4 holds while main has a route around it. With G-RECHECK's epoch read removed nothing fails (345,732 states). Its README says S-1a, LS-1, H-1a and D29-3 to D29-5 can't fail unless a step changes | 75, 76 |
| `barrier-on-host` | S-CLUSTER-01's barrier on that host: the answer to a change only once every node has acked or been taken over, with the fence at the reply. A proposed design SPEC holds for Sesh (its DESIGN.md, section 8). No clocks or leases | 7 safety properties (no move or reply or read under old rules after the answer, each change answered, answered, replied and adopted changes in every later restore); 6 witnesses; every run ends (cycles) | Bounded: small, 958,636 (2 nodes, 2 actors, 1 change, 1 move, 1 read) | Its plant that needs a third actor shows only at `small-g`, which no check pins. L-7's fairness is in DESIGN.md, not beside the property. No leases, renewal or skew | 73, 76; `plants/C-11/answer-once-the-up-nodes-acked.patch` (caught 12 November) |
| `barrier-on-host-asks-held` | The same, with what it asks of the runtime as steps: the node list read in its own step, a join, a handler running across its node's adoption, a task's replies through the owner check, and a fenced handler still running kept in the drain (BA-1) | The same promises and `nothing_takes_effect_before_its_commit`; 10 witnesses; every run ends | Bounded: default, 10,021,714 | No crash at the default size. Not walked against code | 79 |

## The models of the rest (check 79)

Each is checked at the sizes `checks/models-of-the-rest/results.txt` names, with each rule taken out in turn (`races`). How many of those races test the design is in the next table.

| Model | Design it states | What it checks | How far | Known limits | Ties |
|---|---|---|---|---|---|
| `board-held` | One node's deploy: the pointers' turn, the swap and the drain under `ctx.board()`, an older life, a restore's window kept per life (S-VERIFY-01/02, S-EVOLVE-03/10, S-CLUSTER-01/02) | 16 safety properties, 8 witnesses, no gap while a deploy waits | Bounded: 7,699 to 977,774 states over five sizes, two restarts among them | One node, one actor. B-1's race runs at one restart, where it can't show | `board-tie` walks 3 rules against the kernel's control actor; `board-row-tie` walks 8 against `Pointers::turn`, `can_serve` and `answer_of` |
| `grants-held` | Who may change an app, after decision 191 (l), (p) and (q): the door asks the served version's policy; the kernel's rules on deploys, approvals, links, a declared role, leases (S-POLICY-03/04/05/09/10/11) | 24 safety properties, 14 witnesses | Bounded: 200 to 132,017 states over seven sizes | The node half models a barrier, while the code runs decision 178's 10 s window (temper-host/src/grants.rs:14-17). No deploy while nodes lag. `a_node_with_no_lease_decides_nothing` lives only in a property's helper. No plant round has read this version | `grants-tie` walks 3 rules |
| `policy-first`, `policy-first-held` | Decision 99's order of what a caller hears (S-COMMIT-03, S-READ-03, S-POLICY-06). `-held` reads its log replayed from nothing | 11 safety properties and 9 witnesses; `-held` 15 | Bounded: 147,630 | `policy_says` copies `door_permits`, so it tests order only. `pending` is pushed and never read, so S-POLICY-06's pending decision is checked by nothing. One record, no faults | `policy-first-tie` walks 11 of 13 rules of `policy-first` |
| `platform-held` | The platform logs: a pair claimed across tenants, a rotation after its barrier, ids never reused, a vault's compare-and-set, one first start (S-AUTH-02, S-LOG-11, S-TENANT-09, S-DOOR-03, S-CLUSTER-02) | 10 safety properties (PL-1 to PL-3 among them), witnesses | Bounded: 6 to 113,724 states over six sizes | Rotation waits for every node, while the code answers at once: it is the barrier still to build. A deleted tenant keeps acting. PL-1 says what `no_id_is_given_twice` says and PL-3 restates the compare-and-set test, though each is the only catch of a plant of the second round; PL-2 adds content. One step per commit | `platform-tie` walks 5 rules; it has no tenant delete and one node |
| `permitted-follow-ons-held` | What S-AUTH-06's proof has to say, over 18 hand-made bundles | 7 safety properties | Bounded: 16 to 177 states | At the default size every new step is disabled. No admission code to compare: the proof per bundle is missing (below) | None |
| `stream`, `stream-held` | A stream, a wait, a page of history and a preview, each decided when it goes (S-READ-05/06, S-WORK-04, S-DOOR-13). `-held` puts each item on a wire to the client | 10 safety properties; `-held` adds what the client got | Bounded: 48 to 9,568 states | One client, one node, the door read as `!adopted`. 10 of 12 rules model what isn't built | `stream-tie` walks 2 page rules of `stream` |
| `module-run-held` | A module run's journal: a request that differs, most calls, a claim per call, cancel, erasure, a removed destination, a late outcome, MR-1 to MR-5 (S-MODULE-11/06/09, S-WORK-17) | 16 safety properties, 11 witnesses | Bounded: 27 to 2,171 states over eight sizes | The code differs on MR-1 and MR-4 (commit.rs:3068-3096). Tiny sizes | None, though `door_call` is on main |
| `module-review-held` | The review step: a pass on each module, a rejection final, no reviewer a typed refusal, answers stored through replay, re-admission, a new verifier (S-VERIFY-08) | 17 safety properties | Bounded: 746,296 | The code keeps one refusal reason (temper-check gate.rs:891-893) | None |
| `made-records` | Decision 146's make: a record of another type made by a message, ids the sender gives or the kernel mints (S-COMMIT-04) | 10 safety properties, 9 witnesses | Bounded: 14,328 to 2,173,656 | A crash only bumps a counter (model.rs:421-426), so a holder's death loses nothing by construction | None; the code is on main (delivery.rs:315-334) |
| `status-left` | Decision 146's follow-on on the status a move leaves | 4 safety properties, read off the log | Bounded: 65,527 and 131,054 | One record | None; `WhenLeft` is on main |
| `entity-groups-held` | How an id names its actor, a child in its group's log, a conflict naming the child (S-COMMIT-04's default) | 12 safety properties | Bounded: 812 and 29,992 | It restates pure functions with a toy digest, and the code's name has a Verus proof of its own (claims.rs:141-151) | `ties.txt` names a scenario for 6 rules |
| `chain-bound-held` | S-WORK-16's bound on a chain of follow-ons, walked back from causes, and S-WORK-09 | 7 safety properties | Bounded: 38,648 and 282,444 | A fan-out past the bound is blocked, where SPEC says refused and journaled (model.rs:156-159) | None |
| `pending-work-held` | S-WORK-17's retry, cancel and fail racing what they name | 12 safety properties | Bounded: 574,262 and 760,608 | One actor; a crash bumps a counter. An early fire is read by nothing | None |
| `effect-slots-held` | One effect in flight per record, each record's in log order, a child's own slot (S-WORK-07) | 10 safety properties | Bounded: 234 to 18,950 | Not walked against `EffectsSoFar`, which keeps per-record slots on main (effects.rs:761-762) | None |
| `node-core-held` | The runtime's stepping of one actor on two nodes (decision 125's core, S-LOG-06) | 10 safety properties | Bounded: 1,729,992 | Its stages differ from the vendored core (vendor/temperd/crates/execution/src/core.rs:255-265, 1527-1553). One actor, one message. Not tied | None |
| `telemetry-held` | One event per confirmed commit, from the log (S-OBSERVE-03) | 8 safety properties | Bounded: 1,161 | A confirm always succeeds, so SPEC's planted defect (a failed append exported) can't show | None |
| `refusal-counts-held` | One commit a period, each key once, what a crash may lose (S-OBSERVE-07) | 8 safety properties | Bounded: 1,084,924 | It lets a crash lose a just-ended period, looser than SPEC; a replaced holder keeps the old holder's flag | None |
| `compaction-held` | S-LOG-10's order: a snapshot, the columnar copy, the window, a wake-up; and S-COMMIT-03's window, as the bucket seals and stores | 9 safety properties | Bounded: 23,678 and 598,322 | Nothing on main compacts. CR3-1's two properties hold with every rule in or out; they are the only catch of plant round 3's CR3-1 plants | `ties.txt` names a scenario that doesn't touch dedup |
| `restore-cut-held` | S-LOG-12's move-back, as far as it must and no further, against a search of every whole cut | 6 safety properties: no restored move rests on what wasn't restored, a restore keeps all the move-back allows (against `greatest_cut`, a search of every whole cut), at most one interval lost, each copy holds its log as it stood | Bounded: 431,394 (3 actors, 4 commits) | No destroyed-key list and no restore in place. The property for S-LOG-08's restore of a whole app from its copies read its rule's switch, and the one for S-LOG-12's no restore in place read a flag only the rule-out step set; both went on 13 November with their rules | None; nothing on main restores |
| `erasure-held` | A key destroyed across nodes, the answer waiting for each node that may hold it, a restored app (S-LOG-08, S-TENANT-09) | 7 safety properties | Bounded: 37 to 115 | Delete and list are one step, while the code lists and then deletes, with a crash possible between (keys.rs:386-403). ER-2 restates the answer's guard. ER-1's reading is for Sesh | None |
| `upload-held` | S-READ-08's sweep as built, and a pause | 15 safety properties; the pause row pins a failure on purpose | Bounded: 45,162 to 103,552 | The pause sizes model a pause SPEC dropped (decision 164 (f)). A key per actor can't fail with one record. | None; no upload route on main |
| `conversion-held` | Records, timers and intents across a deploy, each later version's converter in turn, Quarantine (S-EVOLVE-02/03/10/15, S-COMMIT-05) | 15 safety properties | Bounded: 70 and 1,526 | Main applies one converter (commit.rs:1570-1572), not each in turn. Quarantine's data kept and readable is missing | None |
| `other-apps-held` | S-WORK-06's two ends: the sender's refusal, the receiver's schema and door, a deleted sender | 11 safety properties | Bounded: 65 to 712 | One message; the sender reads the tenant log at the moment it sends. Nothing on main delivers `ToOtherApp` (effects.rs:969). A receiver deleted in flight drops the copy | None |
| `index-chain` | The index actor and the hash chain: a row is its log at its position, a tamper shows against a kept head (S-LOG-03, S-LOG-07, S-READ-02, S-READ-04) | 13 safety properties, 9 to 14 witnesses, X-1 pinned failing (its F-1) | Bounded: 4,771 to 206,600 over five sizes, and 14 rules out with `--without` | Its planted defects G-PER-ACTOR and G-OUTCOME-NO-FEED run in no check. `mix` is not a cryptographic hash (said) | None |
| `models/isolation` | Two tenants of two apps over a flat store, against a per-app record of what each should see (S-TENANT-07/09, S-AUTH-07, S-POLICY-03/09, S-WORK-06) | Cross-tenant and key-scope checks; its "13 promises" are labels on one comparison (props.rs:94-104); 35 witnesses | Bounded: 3 moves, 47,758 states; 57 of 57 rule switches break it | It ties to no code. No tenant delete, crash, restart or budget | None |

## Rule-out races, and what they show

`races` takes each rule out of the model and passes when a property the rule names fails (`small/src/lib.rs`). A race tests the design when that property is read off the state (logs, histories, what a client got, a ghost set at every such event), independently of the rule's own code. It shows only that the rule's switch exists when the property restates the guard the rule adds, reads a flag that only the rule-out branch sets, or reads the switch itself. This table is from a reading of each model on 13 November, not a run, after the nine races re-aimed that day. *Model-edit guards* are properties that hold by the model's own step code with no rule able to reach them: a change to that code can break them, a taken-out rule can't.

| Model | Races | Only show the switch exists (not counted) | Model-edit guards |
|---|---|---|---|
| `barrier-on-host-asks-held` | 18 | none | none |
| `board-held` | 14 | `only_an_admitted_bundle_deploys`, `a_deploy_commits_only_from_its_parent`, `a_start_with_no_end_ends_unknown`, `the_row_moves_only_after_the_reply_check`, `a_reply_waits_for_its_write` | `a_reply_check_passes_only_what_has_landed`, `no_gap_while_a_deploy_waits_for_its_answer`, `no_gap_while_an_admission_runs` |
| `grants-held` | 20 | 17: every rule but `only_what_is_in_the_log_decides`, `a_change_waits_for_every_node` and `a_lease_comes_back_only_caught_up`. The 14 door races are judged by properties that re-run the door's own `fold` and `permitted` on the log, so a mistake in that shared code shows on both sides and no race can catch it | `a_change_every_node_has_adopted_can_be_answered` |
| `policy-first` | 13 | `a_refusal_writes_nothing`, `a_receipt_shows_what_may_be_read_now`, `one_decision_waits_per_caller` | none |
| `policy-first-held` | 13 | `one_decision_waits_per_caller` | none |
| `platform-held` | 7 | `a_decision_names_what_it_read`, `a_first_start_records_once`, `a_vault_key_is_written_by_compare_and_set` | `no_id_is_given_twice_ever` (PL-1; the only catch of round 2 plants) |
| `permitted-follow-ons-held` | 5 | `a_fire_still_passes_the_door`, `a_refusal_at_fire_is_journaled` | `a_fire_its_armer_may_make_passes` |
| `stream` | 12 | `a_reconnect_with_no_position_is_told`, `a_reconnect_with_a_position_resumes_from_it`, `a_wait_is_decided_at_the_position_it_returns`, `a_page_stops_at_its_decision`, `a_node_stops_relaying_once_it_cannot_reply`, `nothing_is_journaled_per_chunk` | none |
| `stream-held` | 12 | `a_wait_is_decided_at_the_position_it_returns`, `a_page_stops_at_its_decision`, `a_node_stops_relaying_once_it_cannot_reply`, `nothing_is_journaled_per_chunk` | `a_wait_returns_only_a_confirmed_position`, `no_preview_after_its_call_ended` (each the only catch of a round 2 plant) |
| `module-run-held` | 16 | `journaled_before_it_is_sent`, `a_claim_per_call`, `a_refused_claim_starts_nothing`, `the_door_decides_each_call_under_what_its_node_adopted`, `unknown_only_when_the_kernel_cannot_yet_tell`, `a_result_is_taken_after_its_final_outcome`, `nothing_is_sent_once_the_run_ended`, `the_door_decides_each_send_under_what_its_node_adopted` | `a_request_sent_is_what_its_start_holds` |
| `module-review-held` | 12 | `no_approval_passes_a_rejection`, `only_a_later_holder_ends_a_start_unknown` | `a_fully_heard_admission_can_end`, `a_proposal_ends_unknown_only_from_a_start`, `an_admission_hears_each_module_itself`, `an_ask_in_flight_ends_with_what_it_heard`, `each_answer_is_stored_under_the_version_it_was_asked_of` (the only catch of a round 4 plant) |
| `made-records` | 8 | `a_record_there_takes_the_applied_path_if_missing` | none |
| `status-left` | 4 | none | none |
| `entity-groups-held` | 7 | `the_door_reads_from_the_right` (and two more read other rules' switches through the door: `a_childs_id_is_written_as_the_door_reads_it`, `a_spawn_makes_only_its_own_child`) | `a_value_is_held_by_one_record`, `a_move_giving_a_held_value_leaves_every_record_untouched`, `a_record_exists_only_by_its_initial_action`, `a_child_is_made_only_by_a_parent_that_exists`, `a_move_changes_only_the_record_it_names` |
| `chain-bound-held` | 9 | `a_refused_commit_makes_nothing`, `each_move_keeps_to_the_fan_out` | none |
| `pending-work-held` | 12 | `only_a_logged_move_removes_pending_work`, `a_move_on_pending_work_passes_the_door`, `a_retry_never_fires_a_timer_early`, `a_retry_is_refused_past_its_bound`, `a_cancel_of_a_call_sent_ends_unknown`, `a_move_ends_its_work_as_it_names`, `ended_work_is_never_sent_again`, `work_ends_unknown_only_past_its_bound` | `at_rest_each_piece_of_work_has_ended` |
| `effect-slots-held` | 7 | `one_in_flight_per_record`, `each_record_has_its_own_slot`, `only_a_later_holder_journals_unknown`, `only_the_life_that_began_it_hears_its_end` | `every_ended_effect_began` |
| `node-core-held` | 12 | `serve_only_within_the_lease`, `fire_only_when_due`, and by the letter `take_only_a_lapsed_lease` | none |
| `telemetry-held` | 6 | `an_event_goes_only_once_confirmed`, `telemetry_never_delays_a_move`, `undelivered_events_keep_no_actor_loaded` | none |
| `refusal-counts-held` | 6 | none (two re-aimed on 13 November) | none |
| `compaction-held` | 10 | `an_entry_stays_for_its_window`, `past_the_window_a_repeat_is_new` | `a_stored_snapshot_holds_what_it_names`, `the_sealed_copy_holds_what_it_names` (CR3-1; the only catch of round 3's CR3-1 plants) |
| `restore-cut-held` | 5 | none (one re-aimed and two taken out on 13 November) | none |
| `erasure-held` | 9 | none | none |
| `upload-held` | 14 | `a_sweep_a_window`, `served_only_when_a_commit_names_them`, `a_read_finds_bytes_where_they_stand` | `a_commit_names_the_bytes_its_upload_stored` (U-1; the only catch of a round 2 plant), `a_key_reused_on_another_actor_is_a_different_write`, `no_other_step_loses_a_committed_uploads_bytes`, `a_sweep_takes_each_old_object_its_actor_lets_go`, `unnamed_bytes_do_not_stay_for_good` |
| `conversion-held` | 10 | `each_converter_in_turn`, `a_deploy_writes_no_record`, `a_read_writes_nothing` | `each_outcome_for_a_quarantined_record_is_journaled`, `at_rest_no_intent_waits_on_a_quarantined_record` (it may never apply: the reading found no state at rest with an intent waiting) |
| `other-apps-held` | 8 | `the_sender_refuses_what_its_platform_log_says_cant_land`, `only_what_it_publishes`, `checked_against_what_it_serves_now`, `decided_by_its_own_door`, `an_outcome_with_no_sender_is_counted`, `only_a_commit_sends` | `a_refusal_at_the_sender_names_the_position_it_read`, `no_copy_leaves_a_deleted_sender` |
| `index-chain` | 14 `--without` rows | Not read this way: each row is a whole search with one rule out, and the same-count rows still move a property's word | none read |
| `models/isolation` | 57 rule switches | Its 13 promises are labels on one comparison, so each switch shows that comparison fails | none read |

In all: 87 of 269 races show only the switch, 182 test the design, and 32 properties are model-edit guards. A looser reading, which counts a ghost set at every event as state even when its test copies the guard, would move some of the 87 to the design side: one reader put it at 20 of its 37. Making the 87 independent of their rules is not done (below).

## Ties to the code

| Tie | What it does | Known limits |
|---|---|---|
| `models/board-tie` | Seeded walks of `board-held`'s control steps, each asked of the kernel's `ServedMachine` over rows in memory | "Wrote" counts only new keys (main.rs:189), so an overwrite or a delete reads as none. No faults |
| `models/board-row-tie` | Walks of `board-held`'s node steps against `Pointers::turn`, `can_serve` and `answer_of` | Node facts are the model's own state. It tolerates the model's F-3 |
| `models/grants-tie` | 3 rules of `grants-held` against the control actor and `AdoptedGrants` | Approvals, erasure, links, leases and the barrier aren't walked. Its README says it keeps grants "as temper_host::grants does"; it keeps its own copy |
| `models/platform-tie` | 5 rules of `platform-held` against `PlatformMachine` and `NodeStarts` | No tenant delete; one node. `AlreadyRecorded` alone taken out still passes (said) |
| `models/policy-first-tie` | 11 of 13 rules of `policy-first` under `CedarDoor` | One record. A grant change rebuilds the machine instead of following grants |
| `models/stream-tie` | 2 page rules of `stream` | Streams, waits and previews have no code |
| `models/trace-tie` | The simulator's trace check (`crates/temper-sim/src/protocol.rs`) against `stateright/log`, both ways | It judges host steps only: no G-DEDUP, G-FP, G-FRESH, G-CP, G-WAKE, fold or answers. No QA run writes a log, so C-11's "checked against the logs QA runs write" has nothing to read; check 72 replays two hand-written samples |
| `checks/models-of-the-rest/ties.txt` | Names the scenario that holds a rule; 79 fails if a name stops standing | It reads names only. Every scenario it names is outside `scenarios/suite`, which decision 204 (a) retires; when those go, its rows go too, and no scenario ties a model's rule |

Every walk runs over an in-memory store with a fixed clock, no faults and no concurrency. No model takes its constants from the code's limits (C-04).

## Quint and TLA+ (check 85)

| Model | Design it states | What it checks | How far | Known limits |
|---|---|---|---|---|
| `quint/kernel.qnt` | The shared host for one actor, fence at the reply | A library: the rule switches G-BUMP, G-RECHECK, G-ACK, G-POS, G-LOAD, SNAP-FIRST, RESTORE-NEWEST | Bounded | Epoch 3 or under at default |
| `quint/log.qnt` | A log fenced at the reply | 5 invariants, 5 witnesses; 10 rules out, each caught by its named property | Bounded: 2 nodes, 1 crash, 1 steal | Deadlock off and no temporal property, so no liveness. No S-4, no commit time. `quint-held`'s G-RECHECK-PAST-3 row shows the epoch bound misses an epoch-4 fence bug |
| `quint/timers.qnt` | Timers on that host | 5 invariants, a temporal property under weak fairness, 6 witnesses; 11 rules out | Bounded: TIME_LIMIT 2 | Its give-up is one FireRetry commit per failed delivery (timers.qnt:105-113); SPEC S-WORK-03's default and the code have one `GiveUp` commit, so this is not v2's give-up. Blind to a failed delivery before due (Q-1) and the earliest wake (Q-2) |
| `quint/log_port.qnt`, `timers_port.qnt` | Ports of `stateright/log` and `stateright/timers`, for `COMPARISON.md` | Counts at Stateright's `small` | Bounded, tiny | A cross-check of counts. At `small`, GiveUp, Cancel and Replace can't be reached |
| `quint-held/` | The same with a time on FireRetry and GiveUp, G-RECHECK-PAST-3, and `timers.qnt` closing Q-1 and Q-2 | As above | Bounded | The same give-up as `quint/timers.qnt` |
| `quint/tla`, `quint-held/tla` | The compiled TLA+ TLC reads, hashed in `compiled.txt` | 85 fails on a hash mismatch | — | On a machine without Quint and Apalache, the tie is hashes only |

## Verus: the kernel over the host (S-CLUSTER-05, C-11)

| File | Design it states | What it proves | Known limits | Run by |
|---|---|---|---|---|
| `verus/on-host/kernel_on_host_proof.rs` | The kernel over an abstract host that fences at the reply, with the host's facts as step guards (listed at its top) | For every run of any length: SC-3, SC-4 and S-5a, commit time never back, M-1 when the window is safe, M-3 to M-5, U-1, U-2, E-1 to E-6, SC-5(b), three clock theorems, one step of L-3; compaction's rule (77); calls and the link (78) | Not proved: the barrier, M-2, liveness, "never served before its due timers' armings are loaded", and "at most one node's work per epoch becomes visible" as a property of what becomes visible (commits carry no writer). Claims are proved for an Ask commit with the attempt read from the log; the code counts attempts in a node-local task (claims.rs:1377-1379) and SPEC says that commit is not built. One theorem 74 pins, `only_the_current_holder_lets_work_out`, restates the release step's guard with an empty body. Its two liveness host facts are used by no theorem | 74, 77, 78, and the three `49-*` checks of S-WORK-02, S-LOG-01 and S-WORK-05 |
| `verus/on-host/kernel_on_host_restore.rs` | The restore built from the host's files | An answered write is in every later restore; a write stored after a later snapshot is never restored; a restore is a whole prefix | One actor. Durable and checked are ghosts. The link to the proof is per-step guards, not a refinement over runs. Its witnesses never take Cache, Copy, Compact or Delete | 74, 78 |
| `verus/on-host/kernel_on_host_witness.rs` | Concrete runs through the proof's steps | Every step kind and input kind is taken (26 verified) | Some branches unwitnessed on a replaced holder | 74 |

## Proofs of the core crates (C-12)

| Where | What it proves | Known limits | Run by |
|---|---|---|---|
| `crates/temper-ir` | The encoding round trip (encoding.rs:182, 191) and per-version field pins; about 72% of functions in one proof or the other | json.rs, verdict_record.rs, scope.rs and hash.rs unproved. S-IR-03's planted defect (a dropped field) has no plant | 49-core-proofs, 47 |
| `crates/temper-step` | `step_within` gives `applied_as_declared` (one_move.rs:446); `may_go_next` gives the exact set (explore.rs:658); about 66% in marks | The value side's answers are `arbitrary()` (value_side.rs:163), so what values compute is not proved; `impl ValueSide for OnValues` is outside the marks | 49-core-proofs |
| `crates/temper-check` | `verdict_of`: Proven means the proof was accepted (verdict.rs:80); the search's report is so (search.rs:1842); about 38% in marks | Its inputs come from the unproved admission code (gate.rs: 0 of 44 in marks). SPEC's verdict plants: none (`promises/held.txt`) | 49-core-proofs |
| `crates/temper-kernel` | `timer_changes` maps follow-ons to timer rows (commit.rs:1438); `holding_move`; `commit_time_after` (:1375); dedup | 36 of about 1,070 executable functions in its Verus regions. The commit path and the writer fence are not proved. No `plants/C-12` | 49-core-proofs |
| `crates/temper-quint`, `crates/temper-quint-parser` | Unifier termination and depth; lexing, brackets close, a refusal names its reason | Lowering (3.5k lines) unproved (said in NOT_YET). That an accepted file is one tree is not proved | 49-core-proofs, 49-quint-parser |
| `crates/temper-admission` | 132 opaque stand-ins for what a module calls, each promising nothing | Determinism and NaN rules are trusted | 49-module-proofs (one plant) |
| `checks/49-core-proofs` | Pinned Verus with `--no-cheating`; `open_marks.py` refuses assume, admit, external, cfg and unsafe in marks | No plant names it. It says nothing of the marked functions with no `ensures`. vstd's specs are trusted and not named in `docs/TRUSTED-BASE.md` | — |
| `checks/82-proof-budget` | Budgets in solver units | It runs on stand-in apps, not the corpus (held) | — |

## Lean (C-12)

No `sorry`, `admit`, `axiom`, `native_decide`, `implemented_by` or `unsafe` in any .lean file; the kept axiom lists name only `propext`, `Classical.choice` and `Quot.sound`.

| Development | What it proves | Known limits | Run by |
|---|---|---|---|
| `proofs/lean/checker` | Every rule of the checker sound (RuleTable.lean:497); an accepted proof means the claim holds (Proof.lean:474) | Its 103 Lean, 174 Rust, 170 admission and 97 Verus plants run in no check. Lean has no i128, depth or node limits, so it can only accept more than Rust | 49-lean-checker |
| `proofs/lean/explorer` | The breadth-first safety search's report is true (Coverage.lean:50-69) | The Rust liveness search (liveness.rs) and branch coverage are not modelled | 49-lean-explorer, with 46 plants |
| `proofs/lean/translation` | Valid questions mean the rule holds on every run, for any number of records (Main.lean:17) | A small IR with 4 rule forms; temper-ir has more (`RecordLiveness`, `Policy`, whole-table `CrossRecord`). Nothing ties it to the Rust question builder (questions.rs) | 49-lean-translation, with 63 plants |
| `proofs/lean/link` | Accepted proofs mean the question is valid (Main.lean:191), for one toy rule end to end | One rule. No plants | 49-lean-link |
| `checks/49-lean-meaning` | Sampled moves through Lean's `Meaning` against `temper_step::step` | Follow-on delivery and timer replacement are rewritten in compare.rs:8-16 | 49-lean-meaning |
| `checks/core-proofs/mirror.py` | Pairs each Lean definition with its Verus `lean.rs` item by hash | A pin means someone read both sides together, not that they agree | 49-core-proofs |

## Retired on 13 November

Under decision 204 (b), each stands in git at main `12d937200`:
- **The host that fences at the store**, which v2 left on 7 November: `stateright/barrier`, `messages`, `claims`, `calls`, and `verus/kernel_f9fix_proof.rs`, `kernel_f9fix_clockfree.rs`, `kernel_f9fix_witness.rs` with their `NOTES.md`. f9fix's was the only Verus barrier proof.
- **The older copy of the host proof**, `verus/kernel_on_host_proof.rs`, its witness and its plants. Its restore read only the current owner, so it couldn't state work taken over in a restore; `49-a-fire-applies-once` and `49-log-checked-at-its-position` proved over it until then, and now prove over `verus/on-host/`.
- **First copies whose `-held` copy holds all they held**: `barrier-on-host-asks`, `board` (it failed two properties at two restarts with no plant), `chain-bound`, `compaction`, `conversion`, `effect-slots`, `entity-groups`, `module-review`, `node-core`, `pending-work`, `permitted-follow-ons`, `refusal-counts`, `restore-cut`, `telemetry`, `on-host/timers` (it missed TM-1). `platform` went in favour of `platform-held`, which has its states with three properties more.
- **Six that state the design wrongly or hold over a known break**: `roll` and `roll-held` (StartNew always brings release 1, so the old release never runs after a rollback), `other-apps` (each property its guard restated), `module-run` (a call could leave after its run ended), `erasure` (held while ER-1 breaks S-LOG-08), `upload` (the sweep from before decision 164 (f)). `other-apps-held`, `module-run-held`, `erasure-held` and `upload-held` stay, with the limits above; nothing replaces `roll`.

## Models and proofs not yet built

Each is asked by a SPEC row, and nothing here states it.

**Asked by C-11, C-12 and S-CLUSTER-05**
- **Liveness under fairness, checked over runs**: C-11's three facts an app's liveness proof may assume (a due timer fires or its give-up is journaled; a queued follow-on ends; every outside call ends), and S-CLUSTER-05's "a running node eventually serves the actor". Only at-rest checks run; the models' fair-cycle searches run in no check; the proof has one step of L-3.
- **The barrier for any size on the host that fences at the reply.** It is bounded only, in `barrier-on-host`. The retired f9fix proof was for the old host.
- **The kernel proof's missing properties**: "at most one node's work per epoch becomes visible" as a property of what becomes visible; "never served before its due timers' armings are loaded and pending intents resumed"; M-2's order, which is bounded in the messages models only.
- **The writer fence and the commit path as built, in Verus**: `commit_move`, `append_commit`, `to_row` and the fold, so that C-12's planted defect (a move's timer rows left out of its commit record) would fail a proof; and a `plants/C-12` against `49-core-proofs`.
- **What the value side computes; Quint-to-IR lowering; the rest of temper-kernel**, in Verus.
- **In Lean**: a tie from Rust's `questions.rs` to Lean's `questionsFor`; the explorer's liveness search and branch coverage; translation for `RecordLiveness`, `Policy`, entity groups and whole-table cross-record rules.
- **Constants taken from the code's limits (C-04).** No model reads `temper_ir::limits`.
- **The protocol checked against logs from a live cluster that QA runs.** No such log exists.
- **A trace check of the kernel's moves**: G-DEDUP, G-FP, G-FRESH, G-CP, G-WAKE, the fold and the answers. Only host steps are judged.
- **Plants against the core proofs**: C-12's named planted defects (the timer rows left out of a commit, and the verdict code's), and a dropped-field plant against `47`.

**Asked by other proven rows**
- **S-AUTH-06**: admission's proof, for each bundle, that its follow-ons are permitted. `permitted-follow-ons-held` states the duty over made-up bundles; no check proves it of a bundle.
- **S-LOG-10**: compaction for any size with snapshots that delete. The proof keeps every record, and nothing on main compacts.

**Asked by rows where order, races or crashes matter**
- **S-POLICY-04**: decision 178's and decision 200's 10 s windows on a monotonic clock, with a delete or refusal heard stopping a node at once. This is what the code builds; the models state a barrier instead.
- **S-EVOLVE-04 and S-CLUSTER-01**: a roll and a rollback, with the old release booting on new data, a join with its certificate, and a takeover during a roll (`roll` was retired as wrong, so there is none).
- **S-CLUSTER-01 on the current host**: lease renewal as a conditional write, the twice-the-skew wait, a read decided only before its lease ends. Only the retired `barrier` modelled these, for the old host.
- **S-TENANT-09 and S-LOG-11**: a tenant's delete and what follows it, a deleted tenant's log retiring its apps' control actors.
- **S-WORK-03**: v2's give-up, one `GiveUp` commit read from the host's record. SPEC's own default line says that step is unmodelled, and Quint's timers state the other way.
- **S-COMMIT-04**: a waiting claim seated by the commit that frees the value, while the actor keeps serving.
- **S-AUTH-02**: the credential's verification path, and two tenants binding one pair at once.
- **S-WORK-07 and S-DOOR-12**: backoff, the status query, deadlines, turns across destinations.
- **S-DOOR-13**: a stream's send only after the confirmed commit and the journaled start, and a broken stream ending unknown.
- **S-WORK-04**: a wait's follow-on, armed and consumed like a timer.
- **S-LOG-08**: erasure through every reader, a crash between the listing and the delete, and a restore of a whole app from its copies, across all its actors, that destroys each key on its destroyed-key list before it serves. `erasure-held` states such a restore for one key; `restore-cut-held`'s property for a whole app read its rule's switch and went.
- **S-LOG-12**: a restore never rewinds or rewrites the live log, with a restore in place as the step it rules out (`restore-cut-held`'s property for that read a flag only the rule-out step set, and went).
- **S-OBSERVE-03**: a commit lost before confirmation.

## What's done, what isn't, what's next

**Done on 13 November** (decision 204 (b)):
- The two checks of proven rows that proved over the superseded host proof, `49-a-fire-applies-once` and `49-log-checked-at-its-position`, prove over `verus/on-host/`.
- The checks and ties that ran copies with known holes run the `-held` copies: `timers-held` in 49-a-fire, 73 and 76 (73 with a row where client moves come at any time), `messages-held` in 49-messages, `board-held` in both board ties.
- 31 models and proofs retired (above: the audit's 29, with `platform` going in place of `platform-held`, and `board` and `on-host/timers` once their checks ran the `-held` copies), with what is now missing listed below.
- 3 properties that could not fail taken out (restore-cut-held's two, which read their rule's switch, and telemetry-held's, whose ghost nothing sets), and 9 races re-aimed at a property read off the state (the models' READMEs say which). Seven more that hold with every rule in or out stay, each the only catch of a planted bug, labelled in its README as caught by planted bugs, not by a race.
- `models/kernel/README.md` and this page rewritten to say what each check runs.

**Not done, and next**, roughly in order:
1. **The 87 races that only show a switch exists**: give each a property read off the state, apart from the rule's own code. `grants-held`'s door races first: its properties need a second statement of who may change what, not the door's `fold` and `permitted` again.
2. **The 32 model-edit guards**: state each so a taken-out rule can reach it, or say in its model that it guards the model's code; the seven a plant round needed already say so.
3. **Liveness over runs**: pin the fair-cycle searches (`--check=fair`) the core models already have, and give `log`, `timers-held`, the messages, claims and calls models a cycles row.
4. **Sizes the checks don't pin**: `barrier-on-host` at `small-g` (three actors); `timers-held` with two live armings and a cancel or a replace, in 76 and 49-a-fire; a messages size where a message is applied; two claimers with a crash; the CL-2 size.
5. **Copies run twice**: move `policy-first-tie` and `stream-tie` to the `-held` copies and retire `policy-first` and `stream`; keep one of `log` and `on-host/log`; retire `stateright/timers` with `quint/timers_port.qnt`; add `module-run-moves-held` to 79 (its `late` witness is missed by a four-thread search, so it needs a one-thread row).
6. **Where a model and the code or SPEC differ**, say so in the model and either change it or ask: `on-host/claims` (serving while a claim waits), `on-host/calls` (a lost go-ahead), `grants-held` (decision 178's window), `conversion-held` (one converter on main), `chain-bound-held` (refuse and journal), `erasure-held` (list and delete as two steps), `upload-held` (the pause sizes), `quint/timers.qnt` (the give-up), `made-records` (a holder's death loses nothing by construction); and `entity-groups-held`, `effect-slots-held`, `status-left` and `made-records`, whose READMEs say the code isn't on main where it is.
7. **The ties**: `board-tie` to compare the whole row map; `board-row-tie` to fail on `asked_later`; `grants-tie` and `platform-tie` READMEs to drop claims they don't hold; walks of `module-run-held` (`door_call` is on main), `effect-slots-held` (`EffectsSoFar`) and `compaction-held` (dedup.rs).
8. **Plants nobody runs**: put `kernel_on_host_plants.py` and the Lean checker's plants in a check; write `plants/C-12` and a dropped-field plant for `47`.
9. **The kernel proof**: state claims for the attempt the code runs, or label U-1 and U-2 as an unbuilt design; witnesses for Cache, Copy, Compact and Delete in the restore.
10. **The models and proofs not yet built**, above.
