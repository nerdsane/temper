# Kernel model: the protocol

30 October 2026; updated 1 November 2026 with the changes that the small models and the any-size Verus proof showed were needed (section 9). This is the language-neutral protocol the full kernel model (C-11, S-CLUSTER-05) is written from. It is drawn from SPEC 0.2 as the 30 October draft rewrite states it (actor-spec/applied/SPEC.md), with Sesh's rulings of 30 October (prep/ANSWERS.md:475 to :494). Where this file and SPEC differ, SPEC wins. Report the difference; do not model around it.

The D64 trial modelled one log with one fenced holder (d64-trial/protocol.md). That log is now one actor's log. Its state, steps, checks and properties carry over, indexed by actor. This file adds what the rulings and C-11 add: entity groups, messages between actors, unique keys through a registry actor, grant-use claims, the control actor and its barrier, outside calls, compaction, timers on unloaded actors and messages between apps.

The model will be shared outside v2. Every place where v2 chose one design and a reasonable other design exists is a named choice (section 2.2). Each carries the ID of its row in v2's list of differences, as `DIFF-NN`, or says that it needs a new row there. v2's value is first and is the default. Setting a choice to its second value switches that part of the model to the other design, and names the property that then changes. Section 9 lists what changed after review.

## 1. The design in one paragraph

An app's records are served by actors. An actor is one record, or one entity group: a parent and the children it owns. The kernel also runs one control actor per app, which commits deploys, revocations and grants, and one registry actor per unique key of a record type, which holds that key's values. Each actor has one ordered log, one fenced holder at a time and its own epoch, exactly as the D64 trial's one log. A move is one record in its actor's log, checked against that actor's state at the position it fills, so a move on a group changes several records at once, a spawned child included. A move reaches another actor only by a message stored in its commit. The sender's holder delivers it after the commit is confirmed, at least once and in the sender's log order. The receiver decides it once, as a move of its own, and the outcome goes back to the sender's log. A move that gives a record a unique-key value first claims the value from its registry actor, and a claim whose create never commits is released only after the create's own actor has ruled it out in its log. Every move records the position of the control actor's log it ran under. A change in the control log is answered only once, for every actor, its current holder has adopted it or has been fenced off, and every node that has not adopted it is past its lease and has had that lease revoked. An outside call leaves only after the commit that asks for it is confirmed, from the holder that journaled the attempt's start, with the key stored in that commit, one attempt at a time per record, and every attempt is journaled.

Safety rests on the same three things as in D64: the store's two checks (current epoch, next position), each holder's check against its view, and a takeover moving the epoch on. Three properties also rest on clocks staying within the stated skew, and say so: a fire never more than the skew early in true time (S-5(b)), the barrier's read half (BR-2) and a message applying at most once after its receiver's dedup window can expire (M-1 with a finite window). No safety-core property rests on any clock.

## 2. Constants

### 2.1 Protocol constants and check bounds

Protocol constants are part of the protocol. A proof for any size covers every value of them. Check bounds limit only the bounded checks, and each "checked to" label names them. In the full model the constants come from the code's limit definitions (C-04).

| Name | Meaning | Proof covers | Size S1 | Size S2 |
|---|---|---|---|---|
| NODES | the node ids | any finite set | {n1, n2} | {n1, n2, n3} |
| GROUPS | record actors. Each is a parent record of type T with the children it owns. T has one unique key. | fixed: the app of 3.1 | g = {P, child C}, b = {B} | same |
| VALUES | values of T's unique key, all held by its one registry actor reg | any finite set | {u} | {u} |
| GRANT_USES | uses of a one-time grant, held by the control actor c | any natural | 0 | 1 |
| OTHER_APP | an actor of a second app of the same tenant, for messages between apps | fixed: none or one actor | none | one actor o |
| KEYS | client idempotency keys | any finite set | {k1, k2} | {k1, k2} |
| WHO | principals | any finite set | {p1} | {p1, p2} |
| DUES | due times an arming may name | any naturals | {1} | {1, 2} |
| CANCELS | arming ids a Cancel may name | every (actor, position) | {(g, 1), (b, 1)} | {(g, 1), (g, 2), (b, 1)} |
| CHANGES | authority changes (deploys or revocations) the control actor may commit | any natural | 1 | 2 |
| DESTS | outside destinations, each with its declarations | any finite set | {d: honours keys} | {d: honours keys, has a status query; d1: at most once} |
| SKEW | largest offset of any node's clock from true time | any natural | 1 | 1 |
| LEASE | length of a node lease on the node's own clock | any natural | 1 | 2 |
| WINDOW | the dedup window (30 days in SPEC) | any natural, or none | none: keys never expire | 6 |
| MSG_BOUND | how long after its commit a message may be delivered | any natural with 2 * SKEW < MSG_BOUND and MSG_BOUND + 2 * SKEW < WINDOW | none | 3 |
| CALL_TRIES | most attempts of one outside call | any natural ≥ 1 | 2 | 3 |
| MAX_BATCH | most actors' records in one append | any natural ≥ 1 | 1 | 2 |
| MAX_REQS | first Request steps of each (actor, key, op, who) (check bound); a repeat of a counted request counts nothing | no bound | 4 | 6 |
| MAX_CRASHES | Crash steps (check bound) | no bound | 1 | 2 |
| MAX_STEALS | takeovers or elections while the current holder is up, that is, stalls past a lease (check bound) | no bound | 1 | 2 |
| MAX_DROPS | dropped messages plus lost replies (check bound) | no bound | 1 | 2 |
| MAX_SKEWS | Skew steps (check bound) | no bound | 1 | 1 |
| MAX_TIME | last true time at which a request or a fault may happen (check bound) | no bound | 3 | 6 |

Two constants act only under a second value: FIRE_RETRIES (FIRE_FAILS) and POLL (CHANGE_TAKES_EFFECT), each 1 in both sizes.

A proof covers any NODES, VALUES, GRANT_USES, KEYS, WHO, DUES, CHANGES and DESTS, every time, epoch and log length, and every value of the other protocol constants, for this fixed app of g, b, reg and c, and o where it is present.

A writer may shrink a size for speed, or check one slice of the steps at a time (section 4.10), but must then label the result with what was actually run. In a check, Requests and faults happen only while `now <= MAX_TIME`, and Tick runs on to MAX_TIME + max(LEASE, MSG_BOUND) + 4 * SKEW, and further, when MSG_BOUND is not none, while some message pending in a confirmed commit has `now < m.at + MSG_BOUND + 3 * SKEW`. The first bound is the longest clock wait after the last fault: a lease or a message time read on a clock SKEW ahead, waited out by Barrier or EndUnknown on a clock SKEW behind, plus the 2 * SKEW they add. The second is for a message committed after MAX_TIME. recoverTail (4.9) stages a found `Send` with its own clock, and Recover is not a fault, so it may run after MAX_TIME. EndUnknown then waits until `m.at + MSG_BOUND + 2 * SKEW` on a clock SKEW behind. So in a liveness check the bounds limit faults and requests, never progress: Acquire after a crash, Tick, and every kernel step that ends pending work are never blocked. The epoch count of each actor is at most 1 + MAX_CRASHES + MAX_STEALS plus the seals and elections of section 4.9, so it needs no constant.

### 2.2 Named design choices

Each choice is a constant with two values. The first is v2's and the default. "Acts in" names the step or check it changes. "If switched" names the property that changes. A switched model checks the other design's own promise in place of v2's, as stated. In the model's code each constant carries only its name, its two values and its `DIFF-NN` in a comment. Section 3.10 lists the state and records that second values add.

| Constant | Values (v2 first) | Acts in | If switched |
|---|---|---|---|
| CONFIRM (DIFF-01) | `FastCopyOffNode` \| `RegionalObjectStoreUpload` | StoreReceive is the confirming copy. Under v2 it is a fast single-zone store or copies on other nodes, and Ship (4.7) later copies a prefix to the regional store. Under the second value the confirming copy is the regional store itself, and Ship copies nothing new. | No safety property changes. SC-6's "the off-path copy is a prefix of the log" holds trivially. What changes is latency, which is B-03 and outside the model. |
| FENCE (DIFF-03) | `AtAppend` \| `RecheckOwnerBeforeReply` | G-EPOCH in StoreReceive. Under the second value the store keeps one area per (actor, epoch) and accepts any epoch's append into its own area; a holder answers, replies or sends anything for a record only after a separate Recheck step, made after the record is stored, finds its own epoch still current (G-RECHECK), and the barrier answers a change only after the same re-read of c's epoch record; and an actor's history is the restore function `restore(a)` of section 4.9. Needs NEW_OWNER_SNAPSHOT = `BeforeFirstReply`. | Every property of section 5 that names `store.log[a]` is stated over `restore(a)`. SC-2 and SC-5(a) are replaced by the other design's promise: every answered record is in every later restore, and no restore that follows a later owner's first `Snap` holds a record the replaced owner wrote after that `Snap`. A later owner's `Snap` can drop a stored record that was never answered; that breaks v2's SC-5(a), not the replacement. A replaced owner's late record is restored when the owner after it fails before storing its `Snap`; that breaks v2's SC-2 and BR-1, not the replacement. BR-1 also fails through a change of c that a later `Snap` drops after nodes adopted, acked and counted it (4.9). |
| BATCH (DIFF-04) | `ManyActorsPerWrite` \| `OneActorPerWrite` | Flush (4.1). Under v2 one append may carry parts for up to MAX_BATCH actors one node holds, each checked at the next position of its own actor, and the store accepts or refuses the whole append. Under the second value each append carries one part. | No safety property changes. S-6 (each append lands whole or not at all) becomes trivial. Liveness L-2 then needs no other actor's part to pass. |
| NEW_OWNER_SNAPSHOT (DIFF-05) | `OffAnswerPath` \| `BeforeFirstReply` | Recover and Snapshot. Under v2 a snapshot is a cache step that any holder may take at any time. Under the second value Recover stages a `Snap` record as the first record of its epoch, before anything else, and leaves the node Recovering until it is confirmed. | No v2 property changes: S-4 holds either way. Under the second value the model also checks that every epoch's first record is its `Snap`, which FENCE's second value needs. |
| COMPACTION (DIFF-06) | `BehindSnapshotAndCopy` \| `Never` | Compact (4.7) and G-SNAPCOVER. Under the second value there is no Compact step. | SC-6 holds trivially. Nothing else changes. |
| CLIENT_RETRY (DIFF-08) | `KeyedRepeatGetsFirstReceipt` \| `UnkeyedErrorMayHaveApplied` | Request, G-DEDUP and G-FP for client moves. Under the second value a client move carries a ghost send id instead of a key, the holder does not dedupe it, and Request either sends a fresh send id or repeats one that no node has taken yet (3.10). | S-2 (first receipt) and SC-3 for client keys are dropped. The other design's promise is checked instead: each send is applied at most once. |
| TIMER_FIRE (DIFF-09) | `AtMostOncePerArming` \| `AtLeastOnce` | No step. Under both values a `Fire` consumes its arming in its own commit; only the claim changes. | SC-4 is not claimed. The other design's promise is checked instead: every live arming fires at least once (liveness), and never before its time on the holder's clock (S-5(a)). In this model a fire makes no outside call, so a fire whose holder crashed before its commit leaves no trace, and a repeated fire cannot show. |
| FIRE_FAILS (DIFF-10) | `JournaledToDeclaredPath` \| `RetriedThenDeleted` | StartFire. Under v2 a fire whose action is refused still commits, with outcome `refused`, and consumes its arming. Under the second value a refused fire applies nothing: it commits `FireRetry(j)`, which takes one retry from the arming and moves its due time later by one backoff, and when the arming has no retry left it commits `DropArming(j)` (3.10). A crash before either commit uses up no retry. | L-3 gains a third ending, `DropArming`. The other design's promise is checked in place of "a refused fire ends in a journaled outcome": each arming has at most FIRE_RETRIES `FireRetry` records, then at most one `DropArming`. |
| WAKE_INDEX (DIFF-11) | `NextDueInCommit` \| `SeparateWakeObject` | Unload and Load. Under v2 a holder takes each unloaded actor's next due time from the newest commit of that actor. Under the second value a commit that moves its actor's earliest due time earlier also writes a wake object for that time, as a second store write sent with the append, and the commit's receipt waits for both; a Scan step loads an actor only when its wake object is at or before the node's clock (3.10). | L-3 is unchanged. The model also checks the other design's own rule: for every live arming of an actor, the actor's wake object names a time no later than the arming's due time, or an up node still has that wake write pending. The check is expected to find a crash between the two writes. |
| MSG_SEND (DIFF-12) | `KernelRedeliversFromCommit` \| `AtMostOnce` | Deliver (4.3). Under the second value the kernel sends each message once, right after its commit is confirmed, and Deliver does not run. Resends are app moves: a `Send` also arms a resend arming whose fire sends the message once more while it is pending, and arms again. The receiver's kernel dedup of messages is off, and the receiver's app keeps the ids of the messages it applied (3.10). | The other design's promise is checked: the kernel sends each message at most once. L-4 is checked over the app's resends. M-1 counts `Apply` records only, since the app remembers only what it applied. M-2 is dropped: Deliver does not run, so G-ORDER keeps nothing in order. DEDUP_MEMORY's, REJECTION's and MSG_REFUSAL's second values then act on those resends. A message the kernel makes itself, a `Close`'s `GiveUp`, has no app resend. It is sent once, at its confirm, so one lost copy leaves it pending for good, and the check is expected to fail L-4 and L-9. |
| MSG_ORDER (DIFF-13) | `SenderLogOrder` \| `Unordered` | G-ORDER in Deliver. Under the second value a holder may deliver any pending message. | M-2 is dropped. |
| DEDUP_MEMORY (DIFF-14) | `WindowWithResendBound` \| `KeptForever` | WINDOW, MSG_BOUND and G-STALE. Under the second value WINDOW and MSG_BOUND are none, so keys never expire and a message is resent until answered. | M-1 holds with no clock assumption. L-4 loses its `unknown` ending, and the other design's promise is checked instead: a message applies at most once, whatever the delay of any copy. |
| REJECTION (DIFF-15) | `AlwaysJournaled` \| `DroppedIfUndeclared` | ReceiveReply. Under the second value a `refused` reply to a message whose action declares no rejection path commits `Outcome(m, ended)`, which ends m with no result and applies no path (3.10). | L-4 is replaced by: every message ends in an outcome, `ended` included. The other design's promise is checked as well: a declared rejection path is applied. |
| UNIQUE_KEY (DIFF-17) | `KernelRegistryActor` \| `NotEnforced` | Request for a move that gives a value, Close, and all of 4.4 for reg. Under the second value no claim is made for a value, and `Close` carries no `GiveUp`. | U-1, U-3, U-4, S-2(d), S-2(f), L-8 and L-9 are dropped for values, and nothing is checked for unique keys. Grant uses keep their claims and their checks. |
| OUTSIDE_CALL (DIFF-19) | `KernelAfterConfirm` \| `FromHandlerCode` | 4.6. Under the second value the node that runs Request on a `Call` op sends the call to its destination during the check, before the append, with a key derived from the client key, and journals no attempt: Begin, SendCall, EndCall and Query do not run (3.10). | E-1, E-3, E-4, E-5, E-6 and L-5 are dropped. The other design's promise is checked instead: each committed `Call` move's call reached its destination, always under the one key derived from its client key. The model has no resend in app code, so this check is expected to fail after one dropped `CallReq`, and to hold with none. |
| CALL_UNKNOWN (DIFF-20) | `StaysUnknown` \| `FailureAtTimeout` | EndCall, Query and G-QUERY. Under the second value no destination is at most once, G-QUERY and Query are off, an unknown or transient End leads to another Begin until CALL_TRIES, then the call ends `failed` and takes its failure path, and an answer that arrives later is journaled as an ordinary `LateAnswer(q)` move (3.10). | E-4 and E-6 are dropped, and E-5's and L-5's endings change to `answered` or `failed`. The other design's promise is checked instead: every attempt carries the call's one stored key, and a call is resent until it is answered or fails. |
| CHANGE_TAKES_EFFECT (DIFF-25) | `BarrierBeforeAnswer` \| `WithinPollPeriod` | G-BARRIER in Barrier, and G-CP (stage, Serving, Receive, valid), G-ADOPT and G-CATCHUP. Under the second value a change is answered once it is confirmed; those three checks are off; Adopt is replaced by Poll, and every up node polls at least once every POLL on its own clock, which is a timing assumption (3.10); and a node stops serving only by G-LEASE. | BR-1, BR-2, M-5 and the last two clauses of S-4 are replaced by the other design's promise: each move runs under one version, and no move whose position is filled later than POLL + 2 * SKEW after the change's confirm runs under the replaced rules. That promise rests on clocks, and the check is expected to find a stalled holder's delayed append after it. S-4's last two clauses rest on G-CP and G-ADOPT, which are off: a node can become Holder before it has polled a change already confirmed. |
| TAKEOVER (DIFF-28) | `WhenOwnerLost` \| `WhenNextNeeded` | The fairness of Acquire (A-2). Under the second value Acquire of an actor is fair only while a request for it is retried, a `Msg`, `ClaimReq` or `Check` to it is in the wire, or, under WAKE_INDEX = `SeparateWakeObject`, its wake object is at or before some up node's clock. | L-1 is replaced by: a request, a message or a due wake object for the actor leads to its being served again. With WAKE_INDEX = `NextDueInCommit`, or MSG_SEND, OUTSIDE_CALL or UNIQUE_KEY at v2's value, or GRANT_USES ≥ 1, the check is expected to fail L-3, L-4, L-5, L-6 or L-9: pending work that nothing outside the actor asks for is never resumed. A claim waiting at a holder actor is resumed only by that actor's own AskCheck, so once its `ClaimReq` is gone nothing asks for the holder actor. With CHANGE_TAKES_EFFECT at v2's value it is also expected to fail L-7: an idle actor whose owner is lost before it acks a change is never taken over, so its epoch is never acked or sealed and the change is never answered. |
| MSG_REFUSAL (needs a new row in the differences list) | `RefusalCommitted` \| `AppliedIdsOnly` | Receive's last branch. Under the second value a refusal commits nothing and is answered from the receiver's memory (3.10). | No v2 property is dropped. M-3's refused half is read as 'no `Apply(m)` in the receiver's log', since this design commits no `Reject`. The check is expected to find a late copy of a refused message applied after its sender journaled `refused`, which breaks M-3, and, when a later message to the same receiver was decided first, M-2. |
| TIMER_ORDER (needs a new row in the differences list) | `AnyDueOrder` \| `DeadlineOrder` | StartFire. Under the second value the fired arming j must have the earliest due time among its actor's due live armings. | No v2 property changes. The other design's promise is checked: one actor's fires commit in deadline order. |

No row needs a separate mechanism so large that it cannot be switched. FENCE's second value is the largest: it changes what an actor's history is (section 4.9), and it must be switched together with NEW_OWNER_SNAPSHOT's second value. Pairing FENCE's first value with CONFIRM's second gives a design neither side uses. That pairing is runnable, but SPEC rules it out for v2, since SPEC keeps regional object-store writes off the answer path. A way inside v2's own design that Sesh has yet to confirm is a row of section 8, not a constant here.

One more choice has no v2 default yet, because the log experiment picks it:

| Constant | Values | Acts in | What it changes |
|---|---|---|---|
| LOG_DESIGN | `PerNodeLogSealed` \| `ZoneFollowers` \| `Raft` | Acquire or AcquireAll (fence scope), Recover (an unconfirmed tail) and, for `PerNodeLogSealed`, the streams, section 4.9 | Only the visible behaviours section 4.9 states. Every property holds for every value. A check runs with one value and names it. |

### 2.3 What each size reaches

- **S1.** Two nodes, so one stall past a lease and one crash are enough for two nodes to believe they hold one actor. A spawn changes P and C in one commit. Two creates, on P and on B, race for the one value u, so one gets a typed conflict, and a claim granted to a holder that then crashes is released through the check and abandonment path. B sends two messages to C's actor g and one to itself, so order, redelivery after a lost reply and an intent to its own actor show. One change shows the barrier with a stalled holder and with an expired lease. One outside call with one retry and one unknown. A timer fires on an unloaded actor. Compaction runs behind a snapshot and a copy. S1 does not reach batches, key expiry, grant uses, messages between apps, at-most-once destinations, status queries, or two calls on one record, which needs three keys on one actor.
- **S2.** Three nodes, so a takeover can race a second takeover and a seal can fence actors the taker did not ask for. Batches of two actors' records. Key expiry and stale message copies, with WINDOW 6 and MSG_BOUND 3. One grant use claimed by moves on two actors. A message to an actor of a second app, across a deploy of that app. An at-most-once destination and a status query. Two changes, so a node can adopt the first and not the second.

The whole model at S1 and at S2 is for the inductive check and for random simulation only. Exhaustive and bounded checks run one slice at a time, at the slice's own size (4.10). An S2 slice keeps the S2 constants its actors use, and every S2 result names its slice.

## 3. State

### 3.1 The app

The app is deliberately tiny. It is the smallest app that gives every property something to break.

- Record type T has one declared unique key. P and B are records of type T. P owns child records of type T2, and S1 and S2 have one: C. So the record actors are g (P with C) and b (B). A child's id includes its parent's, so a request reaches g from C's id alone. B has one field, `bounced`, false at first.
- The registry actor reg holds every value of T's key; the model has one value, u. With GRANT_USES ≥ 1 the control actor c also holds the uses of one one-time grant.
- In S2, o is an actor of a second app of the same tenant. It holds one record O, open from the start, whose one action `Ping` has the rule true. That app's control log is reduced to one number, `store.ver2`, which a DeployOther step raises. Its served schema accepts `Ping` at version 0 and not from version 1 on: `accepts(w, Ping)` holds only for w = 0, so a DeployOther can make a pending `Ping` refusable at delivery. Records at o carry `cp := store.ver2`, read in the step that stages them, and G-CP and G-ADOPT at o compare with `store.ver2` in place of `adopted[n]`. Ack and the barrier ignore o. The other app's own barrier is this protocol again, so the model does not repeat it.

Each client operation goes to one actor, `actorOf(op)`: g for an operation on P or C, b for one on B, c for `Change`, and the arming's actor for `Cancel(i)`. Request delivers the operation to that actor. An operation is one of:

- `Create(x, u?)`: the initial action of record x in {P, B}, giving it value u or no value. Rule: x is absent; a create onto an existing x is a typed conflict (4.1). If it gives u, it needs a claim on u (4.4).
- `Spawn(T)`: on P, with T in DUES. Creates C and arms C's timer due at T, both in the same commit. Rule: P is open and C is absent; a spawn onto an existing C is a typed conflict.
- `Arm(x, T)`: arms a timer on x due at T. Rule: x is open. The arming's id is (actor, position).
- `Cancel(i)`: cancels arming i, with i in CANCELS. Rule: i is live.
- `Close(x)`: closes x and gives up its value. Rule: x is open. If x held u, the commit carries a `GiveUp(x, u)` message to reg, which declares no rejection path.
- `Send(y, op2)`: on B, a message to the actor of y, asking for `op2` there. In S1 it is `Send(C, Arm(C, T))`, which the receiver may refuse while C is absent, or `Send(B, Arm(B, T))`, an intent from b to b itself, which takes 4.3's steps with sender and receiver one actor. `Send(C, Arm(C, T))` declares the rejection path `Bounced`, which sets B's field `bounced := true` in the `Outcome` record. In S2 y may also be O: `Send(O, Ping)`, which declares no rejection path.
- `Call(x, dest)`: an outside call about x to dest. Rule: x is open. Its key is a digest of the move's actor, the move's key, the move's position in that actor's log and the step, stored in the commit (3.2).
- `Spend(x, s)`: spends use s of the grant, which needs a claim on s from c (4.4). Rule: x is open. Only with GRANT_USES ≥ 1.
- `Change`: on c only. Commits the next authority change. A change stands for a deploy or a revocation alike: after change v, the action `Send(B, op2)`, b's intent to itself, is not allowed under version v or later. So a move decided under an older version is visible as such, and a `Send` to another actor can still commit under a later version, which gives Receive's G-CP a message to check.

A fire runs `Touch(x)` on the arming's target, whose rule is that x is open. So a fire can be refused (FIRE_FAILS).

A replace (a Cancel and an Arm in one move), deletes, updates and reads beyond receipts add no new case to the protocol, so the app leaves them out.

### 3.2 Records, and what a log prefix means

A record is one commit of one actor (S-COMMIT-01). Its fields:

- `epoch`: the epoch of the node that sent it.
- `key`: for a client move, a key from KEYS. For a kernel move, a fixed digest of its cause that no caller can send (S-COMMIT-03): `fk(a, i)` for a fire of arming i; `digest(m)` for the decision of message m and `digest(m, outcome)` for its outcome; the claim id `ck` for a claim, and `digest(ck)`, `digest(ck, bind)` and `digest(ck, release)` for its abandonment, binding and release; `digest(q, j, begin)`, `digest(q, j, end)`, `digest(q, settle)` and `digest(q, unsettled)` for the steps of call q; and `digest(a, e, snap)` for the `Snap` of epoch e. Section 3.10 gives the keys of the records that second values add.
- `fp`: the fingerprint (op, who) for a client move, and none otherwise.
- `op`: the operation, or one of the kernel records: `Fire(i, outcome)`, `Apply(m)`, `Reject(m)`, `Outcome(m, res)`, `Abandon(ck)`, `Begin(q, j)`, `End(q, j, res)`, `Settle(q)`, `Unsettled(q)`, `Snap`, and at reg or c `Claim(ck, a, s)`, `Bind(ck)`, `Release(ck)`, where s is the slot claimed: a value at reg, a use at c.
- `at`: the holder's clock when it checked the move, the move's "now".
- `cp`: the position of the control actor's log the move ran under, that is, the number of changes its node had adopted (S-VERIFY-02). At o it is `store.ver2`.
- `next`: the actor's next due time after this move. It is a function of the state after the move, stored so that an unloaded holder can read it.
- `by`: the node that sent it. Ghost, for the properties only.
- `leased`: whether `clock(by)` was before the lease `by` knew of when it staged the record. Ghost, for LS-1.

A message m stored in a commit has an id (a digest of the sending actor, the commit's key, the commit's position in that actor's log and the step), a receiver, an operation, its declared rejection path or none, and the sender commit's `cp` and `at`. An outside call's key is a digest of the same four things (3.1), and that key is also the call's id q, which `calls` and the keys of its steps use. The holder makes each when it stages the commit, and stores it there. So two actors' messages or calls never share an id or a key, and a key that commits again after its window gives new ones. Every copy and resend of a commit, and its restage by recoverTail, fills the same position (G-POS), so it keeps its ids (section 8, row R-13). A client move that holds a claim ck, a `Create` that gives a value or a `Spend`, *carries* ck. Kernel records name ck but never carry it. A claim id names the holder actor and the slot it claims (4.1), so the claim "on u" or "on s" that `allowed` asks for is one whose id names that slot.

A log prefix L of actor a gives a state, fold(L):

```
fold(L):
  rec      := every record of the actor absent          -- absent | open(value or none) | closed
  bounced  := false                                       -- B's field
  live     := empty map from arming id to (due time, target)
  seen     := empty map from key to (position, fp, at, decision)   -- the dedup index
  out      := empty map from message id to (message, position of its commit, pending | applied | refused | unknown)
  calls    := empty map from call id to (dest, key, record, tries, idle | started(j) | answered | failed | unknown, last end)
  carried  := empty set of claim ids                      -- claims carried by records of this actor
  abandoned:= empty set of claim ids
  snapped  := empty set of epochs                         -- epochs whose Snap is in L
  cp       := 0
  hold     := every slot free                             -- reg and c only: slot -> free | claimed(ck, a) | bound(ck, a)
  ver      := 0                                           -- c only: the number of changes
  changes  := empty map from change number to (position, key, fp)   -- c only: where each change's record is
  for each position i, record r in L, in order:
    if r.key not in seen or seen[r.key].at + WINDOW <= r.at: seen[r.key] := (i, r.fp, r.at, decision(r))
    cp := r.cp
    if r carries a claim ck: add ck to carried
    apply r.op:
      Create(x, u?)   -> rec[x] := open(u?)
      Spawn(T)        -> rec[C] := open(none);  live[(a, i)] := (T, C)
      Arm(x, T)       -> live[(a, i)] := (T, x)
      Cancel(j)       -> remove j from live
      Close(x)        -> rec[x] := closed;  if it held u: out[m] := (GiveUp(x, u) to reg, i, pending)
      Send(y, op2)    -> out[m] := (op2 to y's actor, i, pending)
      Call(x, d)      -> q := digest(a, r.key, i, step);  calls[q] := (d, q, x, 0, idle, none)
      Spend(x, s)     -> nothing more: the claim it carries is its charge
      Change          -> ver := ver + 1;  changes[ver] := (i, r.key, r.fp)
      Fire(j, outc)   -> remove j from live;  if outc = applied: the target's Touch applies, which changes nothing else
      Apply(m)        -> apply m's operation here, as above
      Reject(m)       -> nothing                     -- the decision is kept, through seen
      Outcome(m, res) -> out[m].state := res;  if res = refused and m declares a rejection path: apply it here
                                                        -- Bounced: bounced := true
      Abandon(ck)     -> add ck to abandoned
      Begin(q, j)     -> calls[q].state := started(j);  calls[q].tries := j
      End(q, j, res)  -> calls[q].last := res;  calls[q].state :=
                           answered, if res is an answer (a typed permanent failure included)
                           failed,   if res is transient and q's dest is at most once
                           unknown,  if res is unknown and q's dest is at most once,
                                     or if res is transient and j = CALL_TRIES,
                                     or if res is unknown, j = CALL_TRIES and q's dest has no status query
                           idle,     otherwise          -- a retry is allowed, or the last attempt's status query
      Settle(q)       -> calls[q].state := answered
      Unsettled(q)    -> calls[q].state := unknown
      Claim(ck, a2, s)-> hold[s] := claimed(ck, a2)
      Bind(ck)        -> hold[s] := bound(ck, a2), for the slot s that is claimed(ck, a2)
      Release(ck)     -> hold[s] := free, for the slot s that is claimed(ck, _)
      Apply(GiveUp(x, u)) -> hold[u] := free, if hold[u] names x's actor
      Snap            -> add r.epoch to snapped
```

`decision(r)` is what the record settled, kept in its index entry so that a node whose view starts at a snapshot past position i can still answer from the index: `applied` for an `Apply`, `refused` for a `Reject`, and none for every other record (section 8, row R-12).

For a node's view (3.4), fold starts from the view's snapshot state instead of the empty state, and numbers the view's records from the snapshot's position.

The rules, and the check of a record against the state at the position it fills:

```
allowed(S, op, v):            -- the app's rule, under authority version v
  Create(x, u?)  -> S.rec[x] = absent  and (no value, or the record carries a claim ck on u with ck not in S.abandoned)
  Spawn(T)       -> S.rec[P] is open and S.rec[C] = absent
  Arm(x, T)      -> S.rec[x] is open
  Cancel(j)      -> j in S.live
  Close(x)       -> S.rec[x] is open
  Send(y, op2)   -> y is not B, or v < 1                    -- change 1 removes only b's intent to itself
  Call(x, d)     -> S.rec[x] is open
  Spend(x, s)    -> S.rec[x] is open and the record carries a granted claim ck on s with ck not in S.abandoned
  Change         -> S.ver < CHANGES
  Touch(x)       -> S.rec[x] is open
  Ping           -> true                                   -- at o
  GiveUp(x, u)   -> true                                   -- at reg: the fold frees only a matching hold

valid(S, r):
  r.cp >= S.cp                                                          -- G-CP: never back
  every record but a Fire: r.key not in S.seen (unexpired)              -- G-DEDUP and G-MDEDUP
  Fire(j, _)      -> j in S.live                                        -- G-LIVE, with no help from dedup
  Apply(m)        -> allowed(S, m.op, r.cp)                             -- the rule
  Outcome(m, _)   -> S.out[m].state = pending
  Abandon(ck)     -> ck not in S.abandoned and ck not in S.carried      -- G-ABANDON
  Begin(q, j)     -> S.calls[q].state = idle, j = S.calls[q].tries + 1, j <= CALL_TRIES,
                     and no other call of the same record is in flight  -- G-ONE
  End(q, j, _)    -> S.calls[q].state = started(j)
  Settle(q)       -> S.calls[q].state = idle and S.calls[q].last = unknown
  Unsettled(q)    -> S.calls[q].state = idle, S.calls[q].tries = CALL_TRIES and S.calls[q].last = unknown
  Claim(ck, a2, s)-> ck not in S.seen, expired or not, and S.hold[s] = free     -- reg or c
  Bind(ck)        -> S.hold[s] = claimed(ck, _) for some slot s
  Release(ck)     -> S.hold[s] = claimed(ck, _) for some slot s                -- G-RELEASE
  client move     -> allowed(S, r.op, r.cp)                             -- the rule
```

A call is *in flight* while it is started, or idle with tries ≥ 1, that is, waiting for its next attempt, or for its last attempt's status query.

"Unexpired" means `S.seen[k].at + WINDOW > r.at`. With WINDOW none, nothing expires. Expiry is decided by stored times, never by true time, so SC-3 can be stated with no clock (5.1).

A fire is valid with no help from dedup, as in D64. Its outcome is `applied` when `allowed(S, Touch(target))` holds, and `refused` otherwise. Both commit and both consume the arming (FIRE_FAILS).

A refused client move commits nothing (S-COMMIT-02). A refused message does commit, as a `Reject` record holding its key, so a redelivered copy meets the dedup index and gets the same decision (section 8, row R-1; MSG_REFUSAL).

### 3.3 The store

For each actor a:

- `store.log[a]`: a sequence of records. Positions start at 0. The model keeps every record, even after compaction, so the properties can name it. Compaction only moves `store.base[a]`.
- `store.epoch[a]`: the current epoch, starting at 0. `store.owner[a]`: the node the current epoch was granted to, or none after a seal (4.9). Both are stored state, not ghost: the epoch record names its holder.
- `store.base[a]`: the length of the compacted prefix. No step reads a position below it from the log. Sync's test of its own part at such a position reads the off-path copy instead, which holds it (G-SNAPCOVER).
- `store.snapPos[a]` and `store.snapState[a]`: the latest durable snapshot, a state and the position it reflects.
- `store.copy[a]`: the prefix of the log held by the off-path copy: the regional store's batches and the columnar copy, which the model treats as one copy.

For each node n:

- `store.lease[n]`: node n's lease record, a time on n's own clock that is never earlier than the lease n holds, so n serves only before it: StoreRenew keeps the later of the record's time and the time a renewal asks for (G-LATER). And `store.leaseVer[n]`, the record's version, raised by every write to it.

And `store.ver2`: the second app's version, S2 only. Under `PerNodeLogSealed` the store also keeps the streams of section 4.9.

`load(a)` is what a node reads to load actor a: the snapshot (`store.snapState[a]`, `store.snapPos[a]`) followed by the records `store.log[a]` from `store.snapPos[a]` on. Every step that loads an actor, or reads the control actor's version (`fold(load(c)).ver`), reads `load`. Steps also read `len(store.log[a])`, `store.epoch[a]` and `store.owner[a]`.

The store's own promise (S-LOG-02, checked by the conformance kit of S-LOG-06) is that an accepted append survives the loss of any one node with its disk. So no fault touches the store. Every store call is one atomic step.

### 3.4 Each node n

For each actor a:

- `role[n][a]`: Follower, Recovering or Holder. `epoch[n][a]`: the epoch it took.
- `view[n][a]`: what n knows of a's log: a snapshot it loaded, a state and its position j0, followed by records of `store.log[a]` from j0 on. `len(view[n][a])` is j0 plus the number of those records. Lost on a crash and on an unload. `disk[n][a]`: its local copy, as in D64.
- `loaded[n][a]`: whether the actor is in memory. `due[n][a]`: the next due time of an unloaded actor it holds, from the latest commit it saw (WAKE_INDEX).
- `inflight[n][a]`: none, or (p, r): the one part of an append for a whose fate n does not know yet.
- `pend[n][a]`: none, or the one create or spend waiting for its claim: (ck, t, k, op, who), where t is the attempt's number, from `asked[n][a]`, node memory that each Request that claims raises by one.

For the node as a whole:

- `up[n]`, `off[n]` as in D64.
- `outbox[n]`: parts built but not yet sent.
- `adopted[n]`: the control-log position n has adopted: every change up to it decides n's moves and reads.
- `lease[n]`: (L, w), the lease n knows it holds, until L on its own clock, and the lease record's version w its last renewal wrote. `renewing[n]`: the renewal it has sent and not yet heard back, or none.
- `began[n]` and `called[n]`: the call attempts n itself began, and those it then sent. `counted[n][v]`, `lapsed[n][v]`: the barrier scan's progress. `queried[n][q]`: the attempt whose status query let a resend, or an `Unsettled(q)`, go ahead. `reads[n]`: reads decided and not yet answered, each with the ghost seq d of its decision (3.8). All memory only.

### 3.5 The wire

`wire` is a set of messages, kept as in D64: receiving does not remove a message, so one message models loss, delay, reordering and duplication, and a message outlives its sender's crash or lost lease. Adding a message that is already in the wire changes nothing. The kinds:

- `Append(n, parts)`: node n asks to append each part (a, e, p, r).
- `Msg(m)`: a message between actors, or to the other app. `MsgReply(m, res)`: the receiver's decision.
- `ClaimReq(ck, a, h, s, t)`, `ClaimAns(ck, res)`, `Check(ck, a)`, `CheckAns(ck, bound | abandoned)`: the claim steps of 4.4. h is the holder actor, reg for a value and c for a grant use, s the slot, and t the claiming attempt's number, which a `taken(a2, t)` answer repeats.
- `AdoptAck(n, w, H)`: node n has adopted change w, for the (actor, epoch) pairs H it holds.
- `RenewReq(n, L, w)`: node n asks to set its lease to L, if the lease record's version is still w.
- `CallReq(dest, key, j)`, `CallAns(key, j, res)`, `StatusReq(dest, key, j)`, `StatusAns(key, j, res)`: the egress adapter, each tagged with the attempt j it is about.

Store replies are not messages, as in D64. Client requests are not in the state either: Request can deliver any request to any node at any time, any number of times.

### 3.6 Destinations

Each destination d has its declarations: whether its target honours keys, whether it has a status query, and whether it is at most once (S-DOOR-12). Its state is `done[d]`, the set of keys it has performed, and `performed[d][key]`, how many times it performed each. A target that honours keys performs a key at most once. One that does not performs it each time a request arrives.

### 3.7 Time

`now` is true time, a natural number that only grows. A node's clock reads `clock(n) = now + off[n]`.

### 3.8 Ghost state

- `grantee[a][e]`, `grantedAt[a][e]`, `putAt[a][j]`: as in D64, per actor. `putAt` is true time, for S-5(b).
- `seq`: a counter that every step raises by one, so that steps at one value of `now` still have an order. `putSeq[a][j]`: the seq of the step that filled position j of a's log.
- `answers`: every answer a node gave a client, each with its seq: `Receipt(a, k, f, p)`, `Conflict(a, k, f, why)` where why is `different`, `exists x` or `held by a2`, `Refused(a, k, f, op, L, t, v)` with the clock t and the version v it was decided under, `Read(a, n, w, L, d)` with d the seq of the step that decided the read, and `ChangeAnswered(v)`.
- `answeredSeq[v]`: the seq of the first answer that names change v's record, its Receipt or `ChangeAnswered(v)`. Set once, never overwritten.
- `decided[a][m]`: the positions at which actor a decided message m.
- `sends[d][key]`: every request the egress adapter sent to d, with the node, the attempt and its seq, and every status query sent for key, with its attempt and seq.
- Each record's `by` and `leased` fields, and the ghost state of 3.10.
- Counters for the check bounds.

### 3.9 Initial state

Every log is empty and every epoch is 0, with no owner, base 0, an empty snapshot and an empty copy. Every lease record is 0 with version 0. The wire is empty, there are no answers, `now` is 0 and `seq` is 0. Every node is up, a Follower for every actor, with empty views and disks (the empty snapshot at position 0), nothing in flight, nothing adopted, lease (0, 0), no renewal pending and any offset in [-SKEW, SKEW]. Every destination has performed nothing.

### 3.10 State and records only second values use

Each item acts only under the value named. Under v2's values none of it exists.

- **FENCE = `RecheckOwnerBeforeReply`.** `store.area[a][e]`, one sequence of records per epoch, with `putSeq` per area; `restore(a)`; the step Recheck; `Snap(L)` carries the list of records L. Section 4.9 gives the steps.
- **NEW_OWNER_SNAPSHOT = `BeforeFirstReply`.** No new state. Recover stages `Snap` first (4.1).
- **CLIENT_RETRY = `UnkeyedErrorMayHaveApplied`.** Ghost `sendIds`: each client move carries a send id in place of a key, and `reached[id]` is set when a node takes the Request past its Serving guard. Request uses a fresh send id, or repeats one whose `reached` is false. valid has no key test for client moves, and Request has no repeat branch.
- **FIRE_FAILS = `RetriedThenDeleted`.** Each live arming also has `retries`, 0 when armed. A refused fire stages `FireRetry(j)` while `retries < FIRE_RETRIES`, and `DropArming(j)` once `retries = FIRE_RETRIES`. `FireRetry(j)`: key `digest(a, j, retry, retries + 1)`; valid when j is live with `retries < FIRE_RETRIES`; folds to `retries := retries + 1` and `due := due + 1`. `DropArming(j)`: key `digest(a, j, drop)`; valid when j is live with `retries = FIRE_RETRIES`; folds to removing j from live.
- **WAKE_INDEX = `SeparateWakeObject`.** `store.wake[a]`, a due time or none, and node memory `wakeDue[n][a]`. A commit whose `next` is earlier than the previous record's also puts `WakeReq(a, T)` on the wire with its append, and sets `wakeDue[n][a] := T`. A store step `StoreWake(WakeReq(a, T))` sets `store.wake[a] := min(store.wake[a], T)`, and its reply clears `wakeDue[n][a]`. The holder runs `confirmed` for that record only once both writes are stored. Unload keeps no due time. `Scan(n)`: when up[n], Load every actor that n holds whose `store.wake[a] <= clock(n)`. The rule checked: for every live arming j of a, `store.wake[a] <= its due time`, or some up node has `wakeDue[n][a]` set.
- **MSG_SEND = `AtMostOnce`.** `Send(y, op2)` also arms a resend arming on B due at the move's `at + 1`, whose target operation is `Resend(m)`, with the rule that `out[m]` is pending. Its fire, when applied, arms again at its own `at + 1`. `confirmed` adds `Msg(m)` to the wire once, for each message r stores and for each applied resend fire, and Deliver does not run. The receiver's app keeps `applied`, the ids of the messages it applied with their `at`: for WINDOW, or forever under DEDUP_MEMORY = `KeptForever`. Receive has no G-MDEDUP and valid no key test for `Apply` and `Reject`; instead Receive answers a copy whose id is in `applied` with `MsgReply(m, applied)`, committing nothing.
- **REJECTION = `DroppedIfUndeclared`.** `Outcome(m, ended)`: key `digest(m, outcome)`; folds to `out[m].state := ended`. ReceiveReply stages it in place of `Outcome(m, refused)` when m declares no rejection path.
- **MSG_REFUSAL = `AppliedIdsOnly`.** Receive's last branch stages nothing and adds `MsgReply(m, refused)` to the wire. No record holds the refused message's key.
- **TIMER_ORDER = `DeadlineOrder`.** StartFire also requires that no other due live arming of a has an earlier due time.
- **OUTSIDE_CALL = `FromHandlerCode`.** Request on a `Call` op adds `CallReq(d, digest(k, step), 0)` to the wire before it stages the move. Begin, SendCall, EndCall and Query do not run, and the destination's answer is not read.
- **CALL_UNKNOWN = `FailureAtTimeout`.** No destination is at most once, and G-QUERY and Query are off. End folds a transient or unknown result to idle until `j = CALL_TRIES`, and then to `failed`. `LateAnswer(q)`: key `digest(q, late)`; valid when `calls[q].state = failed`; staged by the holder on a `CallAns(key, j, answer)` in the wire; folds to recording the answer beside the failed outcome.
- **CHANGE_TAKES_EFFECT = `WithinPollPeriod`.** Node memory `polledAt[n]`. `Poll(n)`: when up[n]: `adopted[n] := fold(load(c)).ver; polledAt[n] := clock(n)`. Adopt does not run. Restart polls once. The timing assumption is modelled by letting Tick run only while every up node n has `clock(n) < polledAt[n] + POLL`. Barrier's guards are only Holder(n, c) and G-CHANGE: change v is in n's loaded view of c, and its receipt comes from change v's entry in `changes`. G-CP, G-ADOPT and G-CATCHUP are off, and a node serves under the newest version its node has polled.
- **TAKEOVER = `WhenNextNeeded`.** No new state: only A-2 changes.

## 4. Steps

Each step is one atomic step. "when" gives the step's guard, and a step whose guard is false is not taken. A step that stages a record is not taken when stage's guard is false. The G- names mark the checks in 4.10. The step names are also the vocabulary for C-11's check of the model against the program's traces: each program step maps to one of them. Steps named as in D64 do what D64's step does, for one actor a, unless the text says otherwise.

Two shorthands and one helper:

```
Holder(n, a)  := up[n] and role[n][a] = Holder
Serving(n, a) := Holder(n, a) and loaded[n][a] and inflight[n][a] = none and pend[n][a] = none
                 and adopted[n] >= fold(view[n][a]).cp                    -- G-CP: never behind the actor's last commit
                 and clock(n) < lease[n].L                                -- G-LEASE

stage(n, a, r):                               -- build one part of an append
  when inflight[n][a] = none and valid(fold(view[n][a]), r)               -- the holder's check against its view
  when adopted[n] >= fold(view[n][a]).cp and clock(n) < lease[n].L        -- G-CP and G-LEASE, for every step that stages
  p := len(view[n][a]);  add (a, epoch[n][a], p, r) to outbox[n];  inflight[n][a] := (p, r)
```

Every record a node builds has `epoch = epoch[n][a]`, `at = clock(n)`, `cp = adopted[n]` (at o, `store.ver2`), `next` from the state after it, `by = n` and `leased = (clock(n) < lease[n].L)`. A node that is behind the actor's last `cp` runs Adopt first.

### 4.1 The log of each actor (carried from D64)

```
Request(n, k, op, who):                       -- a client request for a := actorOf(op) reaches node n
  when Serving(n, a)
  S := fold(view[n][a]);  p := len(view[n][a]);  f := (op, who)
  if k in S.seen, unexpired at clock(n):                       -- a repeat
    (i, f0, _, _) := S.seen[k]
    if f0 != f:                     answer Conflict(a, k, f, different)
    else if op is Change:           no answer                              -- Barrier answers it
    else:                           answer Receipt(a, k, f, i)             -- G-FP: the first receipt
  else if op is Create(x, _) and S.rec[x] != absent, or op is Spawn(_) and S.rec[C] != absent:
    when store.epoch[a] = epoch[n][a] and len(store.log[a]) = p    -- G-FRESH
    answer Conflict(a, k, f, exists x)                             -- x is C for a Spawn
  else if not allowed(S, op, adopted[n]) ignoring the claim part:
    when store.epoch[a] = epoch[n][a] and len(store.log[a]) = p    -- G-FRESH
    answer Refused(a, k, f, op, p, clock(n), adopted[n])
  else if op gives a value of a unique key, or op is a Spend:  -- needs a claim (4.4)
    (h, s) := (reg, u) for the value u, or (c, s) for the use s
    ck := digest(a, k, h, s, epoch[n][a], p);  asked[n][a] := asked[n][a] + 1    -- the id names its slot
    pend[n][a] := (ck, asked[n][a], k, op, who);  add ClaimReq(ck, a, h, s, asked[n][a]) to wire
  else:
    stage(n, a, record(k, f, op))

Flush(n):                                     -- send what is built, as one append
  when up[n] and outbox[n] is not empty
  choose up to MAX_BATCH parts of outbox[n], at most one per actor   -- BATCH: one part under OneActorPerWrite
  add Append(n, those parts) to wire;  remove them from outbox[n]

StoreReceive(Append(n, parts)):               -- the store takes a message; it stays in the wire
  if every part (a, e, p, r) has e = store.epoch[a] and p = len(store.log[a]):   -- G-EPOCH and G-POS, for every part
    append each r to store.log[a];  putAt[a][p] := now;  putSeq[a][p] := seq
    choose: the reply is delivered, or the reply is lost (counts toward MAX_DROPS)
    if delivered: for each part with up[n], role[n][a] in {Recovering, Holder}, epoch[n][a] = e and inflight[n][a] = (p, r):
      view[n][a] := view[n][a] followed by r;  disk[n][a] := view[n][a];  inflight[n][a] := none
      confirmed(n, a, p, r)
  else:
    no change                                 -- the whole append is refused; its reply counts as lost

confirmed(n, a, p, r):                        -- what a holder does once the store accepted r
  client move other than Change -> answer Receipt(a, r.key, r.fp, p)        -- G-ACK
  Apply(m) or Reject(m)         -> add MsgReply(m, applied or refused) to wire
  Claim(ck, a2, s)              -> add ClaimAns(ck, granted) to wire
  Abandon(ck)                   -> add CheckAns(ck, abandoned) to wire
  Begin(q, j)                   -> add (q, j) to began[n]
  anything else                 -> nothing

Sync(n, a):                                   -- the holder re-reads the store (a timeout, or after a refusal)
  when up[n] and role[n][a] in {Recovering, Holder}
  view[n][a] := load(a);  disk[n][a] := view[n][a]
  if inflight[n][a] = (p, r):
    if len(store.log[a]) > p:
      if the record at p is r: confirmed(n, a, p, r)                        -- G-ACK: it landed; below store.base[a], read from store.copy[a]
      inflight[n][a] := none                                                -- landed, or lost its place
    else if store.epoch[a] = epoch[n][a] and (a, epoch[n][a], p, r) is not in outbox[n]:
      add Append(n, [(a, epoch[n][a], p, r)]) to wire                       -- G-SETTLE: send the same part again
  if store.epoch[a] != epoch[n][a]: role[n][a] := Follower;  inflight[n][a] := none;  pend[n][a] := none

Acquire(n, a):                                -- takeover: one conditional write on a's epoch record
  when up[n] and not (role[n][a] in {Recovering, Holder} and epoch[n][a] = store.epoch[a])
  when LOG_DESIGN is not Raft                                               -- Raft: AcquireAll (4.9)
  old := store.owner[a]
  store.epoch[a] := store.epoch[a] + 1;  store.owner[a] := n                -- G-BUMP
  e := store.epoch[a];  grantee[a][e] := n;  grantedAt[a][e] := len(store.log[a])
  epoch[n][a] := e;  role[n][a] := Recovering;  inflight[n][a] := none;  pend[n][a] := none
  seal(old, a)                                                              -- G-SEAL, by LOG_DESIGN (4.9)
  -- counts toward MAX_STEALS if old was up and Recovering or Holder for a

Recover(n, a):                                -- load the actor before serving it; may run several times
  when up[n] and role[n][a] = Recovering and inflight[n][a] = none
  view[n][a] := load(a);  disk[n][a] := view[n][a]                         -- G-LOAD: from the store, never the disk alone
  if store.epoch[a] != epoch[n][a]:  role[n][a] := Follower
  else:
    when adopted[n] >= fold(load(c)).ver      -- G-ADOPT: on every run, before anything is staged; if behind, Adopt first
    if NEW_OWNER_SNAPSHOT = BeforeFirstReply and epoch[n][a] not in fold(view[n][a]).snapped:
      stage(n, a, record(digest(a, epoch[n][a], snap), none, Snap)) and stay Recovering   -- the next run finds it confirmed
    else if recoverTail(n, a) stages a part:  stay Recovering              -- by LOG_DESIGN (4.9); it settles first
    else:  role[n][a] := Holder;  loaded[n][a] := true

Tick:  now := now + 1                         -- in checks, up to the bound of 2.1
```

The record's position in a batch does not matter: each part is checked at its own actor's next position, and the append lands whole or not at all.

A node takes a request only while Serving. Any other request is dropped, and the client's retry reaches this node or another later. A repeat of a committed `Change` gets no answer from Request: Barrier answers every retry, and only once the barrier holds (BR-0). A takeover has no clock guard, as in D64: safety must hold whatever any clock says, so lease timing enters only as the fairness assumption A-1.

At o, G-ADOPT reads `store.ver2`, which needs no wait. In the program a node reads the pointer from c's holder m, and m answers only after G-FRESH on c: `store.epoch[c] = epoch[m][c]` and `len(store.log[c]) = len(view[m][c])` (S-EVOLVE-03). The model writes that read as `fold(load(c)).ver`. A plant that lets m answer from its own view without G-FRESH writes it as `fold(view[m][c]).ver`, for some Holder m of c.

Sync differs from D64's in one place. D64 forgot an append whose position was still empty. Here the holder sends the same part again until its fate is known (G-SETTLE). Two copies of one part fill one position at most, so this is safe. It is needed because the barrier's Ack (4.5) must know that no older append of this node can still land.

### 4.2 Moves, groups and timers

A move on group g writes P and C in one record. `Spawn` creates C and arms C's timer in that one record, so no state has P with a child that was never created, or a child in a timed state with no timer. Nothing else in the steps is special to groups: the group is one actor.

```
StartFire(n, a, j):                           -- the holder fires a due arming
  when Serving(n, a)
  S := fold(view[n][a])
  when j in S.live                                                          -- G-LIVE
  when clock(n) >= S.live[j].due                                            -- G-DUE
  outc := applied if allowed(S, Touch(S.live[j].target), adopted[n]) else refused
  stage(n, a, record(fk(a, j), none, Fire(j, outc)))                       -- FIRE_FAILS and TIMER_ORDER: 3.10

Unload(n, a):                                 -- an idle actor leaves memory; n stays its holder
  when Serving(n, a) and a is not c                                         -- the barrier reads c's loaded view (G-CHANGE)
  when fold(view[n][a]) has no pending message, no call that has not ended, and no claimed slot
  due[n][a] := the earliest due time in fold(view[n][a]).live, or none     -- each commit stores it as next
  loaded[n][a] := false;  view[n][a] := empty

Load(n, a):                                   -- on a request, on work for the actor, or when the actor is due
  when Holder(n, a) and not loaded[n][a]
  view[n][a] := load(a);  loaded[n][a] := true                              -- G-LOAD
```

An idle actor is one with nothing pending but its armings. The control actor c is never unloaded: Barrier, BarrierScan and LapseScan read its loaded view (section 8, row OPEN-2). Under WAKE_INDEX = `NextDueInCommit` a holder keeps `due[n][a]` for every unloaded actor it holds, and Load is fair once `clock(n) >= due[n][a]`, and while work for the actor waits (A-2). That is G-WAKE. The second value is in 3.10. Load has no epoch check, unlike Sync. A holder that was replaced while its actor was unloaded can load a view that holds the next epoch's records, and serve from it until a Sync finds its epoch gone. That is safe. Its receipts and repeat answers come from confirmed records, every other refusal or conflict needs G-FRESH, and its appends fail G-EPOCH. The claims it makes meanwhile are granted to no live attempt, and cost what 4.4 says (section 8, row R-15).

### 4.3 Messages between actors

A message lives in its sender's commit (`out` in fold). Delivery, the receiver's decision and the sender's journal of the outcome are three steps.

```
Deliver(n, a, m):                             -- the sender's holder sends a pending message
  when Holder(n, a) and loaded[n][a] and Msg(m) is not in wire              -- a resend only after a loss
  when m is pending in fold(view[n][a]).out                                 -- G-CONFIRMED: only from the confirmed view
  when m is the pending message in view[n][a] to m's receiver with the earliest commit   -- G-ORDER (MSG_ORDER = SenderLogOrder)
  when MSG_BOUND is none or clock(n) < m.at + MSG_BOUND                     -- the resend bound
  add Msg(m) to wire

Receive(n, a, Msg(m)):                        -- a is m's receiver; its holder decides m, once
  when Serving(n, a)
  when a is in another app, or adopted[n] >= m.cp                           -- G-CP: at or after the sender's control position
  when MSG_BOUND is none or clock(n) < m.at + MSG_BOUND                     -- G-STALE: a copy past the bound is dropped
  S := fold(view[n][a]);  w := store.ver2 at o, else adopted[n]             -- the cp its record will carry
  if digest(m) in S.seen, unexpired at clock(n):
    add MsgReply(m, S.seen[digest(m)].decision) to wire                     -- G-MDEDUP: the first decision again, from the index
  else if a is in another app and not accepts(store.ver2, m.op):
    stage(n, a, record(digest(m), none, Reject(m)))                         -- G-SCHEMA: checked at delivery
  else if allowed(S, m.op, w):  stage(n, a, record(digest(m), none, Apply(m)))
  else:                                  stage(n, a, record(digest(m), none, Reject(m)))   -- MSG_REFUSAL: 3.10

ReceiveReply(n, a, MsgReply(m, res)):         -- the sender journals the outcome
  when Serving(n, a) and m is pending in fold(view[n][a]).out
  stage(n, a, record(digest(m, outcome), none, Outcome(m, res)))           -- REJECTION: 3.10

EndUnknown(n, a, m):                          -- redelivery has ended inside the receiver's window
  when Serving(n, a) and m is pending in fold(view[n][a]).out
  when MSG_BOUND is not none and clock(n) >= m.at + MSG_BOUND + 2 * SKEW
  stage(n, a, record(digest(m, outcome), none, Outcome(m, unknown)))
```

G-ORDER sends a receiver the next message only once the earlier one has an outcome in the sender's log. That is the simplest way to keep the sender's log order through redelivery: a lost reply makes the sender resend the same message, which the receiver answers from its dedup index, and the next message waits.

Deliver has no epoch test. A holder that a takeover replaced may still send a pending message until its next Sync, and after an Unload and a Load its view may hold messages committed after it lost the actor. Each copy is of a confirmed commit, and the receiver answers it from its dedup index (section 8, row R-14).

The receiver commits a refusal as well as an application. So every message is decided once in its receiver, and a delayed copy meets the dedup index (section 8, row R-1). The index entry keeps the decision itself, so a holder whose view starts at a snapshot past the decision still answers the copy. A copy older than MSG_BOUND on the receiver's clock is dropped with no answer (G-STALE), so a copy delayed in the network cannot be decided again after its key leaves the receiver's window (section 8, row R-2). The sender waits 2 * SKEW past the bound before it journals `unknown`, so by then no receiver will still decide the message. MSG_BOUND is more than 2 * SKEW, so a receiver whose clock is ahead of the sender's can still take a copy. A message whose receiver decided it can still end `unknown` if every reply after the last resend is lost. A message can also end `unknown` unsent while its receiver serves. Its bound runs from its own commit, and Deliver sends it only within that bound, so this happens when its sender's holder does not send it in time, or when G-ORDER holds it behind earlier messages to the same receiver until its bound has passed (section 8, row R-8).

Messages between apps take the same steps, with three differences. The receiver does not wait for the sender's control position, which belongs to another app (G-CP). The receiver checks the message against the input schema its own app serves when it decides it (G-SCHEMA, S-WORK-06). And the receiver decides it under its own app's rules, with the sending app as principal; the model has no authorization, so this shows only as the receiver's own `allowed`. DeployOther raises `store.ver2`, and o's holder reads it in each step that decides.

### 4.4 Unique keys and grant uses: claims

A claim is held by a holder actor h: the registry actor reg for a value, or the control actor c for a grant use. Each holds a map from slot to claim: a value at reg, a use at c. The steps are the same for both. The claim id `ck` is chosen by the claiming holder and names the holder actor and slot it claims, so that a resend of one attempt is deduplicated, a new attempt is a new claim, and a grant for one slot is never taken for a move on another.

```
ClaimResend(n, a):                            -- a lost claim request is sent again
  when Holder(n, a) and pend[n][a] = (ck, t, ...) and ClaimReq(ck, a, h, s, t) is not in wire
  add ClaimReq(ck, a, h, s, t) to wire

GrantClaim(n, h, ClaimReq(ck, a, h, s, t)):   -- the holder actor decides a claim on slot s
  when Serving(n, h)
  S := fold(view[n][h])
  if ck in S.seen, expired or not:  add ClaimAns(ck, granted if S.hold[s] names ck, else released) to wire
  else if S.hold[s] = free:  stage(n, h, record(ck, none, Claim(ck, a, s)))     -- answered on confirm
  else if S.hold[s] = claimed(_, a):  nothing          -- a's own earlier claim: its Check settles it first
  else:                                                                     -- bound, or claimed by another actor
    when store.epoch[h] = epoch[n][h] and len(store.log[h]) = len(view[n][h])    -- G-FRESH
    add ClaimAns(ck, taken(a2, t)) to wire, where a2 is the actor S.hold[s] names

GotClaim(n, a, ClaimAns(ck, res)):            -- the claiming holder goes on
  when Holder(n, a) and loaded[n][a] and inflight[n][a] = none and pend[n][a] = (ck, t, k, op, who)
  when clock(n) < lease[n].L                                                -- G-LEASE
  pend[n][a] := none
  granted   -> if allowed(fold(view[n][a]), op with claim ck, adopted[n]) and k not in its seen, unexpired at clock(n):
                 stage(n, a, record(k, (op, who), op with claim ck))        -- G-CLAIM: the record carries ck
               else: answer as Request would, after G-FRESH                 -- the claim waits for Check
                     where Request would claim again: no answer; the client's retry starts a new attempt
  taken(a2, t2) ->
               when t2 = t                                                  -- only the answer to this attempt's own request
               when store.epoch[a] = epoch[n][a] and len(store.log[a]) = len(view[n][a])   -- G-FRESH
               if k in fold(view[n][a]).seen, unexpired at clock(n):        -- a repeat, as Request would (G-FP)
                 (i, f0, _, _) := fold(view[n][a]).seen[k]
                 if f0 = (op, who):  answer Receipt(a, k, (op, who), i)
                 else:               answer Conflict(a, k, (op, who), different)
               else:  answer Conflict(a, k, (op, who), held by a2)
  released  -> nothing: the client's retry starts a new attempt

AskCheck(n, h):                               -- a claim has waited; ask its actor whether it can still commit
  when Holder(n, h) and loaded[n][h] and fold(view[n][h]).hold[s] = claimed(ck, a) for some s
  when Check(ck, a) is not in wire
  add Check(ck, a) to wire                    -- the clock decides only when, so this is liveness

AnswerCheck(n, a, Check(ck, a)):              -- the claiming actor rules on its own claim
  when Holder(n, a) and loaded[n][a] and inflight[n][a] = none and pend[n][a] does not hold ck
  when clock(n) < lease[n].L                                                -- G-LEASE
  S := fold(view[n][a])
  if ck in S.abandoned:      add CheckAns(ck, abandoned) to wire
  else if ck in S.carried:   add CheckAns(ck, bound) to wire
  else:  stage(n, a, record(digest(ck), none, Abandon(ck)))                 -- G-ABANDON; answered on confirm

SettleClaim(n, h, CheckAns(ck, res)):         -- the holder actor binds or releases
  when Serving(n, h) and fold(view[n][h]).hold[s] = claimed(ck, _) for some s
  bound     -> stage(n, h, record(digest(ck, bind), none, Bind(ck)))
  abandoned -> stage(n, h, record(digest(ck, release), none, Release(ck)))  -- G-RELEASE
```

The order is claim first, then commit, as OPEN-6 is settled (section 8). A claim is released only after the claiming actor has committed `Abandon(ck)`, and from that position on no record carrying ck is valid there. So a released claim's create can never commit later, whatever nodes, clocks or the network do. A live attempt finishes first: AnswerCheck waits while `pend` holds ck. A claim whose attempt was lost to a crash, a takeover or a refusal in GotClaim has no `pend`, and is abandoned. A second claim of the actor that already holds the slot's claim gets no answer until that earlier claim is settled; its resend is then granted if that claim was released, and answered `taken(a)` if it was bound. A value a record gives up is released by the `GiveUp` message its `Close` commit carries, through 4.3, and reg applies it only if its hold names that record's actor. A spend binds its use for good: the control actor never releases a use whose spend committed.

GotClaim answers `held by a2` only after G-FRESH, and only to a request that is not a repeat. A node that was replaced as holder of a can still take a client's retry and claim again while the next holder commits the create. The holder actor then answers `taken(a)`, naming a's own binding. G-FRESH stops the replaced node. A fresh node can meet the same case when its view lacked a record of its own that was still on the wire when it took the retry. The repeat test then gives that node the first receipt (S-2(f)).

A repeat whose earlier attempt has ended is a new attempt, with a new claim id, whenever the claiming actor's position or epoch has moved since. If the slot is free when the holder actor decides that claim, it is granted to no live attempt. It then costs three commits before it is gone: `Claim` and `Release` at the holder actor, and `Abandon` at the claiming actor. That `Abandon` moves the claiming actor's position, so the client's next repeat is again a new claim. A client that keeps retrying grows both logs without end. A replaced holder that loads a view (4.2) makes such claims too (section 8, row R-15).

Two attempts at one epoch and position share a claim id. `granted` and `released` are facts about the claim and serve both. A `taken` answer is about the slot when it was sent, so it carries the attempt's number, and only that attempt takes it (section 8, row R-21).

Under UNIQUE_KEY = `NotEnforced` a create that gives a value is staged at once and none of these steps runs for reg. Grant uses keep their claims either way.

### 4.5 The control actor and the barrier

The control actor c is an actor like any other. Its client move `Change` commits the next authority change. Its commit is not answered on confirm: the barrier answers it.

```
Adopt(n, v):                                  -- n takes up change v
  when up[n] and adopted[n] < v <= fold(load(c)).ver                        -- one read of the control log
  adopted[n] := v
  for every part (a, e, p, r) still in outbox[n], for an actor of the app, with r.cp < v:
    remove it from outbox[n]                                                -- not sent yet: decided again under v
    if inflight[n][a] = (p, r):  inflight[n][a] := none                     -- G-DRAIN: a slot that holds a sent part stays

Ack(n):                                       -- n says what it has adopted, and for which actors
  when up[n] and every part n has sent whose fate is unknown has cp >= adopted[n]   -- G-DRAIN
  when adopted[n] >= 1 and AdoptAck(n, adopted[n], H) is not in wire, for the H below
  add AdoptAck(n, adopted[n], H) to wire, where H := {(a, epoch[n][a]) : role[n][a] = Holder}

BarrierScan(n, v, a):                         -- the control actor's holder counts one actor for change v
  when Holder(n, c) and fold(view[n][c]).ver >= v
  when store.owner[a] = none                                                -- sealed: no node can append for a
       or AdoptAck(store.owner[a], w, H) is in wire with w >= v and (a, store.epoch[a]) in H
  add a to counted[n][v]                                                    -- memory, lost on a crash

LapseScan(n, v, m):                           -- the read half: m is past its lease, so revoke it
  when Holder(n, c) and fold(view[n][c]).ver >= v
  when store.lease[m] + 2 * SKEW <= clock(n)                                -- assumes SKEW
  store.leaseVer[m] := store.leaseVer[m] + 1                                -- G-REVOKE: one conditional write on m's lease record
  add m to lapsed[n][v]                                                     -- memory, lost on a crash

Barrier(n, v):                                -- answer change v
  when Holder(n, c) and counted[n][v] holds every actor of the app          -- G-BARRIER, moves half: no clock
  when for every node m: AdoptAck(m, w, _) is in wire with w >= v, or m in lapsed[n][v]   -- G-BARRIER, read half
  when loaded[n][c] and fold(view[n][c]).changes[v] = (i, k, f)            -- G-CHANGE: change v's own entry (R-19)
  when FENCE = AtAppend, or epoch[n][c] = store.epoch[c]                    -- G-RECHECK: c's epoch record read again
  answer Receipt(c, k, f, i) and ChangeAnswered(v)                          -- sets answeredSeq[v] if it is the first (3.8)

ReadDecide(n, a):                             -- a read is decided from the holder's view
  when Holder(n, a) and loaded[n][a] and adopted[n] >= fold(view[n][a]).cp
  when clock(n) < lease[n].L                                                -- G-LEASE: a node past its lease decides no read
  add (a, adopted[n], len(view[n][a])) to reads[n], with the ghost seq d of this step

ReadAnswer(n, (a, w, L)):                     -- and answered after a clock read taken after the decision
  when (a, w, L) in reads[n] and clock(n) < lease[n].L                       -- G-LEASE
  remove it from reads[n];  answer Read(a, n, w, L, d), with the ghost d it was decided at

Renew(n):                                     -- n asks to renew its lease: a conditional write, sent on the wire
  when up[n]
  if store.leaseVer[n] = lease[n].w and clock(n) < lease[n].L:  L := clock(n) + LEASE    -- still valid, not revoked
  else:
    when adopted[n] = fold(load(c)).ver                                     -- G-CATCHUP: after a lapse or a revoke, adopt everything first
    L := clock(n) + LEASE
  renewing[n] := (L, store.leaseVer[n]);  add RenewReq(n, L, store.leaseVer[n]) to wire

StoreRenew(RenewReq(n, L, w)):                -- the store applies a renewal only at the version it was read at
  when store.leaseVer[n] = w
  store.lease[n] := max(store.lease[n], L);  store.leaseVer[n] := w + 1     -- G-LATER: never earlier than n's lease
  choose: the reply is delivered, or the reply is lost (counts toward MAX_DROPS)
  if delivered and up[n] and renewing[n] = (L, w):  lease[n] := (L, w + 1);  renewing[n] := none
```

`counted[n][v]` and `lapsed[n][v]` are node memory, like `began[n]`. "Every actor of the app" is g, b, reg and c; o belongs to the other app. A part removed by Adopt was never sent, so it cannot land. The step that built it may run again under v, and a client's retry is decided under v. Adopt clears the node's in-flight slot for that actor only if the slot holds the removed part. After a takeover or a Sync has cleared a slot, the outbox can still hold an older unsent part of that actor while the slot holds a newer part already sent. The slot is the node's only record of that sent part, so it stays, and G-DRAIN waits for it. A part already sent cannot be checked again or refused, since it may still land, so Ack waits for its fate (G-DRAIN; section 8, row R-10). In checks, Ack may also wait until some change up to `adopted[n]` has no `ChangeAnswered` answer yet. That cut is sound, since an ack of an answered change counts for nothing, and a check that uses it names it.

Barrier reads change v from its own view of c, with c loaded, through change v's entry in `changes` (G-CHANGE). So its receipt names a confirmed record (S-3, SC-5(b)), also when the view starts at a snapshot past the change, where the entry is all the view holds of it, and after the change's key commits again past its window. Reading a `Change` entry of the dedup index instead, the barrier for change 1 could give change 2's receipt, and change 2's client would be told it is committed while moves under version 1 still follow; and once change 1's key commits again after its window, its index entry names change 2, and change 1 is never answered (section 8, row R-19).

Why this is enough, in short. An ack names the (actor, epoch) pairs it covers, and Ack waits until no part with an older `cp` can still land (G-DRAIN, which G-SETTLE makes possible, and Adopt's drop of unsent parts, which keeps the slot of a part already sent). After the ack, that node's records for those epochs carry `cp >= v`. Any other epoch of the actor is either older, and fenced by G-EPOCH, or newer, and then its owner must ack again before the scan counts the actor. A node that takes over an actor after the scan counted it reads the control log only once it holds the actor, and before it stages anything (G-ADOPT). The change was confirmed before the scan began, so that node serves under v or later. So the moves half rests on fences, not clocks. A holder that paused past its lease, and still believes it holds an actor, cannot append under the replaced rules after the answer: either it acked, or the scan found a newer owner or a seal. A refusal after the answer is safe for the same reason: it needs G-FRESH, which fails for a node whose epoch was replaced.

The read half does rest on clocks. A cut-off node can still decide and answer reads, since no fence stops a read. It decides a read only while its own clock is before its lease (G-LEASE in ReadDecide), and answers it only if a clock read taken after the decision is still before its lease (G-LEASE in ReadAnswer). So it decides reads only while true time is before lease + SKEW. Its lease record is never earlier than its lease, since StoreRenew keeps the later time (G-LATER). The barrier counts it lost only when the barrier's own clock is at least the record's time + 2 * SKEW, so only once true time has passed lease + SKEW. Counting it lost raises its lease record's version (G-REVOKE), so a renewal it sent before, and that lands after, is refused. After a lapse or a revoke the node renews only once it has adopted every change committed so far (G-CATCHUP). So every read decided after the answer is decided under the change (BR-2). A read decided before the answer may still be answered after it, under the version it was decided under: SPEC asks only about reads decided after the answer (S-POLICY-04).

### 4.6 Outside calls through the egress adapter

A `Call(x, d)` move stores the call q in its commit, with its key. Every attempt is journaled when it starts and when it ends.

```
Begin(n, a, q):                               -- journal the start of the next attempt, or Unsettled after the last
  when Serving(n, a)
  S := fold(view[n][a]);  (d, key, x, j0, idle, last) := S.calls[q];  j := j0 + 1
  when j = 1, or last is not unknown, or d has no status query, or queried[n][q] = j0    -- G-QUERY
  if j0 = CALL_TRIES:                         -- idle here only after an unknown End where d has a status query (3.2)
    stage(n, a, record(digest(q, unsettled), none, Unsettled(q)))          -- its last query did not say done
  else:
    stage(n, a, record(digest(q, j, begin), none, Begin(q, j)))            -- valid: G-ONE and j <= CALL_TRIES

SendCall(n, a, q, j):                         -- the authorizer sends an attempt this node itself began
  when Holder(n, a) and (q, j) in began[n]
  when fold(view[n][a]).calls[q].state = started(j)                         -- G-BEGIN: its Begin is confirmed
  add CallReq(d, key, j) to wire, with the key its commit stored             -- G-KEY
  move (q, j) from began[n] to called[n];  add (n, j, seq) to sends[d][key]

Perform(d, CallReq(d, key, j)):               -- the destination
  choose one:
    perform it, and add CallAns(key, j, answer) to wire
    perform it, and reply nothing
    perform nothing, and add CallAns(key, j, transient) to wire
  to perform: if d honours keys and key in done[d]: no new effect
              else: performed[d][key] := performed[d][key] + 1;  add key to done[d]

EndCall(n, a, q, j, res):                     -- journal how attempt j ended
  when Serving(n, a) and fold(view[n][a]).calls[q].state = started(j)
  when res comes from a CallAns(key, j, res) in wire,
       or res = unknown and either (q, j) is in called[n] and no CallAns(key, j, _) is in wire,
                              or (q, j) is in neither began[n] nor called[n]    -- begun by another node, or before a crash
  stage(n, a, record(digest(q, j, end), none, End(q, j, res)))

Query(n, a, q):                               -- ask the destination's status query before a resend or an Unsettled
  when Holder(n, a), d has a status query and d is not at most once
  when fold(view[n][a]).calls[q] is idle with tries j0 and last unknown, and StatusReq(d, key, j0) is not in wire
  add StatusReq(d, key, j0) to wire;  add (j0, seq) to sends[d][key]

AnswerStatus(d, StatusReq(d, key, j0)):       -- the destination's status query
  choose: add StatusAns(key, j0, done) if key in done[d], else StatusAns(key, j0, not done);
          or add StatusAns(key, j0, failed);  or reply nothing

GotStatus(n, a, q, StatusAns(key, j0, res)):  -- the answer for attempt j0
  when Holder(n, a) and loaded[n][a] and fold(view[n][a]).calls[q] is idle with tries j0 and last unknown
  done             -> stage(n, a, record(digest(q, settle), none, Settle(q)))
  not done, failed -> queried[n][q] := j0

QueryTimeout(n, a, q):                        -- a query with no answer; the clock decides only when
  when Holder(n, a) and StatusReq(d, key, j0) is in wire for q's latest attempt j0
  queried[n][q] := j0
```

`Settle(q)` folds to `calls[q].state := answered`. `queried[n][q]` is node memory, and it names the one attempt it lets a resend, or an `Unsettled(q)`, follow. A new holder that finds `started(j)` begun by another node never sends attempt j: it journals `End(q, j, unknown)` and goes on from there. That is what keeps a replaced holder's late send to one send per journaled Begin. With an at-most-once destination an unknown or transient End is final, so that destination gets at most one request per call. The bound on attempts is counted from the log, so it survives a failover. SPEC also bounds attempts in time, within both the dedup window and the time the destination keeps keys. The model takes as an assumption that CALL_TRIES backoffs fit inside both, and does not model backoff.

At a destination with a status query that is not at most once, an unknown End on the last attempt does not end the call: End folds it to idle, so that attempt's status query is asked as any other's is (S-WORK-07). A done answer that GotStatus reads while the call waits journals `Settle(q)`. Any other answer, or a query with no answer, lets Begin journal `Unsettled(q)`, which folds to `unknown` and ends the call; a done answer that GotStatus has not read when Begin goes ahead settles nothing (R-22). A transient End on the last attempt ends the call unknown at once, as before: S-WORK-07 puts only an unknown outcome to the query. The cost is one more status query for each call whose last attempt ends unknown, whether it then ends answered or unknown, and the record's next call waits for it (G-ONE; section 8, row R-23).

A replaced holder's one late send can come after the new holder's status query reported the effect done and `Settle(q)` was journaled. SendCall reads no lease, epoch or store, and no fence can stop a stalled holder's send (R-7). A done answer can also settle nothing with no fault: QueryTimeout, or another answer to the same query read first, lets Begin go ahead before GotStatus reads the done answer, and GotStatus takes it only while the call is idle. The next attempt is then sent, or `Unsettled(q)` journaled, after the destination reported done, as S-DOOR-12's "a query that fails ... the resend goes ahead" allows. So the protocol keeps S-DOOR-12's "an effect the destination reports done is never sent again" only as this: no attempt is begun after `Settle(q)`, the done answer journaled as the call's outcome, which valid rules out and E-5 checks, and an attempt a replaced holder journaled before `Settle(q)` may still be sent once after it, with the stored key. A destination that honours keys performs nothing new for it; one that does not is labelled "may repeat" (S-DOOR-12). SPEC's words promise more, and section 8 puts the difference to Sesh (row R-22). Since SendCall reads no lease, a node past its lease can also still send an attempt it began. LS-1 covers records only, and no property asks that a send be made within its node's lease.

OUTSIDE_CALL's and CALL_UNKNOWN's second values are in 3.10.

### 4.7 Snapshots, the off-path copy and compaction

```
Snapshot(n, a, j):                            -- a cache of a confirmed prefix; any holder may take one
  when Holder(n, a) and store.snapPos[a] < j <= len(view[n][a]) and j is at or after the view's snapshot position
  store.snapState[a] := the state the view gives at j;  store.snapPos[a] := j

Ship(a, j):                                   -- the regional store and the columnar copy get a prefix, later
  when len(store.copy[a]) < j <= len(store.log[a])
  store.copy[a] := store.log[a][0..j)

Compact(a, j):                                -- off the answer path
  when j <= store.snapPos[a] and j <= len(store.copy[a])                    -- G-SNAPCOVER
  store.base[a] := max(store.base[a], j)
```

Every load of an actor (Recover, Load, Sync) reads `load(a)`: the snapshot and the log after it. SC-6 states that this gives the same state as the whole log. So a snapshot that loses a fact breaks the property that rests on that fact: SC-3 for the dedup index, M-3 and L-4 for the decision an index entry keeps, BR-0 and L-7 for `changes`, SC-4 or L-3 for the live armings, L-4 for the pending messages, U-1 for the claims. The dedup index, with each entry's `decision`, `changes`, the live armings, the pending messages and calls, the holds and the carried and abandoned claim ids are all part of the snapshot's state, so compaction keeps the index for the window. A holder whose view starts at a snapshot reads a record before it only through that record's index entry, or a change's entry in `changes`: Receive answers a repeated message from the index entry, and Barrier finds a change's receipt in `changes` (section 8, rows R-12 and R-19).

### 4.8 Faults

```
Crash(n):     when up[n];  up[n] := false;  adopted[n] := 0;  lease[n] := (0, 0)
              for every actor a: role[n][a] := Follower;  view[n][a] := empty;  loaded[n][a] := false
                                 inflight[n][a] := none;  pend[n][a] := none
              outbox[n], began[n], called[n], counted[n], lapsed[n], queried[n], reads[n], renewing[n]
              and every other memory := empty
              -- the disk, the store and the wire are untouched: what n sent may still arrive
Restart(n):   when not up[n];  up[n] := true;  view[n][a] := disk[n][a] for every a;  off[n] := any value in [-SKEW, SKEW]
LoseDisk(n):  when not up[n];  disk[n][a] := empty for every a
Drop(m):      when m in wire;  remove m from wire
Skew(n):      off[n] := any value in [-SKEW, SKEW]       -- counts toward MAX_SKEWS
DeployOther:  store.ver2 := store.ver2 + 1           -- S2 only: the other app deploys
```

In checks every fault happens only while `now <= MAX_TIME`. The other faults are covered by steps, as in D64. A lost reply is StoreReceive's or StoreRenew's "reply is lost" choice. A lost, delayed, reordered or duplicated message of any kind comes from Drop and from repeated receipt. A lost or repeated client request comes from Request. A takeover is Acquire, or AcquireAll under Raft. A stall past a lease is not a step: Acquire never waits on the current holder, so an old holder acting after another node took over is a stall, and G-EPOCH, G-POS, G-FRESH, G-SEAL, the barrier's ack rule and G-REVOKE are what stop it. A destination that performs a call and loses the reply is Perform's "reply nothing".

### 4.9 How the three log designs refine the store

The abstract store accepts an append only under the actor's current epoch at its next position. Each design the log experiment compares is a way to build that, and changes the protocol's visible behaviour in at most two places: which actors a takeover fences (`seal`, or an election), and whether a new holder may find a record that was stored on some copies but never confirmed (`recoverTail`).

| LOG_DESIGN | seal(m, a), or the election | recoverTail(n, a) | How it refines the store |
|---|---|---|---|
| `PerNodeLogSealed` | When m is none, nothing. Otherwise the takeover first seals m's stream: `store.sealed[m] := true`, and for every other actor b with `store.owner[b] = m`: `e := store.epoch[b] + 1`; `store.epoch[b] := e`; `store.owner[b] := none`; `grantee[b][e] := none`; `grantedAt[b][e] := len(store.log[b])`. m must Acquire each again before it appends (OPEN-1). | Stages nothing. One append to the single-zone store is accepted whole or not at all. | The streams below. `store.log[a]` is a's parts across all streams, in write order (LD-1). The seal is one conditional write, and a sealed stream accepts nothing, which is G-EPOCH for every actor on it. |
| `ZoneFollowers` | Nothing beyond a: each follower keeps each actor's epoch and refuses an older one. | Either stages nothing, or takes one part (a, e2, p, r) of an Append in wire with p = len(store.log[a]) and e2 < epoch[n][a], and stages it only if the step that makes that kind of record would stage the same record on n now: for a `Fire`, StartFire's G-LIVE and G-DUE on clock(n); for an `Apply` or a `Reject`, Receive's G-CP (`adopted[n] >= m.cp`), G-STALE and G-SCHEMA, and the same decision; for a client move, Request's or GotClaim's rule; for any other kernel record, the guard of the step that makes it. It stages it with the same key, fp and op, and with its own epoch, clock, `cp = adopted[n]` and `by = n`. Otherwise it stages nothing. | `store.log[a]` is the records confirmed by enough followers to survive the loss of one node and its disk. StoreReceive is the moment the last needed follower stores it. A takeover reads enough followers that it meets every confirm set, so it finds every confirmed record; it may also find an unconfirmed one, which is recoverTail. |
| `Raft` | An election by n takes every actor on that Raft log at once, as one step AcquireAll(n), taken when up[n] and n is not already Recovering or Holder of them all under their current epochs: for each actor b on it, `old := store.owner[b]`; `e := store.epoch[b] + 1`; `store.epoch[b] := e`; `store.owner[b] := n`; `grantee[b][e] := n`; `grantedAt[b][e] := len(store.log[b])`; `epoch[n][b] := e`; `role[n][b] := Recovering`; `inflight[n][b] := none`; `pend[n][b] := none`. It counts toward MAX_STEALS if some old owner was up and Recovering or Holder. Acquire is not used. S1 and S2 put every actor on one Raft log. | As for `ZoneFollowers`: the new leader may find an entry the old one left on some members. | `store.epoch[a]` is the term. `store.log[a]` is a's committed entries. StoreReceive is the commit by a majority. An inherited entry the new leader does not stage again this way is committed as void, and the fold skips it, which refines "stages nothing". |

**The streams of `PerNodeLogSealed`.** The store keeps `store.streams`: every stream opened, in order, each with its node, a sealed flag and the batches appended to it. A node appends only to its own latest stream, and `store.sealed[n]` is that stream's flag. StoreReceive appends the batch to n's latest stream as well as each part to its actor's log, and refuses the whole batch when `store.sealed[n]`. An Acquire by m while `store.sealed[m]` first opens a new stream for m, with its flag false. So one actor moves between streams when another node takes it, and LD-1 checks that its records keep their order across them.

recoverTail checks the found move again, by the rule of the step that makes it, under the new holder's own state, clock and adopted position, before it stages it. Keeping the old record's `cp` would be wrong: the barrier may already have counted the actor, through the previous owner's ack, and a record decided under the replaced rules would then land after the answer. Recover runs G-ADOPT before it stages anything, so the record checked again is an ordinary move of the new holder.

**FENCE's second value.** Under `RecheckOwnerBeforeReply` the steps change as follows.

```
StoreReceive, for each part (a, e, p, r):     -- accepted when p = len(store.area[a][e]); no epoch check
  append r to store.area[a][e];  putSeq[a][e][p] := seq;  the reply, delivered or lost, as before

Recheck(n, a, p):                             -- a separate step, after the record is stored
  when epoch[n][a] = store.epoch[a] and position p of store.area[a][epoch[n][a]] holds n's record r
  confirmed(n, a, p, r)                       -- only now: answers, message and claim replies, and began
```

The owner of epoch e restores `restore(a)`, then stages `Snap(restore(a))`, carrying that list of records, as the first record of its own area, and serves only once it is stored and rechecked. `restore(a)` is the list in the `Snap` that starts the highest epoch's area that starts with one, followed by the rest of that area. Positions in `restore(a)` are positions in that list. A replaced owner's late records land in its old area: a restore skips them once a later owner's `Snap` is stored, and includes them if the owner after it failed before storing its `Snap`. There is no seal, so BarrierScan counts an actor only through the ack of its current owner, and Barrier answers only after c's holder reads c's epoch record again and finds its own epoch (G-RECHECK). Every property of section 5 that names `store.log[a]` is stated over `restore(a)`, with `putSeq` kept per area. A later owner's `Snap` can drop a stored record that was never answered, so SC-5(a) is replaced as well as SC-2 (section 2.2). BR-1 is expected to fail under this value in two ways. One is the run that breaks SC-2: a restored late record decided under the replaced rules. The other is a change of c that a later `Snap` drops after nodes adopted, acked and counted it. Acks, counts and adopted positions name a change only by its number, so the barrier answers the next change of that number from the old counts, and a node still under the replaced rules commits a move after the answer. Here `fold(load(c)).ver` names a change that no holder of c could have answered after G-FRESH and G-RECHECK (4.1). Reading the version only from a restore that no pending `Snap` can cut would close this second way; it is not taken (section 8, row R-20).

### 4.10 The named checks

A plant is a one-line change to one of these checks. Epochs, positions, node counts and actor counts stay unbounded in the model's types, so that a plant which shows only past a small size can be expressed.

| Check | Where | What it requires | The plant from SPEC that removes or weakens it |
|---|---|---|---|
| G-EPOCH | StoreReceive | each part's epoch is its actor's current epoch | S-CLUSTER-05: accept an epoch older than the current one; S-LOG-06's variant: a backend skips the epoch check |
| G-POS | StoreReceive | each part fills exactly its actor's next position | S-LOG-01: append a move checked at an earlier position |
| G-BUMP | Acquire, AcquireAll | a takeover moves the actor's epoch on | C-11: drop the fencing check from the failover step |
| G-SEAL | Acquire | a takeover fences every actor the design's stream shares | (none in SPEC) a seal that skips the stream's other actors: m's appends for b are then refused forever while b's epoch still names m, which L-2 catches |
| G-DEDUP | valid | a key already in the actor's index is not committed again, for every record but a fire | the S-COMMIT-03 family |
| G-FP | Request, GotClaim | a repeat matches key, action, params and principal | S-COMMIT-03: compare keys without the action |
| G-LIVE | StartFire, valid | the arming is live at the position the fire fills | S-WORK-02: drop the live-arming condition |
| G-DUE | StartFire, recoverTail | the holder's clock has reached the due time | (none in SPEC) |
| G-ACK | confirmed, Sync | a receipt or reply names only a record the store accepted | S-LOG-02: receipt after the local write, before the store accepts |
| G-LOAD | Recover, Load, Sync | serve only after loading the store's snapshot and log | S-CLUSTER-03: report ready before due armings are loaded |
| G-FRESH | Request, GrantClaim, GotClaim | refuse, or answer a conflict, only after the store confirms the view is the log's end under the node's own epoch | S-LOG-01's variant: check against stale memory (L2-064) |
| G-SETTLE | Sync | an append of unknown fate is sent again, never forgotten, while its position is empty | (none in SPEC) forget it, as D64's Sync did |
| G-WAKE | Unload, Load | an actor unloads only when idle; its next due time is kept, and loading it is fair once due or while work for it waits | S-WORK-03: fire only the timers of loaded actors |
| G-CP | stage, Serving, Receive, valid | a move's cp is at least its actor's last cp and its sender's cp | S-VERIFY-02: apply a message before taking up its sender's position |
| G-CONFIRMED | Deliver | a message is sent only from the confirmed view | S-LOG-02: a message before the move is confirmed |
| G-ORDER | Deliver | the next message to a receiver waits for the earlier one's outcome | S-WORK-05: deliver pending intents in any order |
| G-MDEDUP | Receive, valid | a message already decided gets its first decision again, read from its index entry | S-WORK-05's variant: apply a redelivered message without the dedup check |
| G-STALE | Receive, recoverTail | a copy older than MSG_BOUND is dropped | S-WORK-07's variant, made for messages: a resend bound past the window |
| G-SCHEMA | Receive, recoverTail | a message from another app is checked against the receiver's served schema at delivery | S-WORK-06's variant: no schema check after the receiver's new version |
| G-CLAIM | GotClaim, valid | a move that gives a value or spends a use carries a granted claim not abandoned, whose id names that value or use | S-COMMIT-04's variant: check the key in the creating record's own actor; S-POLICY-04's variant: two moves spend one use |
| G-ABANDON | AnswerCheck, valid | abandon only a claim no committed record carries and no live attempt holds | (none in SPEC) a claim released on a timer alone |
| G-RELEASE | SettleClaim, valid | release only a held claim, and only after its actor abandoned it | (none in SPEC) release on the first Check |
| G-ADOPT | Recover, before any part is staged | a new holder stages and serves only after reading the control log, once it holds the actor | S-EVOLVE-03: read the pointer before holding the actor; variant: answer the pointer from a stale control holder's view (4.1); both caught by BR-1 |
| G-DRAIN | Ack, Adopt | ack only when no sent part with an older cp can still land; Adopt clears an in-flight slot only if it holds the part Adopt drops | (none in SPEC) ack on adoption alone; or Adopt clears the slot of every actor whose unsent part it drops, as this text first said, so G-DRAIN misses a newer part already sent, which BR-1 catches (needs Flush) |
| G-BARRIER | BarrierScan, LapseScan, Barrier | every actor's current epoch is acked or sealed, and every node acked or its lease has run out by 2 * SKEW | S-CLUSTER-05's variant: answer while the last node has let its lease lapse but is not fenced; C-11's variant: count only the nodes that replied |
| G-CHANGE | Barrier | the receipt Barrier gives for change v is that of change v's entry in `changes`, read from the control holder's own view with c loaded | (none in SPEC) read the receipt from the dedup index's `Change` entries instead: BR-0 catches another change's receipt once c is loaded from a snapshot past a later change, and L-7 catches a change never answered once its key commits again after its window (S2) |
| G-REVOKE | LapseScan | counting a node past its lease raises its lease record's version, so a renewal sent earlier fails | (none in SPEC) count it lost by a read alone, which BR-2 catches with a late renewal |
| G-LATER | StoreRenew | the lease record keeps the later of its time and the renewal's, so it is never earlier than the lease its node holds | (none in SPEC) write the time the renewal asks for: after a backward Skew two crossing renewals leave the record earlier than the node's lease, which BR-2 catches (needs SKEW ≥ 1) |
| G-LEASE | stage, Serving, GotClaim, AnswerCheck, ReadDecide, ReadAnswer | a node decides and answers only before its lease on its own clock, and answers a read only on a clock read taken after its decision | S-POLICY-04's variant: ReadDecide without the lease check, so a node the barrier counted lost decides a read under a revoked grant after the answer, then catches up, renews and answers it (BR-2). Without the check in stage, LS-1 catches it. |
| G-CATCHUP | Renew | renew after a lapse or a revoke only once caught up | (none in SPEC) |
| G-ONE | Begin, valid | one call in flight per record, a call waiting for its next attempt included | (none in SPEC) overlapping calls (L2-043) |
| G-BEGIN | SendCall | send only an attempt whose Begin is confirmed and which this node began | S-WORK-07: perform the call while the move is still being committed |
| G-KEY | SendCall | every attempt carries the key its commit stored | S-WORK-17's variant: a retry sends a fresh key |
| G-QUERY | Begin | resend after an unknown, or journal `Unsettled` after the last attempt's unknown, only after that attempt's status query was asked and did not say done | S-DOOR-12's variant: resend without asking the status query, which E-6 catches; (none in SPEC) journal `Unsettled` without the last attempt's query, which E-6 catches too |
| G-SNAPCOVER | Compact | compact only behind a durable snapshot and the off-path copy | S-LOG-10: drop a segment before the columnar copy holds it |
| G-RECHECK | Recheck, Barrier (FENCE's second value only) | an answer, reply or send is released only after the node reads the epoch record again, once its record is stored, and finds its own epoch; the barrier's answer only after c's holder reads c's epoch record again and finds its own | (the other design's own rule) skip the re-read, which the replacement of SC-2 catches; in Barrier, a replaced holder of c answers a change that a later `Snap` drops, against the first half of the same promise (argued, not run) |

C-11's size-dependent plant (its example is a quorum of (n + 1) / 2) has a natural form only inside `ZoneFollowers` and `Raft`, which the abstract store hides. As in D64, the plant agent picks this protocol's own kind of bug that only shows past a small bound, for example a barrier scan that skips the last actor only when there are three or more. Plants are chosen by an agent that writes no model (D11). Plants of S-COMMIT-01 (a second append for the timer row; a child created by a later message) are not model plants: each move here is one record by construction, so those belong to C-11's trace check of the program.

**Slices.** Exhaustive and bounded checks run one slice at a time, each with every fault and the steps of 4.1, and name the slice in the label: LOG (one actor b, 4.1, 4.2, 4.7: the D64 trial plus compaction and unloading), MSG (b, g, and c with CHANGES = 1; 4.3, `Change` and 4.7's Snapshot), CLAIM (g, b and reg, and c for a grant use, 4.4), BARRIER (c and b, 4.5 and 4.7's Snapshot), CALL (b and DESTS, 4.6). A slice result covers only the properties its steps can break.

A slice's own size is 2 nodes, the slice's actors, a fixed workload of at most 2 client requests named with the result (for example MSG: k1 and k2, both `Send(C, Arm(C, 1))` on b), SKEW 0 except in BARRIER's read-half check and MSG's window check, MAX_TIME 2, and one crash, one steal and one drop. An S2 slice keeps the S2 constants its actors use. Two cuts are sound, and each is named in the label. A slice that is not about failover may start with n1 already Holder of every actor, loaded and with a lease, since the protocol's own initial state reaches that state. From such a start, Receive's G-CP holds back a receiver only once g is taken over, before the change commits, by a node that does not hold b, since a node adopts a change for every actor it holds. Under Raft one leader holds every actor of S1 and S2, so a plant of that G-CP is caught only under the other two designs. And under MAX_BATCH = 1 stage may send its Append itself, with no Flush. No part then waits in an outbox, so this cut hides every run in which Adopt drops an unsent part, at MAX_BATCH 1 too, since Flush can leave an older part of an actor waiting. A check of Adopt, G-DRAIN or BR-1 does not use this cut. A case whose shortest run is longer than the D64 trial reached at that size (about 8 steps for Quint, about 40 for Stateright) goes to the inductive check or to Stateright only, and the model writer counts those lengths.

## 5. Properties

Each property is a state invariant over the state and the ghost state, except where it says otherwise. "Safety core" is the part that must be proven by an inductive invariant, for every size: every value of the protocol constants, and runs of any length. The other safety properties are proven where the language manages it, and otherwise checked to a stated size. Liveness is checked to a stated size, or proven, and always with the fairness it assumes. Unless a property says otherwise, it holds for every value of LOG_DESIGN and for v2's value of every named choice.

### 5.1 Safety core, for every actor a

These are D64's SC-1 to SC-5, now per actor, with compaction added, as C-11 and S-CLUSTER-05 ask.

**SC-1 OneHolderPerEpoch** (S-CLUSTER-05, C-11)
(a) Two different nodes that are both Recovering or Holder for a never have the same epoch for a.
(b) Every record in `store.log[a]` was sent by the node its epoch was granted to: `store.log[a][j].by = grantee[a][store.log[a][j].epoch]`. An epoch made by a seal is granted to no one, and no record carries it.

**SC-2 CommitOnlyUnderCurrentEpoch** (S-CLUSTER-05, S-WORK-02, S-LOG-01)
For every position j of a's log, `grantedAt[a][store.log[a][j].epoch] <= j`, and for every granted epoch e with `grantedAt[a][e] <= j`, `store.log[a][j].epoch >= e`. So each move and each fire commits under the epoch that was current when its position was filled.

**SC-3 OneCommitPerMove** (S-COMMIT-01, S-COMMIT-03, S-CLUSTER-05)
If positions i < j of a's log hold records with one key, then `store.log[a][j].at >= store.log[a][i].at + WINDOW`. With WINDOW none, no two positions share a key. This covers client moves, fires, message decisions, outcomes, claims and call steps alike. It is stated over stored times only, so it rests on no clock: a repeat after the window may apply again, as SPEC says plainly.

**SC-4 OneFirePerArming** (S-WORK-02, S-CLUSTER-05)
Every `Fire(i, _)` at position j of a's log has `i in fold(store.log[a][0..j)).live`. So no arming fires twice, and none fires after it was cancelled. This holds with no help from the dedup index.

**SC-5 NoLostConfirmedMove** (S-LOG-02, S-CLUSTER-05, B-01)
(a) Each step's `store.log[a]` extends the previous step's. As a state invariant: the same, over a ghost set of accepted (actor, position, record) triples.
(b) Every receipt, message reply, granted claim and abandoned answer names an accepted record. For every `Receipt(a, k, f, p)`, `p < len(store.log[a])` and `store.log[a][p].key = k`; and likewise for each `MsgReply`, `ClaimAns(ck, granted)` and `CheckAns(ck, abandoned)` that any node sent.

**SC-6 CompactionKeepsFacts** (S-LOG-10, C-11)
`store.base[a] <= store.snapPos[a] <= len(store.log[a])`, `store.base[a] <= len(store.copy[a])`, `store.copy[a]` is a prefix of `store.log[a]`, and `store.snapState[a] = fold(store.log[a][0..store.snapPos[a]))`. So every load gives the state of the whole log, and every confirmed move stays readable: its state from the snapshot and the log after it, and its history from the copy and the log after the compacted prefix.

Under FENCE = `RecheckOwnerBeforeReply`, every property here and in 5.2 that names `store.log[a]` is stated over `restore(a)`, and SC-2 and SC-5(a) are replaced as section 2.2 says.

### 5.2 Other safety

**S-1 CheckedAtItsPosition** (S-LOG-01, S-COMMIT-01)
(a) Every record is valid at the exact prefix it extends: `valid(fold(store.log[a][0..j)), store.log[a][j])`.
(b) A group changes atomically. In every prefix of g's log, if C is open then P's `Spawn` record is in it, and C's timer was armed by that same record. This is true by the fold's definition. It is kept as a check that the model's fold matches the app, and no protocol plant can break it.
(c) Every `Refused(a, k, f, op, L, t, v)` is true of a's first L records: k is not in `fold(store.log[a][0..L)).seen` unexpired at t, and `allowed(fold(store.log[a][0..L)), op, v)` is false, ignoring the claim part.
Part (a) implies SC-3 and SC-4, since valid checks the key of every record but a fire, so a proof of the core will likely prove it on the way.

**S-2 FirstReceipt** (S-COMMIT-03, S-COMMIT-04)
(a) For every `Receipt(a, k, f, p)`, `store.log[a][p].fp = f`.
(b) For every `Conflict(a, k, f, different)`, a's log holds key k with a fingerprint other than f.
(c) For receipts of one key of one actor at positions p1 < p2, `store.log[a][p2].at >= store.log[a][p1].at + WINDOW`. With WINDOW none, all receipts for one key name one position.
(d) Every `ClaimAns(ck, taken(a2, _))` was sent while the holder actor's log held a claim or binding for a2 on that slot, and a2 is the claiming actor only if that log bound the slot to a2.
(e) For every `Conflict(a, k, f, exists x)`, x is not absent in `fold(store.log[a])`.
(f) Every `Conflict(a, k, f, held by a2)` was answered while a's log held no record with key k, unexpired at the answering node's clock. So a repeat gets Request's answer, the first receipt or a `different` conflict, and never a claim's conflict.

**S-3 ViewsAreConfirmed** (S-LOG-02)
Every node's view and disk of every actor are confirmed: the snapshot's state is `fold(store.log[a][0..j0))` for its position j0, and its records are `store.log[a]` from j0 on.

**S-4 RecoveredBeforeServe** (S-CLUSTER-03, S-CLUSTER-05, S-EVOLVE-03)
For every n with up[n], `role[n][a] = Holder`, `loaded[n][a]` and `epoch[n][a] = store.epoch[a]`: every position j of a's log whose record has an earlier epoch has `j < len(view[n][a])`, so its live armings, pending messages, pending calls and claims come from that view; `adopted[n] >= fold(view[n][a]).cp`; and `adopted[n]` is at least the number of changes confirmed when n became Holder of a.

**S-5 FireNotEarly** (S-WORK-02)
For a `Fire(i, _)` at position j of a's log, where i was armed with due time T: (a) `store.log[a][j].at >= T`; (b) `putAt[a][j] >= T - SKEW`. Part (b) assumes every clock stays within SKEW of true time.

**S-6 BatchWhole** (S-LOG-01, DIFF-04)
Every StoreReceive step appends every part of its Append, or none of them. As a state invariant: the same, over a ghost set of (Append, parts appended by that Append). G-SETTLE's resend of one part alone is a new Append, and is allowed.

**LD-1 StreamsKeepOrder** (S-CLUSTER-05; `PerNodeLogSealed` only)
For every actor a, a's parts across all streams, in write order, equal `store.log[a]`.

**LS-1 DecidedUnderLease** (S-POLICY-04, S-EVOLVE-03)
Every record in every log has `leased`: it was staged while `clock(by) < lease[by].L`. It reads only each node's own clock; what it means in true time rests on SKEW.

**M-1 MessageOnce** (S-WORK-05, S-WORK-06, S-CLUSTER-05)
Each message has at most one decision (`Apply` or `Reject`) in its receiver's log. With WINDOW none this follows from SC-3 and needs no clock. With a finite WINDOW it assumes every clock within SKEW and MSG_BOUND + 2 * SKEW < WINDOW.

**M-2 MessageOrder** (S-WORK-05, S-WORK-06)
If a's log holds message m1 before m2, both to the same receiver, and both are decided there, then m1's decision comes first in the receiver's log.

**M-3 OutcomeTrue** (S-WORK-05, S-WORK-09)
An `Outcome(m, applied)` in the sender's log means `Apply(m)` is in the receiver's log, and `Outcome(m, refused)` means `Reject(m)` is. `Outcome(m, refused)` applies m's declared rejection path, if it has one, in that same record. Each message has at most one outcome in its sender's log.

**M-4 MessageAfterConfirm** (S-LOG-02)
Every `Msg(m)` ever in the wire, and every decision of m, comes from a commit in m's sender's log.

**M-5 ControlPositionsForward** (S-VERIFY-02, S-EVOLVE-10)
Along each actor's log, `cp` never decreases. Every decision of a message from an actor of the same app has `cp >= m.cp`.

**M-6 SchemaAtDelivery** (S-WORK-06)
Every `Apply(m)` at o has `accepts(its cp, m.op)`: o's served schema, at the version its holder read when it decided m, accepted it.

**U-1 OneRecordPerValue** (S-COMMIT-04)
At most one record, over all actors' logs, is open with value u. Whenever a record x is open with u, reg's `hold[u]` names the claim x's create carries and x's actor.

**U-2 OneSpendPerUse** (S-POLICY-04)
At most one `Spend` commits for each grant use, over all actors' logs.

**U-3 ClaimBeforeCommit** (S-COMMIT-04)
Every record that carries a claim ck in actor a has a `putSeq` greater than that of `Claim(ck, a, s)` in its holder actor's log, where s is the value the record gives or the use it spends, and no `Abandon(ck)` comes before it in a's log.

**U-4 ReleaseOnlyRuledOut** (S-COMMIT-04)
For every `Release(ck)` in a holder actor's log, `Abandon(ck)` is in the claiming actor's log and no record there carries ck.

**BR-0 ChangeAnsweredByBarrier** (S-POLICY-04, S-CLUSTER-01)
Every Receipt naming the record of change v is given by a Barrier step that also answers `ChangeAnswered(v)`: the two answers carry one seq.

**BR-1 BarrierMoves** (S-CLUSTER-01, S-POLICY-04, S-EVOLVE-03, S-CLUSTER-05)
For every change v answered, every actor a of the app and every position j with `putSeq[a][j] > answeredSeq[v]`: `store.log[a][j].cp >= v`. And every `Refused(a, _, _, _, _, _, w)` answered after `answeredSeq[v]` has `w >= v`. This rests on no clock: the moves on fences and the ack rule, the refusals on G-FRESH and the ack rule. It covers a holder that paused past its lease and still believes it holds the actor.

**BR-2 BarrierReads** (S-POLICY-04, S-CLUSTER-01)
For every change v answered, every `Read(a, n, w, L, d)` with `d > answeredSeq[v]` has `w >= v`: a change applies to every read decided after it is answered. A read decided before the answer may be answered after it, under the version it was decided under. This assumes every clock within SKEW.

**E-1 CallAfterConfirm** (S-WORK-07, S-LOG-02)
Every request in `sends[d][key]` was sent by a node n, at a seq greater than the `putSeq` of n's own `Begin(q, j)` in the log of q's actor, and q's `Call` move is in that log. So no call goes out for a move that was not confirmed.

**E-2 StoredKey** (S-WORK-07, S-COMMIT-03)
Every request for call q carries the key stored in q's `Call` record.

**E-3 OneInFlightPerRecord** (S-WORK-07)
In no prefix of any actor's log are two calls of one record in flight.

**E-4 AtMostOnceDestination** (S-DOOR-12, S-WORK-07)
For an at-most-once destination d1, each key has at most one entry in `sends[d1][key]`. A client's repeat of a `Call` move after its window commits a new call at a new position, with a new key (3.2), so it adds no second entry under the first key; SPEC lets such a repeat apply again (S-COMMIT-03). That is argued: no model has run calls with a finite WINDOW.

**E-5 CallOutcomeTrue** (S-WORK-07, S-WORK-09)
Each call has at most one final outcome (`answered`, `failed` or `unknown`) in its actor's log, and a final outcome stays final. `answered` comes only from a `CallAns` or a `StatusAns(done)` for its key, and `unknown` from an End or from an `Unsettled(q)`.

**E-6 QueryBeforeResend** (S-DOOR-12, S-WORK-07)
For a destination with a status query, every `Begin(q, j)` with j > 1 that follows `End(q, j - 1, unknown)` has a `putSeq` greater than the seq of a `StatusReq(d, key, j - 1)` in `sends[d][key]`. If d is not at most once, no `End(q, j, unknown)` leaves its call `unknown`, and every `Unsettled(q)` has a `putSeq` greater than the seq of a `StatusReq(d, key, CALL_TRIES)` in `sends[d][key]`. So an unknown outcome is put to the status query before any resend and, at a destination that is not at most once, before the call ends unknown.

### 5.3 Liveness and its fairness

These are the assumptions. Each liveness property names the ones it uses.

- **A-1 Faults stop** (the lease assumption). From some point on, no Crash, Restart, LoseDisk, Drop, lost reply, Skew or DeployOther happens. At least one node is up. Every up node's renewal lands, and its reply is delivered, before its lease runs out on its own clock. Acquire of an actor runs only while its owner is down, a Follower or none. In a bounded check the fault bounds make this true of every run.
- **A-2 Weak fairness** applies to each of these:
  - Acquire of an actor by some up node, or AcquireAll under Raft, while its owner is down, a Follower or none (TAKEOVER = `WhenOwnerLost`; the second value is in section 2.2).
  - Recover, Flush, Adopt, Ack, Renew, StoreRenew with the reply delivered, BarrierScan, LapseScan, Barrier, ReadAnswer, and StoreReceive with the reply delivered.
  - Sync of (n, a), while n holds a and an append's fate is unknown or its view is behind.
  - Load of (n, a), while n is Holder of a and a is unloaded: once `clock(n) >= due[n][a]`, while a request for a is retried, or while a `Msg`, `MsgReply`, `ClaimReq`, `ClaimAns`, `Check`, `CheckAns`, `CallAns` or `StatusAns` for a is in the wire.
  - Every kernel step of 4.3, 4.4 and 4.6 that is enabled while A-1 holds, and Perform and AnswerStatus with an answer.
  - Tick, up to its bound in checks.
- **A-3 Strong fairness** applies to Request for a request its client keeps retrying, and to StartFire, Deliver, Receive, ReceiveReply, EndUnknown, GrantClaim, GotClaim, SettleClaim, AnswerCheck, Begin, EndCall and GotStatus, which a busy holder enables and disables on and off.

**L-1 FailoverServes** (S-CLUSTER-05, S-CLUSTER-03). Assumes A-1 and A-2. For every actor, eventually and from then on always, some up node is Holder of it under its current epoch.

**L-2 RetryAnswered** (S-COMMIT-03, S-LOG-02, S-COMMIT-04). Assumes A-1, A-2 and A-3. A request its client retries with the same key until answered eventually gets a Receipt, a Conflict or a Refused answer, a create that needs a claim included.

**L-3 DueArmingFires** (S-WORK-02, S-WORK-03). Assumes A-1, A-2 and A-3. Every live arming eventually stops being live, also while its actor is unloaded. In bounded checks every due time is at most MAX_TIME - SKEW.

**L-4 MessageEnds** (S-WORK-05, S-WORK-06, S-WORK-09). Assumes A-1, A-2 and A-3. Every message in a confirmed commit eventually has an outcome in its sender's log: applied, refused, or unknown after its bound.

**L-5 CallEnds** (S-WORK-07, S-WORK-09). Assumes A-1, A-2 and A-3. Every call eventually ends `answered`, `failed` or `unknown` in its actor's log. At a destination with a status query that is not at most once, a call whose attempt CALL_TRIES ended unknown ends only once that attempt's status query has an answer or has timed out, by `Settle(q)` or `Unsettled(q)`; A-2 and A-3 already cover Query, QueryTimeout, AnswerStatus, GotStatus and Begin.

**L-6 ClaimSettles** (S-COMMIT-04, S-POLICY-04). Assumes A-1, A-2 and A-3. Every claim is eventually bound to a committed record or released.

**L-7 ChangeAnswered** (S-CLUSTER-01, S-EVOLVE-03). Assumes A-1 and A-2. Every confirmed change is eventually answered.

**L-8 FreeValueCommits** (S-COMMIT-04). Assumes A-1, A-2 and A-3. A create of an absent record that gives u, which its client retries until answered, while no record of another actor claims or holds u, ends in a Receipt.

**L-9 GivenUpValueFreed** (S-COMMIT-04). Assumes A-1, A-2 and A-3. Every value a committed `Close` gives up is eventually free of the claim that the record's create carried, unless the `Close`'s `GiveUp` ended `unknown` (L-4). With MSG_BOUND none, no `GiveUp` ends `unknown`. With a finite MSG_BOUND, a `GiveUp` can end `unknown` unapplied when reg could not apply it for the whole bound, and its value then stays held for good (argued, not checked; section 8, row R-16).

In bounded checks, requests and faults happen only while `now <= MAX_TIME`, and Tick runs on to MAX_TIME + max(LEASE, MSG_BOUND) + 4 * SKEW, and further while a pending message needs it (2.1). That leaves room for the barrier's and EndUnknown's clock waits after the last fault, a message that recoverTail commits after MAX_TIME included. CALL_TRIES attempts need no time.

Bounded liveness is checked as quiescence, as the D64 Stateright check did. Once every fault and request counter is spent, the steps no property needs are bounded or off: Skew, Unload, Snapshot, Ship, Compact, and Renew while the lease is still valid. Then every state with no enabled step must have no pending message, no call that has not ended, no claimed slot, no live arming due by MAX_TIME - SKEW, no unanswered change, nothing in flight and no `pend`. The temporal forms with A-1 to A-3 are for proofs.

### 5.4 Facts a proof will likely need

This list is a hint, not part of the contract.

1. Each actor's log only grows, by records at its end.
2. S-3: every view and disk is confirmed.
3. For every part (a, e, p, r) in the wire, in an outbox or in flight: `p <= len(store.log[a])`; r is valid at `fold(store.log[a][0..p))`; `r.epoch = e`; `grantee[a][e]` is the node that built it; and `grantedAt[a][e] <= p`.
4. A node that is Recovering or Holder for a has `grantee[a][epoch[n][a]] = n` and `epoch[n][a] <= store.epoch[a]`.
5. The granted epochs of a are exactly 1 to `store.epoch[a]`, each granted to a node or to no one (a seal), and `grantedAt[a]` never decreases.
6. Every answer is true of the current logs, as SC-5(b), S-1(c) and S-2 state.
7. If `AdoptAck(n, v, H)` is in the wire with (a, e) in H and `e = store.epoch[a]`, then every part for a under e at a position not yet filled has `cp >= v`, and every record n can still stage for a under e has `cp >= v`. Every part in `outbox[n]` has `cp >= adopted[n]`.
8. Once change v is in the control log, every node that becomes Holder of an actor afterwards has `adopted >= v`, and so does every part it stages while Recovering (G-ADOPT).
9. For the value u: if reg's `hold[u]` is free, every record in any log that carries a claim on u is closed, or its claim was abandoned before it could commit; if `hold[u]` names ck, no other claim on u is carried by an open record.
10. While `out[m]` is pending in the sender's log, each decision of m in the receiver's log is at the position its dedup index names.
11. Every (q, j) in `began[n]` or `called[n]` has n's `Begin(q, j)` in the log of q's actor, and each Begin is sent at most once.
12. `store.lease[n] >= lease[n].L` for every node n (G-LATER); and a node in `lapsed[m][v]` has a lease record version no node knows as its own.

Fact 3 carries most of the weight, as in D64. Fact 7 carries the barrier.

## 6. How results are labelled

These are D64's rules, unchanged, with additions for this model.

- **"proven"** means the result holds for every value of the protocol constants and for runs of any length.
- **"checked to S1"** (or "checked to S2", or the exact constants run) means anything less. A check that shows an invariant inductive for fixed constant values is labelled "checked to <size>, any run length". It is not a proof for any size. Never call a bounded check a proof.
- Every liveness result names the fairness assumptions it used, A-1 to A-3, or says it was checked as quiescence.
- Every plant result names the property that caught it and the label of that result.
- Added: every result names the LOG_DESIGN value it ran with, and every named choice set to its second value. A result with none named ran v2's design.
- Added: every result run on one slice (4.10) names the slice and the cuts it used, every S2 result is a slice result, and every result that assumes clocks within SKEW (S-5(b), M-1 with a finite WINDOW, BR-2) says so.
- Added: each property has a witness, a state the check must report reached, from the table below. A result whose witness was not reached is labelled "vacuous at <size>".

| Property | Witness the check must reach |
|---|---|
| SC-1, SC-2, S-4 | two nodes are Recovering or Holder for one actor at once, and the older one's append is refused |
| SC-3, S-2(a) to (c) | a repeat of a committed key reaches a holder that took over |
| SC-4, S-5 | a live arming with a `Fire` in flight when its holder is replaced; a fire by a node whose clock is behind |
| SC-5 | a receipt answered, then a takeover |
| SC-6 | a load from a snapshot at a position above 0, after a Compact; a Sync of a part that landed below the compacted prefix |
| S-1(c) | a `Refused` answer |
| S-2(d) to S-2(f) | a `ClaimAns(_, taken(_, _))`, and a `taken(a)` to the actor a whose own record bound the slot; a `Conflict(_, _, _, exists _)`; GotClaim's `taken` branch reached for a key already in a's log (needs a crash and a steal) |
| S-6 | an Append with two parts refused (needs MAX_BATCH ≥ 2: vacuous at S1) |
| LD-1 | one actor's records on two streams (`PerNodeLogSealed`) |
| LS-1 | a node whose lease ran out while it is still Holder |
| M-1 | a second copy of m received after m was decided, and, with snapshots, one answered by a holder whose view's snapshot is past the decision; at S2, a copy received after the receiver's key could expire, and a `Send` whose key commits again after its window |
| M-2, M-3 | two messages from one sender to one receiver, both decided; an `Outcome(m, refused)` that applies `Bounced`; at S2, a message applied after one lost reply |
| M-5 | a message from a commit with cp 1, to an actor of the same app, decided there |
| M-6 | a DeployOther between a `Ping`'s commit and its decision (S2 only) |
| U-1, U-3, U-4 | a claim released after an `Abandon` and then granted to another actor |
| U-2 | two `Spend` requests on two actors for one use (needs GRANT_USES ≥ 1: vacuous at S1); and, for U-2 and U-3's slot, one key retried with another use at the same epoch and position after GotClaim refused or answered its first (needs GRANT_USES ≥ 2: vacuous at S1 and S2) |
| BR-0 | a repeat of a `Change` before its barrier answer; at S2, a Barrier after c is loaded from a snapshot past a later change, and a Barrier for a change whose key has since committed again after its window |
| BR-1 | a record put after `answeredSeq[1]` for an actor whose owner at the answer was not the node that acked it; and an Adopt that removes an older unsent part of an actor whose in-flight slot holds a newer part already sent (needs Flush) |
| BR-2 | a read decided after `answeredSeq[1]` by a node in `lapsed[_][1]`, once it has caught up and renewed |
| E-1, E-2 | an attempt sent by a node that then loses the actor |
| E-3 | two `Call` records of one record in one log (needs three keys on one actor: vacuous at S1 unless the CALL slice runs KEYS {k1, k2, k3}) |
| E-4 | an unknown End at d1 (S2 only) |
| E-5, L-5 | a call that ends `answered` after a retry; at S2, also a call that ends by `Unsettled(q)` |
| E-6 | a `Begin(q, 2)` after a status query; and a `Settle(q)` and an `Unsettled(q)`, each after the status query of attempt CALL_TRIES (S2 only) |
| L-1 to L-9 | a run with a crash or a steal in which the property's ending is reached |
| L-4 (ZoneFollowers, Raft) | also, a `Send` that recoverTail stages after MAX_TIME, which then ends |

## 7. Out of scope

These stay out of the kernel model. Each item names the route that checks it.

- Latency, write cost and throughput, among them Sesh's target of a p99 commit time near 50 ms: budgets B-02 and B-03, measured in the log experiment (D25 and D29) and the simulator.
- The store's own durability and replication, and a backend's epoch check: S-LOG-06's conformance kit (dst). The model assumes what the kit proves.
- How the three log designs work inside, beyond seal, recoverTail and the per-node streams of section 4.9: the log experiment, with each design's own model if the trial keeps more than one (C-11 keeps a backend configurable only while the kernel model covers its log design).
- What a commit record stores and the one log schema: S-LOG-04 (structure) and B-02. To the model a record is its fields.
- Not-found on an absent id and other meanings of a step: S-COMMIT-04's QA check.
- Answers of unknown and failed to a client, and the read-back before them: S-COMMIT-02 (dst). The model answers only receipts, conflicts, refusals and reads.
- Rules across actors: proven at admission (S-VERIFY-03, S-WORK-12), on top of the delivery rules this model proves.
- Reads beyond what a `Read` answer names, views over many actors and query views: S-LOG-03, S-READ-02 and S-READ-04 (dst), and B-06.
- Waits and streams: S-WORK-04 and S-READ-06 (dst).
- Authorization, the authorizer and policy: S-AUTH-04 (structure), S-AUTH-02 and S-READ-02 (dst). The model keeps only `allowed(S, op, v)` and the version it ran under.
- Converters, Quarantine and version compatibility: admission's evolution proof (S-EVOLVE-02) and S-EVOLVE-15 (dst). To the model a deploy is one change.
- Workflows: S-WORK-08 (structure). Here a workflow is only moves, timers and messages.
- Failover timing and planned handoff: B-11. Lease timing enters the model only as A-1 and as the barrier's read half.
- Placement and joining the cluster: S-CLUSTER-01's simulator check. Any node may claim any actor here.
- Tenants: S-TENANT-01 (structure) and S-TENANT-07 (dst). The model has one tenant.
- A platform-log change's barrier across a tenant's apps (S-POLICY-04): the same protocol, with every actor of the tenant's apps in place of every actor of the app.
- Overload, budgets, limits and the chain bound: S-TENANT-03, S-TENANT-04 and S-WORK-16 (dst).
- The app model and module calls: S-IR-01 (structure) and S-MODULE-09 (runtime). Here each move is a single checked step, however it was written.
- The hash chain: S-LOG-07's QA check.
- How the model itself is checked: C-11 and section 6.
- Size of one actor: budgets B-08 and B-14.
- Backups and restores: S-LOG-12 (dst). Erasure: S-LOG-08 (dst).
- Backoff timing and a destination's key window: S-WORK-07 and S-DOOR-12 (dst, with the 31-day plant). The model counts attempts only.
- Pipelined appends beyond one part in flight per actor: B-03 and dst.
- Stuck-work moves (retry, cancel, fail): S-WORK-17 (dst). They are ordinary moves, so this model's properties already range over them.
- Refusal counts, pending decisions and the app's approver: S-OBSERVE-07, S-POLICY-06 and S-POLICY-10 (dst).
- Inbound webhooks: S-DOOR-05 (dst).
- Cron: S-WORK-10 (structure and dst).
- Platform logs: S-LOG-11 makes each one the log of one kernel-run actor under these rules, so this model covers their protocol; their content is dst.
- The other app's own barrier and actors: this protocol again. o stands for all of them.
- A start-time probe of the store: outside the model (OPEN-3).

## 8. Rows for prep/SETTLED.md

These settle OPEN-1 to OPEN-7 with the simplest choice consistent with SPEC and the rulings, and add the readings this protocol needed. Each is for the builder to add to prep/SETTLED.md, 30 October, where Sesh can reverse it. R-12 to R-23, and the changes to OPEN-2, OPEN-6, R-7, R-8 and R-10, come from the small models, the Verus proof and the review of 1 November (section 9); they belong under a 1 November heading there.

| Item | Settled as | Because |
|---|---|---|
| OPEN-1 A node that takes back an actor it held (S-CLUSTER-05) | Every claim raises the actor's epoch, a node's own reclaim included. | One rule for every claim, as D64's Acquire. It also fences the node's own appends from before a crash or a lost lease, which it can no longer track. |
| OPEN-2 Unloading an idle actor (S-CLUSTER-06, S-WORK-03) | A node unloads an actor only when it has nothing pending but its armings: no pending message, no call that has not ended, no claim waiting. It stays its holder and keeps only its next due time. The control actor is never unloaded, since the barrier reads its loaded view. | Unloading is memory only and changes no safety property. Keeping the holder means an actor with a live arming always has one, which S-WORK-03 needs, and the next request needs no takeover. Unloading with work pending would leave that work waiting for a load nothing asks for. With the control actor unloaded, nothing loads it again while a change waits for its barrier, so the change is never answered (L-7; review of 1 November, argued). No safety property needs the clause: the Verus proof of R-19's repair holds with it removed (section 9). That clause is for Sesh to confirm or reverse. |
| OPEN-3 Testing the store's conditional writes at start (S-LOG-06, S-CLUSTER-02) | No test at start. The conformance kit tests every backend in the checks. | A start writes nothing (S-CLUSTER-02), and the kit already refuses a backend that cannot fence. A second test would add a write and prove nothing more. |
| OPEN-4 Whether the epoch belongs to the actor or to the log (S-CLUSTER-05, section 4) | Each actor has its own epoch, and every claim raises it. A seal of a per-node log, or a Raft election, raises the epoch of every actor on that log at once; a seal grants the new epochs to no one, and an election grants them all to the new leader. | S-CLUSTER-05 is stated per actor. Treating a seal or an election as an epoch move per actor keeps one fencing rule, G-EPOCH, for all three designs. |
| OPEN-5 Where the next due time of an unloaded actor is kept (S-WORK-03, S-CLUSTER-06) | Each commit stores its actor's next due time. The holder keeps it for every unloaded actor it holds. A node that takes over a lost node's actors reads each one's next due time from the newest commit of that actor. How the cluster lists a lost node's actors is the log design's: a per-node stream lists them; for followers and Raft the log experiment states it. No separate wake index. | No second write before an answer, and no scan. An actor with a live arming always has a holder (OPEN-2), and lost nodes' actors are moved to running nodes (S-CLUSTER-01), so a due time is never left with no one to fire it. |
| OPEN-6 Whether a create claims its key before it commits (S-COMMIT-04) | Claim first, then create. The claim id is a digest of the claiming actor, key, holder actor, slot, epoch and position, so a resend is the same claim, a new attempt is a new one, and a grant for one slot is never taken for a move on another. A claim that waits is put to its actor by the holder actor (the registry, or the control actor for a grant use). Once no live attempt holds the claim, that actor answers "bound" if a record carries the claim, or else commits `Abandon(ck)`, after which no record carrying it is valid there. Only then does the holder actor release the value. A second claim by the same actor waits until its first is settled. A value a record gives up is released by a message after that commit. Grant uses claim from the control actor the same way. | SPEC says a claim is released only once its move can no longer commit. Writing that decision into the claiming actor's own log is what makes it final, with no clock and no new mechanism: it is one more kernel move and one more message. The id names its slot because otherwise a client's retry of one key with another value or use, at the same epoch and position, takes the old grant, and one use can be spent twice (the Verus proof's finding F10; the claims small model fails U-2 and U-3 without the slot and holds them with it, at one size, safety only, section 9; SPEC S-COMMIT-04 and S-POLICY-04 win). The other way is that `ClaimAns` names the slot and GotClaim checks it against its pending move. For Sesh to confirm or reverse. SETTLED's row 'Claim before create' (prep/SETTLED.md:292) needs the same change. |
| OPEN-7 Order of due timers (S-WORK-02, S-WORK-12) | Due armings fire in any order (TIMER_ORDER). | Each fire is checked against the state its own position gives, and admission treats each fire as its own later move. No property needs deadline order. |
| R-1 A message the receiver refuses (S-WORK-05, S-TENANT-04) | The receiver commits a refusal as a record holding the message's key, with no other change, as it commits an application (MSG_REFUSAL). | Otherwise a delayed copy of a refused message could apply after the sender had journaled "refused". The 30 October row on limit refusals already records a refused message in the receiving actor's log. |
| R-2 Copies past the resend bound (S-WORK-05, S-WORK-06) | The receiver drops a copy of a message whose commit time is more than the resend bound ago on its clock, with no answer. The sender journals "unknown" only after the bound plus twice the clock skew. The bound is more than twice the skew, and the bound plus twice the skew is less than the dedup window. | The network can delay a copy past any resend bound, and SPEC bounds redelivery so that no copy outlives the receiver's dedup window. A bound of twice the skew or less would let a receiver whose clock runs ahead drop every copy. This is the one place a message's at-most-once rests on the stated skew, as SPEC says plainly. |
| R-3 Message order (S-WORK-05, S-WORK-06) | A sender's holder sends a receiver its next message only once the earlier one's outcome is in the sender's log. | It keeps the sender's log order through resends and failovers with no sequence numbers. Its cost is one round trip per message between one pair of actors, shown with B-03. |
| R-4 How the barrier knows the nodes (S-CLUSTER-01, S-POLICY-04) | A node acks a change with the position it adopted and the (actor, epoch) pairs it holds, once none of its sent appends under an older position can still land. The control actor's holder counts each actor whose current epoch is acked or sealed. For reads it also waits until every node that has not acked is past its lease by twice the skew on its own clock, and revokes that lease (R-11). A node renews a lapsed or revoked lease only once it has adopted every change committed. | This is the form the 30 October row leaves to the model. Counting per actor epoch rests on fences, not clocks, so a holder that paused past its lease cannot commit under the old rules after the answer. Only the read half uses clocks, as SPEC says. |
| R-5 An append of unknown fate (S-COMMIT-02, S-LOG-02) | A holder sends an append of unknown fate again, unchanged, until its position is filled or its epoch is lost, and sends nothing else for that actor meanwhile. | SPEC already reads the log back before answering. Never forgetting the append is what lets the holder say that no older append of its own can still land, which the barrier needs. |
| R-6 A record found on some copies but never confirmed (S-LOG-01, followers and Raft) | A new holder that finds one stages it again only if the step that makes that kind of record would stage the same record now, under its own state, clock and adopted position, and only after it has read the control log. Otherwise it stages nothing, and Raft commits the inherited entry as void. | A record decided under rules a change has since replaced must not land after the change is answered, and an inherited fire or message decision must still meet its own step's checks. |
| R-7 Outside-call attempts (S-WORK-07, S-DOOR-12) | Each attempt is journaled when it starts and when it ends. Only the node that journaled the start sends it, once. A new holder that finds a start with no end journals it as unknown. | "Each attempt journaled" then also bounds sends: a replaced holder sends at most the attempt it journaled, and an at-most-once destination gets at most one request. This reads S-WORK-07's "current log holder" as the holder that journaled the start, since no fence can stop a stalled holder's send. The calls small model's F1 (1 November) confirms this reading: that one late send can come after the new holder's status query reported done, and R-22 keeps it. |
| R-8 A message that ends unknown while its receiver serves (S-WORK-05) | The receiver answers each copy of a message from its log, and the sender's resends within the bound carry the outcome back. Each message's bound runs from its own commit. Its sender's holder sends it only within the bound, and only once the earlier messages to the same receiver have outcomes (G-ORDER). So inside one app a message also ends unknown while its receiver serves, in three cases: every reply after the last resend is lost, although its receiver decided it; its sender's holder does not send it within the bound; or earlier messages to the same receiver use the bound up, so it is never sent. These are kept and documented (way (a)). | S-WORK-05 says that inside one app a message ends unknown only if its receiver cannot apply it for the whole bound. With a bound of days, the last two cases need a stuck holder, or one lost reply and then a burst of messages to one receiver. The other way (b) starts each message's bound at the head of its receiver's queue, `h(m) = max(m.at, the latest at of the Outcome records of the earlier messages to that receiver)`, which every holder computes from its log. Copies carry h(m), and Deliver's bound, G-STALE and EndUnknown read it in place of m.at. It closes the third case, at the cost of one time field per copy and a time to unknown that grows with the queue. SETTLED's rows 'Messages between actors of an app' (prep/SETTLED.md:249) and 'A message whose last reply is lost' (prep/SETTLED.md:303) need these cases. For Sesh to confirm (a) or choose (b). |
| R-9 Registry actor granularity (S-COMMIT-04, section 0) | One registry actor per unique key of a record type, whose hold is a map from value to claim. SPEC and SETTLED's row 'Registry actor granularity' (prep/SETTLED.md:238) agree on this; that row replaced the first per-value reading. | No conflict remains. |
| R-10 A move in flight when its node adopts a change (section 0, S-POLICY-04) | A part built but not yet sent is dropped when its node adopts a change, and its step runs again under the change. The node's in-flight slot for that actor is cleared only if it holds the dropped part. A part already sent waits, and the node acks only once its fate is known (G-DRAIN). | A sent append of unknown fate may land, so it can be neither checked again nor refused. A slot can hold a newer part already sent while an older part, from an epoch the node lost, waits in its outbox; clearing that slot hid the sent part from G-DRAIN, and it landed after the answer (the Verus proof's finding F4, confirmed by the barrier small model's runs). The other form, dropping that actor's outbox parts in Acquire and in Sync's slot-clearing branches, is larger. SPEC's section 0 says a move already in flight is checked again or refused; for the SPEC writer, that should read "a move not yet sent". The slot rule is for Sesh to confirm or reverse. |
| R-11 Lease renewal and the barrier's read half (S-CLUSTER-01, S-POLICY-04) | A renewal is a conditional write on the lease record's version. When the barrier counts a node past its lease, it raises that version. So a renewal sent before and landing after is refused, and the node renews only after catching up. | A renewal can land late. Without the version, a node counted lost could get a fresh lease and answer reads under the replaced rules after the answer. |
| R-12 What a dedup index entry keeps (S-COMMIT-03, S-WORK-05) | Each entry keeps, besides the record's position, fingerprint and time, what the record settled: applied or refused for a message's decision. A repeated message is answered from its entry. | A holder whose view starts at a snapshot past a record has only its entry. Without the decision it cannot answer a repeat, the sender does not resend while the copy is on the wire, and the message never ends (L-4; the Verus proof's finding F5, the messages small model's F-M3). The barrier finds a change's receipt in `changes`, not in the index (R-19). For Sesh to confirm or reverse. |
| R-13 Message ids and outside-call keys (S-COMMIT-03, S-WORK-05, S-WORK-06, S-WORK-07) | A message's id and an outside call's key, which is also its id q, are digests of the sending actor, the commit's key, the commit's position in that actor's log and the step, stored in the commit. Every copy, resend and restage of one commit keeps them; a key that commits again after its window gets new ones. | A key belongs to one actor and may commit again after the window, so a digest of the key and step alone can give two messages, or two calls, one id. A receiver then answers the second message with the first one's decision and never applies it (the Verus proof's finding F7, the messages small model's F-M4), and a destination performs two committed calls once (F8). The actor and position name one commit for good, as they already do for fires and claims. For Sesh to confirm or reverse; the SPEC clauses it touches are in the list below. |
| R-14 Who sends a message (S-WORK-05) | A node that holds the sending actor, with the actor loaded, sends its pending messages from its confirmed view (G-CONFIRMED). A holder replaced by a takeover may still send a copy until it re-reads the store, and the receiver answers that copy from its dedup index. | Every copy is of a confirmed commit (M-4), and no fence can stop a stalled holder's send, as for outside calls (R-7). So S-WORK-05's "the sending actor's current log holder delivers it" is read as "a log holder of the sending actor delivers it, from its confirmed view". |
| R-15 A repeat after its claim's attempt ended (S-COMMIT-04, B-03) | Each such repeat is a new claim. When the value or use is free by the time the holder actor decides it, the claim costs three commits: `Claim` and `Release` at the holder actor and `Abandon` at the claiming actor. A client that keeps retrying adds three more each time. GrantClaim still answers `taken` at once for a slot that another actor's claim holds. | SPEC does not name this cost, and B-03 should count it. The other way is that GrantClaim answers nothing while any actor's claim holds the slot. In the claims small model that kept the slice's logs under 12 records, where this way reaches 12, but it gives no conflict while another actor's claim waits. For Sesh to confirm or reverse. |
| R-16 A given-up value whose release message ends unknown (S-COMMIT-04, S-WORK-05) | A `GiveUp` takes 4.3's steps like any message. So with a finite resend bound it can end `unknown` unapplied, and its value then stays held. L-9 excuses that ending and says so. | S-WORK-05 lets a message inside an app end unknown when its receiver cannot apply it for the whole bound, and S-COMMIT-04 releases a given-up value only by that message. Promising more needs a rule SPEC does not have, such as a fresh `GiveUp` after an unknown outcome. SETTLED's row 'When a unique-key claim is released' (prep/SETTLED.md:239) says 'briefly' too, and needs the same change. For Sesh to confirm or reverse. |
| R-17 Reads after a lapse (S-POLICY-04, S-CLUSTER-01) | A node decides a read only while its own clock is before its lease, as it stages a move, and answers it only if a later clock read is still before its lease. A change applies to every read decided after its answer (BR-2); a read decided before the answer may be answered after it, under the version it was decided under. | SPEC says a node whose lease has run out decides no move or read until it has adopted every change committed meanwhile, and that a change applies to every read decided after it is answered (S-POLICY-04); Sesh ruled that this form is right for the read half. Without the check at the decision, a node the barrier counted lost decides a read after the answer, catches up, renews and answers it under the replaced rules. The other way to close that, Adopt dropping a node's undelivered reads decided under an older position as it drops unsent parts, is not needed for SPEC's form and is not taken. With R-18, the barrier small model checks this at SKEW 0 under each log design, and at SKEW 1 to completion under Raft only (section 9, P2 and P3). For Sesh to confirm or reverse. |
| R-18 The lease record's time (S-CLUSTER-01) | The store keeps the later of the lease record's time and the time a renewal asks for, so the record is never earlier than the lease its node holds. | A node's clock may step back within the skew, and a renewal that asks for an earlier time can then land after one that asked for a later time, or after a lost reply. The record would name an earlier time than the node's lease, and the barrier would count the node lost while it can still decide reads under the replaced rules. A renewal that asks for the later of the node's lease and its clock plus the lease length is the same rule, kept by the node. R-17's check alone does not close this: P3's runs, replayed with that check, still break BR-2 (section 9, P3). |
| R-19 Where the barrier reads a change, and when a change is answered (S-POLICY-04, S-LOG-02, S-CLUSTER-01) | The control actor's holder answers change v from its own view, with the control actor loaded: change v's entry in the fold's `changes` gives the receipt's key, fingerprint and position. It gives that receipt and `ChangeAnswered(v)` in one step. A change is answered at the first answer that names its record (3.8), which is then that step. | The text said only "the change's Receipt". The view is confirmed (S-3), so the receipt names an accepted record (SC-5(b)), the barrier reads no other node's state, and the entry outlives a snapshot and a later commit of the change's key. Read from the dedup index with no number, the barrier for change 1 gave change 2's receipt after a load from a snapshot, so change 2's client was told it is committed while moves and refusals under version 1 still followed, against S-POLICY-04 (the Verus proof's findings F6 and F9; the barrier small model reads the view the same way). Read from the index entry that records change v's number, the barrier lost change v once v's key committed again after its window, and change v was never answered (L-7; review of 1 November, S2's constants, argued). The text also gave "answered" two meanings, 3.8's and the barrier step's own (F11); 3.8's is kept, and BR-0 is restated (section 9). With `changes`, Verus proves BR-0 and BR-1 for any size, and on the review's run Barrier for change 1 is enabled; L-7 is neither proved nor checked (section 9). For Sesh to confirm or reverse. |
| R-20 The control version under FENCE's second value (DIFF-03) | Under `RecheckOwnerBeforeReply` a node reads `fold(load(c)).ver` as under v2's value, so BR-1 also fails through a change of c that a later `Snap` drops. Not taken: Adopt, G-ADOPT and G-CATCHUP read the version only while c's current epoch's area starts with its stored `Snap`, or c's epoch is 0, and c's new owner stages its `Snap` before its G-ADOPT. | That rule is closer to 4.1's read through c's holder, which no holder could answer while a `Snap` that drops the change is pending, and with it every clock-free search of the barrier model, at one change, finished with BR-1 holding. With it the row's own run of a restored late record stops at Adopt too, so whether BR-1 still fails under this value would be open. But it is checked only clock-free; its liveness is not checked; and as written, a new owner of c whose adopted position is behind the cp of c's restored records can neither stage its `Snap` (G-CP) nor adopt, so c is never served again (argued, needs two changes). For Sesh to confirm or reverse. |
| R-21 A `taken` answer and a later attempt with the same claim id (S-COMMIT-04) | A claim request carries its attempt's number, and only the attempt that asked takes a `taken` answer. `granted` and `released` answers serve every attempt with that claim id. | Two attempts at one epoch and position share a claim id, and the wire keeps every answer. So a later attempt took an earlier attempt's `taken(b)` after b's claim was released, and its client got a conflict naming b while no record held the value, against S-COMMIT-04, whose conflict names the record that holds the value, and L-8 (review of 1 November, CLAIM slice, 13 steps). The claims small model takes those steps, and at that size with a second round of retries L-8 fails under each log design without the attempt number and holds with it (exhaustive as quiescence; section 9). The old claim id shared the same way. The other way is to restate L-8 to excuse a conflict from an earlier attempt's answer, which S-COMMIT-04 does not allow. For Sesh to confirm or reverse. |
| R-22 A done report and an attempt a replaced holder journaled (S-DOOR-12, S-WORK-07) | The protocol keeps R-7. SendCall reads no lease, epoch or store, so an attempt a replaced holder journaled may still be sent once, with the stored key, after the new holder's status query reported the effect done and `Settle(q)` was journaled. No attempt is begun after `Settle(q)`, the done answer journaled (valid; E-5). A done answer that GotStatus has not read when Begin goes ahead, past a query that timed out or answered otherwise, is not journaled, and the next attempt, or `Unsettled(q)` after the last, goes ahead with the same key. So S-DOOR-12's "an effect the destination reports done is never sent again" is read as "never begun again once the done answer is journaled". This also confirms R-7's reading of S-WORK-07. | The calls small model's F1, confirmed by its refuter: a shortest run of 20 steps with one steal, and one of 21 with another actor's takeover (the model's Fence, which costs no fault; in the full kernel it needs one earlier crash) and no steal, under PerNodeLogSealed; a 21-step run with no duplicated request, replayed under each log design. No fence can stop a stalled holder's send (R-7). SPEC's words, read alone, also fail with no fault and no replaced holder: Request of `Call(B, d)`, Begin(q, 1), SendCall, Perform with no reply, EndCall(q, 1, unknown), Query, QueryTimeout, then AnswerStatus answers done, and Begin(q, 2) and SendCall send attempt 2 (14 steps from the slice start, argued; review of 1 November). S-DOOR-12's own "a query that fails ... the resend goes ahead" allows that run, so either way needs the reading's "once the done answer is journaled". The model also asked that a destination with a status query honour keys or be labelled "may repeat"; S-DOOR-12 already labels every destination that does not honour keys, a status query or not, so that needs no new rule. The other way keeps S-DOOR-12's words for a replaced holder's send with a lease fence: Begin records its node, SendCall checks G-LEASE, EndCall's branch for an attempt begun by another node waits until that node's lease has run out by 2 * SKEW and raises its lease record's version, as LapseScan does, and a renewal after a lapse empties `began`. That changes four guards in 4.5 and 4.6 and makes a fourth property rest on clocks (section 1). SendCall re-reading the store narrows the window but cannot close it, since a holder can stall between the read and the send (4.8). SETTLED's row 'Outside-call attempts' (prep/SETTLED.md:302) needs the same reading of S-DOOR-12. For Sesh to confirm or reverse. |
| R-23 The last attempt's unknown outcome (S-WORK-07, S-DOOR-12) | At a destination with a status query that is not at most once, an unknown End on the last attempt leaves the call waiting for that attempt's status query. A done answer read while the call waits journals `Settle(q)`; any other answer, or a query with no answer, journals `Unsettled(q)`, which ends the call unknown, and a done answer that GotStatus has not read when Begin goes ahead settles nothing (R-22). A transient End on the last attempt still ends it unknown at once. At a destination that declares both a status query and at most once, the query is not asked: an unknown End ends the call unknown (3.2, Query's guard; older than today). | S-WORK-07 puts an unknown outcome to the status query first, a rule Sesh adopted (prep/ANSWERS.md:420), and the protocol ended the last attempt's unknown without it (the calls small model's F2, confirmed by its refuter: 19 steps, no fault). Rewording S-WORK-07 to S-DOOR-12's "before any resend" would reverse that adopted rule, and S-WORK-17 reads the same way as S-WORK-07, so it is not put to Sesh as a way. The cost is one more status query for each call whose last attempt ends unknown, whether it then ends answered or unknown, and the record's next call waits for it (G-ONE). SPEC's IR lets a destination declare both a status query and at most once (S-IR-04). For such a destination S-DOOR-12's "a destination may instead declare at most once ... the unknown is journaled as the effect's final outcome" is read to win over S-WORK-07's "first put to the destination's status query where it declares one": after Request, Begin(q, 1), SendCall, Perform with no reply and EndCall(q, 1, unknown), the call ends unknown and Query is never enabled (8 steps, argued; review of 1 November). No size has such a destination. The other way asks the query there too: Query drops "not at most once", End folds that unknown to idle, done journals `Settle(q)` and anything else `Unsettled(q)`, and nothing is resent, so E-4 is untouched. For Sesh to confirm, and the reading for a destination that declares both to confirm or reverse. |

**For the SPEC writer.** SPEC wins wherever this file differs from it; these are the places where a finding shows SPEC's own words need a change. None is made here.

- S-COMMIT-03, S-WORK-05, S-WORK-06 and S-WORK-07: follow-on keys are digests "of the parent key and step", which collide across actors and after the window; they should add the parent's actor and log position (R-13).
- S-WORK-05: "inside one app happens only if its receiver cannot apply it for that whole time" should add: or if every reply after the last resend is lost, or if its sender's holder does not send it within the bound, which earlier messages to the same receiver can cause (R-8).
- S-WORK-05: "the sending actor's current log holder delivers it" should read "a log holder of the sending actor delivers it, from its confirmed view" (R-14).
- S-WORK-07, and section 5's introduction: "its actor's current log holder" and "The current log holder of the move's actor carries them out" should read as R-7 and R-14 do: an attempt is sent by the log holder that journaled its start, and a message by a log holder of the sending actor, from its confirmed view (R-7, unchanged from 30 October and confirmed by the calls small model's F1, R-22; R-14).
- S-DOOR-12: "so an effect the destination reports done is never sent again" should read "so once the kernel has journaled the destination's done answer as the effect's outcome, it begins no further attempt of it; a done answer that comes only after the query failed or answered otherwise, and after the resend went ahead or the effect ended unknown, settles nothing; and an attempt a replaced log holder journaled before the answer may still be sent once, with the same key" (R-22).
- S-WORK-07 and S-DOOR-12: for a destination that declares both a status query and at most once, which S-IR-04 allows, S-WORK-07's "an unknown outcome is first put to the destination's status query where it declares one" asks the query, and S-DOOR-12's "may instead declare at most once ... the unknown is journaled as the effect's final outcome" does not; one of them should say which holds (R-23).
- S-COMMIT-04, or B-03: a claim whose attempt has ended can cost three commits (a claim and a release in the registry or control actor, an abandon in the claiming actor), and a client that keeps retrying adds them each time (R-15).
- S-COMMIT-04: "so a create may briefly be refused for it" is not always brief: under S-WORK-05's bound the release message can end unknown unapplied, and the value then stays held for good. SPEC should say so, or add a rule that the kernel sends the release again (R-16).
- Section 0: "a move already in flight ... which it checks again under the change or refuses" should read "a move not yet sent" (R-10, unchanged from 30 October).

## 9. Changes after review

Two reviews checked this file on 30 October. "1.N" is item N of the first review and "2.N" item N of the second, in the order given. Each line says what changed, or why an item was not taken.

**Applied.**

- 1.1, 2.1: Recover checks G-ADOPT on every run, before it stages anything, and stages the `Snap` before recoverTail, so every epoch's first record is its `Snap` (4.1, 4.9).
- 1.2: recoverTail stages an inherited record only if the step that makes it would stage the same record now, G-DUE, G-CP on m.cp, G-STALE and G-SCHEMA included (4.9, R-6).
- 1.3, 2.3: a repeat of a `Change` gets no answer from Request; Barrier answers it. `answeredSeq[v]` is set once. BR-0 added.
- 1.4, 2.6 (in part): End folds a transient answer at an at-most-once destination to `failed`, and an unknown or transient answer on the last attempt to `unknown`. Perform's transient answer now means nothing was performed. E-5 and L-5 include `failed`.
- 1.5, 2.2: stage requires `valid`. valid checks the key of every record but a fire, and adds rules for `Abandon` (with `carried`), `Claim`, `Bind`, `Settle`, `End` and `Outcome`. AnswerCheck answers `abandoned` for a claim already abandoned. "A record carrying ck" is defined (3.2).
- 1.6, 2.5: Unload needs an idle actor. Load is fair while work for the actor waits. S-4 is stated for a loaded Holder under the current epoch.
- 1.7, 2.4: AnswerCheck waits while `pend` holds ck. GrantClaim sends nothing to the second claim of the actor that holds the slot. S-2(d) checks `taken`. L-8 added.
- 1.8, 2.9: Raft elections are one step, AcquireAll. Acquire saves the old owner before it changes it. A seal sets `grantee` none and `grantedAt`, and does nothing for owner none (1.33).
- 1.9: S-4 restated. 1.10, 2.19: S-6 restated as a step property; S-1(b) kept, labelled a check of the fold.
- 1.11: CHANGE_TAKES_EFFECT's second value turns off G-CP, G-ADOPT and G-CATCHUP, uses Poll with a timing assumption, and stops serving only by G-LEASE. `lastAdopt` removed. BR-1, BR-2 and M-5 replaced as the row says.
- 1.12, 2.28: TAKEOVER's second value makes Acquire fair only on a retried request, a message, a claim request, a check, or a due wake object.
- 1.13: FIRE_FAILS' second value commits `FireRetry` and `DropArming`; a crash uses up no retry.
- 1.14: `FireDone` removed. TIMER_FIRE changes only the claim.
- 1.15: OUTSIDE_CALL's second value drops E-1, E-3 to E-6 and L-5. 2.31 (OUTSIDE_CALL part): the check is expected to fail after one dropped `CallReq`.
- 1.16: REJECTION's second value commits `Outcome(m, ended)`.
- 1.17: `Send(C, Arm(C, T))` declares the rejection path `Bounced`; GiveUp and Ping declare none. M-3 checks the path.
- 1.18, 2.32: o holds O with action `Ping`; `accepts` is defined; o's records carry `cp := store.ver2`. M-6 restated.
- 1.19: rows MSG_REFUSAL and TIMER_ORDER added, each marked as needing a new row in the differences list.
- 1.20: stage, GotClaim and AnswerCheck require G-LEASE. LS-1 added, with the ghost field `leased`.
- 1.21, 2.34: `Refused` records its clock and version. S-1(c) and S-2(c) use them, and BR-1 covers refusals.
- 1.22: `taken` names the actor that holds the slot.
- 1.23 (as 2.8): Adopt drops unsent parts with an older cp; G-DRAIN waits only for sent parts. R-10 reports SPEC's wording.
- 1.24: R-8 added.
- 1.25: the streams of `PerNodeLogSealed` modelled, with LD-1. G-SEAL's plant is caught by L-2.
- 1.26: G-LEASE's plant is now ReadAnswer without the lease check (BR-2); stage's check is caught by LS-1.
- 1.27: the MSG slice includes c with CHANGES = 1.
- 1.28, 2.20 (in part): S1 and S2 as a whole are for the inductive check and simulation; exhaustive checks run slices at their own sizes, with two sound cuts and the rule for long cases (4.10).
- 1.29, 2.17: AnswerStatus and QueryTimeout added; a failed query lets the resend go ahead. Authorizer messages carry the attempt, `queried` names the attempt, and E-6 added.
- 1.30: CALL_UNKNOWN's second value turns off G-QUERY and Query, and changes L-5's endings too.
- 1.31: section 1 and R-7 say "the holder that journaled the attempt's start".
- 1.32: section 1 names three properties that rest on clocks.
- 1.34, 2.13: a create or spawn onto an existing id is a typed conflict naming the record. S-2(e) added.
- 1.35: the pointer read through c's holder after G-FRESH is described, with a plant, caught by BR-1 (4.1, 4.10).
- 1.36, 2.26: FENCE's second value has pseudocode for the area store and a separate Recheck step; `Snap(L)` carries its list; BarrierScan counts only through the current owner; BR-1 is expected to fail.
- 1.37: the phrases that repeated the differences list are reworded.
- 1.38, 2.30: WAKE_INDEX's second value writes the wake object with the append, defers the receipt for both, and defines `store.wake` and `wakeDue`.
- 1.39: section 3.10 added; G-RECHECK added to 4.10.
- 1.40, 2.36: the call id is q, the registry actor reg, the egress adapter step SendCall, and the version in an ack w. Receive's actor parameter is a, as in every other step (see below).
- 1.41: A-3 covers ReceiveReply, EndUnknown, GrantClaim, SettleClaim, EndCall and GotStatus.
- 1.42: S1 allows `Send(B, Arm(B, T))`, an intent to the sender's own actor.
- 1.43, 2.33 (in part): `allowed` has `GiveUp`, `Touch` and `Ping`; `Spend(x, s)` needs x open; `Spawn(T)` names its due time; CANCELS bounds Cancel; Request picks the actor with `actorOf`; `Close` carries no `GiveUp` under `NotEnforced`.
- 1.44: OPEN-5 says how each log design lists a lost node's actors.
- 1.45: section 7 lists client answers of unknown and failed, and the tenant-wide barrier for platform-log changes.
- 2.7 (in part): MSG_BOUND must exceed 2 * SKEW; S2 uses MSG_BOUND 3 and WINDOW 6; R-2 says why; a witness checks a message applied after one lost reply.
- 2.10 (in part): the keys of `Snap`, `DropArming`, `FireRetry`, `LateAnswer` and `Outcome(m, ended)` are stated (3.2, 3.10).
- 2.11: Tick runs past MAX_TIME by the longest clock wait, and faults and requests stop at MAX_TIME.
- 2.12: MAX_REQS counts only the first Request of each request.
- 2.14: a ghost `seq` orders steps. BR-1, BR-2, U-3, E-1 and E-6 use it.
- 2.15: a witness table added to section 6, with vacuous labels.
- 2.16 (in part): EndCall ends an attempt unknown only after it was sent with no answer, or when another node or an earlier life began it; authorizer messages carry the attempt.
- 2.18: views load from the store's snapshot, so a lossy snapshot breaks the property that rests on the lost fact.
- 2.21: bounded liveness is checked as quiescence.
- 2.22: Skew counts toward MAX_SKEWS; Ack runs once per adopted position and holding set; resend steps run only after their message was dropped; the Ack cut for unanswered changes is a named check cut.
- 2.23: renewal is a request on the wire, applied at the version it read. Counting a node past its lease raises that version (G-REVOKE, R-11).
- 2.24: a read is decided in one step and answered in another, after a fresh lease check.
- 2.25: hold is a map from slot to claim; reg holds every value of the key, as SPEC says. R-9 reports SETTLED's different reading.
- 2.27 (in part): MSG_SEND's second value arms a resend timer in `Send`, turns off kernel message dedup, and keeps an applied set in the receiver's app (3.10).
- 2.29 (in part): the Poll step is used under CHANGE_TAKES_EFFECT's second value.
- 2.31 (CLIENT_RETRY part): ghost send ids with a `reached` flag.
- 2.35: G-ONE counts a call waiting for its next attempt as in flight; E-3 says the same.
- 2.37: the proof covers this fixed app, for any number of nodes, keys, principals, values, uses, changes and destinations.

**Not taken, or taken in another form.**

- 1.40 (Receive's actor named x): not taken. x already names a record in every operation, so Receive's actor is a, as in every other step.
- 2.3 (Request checks whether `ChangeAnswered(v)` is in `answers`): not taken. `answers` is ghost state, which no step may read. Request gives a `Change` repeat no answer, and Barrier answers every retry.
- 2.4 (U-5 as a separate property): taken as S-2(d), beside the other checks on answers.
- 2.6 (a transient answer on the last attempt ends `failed`): not taken. S-WORK-07 says the effect ends unknown after the bound. A transient answer at an at-most-once destination does end `failed` (1.4).
- 2.7 (M-7 UnknownOnlyIfUnavailable): not taken. It is not a state property, and it would fail on R-8's lost-reply run. R-8 puts that case to Sesh, and the constraint and witness check the rest.
- 1.23 (Adopt runs each removed part's check again itself): taken in 2.8's simpler form. Adopt drops the unsent part, and its step runs again under the change.
- 2.10 (a key for `FireDone`, and a fire under `AtLeastOnce` keyed by position): not needed, since `FireDone` is removed (1.14).
- 2.16 (L-5b CallAnswered): not taken. Under weak fairness a timeout may always come before a slow answer, so it would fail by scheduling. The new guard on EndCall makes an authorizer that never sends fail L-5, and a witness checks that a call can end answered.
- 2.20 (each case's shortest run length in 2.3): not done here. The rule for moving long cases is written, and the model writer counts the lengths.
- 2.15 (a second Call on B in S1's workload): S1 has two keys per actor, and a second Call needs a third. E-3 is labelled vacuous at S1 unless the CALL slice runs three keys.
- 2.22 (Ack enabled only while a change is unanswered): not taken as a protocol guard, since that is ghost state. It is kept as a named check cut.
- 2.27 (node memory `forgot[n]` under REJECTION's second value): not taken. 1.16's `Outcome(m, ended)` is the other design's own ending, and it leaves nothing pending.
- 2.29 (Serving and Read stop when a node has not polled within POLL): not taken, because 1.11 shows the other design stops only at its lease. Poll is kept.
- 2.33 (`Outcome(m, refused)` folds to no change; CANCELS (b, 0)): not taken. 1.17's `Bounced` path gives the rejection path something to do. B is absent at b's position 0, so its first arming is at (b, 1).
- 1.20 (LS-1's label assumes SKEW): LS-1 reads only each node's own clock, so it needs no skew. Its text says that its meaning in true time rests on SKEW.
- 1.14 (a repeated fire shows with OUTSIDE_CALL's second value): not taken. In this model a fire makes no outside call, so a repeated fire cannot show under either second value. The row says that.

**1 November: changes from the small models and the proof.** Four readers each read one source: the barrier small model (small/barrier/RESULTS.md: P1 to P6, its F4 and F6), the messages small model (small/messages/RESULTS.md: F-M1 to F-M8), the claims small model (small/claims/RESULTS.md: "claims N") and the any-size Verus proof (verus-proof/REPORT.md: "Verus FN"). The Stateright kernel model's stage 2 found P1, P2 and F-M1 as well. Each line says what changed, the finding, the run that shows the failure, the run that shows the fix holding, and how complete each run is: "exhaustive" is a complete search at the size named, "partial" a search to a depth or time limit, "simulation" random walks, which is a sample and not a check. Where two readers proposed different text for one change, the line says which was taken and why: the one that closes every cited failing run with the least text. Where a later check of 1 November ran a change below, its line gives that check too.

- P1: BR-2 is restated in SPEC's form, which Sesh ruled is right for the read half: every read decided after the answer has `w >= v` (S-POLICY-04). A read carries the ghost seq d of its decision (3.4, 3.8, 4.5), and BR-2's witness is a read decided after the answer by a node counted lost that has caught up and renewed (6). Why: as worded, BR-2 also covered a read decided before the answer and answered after it, which SPEC does not ask for. Failure: T-p1, 6 steps with no fault at SKEW 0 (BFS to depth 12, partial); the Stateright kernel model found the same at BARRIER S1 (16 steps). Nothing SPEC promises is dropped. The restated form holds only with P2's and P3's changes. With both, it is checked at SKEW 0 under each log design, and at SKEW 1 to completion under Raft only (P2, P3); BR-2's witness is reached in every one of those runs. In the barrier model the restated form is BR-2s; its BR-2 keeps the old wording, which P1 breaks.
- P2: ReadDecide checks G-LEASE, as S-POLICY-04 says a node past its lease decides no read (4.5; R-17). Failure: T-p2, 14 steps at SKEW 0 (BFS to depth 16, partial); A-rh-PerNodeLogSealed (11,271,459 states), A-held-ZoneFollowers (119,460,936) and A-slice-nodrop-ZoneFollowers (103,040,752), all exhaustive. Holding, with P3's G-LATER as well (the protocol's text): Y-p2-dflt, T-p2's run replayed, stops at step 14, since after the answer at step 10 ReadDecide refuses n0's read; at SKEW 0, A-rh-dflt-PerNodeLogSealed (10,126,592 states, A-rh-decide-PerNodeLogSealed's count), A-rh-dflt-ZoneFollowers (713,389) and A-rh-dflt-Raft (1,998,653), and A-held-dflt-ZoneFollowers (119,532,943), all exhaustive; T-p2-dflt (BFS to depth 16, partial) meets no failure. The model's witness that ReadDecide's check refuses a read that would break BR-2 (W-BR2d) is reached in each of them but A-rh-dflt-ZoneFollowers, which so does not test the check. At SKEW 1, see P3. Taken over the Stateright model's fix (Adopt drops older reads): it is SPEC's own wording and less text; that fix is recorded in R-17.
- P2, G-LEASE's plant: with BR-2 restated, removing ReadAnswer's lease check breaks no property (argued), so G-LEASE's row now names ReadDecide's check as the plant BR-2 catches (4.10). ReadAnswer keeps its check, since S-CLUSTER-01 has a node answer only within its lease. Without ReadDecide's check BR-2 fails (T-p2; A-rh-PerNodeLogSealed, exhaustive).
- P3: StoreRenew keeps the later of the lease record's time and the renewal's (G-LATER; 3.3, 4.5, 4.10, 5.4 fact 12; R-18). Failure: T-p3, 13 steps at SKEW 1 with one backward Skew (DFS to depth 15, partial); A-r0f-reads-Raft (exhaustive, 61,016,185 states, 14 steps). Holding, with P2's check as well (the protocol's text): Y-p3-dflt and Y-p3-raft-dflt, T-p3's run and A-r0f-reads-Raft's replayed, stop at LapseScan, since the earlier renewal lands and the record keeps the later time. With P2's check alone both runs still break BR-2 (Y-p3-decide, Y-p3-raft-decide, replayed), so P3 needs G-LATER whichever way closes P2. A-r0f-dflt-long-Raft (SKEW 1, exhaustive, 129,502,738 states) checks BR-2, with the witness of ReadDecide's check reached. Under PerNodeLogSealed the same size stopped at its limit, at 480 s and at 1,100 s (225,889,945 states), with no failure met. A-r0f-dflt-ZoneFollowers (exhaustive, 45,301,078 states) tests neither change: that witness is not reached, and with G-LATER off the size holds as well (A-r0f-decide-ZoneFollowers, exhaustive), so P3 does not occur there. T-p3-dflt (DFS to depth 15, partial) and 400,000 sampled walks under each design (big-read, simulation) meet no failure. Earlier, A-r0f-fix-Raft (exhaustive, 59,414,838 states) held with Adopt dropping older reads in place of P2's check.
- P1, P2, P3: 4.5's read-half paragraph now argues from the decision, names G-LEASE in ReadDecide and G-LATER, and says that a read decided before the answer may be answered after it. P2's check with G-LATER is checked at SKEW 1 to completion under Raft only, at one cut size (P3).
- F4 (Verus F4, confirmed by the barrier model): Adopt clears an actor's in-flight slot only if the slot holds the part Adopt drops (4.5, G-DRAIN's row, BR-1's witness; R-10). Failure: C-f4-exact-PerNodeLogSealed, 16 steps all at time 0 (stopped at 48,660,336 states, partial); C-f4-free-* (clock-free, exhaustive, all three designs); at MAX_BATCH 1 with Flush, C-f4-free-batch1-* (exhaustive) and the replay Y-f4-sealed-batch1. Holding: Verus proves BR-1 with this Adopt for any size (323 verified, 0 errors), read with the barrier step's own answeredSeq; under 3.8's, which the text now keeps, Verus proves it with G-CHANGE as repaired, for any size (348 verified, 0 errors; "G-CHANGE, repaired", below). Clock-free and exhaustive: B-slice-batch-* (all three designs), B-slice-held-batch-n3-* and B-slice-held-batch-two-ZoneFollowers. The replay Y-f4-sealed-batch1-fix stops at Ack's G-DRAIN. With exact clocks no finished search tells the two readings apart: C-f4-default-exact-ZoneFollowers holds BR-1 at a size where they never differ, and A-slice-nodrop-ZoneFollowers and A-held-ZoneFollowers use 4.10's no-Flush cut, which hides Adopt's drop. Both readers gave the same rule; the shorter wording of each is used, and R-10 takes the Verus reader's "for Sesh to confirm or reverse", since the slot rule has a larger alternative.
- F4, the MAX_BATCH 1 cut: 4.10 no longer says that Adopt's drop needs MAX_BATCH ≥ 2, and a check of Adopt, G-DRAIN or BR-1 does not use the cut. Shown: C-f4-free-batch1-* (exhaustive) find F4 at MAX_BATCH 1 with Flush, and the Stateright model's BARRIER slice, which used the cut, could not. The barrier reader's text is used, with the Verus reader's "or BR-1".
- P4: under FENCE's second value, SC-5(a) is replaced along with SC-2, BR-1 is expected to fail in a second way, through a change of c that a later `Snap` drops, and Barrier takes the same re-read of c's epoch record as Recheck (2.2, 4.5, 4.9, G-RECHECK's row, 5.1; R-20). SC-5(a) over `restore(a)` is restated because the other design's own promise lets a later `Snap` drop a stored record that was never answered (Y-fence-zone-slice, step 20, replayed); v2's SC-5(a) is unchanged. Failure: Y-fence-zone-slice (42 steps), Y-fence-raft-held-steals (36) and Y-fence-raft-held-lapse (27), all replayed; D-fence2-nodrop-Raft and D-fence2-k1-slice-ZoneFollowers (clock-free, exhaustive; the first one's 19-step run leans on the clock-free over-approximation of the read half, so it is not by itself a protocol run). No exact search finished. G-RECHECK in Barrier was in every run under this value and never run without it, so its plant is argued. The candidate fix is not taken (R-20).
- P6: under CHANGE_TAKES_EFFECT's second value, the last two clauses of S-4 are replaced along with BR-1, BR-2 and M-5. They rest on G-CP and G-ADOPT, which that value turns off, so a node can become Holder before it has polled a change already confirmed (2.2). v2's S-4 is unchanged. Failure: T-cte2 (slice-held, WithinPollPeriod, no crash, PerNodeLogSealed, POLL 1, SKEW 0; BFS to depth 14, partial, 9,546,564 states): S-4 fails in 8 steps. R-5 (slice, WithinPollPeriod, no steal or crash; DFS, exhaustive, 19,463,032 states): S-4 and PP-1 fail. The runs break the last clause. The second clause is argued, not shown by a run. Not tried by a refuter.
- Verus F6, F9 and F11, with the barrier reader's F6: Barrier answers change v from the index entry in its own loaded view of c that records change v (G-CHANGE), and gives that entry's receipt; `answeredSeq[v]` has 3.8's meaning only (4.5, G-CHANGE's row, BR-0's witness; R-19). BR-0 is restated, from "is answered at or after answeredSeq[v]" to "is given by a Barrier step that also answers ChangeAnswered(v)". Why: under 3.8's meaning the old form held by definition, and under the barrier step's own meaning the Verus change run broke it: after c is loaded from a snapshot past change 2, Barrier for change 1 gave change 2's receipt (br0 false at state 83 of kernel_full_witness.rs; 654 verified, 0 errors). The new form rules that run out, so it is not weaker. Holding: no model ran G-CHANGE in this first form; Verus proves the repaired form (below). BR-1's text is unchanged. Verus proves it for the barrier step's meaning of answeredSeq, and with 3.8's meaning the change run breaks both halves (brun_seq_false). G-CHANGE makes the two meanings the same; for the repaired form Verus proves BR-1 with 3.8's meaning (below). Taken over the barrier reader's "the v-th Change record in view[n][c]", which cannot see a change below the view's snapshot, so it does not close the change run; the barrier reader's G-RECHECK line is kept. G-CHANGE first read the index entry that records change v; the review found that it loses change v once v's key commits again after its window, and it now reads `changes` (below).
- Verus F5 and F9, F-M3: each dedup index entry keeps a `decision`, applied or refused for a message's decision (3.2, 4.1, 4.3, 4.4, 4.7, G-MDEDUP's row, M-1's witness; R-12). Receive answers a repeated message from it. The entry first kept the change's number for a `Change` too; the review replaced that with `changes` (below). Failure: sh-f5min (9 steps, 513 states) and f5text-quiet (exhaustive, 7,620 states) fail L-4 as quiescence. Holding: snap-quiet-P, -Z and -R (L-4 as quiescence, exhaustive, up to 96,406,446 states), snap-safe-* (M-1 to M-5, exhaustive), and both Verus proofs, which prove their safety properties with the entry for any size (neither proves L-4). One field carries both readers' values; it is named `decision`, since the Verus reader's `decided` is already the ghost `decided[a][m]` of 3.8.
- F-M1: change 1 removes only b's intent to itself, so a `Send` to another actor can carry cp 1 and Receive's G-CP has a message to check (3.1, 3.2, 4.10, M-5's witness). Failure: appsend (MSG slice, exhaustive, 3,340,783 states): M-5 vacuous, and a G-CP plant explored the same states as the protocol. Holding: slice-safe-P, -Z and -R (exhaustive), M-5 checked and its witness reached, with the model's R6, which is this rule at the MSG slice; plant CP1 caught under PerNodeLogSealed and ZoneFollowers, not Raft, as 4.10 now says. Not run at sizes with `Send(B, ..)`. A side effect: a MSG workload of `Send(C, ..)` and `Change` no longer gets a `Refused` answer, so that workload does not reach S-1(c)'s witness. The plants ran on the model before its audit fixes.
- F-M2: Tick also runs on while a pending message needs EndUnknown's wait, since recoverTail can commit a `Send` after MAX_TIME (2.1, 4.1, 5.3, a new L-4 witness). Failure: sh-tailmin-Z (17 steps), sh-tailmin-R (16) and tailmin-Z (exhaustive, 2,379,891 states) fail L-4 as quiescence. Holding: tailfix-Z and tailfix-R (exhaustive, 5,746,665 and 2,476,197 states) with the model's TICK_TO=auto, which ticks at least as long as the new bound; the bound itself was not run. No property changes.
- F-M4, Verus F7 and F8: a message's id and an outside call's key digest the sending actor and the commit's position as well as the key and step (3.1, 3.2, M-1's witness; R-13). Failure: sh-retry0-M3 (11 steps), sh-retry0-M1 (12) and sh-retryS2-M3 (19, S2's constants), all shortest-trace searches, fail M-3 and M-1; the Verus id run (M-3 as stated false) and key run (one committed call never performed), both checked. Holding: argued only; no model ran the rule. One rule for both, in the claim id's order (actor, key, then position). Taken: the Verus reader's text, which defines only the call's key, over the messages reader's, which also made the call id q equal to that key; both close every cited run, and the first is less text and changes nothing 4.6 reads. The new witness is on M-1's row, as the Verus reader put it, not on M-2 and M-3's row, as the messages reader did: one witness is enough. 4.6 is not changed. The review then defined q as that key as well (below).
- F-M5: R-8 names every way a message ends unknown while its receiver serves and puts to Sesh a choice between documenting them, the default, and a bound that runs from the head of the receiver's queue (4.3, R-8; F-M5 merged into R-8). Shown: sh-uorder (10 steps) and sh-uorder3 (11) reach a message that ends unknown unsent while its receiver serves. No property fails. Way (b) was not run.
- F-M6: Sync reads its own part below the compacted prefix from the off-path copy (3.3, 4.1, SC-6's witness). Shown: sh-bb (9 steps) reaches that read. No property fails, since the model keeps every record; the fix was not run, and is exact by SC-6 and G-SNAPCOVER. The finding's first suggestion, testing the index's position for p, is not taken: another holder's record with the same key can fill p.
- F-M7: MSG_SEND's second value drops M-2, since with no Deliver nothing keeps order (sh-amo-M2: M-2 fails in 8 steps, 5,491 states). MSG_REFUSAL's second value is expected to fail M-2 as well as M-3 (sh-refusal-M2: 15 steps), and reads M-3's refused half as "no Apply(m) in the receiver's log", since that design commits no Reject and M-3 as worded would fail at the first refusal (refusal, s1, exhaustive, 61,138,395 states: M-2 and M-3 fail). Both are restatements under second values only; v2's properties are unchanged (2.2).
- F-M8: 4.3 says Deliver has no epoch test, and R-14 reads S-WORK-05's "current log holder" as a holder of the sending actor that sends from its confirmed view. Shown: sh-sd (6 steps) reaches a send by a replaced holder; M-1 to M-5 hold in every v2 run that allows it (slice-safe-*, n3-safe-*, e4-safe-Z and -R, exhaustive; e4-safe-P stopped at its time limit). No step changed.
- Claims 1: GotClaim's `taken` branch runs G-FRESH, then answers a repeat as Request would, and only otherwise answers `held by a2` (4.4, G-FP's row). S-2(f) is new, and its witness joins S-2(d)'s row. Failure: gonly-q-zf-bfs1 (exhaustive, 2,713,158 states): L-8 fails in 20 steps; also under Raft and PerNodeLogSealed and under A-1 to A-3 (exhaustive); with G-FRESH alone and Adopt as written, fix-gonly-adopt-q-zf-trace (exhaustive) fails L-8 in 20 steps. Holding: fixrep-gonly-adopt-q-zf (quiescence, exhaustive, 35,926,692 states) and fixrep-v3-simq-zf (simulation), under ZoneFollowers only and for liveness only, so S-2(f) under the fix is argued. Both allow one round of retries per request (R-21's line below). The safety runs of R-21's check are the fix's first: S-2(f) holds in each, but in the model it cannot fail under the fix, so they check it no further than the argument, and S-2(f)'s witness of section 6 is not in the model. S-2(f) reads the key's window at the answer's clock, as the model's diagnostic did.
- Claims 2, with the Verus taken run: S-2(d) is restated, from "and a2 is not the claiming actor" to "and a2 is the claiming actor only if that log bound the slot to a2". This weakens the clause on purpose: the old one rejected a true answer that S-COMMIT-04 and S-POLICY-04 ask for, `taken(a)` for a slot that the claiming actor's own record bound. Failure: usame0-pnls (no fault, exhaustive, 148 states, 11 steps) and the Verus taken run. Holding: the restated clause held in all 59 claims runs that checked it (43 exhaustive, the largest gclose-raft at 79,436,580 states; 16 by simulation or incomplete). It would pass Claims 1's wrong answer, so it is taken together with S-2(f), which catches that answer. 4.4 now says a second claim's resend is answered `taken(a)` when the first claim was bound. Both readers gave the same restatement and 4.4 text. For the witness, the claims reader's row is used, since it also carries S-2(f)'s.
- Claims 3: 4.4 names the three commits a claim costs when its attempt has ended, and that a retrying client grows both logs without end; R-15 puts GrantClaim's choice to Sesh. Shown: slicec-log12-zf (exhaustive, 3,168,220 states) fills a log to 12 records. No property fails. The alternative, GrantClaim waiting while any actor's claim holds the slot (slicec-log12-zf-wait, exhaustive, under 12 records), is not taken.
- Claims 4 and P5: TAKEOVER's row also names UNIQUE_KEY and grant uses, and expects L-6, L-7 and L-9 to fail. Shown: gclose-fair-zf-nextneeded-r0 (fair-cycle search, exhaustive): L-6 fails in 11 steps, L-4 in 16, L-8 in 23 and the model's L-9 in 9; E-fair-takeover2-ZoneFollowers (fair-cycle search, 764,947 states): L-7 fails, and the same size holds L-7 under v2's value. The two readers' sentences are joined in one cell. The grant-use case is argued; no TAKEOVER run was made at a use size. The L-7 run needs ZoneFollowers: under PerNodeLogSealed the takeover of c fences b, and under Raft the election takes b.
- Claims 5: GotClaim's fallback gives no answer where Request would claim again (4.4). The fallback is reachable and its answers are true: gonly0-adopt-pnls (exhaustive, 336 states) with WINDOW none, through Adopt as written; the new case is reached in v3-sim-zf (simulation).
- Claims 6: GotClaim's key test says "unexpired at clock(n)", and GrantClaim's "expired or not", as valid does (4.4). Failure, read literally: w6c-lit-simq-pnls (simulation): 4,144 of 200,000 walks did not end, one log reached 113 records. Holding: w6c-q-pnls (quiescence, exhaustive, 4,225,392 states). GrantClaim's wording is valid's own rule and was not run both ways.
- Claims 7: 4.2 says Load has no epoch check, and why that is safe. No step changed. W-RELOAD is reached at every claims size with a steal (exhaustive).
- Claims 8: L-9 GivenUpValueFreed is new (5.3, 6; R-16). MSG_SEND's row says a kernel-made message has no app resend, so its second value is expected to fail L-4 and L-9, and UNIQUE_KEY's row drops L-9 and S-2(f) for values. Shown: gclose-q-zf-amo (exhaustive, 25,498,546 states): L-4 fails in 17 steps and the model's L-9 in 18; under v2's values it holds (gclose-q-zf, gclose-fair-zf, exhaustive). The excuse for a `GiveUp` that ends unknown under a finite MSG_BOUND is argued, not checked.
- Verus F10: a claim id also names its holder actor and slot (3.2, 4.1, 4.4, G-CLAIM's row, U-3, U-2's witness, OPEN-6). Failure: the Verus claim-id run, in which a retry of one key with another use took the old grant and one use was spent twice (U-2 and the claim rule false). The claims small model finds the same run at its size `f10`, one key sent with two uses (2 nodes, 1 crash, no steal or drop; safety only): without the slot in the id U-2 and U-3 fail under PerNodeLogSealed and ZoneFollowers (r21-f10-pnls-noslot-dfs and r21-f10-zf-noslot, DFS with symmetry, exhaustive), with R-21's attempt number in place. Holding: with the slot, U-2 and U-3 hold at that size under both designs (r21-f10-pnls and r21-f10-zf, DFS with symmetry, exhaustive, 74,821,275 and 31,608,386 states). Not run under Raft, at another size or for liveness. U-3 now names the move's own slot, which makes it stronger. The claims reader's form is taken; the Verus reader left the fix to it.
- Verus, Receive's cp: Receive decides under the cp its record will carry, `store.ver2` at o (4.3), as valid checks an `Apply`. Not run; the full Verus model reads it so, and in the app of 3.1 the two forms decide alike.
- Not from one finding: the header's date line names this update, and section 8 gains a list for the SPEC writer that gathers the readers' SPEC notes (R-8, R-10, R-13 to R-16). R-13 points to that list instead of carrying its own SPEC sentence, and R-14's SPEC sentence moved to it.

**Not taken (1 November).** These findings need no protocol change.

- Barrier: Sesh's ruling on the read half matches SPEC (S-POLICY-04, S-CLUSTER-05, C-11), so P1 to P3 need no SPEC note.
- Barrier: the reruns of the A-rh-* and A-r0f-* sizes with P2's and P3's changes, and a BR-2 witness that tests ReadDecide's lease check, are now run (P2, P3). Still owed, as checks, not text: SKEW 1 under PerNodeLogSealed to completion; G-LATER under ZoneFollowers at any size; the A-r0 and A-r0o cuts, the slice without the held cut, and the held slice under PerNodeLogSealed and Raft, with the protocol's text; and P2's plant under Raft. The model's witness of the lease check can miss a refusal when the answering node crashes, since a crash clears its lapsed set.
- Barrier: fact 12's second clause stops being true once a lapsed node catches up and renews (an observation, argued); the facts are a hint, so it is left word for word.
- Barrier: ReadAnswer's lease check carries no property once BR-2 is restated (argued); it is kept for S-CLUSTER-01.
- Barrier: Verus F9 and F11 touch the same Barrier step; they are applied through the Verus changes above.
- Barrier: the model's other readings (OPEN-1's seal order when the taker is the old owner, and its readings of FENCE's second value) are model choices; 4.9 could state them, which is left for the protocol's owner.
- Barrier: the first report's "P4 is not a protocol finding" is withdrawn; it changes no text.
- Barrier: a model fault, recoverTail staging one found part without end under FENCE's second value, is fixed in the model.
- Barrier: the held cut is outside 4.10's licence for the BARRIER slice, and every held result is labelled so; 4.10's text is right.
- Barrier: coverage left open (exact held slice under two designs, SKEW 1 searches that stopped, L-7 with a move, the big sizes, the stable-version fix's liveness) is check bounds.
- Barrier: the Stateright kernel model's renewal cut hid P3 and its MAX_BATCH 1 runs without Flush hid F4; its SKEW 1 and BARRIER-slice results need rerunning without them.
- Barrier: the plants ran on the model before its audit fixes and were not rerun; the partial catches point to thin coverage.
- Barrier: NEW_OWNER_SNAPSHOT, BATCH and CLIENT_RETRY at their second values behave as their rows say; BR-0 is vacuous under CLIENT_RETRY's second value; CONFIRM and COMPACTION act in no barrier step.
- Messages: the Stateright model's L-4 failure at MSG S2 takes client retries after MAX_TIME, which 2.1 forbids; F-M2's bound covers that route too (bigfix-*, simulation).
- Messages: the Stateright model's M-3 failure with a reused key has F-M4's cause, and F-M4's rule closes it.
- Messages: the parts of F-M4 the refuter did not confirm (L-4 under RETRY=2, an M-2 failure across a shared id, S-2m from Sends under cp 1) are model effects.
- Messages: the Stateright model's M-5 vacuity is F-M1.
- Messages: the Stateright model's reading of G-MDEDUP from the store is replaced by F-M3's index entry.
- Messages: plant OR1 needs three messages to one receiver (caught at c3, 12 steps); a check of G-ORDER plants needs that size.
- Messages: plant CP1 is not caught under Raft; 4.10 now says why.
- Messages: runs stopped at 1,100 s are labelled incomplete.
- Messages: thin coverage (the window slice with faults, w1, o1, c3 and full by simulation only; L-4 under A-1 to A-3 at the slice only) is a coverage limit.
- Messages: the Stateright model's MSG and BARRIER slices are too large for an exhaustive search in 30 minutes; the messages small model completes the MSG slice under each design.
- Messages: every expected failure of a second value appeared as its row says; only F-M7's two rows need text.
- Messages: the model's reductions and audit fixes are model matters.
- Messages: M-3's rejection-path conjunct holds by the fold's definition, as S-1(b) does.
- Messages: M-1 is vacuous under Raft at w0 without a takeover, a size fact.
- Messages: SETTLED's rows 'Messages between actors of an app' and 'A message whose last reply is lost' need F-M5's cases when R-8 is settled; SETTLED is not edited here.
- Messages: F-M3 is Verus F5, and F-M4 shares its cause with Verus F7 and F8; each is applied once.
- Messages: the process note (the model writer opened the plant file once) is not a protocol matter.
- Messages: F-M4's rule also closes, by argument, the calls model's E-4 under a finite WINDOW; for 4.6's writer. SETTLED's 'Stored follow-on keys' row stays beside R-13.
- Claims: safety checks of the claim steps need a bound on log length, since repeats are unbounded; that is a check bound, which 2.1 already lets a writer name.
- Claims: the GotClaim receipt the Verus header leaves uncovered is reachable with WINDOW none through Adopt as written, and is true; a note for the proof files.
- Claims: Claims 1's fix holds with Adopt as written, so it does not depend on F4's change, which is applied on its own.
- Claims: the model's Reload step is a model change.
- Claims: D-HELD-SELF, D-S2d' and X-GU are the model's forms of S-2(f), the restated S-2(d) and L-9.
- Claims: plant L1 was not caught, since LS-1 reads only committed records' leased bit; LS-1's coverage is an open issue, not a claims finding.
- Claims: plant R1 was missed below epoch 4, a check-size matter.
- Claims: CLIENT_RETRY's second value drops S-2, though the model still checked S-2(d); U-1's diagnostic under UNIQUE_KEY's second value fails as the row allows.
- Claims: coverage left open is check bounds. Not exhaustive: the full slice with all three faults; under PerNodeLogSealed, the sizes with a steal; gclose as quiescence and vagain under Raft; w at MAX_TIME 12. The 3-node sizes are by simulation only, and TAKEOVER's second value is run only with no reload.
- Claims: one rule for what every kernel-made id names may suit 3.2, 4.1 and 4.6; F-M4's rule and F10's are applied separately.
- Verus F1: G-FRESH's epoch half carries no proven property in the one-log proof; it is kept, as defence in depth, and the text is unchanged.
- Verus F3: which checks carry which proven property is a fact for 4.10's plants and section 6's scoring, which the text already allows.
- Verus: "any size" means any finite sets, as 2.1 already says; the overclaim was in the reports.
- Verus F2: the core needs no clock, as section 1 says.
- Verus: 3.10's OUTSIDE_CALL second value keeps its key derived from the client key alone, the other design's own rule.
- Verus: model gaps (branches the full witness does not take, the existential forms of E-2 and U-3) and the properties not yet proven (liveness among them) are model matters.
- Verus: recoverTail's restage at o carries `cp = adopted[n]` (4.9), the same mismatch Receive had; no finding asks for the change, so it is left.
- All sources: 4.6 is not changed. The one id rule lives in 3.1 and 3.2, and 4.6 reads the stored key. The rest of what bears on 4.6 is for its writer: F8's E-4 and E-6 failure paths, which the rule closes by argument; and E-1, E-2, E-4 and E-6 read ghost sends the Verus model lacks.
- All sources: each model's code is above its size aim, a model matter.

**1 November, after review.** Three reviewers checked the changes above: one for fidelity to the sources, one for consistency, and one for runs that break them. These lines are their changes. No model had run any of them when they were made; the checks run since are in the lines they check (G-CHANGE, c never unloaded, Request's test of a `Change` repeat, the `taken` answer).

- G-CHANGE, repaired: the fold of c keeps `changes`, each change's position, key and fingerprint by its number, which no later record replaces, and Barrier reads change v there (3.2, 3.10, 4.5, 4.7, G-CHANGE's row, BR-0's witness; R-12, R-19). Failure, with G-CHANGE reading the index entry: at S2's constants (WINDOW 6, MAX_TIME 6, CHANGES 2), change 1 commits under k1 at time 0 and its barrier is slow; the client's retry of k1 at time 6 finds the key expired, so it commits change 2, and that commit replaces k1's entry. Barrier for change 1 is then never enabled, and L-7 fails under v2's values (7 steps, argued). The entry no longer keeps a change's number, since nothing reads it. BR-0 and BR-1 are unchanged. Holding: Verus proves the repair for any size, with --no-cheating, on the full proof's model with `changes`, this Barrier and c's guard (verus-proof/kernel/kernel_f9fix_proof.rs: 348 verified, 0 errors; the same under another Z3 seed, under a smaller resource limit and in its clock-free copy). It proves BR-0 as restated, and BR-1 with 3.8's answeredSeq, both halves, beside everything the full proof proves. It reads BR-0 over the answers each step adds, since its answers are a set, and "one seq" as "given in one step", since it has no seq field. Its witness (kernel_f9fix_witness.rs, 704 verified, 0 errors) blocks the Verus change run twice: at Unload, by c's guard, and, after a Sync that loads c from the snapshot, at Barrier, which can give only change 1's own receipt from `changes`; the old run's state is in no run. It also takes the run above, with one node, LEASE 7 in place of the review's renewals and no MAX_TIME: from change 2's commit every entry of c's index names change 2's record, and Barrier for change 1 is enabled and gives change 1's receipt. That shows the step enabled on that one run; L-7 is neither proved nor checked. A plant of the old reading, Barrier taking its receipt from a `Change` entry of the index, breaks exactly BR-0's lemma for Barrier (347 verified, 1 error).
- c is never unloaded (4.2, OPEN-2). Barrier needs c loaded, and BarrierScan and LapseScan read c's view, so with c unloaded while a change waits, nothing under A-1 and A-2 loads c again, and L-7 fails (argued). The scans' part is older than today; Barrier's is new with G-CHANGE. With this guard removed, the Verus proof of G-CHANGE's repair still gives 348 verified, 0 errors, so no safety property needs it, as OPEN-2 says; L-7 with it is neither proved nor checked. The barrier small model's results stand: its one step that unloads and loads c allows more than the protocol now does (small/barrier/RESULTS.md section 11).
- Request knows a repeat of a `Change` by its op, which is the record's, since the fingerprints match (4.1). The old test read the record at i, which a view that starts at a snapshot past i does not hold; read from the view, it answered a receipt outside Barrier, against BR-0 (argued). Holding: the Verus proof of G-CHANGE's repair proves BR-0 with this test for any size. It needed, and proves inductive, that a client record's fingerprint names its own op (3.2); G-FP's row in 4.10 could name that fact, and is left as it is.
- A `taken` answer carries the claiming attempt's number, and GotClaim takes only its own attempt's (3.4, 3.5, 4.1, 4.4, S-2(d) and its witness; R-21). S-2(d) and its witness only name the answer's new form; their meaning is unchanged. Failure: in the CLAIM slice with one crash, a later attempt of g at the same epoch and position took an earlier attempt's `taken(b)` after b's claim was released, and answered a conflict naming b while no record of another actor claimed or held u, against L-8 (13 steps). Older than today: the old claim id shared the same way. The claims small model takes all 13 steps without the attempt number (small/claims/replay/, replayed), and at that size, the CLAIM slice with one crash and no steal or drop, with a second round of retries, L-8 fails as quiescence under each log design (r21-slicec2-q-pnls-off, -zf-off and -raft-off, DFS with symmetry, exhaustive, 34,407,388, 13,252,930 and 4,121,720 states; a shortest run of 30 steps under Raft), also with the 31 October text (FIX=Off), and under A-1 to A-3 under ZoneFollowers and Raft (fair-cycle search, exhaustive). Holding: with the attempt number the replay's step 13 is not enabled, and at that size L-8 holds as quiescence under each design (exhaustive, 33,616,920, 12,975,018 and 4,020,646 states) and under A-1 to A-3 under ZoneFollowers and Raft (fair-cycle search, exhaustive, 25,950,036 and 8,041,292); under PerNodeLogSealed both fair-cycle searches stopped at their 900 s limit with no result. At `gonly` under each design, at `gclose` under ZoneFollowers and at the slice with one round, the attempt number changes no verdict (exhaustive; with it, `gonly`'s liveness under PerNodeLogSealed is checked only as quiescence, by DFS with symmetry); with Adopt clears it ran only in a 3-node simulation (400,000 walks, a sample). No earlier run could find the run, for two reasons of the model: in every earlier claims liveness check a client sent nothing once answered, a bound of one round of retries per request that no label named, while 2.1 lets repeats come at any time; and the model's L-8 excused a `held by` answer for good once the other actor's claim had been in the holder actor's log. The model now names the bound ROUNDS and judges L-8 per round. Every earlier claims liveness result in this section allows one round only; a second round adds nothing at `gonly` under ZoneFollowers, where every round ends in a receipt (r21-gonly2r-q-zf), and was not run at the other sizes those results name. No safety property reads whether a `held by` answer is true, so only L-8, with a second round, catches this run. A property beside S-2(d), that every `held by a2` answer comes from a `taken(a2, t)` sent after its attempt's own request, would catch it in safety checks with one round; it is not added, and, as for plants Q3 and B1, is left to the protocol's owner.
- The call id q is the call's key (3.2, R-13), as the messages reader proposed. With q made from the key and step alone, a later `Call` of the same key after its window would replace `calls[q]` and share its step keys (argued). 4.6's text is unchanged.
- Request and Receive test a key "unexpired at clock(n)", and Receive names its decision's key `digest(m)` (4.1, 4.3), as Claims 6 made GotClaim do.
- The MSG and BARRIER slices include 4.7's Snapshot, so M-1's and BR-0's snapshot witnesses and G-CHANGE's plant can be reached (4.10).
- BR-2 names "every change v answered", as BR-1 does (5.2). Its meaning is unchanged: `answeredSeq[v]` is unset until then.
- 3.10's CHANGE_TAKES_EFFECT second value names Barrier's guards as Holder and G-CHANGE, which the readers' changes had left to a reading.
- Names: 4.10 names Quint, in which the D64 trial's bounded model was written, and section 7 names no outside product.
- Words: section 8's ways for Sesh are "ways", since a "choice" in this file is a constant of 2.2, and 2.2 now says so; 4.2 no longer says "stray claims"; R-8 and R-16 name the SETTLED rows they change; the list for the SPEC writer adds S-WORK-07 and SPEC section 5's introduction; R-10 and the F4 line give F4 to the Verus proof, which found it first, and to the barrier model, which confirmed it.
- Section 9 itself: the lines above now state what the cited runs show (F4, P1, P4, F5, F-M1, F-M8, Claims 2, Claims 4), P6's restatement has its line, and the "Not taken" list has the items it missed.

**Not taken from the review.**

- Fidelity: a caveat in R-19 and L-7 for the finite WINDOW. The repair of G-CHANGE closes the run instead, so L-7 stands as written.
- Consistency: Barrier answering a change with no receipt once its entry names a later change. `changes` keeps every change's receipt, so no change is left unanswered and none is answered without its receipt.
- Fidelity: Request's test reading the entry's change number. The op test is exact, and the entry no longer keeps a number.
- Consistency: L-8 in TAKEOVER's row. In gclose-fair-zf-nextneeded-r0, L-8 fails as it does under v2's value, by Claims 1, whose fix is applied (small/claims/RESULTS.md, TAKEOVER's row).
- Fidelity: reverting the header's date line and the list for the SPEC writer. Both are kept and recorded above.

**1 November: outside calls.** One reader read the outside-calls small model (small/calls/README.md, and RESULTS.md's "Protocol findings": F1 and F2, both confirmed by its refuter) and the notes the review left for 4.6. Each line says what changed, the finding, the run that shows the failure and how complete it is. No model has checked any change below as written here.

- F1 (X-1, SPEC S-DOOR-12): no step changes. 4.6 now says that a replaced holder's one late send can come after the new holder's status query reported the effect done and `Settle(q)` was journaled, that SendCall reads no lease, epoch or store, and what the protocol keeps of S-DOOR-12's "never sent again": no attempt is begun after `Settle(q)`, the done answer journaled. R-22 puts that reading to Sesh, with a lease fence as the other way; R-7 says F1 confirms its reading of S-WORK-07; the list for the SPEC writer gains S-DOOR-12 (4.6; R-7, R-22). Failure: a shortest-run search (BFS, stopped at the first failure) finds X-1 in 20 steps with one steal at `slice-d + MAX_CRASHES=0 + MAX_DROPS=0 + MAX_LAPSES=0` (out/R2-2.txt, 9,266 states), and in 21 with another actor's takeover and no steal at `slice-d + MAX_CRASHES=0 + MAX_STEALS=0 + MAX_FENCES=1 + MAX_DROPS=0 + MAX_LAPSES=0` (out/R3-2.txt, 10,639 states; the takeover is the model's Fence, which costs no fault; in the full kernel that takeover needs one earlier crash, small/calls/RESULTS.md F1), both under PerNodeLogSealed; a 21-step run with no duplicated request is replayed step by step under each log design (small/calls-replay/); with one crash and no steal, fence, drop or lapse, at `slice-d + MAX_STEALS=0 + MAX_DROPS=0 + MAX_LAPSES=0` (MAX_FENCES 0), the search ends with no failure (out/R1-3.txt, 4,455 states, exhaustive at that size). All three ran on the model before F2's change below; R1-3's result carries over to it by argument, since a crash loses the node's `began`. With F2's change below, the same run needs only CALL_TRIES 2, since the last attempt's query can now report done (argued). No property of section 5 changes: X-1 is the model's check of SPEC's words. The reading rests on valid and E-5, and is argued, not checked by a model.
- F2 (X-2, SPEC S-WORK-07): at a destination with a status query that is not at most once, End folds an unknown End on the last attempt to idle with last unknown, so Query, GotStatus and QueryTimeout run for it; done journals `Settle(q)`, and otherwise Begin stages the new record `Unsettled(q)`, key `digest(q, unsettled)`, which folds to `unknown`, valid when the call is idle at CALL_TRIES with last unknown, and staged only past G-QUERY. A transient End on the last attempt still ends the call unknown (3.2, 4.6, G-QUERY's row; R-23). "In flight" now covers a call waiting for its last attempt's query (3.2). E-5 counts `Unsettled(q)` as the outcome `unknown`. E-6 gains a clause, which is X-2's check: at a destination with a status query that is not at most once, no unknown End leaves the call `unknown`, and every `Unsettled(q)` follows a status query of attempt CALL_TRIES. That makes E-6 stronger; nothing is weakened. L-5 says how such a call ends, under the fairness it already assumes. The E-5, L-5 and E-6 witnesses add an `Unsettled(q)` and a `Settle(q)` after the last attempt's query (5.2, 5.3, 6). Failure: at `slice-d` with no fault, a shortest-run search finds X-2 in 19 steps (out/R1-2.txt, 204 states). Holding: the refuter's copy (small/calls-verify-2/), with the same fold and guards but the record named GiveUp and staged by a step of its own, on the build before the audit's fixes, held X-2 at `slice-d` (8,202,927 states, exhaustive, as its report states; its output files are empty after the power loss), with E-5 and E-6 as then worded holding and both its witnesses reached; L-5 was run there in review, as quiescence only (below). The text as written here is not yet checked by a model.
- The notes the review left for 4.6: q stays 3.2's call key, and 4.6 defines it no other way (no change). 4.6 now says that SendCall checks no lease, so a node past its lease can still send an attempt it began, and that LS-1 covers records only and no property asks that a send be made within its node's lease. E-4 now says that a repeat of a `Call` move after its window commits a new call with a new key (3.2, R-13), so it adds no second entry under the first key; the calls model's open point, that E-4 as worded would fail with a finite WINDOW, was written against the old key and is closed by R-13's rule by argument only, since every calls-model size has WINDOW none. Verus F8's E-4 and E-6 failure paths are closed the same way, by argument only.

**Not taken (outside calls).**

- F1's lease fence (the refuter's design): not taken; it is R-22's other way, for Sesh.
- F1's store re-read in SendCall: not taken. It narrows the window but cannot close it.
- F2's other way, rewording S-WORK-07 to S-DOOR-12's "before any resend": not taken. It reverses a rule Sesh adopted (prep/ANSWERS.md:420), and S-WORK-17 reads as S-WORK-07 does. S-DOOR-12 needs no note for F2: its "before any resend" asks less than S-WORK-07, not something else.
- The name GiveUp(q) for F2's record: not taken, since `GiveUp` names the message a `Close` carries. Begin stages `Unsettled(q)`, since Begin already holds G-QUERY's test.
- The model's rule that a destination with a status query honours keys or is labelled "may repeat": no SPEC note. S-DOOR-12 already labels every destination that does not honour keys (R-22).
- X-1 as a property: not added. Under R-22 the protocol's promise is that no attempt is begun after `Settle(q)`, which valid rules out and E-5 checks; X-1 stays the model's check of SPEC's words until Sesh rules.
- Plants Q3 and B1, not caught: a coverage note, not text. No property requires that a done answer settles a call (Q3), or bounds the sends per journaled Begin at a destination that is not at most once (B1; 5.4's fact 11 is not a property). Both ran on the build before the audit's fixes and are owed reruns; whether to add a property is left to the protocol's owner.
- E-1, E-2, E-4 and E-6 read ghost sends that the Verus model lacks, and the Verus model reads q as the `Call` record's position, which is also unique within one actor: notes for the proof files.
- Coverage left open is check bounds: `slice` with all four faults (stopped at 212.8M states), `e3` with retries and a steal (stopped at 164.9M) and `target` (simulation only, which never found X-1) are not exhaustive; MAX_FENCES is 1 at three sizes only; FENCE's and CLIENT_RETRY's second values are not switched; what a destination performs is not checked; liveness under fairness reaches a 28.3M-state graph at most.
- The model's reductions, audit fixes, label wording and size are model matters.

**1 November: outside calls, after review.** Two reviewers checked the outside-calls changes above: one for fidelity to the sources, one for runs that break them. These lines are their changes. No step changed; no model has checked any of them as written here.

- The done answer: 4.6, R-22, R-23, the S-DOOR-12 bullet for the SPEC writer and the F1 and X-1 lines above now name the journaled answer, `Settle(q)`, where they said "a done report", and say that a done answer GotStatus has not read when Begin goes ahead settles nothing. Run, with no fault and no replaced holder: from the slice start, Request of `Call(B, d)`, Begin(q, 1), SendCall, Perform with no reply, EndCall(q, 1, unknown), Query, QueryTimeout, AnswerStatus done, then Begin(q, 2) and SendCall send attempt 2 after the destination reported done (14 steps, argued); a not-done answer read first does what QueryTimeout does, and at attempt CALL_TRIES the same order journals `Unsettled(q)`. S-DOOR-12's "a query that fails ... the resend goes ahead" allows the run, so no property changes; the model's X-1 counts only sends after a `Settle(q)`, so no model run looked for it. R-22 puts it to Sesh with F1's runs.
- A destination that declares both a status query and at most once, which S-IR-04 allows: its unknown is never put to the query, since Query's guard needs "not at most once" (older than today). Run: Request, Begin(q, 1), SendCall, Perform with no reply and EndCall(q, 1, unknown), which ends the call unknown (8 steps, argued). R-23 now states the reading, S-DOOR-12's "instead" over S-WORK-07's "first put to the destination's status query", with asking the query as the other way, for Sesh; the list for the SPEC writer gains S-WORK-07 and S-DOOR-12; E-6's last sentence names destinations that are not at most once, as the clause before it does. No size has such a destination.
- Words: 3.4's `queried[n][q]` names `Unsettled(q)`, as 4.6 does. QueryTimeout's guard reads "q's latest attempt j0", since the new text uses "the last attempt" for attempt CALL_TRIES. The cost of F2's change is one more status query for each call whose last attempt ends unknown, whether it then ends answered or unknown (4.6, R-23). 4.6 and the notes line say that no property asks that a send be made within its node's lease, since E-1 and E-2 do cover a send by a node past its lease. R-23 ends "for Sesh to confirm". R-22 and the F1 line say that the 21-step run's takeover is the model's Fence, which costs no fault, and the F1 line gives each run its label's full size and says that the three ran before F2's change. The F2 line's clauses are reordered.
- Runs the review tried against F2's change, each stopped by a guard (argued): `Settle(q)` and `Unsettled(q)` both committed (each needs the call idle, and each ends that); `Unsettled(q)` staged twice across a takeover (G-POS, G-EPOCH, valid and G-DEDUP on `digest(q, unsettled)`, under each log design, under recoverTail and under FENCE's second value); an earlier attempt's status answer passing G-QUERY at CALL_TRIES (GotStatus needs tries = j0, and QueryTimeout reads only the latest attempt's request); `Unsettled(q)` with no query of attempt CALL_TRIES (G-QUERY then needs `queried[n][q]` = CALL_TRIES, which only that attempt's query sets). F1's runs take every step as before, since their Ends are at attempts 1 and 2, and F1 at CALL_TRIES 2 was traced by hand.
- L-5 on the refuter's copy, run in review through small/run.sh as quiescence at `slice-d` under PerNodeLogSealed: checked, 8,202,927 states, exhaustive (DFS with symmetry; small/calls-verify-2/runs.log), both its witnesses reached. That copy is the build before the audit's fixes, with GiveUp as a step of its own, so it is not the text as written here. L-5 under A-1 to A-3 (the fair-cycle search), and a rerun there of X-2, got no runner slot and were not run.

**Not taken from the review (outside calls).**

- "A done answer read before the query times out journals `Settle(q)`", for 4.6 and R-23: not taken as worded. GotStatus also takes a done answer after QueryTimeout while the call still waits, so the text says "read while the call waits".
- Writing "attempt CALL_TRIES" throughout the new text: not taken. Rewording QueryTimeout's guard removes the double meaning with one change.
- Dropping the question to Sesh on R-23: not taken. R-23 ends "for Sesh to confirm" instead, since its cost and its reading for a destination that declares both are for Sesh to confirm.
