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
| Vendored harness: the test actor's rows live under test-actor/ | `crates/dst/src/replay.rs` | Another actor's `log/` rows would otherwise parse as the test actor's |
| Vendored harness: the audit treats any other actor as opaque | `crates/dst`: audit, timers audit, messaging | It keeps what holds for any actor and skips what reads the test actor's messages |
| Vendored harness: handlers are polled under their node's clock | `crates/dst/src/exec.rs` | Production code reading the clock in a handler reads the simulated, skewed one |
| Vendored harness: a step can carry another actor's message body | `crates/dst/src/exec.rs`: `Op::Body` | The body of a message for another actor |
| Vendored harness: a frame can arrive twice or pass another | `crates/dst`: `Step::NetCopy`, `Step::NetPass`, `net_disorder_steps` | Duplicated and reordered messages. The test actor's storms do not take them |
| Vendored simulated disk: lost syncs, a crash inside a commit, and what a power loss tore | `crates/simdisk`, `crates/dst`: `Step::LoseSyncs`, `Step::CrashInCommit`, `PowerLoss` | Lost fsync, a crash between a commit's writes, and knowing a write was torn |
| Vendored simulated disk: a power loss ends lost syncs | `crates/simdisk` | The next power cycle starts with a disk that keeps what it syncs |
| Vendored execution: a handler's context knows its epoch | `crates/execution`, `crates/runtime`, `crates/dst`: `Ctx::epoch` | The seam's transaction gives the machine its holder's epoch |
| Vendored harness: a name for a list of rows | `crates/dst/src/lib.rs` | Clippy, under this tree's own gate |
| Vendored harness: what the routers say and what a node has committed can be read from outside | `crates/dst/src/lib.rs`: `record_outputs`, `take_outputs`, `committed_rows` | The trace hash and the invariant hook |
| Vendored harness: the bucket's owner record can be read from outside | `crates/dst/src/lib.rs`: `owner_of` | Checks that compare a holder's epoch with the owner record |
| Vendored harness: an answer on its way says who gave it | `crates/dst/src/net.rs`: `WaitingAnswer::by` | A schedule holding a partition must know which answers would cross it |
| Vendored harness: a node can be lost with its disk | `crates/dst/src/lib.rs`: `Step::LoseDisk` | The loss of a machine: the next boot of its number starts on a blank disk |
| Vendored simulated disk: a disk can fill | `crates/simdisk`, `crates/dst`: `Step::FillDisk`, `take_disk_refusals` | A full disk, met where the real one is met: SQLite's writes get `SQLITE_FULL` and plain file writes get ENOSPC's text |
| Vendored harness: when keepalive gave up can be read from outside | `crates/dst/src/net.rs`: `Net::stall_ended` | A schedule holding a partition must know when a sender may hear of a broken connection |
| Vendored simulated disk: what a full disk refused, by kind, and whether it is full | `crates/simdisk`, `crates/dst`: `take_file_refusals`, `disk_is_filled` | A check on the plain-file half of a full disk, and on a disk staying full through a crash |
| Vendored harness: a node's probes can be read from outside | `crates/dst/src/lib.rs`: `probes_of` | Which code ran behind a partition, one process at a time, where coverage only says it ran some time in the run |
| Vendored harness: who runs the scanner can be read from outside | `crates/dst/src/lib.rs`: `is_scanner` | A schedule that brings a scan forward gives it to the node elected to run it |
| Vendored harness: what the latest power loss did can be read from outside | `crates/dst/src/lib.rs`: `last_power_loss` | Coverage says a power loss tore a file some time in the run, and a window needs to know this one did |
| Vendored harness: a stalled connection can recover | `crates/dst`: `Step::NetAnswersAgain` | A healed partition must not leave connections due to break later |
| Vendored harness: the audit checks a reply's fence for any actor | `crates/dst/src/audit.rs`: `release` | That the read a passing check rests on named the holder holds for any actor, so a replaced holder's reply fails the run at the transition it leaves |

`rustfmt.toml` here is empty and new, so this tree keeps its own format inside a repo that sets its own.
