# The barrier on a host that fences at the reply

For Sesh. This is the design for answering a deploy or a permission change when the host fences at the reply, with a small model of it in `src/`. Nothing here is proven: each result is "checked to" the size it names (section 7). The agent that wrote the model also chose and ran its plants, so it still needs an independent review.

## The short version

- **The pick: an ack from every node, or that node's actors taken away.** The control actor commits the change and swaps the app's pointer once its own reply check has passed. Each node adopts the change, waits until its older work has drained, and acks. Once every node has acked, the control actor answers. If a node never acks, the control actor answers only when every actor is held by a node that has acked with its snapshot stored, or was handed off clean.
- **What it costs.** No extra bucket read on any reply. One extra read each time an actor is activated. One list per change. When a node is lost during a change: a scan of the app's owner records, and a takeover of each actor that node held.
- **What it keeps.** All three promises, at every size checked, with no clock anywhere. Reads no longer rest on clocks on this host, because every read's reply passes the owner check.
- **A move written but not yet replied to is not committed.** Its outcome is unknown. It commits when its reply check passes, or when a later owner's restore carries it and that owner's reply check passes. If it commits, it counts from the moment it was written. So the first promise means: no move written after the answer under the old rules ever commits.
- **The revocation flag and the version check both fail the first promise, for one reason.** A stale node's write can still land after the answer, and the next owner's restore carries it. Stopping the reply doesn't stop that. Dropping such writes on restore doesn't work either: it also drops moves that were already replied to, because the reply check leaves no mark.
- **On one node the barrier is a pointer swap with a drain.** Checked, with the guard planted.

## 1. What the fence at the reply changes

On this host a store can't refuse a late writer. A node may store a file in its own epoch's area at any time, even long after it was replaced. Two things stop that from mattering:

- A reply or a send leaves only after one read of the actor's owner record, begun after the write was stored, finds the writer still named there. This is the **reply check**.
- A new owner stores a snapshot as the first record of its epoch, before its first reply. A restore takes the newest epoch that has a snapshot, so once that snapshot is stored, every older area is out of every restore.

The barrier model ran the protocol under this choice (`../barrier/RESULTS.md` at main `12d937200`, P4, and 4.9; that model, of the store that fences at the append, was retired on 13 November). It found two ways to break BR-1:

1. **A change can drop out of history after nodes acted on it.** A replaced control holder stores a change while the next holder's snapshot is on its way. Nodes adopt it and ack it, the snapshot lands without it, and a later change is answered from those old acks.
2. **A replaced owner's late record can come back.** If the next owner fails before storing its snapshot, a restore still reads the old area, late record included.

The first is about what a node may adopt. The second is about what the barrier must wait for. The design below answers each one. It also answers the three open points in S-CLUSTER-01's status line: how the control holder knows every node (section 4, the list of node records), what stops a change dropping out of history (only a change whose reply check passed can be adopted), and R-20 (this rule replaces it).

## 2. Does a move written but not yet replied to count as committed?

**No. Its outcome is unknown, and the client is told that.** Its fate is settled at the first of these:

- **Its reply check passes.** It is committed.
- **A later owner's restore carries it, and that owner's snapshot is stored and its reply check passes.** It is committed, though it was never replied to.
- **A later owner's snapshot is stored without it.** It never happened, and the client's retry is decided again under the rules of that moment.

The model reaches both unreplied ends (`a_written_unreplied_move_is_open_after_the_answer`, `a_written_unreplied_move_is_dropped`).

**If it commits, it counts from the moment it was written, not from the reply.** That is what the first promise judges. This is sound because no reply can have shown the actor moving on without it. Until its fate is settled, any reply that would come after it is held: the old owner's later replies need a check that covers the write, and the new owner serves only after its snapshot. So no reader can tell it apart from a move that committed when written and whose reply was lost, which the protocol has always allowed.

The two simpler answers are both wrong on this host:

- **"Committed when written."** A later snapshot can drop it.
- **"Committed when replied to."** A restore can carry a move with no reply, and later replies build on it.

The first promise therefore reads: **no move written after the answer under the old rules ever commits.** It is the same as the retired `barrier` model's BR-1 stated over `restore(a)`, and as the SPEC's reason line "must not land after a change that replaced its rules is answered" (S-LOG-01).

**One stricter reading is left for Sesh.** S-CLUSTER-01 says no such move "becomes visible after the answer". A move written before the answer, never replied to and carried by a snapshot after the answer does become visible after it. No reader can tell the difference, for the reason above, so the pick doesn't pay for it. If Sesh wants the strict form, it costs one rule: an ack also waits until a later snapshot has settled each of that node's fenced writes, which adds one read of the actor's epochs per fenced write, repeated until a later snapshot shows up. The model checks that form (`SETTLE_FENCED_WRITES`, section 7). The witness above is then never reached, and all the other properties still hold.

## 3. The candidates

"Today" is one read of the actor's owner record per reply check. A check covers every reply ready when its read is sent, so an actor makes at most one such read per round trip. "Extra" is on top of that. K is the app's actors. L is the actors a lost node still held, which is what it had loaded, since an idle actor hands off clean.

| | (a) acks, revocation by lease record | (a) acks, revocation by taking its actors: **the pick** | (b) revocation flag read by the reply check | (c) version check at the reply |
|---|---|---|---|---|
| Extra reads per reply check | 0 | **0** | 1: the node record. All of a node's replies may share it | 1: the pointer. All of an app's replies on a node may share it |
| Extra reads per activation | 1: the pointer | **1: the pointer** | 1: the pointer | 1: the pointer, or none, and its first check finds out |
| Per change, every node acks | 1 list of node records | **1 list of node records** | 1 list of node records | none, and no acks |
| Per change, a node is lost | 1 read and 1 conditional write of its record | **a list per 1,000 actors, K owner reads, K snapshot-name reads; for each of L: a claim (2 reads, 1 conditional write), a restore (a list and its files), 1 pointer read, 1 snapshot write, 1 check read** | 1 read and 1 conditional write of its record | none |
| No move commits under the old rules after the answer | **FAILS** | **kept** | **FAILS** | **FAILS** |
| Every read decided after the answer uses the new rules | FAILS with no clock; rests on clocks, as 4.5 does | **kept, no clock** | kept, no clock | kept, no clock |
| Every change is eventually answered | kept | **kept** | kept | kept, with nothing to wait for |
| Work in flight at a change | carries on | **carries on, and the ack waits** | carries on | every older move and read on the way is fenced and ends unknown |

A flag or version read can run beside the owner read, so it need not add a round trip, but a reply then waits for the slower of two reads. That has not been measured, and the 50 ms commit target has not been measured on this host either. These counts are read from the host's code and design, not measured on a bucket: as far as the notes on it say, the host has not run against one yet.

**Why (b) and (c) fail the first promise.** Their shortest runs are 10 and 7 steps at `small`. A node decides a move under the old rules and its write is delayed. The change commits, the pointer moves, and the node is flagged (or, under (c), not waited for). The control actor answers. The write then lands in the node's own area, which is still the newest with a snapshot, so the next restore carries it. The flag and the version check stop that node's reply, but the move still takes effect.

**Why dropping those writes on restore does not save them.** The new owner would drop every tail record under older rules. A move whose reply check passed before the change is one of those records, so a move already replied to is lost, which breaks "every answered write is in every later restore" (shortest run 7 steps at `small`, `DROP_OLD_RULES_TAIL`). The new owner can't tell the two apart because the reply check is a read and leaves no mark. A mark would take a write per reply, which (b) and (c) would add to the answer path just to reach what the pick has with none. That variant isn't modelled.

**Why (a) needed its meaning of "revocation" settled.** Counting a node lost from its lease record leaves its owner records in place. Its late write comes back through a restore with no clock involved (the first promise, 10 steps). Its replies are stopped only if clocks hold: the host stops a node whose lease has run out, but the reply check itself doesn't read the lease record, and with clocks free the model shows a stale read released (10 steps). Taking the actors away closes both, with no clock: the owner record no longer names the node, and a stored snapshot covers its area.

**Picked: (a) with revocation by takeover.** It is the only one that keeps all three promises, and the only one that adds nothing to the answer path. It pays only when a node is lost during a change, and those actors would be taken over soon anyway.

## 4. The design

The normal path has five steps, each named as in `src/model.rs`.

1. **Commit (`decide_change`, `store_receive`, `reply_check`).** The change is a move of the control actor. Nothing happens until its own reply check has passed. From then on it is in every later restore.
2. **Swap the pointer (`publish`).** The holder writes the app's pointer object with one conditional write. Nothing writes the pointer earlier (G-RELEASED). This is what stops a change dropping out of history after nodes acted on it.
3. **Adopt (`adopt`).** The holder tells each node by message, and sends again until that node has acked. A node reads the pointer and decides everything new under the change at once. Nothing stops, and nothing already decided is called back.
4. **Drain and ack (`ack`, G-DRAIN).** A node acks once nothing it decided under older rules is still on its way: every such write has landed, and every such reply, read or refusal has had its reply check. A write from an activation the node has since lost counts too, so a fenced upload is retried until it is stored.
5. **Answer (`answer`).** The holder lists the node records. When every node on the list has acked, it answers. It reads no actor. A new control holder asks every node again. A dead life can't answer, so it takes the path below, which only costs more.

If a node doesn't ack, because it is dead or stuck:

6. **Take its actors (`claim`, `recover`).** Each new owner holds the actor first, then reads the pointer (G-ADOPT), restores, and stores its snapshot. The claim needs no safety wait, since the fence is the reply check. It does have to get past the host's lease rule: wait for a dead node's lease to run out, and for a stuck node write its lease record so that the next renewal stops it.
7. **Count (`count_actor`, G-COUNT).** The holder reads each owner record. An actor counts once its owner has acked and that owner's snapshot is stored, or once it was handed off clean with nothing on the way. It answers when every actor is counted, and then needs no ack from the lost node.

**Why it keeps the promises.**

- **Moves.** After every ack, no node decides under the old rules, and nothing older can still land. After a count, a replaced node's late write lands in an area under a stored snapshot, where no restore looks. If that node claims the actor again, it reads the pointer first, and the pointer moved before the count began.
- **Reads.** A node that acked decides under the change. A node that did not ack can decide a read under old rules, but its reply check reads an owner record that no longer names it, so the read is never answered. A read can't join a check that has already passed (G-FREEZE).
- **Answered.** No step waits on a lost node. Its actors are taken over with nothing else asking, which the host has to do anyway. Everything the barrier needs from a live node is its own drain.

**How the holder knows every node.** It lists the node records, after the pointer has moved. A node that joins after the list reads the pointer on every claim, so it is safe without being counted. A restart is a new life: the host gives each boot its own identity, and the model treats each as its own node. The older life has not acked, so its actors go through steps 6 and 7.

**What the design leaves out on purpose.** There is no G-REVOKE, G-LATER, G-CATCHUP, or wait of twice the skew: those carried the read half when no fence stopped a read. Barrier needs no G-RECHECK of its own: the model allows a replaced holder to answer, and every property holds, because it can only repeat what a passed check already made final (the host's reply check covers it anyway). If reads ever skip the reply check to save the read, the read half rests on clocks again, and 4.5's read rules come back with it.

## 5. One node

On one node the barrier is a pointer swap with a drain:

1. Commit the change: one file write and one check read.
2. Swap: one conditional write of the pointer. The node's adopted change moves in the same step, so every handler started from now on runs under it.
3. Drain: wait until every handler, write and reply check under the older change has ended. Moves and reads carry on throughout, under the new rules.
4. Answer: one more check read, as any reply.

There is no list to read in normal running, no message and no scan, and no clock. If the process dies during a change, the restart is a new life. It reads the pointer before serving, and since the old life never acked, the answer waits until each actor the old life still names has been claimed and its snapshot stored: K owner reads, once, and only then. That keeps the promise against a write the dead process left in flight.

The model checks this at size `one` (one live node, its restart a second life). Every promise holds. Taking out the drain fails the first promise (9 steps), and letting the restart serve without reading the pointer fails the first two (14 steps), so the check isn't vacuous. Two witnesses are out of reach here by design, since there is no second node to be stale or to hold an open write. One guard does nothing on one node: moving the pointer before the change's reply check fails no promise, because there is no second writer whose snapshot could drop the change. It is still worth keeping, so the two forms stay one design.

## 6. What the runtime must add

The host's reply check, restore rule, snapshot before the first reply, frozen check batches and fenced read replies all stay as they are. It needs these additions:

1. **A pointer object per app.** One read after a claim and before the first handler, and one conditional write after the change's reply check passes, with a way for the actor machine to ask for both. Today the seam has neither.
2. **A way to know older work has ended.** For each handler: when its write is stored and when its reply check has passed or fenced it. A fenced activation's upload must carry on until it is stored, so the node knows it can't land later. A handler still running after a fence counts as not ended.
3. **Node records that keep every life.** A restart today overwrites its record, which would hide an older life that never acked. The list must show that life until it is dealt with. A clean stop hands off its actors and removes its own record.
4. **Take over every actor of a node, with nothing else asking.** The host's promised fact covers actors with pending work; the barrier needs all of them, idle ones included. It also needs a way to find them: listing the app's owner records works now, and an index per node can come later if it is ever needed.
5. **Revoke a stuck node.** A conditional write of its lease record, naming another life and an expired time, so that its next renewal stops it and other nodes may claim. This stops the whole node, for every app on it. As read in the host's code, today's renewal and claim already behave that way; this has not been run.
6. **Say a snapshot is stored.** One read of the name of an epoch's first file, or a message from the new owner.

The actor machine adds the rest: each move and read carries the change it was decided under, a node keeps one adopted change per app, and ack, count and answer run as kernel steps.

**Worth exporting.** When an answer is slow, an operator needs to see why: the time since the pointer swap, the nodes that have not acked, and the actors not yet counted. These leave through the kernel's one export path like its other signals, and nothing here depends on them.

## 7. What ran

Everything went through `../run.sh`, using `results.sh`. "ok" means the search finished with that property holding, and "no result" means it stopped, which is never a pass. A number after FAILS is the length of a shortest run. RESULTS.md has the runs. The pick reached every witness at every size except where its row names one: then the property that witness tests is not tested at that size. The machine was shared with other work, so the seconds are rough.

**The pick, by size.**

| Run | States | s | moves | replies | reads | answered | answer kept | reply kept | adopted kept | none open | Witnesses not reached |
|---|---|---|---|---|---|---|---|---|---|---|---|
| slice (default) | 7920390 | 81.3 | ok | ok | ok | ok | ok | ok | ok | - | none |
| small | 958636 | 7.5 | ok | ok | ok | ok | ok | ok | ok | - | none |
| small-m2 | 5033859 | 43.7 | ok | ok | ok | ok | ok | ok | ok | - | none |
| small-r2 | 1533053 | 10.6 | ok | ok | ok | ok | ok | ok | ok | - | none |
| small-slow | 1428270 | 8.1 | ok | ok | ok | ok | ok | ok | ok | - | none |
| small-spare | 13919703 | 232.5 | ok | ok | ok | ok | ok | ok | ok | - | none |
| small-g | 11769345 | 124.2 | ok | ok | ok | ok | ok | ok | ok | - | none |
| small-n3 | 19055044 | 163.7 | ok | ok | ok | ok | ok | ok | ok | - | none |
| slice-slow | 12022078 | 93.9 | ok | ok | ok | ok | ok | ok | ok | - | none |
| small-two | 27746259 | 245.3 | no result | no result | no result | no result | no result | no result | no result | - | none |
| small-two-nohandoff | 5352063 | 33.9 | ok | ok | ok | ok | ok | ok | ok | - | none |
| small-two-noread | 2091100 | 10.2 | ok | ok | ok | ok | ok | ok | ok | - | a_stale_read_is_decided_after_the_answer |

**One node.**

| Run | States | s | moves | replies | reads | answered | answer kept | reply kept | adopted kept | none open | Witnesses not reached |
|---|---|---|---|---|---|---|---|---|---|---|---|
| one | 10272 | 0.2 | ok | ok | ok | ok | ok | ok | ok | - | a_stale_read_is_decided_after_the_answer, a_written_unreplied_move_is_open_after_the_answer |
| one-m2 | 39570 | 0.3 | ok | ok | ok | ok | ok | ok | ok | - | a_stale_read_is_decided_after_the_answer, a_written_unreplied_move_is_open_after_the_answer |
| one-two | 157594 | 1.2 | ok | ok | ok | ok | ok | ok | ok | - | a_stale_read_is_decided_after_the_answer, a_written_unreplied_move_is_open_after_the_answer |
| one-plant-AckWithoutDrain | 13890 | 0.1 | FAILS (9) | FAILS (9) | ok | ok | ok | ok | ok | - | a_stale_read_is_decided_after_the_answer |
| one-plant-ServeWithoutReadingPointer | 12208 | 0.1 | FAILS (14) | FAILS (14) | FAILS (14) | ok | ok | ok | ok | - | none |
| one-plant-PublishBeforeCheck | 13030 | 0.1 | ok | ok | ok | ok | ok | ok | ok | - | a_stale_read_is_decided_after_the_answer, a_written_unreplied_move_is_open_after_the_answer |

**The candidates, at `small`.** `tail-on` is the variant where a new owner drops older-rules moves from the tail it restores. `candidate-settle` is the pick with the stricter ack of section 2.

| Run | States | s | moves | replies | reads | answered | answer kept | reply kept | adopted kept | none open | Witnesses not reached |
|---|---|---|---|---|---|---|---|---|---|---|---|
| candidate-AcksOrTakeover-tail-off | 958636 | 7.0 | ok | ok | ok | ok | ok | ok | ok | - | none |
| candidate-AcksOrTakeover-tail-on | 1055931 | 7.4 | ok | ok | ok | ok | ok | FAILS (7) | ok | - | none |
| candidate-AcksOrLeaseLapse-tail-off | 1356300 | 8.9 | FAILS (10) | FAILS (10) | FAILS (10) | ok | ok | ok | ok | - | none |
| candidate-AcksOrLeaseLapse-tail-on | 1494729 | 12.3 | ok | FAILS (10) | FAILS (10) | ok | ok | FAILS (7) | ok | - | none |
| candidate-AcksOrRevocationFlag-tail-off | 934414 | 8.2 | FAILS (10) | ok | ok | ok | ok | ok | ok | - | none |
| candidate-AcksOrRevocationFlag-tail-on | 1032943 | 10.7 | ok | ok | ok | ok | ok | FAILS (7) | ok | - | none |
| candidate-VersionAtReply-tail-off | 959303 | 7.7 | FAILS (7) | ok | ok | ok | ok | ok | ok | - | none |
| candidate-VersionAtReply-tail-on | 995198 | 6.7 | ok | ok | ok | ok | ok | FAILS (7) | ok | - | none |
| candidate-settle | 997470 | 9.2 | ok | ok | ok | ok | ok | ok | ok | ok | a_written_unreplied_move_is_open_after_the_answer |

The default size is `slice`: 2 nodes, the control actor c and one actor b, 1 change with 2 tries, 1 move, 1 read, 2 steals, 1 crash, 1 hand-off. `small` is the same with 1 steal; the candidates and plants run there. Other words change one thing: `m2` (2 moves), `r2` (2 reads), `slow` (a passed check's reply leaves in its own step), `g` (a third actor), `n3` (3 nodes), `two` (2 changes, 3 tries), `spare` (a restart as a new life), `one` (one node at a time). `small-two` stopped at its limit, so two changes are checked only with hand-offs cut (`two-nohandoff`) and, in addition, reads cut (`two-noread`).

**Each guard, with the plant that takes it out.** Each is a one-line switch in `src/model.rs`, and each was caught at `small`.

| Guard | What it says | Plant | Caught by, with the length of a shortest run |
|---|---|---|---|
| G-RELEASED, at Adopt and Recover | a node reads only the pointer | `AdoptStoredChange` | adopted kept (6) |
| G-RELEASED, at the swap | the pointer moves only after the change's reply check | `PublishBeforeCheck` | adopted kept (6) |
| G-DRAIN | an ack waits until older work has landed and had its check | `AckWithoutDrain` | moves (11), replies (11) |
| G-ADOPT | a new owner reads the pointer after it holds the actor, before serving | `ServeWithoutReadingPointer` | moves (15), replies (15), reads (15) |
| G-COUNT, the snapshot | an actor counts only once its owner's snapshot is stored | `CountWithoutSnapshot` | moves (12) |
| G-COUNT, the ack | an actor counts only through an owner that acked | `CountOwnerWithoutAck` | moves (9), replies (9), reads (9) |
| G-RECHECK | a reply check reads the owner record | `ReplyWithoutOwnerCheck` | replies (13), reads (13), answer kept (12), reply kept (6), adopted kept (7) |
| G-STORED | a reply check waits until the write is stored | `ReplyBeforeStored` | moves (13), answered (20), reply kept (2) |
| G-FREEZE | a read joins no check already passed | `ReadJoinsPassedCheck` | reads (16) |
| clean hand-off | a hand-off waits for the write on its way | `HandOffWithWriteOnTheWay` | moves (12) |
| pointer first | no count and no answer before the swap | `AnswerBeforePublish` | moves (15), replies (15), reads (15) |

The answer's own owner check was also planted out. Nothing failed, so that guard was removed and the model now allows more.

**L-7 here.** Every run of this model ends: no state can be reached from itself (`--check=cycles`, at `slice` with 7,920,390 states, `small-n3` with 19,055,044, `two-nohandoff` with 5,352,063, and `one` with 10,272). So at those sizes "eventually answered" is exact: every run that ends has answered the change its control log holds. It covers every way a live node can step. A node that never steps again is modelled as a crash, since the others can't tell the difference, and safety covers its coming back.

## 8. What this asks of the SPEC and the protocol

These are readings for the lead to take to Sesh. Nothing outside this folder was changed.

- **The seam's fact "a replaced holder's work never becomes visible".** True of its replies and sends, not of its stored writes. A write that lands after its node was replaced, while the next owner's snapshot is not yet stored, is in `restore(a)`, and if that owner dies a later restore carries it. RESULTS.md's run "Written, never replied, still open" shows such a write in the restore (step 10). The fact needs that exception, and so does its conformance scenario. The rebuilt proof's `g_restore_reads_current_holder` (`../../verus/kernel_on_host_proof.rs`) reads a restore as atomic with the claim, which gives more than this host does, so it should be checked against this case. One way to make the fact true as written is for a claim to name the last file it saw on the owner record, so a restore stops there; that costs one more list per claim (argued, not modelled).
- **S-CLUSTER-01, its reads.** "for reads only once its lease has also run out", the wait of twice the skew, and the lease rules behind them aren't needed on this host, as long as every read's reply passes the reply check.
- **S-CLUSTER-01, "becomes visible after the answer".** See section 2. The model and the pick read it as "written after the answer". The strict form is available and checked.
- **S-LOG-01, "a record a new holder finds but that was never confirmed is staged again only if...".** A new holder on this host restores files, stages nothing again, and can't tell a confirmed record from an unconfirmed one. Dropping or re-deciding such records loses replied moves (section 3). Its reason line, "must not land after", is what the design keeps.
- **Section 0, "a move not yet sent when it adopts ... which it decides again".** A handler that has returned has committed locally and can't be called back here. It drains under its old rules before the ack, and the promise holds. The same goes for 4.5's Adopt, which removes unsent parts.
- **S-EVOLVE-03, "reads the pointer from the control actor's log holder".** The design reads a pointer object instead, so a new activation doesn't wait on the control actor, and the control actor's own new holder has nothing to wait for. The model only needs a read that returns released changes, so asking the holder would keep the same promises, at the cost of a message and a wait while the holder moves.
- **R-5, "until its position is filled or its epoch is lost".** Losing the epoch can't end the retries here, because a write in an area with no later snapshot can still be restored. A fenced upload carries on until it is stored (G-DRAIN).
- **Protocol.** R-20's candidate rule isn't needed. G-RECHECK in Barrier isn't needed for the promises. Section 4.5's per-actor scan runs only when a node is missing. BR-1 and BR-2 stand, stated over `restore(a)`; BR-1's refusal clause is read as "passes its check after the answer".

## 9. What this does not cover

- **Sizes.** No result goes past the sizes in section 7. Only a Verus proof would, and none is written for this design.
- **Forgetting a node.** A crashed life's record stays, so each later change scans K owner records until something removes it. Removing it is not safe as it stands: a stalled life could land a claim after being forgotten, and no later barrier would wait for it. One way to fix this is for a node to read its own record after every claim, along with the pointer (argued, not modelled). The model never forgets a node. Clean stops don't have this problem.
- **Not modelled.** Messages between actors and their G-CP, claims and grants, timers, later snapshots inside an epoch, compaction, deleting old areas, and two apps sharing a node. A fire or a message decided on a node is a move decided under its adopted change, and its sends are held behind the reply check, so these should follow (argued).
- **The bucket.** The model assumes conditional writes work, a read after a write sees it, and a listing shows every file stored before it began. None of that has been tried on an object store's bucket.
- **Time.** The model has no clocks, so it can't say how long an answer takes. With a node lost, that is the wait for its lease plus the takeover of what it held. Unmeasured.
- **Candidates' failures are clock-free.** (a) by lease record fails the read promise only without clocks; under the skew bound it would hold as 4.5 argues. Its failure on the first promise needs no clock.

## How to run

```sh
../run.sh barrier-on-host check --size=slice
../run.sh barrier-on-host check --size=small --set DESIGN=VersionAtReply
../run.sh barrier-on-host check --size=small --set PLANT=AckWithoutDrain
../run.sh barrier-on-host check --size=small --check=cycles
../run.sh barrier-on-host check --size=small --show=a_written_unreplied_move_is_open_after_the_answer
./results.sh pick | candidates | plants | one | sizes | sizes-big
```

A stopped search prints "no result", and its line in `runs.log` says so. A stopped search is never a pass.
