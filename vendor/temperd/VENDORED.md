# The pinned runtime

A copy of temperd, private until the swap. How it ships in the public repo is settled before then.

## What it is

One merge, with three parents, of these commits of `upstream/temperd`:

| Branch | Commit |
| --- | --- |
| main | 52b9a62391ead0b9a7161d7f831f99234731ccb5 |
| durable-timers | 641b9410a6ba9d8daa8326a06b801840d9f1dd4e |
| messaging | 25eb7c8b16119c37ae6e90500c51ba2bd01fe91b |

The merge is commit bd9a7342ca81452986ed57b739b7a28f0fef4402 of a scratch clone, never pushed. This
tree starts as that merge's tree, with no `.git`.

## What the merge had to settle

Every line below is in the merge itself, so a patch list starts clean.

- Where both branches added to one list, both stay: the workspace members and `scripts/check.sh`,
  `IoId`, `Step`, the harness's journals, the soak commands, the swarm's kinds, the docs' tables.
- `temperd-timers` joins the crate lists of `scripts/run_tests.py` and `scripts/check_fast.py`.
- `Output::Held` carries an optional message and the entries it retires, so Messaging's harness and
  journal read it that way. Their tuning and bucket reads take the new fields and `Delete`.
- The harness's mailbox check, new with timers, reads through a router's names for messages.
- A wake loops back to its own node on a node with Messaging too, as the timers branch left it.
- `NEVER_TAKEN` is an exact list. The timer storm's gains the seven give-up probes, since only
  Messaging gives up a record. The messaging storm's loses "give-up asked of a node not live", which
  it now takes.

Its quick tests pass on the merge: `scripts/run_tests.py --lane free`, 479 tests, 0 failed, 1 ignored.

## Patches

Each is one commit on this repo's history, small enough to offer back.

| Commit | What | Why |
| --- | --- | --- |
| Vendored harness: Cluster runs any Actor, with the test actor as its default | `crates/dst`: `Cluster<A = TestActor>`, `Exec<A>`, `Host<A>`, journals take any actor | v2 runs its own actor on the real engine under this harness |
| Vendored harness: the audit treats any other actor as opaque | `crates/dst`: audit, timers audit, messaging | It keeps what holds for any actor and skips what reads the test actor's messages. Two later patches here give back what this one took too far: all rows, and a reply's check |
| Vendored harness: handlers are polled under their node's clock | `crates/dst/src/exec.rs` | Production code reading the clock in a handler reads the simulated, skewed one |
| Vendored harness: a step can carry another actor's message body | `crates/dst/src/exec.rs`: `Op::Body` | The body of a message for another actor |
| Vendored harness: a frame can arrive twice or pass another | `crates/dst`: `Step::NetCopy`, `Step::NetPass`, `net_disorder_steps` | Duplicated and reordered messages. The test actor's storms do not take them |
| Vendored simulated disk: lost syncs, a crash inside a commit, and what a power loss tore | `crates/simdisk`, `crates/dst`: `Step::LoseSyncs`, `Step::CrashInCommit`, `PowerLoss` | Lost fsync, a crash between a commit's writes, and knowing a write was torn |
| Vendored simulated disk: a power loss ends lost syncs | `crates/simdisk` | Undone below: lost syncs are the disk's, and a power loss ends them no more than a crash does |
| Vendored execution: a handler's context knows its epoch | `crates/execution`, `crates/runtime`, `crates/dst`: `Ctx::epoch` | The seam's transaction gives the machine its holder's epoch |
| Vendored harness: a name for a list of rows | `crates/dst/src/lib.rs` | This tree's own lint refuses the full type on `committed_rows`, in the next patch, which it goes with when offered back. The repo's gate does not lint `vendor/` |
| Vendored harness: what the routers say and what a node has committed can be read from outside | `crates/dst/src/lib.rs`: `record_outputs`, `take_outputs`, `committed_rows` | The trace hash and the invariant hook |
| Vendored harness: the bucket's owner record can be read from outside | `crates/dst/src/lib.rs`: `owner_of` | Checks that compare a holder's epoch with the owner record |
| Vendored simulated disk: a commit's writes can be counted, a disk can fill | `crates/simdisk`: `writes`, `take_ran_out`, `fill`, `take_refused`, lost syncs counted only with new bytes | A crash after its commit told from one inside it, and a full disk |
| Vendored harness: what a fault did is recorded where it happened | `crates/dst`: `Harm`, `Landed`, `Cluster::landed`, `recovering`, `largest_commit_writes`, `boots` | A fault that changed nothing leaves no record, whatever a step asked for |
| Vendored harness: a network split, a frame held back, and what each did | `crates/dst`: `Step::NetSplit`, `Step::NetHold`, `Net::is_split`, `Net::held_until` | A sustained split and a real delay, which single-link breaks and moving every clock are not |
| Vendored harness: a clock can jump ahead, and take an actor from a live holder | `crates/dst`: `Step::ClockAhead` | A holder replaced while it is still serving |
| Vendored harness: a node lost with its disk, a disk that fills, and what damage did | `crates/dst`: `Step::LoseNode`, `Step::DiskFull`, `committed_timers`, harm for a damaged upload and a disk error | The rest of the faults the standard names |
| Vendored simulated disk: a byte can change where it lies | `crates/simdisk`: `corrupt`, `crates/dst`: `Step::CorruptDisk` | A disk that returns what no one wrote |
| Vendored simulated disk: every change counts, and a failed disk stays failed | `crates/simdisk`: `spend_write`, `crates/dst/src/disk.rs` | A crash can land between any two changes: writes, truncates, syncs, files made, replaced or deleted |
| Vendored simulated disk: lost syncs go on through a power loss | `crates/simdisk` | Undoes the patch above that ended them |
| Vendored harness: harm counts as in recovery only on the node it hits | `crates/dst`: `Cluster::harmed`, `Landed::node`, `node_recovering` | A fault on a healthy node beside a recovering one is not a fault in recovery |
| Vendored harness: a crash can land in any disk work | `crates/dst`: `Step::CrashInWork` in place of `Step::CrashInCommit`, `WorkCrash`, `Harm::DiedInWork` | Crashes inside an install, a capture, a rollback, a checkpoint or a compaction, and a power loss inside any of them |
| Vendored harness: a machine's clock keeps its skew through a restart | `crates/dst`: `NodeClock::skew_ms`, `ahead_ms` | A clock is the machine's and not the process's. A node lost with its disk comes back as a new machine |
| Vendored harness: the audit compares every row of any actor | `crates/dst`: `ActorState::rows`, `hash_rows`, `Audit::owner_rows` | What files rebuild to said nothing about an actor whose rows are not the test actor's |
| Vendored harness: a reply of any actor needs a passed check | `crates/dst`: `OpaqueReply`, `Audit::release`, `outcome`, `bound`, `delivered_opaque`, `Exec::sent_by` | A reply leaves only after a check begun once it was durable, and a send only with a released success, whichever actor it is |
| Vendored execution: a page of rows | `crates/storage`, `crates/execution`: `list_page` | The seam's list takes a start key and a most-rows limit, so a page costs what it returns |
| Vendored harness: the bucket's files and what a restore gave can be read from outside | `crates/dst`: `stored_keys`, `restored_rows` | Checks on where a snapshot lies and on a restore's rows, read at the moment it finishes |
| Vendored simulated disk: a byte can change where given bytes lie | `crates/simdisk`: `corrupt_bytes`, `crates/dst`: `Step::CorruptDiskBytes` | A scenario that damages one key on every seed, and not on a lucky one |
| Vendored messaging: a timer's wake goes to the node that owns its actor | `crates/messaging`: `Event::Wake`, `Effect::Wake`, `Payload` in place of a send's and an arrival's body, `Counts::wakes_delivered` and `wakes_ended`, and `Router` takes `Output::Wake` from the engine. `crates/execution`: `parse_entry_key` re-exported, doc lines on `Output::Wake` and `WakeMoved`. `crates/runtime`: a comment. `crates/dst`: the audit lets a wake's frame by, and counts wakes | With more than one node and no faults, a timer on an unloaded actor ran only if the scanner's node owned it. This undoes the merge's "a wake loops back" line above, on a node with Messaging. It is what the timers branch's step 9 left for Messaging, on the wire's tag 8, which was there and unused |
| Vendored harness: the timer storm runs over Messaging | `crates/dst`: `storm_over_messaging`, `tests/timers_over_messaging.rs`, two written schedules in `tests/messaging.rs`, and `moving_steps` takes the network's steps, which are none on a node with no router | The timer storm had a step carry each wake, so no storm ran the real path |
| Vendored runtime tests: a wake crosses real threads and real processes | `crates/runtime/tests/messaging.rs`, in the timed lane | The simulator cannot say what gRPC does, and nothing had crossed nodes for real |
| Vendored model: the scan model has an owner, and a wake on its way | `models/timer_scan.qnt`, `scripts/timers_models.py`: the switch `WAKE_STAYS_ON_SCANNER` | Model 3 loaded the actor on the scanner's node, so it could not see this failure. It is extended and no switch is taken away, and it has to find the old behaviour |
| Vendored docs: what timers do now | `docs/timers.md`: the crate table, how a timer runs, the model and results rows, and "Limits" | Says what is now true and what is not |

`rustfmt.toml` here is empty and new, so this tree keeps its own format inside a repo that sets its own.

With these patches, on November 8: `scripts/run_tests.py --lane free`, 503 tests, 0 failed, 1 ignored. `--lane timed`, 32 tests, 1 failed, 7 ignored, and that one was `tonic_behaviour::calls_racing_cuts_were_not_sent_twice`, which stalled for 18 minutes on a machine under load, touches none of this code, and passed in 39 s run again alone. `cargo determinism check` is clean on the crates these patches touch. The rest of `scripts/check.sh` has not been run.

`docs/messaging.md`, which `crates/messaging` and `models/messaging.qnt` cite, is not in this tree, and the wire's tags it would list are not checked against anything here.

## For temperd's author

The merge kept the timers branch's stand-in, so a wake looped back to its scanner. With Messaging merged, that was the one thing left between timers and working on more than one node. The first patch above is that change and stands alone. A scan's wake now takes a message's path, on the wire's existing tag 8, and ends when Execution has it. It has no budget, so a failure of any kind leaves the entry for a later scan. An old node refuses a wake frame as a kind it does not run, which ends the wake, so nodes can be replaced one at a time. The other patches are the checks that go with it. The questions it leaves are under "Limits" in `docs/timers.md`, chiefly where to place an actor nobody owns.
