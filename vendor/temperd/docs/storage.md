# Actor storage

`models/storage_pipeline.qnt` and `models/storage.qnt` are the specification. `scripts/check.sh` runs every gate.

| Crate | Contents |
| --- | --- |
| `crates/storage` | `core.rs`: `Storage::step(now, event) -> Vec<Effect>`, with no I/O, clock reads or tasks. `db.rs`: `ActorDb`, the real SQLite database and the capturer. `wal.rs`: reads SQLite's log. `ltx.rs`: the change file format, which is LTX. `lz4_block.rs`: the compressor that gives LTX's bytes. `names.rs`: object names and the restore plan. `node.rs`: `Node`, which joins the storage and ownership cores. |
| `crates/simdisk` | An in-memory SQLite VFS. A crash keeps current images. A power loss keeps synced images plus a seeded choice of unsynced 4 KiB sectors. |
| `crates/dst` | The simulation harness, the audit, the Quint drivers and the journals. |
| `crates/s3` | `Bucket`, which runs `Operation`s with the AWS SDK, including `List` and checksummed `Put`. |

## How it joins ownership

The two cores never call each other. `Node::pump` turns each core's effects into the other's events.

| Ownership effect | Storage event |
| --- | --- |
| `Restore(a)` | `Activate(a)` |
| `Unload`, `HandedOff` | `Discard`, and the database closes |
| `Evicted(a)` | `Evicted(a)`, and the database closes |
| `Stopped` | `Stopped`, and every database closes |

| Storage effect | Ownership event |
| --- | --- |
| `Restored { txid }` | `Restored { txid }` |
| `Bound { reply, txid }` | `Handled { reply, observed_txid: txid }` |
| `Durable { txid }` | `Durable { txid }` |
| `Failed` | `StorageFailed` |

`IoId` records which core a request belongs to, because each core numbers its requests from 1. `Engine` in `crates/execution` is the only caller of `Node`, and `Cluster` and `temperd-runtime` both drive `Engine`. `LocalActors` in `local.rs` holds the databases. `docs/execution.md` has the executors and the locks.

## Write path

1. A handler runs in one SQLite transaction. A handler that wrote also increments a commit number in that transaction.
2. A capturer pass runs `release`, `acquire` and `pass`. `pass` copies log frames from the capturer's position up to the last commit mark, and reads the commit number inside the same read transaction. A file holds the newest version of each page.
3. `Storage` binds the reply to the first file whose commit number covers it. A reply cannot be bound before the file exists, because which file holds a commit is unknown until the capturer runs.
4. The uploader sends one file at a time in TXID order, with `If-None-Match: *` and a SHA-256 checksum. On `Conflict` it reads the object back and compares bytes. Retries resend the same bytes after a backoff.
5. `Durable` starts an ownership check. A passing check releases the reply.

A file confirmed and forgotten is no longer in `covers`, so a reply covered only by such a file binds to the newest confirmed file, which is also stored.

The capturer checkpoints only while reading, with everything it can see copied, and with no log reset since `acquire`. A reader that starts on a fully copied log has read mark 0, and SQLite's checkpoint does not stop at mark 0, so the reset check is required.

## Change files

Every change file and snapshot is an LTX file, format version 3 (magic `LTX1`), byte for byte: a 100-byte header, page frames with LZ4 block compression, a page index and a trailer. `ltx verify` and `ltx apply` from `github.com/superfly/ltx` v0.5.3 accept them, and its encoder writes the same bytes for the same input. `scripts/ltx_reference.py` is the check. The vectors in `crates/dst/tests/vectors` came from that implementation and `check.sh` tests against them with no Go installed.

| Field | In temperd |
| --- | --- |
| `Flags` | 0. Rolling checksums stay on. Litestream's and celld's everyday files turn them off with `NoChecksum`. |
| `PageSize` | 4096. A file with another size is valid LTX, and `ChangeFile::decode` refuses it, because a restore cannot use it. |
| `Commit` | The database's size in pages after this file. |
| `MinTXID`, `MaxTXID` | Plain: both are the TXID, as in a Litestream level 0 file, however many commits the file batches. Snapshot: 1 and the TXID, so `e7/13.snapshot` covers TXIDs 1 to 13. |
| `Timestamp` | The node's wall clock when the pass ran. In a simulation that is the simulated clock. A retry resends the bytes and does not stamp them again. |
| `PreApplyChecksum`, `PostApplyChecksum` | The rolling checksum of the database before and after this file. A snapshot's pre-apply checksum is 0. |
| WAL fields, `NodeID` | 0. SQLite's WAL salts are random, and a file's bytes must follow from its pages, TXIDs, checksums and timestamp. |
| File checksum | CRC-64 of the file with its pages uncompressed, as the format defines it. The SHA-256 upload checksum and the conditional write are unchanged, and the checksum covers the compressed bytes. |

LTX has no place for three things temperd had in its own header:

- **Epoch:** in the object key only, as in celld, and each epoch folder is its own LTX stream. A TXID means nothing outside its folder. A plain file put in the wrong folder fails the pre-apply check. See Limits for a snapshot.
- **Commit number:** in the pages, in `_temperd_meta`. The capturer returns it in memory as `Capture::seq`, and nothing reads it from a file header. The audit reads it from the rebuilt pages and compares it with what the capturer reported.
- **Snapshot flag:** `MinTXID == 1` in the file and `.snapshot` in the key. `Node` refuses a stored file where they disagree.

`ActorDb` keeps each page's checksum in `PageSums`, 8 bytes per page, in memory. Every activation starts with a TXID 1 snapshot whose pre-apply checksum is 0, whether a new owner restored the database or reused a local file, and that snapshot sets the table from the whole image. So the chain never links two epochs. A checkpoint and a log reset change no page content as the format sees it, so neither touches the table. A later snapshot computes the checksum from its image and fails if the files before it do not add up to it. `rebuild` checks the TXIDs, the pre-apply and the post-apply checksum of each file, and `quick_check` still runs when a database is installed.

LTX cannot hold a page past `Commit`. A database here cannot shrink, because it has no auto-vacuum and a handler's `VACUUM` fails inside its transaction, so `pass` returns an error for such a page instead of dropping it. Dropping it hid a capturer that reads past the last commit from the model-based traces.

The bucket's keys stay as they are, so Litestream cannot read a temperd bucket. Pointing its tools at one is not a goal. Its files are named by TXID range (`<min>-<max>.ltx`) in its own folders, and its restores use that layout. The compatibility is per file, and per folder when the files are passed by name.

## Object names and restore

`actors/account-42/e7/13` is a change file. `actors/account-42/e7/13.snapshot` is a snapshot. Both use one TXID sequence.

`plan_restore` takes the newest epoch with a TXID 1, then the unbroken run from TXID 1, then the newest snapshot in that run and the files after it. Listings are not point-in-time views, so a listing can show TXID 3 without TXID 2, and nothing after a gap is applied. TXID 1 of an epoch is always a snapshot.

An eviction records its epoch in memory. A later activation at exactly epoch + 1 on the same process reuses the local file. A restart clears the record, because `synchronous=NORMAL` can lose local commits in a power loss.

## Models

| File | Contents |
| --- | --- |
| `storage_pipeline.qnt` | Model 1. One owner in one epoch, at the level of log frames: 2 pages, 3 transactions and 1 read, up to 4 files. |
| `storage.qnt` | Model 2. The bucket across owners: 3 nodes, 4 epochs, 3 messages, up to 4 files per epoch. It has no leases, so any node may claim at any moment. |
| `storage_scenarios.qnt`, `storage_pipeline_scenarios.qnt` | Scripted runs of each failure and each rule removal. |
| `storage_handover.qnt` | Race scripts for TLC to check in every order. |
| `storage_mbt.qnt`, `storage_pipeline_mbt.qnt`, `storage_mbt_scenarios.qnt`, `storage_pipeline_mbt_scenarios.qnt`, `storage_restore_mbt.qnt` | Schedules for Rust to follow. |
| `storage_observations.qnt`, `storage_pipeline_observations.qnt` | Replay journals of real runs. |

Each state has a field `s.mut`, fixed at the start. `NONE` is the protocol. Any other value removes one named rule.

| Script | Check |
| --- | --- |
| `scripts/storage_models.py` | Scenarios, `plan_restore` against the model's restore, and each race under TLC. With the rules each race has no violation. With one rule removed each reports one. In `check.sh`. |
| `scripts/storage_conformance.py` | Both directions between Rust and the models. In `check.sh`. |
| `scripts/storage_controls.py` | Removes each rule and counts how many of N random samples break its property; a control counts as reached at 5 or more hits in a run. Report-only. Not in `check.sh`. |
| `scripts/storage_refinement.py` | Replays Model 2 runs through `ownership.qnt`. Not in `check.sh`. |
| `scripts/planted_bugs.py` | Plants bugs in scratch copies and records what notices. Not in `check.sh`. |
| `scripts/ltx_reference.py` | Gives change files to the reference LTX tools and SQLite. Needs Go and the network. Not in `check.sh`. |

## Determinism

`cargo determinism check` passes on `temperd-ownership`, `temperd-storage`, `temperd-simdisk`, `temperd-dst` and `temperd-s3` with `--all-targets` and no opt-outs, and `scripts/check.sh` fails if one appears. `crates/s3` and its contract tests use Tokio and real time, and are outside the simulation.

The change file format added three dependencies to `temperd-storage`. A search of their sources found no clock, random source, hash map, environment read, file or network use.

| Dependency | Licence | Use |
| --- | --- | --- |
| `crc` 3.4.0, `crc-catalog` 2.5.0 | MIT or Apache-2.0 | CRC-64 from fixed tables. |
| `lz4_flex` 0.14.0, with `safe-decode` | MIT | Decoding LZ4 only. Its encoder is not called, because its bytes differ from the reference's. It contains `unsafe`, and `safe-decode` makes decoding use bounds-checked access. |

`lz4_block.rs` is compression copied from celld, a port of `pierrec/lz4` v4.1.23, and has its notices in the file and in `crates/storage/licenses`. It clears its table for each page, so a page compresses to the same bytes whatever came before it. `replay.rs` shares none of this: it has its own CRC and LZ4 decoder.

## Simulation

`Cluster` runs real SQLite on `SimDisk`, on one thread, with no real I/O. Every choice is a `Step` drawn from a seed: a request applied, a response delivered or lost, a request dropped or corrupted, a timeout, a crash, a power loss, a capturer stage, a checkpoint, a handler. `Cluster::trace` replays a run.

`Audit` reads applied store operations and the client history, and reads no state of `Storage`. It decodes change files with its own code (`replay.rs`), chooses restores by its own rules and rebuilds through SQLite. It fails a run on these:

- conflicting owners for one epoch, or a handler running without a successful claim
- a reply misdirected, duplicated or not durable
- a TXID reported durable before S3 held it
- a restore or upload that loses acknowledged history
- a TXID stored with two contents, landing before the one below it, or a TXID 1 stored as a plain file
- stored files that do not rebuild, whose rolling checksums do not follow on, or a final file that is not a snapshot
- a commit number in the rebuilt pages that differs from the one the capturer reported
- a local file reused after a restart, after another owner, or with no final snapshot stored
- a non-linearizable client history

```sh
temperd-dst storm SEED STEPS [SCHEDULE.json]   # one run
temperd-dst soak SEEDS STEPS                   # many runs, with counts per path and stored sizes
temperd-dst export SEED STEPS DIR              # a run's change files, for the reference tools
temperd-dst replay SCHEDULE.json               # step through a saved run
```

`crates/dst/tests/storage.rs` has written schedules for failures F1 to F8, `crates/dst/tests/actor_db.rs` tests the database and capturer directly, and `crates/dst/tests/storm.rs` asserts that 400 seeds of 1,000 steps reach every path.

Each storm seed draws its own configuration, `Storage::validate` runs on every node after every step, and the core's code probes join the run's coverage. A quiet phase before the recovery requires the nodes still running to release every reply and serve every actor. See [simulation.md](simulation.md).

## Model-based tests

Quint picks schedules from each model and the real cluster follows them (`crates/dst/src/storage_mbt.rs`). After every state the driver compares the owner record, the bucket's objects and what they rebuild to through SQLite, uploads in flight, each node's database and counters, the reuse marker and the client history. A failure writes a schedule that replays its prefix.

No clock moves in these runs. The models have no leases, so `Tuning::MODEL` reads other nodes' leases as absent and makes a retry due at once. It travels in `Step::Configure`.

```sh
python3 scripts/storage_conformance.py mbt
temperd-dst drive-storage TRACE.itf.json
temperd-dst drive-pipeline TRACE.itf.json
```

## Trace validation

Real runs write journals of facts (`crates/dst/src/storage_observations.rs`), and the observation models replay them with `checked(fact)`. File contents in a journal come from decoding the bytes sent and reading them through SQLite.

```sh
python3 scripts/storage_conformance.py journals [--journals N]
temperd-dst capture-storage SEED|evict|restart|gap|superseded|read-during-check SCHEDULE.json OBSERVATIONS.json
temperd-dst capture-pipeline SEED SCHEDULE.json OBSERVATIONS.json
```

A journal fails on the first fact the model does not allow or whose values differ. The negative controls are 6 false storage journals, 6 false pipeline journals, and 3 journals of real runs with an injected defect and the audit recording only. Each must be rejected.

Four kinds of fact can be no-ops in the pipeline model. The landing or failure of a retry copy the model no longer holds changes nothing. A checkpoint with nothing to copy changes nothing, but must still be allowed. SQLite can restart a log the model holds as empty, because installing an actor writes frames the model does not have.

## Results

Measured on November 4, 2026, with change files in LTX. `scripts/check.sh` passes. These results came before each storm seed drew its own configuration, so a seed quoted here, such as 973 or 3497, now names a different run. See [simulation.md](simulation.md) for results since.

| Check | Result |
| --- | --- |
| Scenarios | 55 in Model 2 and 27 in Model 1 pass. `plan_restore` matched the model on 2,050 listings. |
| TLC races | 5 scripts, each checked in every order: replaced owner (6,046 distinct states), listing gap (423), dead claimant (109,176), claim after its sender died (20,709), local reuse (1,988,216). No violation. 6 rule removals each report one. |
| Rule-removal search | Since 1 December, `storage_controls.py` counts the samples of 4,000 (16,000 for `linearizable`) that break each property, seed 11, on the models of the change that added the count: 23 of 28 reached, with 5 or more hits. `STALE_LISTING` breaks in 7 with `takeoverStep` (1 with `simulationStep`). `LIST_BEFORE_CLAIM` breaks its 2 properties in 82 samples with `takeoverStep`, against 0 with `simulationStep` since the close rule (1 before it). `SKIP_CHECK`'s `linearizable` breaks in 15 of 16,000 with `simulationStep` (19 before the close rule, 5 with `takeoverStep`). No hits with either step: `APPLY_ACROSS_GAP` (2 properties), `REBUILD_ON_RETRY`, `REUSE_AFTER_POWER_LOSS`, `DELETE_OLD_EPOCHS`, as before the close rule. Each has a scripted failure, and TLC also catches the removals of `APPLY_ACROSS_GAP` and `REUSE_AFTER_POWER_LOSS`. |
| Replay through `ownership.qnt` | 200 traces, 8,749 storage steps, 481 listed restores and 5 reuses. Every step accepted. 13 replays stopped at a claim landing after its sender died, which `ownership.qnt` cannot express. A disagreeing state was rejected. |
| Written tests | 33 in `storage.rs`, 19 in `actor_db.rs`, 30 in `ownership.rs`, 11 in `ltx_vectors.rs`, plus crate unit tests. |
| Storms | 400 seeds of 1,000 steps in `check.sh`. Soak: 5,000 seeds, 2,218,269 steps, audit clean, all 21 paths reached. The format before LTX took 2,219,862 steps. The difference comes from `snapshot_bytes`, which now counts compressed bytes, so byte-triggered snapshots come later. With that trigger off in both builds, 400 seeds gave the same steps, files, pages and path counts (177,762 steps, 3,608 files). |
| Reference tools | `ltx_reference.py` with `superfly/ltx` v0.5.3, on 200 storms: 1,833 files passed `ltx verify` and re-encoded by the Go encoder to the same bytes. 930 epochs applied by `ltx apply` to the database temperd's rebuild gives, and SQLite's `integrity_check` passed on them, 163 of them also from a later snapshot. 79 runs with a file left out were refused. A snapshot past the lock page was verified and applied. |
| Model-based | 42 storage traces with 3,683 states matched, and 41 pipeline traces with 2,258 states matched. Both false model states noticed. |
| Trace validation | 13 storage journals with 953 facts and 8 pipeline journals with 298 facts accepted. Once with 40 seeds: 45 and 40 journals, 4,180 and 1,565 facts accepted. All 14 false journals rejected. |

### Size and speed

Size, for the same schedule in both formats:

| Workload | Pages | Before LTX | LTX | Smaller by |
| --- | --- | --- | --- | --- |
| 400 storm seeds, with byte-triggered snapshots off in both | 34,450 | 141,769,552 bytes | 3,481,473 bytes | 40.7 times |
| `nonstop_writes_report_the_peak_log_size` | 858 | 3,530,253 bytes | 194,306 bytes | 18.2 times |

The test actor's pages are mostly empty, so those ratios do not predict an application's. The peak log in the second row is 4.7 MB in both formats. On 5,000 storm seeds with their normal tuning, the bucket held 1,957,831,565 bytes before and 43,574,446 with LTX, for different numbers of pages (475,838 and 435,914).

Speed and size by content, on one thread of an arm64 machine, in release mode. Each file holds 1,000 pages, and the pages come from one SQLite database per row. "Text rows" are words, ids and numbers. "Random values" are incompressible 1,000-byte blobs.

| Content | Bytes per page: before, LTX | Encode MB/s: before, LTX | Decode MB/s: before, LTX |
| --- | --- | --- | --- |
| Text rows | 4,108, 2,714 | 246, 207 | 238, 439 |
| Random values | 4,108, 4,092 | 245, 463 | 238, 573 |
| All zeros | 4,108, 54 | 245, 877 | 238, 480 |

The old format's speed was mostly its SHA-256 trailer. Both formats also take the SHA-256 upload checksum, over fewer bytes with LTX, and the table above does not include it. A 4 KiB page costs about 20 microseconds to encode at worst.

`PageSums` costs 8 bytes of memory per page, or 2 MiB for a 1 GiB database. It computes page checksums at about 1,100 MB/s.

An unoptimized simulation takes longer, because the audit decompresses and checks files with its own code. The soak took 2,007 s against 1,076 s, with other jobs on the machine, and 400 seeds took 159 s against 77 s.

### Planted bugs

`scripts/planted_bugs.py` plants one bug at a time in a scratch copy and runs each test type regardless of the others. The written column counts failing tests. The storm column is 400 seeds, and bugs those miss also get a 5,000-seed soak. Model-based cells count failing traces, storage then pipeline. The journal column counts rejected journals of 21. For that column the audit only records. The last column is the matching rule removal in the models, tested in the models only.

| Bug | Written | Storm | Model-based | Journals | Model rule removal |
| --- | --- | --- | --- | --- | --- |
| Durable reported when the upload is sent | 49 | Yes | 42/42, 41/41 | 21 | `DURABLE_EARLY`, `ACK_EARLY` |
| The file after TXID 2 is numbered 4 | 17 | Yes | 16/42, 28/41 | 12 | `UPLOAD_OUT_OF_ORDER`, `OUT_OF_ORDER` (nearest) |
| TXID 1 stored under a plain file's name | 50 | Yes | 42/42, 32/41 | 15 | `FIRST_FILE_NOT_SNAPSHOT` |
| Restore reads only the epoch before its own | 2 | Yes | 3/42 | 0 | `PREVIOUS_EPOCH_ONLY` |
| Restore carries on past a missing TXID, with the checks that stop it removed | 7 | Yes | 1/42 | 1 | `APPLY_ACROSS_GAP` |
| Restore picks the epoch with the most files | 4 | Yes | 17/42 | 1 | `LONGEST_EPOCH_WINS` |
| Reuse marker survives a crash or power loss, as a harness patch | 1 | Yes | 20/42 | 1 | `REUSE_AFTER_POWER_LOSS` |
| Reuse ignores claims since the eviction | 1 | Soak only, seed 1799 | 4/42 | 0 | `REUSE_AFTER_OTHER_OWNER` |
| Capturer reads frames with no commit after them | 2 | Yes | 3/41 | 0 | `READ_UNCOMMITTED` |
| Checkpoint runs on frames not yet copied | 1 | No | 0 | 2 | `CHECKPOINT_UNCOPIED` |
| Checkpoint runs after the log was reset under the reader | 1 | No | 0 | 0 | None |
| Capturer keeps its position across a log reset | 4 | Yes | 2/41 | 1 | `IGNORE_WAL_RESET` |
| A file keeps a page's oldest version | 7 | Yes | 3/42, 6/41 | 3 | `MERGE_OLDEST` |
| Reply bound to the next TXID when handled | 13 | Yes | 28/42, 33/41 | 8 | `GUESS_TXID` |
| Format: a rebuild does not check the rolling checksums | 4 | No | 0 | 0 | None |
| Format: a change file's post-apply checksum leaves out its pages | 50 | Yes | 18/42, 9/41 | 0 | None |
| Format: a decoder does not check the file checksum | 5 | No | 0 | 0 | None |
| Format: the compressor's table survives from the block before | 2 | No | 0 | 0 | None |
| `Node`: storage response delivered to ownership | 50 | Yes | 42/42, 41/41 | 0 | None |
| `Node`: `Bound` never reaches ownership | 25 | Yes | 35/42, 22/41 | 6 | None |
| `Node`: `Durable` never reaches ownership | 30 | Yes | 40/42, 22/41 | 0 | None |
| `Node`: an unload does not stop the storage core | 0 | Soak only, seed 1575 | 13/42 | 0 | None |

These rows ran at `ec92879`, on a 16-core machine with two other planted-bug scripts beside this one. Of the 22 bugs, written tests caught 21, model-based tests 17, 400-seed storms 15, and journals 11. Soak added 2, `reuse-after-other-owner` and `unload-keeps-uploading`. Nothing missed all of them. Four were caught by written tests alone: a checkpoint after a log reset and three of the format bugs. No written test caught an unload that does not stop the storage core, and model-based tests and the soak did.

Three of the format bugs have nothing to act on in a storm. Their damage appears only when a file is already wrong, or when the same page is compressed after a different one. Written tests cover those, against the bytes of the reference implementation.

`Node` has had no disk since each actor's databases moved out of it, and the original bug wrote its marker through that disk. It stopped compiling, so it is now planted where the simulator rebuilds a node: `Cluster::die` keeps the storage core's reuse map and `Cluster::boot` hands it to the new core. That gives the same wrong state with a harness patch, plus accessors in the scratch copy, and no production code path writes the marker. The audit fails it in the storm: at `0a12561` that was seed 77 with "reused a local file after a restart or after another owner", in the storm and in the soak. Its row above was measured this way at `ec92879`, where the storm's failure means no soak runs. The earlier row, soak only at seed 973 and 1 of 42 model-based traces, came from the disk version on an older tree, so the two do not compare as rates.

Since these rows were first measured, before the swarm, journals have come to catch the capturer keeping its position across a log reset. The soak on storm misses now catches `reuse-after-other-owner` and `unload-keeps-uploading`, and no longer catches `checkpoint-uncopied`, which written tests and journals still catch.

The same person chose the bugs and wrote the tests, so these rates are not an estimate of how many unknown bugs the tests would catch.

## The store contract

`crates/s3/tests/contract.rs` holds the scripts that say how a store must answer. They are written once against any `ObjectStore` and run in three legs: `simulated` (`MemoryBucket` behind the trait), `s3` (the S3 adapter over HTTP to a loopback server around `MemoryBucket`), and `postgres` (`temperd-postgres` on the server `scripts/postgres_tests.py` starts). The first two run in the gate. The Postgres leg is built with `TEMPERD_POSTGRES_URL` set by the runner, and without it each test prints that it skipped:

```sh
python3 scripts/postgres_tests.py --test temperd-s3/contract --filter postgres:: --out DIR
python3 scripts/postgres_contract_control.py --out DIR   # the control: the replace statement's tag check removed
```

Each answer is compared with what `MemoryBucket` answers to the same operation. Three things each store makes for itself are compared by what they do. A tag goes through a one-to-one map between the store's tags and the bucket's, so tags must come from the content in both. A page holds exactly the bucket's keys after the previous page's last key, cut at the store's own page size (3 for the bucket, 1,000 for S3 and Postgres), and says that more follow exactly when they do; a token is opaque, as on S3. Any `Failed` matches any other.

Six controls run the scripts on a `MemoryBucket` with one check broken (tag check off, absent check off, pages reversed, tokens dropped, tags not from the content, no key limit) and require each to fail.

### Results

On `pg-d-contract` at 0350bae (C's five statements merged from `efa8ffe`, Postgres 16 in a container on one machine):

- `cargo test -p temperd-s3 --test contract`: 41 passed, the simulated and S3 legs among them. The Postgres leg prints that it skipped there.
- `scripts/postgres_tests.py --test temperd-s3/contract --filter postgres::`: 11 of 11 passed, each log saying the script ran, the key past 1,024 bytes among them, both before and after the control ran.
- `scripts/postgres_contract_control.py`: with `AND etag = $4` replaced by a condition that always holds, `every_conditional_outcome_matches_the_simulated_bucket` fails at the stale replace (the store answered `Stored`, the bucket `Conflict`), and `startup_probe_claim_check_and_routing_run_through_the_store` fails at the probe. The other nine still pass.
- An earlier version of the control built its sabotaged tree into the shared target folder, and the next run of the leg linked that library and failed the same two scripts. The control now builds into a folder of its own.
- Taking the tag map's two assertions out of the comparison turns the tags-not-from-content control red, and taking out the page comparison turns the out-of-order control red.

What these leave out: two writers at once, a server that fails or is slow, a real S3 bucket or LocalStack (the S3 leg is loopback), and a store with more than one server.

### How the code differs from the plan

- **The key limit.** The card asks for the same scripts to pass on all three stores and for the script of a key past 1,024 bytes to pass on Postgres. `MemoryBucket` has no key limit, and the loopback server stores what it stores, so that one script has S3's documented answer of its own (refused, nothing stored), is not compared with the bucket, and runs on Postgres only. A key of exactly 1,024 bytes, half of them in two-byte characters, is compared on all three. The orchestrator decided this; it is not the owner's. It leaves open that the simulated store accepts a key that real S3 and Postgres refuse.
- **Tokens.** The old scripts compared a listing token's text with the bucket's. S3's token is opaque and need not be the last key, so it is now compared by whether it is there and by the page it leads to.
- **What the scripts send.** The conditional script first asks the store for its tag of `b"1"`, by writing it to `contract/tag-of` and deleting it, because a tag can no longer be computed from the bucket. The paging script's `pages > 1` became an exact page count for the store's page size, and a new script lists 3, 4, 1,000 and 1,001 keys so that each store meets a page that ends exactly at its size.

## Limits

- **Executor:** `temperd-runtime` runs `Node` on real threads through `Engine`. See `docs/execution.md`.
- **Real S3:** `crates/s3/tests/real_s3.rs` needs `TEMPERD_S3_TEST_BUCKET` and AWS credentials and has not been run. `contract.rs`'s S3 leg runs against a loopback server around `MemoryBucket`. Listing and checksum behaviour on AWS is an assumption.
- **Key limit in the simulator:** `MemoryBucket` and the loopback server store a key of any length, where S3 and Postgres refuse one past 1,024 bytes. The simulator never sees that refusal. `an_actor_name_past_the_key_limit_is_reported` in `localstack_size.rs` shows what a node does with it on LocalStack.
- **Contract scripts are sequential:** each sends one operation at a time, so they say nothing about two writers at once. Piece C's own tests race 32 writers on Postgres.
- **Log growth:** the log does not reset while a commit lands between every capturer step. `nonstop_writes_report_the_peak_log_size` measures a 4.7 MB peak at 40 iterations, and the peak grew with more iterations when that was tried before LTX (12.3 MB at 100). Storage does not bound it. With handlers running, Execution's log limit does. See `docs/execution.md`.
- **Storm reach:** 5,000 seeds did not catch a reuse after another owner or a checkpoint after a log reset. Storms detect the data going wrong, and each of these needs a specific further sequence. The first needs a node to stay live through another node's whole ownership, which takes a lagging clock. Written tests cover both. A checkpoint on uncopied frames was also out of reach before LTX. One seed in 5,000 now catches it, because a later snapshot compares the rolling checksum of the files with the database.
- **Journal reach:** 8 seeded pipeline tours did not catch a read past the commit mark or an ignored log reset. Seeded tours rarely line up those orders.
- **Journals and progress:** a journal says what happened, so it cannot reject a run that stopped making progress. A storage response delivered to ownership and a lost `Durable` both produce accepted journals.
- **Journal scope:** journals cannot describe clock skew or lease timing, because Model 2 has no leases. Those paths are tested only in simulation and `ownership.qnt`. A journal stops at a route, a process stop or a storage failure.
- **Model and SQLite:** in Model 1 a checkpoint stops at the reader's mark, including mark 0. The code assumes SQLite does not stop at mark 0, and refuses a checkpoint after a log reset. No model has this rule, and only one written test covers it. Journals do not reject the bug, because the model treats that checkpoint as a no-op.
- **Snapshot trigger:** `snapshot_bytes` counts stored bytes, so with compression it now allows more pages between snapshots, and a restore can apply more files than the setting suggests. The default is still 32 MiB. It has not been retuned.
- **Thin model-based paths:** before LTX, not re-measured since (the traces come from the models and a fixed seed, and neither changed), of 40 random storage traces, 121 restores ran, 22 of them non-empty, and one random restore hid an object. Retries appeared 4 times and dropped uploads 6 times. A written schedule covers the listing gap. No clock moves in these runs.
- **Non-atomic restores:** all 481 listed restores in the replay through `ownership.qnt` equalled an atomic read at the end of the listing, so that sample did not reach the non-atomic case.
- **Later listing pages:** `Step::ApplyHiding` accepts an object that landed after a listing's first page was sent, which is harsher than S3 on later pages.
- **Rolling checksum:** it is linear, because the format defines it as an XOR of page checksums. Two pages with equal content cancel, whatever that content is, so a database whose pages 1 and 2 go from one shared content to another keeps its checksum (`the_rolling_checksum_cannot_tell_apart_two_pairs_of_equal_pages`). The file checksum and S3's SHA-256 cover the bytes of each file, and a skipped file was refused in every storm tested.
- **Damage that changes nothing:** the file checksum covers pages after decompression, by the format's definition. A flipped compressed byte that decompresses to the same page passes `ltx verify` and temperd's decoders, for example a match's offset inside a run of equal bytes. In one 8,030-byte stored file, 142 of the 8,030 single-byte flips did this, and all 142 applied to an identical database. The upload's SHA-256 covers the stored bytes, and a read-back compares them.
- **Snapshot in the wrong folder:** a snapshot's pre-apply checksum is 0 and nothing in a file names its epoch, so a whole snapshot copied to another epoch's folder under a valid name restores without complaint. `NodeID` could carry the epoch in one line. It was not used, because that would misstate what the field means. The protocol never writes one.
- **Lock page:** the snapshot past SQLite's lock page (page 262,145 at 4 KiB, about 1 GiB) is tested with an all-zero database, written by `temperd-dst lock-page-file`. No real SQLite database of that size went through a run.
- **Other readers' files:** `ChangeFile::decode` refuses valid LTX with rolling checksums off, or a page size other than 4096, or with several TXIDs that are not a snapshot, because temperd never writes those and could not restore from them.
- **Not built:** old epochs are never deleted, restore is not lazy, and the key-value API stores bytes.
- **Coverage:** every result covers only the executions it explored. None proves a property for all schedules.

### Failed local reads

Capture reads the WAL through `LocalFiles::try_read`. Only a missing file
counts as an absent log. Adapters implementing only the old infallible read
retain its limitations. Opening the database steps the mode switch to completion.
The simulated refusal at pass and checkpoint leaves the next commit recoverable.
The two-commit capture_reads model abstracts away SQLite and checks that a
failed read cannot advance the baseline (six states, ignore control violated).

Snapshots use online backup from the pinned read transaction into memory,
and free that copy before splitting its bytes into pages.
A failed pager read aborts capture even before the first checksum baseline.
Serialization runs on the completed copy, with the source schema cookie
restored in its header. The extra in-memory database lasts only for the
snapshot. Tests compare all bytes on both disks after DDL and inject a
one-shot SQLite page read failure and a failed journal-mode header write.

### Optional incremental vacuum

`Vacuum::Off` is the default. `Vacuum::Incremental` creates new databases
with pointer maps and reclaims up to 16 pages inside each writing commit
on databases already in incremental mode. It never converts legacy images.
Disabling reclamation leaves the pointer maps in place. Neither setting
changes the 256 MiB growth cap or 512 MiB SQLite statement ceiling.

Capture applies truncation at each WAL commit boundary and clears regrown
holes in the delta. LTX retains its existing format. The round trip compares
a rebuilt delta chain with full snapshots across shrink, regrowth and a
checkpoint on real and simulated disks. The capture_size model checks just
the last page (four states, keep control violated). It omits SQLite and I/O.
