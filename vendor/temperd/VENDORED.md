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
| Vendored simulated disk: a full disk, a torn read, and a count of reads | `crates/simdisk`, `crates/dst/src/disk.rs` | S-LOG-06's conditions land under SQLite and the capturer. A full disk refuses writes with `SQLITE_FULL`, a torn read fails part way with `SQLITE_IOERR_READ`, as a bad sector does. Shared memory no handle maps any more starts afresh, as a real VFS's dead man's switch makes it, which a close on a full disk showed was missing |
| Vendored storage: a recorded give-up, a page of a list, and a database as of a time | `crates/storage`, `crates/ownership/src/store.rs`: `GIVE_UP_PREFIX`, `Txn::timer_gave_up`, `Txn::list_page`, `names::image_at`, `names::seed_actor`, `Status::restored_seq` | The seam asks for each: a timer out of retries leaves a row the machine can read, a page costs what it returns, and a restore can read stored files as of a time and start a new actor from the image |
| Vendored ownership and execution: the seam's node part, behind `Config::seam` | `crates/ownership/src/seam.rs` and its callers, `crates/execution`, `crates/messaging/src/router.rs`, `crates/storage/src/node.rs`, `crates/runtime` | Off, nothing changes for the runtime's own suites. On: a reply's check also reads the node's lease record, so a revocation fences every actor on a node; a start hook rechecks the owner and reads the app's pointer before an activation builds; adoption records and a sweep that revokes the lease of a node past it; a lapsed lease is renewed and not the end of the process, since the fence at the reply keeps a stale holder out; pin and let go; each confirmed commit is told; what comes in while a node boots waits for its lease |
| Vendored timers: one scanner write at a time | `crates/timers/src/core.rs` | A write still out when the next election came due raced a second, and the core's own rule stopped the run |
| Vendored harness: S-LOG-06's conditions and the node part's steps | `crates/dst/src/conditions.rs`, `crates/dst/src/lib.rs`, `crates/dst/src/exec.rs` | A slow store, a slow network, a torn read and a full disk land from the schedule, and a node's wall clock stays within a share of its lease under the seam, as C-09's stated skew asks |

`rustfmt.toml` here is empty and new, so this tree keeps its own format inside a repo that sets its own.
