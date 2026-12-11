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

Temper is a runtime for cognitive applications. You build one by composing verified automatons.

Agents now get longer jobs, more tools and more authority. Agent systems went from one agent with tools, to a few agents with roles, to swarms working toward one goal. Durable actors keep each agent running across crashes, and teams borrow management practice to coordinate them. When agents act on real work, three things are still missing:

- Cognition routing: the runtime doesn't say which decisions need reasoning, which need a fast prediction and which need a fixed rule, so every step calls a model.
- Explicit transitions: the allowed statuses and moves are implicit in prompts and handler code.
- Verification: durable delivery proves that a message arrived and was saved, but it doesn't prove that two aircraft stay 5 nm apart.

Cognitive systems engineering has studied this problem since 1983, in cockpits, control rooms and air traffic control. Hollnagel and Woods treat people and software as one joint system, Leveson treats safety as enforcing constraints, and Rasmussen separates skills, rules and knowledge. Temper applies those ideas to agents. A cognitive application is that joint system, with people, agents and models working inside one spec whose rules the runtime enforces.

Its decisions run in three modes. The names borrow Kahneman's System 1 and System 2 and add a System 0, close to Rasmussen's skills, rules and knowledge:

| | What runs | Speed and interface | What it decides | Checked by |
| --- | --- | --- | --- | --- |
| System 0, mechanical | Proven state machines (Quint lowered to Temper's IR), Rust modules proved with Verus, Cedar policy, a hash-chained log | Microseconds, typed calls, $0 | Hard rules for authority, money and uniqueness, so autonomous software is safe to run fast. | Tests, simulation and proof |
| System 1, fast | Classifiers, predictors and forecasters (Jev, Toto), distilled or tiny models | Milliseconds, a typed decision with a probability | Which allowed move happens when input is ambiguous. The model can only pick a move that is enabled and that policy allows, and the spec is proven safe for every answer the model can give. | Accuracy and calibration |
| System 2, deliberate | Frontier reasoning models, agent loops, computer use under policy | Seconds to hours, natural language | Unfamiliar cases, long multi-turn work, and writing or changing automaton blueprints. | Evaluating behavior on scenarios |

Platform engineering (Fournier and Nowland) says to keep the building blocks few, so Temper has one, the automaton. An automaton is a communicating state machine with its behavior, data, policy and logic, small enough to fit in your head. It acts on its own under rules it can't change by itself, and it mixes fixed rules with model judgment in any ratio, including none. The same unit covers four uses:

- An agent loop is mostly System 2, open-ended reasoning inside System 0 rules for its identity, grants, budget and sandbox lease.
- A smart workflow triages with System 1 and acts through System 0 moves.
- A deterministic workflow (sync, record, notify) is System 0 and makes no model calls.
- A safety check is System 0 and passes only what is proven safe.

Automatons compose into automatons, the way two Unix processes or two living cells together make another. An app that calls an agent is also an automaton, and so is a group of agents and shared tools behind one boundary. Automatons talk to each other through typed, durable moves and call outside services only through egress, and policy checks both.

An automaton can also rebuild itself, which von Neumann called self-construction. Ordinary software changes its data at runtime but its blueprint only at deploy. An automaton treats its own blueprint (spec, rules, policy, model calls, interface) as data it can read, rewrite, verify and copy into new automatons. Temper admits a changed blueprint only after it passes the same checks as the original. An automaton can be replaced under a running node, and the promises about that are the `S-EVOLVE` entries in [SPEC.md](SPEC.md). Temper has no barrier yet that confirms every node has taken a change.

People decide how much autonomy an automaton gets, and they set it per move at one of four levels: suggest, act with approval, act and report, or act within bounds. This is Andy Grove's task-relevant maturity applied to agents. The policy on each move enforces the level, and a person confirms any change to it.

Work also moves between the modes as the application is used. A new or uncertain case escalates from System 0 to System 1 to System 2. Recurring work moves down. Distillation turns System 2 work into a System 1 model once there are enough examples, and crystallization turns System 1 decisions into System 0 rules that can be verified. Observability traces and production feedback show what should move.

Temper today runs the verified System 0 layer, calls System 1 and System 2 through explicit module calls, enforces autonomy per move through policy, and checks every blueprint change at admission. It does not yet distill or crystallize work from production traces automatically, or propose autonomy changes from past decisions.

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

[Sydney Air Traffic Control](https://a85m08yh6p79.unikon.app/) is a research application that runs on Temper through UniKon. It reads public ADS-B traffic around Sydney Kingsford Smith (`YSSY`) every 15 seconds, and four controller agents (`APP`, `TWR`, `DEP` and `FLOW`) coordinate the flights it sees. The app issues no instructions to real aircraft.

We built the same app on standard stacks first, with the same model, Claude Opus 5.5, on the same traffic and with no planted defects. Two builds got the same 10 explicit safety rules as the Temper build. The Next.js and Postgres build passed 20 of its 20 tests, and the Cloudflare Durable Objects build passed 28 of its 30 checks. Each build still broke a rule on real traffic:

- A build from an open-ended prompt checked separation against raw ADS-B and never against other controllers' active clearances. Two agents approved conflicting clearances for `VOZ524` and `QLK1992` 5 ms apart (1.52 nm, 568 ft).
- The Next.js build projected descending `QLK14D` (5,800 ft, -1,152 fpm) as level at 5,757 ft on a heading-only clearance, and approved the clearance and an `APP` to `TWR` handoff below the 3,000 ft floor.
- The Durable Objects build approved an `APP` to `TWR` handoff for `QLK224D` at 525 ft, because it read a stale clearance record instead of live radar.

Each failure is a missing part of an automaton. Policy gave the shared airspace no owner, the separation logic was tested but not proved, and the data came from a clearance record instead of the radar.

On Temper, one Quint spec composes the airspace automatons (`Sector`, `Clearance` and `Instruction`) with the controller agents' own loop automatons (`Agent`, `Session`, `Turn`, `ToolCall` and `Computer`). It names 10 Rust modules compiled to WebAssembly and proved with Verus: `sepcheck`, `feed`, `jev`, `dispatch` and `bearer`, plus five that run the agent loop. Each step names its mode:

- System 0: `feed` takes the 15-second sweeps. `sepcheck` checks 4D separation in fixed-point arithmetic (5 nm horizontal or 1,000 ft vertical, 21 steps over 300 seconds) and the 3,000 ft floor, against live traffic and every active clearance. The `Sector` automaton owns the crossing runways `34L` and `07/25`, the active clearances, handoffs and emergency priority.
- System 1: `jev` sorts each sweep into `quiet`, `watch` or `escalate`, so routine sweeps make no System 2 call.
- System 2: the four controller agents run as native agent loops inside Temper and act on the airspace through UniKon's MCP endpoint. They propose moves and can't approve their own clearances, and a refusal goes back into their next turn.

Only the separation check decides a clearance. Its answer has to cover all 21 steps, stay above the floor and be at most 90 seconds old. It also has to match the current version of the active clearances (`clr_version`), so a second clearance request 5 ms after the first has to run the check again:

```quint
pure def approves(t: Row, i: SepOut): bool =
  i.ok and i.approved and i.clr_version == t.clr_version and i.violations == 0 and i.steps == 21
    and i.min_alt_ft >= 3000 and i.age_s >= 0 and i.age_s <= 90
    and (t.phase != Emergency or (i.callsign == t.emergency_cs and i.priority >= 100))

pure def vector_decided_guard(t: Row, i: SepOut, c: Ctx): bool = require(by_module_answer(c), "Only System 0's check decides a clearance.")
```

Runways `34L` and `07/25` intersect, and a rule on `Sector` treats them as one slot:

```quint
val runway_is_one_slot: bool = rule(
  every(sector_record_rows, s => (s.runway == 0 or s.runway == 34 or s.runway == 7) and ((s.runway == 0) iff (s.holder == ""))),
  "The crossing runways 34L and 07/25 are one slot: free with no holder, or one runway with exactly one holder."
)
```

For version 10 of the app:

- Admission on the live node proved all 27 rules inductively in 24.5 s, with none left to runtime enforcement.
- Verus proved all 10 modules, and before deployment it refused a counter in `feed.rs` that could overflow.
- Stock Lean 4.34.0 checks 299 of 299 verification conditions of `sepcheck.rs` (593 theorems) and 16 of the 27 rules (157 obligations, 330 theorems), with 0 `sorry` and only the standard axioms. The other 11 rules use map quantifiers or mutual induction that the Lean export can't express yet, and admission proves them with cvc5 and Temper's Lean-verified proof checker.
- The simulator passed 8 of 8 seeds, with 742 commits, 126 WASM calls and 3,785 injected faults of 30 kinds, and found 0 violations.
- On live traffic, System 0 refused a clearance for descending `QLK426D` (lowest predicted altitude 963 ft), a clearance for `CCA173` that conflicted with an active clearance for `CSN325` (4.57 nm, 635 ft), and a flight onto runway `07` while another flight held `34L`.

The proofs cover the spec under its assumptions. The accuracy of the ADS-B transponders, the agents' judgment, human oversight, the React interface and the trusted base in [docs/TRUSTED-BASE.md](docs/TRUSTED-BASE.md) are outside them. Formal checks also prove only the rules people write down. Given the open-ended prompt, a Temper build also missed active-clearance separation, because the prompt never asked for it.

---

## What gets verified

Who verifies the agents? Temper's answer is to specify and verify the application they work in, and let people decide how much autonomy it gets. Each part of the joint system gets the evidence that fits it:

| Part | What must hold | Evidence |
| --- | --- | --- |
| System 1 and System 2 models and agents | Decision quality | Scenario evaluation, accuracy and calibration |
| Automatons | Permitted moves and declared rules | Proofs at admission, model checks and simulation |
| Rust modules | What each module returns | Verus contracts |
| Temper runtime and toolchain | Faithful execution | Kernel models, Lean proofs and a written trusted base |
| Inputs and people | Data and oversight | Data validation and evaluation of the joint system |

An automaton has to pass four layers before a node serves it.

- Parser: Temper's own, accepting only the Quint subset and refusing anything outside it.
- Proofs: admission turns each rule into SMT obligations, cvc5 (with Z3 as a second opinion) discharges them, and Temper's own small Rust proof checker (whose rules are proved sound in Lean 4) accepts or rejects every proof certificate. Obligations can also be exported for direct verification in stock Lean 4. Temper does not take a solver's "unsat" on trust.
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
| A backend-as-a-service | A BaaS gives you CRUD from a data schema and leaves the rules of the system implicit. Temper compiles an automaton from explicit legal moves, invariants and policy, and verifies it before it runs. |
| A workflow builder | There is no flow editor. You declare capabilities as verified automatons that any person, model or agent can call. |

---

## Status

Temper is under active development and the API is not frozen. It runs live multi-actor cognitive applications (Quint specs, Verus-proved WASM modules, Cedar policies and Lean-verified proofs). [SPEC.md](SPEC.md) lists the kernel promises, and [docs/WHAT-IS-BUILT.md](docs/WHAT-IS-BUILT.md) is an earlier snapshot. Run the checks for the current status on your checkout.

## How it is built

Agents write most of the code, under the rules any contributor follows. A change is merged when the checks, the models and the simulator pass against SPEC.md, and a new simulation scenario must be seen failing on its assertion before the code that fixes it exists. [AGENTS.md](AGENTS.md) has the rules.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

Copyright (c) 2026 [Sesh Nalla](https://github.com/nerdsane) / [Rita Agafonova](https://github.com/rita-aga)
