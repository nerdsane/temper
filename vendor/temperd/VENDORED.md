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
| Vendored execution: a board for one life of a node | `crates/execution`: `NodeBoard`, `Ctx::board`, `View::held`; `crates/runtime`, `crates/dst`: each life holds one, `Cluster::board_rows`, `board_has`, `board_put`, `board_remove`, `actors_under`, `task_actor` | v2's handlers read what their node has adopted of an app's pointer, and tell the node what it should do, outside any transaction, as the seam's node part. `held` counts outcomes behind their check whether or not a caller waits |
| Vendored harness: a crash can land in any disk work | `crates/dst`: `Step::CrashInWork` in place of `Step::CrashInCommit`, `WorkCrash`, `Harm::DiedInWork` | Crashes inside an install, a capture, a rollback, a checkpoint or a compaction, and a power loss inside any of them |
| Vendored harness: a machine's clock keeps its skew through a restart | `crates/dst`: `NodeClock::skew_ms`, `ahead_ms` | A clock is the machine's and not the process's. A node lost with its disk comes back as a new machine |
| Vendored harness: the audit compares every row of any actor | `crates/dst`: `ActorState::rows`, `hash_rows`, `Audit::owner_rows` | What files rebuild to said nothing about an actor whose rows are not the test actor's |
| Vendored harness: a reply of any actor needs a passed check | `crates/dst`: `OpaqueReply`, `Audit::release`, `outcome`, `bound`, `delivered_opaque`, `Exec::sent_by` | A reply leaves only after a check begun once it was durable, and a send only with a released success, whichever actor it is |
| Vendored execution: a page of rows | `crates/storage`, `crates/execution`: `list_page` | The seam's list takes a start key and a most-rows limit, so a page costs what it returns |
| Vendored harness: the bucket's files and what a restore gave can be read from outside | `crates/dst`: `stored_keys`, `restored_rows` | Checks on where a snapshot lies and on a restore's rows, read at the moment it finishes |
| Vendored simulated disk: a byte can change where given bytes lie | `crates/simdisk`: `corrupt_bytes`, `crates/dst`: `Step::CorruptDiskBytes` | A scenario that damages one key on every seed, and not on a lucky one |
| Vendored harness: an answer on its way says who gave it | `crates/dst/src/net.rs`: `WaitingAnswer::by` | A schedule holding a partition must know which answers would cross it |
| Vendored harness: a node can be lost with its disk | `crates/dst/src/lib.rs`: `Step::LoseDisk` | The loss of a machine: the next boot of its number starts on a blank disk |
| Vendored simulated disk: a disk can fill | `crates/simdisk`, `crates/dst`: `Step::FillDisk`, `take_disk_refusals` | A full disk, met where the real one is met: SQLite's writes get `SQLITE_FULL` and plain file writes get ENOSPC's text |
| Vendored harness: when keepalive gave up can be read from outside | `crates/dst/src/net.rs`: `Net::stall_ended` | A schedule holding a partition must know when a sender may hear of a broken connection |
| Vendored simulated disk: what a full disk refused, by kind, and whether it is full | `crates/simdisk`, `crates/dst`: `take_file_refusals`, `disk_is_filled` | A check on the plain-file half of a full disk, and on a disk staying full through a crash |
| Vendored harness: a node's probes can be read from outside | `crates/dst/src/lib.rs`: `probes_of` | Which code ran behind a partition, one process at a time, where coverage only says it ran some time in the run |
| Vendored harness: who runs the scanner can be read from outside | `crates/dst/src/lib.rs`: `is_scanner` | A schedule that brings a scan forward gives it to the node elected to run it |
| Vendored harness: what the latest power loss did can be read from outside | `crates/dst/src/lib.rs`: `last_power_loss` | Coverage says a power loss tore a file some time in the run, and a window needs to know this one did |
| Vendored harness: a stalled connection can recover | `crates/dst`: `Step::NetAnswersAgain` | A healed partition must not leave connections due to break later |
| Vendored harness: the audit checks a reply's fence for any actor | `crates/dst/src/audit.rs`: `release` | Undone at the merge below: "a reply of any actor needs a passed check" already holds the read to the holder |
| Merge of the two harness branches | `crates/dst`: `Step::LoseNode` takes the disk away whole and `Step::LoseDisk` goes; `Step::FillDisk` replaces `Step::DiskFull`; `Cluster::harmed` is public, so a schedule can report what a cut held back; the harness keeps a count of what full disks refused | The same faults had been written twice, one name each is what stays |
| Determinism linter: a structure lint group, and no test code | `determinism/linter`: `structure_test_code`, the `structure` group, the list of crates | Test code a text scan can't see, written by a macro or under `cfg_attr` |
| Determinism linter: no second implementation of the seam | `determinism/linter`: `structure_second_implementation` | An `impl` a text scan can't read, with its trait renamed, re-exported or from a macro's input, and a `#[path]` that only looks like a sample folder |
| Determinism linter: nothing under a seeded scheduler reaches the world | `determinism/linter`: `structure_world_reach` | The world by another name: through a rename, an alias, a macro, a dependency's re-export, `extern`, or a value whose type nobody wrote |
| Determinism linter: one simulator, and scenarios call only it | `determinism/linter`: `structure_harness_reach` | A call past the simulator through a re-export, and what the runtime holds beside the seams of its simulation, such as a real clock |
| Determinism linter: no lint lowered and no unlisted cfg in a kernel crate | `determinism/linter`: `structure_suppression`, `LISTED_CFGS` | An `allow` or a `cfg` a text scan can't see, built from a macro's input or under `cfg_attr`, and what a `cfg` that evaluates false leaves no trace of |
| Determinism linter: no panic in a kernel crate, after expansion | `determinism/linter`: `structure_kernel_panic` | A panic inside a macro, where clippy's lints go by the macro the user wrote and miss it |
| Determinism linter: a crate the list does not name is a finding | `determinism/linter`: `structure_unlisted_crate` | A new crate would otherwise be held to no rule, and nobody would know |
| Determinism linter: a gate turned on by the environment, where a finding fails the build | `determinism/linter`: `DETERMINISM_STRUCTURE` | A target's `rustflags` replace `build.rustflags` and drop the group without a word, and a forced warning exits 0 |
| Determinism linter: no cfg in any row, whatever is declared | `determinism/linter`: `LISTED_CFGS`, `exhaustive_names` | `cfg(any())` from a build script or a manifest turned rustc's check off, and a false `cfg` hid anything from the lints in the rows the rule left out |
| Determinism linter: a package builds its library and binary, with no build script | `determinism/linter`: `structure_target` | A build script can rename the row a crate is held to, and a plain `main` under `tests/` or `benches/` is a test no other lint can recognize |
| Determinism linter: std is the world but for what is known not to be | `determinism/linter`: `structure_world_reach`, `PURE_STD` | A list of what to refuse misses what it does not name: `Path::exists`, `stdin`, `pipe`, `Receiver::recv_timeout`, `Condvar::wait_timeout`, `env::args`, and hashers when `determinism` is lowered |
| Determinism linter: every row lists what it may call, and a name is not where a crate is from | `determinism/linter`: `structure_harness_reach`, `HOST` | A helper crate carried the world in through a number, a function pointer, `impl Read` or a foreign function, a kernel crate could link `temper-io`, and `[lib] name` made any crate production |
| Determinism linter: reach goes by what a value holds and what an alias stands for | `determinism/linter`: `structure_harness_reach`, `structure_world_reach` | A listed path hands out a harness value, and a field, a function pointer, `.clone()`, an operator or a `for` loop runs it with no path to it. `pub type Mine = Harness` names it where no value shows |
| Determinism linter: no lint lowered on any node, through any macro, or by a forced warning | `determinism/linter`: `structure_suppression` | rustc's lint pass never hands over an attribute on a generic parameter or a pattern field, `thread_local!` passes its input's `allow` on under its own span, and `--force-warn` lowers a `forbid` |
| Determinism linter: the lists name what the simulator and the scenarios hold of the runtime | `determinism/linter`: `CRATES` | Reading values showed plain data the lists had not named: `View`, `Message`, `Activation`, `Owner`, `Process`, `RequestId` |
| Determinism linter: a structure gate leaves determinism to its own | `determinism/linter`: `DETERMINISM_STRUCTURE` | The determinism lints deny by default, so a `--workspace` run stopped at the build's own tool, which holds no such rule |
| Determinism linter: a code block in a doc comment is a test | `determinism/linter`: `structure_test_code` | `cargo test --doc` compiles and runs it, with no `#[test]` and no `--test` compile for a lint to see |
| Determinism linter: no implementation of the seam over a type parameter | `determinism/linter`: `structure_second_implementation` | An adapter in a production crate lets a scenario supply the behaviour through a trait of its own, with no `impl` of the seam to see |
| Determinism linter: a remapped path is a finding | `determinism/linter`: `structure_harness_reach` | A crate's metadata says where it is from, unless `--remap-path-prefix` wrote it |
| Determinism linter: the structure lints in this tree's own format | `determinism/linter/src/structure*` | `rustfmt` with this tree's settings |
| Determinism linter: the structure lints pass this tree's clippy | `determinism/linter/src/structure*` | This crate holds every clippy group at warn |
| Determinism linter: the README says what the structure lints flag now | `determinism/linter/README.md` | And what a gate still has to refuse by other means |
| Determinism linter: what the compiler writes when it lowers `?` lowers nothing | `determinism/linter`: `structure_suppression` | `?` lowers to code with an `allow` on it, and so does a test build's `main`. Neither has a source to read, and every `?` in a kernel crate was a finding |
| Determinism linter: the rows name what is on main | `determinism/linter`: `CRATES`, `SAMPLE_FOLDERS`, `open_to_all`, `OTHER_BINARIES` | `temper-admission` and `temper-egress` go out through `temper-io`, which makes them no crate for others to call freely. `temper-quint-parser` has a row, the simulator's two named test actors are samples, and `proof-gate` stays a second binary of `temper-admission`, by name, because C-15 and S-VERIFY-07 leave it nowhere else |
| Determinism linter: the kernel's row names what sealing reaches | `determinism/linter`: `KERNEL_THAT_SEALS`, `CRATES` | `temper-kernel` seals with RustCrypto's `chacha20poly1305`, whose types and traits land in `aead`, `chacha20`, `chacha20poly1305`, `cipher`, `crypto_common`, `hybrid_array`, `inout` and `typenum`. These eight are what the lint found on the kernel with its list empty, and nothing else. No other row changes |
| Vendored determinism linter: a definition is compared and not its printed path, and a strict group | `determinism/linter/src`: `path.rs` `definitions_named` and `real_path`, `lints.rs`, `lints/world.rs`, `lints/address.rs`, `lints/concurrency.rs`, `main.rs`: the `determinism_strict` group, off unless asked for | rustc prints what a crate calls a thing, so `extern crate std as os` or a dependency's `pub use std::time::Instant` hid every call from a deny-list compared by text. v2's gate also needs what the group holds: files, sockets, processes and threads by where they are defined, any raw pointer, a printed or hashed function pointer, and any `cfg` as rustc's own lexer reads it. A wait with a timeout and `Pointer::fmt` called by hand join the plain deny-list. Nothing else changes for a project that does not ask |

`CRATES` and the lists beside it in `determinism/linter/src/structure.rs` name this project's crates, and the fixtures in `tests/ui/structure` use the same names, with `--remap-path-prefix` standing in for where the real crates are. The rest of the structure lints is generic, so offering them back means replacing those lists.

`rustfmt.toml` here is empty and new, so this tree keeps its own format inside a repo that sets its own.
| Vendored harness: each run of a message answers for its own send | `crates/dst`: `sent_by` keeps every run that sent a message, and `delivered_opaque` spends one that was released | A frame that arrives twice runs its message twice, on one process, and each run sends its own copy. Keeping only the last run took a released send for one still waiting, and let one run's copy leave any number of times |
| Vendored harness: a digest of rows folds as it goes, and builds no string | `crates/dst/src/exec/trace_facts.rs`: `rows_digest` | Printing rows into a string a byte at a time was half of what a sweep of crash points cost. The digest of a database is the same value as before |
| Vendored harness: what a run's transaction shows can be read from outside | `crates/dst/src/exec/trace_facts.rs`: `rows_now`, `rows_of_commit_on_its_way`, in ad5b03c8 | What a commit will leave and what a failed run left, read as each happens, where `committed_rows` answers nothing once the next run has started |
| Vendored harness: what has not changed is not read again | `crates/dst`: `MemoryBucket::changes`, `Cluster::owner_of`, `note_probes`, `probe_bits_of`; `crates/probe`: `Reached::bits`; each core's `probe_bits` | Every check read each owner record out of JSON on every step, and each process's probes were spelled out into a set on every step, which was a quarter of what a run cost. Each answer is the same as before |
| Vendored storage: the same statements are parsed once a connection | `crates/storage/src/db.rs`: `run`, `prepare_cached` | Parsing the same few statements again for every read and write was a tenth of what a handler cost. An actor's own SQL is still prepared afresh, under its guard |
| Vendored harness: an image read once is not read again | `crates/dst/src/replay.rs`: `READ` | A file landing has the audit and the trace check each read the same image through a new database. Reading is a pure function of the bytes, as `PARSED` already has it |
| Vendored harness: a digest of rows folds their bytes, not their printed text | `crates/dst/src/exec/trace_facts.rs`: `ShownDigest` | Printed, each byte of a row took about three. Digests are only ever compared with each other, and each list and value says its length first, so what told two lists of rows apart still does |
| Vendored simulated disk: a read can fail, or be refused | `crates/simdisk`: `fail_reads`, `refuse_next_read`, `take_failed_reads`, `crates/dst`: `Step::FailReads`, `Step::RefuseNextRead`, `Harm::ReadFailed` | A read of a record that exists goes wrong on the disk, where SQLite meets it, so a request has to answer a typed failure and never absent or a create. An I/O error ends SQLite's whole transaction, and the runtime then fails the run whatever the machine said. A refused read fails one statement and leaves the transaction open, so only the machine stands between that and a wrong answer |
| Vendored runtime: a wake for an actor another node owns reaches that node | `crates/messaging`: `Event::WakeMoved`, `Effect::WakeArrived`, the wire's `Wake` kind; `crates/execution`: `Output::WakeMoved` names the address and the entries; `crates/timers`: `waiting_wakes` | v2's seam says a timer is delivered at least once while set, even on an unloaded actor (S-WORK-03). A wake went back to the scanner's node and a route from a refused load reached nobody, so a timer on an actor another live node owned never ran. It goes one way: losing it does no harm, since its entry stays for a later scan |
| Vendored runtime: a give-up leaves a record | `crates/storage`: `gave_up` on a timer's row, `Txn::timer_give_up`, a row under `GAVE_UP_PREFIX`, `forget_give_up`; `crates/execution`: `Actor::on_give_up`, `Ctx::forget_give_up`, the retry run | v2's seam says a give-up is recorded where the machine can read it and commit its outcome (S-WORK-03). A timer out of retries had its row deleted and nothing else written. Now the row stays until the actor has run `on_give_up`, so an unloaded actor still wakes for it, and a row names the timer until the actor has journaled it |
| Vendored harness: the host can deliver a timer as the seam allows | `crates/dst`: `Step::DeliverTimer`, `timer_rows_run`, `start_timer`, `timer_turn` | "It may run again after a crash": this runtime's own row keeps a repeat from ever happening, so v2's machine needs a harness to show it copes with one (S-WORK-02) |
| Determinism linter: the simulator stands in for the network, and scenarios call the door | `determinism/linter`: `SIMULATOR`, `SCENARIOS` | S-DOOR-08's scenarios run the real door over a fake at the I/O boundary, so the simulator names the boundary's traits and never `OsNetwork`, shares its one world behind a lock that one thread never waits on, and the scenarios name the door. Of `temper_egress::client`, a row names only what the scenarios use. A row lists prefixes, so `within` gained a `$` ending, meaning that item alone: `Client$` lets a scenario name the type and still refuses `Client::on_this_host`, which opens this host's network |
| Vendored simulated disk: shared memory goes with its files | `crates/simdisk`: `remove_all` | Removing a directory left each `-shm` behind, keyed by path. A connection that could not finish closing on a full disk leaves its shared memory, and the next database restored under that name read it, looked for frames in a log that no longer held them, and failed with a disk I/O error on every try, on that node, for good. A real disk removes `-shm` with the directory, so this was the simulator failing what a real disk would not. Seed 90 of `answers_name_their_actor_and_position` found it |
| Determinism linter: the host may read how a send ended | `determinism/linter`: `HOST` | A door turns a send's end into what it answers, so `temper-host` names `temperd_messaging::SendError` and `NeverRan`, and nothing else of that crate |
| Determinism linter: the crate that evaluates policy has a row of its own | `determinism/linter`: `POLICY`, `CRATES` | `temper-policy` builds Cedar's syntax tree and asks its authorizer, so its row names `cedar_policy_core`, and of the rest only `smol_str::SmolStr`, the string type Cedar's names are made of. No other row changes |
