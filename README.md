<p align="center">
  <img src="assets/readme-hero.jpg" alt="Temper tempering plant" width="1000">
</p>

<p align="center">
  <em>A verified, policy-driven runtime for agents that build their own tools.</em>
</p>

<p align="center">
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/License-MIT%2FApache--2.0-blue?style=for-the-badge" alt="License"></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-1.99.1-orange?style=for-the-badge" alt="Rust"></a>
  <a href="#status"><img src="https://img.shields.io/badge/Status-Pre--release-yellow?style=for-the-badge" alt="Pre-release"></a>
</p>

---

> This is Temper v2, a rewrite from what v1 taught us. Temper v1 is untouched at the tag [`v1-archive`](https://github.com/nerdsane/temper/tree/v1-archive) and the branch [`archive/v1`](https://github.com/nerdsane/temper/tree/archive/v1). v2 does not run v1 specs.

## Why Temper

Temper is a machine tool for agents.

Agents are fast at writing code, but the code drifts: invariants get missed, integrations break in ways no one anticipated. Temper inverts the path. Agents describe what a system should do, and Temper builds the running version from the description.

An app can be replaced under a running node, and the promises about that are the `S-EVOLVE` entries in [SPEC.md](SPEC.md). Temper has no barrier yet that confirms every node has taken a change.

```text
Agent
  understands a need
    |
    | writes
    v
Spec
  Quint state machine + Rust modules (WASM) + policy
    |
    | verifies
    v
Kernel
  parser + SMT proofs + Verus + deterministic simulation
    |
    | serves
    v
Runtime
  live actors + typed API + durable log
    |
    | used by
    v
Same or another agent
  calls in, composes, writes the next spec

Tools build on tools.
```

---

## Ideas about the near future of software

1) No CI. Agents prove each change against rules while they write it.
2) Code is a cache: rules stay, code regenerated with better models.
3) No staging, simulation instead.
4) Humans direct in plain words, agents compile that into formal rules, humans don't read the formulas, only examples and counterexamples.
5) Agents find the rules the human never knew to express (and ask to confirm them).
6) The checker catches contradictions between human's rules while they're still directing.
7) Unchecked/unproved code becomes legacy code.
8) Branches come back as experiments (many versions at once, humans pick among winners).
9) Software gets bred, not built.
10) Slop is variation without selection.
11) If UI is generated on the fly, design becomes the rules every generated screen must follow. A checker runs those rules on every generation.
12) Apps evolve from how they're used.
13) Everyone uses their own software version. One product becomes many personal versions, that stay compatible via shared rules.

Temper embodies these ideas.

---

## Quick start

The toolchain is pinned in `rust-toolchain.toml` (Rust 1.99.1), so `rustup` fetches it.

```bash
export TEMPER_V2_SPEC=$PWD/SPEC.md
cargo build --workspace --locked
cargo run -q --locked -p temper-v2 -- check --only 49-ir-vocabulary
```

`temper-v2 check` runs the scripts in `checks/`. A check exits 1 on a finding and 2 when it could not run, and says why. Many checks need more than cargo: cvc5 and Z3, Verus, Lean 4.34, Quint 0.33, a nightly Rust, and Docker for the checks that run a node on a bucket. On x86-64 Linux, `tools/setup/setup.sh` installs each at its pinned version and verifies it, and [docs/SETUP.md](docs/SETUP.md) says where each comes from.

Run the simulator on a hostile cluster:

```bash
# one scenario, seeds 0 to 15
cargo run -q --locked -p temper-v2 -- dst a_storm_holds_every_invariant --seeds 16

# every scenario on 3 seeds, the first one run twice to confirm the same trace
cargo run -q --locked -p temper-v2 -- dst all --seeds 3 --twice-first 1
```

A passing seed prints `trace <hash>` and exits 0. A failing one prints a `RED.md line:` that names the scenario, the seed, the commit and the broken assertion, and you replay it with `--seed`.

Plant a bug and watch a check catch it (`ls plants/` lists the IDs):

```bash
cargo run -q --locked -p temper-v2 -- plant <ID>
```

To run an app on a node end to end, see `tools/first-run/run.sh` and [docs/FIRST-RUN.md](docs/FIRST-RUN.md).

---

## What an app looks like

An app is one [Quint](https://quint-lang.org) file, plus any Rust modules it names. It has four parts:

- Behavior: the states, the moves between them, the guard on each move and what each move writes.
- Data: the types of the records and of what callers send, which become the typed API.
- Authorization: who may make which move, checked by a policy that is part of the app.
- Application logic: Rust modules that a move calls, compiled to WebAssembly and run inside per-call limits.

Each part is small enough for an agent to write and a person to read. This is the start of `docs/first-run/spec.qnt`, a note that can be written, amended and closed:

```quint
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = Open | Closed
  type Row = { phase: Phase, says: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { says: str }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "amend", from: Statuses([Open]) },
    { name: "close", from: Statuses([Open]) },
  ]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, says: i.says }, follow: [] }
  pure def amend_guard(t: Row, i: WriteIn, c: Ctx): bool = true
  pure def amend_apply(t: Row, i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, says: i.says }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Closed }, follow: [] }
  // ...
}
```

`amend` and `close` start only from `Open`, so a node refuses both on a closed note. This example states no rule of its own. When an app does state one, admission proves it before the node serves the app, and refuses the app with the line and the reason if the proof fails. The rest of the file is generated: it connects these moves to the Quint model.

Temper's own parser accepts a subset of Quint and nothing else. It lowers an app to a table of moves with a content hash, and one interpreter, `temper-step`, runs that table for the simulator, the node and the prover.

---

## What gets verified

An app has to pass four layers before a node serves it.

- Parser: Temper's own, for the accepted Quint subset. The parser refuses anything outside it.
- Proofs: admission turns each rule into obligations, cvc5 or Z3 discharges them, and a small proof checker (Ethos, Carcara, and a Lean checker) accepts or rejects the proofs. Temper does not take a solver's "unsat" on trust.
- Rust modules: proved against their stated rules with Verus.
- Simulation: the app runs on fixed seeds under injected faults.

The kernel gets the same checking. Its formal models are in `models/` (Stateright, Quint, Verus) and its Lean proofs are in `proofs/lean`. [docs/MODELS.md](docs/MODELS.md) says what each states and leaves out, and [docs/TRUSTED-BASE.md](docs/TRUSTED-BASE.md) lists what a proven verdict still assumes without proof.

### Deterministic simulation

`crates/temper-sim` runs whole clusters of 3 to 5 production nodes in one process, built from the same crates as the release binary. A seeded scheduler replaces the network, disk, clock, randomness and task scheduling, and injects faults. One seed gives one run, and the same seed gives the same trace.

`scenarios/suite` has a storm that installs apps, drives moves and faults, and checks every step against the kernel's invariants, plus written schedules that each aim at one race. Every bug the simulator finds in existing code goes into [docs/DST-FINDINGS.md](docs/DST-FINDINGS.md), open or fixed.

### Planted bugs

A check counts only after it has failed once on a planted bug. `plants/` has 358 patches for 73 promise IDs, and each patch puts one known bug into the code. `temper-v2 plant` applies it in a throwaway worktree, builds the workspace and requires the named check to fail on an assertion (a build error does not count). A check that passes with its bug in place does not cover the promise.

[SPEC.md](SPEC.md) has the promises: 169 IDs, each with the rule, the reason, how it is checked (proof, simulation or structure) and the bug planted against it.

---

## Architecture

```text
App: one Quint file + Rust modules
  |
  v
temper-quint-parser, temper-quint     refuse anything outside the subset
  |
  v
temper-ir                             move table, canonical encoding, content hash
  |
  +--> temper-check, temper-admission explorer, proofs, verdict
  |
  v
temper-step                           the one interpreter of the table, pure
  |
  v
temper-kernel (actor machine)         commits, receipts, timers, messages, claims
  |
  v
temper-host, runtime, temper-serve    actors on a node, HTTP API
```

Decision logic is a pure step, `(state, input) -> (state, effects)`. No clock, thread, file, socket or random source can compile into that code, and thin shells move the bytes. The simulator and the release binary run the same steps and differ only in the shell around them, so what the simulator shows about a step is true of the step that ships. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) has the full layer table.

<details>
<summary>Repository layout</summary>

| Path | Contents |
| --- | --- |
| `SPEC.md` | What the kernel promises. The checks read it. |
| `crates/` | The kernel. `temper-ir`, `temper-step`, `temper-check`, `temper-kernel` and the Quint crates are `no_std` core. `temper-host`, `temper-serve`, `temper-api`, `temper-egress`, `temper-policy`, `temper-wasm` and `temper-sim` build on it. `temper-io` is the only crate that touches files, the environment or the clock. |
| `checks/` | One script or program per check. |
| `scenarios/` | Simulation scenarios and the `RED.md` records of failing seeds. |
| `plants/` | The planted bugs. |
| `models/`, `proofs/` | Formal models and Lean proofs. |
| `promises/` | The ID list and routes generated from `SPEC.md`. |
| `tools/` | The `temper-v2` CLI, first-run and setup scripts, the module compiler. |
| `docs/` | Architecture, verification, simulation findings, setup. |
| `vendor/` | Pinned third-party code, including the runtime nodes run on. `vendor/temperd/VENDORED.md` lists every local change. |

</details>

---

## What Temper is and is not

Temper is a verified runtime for the systems agents build.

| It is not | Why |
| --- | --- |
| The runtime the agent runs in | Hosted agent platforms and CLIs run the agent itself. Temper is what the agent calls from wherever it runs. |
| A framework for the agent loop | SDKs handle prompts, tools and conversation. Temper holds what the loop calls into: verified state, integrations checked by policy, typed APIs. |
| A backend-as-a-service | A BaaS gives you CRUD from a data schema and leaves the rules of the system implicit. Temper compiles a runtime from an explicit contract (legal moves, required invariants) and verifies it before it runs. |
| A workflow builder | There is no flow editor. Capabilities are declared as verified state machines that any caller can use. |

---

## Status

Temper v2 is unfinished and the API is not frozen. [docs/WHAT-IS-BUILT.md](docs/WHAT-IS-BUILT.md) lists what works and what fails, with the run behind each claim. Its header is dated 15 November, so read it as a snapshot and run the checks for the current answer.

## How it is built

Agents write most of the code, under the rules any contributor follows. A change is merged when the checks, the models and the simulator pass against SPEC.md, and a new simulation scenario must be seen failing on its assertion before the code that fixes it exists. [AGENTS.md](AGENTS.md) has the rules.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

Copyright (c) 2026 [Sesh Nalla](https://github.com/nerdsane) / [Rita Agafonova](https://github.com/rita-aga)
