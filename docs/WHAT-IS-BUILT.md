# What is built

What Temper v2 does today, and the run behind each claim, for the Temper v1 team. As of main `12d937200`, 13 November 2026.

**Reading the evidence.**
- A check named in a row passed in the background checks at main. Most passes ran at `6d354b0b5`, the landing before, and were kept since nothing they read changed. Runs before 13 November give their commit.
- **heavy**: the slow checks' machine, whose newest run is at `28ad08a22`, a commit of 12 November.
- A *scenario* is a simulator run of `checks/60-dst` at main: seeds 0–2, and any seeds its `RED.md` names.
- **UniKon** counts ran on the laptop that holds UniKon's apps.
- **Read, not run**: found by reading code. **Not shown**: no run behind it.

## 1. Apps: Quint to IR to transition table

An app is one Quint file, plus any Rust modules it names. v2's own parser reads it, and the skin lowers it to the IR, which holds the transition table: each action's source statuses, guard, effects and follow-ons. One step function runs that table for the runtime, simulator, explorer and prover.

| Capability | State | Evidence |
|---|---|---|
| The parser matches the pinned Quint | Works | `49-quint-parser` (ran `26b4faece`). On the UniKon ports at main, it gives Quint's answer on 480 files and 15,207 other inputs |
| The skin lowers the subset and refuses the rest, naming line and reason | In part | `49-quint-skin` on the sample apps (heavy). On the UniKon ports' 645 files at main, v2 refuses 129 files and 1,573 definitions that Quint accepts |
| The IR: closed kinds, a canonical encoding, a content hash | Works | `49-ir-vocabulary`. `47-ir-encoding-proof` (ran `26b4faece`) proves in Verus that decoding inverts encoding |
| The step agrees with Quint's simulator, and with Lean's model of the step | Works on the samples | `49-quint-walks-the-step` (heavy), `49-lean-meaning` |

## 2. Admission

`temper-admission` is a program of its own. For each rule, the explorer searches first, then cvc5 proves it and the small checker must accept the proof. Then come vacuity (every move can happen), fixed seeds under faults, and, for a new version, a check that no stored record is stranded. A rule is **proven** only on an accepted proof, for any number of records; **runtime-enforced** only if it is a safety rule inside one actor, which every move then checks; otherwise **refused**: shown false, liveness unproven, or across actors with nothing covering it.

| Capability | State | Evidence |
|---|---|---|
| The three outcomes, judged by the checker and not the solver | Works | `43-small-checker`: a Verus proof of `verdict_of`, cvc5 proofs, and a mutation corpus the checker must refuse. UniKon (`604b1e7db`): one app's 5 rules proven, a per-record liveness rule among them |
| Vacuity and seeds | Works for apps without modules | `85-vacuity-and-seeds`. Apps with modules get "seed checks not run" in their verdict. The fix is reviewed but not on main |
| New versions | Works | `49-evolution-check`. `44-serve-evolves`: a version that would strand a record is refused, naming the fix |
| Bounded and trusted | — | Bounded: the search, to the bounds it names, and 8 seeds. Trusted: docs/TRUSTED-BASE.md (Verus, rustc, Lean, Cedar, wasmtime, temperd). The solvers are not trusted |
| Known gaps | — | A module's `cfg!` branch: Verus proves the host's branch, while a node runs the wasm32 one, so a proved module can answer what its contract forbids. Shown by a probe on a workspace on 13 November; the fix, which refuses `cfg` in module source, is on `work/module-cfg`, not on main. Read, not run: an app with no rules skips the search over its sends |

## 3. WASM modules and Verus

A module is Rust code a move calls. Admission proves it with Verus against a specification generated from its contract, builds it with pinned tools, and names the artefact's hash in the verdict.

| Capability | State | Evidence |
|---|---|---|
| Proved or refused, built, loaded by hash, and run over HTTP | Works | `49-module-proofs`, `49-module-build`, `49-module-compile-pinned`, `49-module-load`, `44-serve-wasm` |
| A fresh instance for each call, holding only its declared inputs | Works | `49-module-host`, `-inputs` and `-imports` (ran `0bafc587f`, 12 November) |
| A trap takes the failure path, and a call survives `kill -9` | Works | `44-serve-modules`, under a verdict the check writes itself |
| Review of the source by a person | Not built | A stand-in reviewer passes modules, and each verdict says so |

## 4. Installing from git

`temper-source` resolves a ref to a commit's bundle bytes and claims their hash, which the bundle route works out again.

| Capability | State | Evidence |
|---|---|---|
| From a local git directory | Works | `44-serve-app-source`: bytes claiming another commit's hash are refused as `claimed_hash_differs` |
| From a remote host | Not built | Not shown |

## 5. The kernel on temperd

Each record is a temperd actor. A move is one append to its hash-chained log, holding the move's writes, timers, messages and outside calls. `temper-serve` is a node: one process, a bucket, a local disk.

| Capability | State | Evidence |
|---|---|---|
| Commits, with reads intact after `kill -9` | Works | `44-serve-runs`, `49-log-chain` (ran `0bafc587f`) |
| Timers | In part | `44-serve-messages`: a timer fires with nothing asking, across `kill -9`. Red (heavy): `49-a-fire-applies-once`, `49-one-timer-kind` |
| Messages within an app | In part | `44-serve-messages`; scenario `a_quint_message_reaches_another_actor`. Red (heavy): `49-messages-between-actors` |
| Messages between apps | Not built | Nothing delivers them (docs/NOT-WIRED.md) |
| Claims on unique values | In part | 1 of the 11 scenarios in `scenarios/kernel/unique-key-claims` passes. On a node: not shown |
| Outside calls, made after the commit and only to declared destinations | In part | `44-serve-outside` (a refusal), `44-declared-destinations`. A service's reply on a node: not shown. A fix for a queued call that ends unsent is reviewed, not on main |
| Keys sent only where their destination declares | Works | `44-key-places`. UniKon (`3530d8075`): no key value appeared in any log, answer, journal or store |
| The vault: sealed, versioned keys over HTTP | Works | `44-vault-runs`, `44-serve-calls-https` |

## 6. Several nodes, and faults

| Capability | State | Evidence |
|---|---|---|
| Two nodes on one bucket, both restarted | Works without faults | `44-serve-two-nodes` |
| temperd's host facts: one handler at a time, all-or-nothing writes, restores, takeover | In part | 33 of the 41 scenarios in `scenarios/host/host-conformance-kit` pass |
| The barrier: a change counts once every node has it | Not built | Until then, nodes act on grants heard up to 10 s before (`temper-host`; read, not run) |
| The whole system under faults | Not shown | The storm fails all 15 seeds at main. 12 install nothing under faults. In the other 3, the final audit finds no receipt in the bucket |

## 7. Tenants and sign-in

The platform makes tenants, and each binds the issuers it accepts. A caller signs in with an ES256 token from a bound issuer; v2 verifies it and issues none (`43-no-issuer`). Policy is Cedar.

| Capability | State | Evidence |
|---|---|---|
| A token acts only in its issuer's tenant | In part | `44-serve-runs`. Scenario `a_token_acts_in_its_issuers_tenant_alone` is red on 13 of the 18 seeds run |
| Roles given and taken through the grants routes, decided by Cedar | Works | `44-serve-runs` (also after a restart), `49-no-raising` |
| All state keyed by tenant and app | In part | `48-scope` is red at main, with one finding |

## 8. API and CLI

| Capability | State | Evidence |
|---|---|---|
| Moves at `<Set>('<id>')/App.<Action>`, reads by key, platform routes, typed refusals | Works | `44-serve-runs`, `44-serve-status-tenant`, docs/FIRST-RUN.md |
| OData `$filter`, `$orderby`, `$top`, `$expand` | In part | Coded, but both scenarios that use them have red seeds |
| `temper-v2`, the repo's tool | In part | The background checks run `check` and `dst`. `70-plants`, which runs `plant`, is red |
| A CLI for users and authors; inbound TLS | Not built | Callers use plain HTTP (`44-listener`) |

## 9. The deterministic simulator

`temper-sim` runs v2's production code on temperd's engine, with a simulated bucket, disk, network and clock, under one seed. Its suite's storm draws 3–5 nodes, 6 apps and 26 fault kinds, and judges 24 invariants after every step.

| Capability | State | Evidence |
|---|---|---|
| Runs production code | Works | `47-sim-runs-production`. Read, not run: its bucket listing and nonces differ from `temper-serve`'s |
| One seed gives one trace | Works | Scenario `seed_replays_to_an_identical_trace`. Red (heavy): `47-determinism` |
| The storm's invariants | Not shown | No seed passes at main (section 6) |
| The older scenarios | Being replaced | 332 of 459 have a red seed. docs/DST-CLAIMS.md lists the claims that replace them |
| The promises it holds | In part | Read, not run: of 71, 1 covered, 4 in part, 66 not yet |
| Finding bugs in v2's code and the pinned runtime | Works | docs/DST-FINDINGS.md, part 1 |

## 10. Models and proofs

| Capability | State | Evidence |
|---|---|---|
| Stateright models, searched in full at fixed sizes | Works | `73`, `75`, `76` (ran `28dd061cb`, 12 November), `79` |
| A Verus proof of the protocol, for any size | Works, over a hand-written model of the protocol, not the Rust | `74`, `77`, `78` (ran `46ecfd584`, 9 November) |
| Verus in the core crates | In part | `49-core-proofs` (heavy): 2,551 verified, 0 errors, but the check fails on a missing row in docs/TRUSTED-BASE.md. By a scan of the source, about 36 of about 1,100 kernel functions are in Verus, and the commit path isn't proved |
| Lean: the checker's rules, the explorer's search, the translation | Works | `49-lean-checker`, `49-lean-explorer` (ran `29edc7402`, 12 November), `49-lean-translation` (heavy, ran `23179cd67`, 9 November) |
| The program checked against the protocol | In part | `72-trace-check-against-the-model`, on host steps only |
| Liveness over whole runs | Not built | Read, not run: liveness is checked only where nothing is left to do |

## 11. UniKon

| Capability | State | Evidence |
|---|---|---|
| Apps admitted, deployed and answering | 38 of 44 | A full run at `3530d8075` (12 November): 37 answered, 819 of 857 moves passed, all read the same after `kill -9`. One more answered alone at `604b1e7db`. No full count since |
| Apps with modules | 12 of the 38 | Passed by the stand-in reviewer |
| The other 6 | Not yet | 4 use patterns v2 leaves out, to be ported the v2 way; 1 uses text ids; 1 fails the seed check, fixed on a branch |

## 12. Not built yet

| What | Evidence |
|---|---|
| A tool for authors to write a spec's generated part | `temper-bundle` is not on main (docs/NOT-WIRED.md) |
| A release | `84-release-integrity` is red (heavy, `e2cd69c67`) |
| A latency ratchet for the 50 ms p99 target; a parity tool against v1 | No check runs either |
| Checks red | At main: `48-scope`, `49-kernel-generic`, `49-no-waits-in-a-step`, `60-dst`. On the continuous machine (`028beb1fd`): `61-no-unrun-code`, `70-plants`. Heavy: `45-app-input`, `47-determinism`, `49-a-fire-applies-once`, `49-bundle-hash`, `49-core-proofs`, `49-log-checked-at-its-position`, `49-messages-between-actors`, `49-one-owner`, `49-one-timer-kind`, `71-trace-check-canaries` |

## How it fits with Temper v1

v2 is an experiment toward the guarantees v1 sets out, with v1's concepts: an actor per entity, transition tables, Cedar, an OData subset. It runs on temperd, vendored from upstream main. It was written to replace `nerdsane/temper`, the public line UniKon runs on, not `upstream/temper`. Its differences, offered for discussion:
- one Quint file per app;
- a rule across records is covered at install, by an entity group, a claim or a proof, or the app is refused;
- admission has no warn-only mode;
- one step function serves the runtime, the simulator, the explorer and the prover;
- long work is held in workflow records, with no replay.
