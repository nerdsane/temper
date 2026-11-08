# Determinism linter

A Rust lint for nondeterministic API usage, with deterministic replacements for
time, randomness, and hash collections.

```sh
cargo determinism check
cargo determinism fix
```

## Components

| Crate | Toolchain | Purpose |
| --- | --- | --- |
| [`temper-sdk`](../../sdk/README.md) | stable | Runtime replacements |
| [`cargo-determinism`](../cargo) | stable | Cargo subcommand |
| [`determinism-linter`](.) | pinned nightly | Rust compiler lints |

Only the determinism linter requires nightly. Its driver runs as
`RUSTC_WORKSPACE_WRAPPER`, so user projects and dependencies keep their normal
toolchain.

## Install

```sh
cargo install cargo-determinism
cargo determinism setup
cargo determinism check
cargo add temper-sdk # when accepting replacements
```

`setup` installs the pinned nightly and builds the determinism linter driver in
`~/.determinism`. It does not change the default toolchain.

Projects that use `#[expect(...)]` for these lints also need:

```toml
[lints.rust]
unknown_lints = "allow"
```

Stable rustc does not know the driver-only lint names. This setting also hides
typos in other lint names, so omit it when the project has no opt-outs.

## Lints

Rules use resolved definition paths, so aliases and re-exports are detected
without matching unrelated APIs that share a name.

| Category | Lint | Flags | Fix |
| --- | --- | --- | --- |
| `time` | `nondeterministic_system_time_now` | `SystemTime::now` | Automatic |
| `time` | `nondeterministic_instant_now` | `Instant::now` | Requires review |
| `time` | `nondeterministic_system_time_elapsed` | `SystemTime::elapsed` | No replacement |
| `time` | `nondeterministic_instant_elapsed` | `std::time::Instant::elapsed` | No replacement |
| `rand` | `nondeterministic_random_value` | `rand::random` | Requires review |
| `rand` | `nondeterministic_thread_rng` | `rand::rng`, `rand::thread_rng` | Requires review |
| `rand` | `nondeterministic_os_rng` | `rand::rngs::OsRng` | No replacement |
| `hasher` | `nondeterministic_random_hash_state` | `std::hash::RandomState` | Requires review |
| `hasher` | `nondeterministic_default_hasher` | `std::hash::DefaultHasher` | Requires review |
| `collections` | `nondeterministic_hash_map_type` | `std::collections::HashMap` | Requires review |
| `collections` | `nondeterministic_hash_set_type` | `std::collections::HashSet` | Requires review |
| `concurrency` | `nondeterministic_thread_spawn` | `std::thread::spawn`, `Builder::spawn`, `Builder::spawn_scoped`, `Scope::spawn` | No replacement |
| `concurrency` | `nondeterministic_thread_sleep` | `std::thread::sleep` | No replacement |
| `concurrency` | `nondeterministic_task_spawn` | `tokio::spawn`, `tokio::task::spawn_blocking`, `spawn_local`, and the `spawn` methods of `Handle`, `Runtime`, `JoinSet` and `LocalSet` | No replacement |
| `env` | `nondeterministic_env_var` | `std::env::var`, `std::env::vars` | No replacement |
| `env` | `nondeterministic_process_id` | `std::process::id` | No replacement |
| `address` | `nondeterministic_pointer_format` | `{:p}` | No replacement |
| `address` | `nondeterministic_pointer_address_cast` | pointer-to-integer casts | No replacement |

The `determinism_strict` lint group is off unless asked for, with
`--force-warn=determinism_strict`. It is for code that must take nothing from
the world, and flags what is fine in most programs:

| Rule | What it flags |
| --- | --- |
| `nondeterministic_world_access` | files, sockets, processes, threads, the environment, `asm!` and `extern` blocks, by where each is defined |
| `nondeterministic_program_entry` | a program's arguments and exit code |
| `nondeterministic_pointer_value` | any value holding a raw pointer or a `NonNull` |
| `nondeterministic_function_address` | a function pointer printed or hashed |
| `nondeterministic_conditional_code` | the word `cfg`, `cfg_attr` or `cfg_...` anywhere in a crate's files, as rustc's lexer reads them |

The `determinism` lint group contains every other rule. Checks fail on findings and
stale `#[expect]` annotations by default:

```sh
cargo determinism check
```

### Fixes

`cargo determinism fix` delegates to `cargo fix`, including Cargo's normal
source-control checks and handling of machine-applicable suggestions. Pass
options such as `--allow-dirty` or `--allow-no-vcs` when needed.

Automatic fixes require the `temper-sdk` dependency and the replacement API.
If either is missing, the lint prints a `cargo add` command instead
of applying a rewrite that would fail to compile.

Suggestions that require review change visible types and are not applied
automatically. Rules without replacements require manual changes.
Rewrites replace only the callee path, preserving
generic arguments and call arguments.

`SystemTime::elapsed()` reads the real clock even on a timestamp obtained from
the SDK. Use `temper_sdk::determinism::time::now().duration_since(timestamp)`
instead. For monotonic elapsed time, create a
`temper_sdk::determinism::time::Instant` and call its `elapsed()` method.
Both std `elapsed` methods require manual changes; no automatic fix is offered.

## Structure lints

A second group, `structure`, holds a project to what its own crates may contain
and reach. Rules see the code after macro expansion, with resolved paths, so a
macro, a string or a re-export hides nothing from them.

The group is off by default. A gate runs the driver as `RUSTC_WORKSPACE_WRAPPER`
with `DETERMINISM_STRUCTURE` in its environment, in a clean target directory:

```sh
DETERMINISM_STRUCTURE=1 CARGO_INCREMENTAL=0 \
  cargo check --workspace --all-targets --all-features --keep-going
```

Any finding then fails the build, and no flag, attribute, `--cap-lints` or `rustflags`
in a `.cargo` config lowers it or drops it. Each of the three selections matters:
`--workspace` past `default-members`, `--all-targets` for the `--test` compile that
shows test functions, and `--all-features` for a target with `required-features`. To
read the findings without failing, pass `--force-warn=structure` instead of the variable.

A `rustc-wrapper` in a `.cargo` config runs in front of the driver, and nothing the
driver does can see it, so a gate has to refuse that file by other means.

Which crate each rule holds in is `CRATES` in `src/structure.rs`, read by package
name, so every target of a package is held to its row. That list is the one part
that belongs to a project.

| Lint | Flags |
| --- | --- |
| `structure_test_code` | Test functions, however written, and code blocks in doc comments |
| `structure_second_implementation` | An `impl` of a production seam trait outside production crates and the named sample folders, and one over a type parameter anywhere |
| `structure_world_reach` | A path, call or value that lands on a thread, task, clock, socket, file, process or source of randomness, `extern` or `asm!`, and all of `std` but what is known to reach nothing |
| `structure_harness_reach` | A path, call or value that lands anywhere but production crates and what the package's row names, the runtime's harness among them, a dependency past that list, and a crate named as one of ours that is not it |
| `structure_suppression` | `#[allow]`, `#[expect]`, `#[warn]` and a hand-written `#[automatically_derived]`, however produced and on any node, and a lint lowered on the command line, `--force-warn` among those |
| `structure_kernel_panic` | `unwrap`, `expect` and panicking macros, `assert!` among them, inside a macro or not |
| `structure_unlisted_crate` | A package the list has no row for |
| `structure_target` | A build script, a target other than the package's own library and binary but for `OTHER_BINARIES`, and a package not named after its directory |

A crate on the list may ask after no `cfg` but `LISTED_CFGS`, whatever a build script
or the command line declares. Those report as rustc's own `unexpected_cfgs`, at the
group's level.

## Opting out

Use `#[expect]` to record an intentional exception:

```rust
#[expect(nondeterministic_system_time_now)]
fn deliberate_timestamp() -> std::time::SystemTime {
    std::time::SystemTime::now()
}
```

This is the only supported way to disable a lint. Place the annotation on a
function, module, or crate to choose the scope. An unfulfilled expectation is
an error when running `cargo determinism check`.

## Runtime replacements

The [determinism runtime](../../sdk/README.md) provides the
replacement APIs suggested by the linter. Its README covers setup, usage, and
reproducibility guarantees. Concurrency lints report nondeterminism but do not
make scheduling deterministic.

## Development

Run these commands from the repository root. The linter has its own pinned
nightly toolchain, selected by changing into its directory:

```sh
cargo test --workspace --all-features
(cd determinism/linter && cargo test --workspace)

# Update rewrite fixtures.
(cd determinism/linter && cargo test --test ui -- --bless)

# Install from this checkout and lint the repository.
cargo install --path determinism/cargo --locked
cargo determinism setup --path determinism/linter
cargo determinism check --workspace --all-features
```

When adding a rule, use `DETERMINISM_DEBUG_PATHS=1` to inspect rustc definition
paths, then add the lint declaration, deny-list entry, and UI fixture.

## Supported editions

The linter supports Rust 2018 and newer. `check` and `fix` reject Rust 2015
packages before lint analysis; migrate their edition before using the linter.
Environment checks cover `std::env::{var, vars, var_os, vars_os}`.
