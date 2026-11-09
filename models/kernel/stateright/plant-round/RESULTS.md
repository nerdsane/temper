# The independent plant round, and the review of barrier-on-host

8 November 2026. This is the round protocol 4.10 asks for, on `../on-host/log`, `../on-host/timers` and `../barrier-on-host`, by an agent that did not write those models. Each plant comes from SPEC's planted defects, from 4.10's table, or from reading the model for a rule its author did not plant. `plants.py` holds each one as its exact edit to a scratch copy, so the models' own folders stay untouched, and it runs a complete search at the size named, through a copy of `../run.sh`.

A number after a property is the length of the run its search printed. For the log and timers models a parallel search prints an upper bound, and for barrier-on-host a shortest run. "NOT CAUGHT" means a complete search with every property holding. A stopped search is no result.

## In short

- **Every plant is caught or explained**: 18 on the log model, 17 on the timers model and 18 on barrier-on-host, each with its result below.
- **SPEC's named defects are caught** by the check the entry names, with the fence-past-epoch-3 variant missed below its bound and caught above it, as C-11 asks.
- **One thing no property reads:** a host's give-up with no failed delivery, on the timers model. It goes with F-T1, which is with Sesh.
- **The review found no error in barrier-on-host's model.** It found rules the model does not lean on and windows it does not show (below). Its design stays for Sesh to decide.
- **Sizes.** A plant can grow the state space past what the model's own size takes. Those are run smaller, or by the shortest-run search, and each row names which. Exit 137 is the memory cap, and it is no result.

## The log model

| Plant | What it removes or weakens | Size | Caught by |
|---|---|---|---|
| `reply-fence-gone` | G-RECHECK: a reply needs no owner check (C-11, S-CLUSTER-05) | two-nodes | SC-5r (40), R-1 (40), L-2q (40) |
| `reply-fence-gone-past-epoch-3` | the same, past epoch 3, at a size that stops at epoch 3 (C-11's variant) | two-nodes | NOT CAUGHT |
| `reply-fence-gone-past-epoch-3-at-4` | the same, at a size that reaches epoch 4 | small MAX_STEALS=2 MAX_CRASHES=2 | SC-5r (39), R-1 (39), L-2q (39) |
| `reply-before-the-store` | a reply passes before its write is stored (S-LOG-02) | small | SC-5r (25), S-4 (24), R-1 (25), L-2q (25) |
| `first-reply-before-the-snap-is-stored` | NEW_OWNER_SNAPSHOT: a new owner replies before its `Snap` is stored | two-nodes | SC-5r (31), SC-3 (31), S-4 (31), R-1 (31), L-2q (31) |
| `restore-takes-the-newest-area-snap-or-not` | 4.9: restore takes the newest area, `Snap` or not | two-nodes | SC-5r (40), R-1 (40), L-2q (40) |
| `restore-takes-the-longest-list` | 4.9: restore picks by length, not by epoch | two-nodes | SC-5r (29), SC-2r (28), S-4 (28), R-1 (29), L-2q (29) |
| `restore-reads-every-epochs-files` | 4.9: restore reads every area's writes | two-nodes | SC-5r (32), SC-2r (32), SC-3 (32), S-4 (31), L-2q (32) |
| `late-write-lands-in-the-newest-area` | 4.9: a late write lands in the newest area, not its own | two-nodes | SC-2r (30), SC-3 (30), S-4 (30), L-2q (28) |
| `snap-loses-its-newest-commit` | a `Snap` drops the last commit it listed | two-nodes | SC-5r (36), R-1 (36), L-2q (36) |
| `snap-is-never-stored-before-serving` | S-CLUSTER-05's variant: no first snapshot | two-nodes | SC-5r (38), S-4 (38), R-1 (38), L-2q (38) |
| `epoch-reused-when-the-owner-is-down` | G-BUMP: no new epoch when the owner is down | two-nodes | SC-1 (28), S-4 (26), L-2q (27) |
| `reclaim-keeps-the-epoch` | G-BUMP: a node's own reclaim keeps the epoch | two-nodes | S-4 (26), L-2q (25) |
| `write-of-unknown-fate-is-forgotten` | G-SETTLE: a write of unknown fate is never resent | two-nodes | L-2q (27) |
| `load-gives-an-empty-view` | G-LOAD: a load reads nothing | two-nodes | SC-5r (36), SC-3 (36), S-4 (36), R-1 (36), L-2q (36) |
| `read-on-an-unloaded-actor` | G-LOAD: a read on an unloaded actor | two-nodes | R-1 (30) |
| `check-against-memory-after-unload` | S-LOG-01's variant: checks against memory after an unload | two-nodes | NOT CAUGHT |
| `position-not-checked` | G-POS: a part lands at any spot | two-nodes | NOT CAUGHT |

Three are not caught, each for a reason in the model, and none is a hole in a property. `reply-fence-gone-past-epoch-3` is C-11's variant, at a size below its bound, and the next row catches it. `check-against-memory-after-unload` changes nothing a reply can show: while a holder keeps its epoch no one else writes under it, so its memory is the log, and once it is replaced its replies die at the gate. So under a fence at the reply S-LOG-01's stale-memory variant lives in a replaced holder's load, F-L2, which the log model's race `repeat_reply_rechecks_owner` shows. `position-not-checked` has no work to do with one write in flight, as `COMPARISON.md` says of G-POS. The race `resend_fills_the_same_spot` catches it.

## The timers model

| Plant | What it removes or weakens | Size | Caught by |
|---|---|---|---|
| `fire-needs-no-live-arming` | G-LIVE: a fire needs no live arming | two-armings --mode=shortest --stop=SC-4 | SC-4 (16, shortest) |
| `fire-before-its-due-time-two-armings` | G-DUE and the row both gone | two-armings | S-5a (34) |
| `fire-before-its-due-time-one-arming` | G-DUE, with one live arming (F-T3) | small | NOT CAUGHT |
| `fire-before-its-due-time-row-only` | G-DUE, with two live armings | two-armings | S-5a (34) |
| `lost-wake-three-nodes` | G-WAKE: an unload loses the row (S-WORK-03) | three-nodes | NX-2 (29), L-3q (29) |
| `lost-wake-three-nodes-clients-at-any-time` | the same, with client moves at any time | three-nodes CLIENTS_STOP=0 | NX-2 (29) |
| `a-due-row-does-not-load-the-actor` | G-WAKE: a due row does not load the actor | three-nodes | L-3q (28) |
| `next-is-read-before-the-move` | 3.2's `next`: taken from the state before the move | two-armings | NX-1 (34), NX-2 (34), L-3q (24) |
| `new-owner-has-no-row` | OPEN-5: a new owner does not read `next` | two-armings | NX-2 (31), L-3q (31) |
| `failed-delivery-clears-the-row` | at least once: a failed delivery clears the row | two-armings | NX-2 (31), L-3q (31) |
| `fire-stamped-with-true-time` | S-5(a): a fire is stamped with true time | two-armings | S-5a (34) |
| `give-up-with-no-failed-delivery` | a give-up with no failed delivery | two-armings | NOT CAUGHT |
| `cancel-ends-every-arming` | 3.1's cancel: ends every arming | default | NX-1 (34), NX-2 (34), L-3q (34) |
| `restore-reads-every-epochs-files` | 4.9: restore reads every area's writes | two-armings | SC-4 (43), S-5a (40), NX-1 (40), NX-2 (37), L-3q (37) |
| `fire-while-a-write-is-in-flight` | one handler at a time | two-armings --mode=shortest --stop=SC-4 | SC-4 (15, shortest) |
| `reply-fence-gone` | G-RECHECK, as in the log model | small | NOT CAUGHT |
| `snap-is-never-stored-before-serving` | S-CLUSTER-05's variant: no first snapshot | small | NX-2 (30) |

**A property nothing reads.** `give-up-with-no-failed-delivery`: a host that gives up on a timer it never tried to deliver ends the arming, and no property fails. S-WORK-03 says a due timer fires or its give-up is journaled, and L-3 takes either, so as they stand a give-up with no failed delivery is allowed. That belongs with F-T1, which is with Sesh, as a sentence for his answer: "only after a failed delivery". `GiveUp(j)` stays as it is until then.

**One row is not caught because this model reads the restore only.** `reply-fence-gone` at `small` passes, and larger sizes ran out of the memory cap or the time with that plant in. `COMPARISON.md` says so: with G-RECHECK removed a fire passes the fence and disappears, and no restore shows a trace of it. The log model catches the rule. So S-CLUSTER-05's "or one arming firing twice" is not this model's catch, and the proof's `each_timer_fires_at_most_once` is the one that says it for any size.

`fire-before-its-due-time-one-arming` is F-T3, as 2.3 and section 6 now say, and `lost-wake-three-nodes-clients-at-any-time` is finding (9): with client moves at any time L-3q does not catch the lost wake. NX-2 still does, in both.

## Barrier-on-host

| Plant | What it removes or weakens | Size | Caught by |
|---|---|---|---|
| `answer-once-the-up-nodes-acked` | C-11's variant: answer once the nodes that are up have acked | small | moves (10) |
| `answer-once-all-but-one-acked` | S-CLUSTER-05's variant: every node but one | small | moves (9), replies (9), reads (9) |
| `ack-ignores-an-upload-on-its-way` | G-DRAIN: a write on the wire does not hold the ack | small | moves (17) |
| `ack-ignores-a-reply-waiting` | G-DRAIN: a reply waiting does not hold the ack | small | replies (11) |
| `pointer-can-go-back` | the pointer can move back | small-two HANDOFFS=0 | moves (22), replies (22), reads (22) |
| `count-an-owner-on-any-ack` | G-COUNT: any ack, for any change, counts | small-two HANDOFFS=0 | moves (17), replies (17), reads (17) |
| `answer-a-change-before-its-check` | answer the view's change, not the released one | small | NOT CAUGHT |
| `answer-from-the-view-with-no-pointer-guard` | the same, and no pointer guard, at two changes | small-two HANDOFFS=0 | moves (15), replies (14), reads (15), answer kept (13) |
| `restore-takes-the-newest-epoch-snapshot-or-not` | 4.9: restore takes the newest area, snapshot or not | small | NOT CAUGHT |
| `read-only-reply-skips-the-owner-check` | section 0: a reply from a handler that wrote nothing skips the check | small | replies (13), reads (13) |
| `a-live-nodes-upload-is-lost` | a live node's upload may be lost | small | answered (9) |
| `new-control-holder-forgets-the-change-in-its-view` | a new holder of c forgets a change in its restore | small | answered (14) |
| `control-actor-is-handed-off` | OPEN-2: c may be unloaded | small | NOT CAUGHT |
| `count-a-handed-off-actor-as-acked-by-nobody` | G-COUNT: an actor counts with no look at its owner | small | moves (9), replies (9), reads (9) |
| `restart-keeps-the-old-lifes-adopted-change` | a restart keeps the old life's adopted change | small-spare | NOT CAUGHT |
| `claim-reads-the-pointer-before-it-holds` | G-ADOPT: a new owner does not read the pointer | small | moves (15), replies (15), reads (15) |
| `scan-skips-the-third-actor-at-two-actors` | 4.10's size-dependent plant, at two actors | small | NOT CAUGHT |
| `scan-skips-the-third-actor-at-three-actors` | the same, at three actors | small-g | moves (14), replies (14), reads (14) |

Moves, replies, reads and the rest are the short names `DESIGN.md` section 7 uses. Each plant not caught is explained in the review below, except `scan-skips-the-third-actor-at-two-actors`, which cannot act at two actors, so its next row is the catch.

## SPEC's named defects

| Defect | Where it is here | Result |
|---|---|---|
| C-11: drop the ownership check from the reply step | `reply-fence-gone` in log and timers, `read-only-reply-skips-the-owner-check` in barrier-on-host | caught |
| C-11: a fencing bug that shows only past a small bound, past epoch 3 | `reply-fence-gone-past-epoch-3`: not caught below epoch 4, caught at `small` with 2 steals and 2 crashes; and the proof's plant `host_lets_a_replaced_holder_reply_past_generation_3` | as C-11 asks |
| C-11: answer a deploy once the nodes that replied have adopted it | `answer-once-the-up-nodes-acked` | caught |
| C-11: a production commit path that writes a timer row after the commit | not a model plant: 4.10 gives it to the trace check | not here |
| S-CLUSTER-05: a holder releases a reply under an older epoch | `reply-fence-gone` | caught |
| S-CLUSTER-05: answer a deploy with every node but one, whose lease lapsed, acked | `answer-once-all-but-one-acked` | caught |
| S-CLUSTER-05: restore without the new holder's first snapshot | `snap-is-never-stored-before-serving` and `restore-reads-every-epochs-files` | caught |
| S-LOG-02: a client sees a reply before the store holds it | `reply-before-the-store` | caught, at `small`; at `two-nodes` the plant ran out of memory, no result |
| 4.10's size-dependent plant: a barrier scan that skips the last actor only when there are three or more | `scan-skips-the-third-actor-at-*` | not caught at two actors, where it cannot act; caught at three |

## The review of barrier-on-host's model

I read `DESIGN.md`, `src/model.rs` and `src/props.rs` against protocol 4.5 and 4.9, SPEC section 0 and S-CLUSTER-01's status and default lines. I found no step that makes a promise hold by accident, and no property that reads something the model cannot break. These are the points for whoever decides on it.

**Sound as far as I can follow it.**

- `every_started_node_acked` and `count_actor` read the state at the moment of the answer, after the pointer moved, so a node that starts later reads the pointer on its claim and is safe uncounted, as DESIGN says.
- A count holds up after a later takeover: the pointer moved before the count, and a later owner reads it (G-ADOPT).
- A hand-off needs the owner's snapshot stored and nothing in flight, so an actor with no owner has every older area under a stored snapshot.
- `ack` reads the wire as well as the hold, so a fenced write still on its way blocks an ack. That is DESIGN's reason R-5's "or its epoch is lost" cannot stand on this host.
- `each_change_is_eventually_answered` is only as strong as `--check=cycles`, which shows no state reaches itself: every run ends, so "some step is enabled" cannot hide a stuck change. Any change to the steps needs that check again.

**Rules the model does not lean on.** Each plant below changes nothing a property reads, and each is explained, not a hole in a property:

- `restore-takes-the-newest-epoch-snapshot-or-not`. An area is created when its first file lands, and a node's first file is its snapshot, so the newest area always has one. The rule is the log model's to test, whose areas exist from the claim, and there the plant is caught. A host whose owner writes anything before its snapshot would not be covered here.
- `answer-a-change-before-its-check`. The answer also needs the pointer to have moved, and the pointer moves only on a released change. With two changes and that guard out too it is caught (`answer-from-the-view-with-no-pointer-guard`): a count for the older change would answer the newer one.
- `control-actor-is-handed-off`. Barrier-on-host keeps its promises with c unloaded, since a new holder rebuilds its view from the restore. So "c is never unloaded" (section 8, OPEN-2) is a cost choice here and not a safety rule.
- `restart-keeps-the-old-lifes-adopted-change`. A crashed life never runs again, so `this.adopted = 0` in `crash` and `fenced_writes.clear()` only merge states.

**What the model does not show, and DESIGN says only in part.**

- **The list of nodes is read in one step with the answer.** DESIGN has a list, read after the pointer moved, then an answer later. A node that starts between a list read before the swap and the swap could claim under the old pointer and go uncounted, so the order matters, and no plant can show it because the model has no such window. Argued, not run.
- **A restore is one step.** So is the claim's pointer read relative to the restore. A restore read in parts is safe by argument, as the log model's README says.
- **The stricter reading of "visible".** The model reaches `a_written_unreplied_move_is_open_after_the_answer`: a move written before the answer, never replied to, carried by a snapshot after it. That is the point S-CLUSTER-01's default line leaves with Sesh. `SETTLE_FENCED_WRITES` is the checked way to close it.
- **Departures from SPEC's words, each for Sesh already.** A pointer object where section 0 and S-EVOLVE-03 say the control actor's holder is read; G-RECHECK dropped from Barrier, where section 0 says every reply passes the check. The second only allows more runs, and the host's gate would check the answer anyway, so it costs the model nothing.
- **Plants only at `small` and its neighbours.** No plant ran at `slice`, the model's default, which has a second steal.

**The author's own plants.** The eleven `PLANT=` switches in `src/model.rs` were not rerun here, since they are the author's. This round's plants are edits to a copy and overlap them in part, reaching the same properties.

## How to run it

```sh
./plants.py log                        # or timers, or barrier-on-host; or name plants after it
```
