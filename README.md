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

<p align="center">
  <a href="https://a8zuxxawxqj9.unikon.app/">
    <img src="assets/neurips-2026-keynote.png" alt="Agents as socio-technical systems, Sesh Nalla's NeurIPS 2026 keynote on UniKon" width="760">
  </a>
  <br>
  <sub>
    <a href="https://a8zuxxawxqj9.unikon.app/"><strong>NeurIPS 2026 keynote: Agents as socio-technical systems</strong></a>
    (interactive deck and speaker notes on <a href="https://unikon.dev">UniKon</a>, built on Temper)
    &middot;
    Built on Temper example: <a href="https://a85m08yh6p79.unikon.app/"><strong>Sydney Air Traffic Control</strong></a>
  </sub>
</p>

## Why Temper

Treating agents like employees you manage runs into the substitution myth: dropping automation in to replace workers doesn't remove human work, it shifts it into coordination and oversight, and human attention runs out under load. Most agent infrastructure also stops at recovery. Durable actors and workflows save a model's output and pick up after a crash, but they don't tell you whether a decision was valid or whether it is still valid when the application acts on it.

Temper treats agents as cognitive machines (automatons) that you program for configurable agency. People and automatons work as one joint system, with the control loop engineered for common ground, observability, directability, and runtime-enforced autonomy with bounds. People direct, set bounds and stay accountable for the problem and how it evolves, while automatons run the loop and escalate to people when a decision needs judgment or approval.

Each automaton is a communicating state machine small enough to read. It declares the records it maintains, the state transitions it allows (called `moves` in Temper), who may request each transition (suggest, act with approval, act and report, or act within bounds), and the logic that runs on each transition across three speeds:

| | What runs | Speed | Job |
| --- | --- | --- | --- |
| System 0 | Quint state machines (lowered to Temper's IR), Verus-proved Rust WASM modules, Cedar policy, durable log | Microseconds | Enforces hard rules for authority, separation, money and uniqueness. |
| System 1 | Small one-pass models (classifiers, predictors, forecasters like Jev or Toto) | Milliseconds | Fast judgment for recurring ambiguous calls like triage. Can only pick enabled, policy-allowed transitions. |
| System 2 | Frontier reasoning models and coding agents under policy | Seconds to hours | Unfamiliar situations, multi-turn work, and writing or updating automaton specs. |

Automatons compose through typed, durable, policy-checked transitions and call outside services only through policy-checked egress. A plain Temper app is a System 0 automaton with no model calls, while an agent loop runs System 2 inside System 0 rules for its identity, grants and sandbox lease. Because an automaton's spec, policy and modules are data, an agent can propose a new version while the app runs, and Temper admits it only after it passes the same verification checks.

Today Temper runs the verified System 0 layer, calls System 1 and System 2 explicitly through modules, enforces per-transition policy, and checks spec changes at admission. Moving recurring work from System 2 down to System 1 (distillation) or System 0 (crystallization) automatically from production traces is not built yet.

[UniKon](https://unikon.dev) is built on top of Temper, adding multi-tenant hosting, sign-in and sharing, live React interfaces, vault-injected egress credentials, and an MCP endpoint for building and updating automatons live. For a live example built on Temper through UniKon, see [Sydney Air Traffic Control](https://a85m08yh6p79.unikon.app/) ([details below](#example-sydney-air-traffic-control)).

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
cargo build --workspace --locked
cargo run -q --locked -p temper-v2 -- check --only 49-ir-vocabulary
```

Full verification needs cvc5, Z3, Verus, Lean 4.34, Quint 0.33, nightly Rust, and Docker (see `tools/setup/setup.sh` on x86-64 Linux and [docs/SETUP.md](docs/SETUP.md)).

Run the deterministic simulator on a 3 to 5 node cluster with injected faults:

```bash
cargo run -q --locked -p temper-v2 -- dst a_storm_holds_every_invariant --seeds 16
cargo run -q --locked -p temper-v2 -- dst all --seeds 3 --twice-first 1
```

To run an automaton on a node end to end, follow `tools/first-run/run.sh` and [docs/FIRST-RUN.md](docs/FIRST-RUN.md).

---

## What an automaton looks like

An automaton is one [Quint](https://quint-lang.org) file plus any Rust modules it calls. It defines four parts:

- Behavior: states, allowed state transitions (declared as `moves` in Quint), guards, and invariants.
- Data: record and input types, which become the typed API.
- Authorization: Cedar policy for who may request each transition.
- Application logic: Verus-proved Rust modules compiled to WebAssembly (pure code or external/model calls).

Here is the start of `docs/first-run/spec.qnt`, a System 0 note automaton with no model calls:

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

`amend` and `close` start only from `Open`, so a node refuses both on a closed note. When an automaton declares invariants, admission proves them before serving the app and rejects the spec with the line and reason if a proof fails.

### Example: Sydney air traffic control

[Sydney Air Traffic Control](https://a85m08yh6p79.unikon.app/) is a live research application built on Temper through UniKon. It reads public ADS-B traffic around Sydney (`YSSY`) every 15 seconds and runs four controller agents (`APP`, `TWR`, `DEP` and `FLOW`) inside the app, sending no instructions to real aircraft.

One Quint spec composes the airspace automatons (`Sector`, `Clearance`, `Instruction`) with the controllers' own loop automatons (`Agent`, `Session`, `Turn`, `ToolCall`, `Computer`) and 10 Verus-proved Rust WASM modules. The deterministic System 0 modules (`feed` and `sepcheck`) ingest radar sweeps and check 4D separation (5 nm horizontal or 1,000 ft vertical over 21 steps / 300 seconds, plus a 3,000 ft floor) against live traffic and every active clearance. For System 1, `jev` triages each sweep into `quiet`, `watch` or `escalate` so routine traffic skips System 2. When a sweep escalates, System 2 wakes the controller agents over UniKon's MCP endpoint, where they can propose transitions (like a clearance or runway order) but can't approve their own clearances.

```quint
pure def approves(t: Row, i: SepOut): bool =
  i.ok and i.approved and i.clr_version == t.clr_version and i.violations == 0 and i.steps == 21
    and i.min_alt_ft >= 3000 and i.age_s >= 0 and i.age_s <= 90
    and (t.phase != Emergency or (i.callsign == t.emergency_cs and i.priority >= 100))

pure def vector_decided_guard(t: Row, i: SepOut, c: Ctx): bool =
  require(by_module_answer(c), "Only System 0's check decides a clearance.")

val runway_is_one_slot: bool = rule(
  every(sector_record_rows, s => (s.runway == 0 or s.runway == 34 or s.runway == 7) and ((s.runway == 0) iff (s.holder == ""))),
  "The crossing runways 34L and 07/25 are one slot: free with no holder, or one runway with exactly one holder."
)
```

On version 10 of the app, admission proved all 27 Quint rules inductively in 24.5 s (0 runtime-enforced), Verus proved all 10 WASM modules (and caught an overflowing counter in `feed.rs` before deploy), stock Lean 4.34.0 checked 299 of 299 `sepcheck.rs` verification conditions and 16 of the 27 Quint rules with 0 `sorry` and standard axioms only, and the simulator passed 8 of 8 seeds across 3,785 injected faults with 0 violations. On live traffic, System 0 refused a descending clearance below 3,000 ft (`QLK426D`, min 963 ft), an active-clearance conflict (`CCA173` vs `CSN325`, 4.57 nm / 635 ft), and a crossing-runway clearance onto `07` while `34L` was occupied.

The proofs only cover what is specified (ADS-B accuracy, agent judgment, human oversight, the React UI and [docs/TRUSTED-BASE.md](docs/TRUSTED-BASE.md) are outside them). In a blind test where the coding agent was asked to pick its own safety rules, it chose easy ones and missed active-clearance separation, and the verifier accepted them. People still have to decide which rules the domain requires.

---

## How verification works

Before a node serves an automaton, admission runs four checks:

- Parser: accepts only Temper's Quint subset and lowers it to a content-hashed transition table run by one pure interpreter (`temper-step`) in the prover, simulator and production binary.
- Proofs: turns each declared rule into SMT obligations, discharges them with cvc5 (and Z3), and checks every proof certificate with Temper's small Rust checker (whose rules are proved sound in Lean 4). Obligations can also be exported to stock Lean 4.
- Rust modules: Verus checks each module against its contracts before compiling to WebAssembly.
- Deterministic simulation: `crates/temper-sim` runs 3 to 5 production nodes in one process under a seeded scheduler that injects network, disk, crash and clock faults. Same seed gives the same trace.

Decision logic is a pure step, `(state, input) -> (state, effects)`, with thin I/O shells around it so the simulator exercises the same code that ships. For crate layout, kernel proofs and assumptions, see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/MODELS.md](docs/MODELS.md) and [docs/TRUSTED-BASE.md](docs/TRUSTED-BASE.md).

---

## Status

Temper is under active development and the API is not frozen. It runs live multi-actor cognitive applications, and [docs/WHAT-IS-BUILT.md](docs/WHAT-IS-BUILT.md) is an earlier point-in-time snapshot.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

Copyright (c) 2026 [Sesh Nalla](https://github.com/nerdsane) / [Rita Agafonova](https://github.com/rita-aga)
