# The barrier on a host that fences at the reply, with what it asks of the runtime

For Sesh and whoever builds the barrier. `../barrier-on-host` is the design and its model. An independent review of it (records, `work/build/run/unit-notes/barrier-review.md`, 10 November) found no error in its logic, but found that the model takes four things about the runtime and the node list as given, and that each of them, built the obvious way, breaks a promise. This model makes three of them steps with rules of their own, and each rule's race shows that taking it out fails a promise. The fourth, a re-claim's restore, is a fact of the host, so it is a conformance scenario (S-LOG-06): `scenarios/host/conformance/reclaim_restores_from_the_bucket.rs`. The pinned runtime keeps it already, so the scenario has no red and lands as coverage.

C-11's default keeps an existing model's logic as it is and puts anything new beside it, so `../barrier-on-host` and its DESIGN.md stay as they are. Sections 2 and 3 below are written to replace that DESIGN.md's sections 4 and 6 once Sesh says they may. Until then they are this model's. Nothing here is proven: each result is "checked to" the size it names (RESULTS.md). This model's author is also the reviewer who asked for it, so it needs a reader who wrote neither.

## 1. What is new, and what it showed

| What `../barrier-on-host` takes as given | Here | Without its rule |
|---|---|---|
| The answer checks every life at the moment it answers | The control holder lists node records in a step of its own (`ListNodes`), and answers when every listed life has acked. A node may join while a change waits (`join`) | The list read before the pointer moves, or a life claiming before its record is stored: a node no one listed answers a read under the old rules after the answer (18 steps each) |
| A handler decides and sends in one step | A handler runs between `StartMove`, `StartChange` or `StartRead` and `Return`. It decides under what its node had adopted when it started. One runs at a time per actor | An ack that doesn't wait for a running handler: a move decided under the old rules lands after the answer and is restored (14 steps) |
| Every reply is a handler's | A node-local task's reply (a stream page, a client's wait) is decided beside the handlers, under what the node has adopted, and waits for the same owner check | A task reply that skips the check: a replaced node answers a stream page under the old rules after the answer (13 steps) |

A refusal and a read by id are handler replies that wrote nothing, which `../barrier-on-host` already had as reads, so they are one kind here. A signed media link is the one stated exception (FOR-SESH item 30): issuing it is a read and goes through the check, and an issued link lasts until it expires.

The rest is `../barrier-on-host`'s pick, step for step. The candidates, the tail-dropping variant and the strict reading of item 72 stay there and are not repeated here.

## 2. The design (to replace `../barrier-on-host/DESIGN.md` section 4)

The normal path has six steps.

1. **Commit.** The change is a move of the control actor. Nothing happens until its own reply check has passed. From then on it is in every later restore.
2. **Swap the pointer.** The holder writes the app's pointer object with one conditional write, only to a change whose reply check has passed (G-RELEASED). This is S-POLICY-04's "nothing takes effect before its commit": without it a node decides under a change a later snapshot drops.
3. **Adopt.** The holder tells each node by message, and sends again until that node has acked. A node reads the pointer, and every handler and task it starts from then on decides under the change. Nothing stops, and nothing already started is called back.
4. **Drain and ack (G-DRAIN).** A node acks once nothing it started under older rules is still running, still on its way or still waiting for its check. That covers three things: a handler that started before the adopt and hasn't returned, every write it sent (a fenced activation's included, whose upload carries on until it is stored), and every reply it decided, a task's included, until its check has passed or fenced it.
5. **List.** Only after the pointer has moved, the holder lists the app's node records. A life stores its record before its first claim, so a life missing from the list started after the list was read, which is after the swap, and it reads the pointer on every claim. The list shows every life whose record was stored, a crashed one too, until its actors are dealt with.
6. **Answer.** When every listed life has acked, the holder answers. It reads no actor.

If a listed life doesn't ack, because it is dead or stuck:

7. **Take its actors.** Each new owner holds the actor first, then reads the pointer (G-ADOPT), restores from the bucket, and stores its snapshot. The claim needs no safety wait, since the fence is the reply check, but it must get past the host's lease rule: wait for a dead node's lease to run out, and for a stuck node write its lease record so that its next renewal stops it.
8. **Count (G-COUNT).** Only after the swap, the holder reads each owner record. An actor counts once its owner has acked and that owner's snapshot is stored, or once it was handed off clean with nothing running and nothing on its way. It answers when every actor is counted.

**Every reply for an app's actor passes the reply check.** That means a handler's reply (a read, a refusal, a read by id, a move's receipt), a node-local task's (a stream page, a client's wait), and the issue of a signed link. None skips it on the strength of a lease. That is why reads need no clock here. If any reply ever skips the check to save the read, S-CLUSTER-01's lease rules for reads come back with it.

**On one node** the barrier is still a pointer swap with a drain, with no list in normal running. Step 4's handler and step 7's restore from the bucket apply there too: a restart on the same disk must not serve from what its older life left, and the drain must wait for a handler that began before the swap.

## 3. What the runtime must add (to replace `../barrier-on-host/DESIGN.md` section 6)

The host's reply check, restore rule, snapshot before the first reply, frozen check batches and fenced read replies all stay as they are. It needs these additions:

1. **A pointer object per app.** One read after a claim and before the first handler, and one conditional write after the change's reply check passes, with a way for the actor machine to ask for both.
2. **A way to know older work has ended.** For each handler: when it started, under which adoption, when it returned, when its write is stored, and when its reply check has passed or fenced it. A handler running when its node adopts holds that node's ack. A fenced activation's upload carries on until it is stored. A handler still running after a fence counts as not ended. A node-local task's reply waiting for its check counts too.
3. **Node records that keep every life, stored before the life's first claim.** A restart today overwrites its record, which would hide an older life that never acked, so the list must show that life until it is dealt with. A clean stop hands off its actors, waits for any claim it has on its way, and only then removes its own record (argued: no step here removes a record).
4. **Take over every actor of a node, with nothing else asking**, idle ones included, found by listing the app's owner records.
5. **Revoke a stuck node.** A conditional write of its lease record, naming another life and an expired time, so that its next renewal stops it and other nodes may claim. It stops the whole node, for every app on it.
6. **Say a snapshot is stored.** One read of the name of an epoch's first file, or a message from the new owner.
7. **A claim restores from the bucket.** A node that claims an actor back never serves from the local database an earlier, replaced activation left. The pinned runtime keeps this today: it reuses a local file only after an eviction, at exactly the next epoch, in the same process (`vendor/temperd/docs/storage.md`), and `reclaim_restores_from_the_bucket` holds it to that: a node replaced while alive, whose own write was fenced, claims the actor back and restores what the bucket holds.
8. **Every reply through the owner check,** as section 2 says, the node-local task's way to hear commits included (section 0 of SPEC: a node-local task hears each commit an actor it holds confirms).

## 4. Its rules

Each is a rule of this model with a race in `races`: taken out, the property its row names must fail at the size it names, by a shortest run. RESULTS.md has each run.

| Rule | Entry | Fails without it |
|---|---|---|
| `only_a_checked_change_moves_the_pointer` | S-POLICY-04 | nothing takes effect before its commit |
| `a_node_adopts_only_what_the_pointer_names` | S-POLICY-04 | nothing takes effect before its commit |
| `a_claim_reads_the_pointer_before_it_serves` | S-EVOLVE-03, S-CLUSTER-01 | moves |
| `the_ack_waits_for_running_handlers` | S-CLUSTER-01 | moves |
| `the_ack_waits_for_writes_on_the_wire` | S-CLUSTER-01 | moves |
| `the_ack_waits_for_replies_to_be_checked` | S-CLUSTER-01 | replies |
| `a_count_needs_the_owners_stored_snapshot` | S-CLUSTER-01 | moves |
| `a_count_needs_the_owners_ack` | S-CLUSTER-01 | moves |
| `a_hand_off_waits_for_its_write` | S-CLUSTER-01 | moves |
| `no_count_or_answer_before_the_swap` | S-CLUSTER-01 | moves |
| `a_reply_checks_the_owner` | S-CLUSTER-05, section 0 | replies |
| `a_reply_waits_until_what_it_covers_is_stored` | S-CLUSTER-05, section 0 | moves |
| `a_reply_joins_no_check_already_passed` | section 0 | reads |
| `a_task_reply_checks_the_owner` | S-POLICY-04, S-READ-06 | reads |
| `a_life_stores_its_record_before_it_claims` | S-CLUSTER-01 | replies |
| `the_list_is_read_after_the_swap` | S-CLUSTER-01 | replies |
| `the_list_keeps_every_life` | S-CLUSTER-01 | moves |

"Moves", "replies" and "reads" are the first three promises: no move written after the answer under old rules can commit, no reply under old rules passes its check after the answer, and each read decided after the answer uses the new rules.

## 5. What this does not cover

- **Sizes.** No result goes past the sizes RESULTS.md names: at most 3 lives, 3 actors, 2 changes, 2 steals, 1 crash and 1 hand-off. Only a proof would go further, and none is written for this design.
- **Two changes** are not checked here yet (RESULTS.md says which runs were still going). `../barrier-on-host` checks them in full.
- **Not modelled**, as in `../barrier-on-host`: messages between actors and their outbox copies, timers, claims and budgets, module runs, compaction, two apps sharing a node, time, and the platform records' barrier. Forgetting a crashed life stays open: the list keeps it, and each later change counts its actors.
- **The bucket.** Conditional writes, read after write, and a listing that shows every file stored before it began are assumed, and so is a pointer that never goes back. Nothing here has run on a real bucket.

## How to run

```sh
./results.sh gate        # the default size, its cycles check and every race, as checks/79-models-of-the-rest runs them
./results.sh sizes       # the larger sizes RESULTS.md names
cargo run --release --offline -- check --size=default
cargo run --release --offline -- check --size=race --without=the_ack_waits_for_running_handlers
cargo run --release --offline -- races --race=the_list_is_read_after_the_swap
cargo run --release --offline -- cycles --size=default
```

A stopped search prints "no result", and its line in `runs.log` says so. A stopped search is never a pass.
