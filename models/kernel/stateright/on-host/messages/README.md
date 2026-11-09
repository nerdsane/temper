# messages-model: messages between actors, as a small model

**What it is.** A Stateright model, in Rust, of one mechanism of the v2 kernel protocol
(`../../kernel-protocol.md`): how a message one actor commits reaches another actor, is decided
there once, and has its outcome journaled back (4.3). Deliver, Receive, ReceiveReply and EndUnknown
are written as 4.3 states them, each named check on one marked line. The rest of the kernel
(holders, takeovers, snapshots, faults, the control actor's version, the other app's deploys) is cut
to what those steps read and what can change it. **What it is not.** A proof: each result is "checked
to" a named size, or found by random walks. Results: `RESULTS.md`. Runs: `runs.log`, which git ignores.

**The main case is the host's.** The kernel runs as actors on a host with one handler at a time, atomic
writes and sends, durable replies, ownership checked at the reply, and a fence at the reply rather
than at the store. In the protocol that is FENCE = `RecheckOwnerBeforeReply` with NEW_OWNER_SNAPSHOT =
`BeforeFirstReply` (2.2, 4.9). The sizes named `reply-*` run it, and every property runs under them.
The store-fencing designs (FENCE = `AtAppend`, the three values of LOG_DESIGN) are kept at the fast
sizes as a comparison. LOG_DESIGN does not apply to `reply-*`: its designs refine a store that fences.

## The fence at the reply, as modelled

- **The store fences nothing.** `store_receive_in_its_area` takes any epoch's part into that epoch's
  area, at its next position (G-POS). A Snap starts its area, carrying the list its owner read.
- **Recheck.** `recheck` confirms a record only once it is stored and a read of the epoch record finds
  the node's own epoch (G-RECHECK). Only then does the view grow and `confirmed` run. The store's reply
  changes nothing, so no step reads it.
- **Every other reply and send passes the same test.** `reply_check_passes` guards Deliver and a repeat's
  answer. This is FENCE's row ("answers, replies or sends anything"), and what the host does; 4.3 and
  4.9's Recheck step alone do not say it, and without it M-4, S-2m and M-3 fail (F-M9, F-M10).
  `--set REPLY_CHECK=CommittedRecordsOnly` is that text.
- **Takeover.** `acquire` moves the epoch. `recover` reads `restore(a)` after that and stages it as its
  Snap, then on a later run, once the Snap is stored and rechecked, serves.
- **`restore(a)`** is the records of the last area. Positions are positions in that list, so a Snap has
  no position of its own, and a commit keeps its position, and its message's id, in every restore.
  The properties read `restore(a)` wherever section 5 names `store.log[a]`, as 5.1 says.

## Running

Every check goes through the shared runner: offline build (stateright 0.31.0 the only dependency),
memory capped at 7G with no swap, 4 threads, 20 minutes, one of 3 slots shared by the small models:
```
../run.sh messages check --mode=dfs --sym                   # the default size, reply-slice: a complete search in about a minute
../run.sh messages check --size=reply-o0 --set WORK=SendO --mode=dfs --sym
../run.sh messages check --size=reply-slice --check=quiescence --mode=dfs --sym   # L-4 as quiescence
../run.sh messages check --size=reply-o0 --set WORK=SendO --check=fair            # L-4 under A-1 to A-3
../run.sh messages/races check                              # every race, with its rule and without
grep -v '^#' checks.txt | while read -r name args; do ../run.sh messages check $args; done   # every reported run
```
`--mode=sim --runs=300000 --depth=400 --seed=11` walks at random. `--mode=shortest --show=<id>` prints a
shortest run to a failure or witness. `--set NAME=Value` sets a constant (NODES, WORK, SKEW, WINDOW,
MSG_BOUND, MAX_TIME, MAX_CRASHES, MAX_STEALS, MAX_DROPS, MAX_SKEWS, MAX_DEPLOYS, SNAPSHOTS, START), a 2.2
choice by name, LOG_DESIGN, REPLY_CHECK, REPEAT_ANSWER, TICK_TO or WITNESS.

## Sizes (2 nodes, MAX_TIME 2, one crash, one steal, one drop unless named)

`reply-<size>` is `<size>` with the fence at the reply.

| Size | What it is |
|---|---|
| slice, snap | 4.10's MSG slice: b, g, c; k1, k2 Send(C, Arm(C, 1)) on b; one Change; SKEW 0, WINDOW and MSG_BOUND none; free start. snap adds Snapshot of g, and Compact under the fence at the append; slice leaves them out by R9 |
| s1 | slice + k3 Spawn(1) on g, so messages are applied as well as refused; START=held (4.10's cut) |
| self, o0 | held; self: Create(B), an intent from b to b, a Send(C, ..); o0: the other app's o and a DeployOther (run with WORK=SendO) |
| c3 | held; three messages to g, no fault |
| n3, e4 | s1 with 3 nodes; s1 with 2 steals, so epochs reach 4 |
| w0, w1, o1 | slice, s1, o0 with S2's window constants: SKEW 1, WINDOW 6, MSG_BOUND 3, one skew step |
| w0m1 | w0 with one message and no crash or steal: M-1 with a finite WINDOW, complete |
| full | 3 nodes, free start, k1, k2 to g, k3 to o, Spawn, 2 steals, 2 drops, a deploy, snapshots, window constants |

## Steps and properties (protocol section, file:line)

| Protocol | Model |
|---|---|
| 4.3 Deliver (G-CONFIRMED, G-ORDER), Receive (G-CP, G-STALE, G-MDEDUP; G-SCHEMA in `decide_message`), ReceiveReply, EndUnknown | `src/steps.rs:534` (540, 548), 557 (563, 564, 569; `src/records.rs:208`), 610, 626 |
| 4.9 the fence at the reply: StoreReceive, Recheck (G-RECHECK), the check on other replies and sends, Sync, the Snap; `restore(a)` | `src/steps.rs:271`, 294 (299), 162, 345, 442; `src/state.rs:73` |
| 4.1 Request, StoreReceive, Sync, Acquire, AcquireAll, Recover; 4.9 recoverTail's test; 3.2 fold, valid; 4 stage; 4.1 confirmed | `src/steps.rs:222`, 237, 314, 362, 384, 401; `would_stage_same_record` 459; `src/records.rs:125`, 216; `src/steps.rs:173`, 196 |
| 4.2 Unload then Load; 2.1 Tick's bound; 4.5 Change, Adopt; 4.7 Snapshot, Compact; 4.8 faults | `src/steps.rs:498`; 508, `src/search.rs:385`; `src/steps.rs:653` to 685; 696, 709; 721 to 769 |
| 3.2 a message's id (R-13); 3.1 and 3.2 the app's rule for Send under a change | `MessageId` in `src/config.rs:16`; `app_allows`, `src/records.rs:188` |
| 5.2 M-1 to M-6, S-2m (S-2 for repeats, SC-5(b) for replies); AMO-1, POLL-1 | `src/properties.rs:88` to 181; needed witnesses 230 |
| 5.3 L-4 MessageEnds and its witness; A-1 to A-3 | `src/properties.rs:470`, 475; `src/fairness.rs:69` |
| R11 to R19, state identity and ghost bookkeeping | `src/search.rs` |

## The reduction, and what it rests on (RESULTS.md gives each argument)

The reduced rest may allow more than the protocol at 4.3's boundary, never less, except where a
property the Verus proof proves or a protocol step rules a behaviour out. R1 leases taken as valid.
R2 unread fields of Followers and down nodes cleared. R3 views as prefixes of what a load read. R4 no
epoch or `by` in stored records. R5 c kept as its version, which only grows. R7 the per-node seal as
epoch moves. R8 Unload and Load as one step. R9 snapshots on receivers only, Ship free. R10 MAX_BATCH 1
without Flush, and START=held (cuts 4.10 names). R11 dead wire entries dropped after the wire
properties saw them. R12 epochs by rank (with the fence at the append, as current or stale). R13 a stale
holder's part emptied once it can never be confirmed. R14 times no step reads set to 0, all kept when
a key can commit twice; Tick stops once no step reads a clock. R15 steps that only block their node
left out. R16 the app cut to what a decision reads. R17 node symmetry. R18, the fence at the reply: a
holder whose area a later Snap cut off is a Follower at once, and that area is forgotten. R19, the fence
at the reply: M-4 and S-2m read the wire as it is, since a run that drops a copy has a twin that keeps
it. R6, a Send under any version, is gone: the app's rule now lets it.

## Named choices (each an enum in `src/config.rs`, the protocol's first value first)

| Constant (DIFF) | First value / second value | What switching changes |
|---|---|---|
| FENCE (DIFF-03) | AtAppend / RecheckOwnerBeforeReply | **the second value is the main case**: the sizes `reply-*` |
| MSG_SEND (DIFF-12) | KernelRedeliversFromCommit / AtMostOnce | sent once at confirm; resends are app armings |
| MSG_ORDER (DIFF-13) | SenderLogOrder / Unordered | G-ORDER off |
| DEDUP_MEMORY (DIFF-14) | WindowWithResendBound / KeptForever | WINDOW and MSG_BOUND none |
| REJECTION (DIFF-15) | AlwaysJournaled / DroppedIfUndeclared | `ended` for an undeclared refusal |
| MSG_REFUSAL (new row) | RefusalCommitted / AppliedIdsOnly | a rule refusal commits nothing |
| CHANGE_TAKES_EFFECT (DIFF-25) | BarrierBeforeAnswer / WithinPollPeriod | G-CP and G-ADOPT off; polls |
| TAKEOVER (DIFF-28) | WhenOwnerLost / WhenNextNeeded | Acquire fair only when needed |
| LOG_DESIGN | PerNodeLogSealed / ZoneFollowers / Raft | fence scope; recoverTail. Only with FENCE = AtAppend |

Two readings, not choices of 2.2: REPLY_CHECK = EveryReplyAndSend / CommittedRecordsOnly (F-M9, F-M10);
REPEAT_ANSWER = FromIndexEntry / FromRecord, the text before R-12 (F-M3). TICK_TO = as-written /
first-bound, the text before F-M2.

## Race models

`races/` has one tiny model per finding, each with a field `rule` that removes the finding's rule. With
the rule in place every property must hold and every witness be reached. With it removed some property
must fail, and the run prints the shortest run. RESULTS.md has the table.

## Results (labels as section 6; every row, with its states, in RESULTS.md)

With the fence at the reply **no property fails at any size that finished**, with G-RECHECK on every reply
and send. Labels read "checked to messages <size> (DFS with symmetry reduction over nodes, exhaustive),
FENCE=RecheckOwnerBeforeReply and NEW_OWNER_SNAPSHOT=BeforeFirstReply", with the cuts named:

- `reply-slice` (5,684,209 states), `reply-o0`, `reply-c3`, `reply-w0m1`, `reply-s1` (15,094,178),
  `reply-snap` (12,168,801), `reply-self` (42,243,815), `reply-n3` (48,461,874): M-1 to M-6 and S-2m, each
  where its witness can occur. `reply-e4` with no drop (23,717,725).
- L-4 as quiescence at `reply-slice`, `reply-o0`, `reply-s1` and `reply-snap`; under A-1 to A-3 at `reply-slice`
  (22,561,528) and `reply-o0`.
- M-1 with a finite WINDOW, "assumes every clock within SKEW": `reply-w0m1` with the exact ghost.
- 300,000 random walks of at most 400 steps each (seed 11), no walk failing: w0, w1, o1, three messages with
  faults, e4 and full.
- **Stopped, so no result**: `r-self-q`, `r-w0-nofail`, `r-w0`, `r-e4` and `r-e4-merged`, each at the 1,140 s limit, on a machine other checks were sharing.

The comparison: `slice`, `o0`, `c3` and `w0m1` under PerNodeLogSealed, ZoneFollowers and Raft hold as before,
with every state count of the stateright BASELINE unchanged.

## Protocol findings (each with its shortest run in RESULTS.md)

| | Finding | Where it stands |
|---|---|---|
| F-M1 | Under the app's old rule no message carried cp 1, so G-CP was never tested | in the protocol and the model |
| F-M2 | 2.1's Tick bound ended checks before EndUnknown after a late recoverTail | in the protocol and the model; no such route with the fence at the reply |
| F-M3 | A repeat whose decision is below a snapshot could not be answered | in the protocol and the model |
| F-M4 | A key committed again after its window reused its message's id | in the protocol, and now run in the model: M-1 and M-3 hold |
| F-M5 | A message can end unknown, never sent, while its receiver serves | R-8 keeps way (a). **For Sesh: confirm, or choose (b)** |
| F-M6 | Sync re-reads a compacted position | in the protocol and the model; not reachable with the fence at the reply |
| F-M7 | Two rows of 2.2 left out M-2 | in the protocol; both failures repeat |
| F-M8 | Deliver has no epoch test, so a replaced holder may deliver | R-14, for the store that fences; with the fence at the reply see F-M9 |
| **F-M9** | **With the fence at the reply a replaced holder's Load can read a Send no holder answered. As 4.3 is written it delivers it, and a later Snap leaves the commit out: M-4 fails in 14 steps** | **new. Proposed: Deliver takes G-RECHECK** |
| **F-M10** | **The same Load gives it a decision no holder answered, and 4.3 answers a repeat from it: S-2m fails in 18 steps, M-3 after it** | **new. Proposed: the repeat's answer takes G-RECHECK** |

## Open

- Not modelled: leases and LS-1, the barrier (c is its version), batches and Adopt's drop, pipelined
  writes, LD-1's streams, client answers, second values of choices that do not act in 4.3.
- The host's facts come from the seam in the build's architecture page and the protocol's FENCE row, not
  from the host's code. A conformance scenario should check that the host's reply check also covers a
  handler that wrote nothing, a repeat's answer, and a resend from the outbox (F-M9, F-M10).
- For Sesh: F-M9 and F-M10's text, R-8's choice (F-M5), which the model keeps at way (a), and R-13.
