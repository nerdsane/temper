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
| Vendored messaging: a timer's wake goes to the node that owns its actor | `crates/messaging/src/core.rs`: `Event::Wake`, `Effect::Wake`, `Payload` in place of a send's and an arrival's body, `Counts::wakes_delivered` and `wakes_ended`. `crates/messaging/src/core/tests.rs`: the core's tests of a wake. `crates/messaging/src/router.rs`: `Router` takes `Output::Wake` from the engine. `crates/execution/src/engine.rs`: doc lines on `Output::Wake` and `WakeMoved`. `crates/execution/src/lib.rs`: `parse_entry_key` re-exported. `crates/runtime/src/lib.rs`: a comment. `crates/dst/src/messaging.rs`: the audit lets a wake's frame by, and counts wakes. `crates/dst/src/lib.rs`: a doc line on `Step::DeliverWake`. `crates/dst/src/messaging_mbt.rs`: a match arm for `Effect::Wake` | With more than one node and no faults, a timer on an unloaded actor ran only if the scanner's node owned it. This undoes the merge's "a wake loops back" line above, on a node with Messaging. It is what the timers branch's step 9 left for Messaging, on the wire's tag 8, which was there and unused |
| Vendored harness: the timer storm runs over Messaging | `crates/dst/src/timers_scenarios.rs`: `storm_over_messaging`, and `moving_steps` takes the network's steps, which are none on a node with no router. `crates/dst/tests/timers_over_messaging.rs`. `crates/dst/tests/messaging.rs`: two written schedules | The timer storm had a step carry each wake, so no storm ran the real path |
| Vendored runtime tests: a wake crosses real threads and real processes | `crates/runtime/tests/messaging.rs`, in the timed lane | The simulator cannot say what gRPC does, and nothing had crossed nodes for real |
| Vendored model: the scan model has an owner, and a wake on its way | `models/timer_scan.qnt`, `scripts/timers_models.py`: the switch `WAKE_STAYS_ON_SCANNER` | Model 3 loaded the actor on the scanner's node, so it could not see this failure. It is extended and no switch is taken away, and it has to find the old behaviour |
| Vendored docs: what timers do now, and the record of these patches | `docs/timers.md`: the crate table, how a timer runs, the model and results rows, and "Limits". `VENDORED.md`: these rows. `crates/messaging/src/core.rs`: a doc comment | Says what is now true and what is not |
| VENDORED.md: how the quick and timed tests went with these patches | `VENDORED.md` | The results of that day's runs. Not for offering |
| Vendored messaging: a node that admits nothing refuses a wake | `crates/execution/src/core.rs`: `Execution::refusal`, which `receive` now uses. `crates/messaging/src/core.rs`: `Effect::Wake` names its arrival, and the core no longer answers a wake itself. `crates/messaging/src/router.rs`: `Todo::TakeWake` answers it. `crates/messaging/src/core/tests.rs` | A stopped owner with its process up answered every wake as delivered, and its load refused in silence, so the sender kept its route, every later scan went the same way and the timer never ran. A bug of the first patch: with the wake looped back, the timer ran. Over real gRPC with mutual TLS the timer did not run in 45 s until the process was killed. Triggers: a bucket outage on that node of about the 10 s lease, or a stall longer than the lease and shorter than a keepalive |
| Vendored messaging: wakes stop at half of a peer's waiting limit | `crates/messaging/src/core.rs`: in `go`. `crates/messaging/src/lib.rs`: a doc line on `peer_waiting_limit`. `crates/messaging/src/core/tests.rs` | Wakes shared the limit with callers, so a backlog could leave a caller hearing `TooManyWaiting`, though a wake can wait for a later scan and a caller cannot. Seen only with the limit scaled down to 4, against a default of 10,000. First wakes are capped at 1,000 a scan and wakes sent again are not |
| Vendored harness: the storm over Messaging meets stopped nodes and old routes | `crates/dst/src/timers_scenarios.rs`: one storm in four leaves stopped nodes up, one in four starts with a route gone out of date on an actor no client asks for. `crates/dst/src/messaging.rs`: the path "a stopped node refused a wake". `crates/dst/tests/timers_over_messaging.rs`: those paths are required, and those starts also run with no steps after them. `crates/dst/tests/messaging.rs`: `a_scan_on_one_node_runs_a_timer_on_the_node_that_owns_its_actor` now picks an owner that is not the scanner and asks that a wake crossed, and a stopped owner gets a written schedule | The storms replaced stopped nodes and reached "told the actor had moved" in 1 run of 400, and that written schedule passed with the wake looped back |
| Vendored runtime tests: a stopped owner over real gRPC | `crates/runtime/tests/messaging.rs`, in the timed lane | The simulator cannot say what gRPC does with a connection to a node that has stopped |
| Vendored model: the scan model has a route, and a node stopped with its process up | `models/timer_scan.qnt`, `scripts/timers_models.py`: the switch `STOPPED_TAKES_WAKE` | Model 3 had neither, so it could not see a stopped owner swallow wakes. It is extended and no switch is taken away |
| Vendored timers: a wake that never left owes no backoff | `crates/timers/src/core.rs`: `Event::WakeNotSent`. `crates/execution/src/engine.rs`: `Input::WakeNotSent`. `crates/messaging/src/core.rs`: `Effect::WakeNotSent`. `crates/messaging/src/router.rs`: passes it on. `crates/dst/src/messaging_mbt.rs`: a match arm. `crates/timers/tests/core.rs`, `crates/messaging/src/core/tests.rs`, `crates/dst/tests/messaging.rs` | A soak of the storm over Messaging found a timer that never ran: one slot on a peer, a poison actor's entry first in key order, and both backing off together, so the poison actor took the slot on every scan. Short of that, a burst past the limit took half an hour |
| Vendored harness: the storm over Messaging looks after its third node | `crates/dst/src/timers_scenarios.rs` | A storm on two nodes booted a third that nothing looked after, so one left shutting down kept its actors for good |
| Vendored messaging and harness: what this tree's lint asks of the patches above | `crates/execution/src/core.rs`, `crates/dst/src/timers_scenarios.rs` | This tree's own lint. They go with the patches they fix when offered. No behaviour changes |
| Vendored docs: what timers do now that stopped nodes and limits are known | `docs/timers.md`: how a timer runs, the model and results rows, and "Limits". `VENDORED.md`: these rows and "For temperd's author" | Says what is now true and what is not. A scanner cut off from its peers, a stopped node, a drain and a wake's share of a peer were not written down |

Two more commits touch this tree and are not for offering, because they cancel out: "Red, for one commit: a wake loops back to its scanner, as the runtime came" put one line of `crates/messaging/src/router.rs` back so that the scenarios could fail on the tree merged with foundation-sim, and "Vendored messaging: a wake goes to its owner again" took it out.

`rustfmt.toml` here is empty and new, so this tree keeps its own format inside a repo that sets its own.

With these patches, on November 8: `scripts/run_tests.py --lane free`, 511 tests, 0 failed, 1 ignored. `--lane timed`, 33 tests, 0 failed, 7 ignored. `scripts/timers_models.py` finishes with every race and removal as expected. `cargo clippy` with every warning an error is clean on `temperd-messaging`, `temperd-execution`, `temperd-timers`, `temperd-dst` and `temperd-runtime`, and `scripts/check_opt_outs.sh` passes. `cargo determinism check` was clean on the crates the first patches touch, and it is not installed here now, so it has not run on the later ones. The rest of `scripts/check.sh` has not been run.

`docs/messaging.md`, which `crates/messaging` and `models/messaging.qnt` cite, is not in this tree, and the wire's tags it would list are not checked against anything here.

## For temperd's author

The merge kept the timers branch's stand-in, so a wake looped back to its scanner. With Messaging merged, that was the one thing left between timers and working on more than one node. A scan's wake now takes a message's path, on the wire's existing tag 8. It has no budget, so a failure of any kind leaves the entry for a later scan. An old node refuses a wake frame as a kind it does not run, which ends the wake, so nodes can be replaced one at a time.

That change alone has a bug, which the second messaging patch above fixes, so offer the two together. As first written, a node answered a wake as soon as it handed it to Execution, and a node that has stopped loads nothing and says nothing. A stopped owner with its process up then answered every wake as delivered, the sender kept its route, and the timer never ran. A node that admits nothing now refuses a wake, for the reason it would give a message.

The other two behaviour patches are smaller. Wakes stop at half of a peer's waiting limit, so a backlog leaves callers the other half. And a wake that met that limit never left, so it owes no backoff and the next scan sends it, because otherwise entries that had backed off together could keep one from ever going. The rest are the checks that go with them.

The questions left are under "Limits" in `docs/timers.md`: chiefly where to place an actor nobody owns, an elected scanner cut off from its peers and holding its record while the other nodes wait, and who ends the process of a node that has stopped.
