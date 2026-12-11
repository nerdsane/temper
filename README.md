<p align="center">
  <img src="assets/readme-hero.jpg" alt="Temper tempering plant" width="1000">
</p>

<p align="center">
  <em>A runtime for cognitive applications, built by composing verified automatons.</em>
</p>

<p align="center">
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/License-MIT%2FApache--2.0-blue?style=for-the-badge" alt="License"></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-1.99.1-orange?style=for-the-badge" alt="Rust"></a>
  <a href="#status"><img src="https://img.shields.io/badge/Status-Pre--release-yellow?style=for-the-badge" alt="Pre-release"></a>
</p>

---

## Why Temper

Temper is a runtime for cognitive applications. You build one by composing automatons.

Software today comes in two kinds. Apps are deterministic, durable and auditable, but they break when input is ambiguous. Agents act on their own, but they work outside the software, through tool calls, chat logs and guardrails that fail easily. We think this split is temporary. Most code is human judgment written down once and frozen. When judgment can run inside a verified state machine, apps and agents become one thing. We call it the automaton.

An automaton is a self-contained unit of software that acts on its own under rules it can't change by itself. It mixes deterministic rules with model judgment in any ratio, including no judgment at all, and it can combine with other automatons or build new ones. The judgment runs at three speeds:

| | What runs | Speed and cost | What it decides |
| --- | --- | --- | --- |
| System 0 | Proven state machines (Quint lowered to Temper's IR), Rust modules proved with Verus, Cedar policy, a hash-chained log | Microseconds, $0 | Hard rules for authority, money and uniqueness, so autonomous software is safe to run fast. |
| System 1 | Small one-pass models (local, distilled, classifiers, tiny LLMs) | About 10 to 150 ms, cents or less | Which allowed move happens when input is ambiguous. The model can only pick a move that is enabled and that policy allows, and the spec is proven safe for every answer the model can give. |
| System 2 | Frontier reasoning models, agent loops, computer use under policy | Seconds to minutes | Unfamiliar cases, open-ended research and work, and writing or changing automaton blueprints. |

Automatons compose into automatons, the way two Unix processes or two living cells together make another. A plain Temper app is a System 0 automaton, and it makes no model calls. A specialist is mostly judgment, open-ended reasoning inside System 0 rules for its identity, grants, budget and sandbox lease. An app that calls a specialist is also an automaton, and so is a group of specialists and shared tools behind one boundary. Automatons talk to each other through typed, durable moves and call outside services only through egress, and policy checks both.

An automaton can also rebuild itself, which von Neumann called self-construction. Ordinary software changes its data at runtime but its blueprint only at deploy. An automaton treats its own blueprint (spec, rules, policy, model calls, interface) as data it can read, rewrite, verify and copy into new automatons. Temper admits a changed blueprint only after the checks the first one passed.

Over time judgment turns into rules. Work a person did moves to a System 2 agent, then to a System 1 model, then to a System 0 rule, and when a fixed rule stops fitting, the work opens back up to System 1, System 2 and a person. Temper today runs the verified System 0 layer, calls System 1 and System 2 through explicit module calls, and checks every blueprint change at admission. Temper does not move work between layers automatically from production traces yet, though that is where we are going.

Our motto is "safely, without limits". The kernel checks authority, legal moves, durability and bounds, and it does not restrict automatons to a fixed set of templates, because the proofs, policy and log let an automaton change itself safely.

```text
Person or agent
  says what an automaton may do and must preserve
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
  live actors + typed API + durable log + egress
    |
    | used by
    v
People, models, agents and other automatons
  call in, compose, write the next spec

Automatons build on automatons.
```

[UniKon](https://unikon.dev) (Universal Constructor) is built on top of Temper. Temper, the open kernel, verifies and runs automatons. UniKon adds multi-tenant hosting, sign-in and sharing, live React interfaces for people, credentials from a vault that egress injects into outside calls, and an MCP endpoint where coding agents (Claude Code, Codex) or automatons themselves construct, inspect and change verified automatons while they run.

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

Temper is built on these ideas.

---

## Quick start

The toolchain is pinned in `rust-toolchain.toml` (Rust 1.99.1), so `rustup` fetches it.

```bash
export TEMPER_V2_SPEC=$PWD/SPEC.md
cargo build --workspace --locked
cargo run -q --locked -p temper-v2 -- check --only 49-ir-vocabulary
```

The `check` command runs the scripts in `checks/`. A check exits 1 on a finding and 2 when it could not run, and says why. Many checks need more than cargo: cvc5 and Z3, Verus, Lean 4.34, Quint 0.33, a nightly Rust, and Docker for the checks that run a node on a storage bucket. On x86-64 Linux, `tools/setup/setup.sh` installs each at its pinned version and verifies it, and [docs/SETUP.md](docs/SETUP.md) says where each comes from.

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

To run an automaton on a node end to end, see `tools/first-run/run.sh` and [docs/FIRST-RUN.md](docs/FIRST-RUN.md).

---

## What an automaton looks like

An automaton is one [Quint](https://quint-lang.org) file, plus any Rust modules it names. It has four parts:

- Behavior: the states, the moves between them, the guard on each move and what each move writes.
- Data: the types of the records and of what callers send, which become the typed API.
- Authorization: who may make which move, checked by a policy that is part of the automaton.
- Application logic: Rust modules that a move calls, compiled to WebAssembly and run inside per-call limits. A module can be pure code, or it can call a model.

Each part is small enough for an agent to write and a person to read. This is the start of `docs/first-run/spec.qnt`, a note that can be written, amended and closed, and a System 0 automaton with no model calls:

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

`amend` and `close` start only from `Open`, so a node refuses both on a closed note. This example declares no rule of its own. When an automaton declares a rule, admission proves it before the node serves the automaton, and refuses the automaton with the line and the reason if the proof fails. The rest of the file is generated: it connects these moves to the Quint model.

Temper's own parser accepts a subset of Quint and nothing else. It lowers an automaton to a table of moves with a content hash, and one interpreter, `temper-step`, runs that table for the simulator, the node and the prover.

### Composing automatons: Sydney air traffic control

[Sydney Air Traffic Control](https://a85m08yh6p79.unikon.app/) is a research application running live on Temper through UniKon. It reads public ADS-B traffic around Sydney Airport (`SYD`) from `opendata.adsb.fi` every 15 seconds, and four controller roles (`APP`, `TWR`, `DEP` and `FLOW`) coordinate the flights it sees. The app issues no instructions to real aircraft.

One Quint spec composes the airspace automatons (`Sector`, `Clearance`, `Instruction`) with native TemperPaw LLM controller automatons (`Agent`, `Session`, `Turn`, `ToolCall`, `Computer`) and 10 Rust modules proved with Verus, running across all three speeds:

- System 0: `feed` parses the 15-second ADS-B sweeps. `sepcheck` checks 4D separation in exact fixed-point integer arithmetic (5.0 nm horizontal or 1,000 ft vertical, across 21 steps over 5 minutes) against live traffic and against every active clearance another controller already holds, plus Sydney's 3,000 ft minimum safe altitude floor. The spec's rules cover the crossing runways `34L` and `07/25`, Tower-only runway authority, handoffs with one owner at a time (`APP` → `TWR` → `DEP`), emergency priority, and final verdicts that can't be overwritten.
- System 1: `jev` triages each sweep into `quiet`, `watch` or `escalate`, so routine sweeps skip System 2 calls.
- System 2: native controller agents (`Agent` / `Session` / `Turn` / `ToolCall`) run Codex in isolated Tensorlake sandboxes and call back into System 0 over MCP; System 0 decides every clearance and instruction before state changes.

Every approved clearance must hold 4D separation, the 3,000 ft floor, and picture freshness:

```quint
val approved_keeps_separation_and_floor: bool = rule(
  every(clearance_record_rows, k => k.verdict == Approved implies (
    k.violations == 0 and k.steps == 21 and k.min_alt_ft >= 3000 and k.age_s >= 0 and k.age_s <= 90
  )),
  "Every approved clearance keeps 5 nm or 1,000 ft from all traffic and the 3,000 ft floor at all 21 steps, on a picture at most 90 s old."
)
```

Runways `34L` and `07/25` physically intersect, so one slot governs both:

```quint
val runway_is_one_slot: bool = rule(
  every(sector_record_rows, s =>
    (s.runway == 0 or s.runway == 34 or s.runway == 7)
    and ((s.runway == 0) iff (s.holder == ""))
  ),
  "The crossing runways 34L and 07/25 are one slot: free with no holder, or one runway with exactly one holder."
)
```

For the live deployment (`a85m08yh6p79` v7):

- Verus proved all 10 of 10 Rust WASM modules (`sepcheck`, `feed`, `jev`, `dispatch`, `bearer`, and the 5 native agent-loop modules) and caught an unbounded counter overflow in `feed.rs` before admission.
- Admission proved all **23 of 23** Quint safety rules inductively on the live builder in 22.1 s (0 `runtime-enforced`, 0 translation gaps) — and refused a deliberately broken rule (`only_approved_clearances_read_back`) at admission with `rejected-false`. Stock Lean 4 (`4.34.0`) independently verified exported theorems with 0 `sorry` and only the standard axioms (`propext`, `Classical.choice`, `Quot.sound`).
- Deterministic simulation passed 8 of 8 seeds (742 commits, 126 module calls, 49 takeovers, and 3,785 injected faults across 30 fault classes, with 0 safety violations).
- Live on real Sydney traffic, System 0 refused a heading-only vector for descending flight `QLK426D` (projected to 963 ft, below the 3,000 ft floor), refused `CCA173` converging with `CSN325`'s active cleared path (4.57 nm / 635 ft), and refused clearing `QLK203D` onto runway `07` while `QLK2D` held crossing runway `34L`.

The live ADS-B transponders, the React interface and the trusted base in [docs/TRUSTED-BASE.md](docs/TRUSTED-BASE.md) are outside the proof.
---

## What gets verified

An automaton has to pass four layers before a node serves it.

- Parser: Temper's own, accepting only the Quint subset and refusing anything outside it.
- Proofs: admission turns each rule into SMT obligations, cvc5 (with Z3 as a second opinion) discharges them, and Temper's own small Rust proof checker — whose rules are proved sound in Lean 4 — accepts or rejects every proof certificate (obligations can also be exported for direct verification in stock Lean 4). Temper does not take a solver's "unsat" on trust.
- Rust modules: proved against their stated rules with Verus.
- Simulation: the automaton runs on fixed seeds under injected faults.

The kernel gets the same checking. Its formal models are in `models/` (Stateright, Quint, Verus) and its Lean proofs are in `proofs/lean`. [docs/MODELS.md](docs/MODELS.md) says what each states and leaves out, and [docs/TRUSTED-BASE.md](docs/TRUSTED-BASE.md) lists what a proven verdict still assumes without proof.

### Deterministic simulation

`crates/temper-sim` runs whole clusters of 3 to 5 production nodes in one process, built from the same crates as the release binary. A seeded scheduler replaces the network, disk, clock, randomness and task scheduling, and injects faults. One seed gives one run, and the same seed gives the same trace.

`scenarios/suite` has a storm that installs automatons, drives moves and faults, and checks every step against the kernel's invariants, plus written schedules that each aim at one race. Every bug the simulator finds in existing code goes into [docs/DST-FINDINGS.md](docs/DST-FINDINGS.md), open or fixed.

### Planted bugs

A check counts only after it has failed once on a planted bug. `plants/` has 360 patches for 73 promise IDs, and each patch puts one known bug into the code. The `plant` command applies it in a throwaway worktree, builds the workspace and requires the named check to fail on an assertion (a build error does not count). A check that passes with its bug in place does not cover the promise.

[SPEC.md](SPEC.md) has the promises: 169 IDs, each with the rule, the reason, how it is checked (proof, simulation or structure) and the bug planted against it.

---

## Architecture

```text
Automaton: one Quint file + Rust modules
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
| `tools/` | The CLI, first-run and setup scripts, the module compiler. |
| `docs/` | Architecture, verification, simulation findings, setup. |
| `vendor/` | Pinned third-party code, including the runtime nodes run on. `vendor/temperd/VENDORED.md` lists every local change. |

</details>

---

## What Temper is and is not

Temper is a verified runtime for cognitive applications, which people and agents build by composing automatons.

| It is not | Why |
| --- | --- |
| The runtime the agent runs in | Hosted agent platforms and CLIs run the agent itself. Temper runs the automatons an agent calls, composes and changes, from wherever the agent runs. |
| A framework for the agent loop | SDKs handle prompts, tools and conversation. In Temper, model judgment runs inside an automaton's rules: verified state machines, egress checked by policy, typed APIs. |
| A backend-as-a-service | A BaaS gives you CRUD from a data schema and leaves the rules of the system implicit. Temper compiles an automaton from an explicit contract (legal moves, required invariants, policy) and verifies it before it runs. |
| A workflow builder | There is no flow editor. You declare capabilities as verified automatons that any person, model or agent can call. |

---

## Status

Temper is under active development and the API is not frozen. It is running live multi-actor cognitive applications in production (Quint specs, Verus-proved WASM modules, Cedar policies, and Lean-verified proofs). [SPEC.md](SPEC.md) is the canonical list of kernel promises, and [docs/WHAT-IS-BUILT.md](docs/WHAT-IS-BUILT.md) is an earlier point-in-time snapshot; run `temper-v2 check` for the current status on your checkout.

## How it is built

Agents write most of the code, under the rules any contributor follows. A change is merged when the checks, the models and the simulator pass against SPEC.md, and a new simulation scenario must be seen failing on its assertion before the code that fixes it exists. [AGENTS.md](AGENTS.md) has the rules.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

Copyright (c) 2026 [Sesh Nalla](https://github.com/nerdsane) / [Rita Agafonova](https://github.com/rita-aga)
