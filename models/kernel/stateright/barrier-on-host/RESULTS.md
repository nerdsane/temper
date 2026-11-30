# barrier-on-host: runs

8 November 2026. Every run went through `../run.sh`, using `results.sh`, on the code in this commit. Each run also has a line in `runs.log`, which git leaves out. Nothing here is a proof. "ok" means the search finished with the property holding at that size, and "no result" means the search stopped, which is never a pass.

Columns: moves, replies and reads are the first two promises. answered is the third. answer kept, reply kept and adopted kept are the host's facts and P4's cause. none open is the stricter reading (section 2 of DESIGN.md), and appears only in the run that turns it on.

## Tables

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

## Each guard, planted out, at `small`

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

## Every run ends

`--check=cycles`, one thread: no state reaches itself at `slice` (7,920,390 states), `small-n3` (19,055,044), `two-nohandoff` (5,352,063) or `one` (10,272), so L-7 read at the ends of runs is exact at those sizes.

## Later runs, 10 November

By an agent that did not write this model, on this folder unchanged since `4863de625`, from the model's own binary with a 10G address-space cap (`../run.sh`'s systemd scope has no user bus on the workspaces). Workspace temper-v2-3.

| Run | States | s | Result |
|---|---|---|---|
| `small-two`, DFS, `--time=1100` | 30,056,202 | 247.1 | every property holds, every witness reached |
| `small-two --check=cycles` | 30,056,202 | 619.3, one thread | no state reaches itself, so every run ends |

So two changes at once are checked with hand-offs too. The `small-two` row above stopped at its 240 s limit, and no result came from the model.

**What "adopted kept" is.** `each_adopted_change_is_in_every_later_restore` is S-POLICY-04's "nothing takes effect before its commit", not only P4's cause. With G-RELEASED out it is the only property that fails, at one change (the table above) and at two with hand-offs cut (`small-two HANDOFFS=0`, `PLANT=AdoptStoredChange` 12,438,608 states, `PLANT=PublishBeforeCheck` 15,571,967, on a copy whose added switches were off and whose `small` count matched this one's). The three promises above it hold without G-RELEASED here only because a change's id is never reused. So G-RELEASED is that promise's rule, and `../barrier-on-host-asks` names the property for it.

`../barrier-on-host-asks-held` also makes steps of three things this model takes as given: the node list (the answer here looks at every life at the moment it answers), a handler running across the adopt, and a node-local task's replies.

## Shortest runs

A restore shows as `id:rules`, with `!` when the record landed late. `adopted/acked` lists each node. Actor a0 is the control actor, a1 is b.

### (b): a late write comes back through a restore

```
     1. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. DecideMove { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: true, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. ReplyCheck { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     5. Publish { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     6. Lapse { node: 0, lost: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     7. Adopt { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 1/0 0/0
     8. Ack { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 1/1 0/0
     9. Answer { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
    10. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 1, node: 1, what: Record(Record { id: 2, is_change: false, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore [2:0!]; pointer 1; answered 1; adopted/acked 1/1 0/0
```

### (c): the same run, with no flag

```
     1. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. DecideMove { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: true, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. ReplyCheck { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     5. Publish { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     6. Answer { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 1; adopted/acked 0/0 0/0
     7. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 1, node: 1, what: Record(Record { id: 2, is_change: false, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore [2:0!]; pointer 1; answered 1; adopted/acked 0/0 0/0
```

### (a) by lease record: the same run

```
     1. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. DecideMove { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: true, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. ReplyCheck { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     5. Publish { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     6. Lapse { node: 0, lost: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     7. Adopt { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 1/0 0/0
     8. Ack { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 1/1 0/0
     9. Answer { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
    10. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 1, node: 1, what: Record(Record { id: 2, is_change: false, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore [2:0!]; pointer 1; answered 1; adopted/acked 1/1 0/0
```

### (a) by lease record, with no clock: a stale read is answered

```
     1. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: true, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. ReplyCheck { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. Publish { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     5. Lapse { node: 0, lost: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     6. Adopt { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 1/0 0/0
     7. Ack { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 1/1 0/0
     8. Answer { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
     9. DecideRead { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
    10. ReplyCheck { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
```

### (b) with the tail dropped: a replied move is lost

```
     1. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. DecideMove { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: true, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. ReplyCheck { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     5. Publish { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     6. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 1, node: 1, what: Record(Record { id: 2, is_change: false, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore [2:0]; pointer 1; answered 0; adopted/acked 0/0 0/0
     7. ReplyCheck { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore [2:0]; pointer 1; answered 0; adopted/acked 0/0 0/0
```

### (c) with the tail dropped: a replied move is lost

```
     1. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. DecideMove { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: true, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. ReplyCheck { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     5. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 1, node: 1, what: Record(Record { id: 2, is_change: false, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore [2:0]; pointer 0; answered 0; adopted/acked 0/0 0/0
     6. ReplyCheck { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore [2:0]; pointer 0; answered 0; adopted/acked 0/0 0/0
     7. Publish { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 1 restore [2:0]; pointer 1; answered 0; adopted/acked 0/0 0/0
```

### One node, drain planted out: a write lands after the answer

```
     1. DecideMove { node: 0, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 down 0/0
     2. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 down 0/0
     3. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 2, is_change: true, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [2:0]; a1 owner Some(0) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 down 0/0
     4. ReplyCheck { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [2:0]; a1 owner Some(0) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 down 0/0
     5. Publish { node: 0 }
        a0 owner Some(0) epoch 1 restore [2:0]; a1 owner Some(0) epoch 1 restore []; pointer 2; answered 0; adopted/acked 0/0 down 0/0
     6. Adopt { node: 0 }
        a0 owner Some(0) epoch 1 restore [2:0]; a1 owner Some(0) epoch 1 restore []; pointer 2; answered 0; adopted/acked 2/0 down 0/0
     7. Ack { node: 0 }
        a0 owner Some(0) epoch 1 restore [2:0]; a1 owner Some(0) epoch 1 restore []; pointer 2; answered 0; adopted/acked 2/2 down 0/0
     8. Answer { node: 0 }
        a0 owner Some(0) epoch 1 restore [2:0]; a1 owner Some(0) epoch 1 restore []; pointer 2; answered 2; adopted/acked 2/2 down 0/0
     9. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: false, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [2:0]; a1 owner Some(0) epoch 1 restore [1:0!]; pointer 2; answered 2; adopted/acked 2/2 down 0/0
```

### The pick, G-ADOPT planted out: a replaced node comes back under old rules

```
     1. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. HandOff { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner None epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: true, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner None epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. ReplyCheck { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner None epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     5. Publish { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner None epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     6. CountActor { node: 0, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner None epoch 1 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     7. Adopt { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner None epoch 1 restore []; pointer 1; answered 0; adopted/acked 1/0 0/0
     8. Ack { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner None epoch 1 restore []; pointer 1; answered 0; adopted/acked 1/1 0/0
     9. CountActor { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner None epoch 1 restore []; pointer 1; answered 0; adopted/acked 1/1 0/0
    10. Answer { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner None epoch 1 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
    11. Claim { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 2 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
    12. Recover { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 2 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
    13. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 2, node: 1, what: Snapshot([]) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 2 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
    14. DecideMove { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 2 restore []; pointer 1; answered 1; adopted/acked 1/1 0/0
    15. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 2, node: 1, what: Record(Record { id: 2, is_change: false, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(1) epoch 2 restore [2:0!]; pointer 1; answered 1; adopted/acked 1/1 0/0
```

### Adopting a stored change: it drops out of history (P4's cause)

```
     1. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. Claim { node: 1, actor: 0 }
        a0 owner Some(1) epoch 2 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. Recover { node: 1, actor: 0 }
        a0 owner Some(1) epoch 2 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: true, rules: 0, late: false }) }
        a0 owner Some(1) epoch 2 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     5. Adopt { node: 0 }
        a0 owner Some(1) epoch 2 restore [1:0]; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 1/0 0/0
     6. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 2, node: 1, what: Snapshot([]) }
        a0 owner Some(1) epoch 2 restore []; a1 owner Some(1) epoch 1 restore []; pointer 0; answered 0; adopted/acked 1/0 0/0
```

### Written, never replied, still open after the answer

```
     1. Claim { node: 0, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 2 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. DecideChange { node: 0 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 2 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. DecideMove { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 2 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. StoreReceive { upload: 0 } Upload { actor: 0, epoch: 1, node: 0, what: Record(Record { id: 1, is_change: true, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     5. ReplyCheck { node: 0, actor: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     6. Publish { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore []; pointer 1; answered 0; adopted/acked 0/0 0/0
     7. Recover { node: 0, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore []; pointer 1; answered 0; adopted/acked 1/0 0/0
     8. Ack { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore []; pointer 1; answered 0; adopted/acked 1/1 0/0
     9. Adopt { node: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore []; pointer 1; answered 0; adopted/acked 1/1 1/0
    10. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 1, node: 1, what: Record(Record { id: 2, is_change: false, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore [2:0]; pointer 1; answered 0; adopted/acked 1/1 1/0
    11. ReplyCheck { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore [2:0]; pointer 1; answered 0; adopted/acked 1/1 1/0
    12. Ack { node: 1 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore [2:0]; pointer 1; answered 0; adopted/acked 1/1 1/1
    13. Answer { node: 0 }
        a0 owner Some(0) epoch 1 restore [1:0]; a1 owner Some(0) epoch 2 restore [2:0]; pointer 1; answered 1; adopted/acked 1/1 1/1
```

### Written, never replied, dropped

```
     1. Claim { node: 0, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 2 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     2. Recover { node: 0, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 2 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     3. DecideMove { node: 1, actor: 1 }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 2 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
     4. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 1, node: 1, what: Record(Record { id: 1, is_change: false, rules: 0, late: false }) }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 2 restore [1:0]; pointer 0; answered 0; adopted/acked 0/0 0/0
     5. StoreReceive { upload: 0 } Upload { actor: 1, epoch: 2, node: 0, what: Snapshot([]) }
        a0 owner Some(0) epoch 1 restore []; a1 owner Some(0) epoch 2 restore []; pointer 0; answered 0; adopted/acked 0/0 0/0
```
