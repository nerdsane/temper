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

`CRATES` and the lists beside it in `determinism/linter/src/structure.rs` name this project's crates, and the fixtures in `tests/ui/structure` use the same names, with `--remap-path-prefix` standing in for where the real crates are. The rest of the structure lints is generic, so offering them back means replacing those lists.

`rustfmt.toml` here is empty and new, so this tree keeps its own format inside a repo that sets its own.
