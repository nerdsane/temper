# Temper

A verified app kernel for software that agents write.

An app is one [Quint](https://quint-lang.org) file, plus any Rust modules it names. Before a node will serve it, Temper parses it, lowers it to a table of moves, proves its rules with a solver whose proof a small checker must accept, and runs it under simulated faults. An app that fails any of that is refused, with the line and the reason. What gets served is what was checked.

Temper is unfinished. [docs/WHAT-IS-BUILT.md](docs/WHAT-IS-BUILT.md) says what works and what does not, claim by claim, with the check behind each one. It is dated in its header, so read it as a snapshot, and read the checks for the current answer.

> **Looking for Temper v1?** The earlier design is preserved, untouched, at the tag [`v1-archive`](https://github.com/nerdsane/temper/tree/v1-archive) and the branch [`archive/v1`](https://github.com/nerdsane/temper/tree/archive/v1). This is a rewrite from its lessons, not an upgrade: v2 does not run v1 specs.

## The idea

Everything that decides anything is a pure step: `(state, input) -> (state, effects)`. No clock, thread, file, socket or random source can compile into that code. Thin shells move bytes in and out. The simulator and the release binary run the same steps and differ only in the shell around them, so what the simulator proves about a step holds for the step that ships.

## How an app is checked

| Layer | What it does |
| --- | --- |
| Quint | Apps are written in a subset of Quint. Temper has its own parser for that subset and refuses anything outside it. |
| IR | The parser lowers the app to a closed intermediate form: the transition table (per move, the statuses it starts from, its guard, its effects and follow-ons), content-hashed. |
| Proofs | Admission turns each rule into obligations, has cvc5 or Z3 discharge them, and has a small proof checker (Ethos, Carcara and a Lean checker) accept the proofs. A solver's "unsat" is not taken on trust. |
| Rust modules | Modules an app calls are compiled to WebAssembly and proved against their stated rules with Verus. The module host has no compiler in it. |
| Simulation | The app runs on fixed seeds under injected faults (see below). |

The formal models of the kernel itself are in `models/` (Stateright, Quint, Verus) and the Lean proofs are in `proofs/lean`. `docs/MODELS.md` says what each states and what it leaves out, and `docs/TRUSTED-BASE.md` lists what a proven verdict still believes without proof.

## Deterministic simulation (DST)

The simulator in `crates/temper-sim` runs whole clusters of 3 to 5 production nodes in one process, from the same crates as the release build. Network, disk, clock, randomness and task scheduling are replaced at the I/O boundary by a seeded scheduler with simulated faults. One seed gives one run, and the same seed gives the same trace.

The suite (`scenarios/suite`) is a storm that installs apps, drives moves and faults, and holds every step to the kernel's invariants, plus written schedules that each aim at one race. A failing seed prints the scenario, the seed, the commit and the assertion that broke, so a failure can be replayed exactly.

Every bug the simulator finds in existing code is logged in [docs/DST-FINDINGS.md](docs/DST-FINDINGS.md), with whether it is open or fixed.

## Planted bugs

A check is only believed once it has been seen to fail. `plants/` holds 73 promise IDs, 358 patches in all. Each patch puts one known bug into the code, and `temper-v2 plant` applies it in a throwaway worktree, builds the workspace and requires the named check to fail on an assertion, not on a build error. A check that passes with its bug in place does not count as covering the promise.

The promises themselves are in [SPEC.md](SPEC.md): 169 IDs, each with the rule, the reason, how it is checked (`proven`, `dst`, `structure`, ...), and the bug planted against it.

## Repository layout

| Path | What is there |
| --- | --- |
| `SPEC.md` | What the kernel promises. The single source the checks read. |
| `crates/` | The kernel: `temper-ir`, `temper-step`, `temper-check`, `temper-kernel` and the Quint crates are the `no_std` core; `temper-host`, `temper-serve`, `temper-api`, `temper-egress`, `temper-policy`, `temper-wasm` and `temper-sim` build on it. `temper-io` is the only crate that touches files, the environment or the clock. |
| `checks/` | Every check, one script or program each. `temper-v2 check` runs them. |
| `scenarios/` | DST scenarios and their `RED.md` records of failing seeds. |
| `plants/` | The planted bugs. |
| `models/`, `proofs/` | Formal models (Stateright, Quint, Verus) and Lean proofs. |
| `promises/` | The ID list and routes generated from `SPEC.md`. |
| `tools/` | The `temper-v2` CLI, first-run and setup scripts, the module compiler. |
| `docs/` | Architecture, verification, DST findings, setup. Start with `docs/ARCHITECTURE.md`. |
| `vendor/` | Pinned third-party code, including the runtime the nodes run on. `vendor/temperd/VENDORED.md` lists every local change. |

## Quickstart

The toolchain is pinned in `rust-toolchain.toml` (Rust 1.99.1), so `rustup` fetches it.

```sh
export TEMPER_V2_SPEC=$PWD/SPEC.md
cargo build --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --locked -- -D warnings
```

Run one check:

```sh
cargo run -q --locked -p temper-v2 -- check --only 49-ir-vocabulary
```

A check exits 1 on a finding and 2 when it could not run, saying why. Many checks need more than cargo: cvc5 and Z3, Verus, Lean 4.34, Quint 0.33, a nightly Rust, and Docker for the checks that run a node on a bucket. On x86-64 Linux, `tools/setup/setup.sh` installs each at its pinned version and verifies it. [docs/SETUP.md](docs/SETUP.md) says where each tool comes from.

Run the simulator:

```sh
# one scenario, seeds 0 to 15
cargo run -q --locked -p temper-v2 -- dst a_storm_holds_every_invariant --seeds 16

# every scenario on 3 seeds, the first run twice to confirm the same trace
cargo run -q --locked -p temper-v2 -- dst all --seeds 3 --twice-first 1
```

A passing seed prints `trace <hash>` and exits 0. A failing one prints a `RED.md line:` you can replay with `--seed`.

Run a planted bug (list them with `ls plants/`):

```sh
cargo run -q --locked -p temper-v2 -- plant <ID>
```

To run an app on a node end to end, see `tools/first-run/run.sh` and [docs/FIRST-RUN.md](docs/FIRST-RUN.md).

## How it is built

Agents write most of the code and are held to the same rules as any contributor: a change lands only if the checks, the models and the simulator say it keeps its promises, and a new simulator scenario must be seen failing on its assertion before the code that fixes it exists. [AGENTS.md](AGENTS.md) holds the rules.

## License

MIT or Apache-2.0, at your option.
