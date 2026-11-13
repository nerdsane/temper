# What is built

What Temper v2 does today, and the evidence behind each claim, for the Temper v1 team. As of main `12d937200`, 13 November 2026.

**Reading the evidence.**
- A check named with no other mark passed in the background checks at main; "red" marks one that failed. Most passes ran at `6d354b0b5`, the landing before, and were kept since nothing they read changed. A pass from an earlier day gives its commit.
- **heavy** is the slow checks' machine. Its newest run is at `28ad08a22`, a commit of 12 November, from before the older scenarios were retired.
- docs/DST-CLAIMS.md says, promise by promise, what the simulator's suite holds.
- **UniKon** counts ran on the laptop that holds UniKon's apps.
- **Read, not run**: found by reading code. **Not shown**: nothing ran.

## 1. Apps: Quint to IR to transition table

An app is one Quint file, plus any Rust modules it names. v2's own parser reads it, and the skin lowers it to the IR, which holds the transition table: each action's source statuses, guard, effects and follow-ons. One step function runs that table for the runtime, simulator, explorer and prover.

| Capability | State | Evidence |
|---|---|---|
| The parser matches the pinned Quint | Works | `49-quint-parser` (ran `8229a8cb4`, 12 November). On the UniKon ports at main, it gives Quint's answer on 480 files and 15,207 other inputs |
| The skin lowers the subset and refuses the rest, naming line and reason | In part | `49-quint-skin` on the sample apps (heavy). On the UniKon ports' 645 files at main, v2 refuses 129 files and 1,573 definitions that Quint accepts. It also accepts one file that Quint refuses with a type error, an app counted as answering in section 11 |
| The IR: closed kinds, a canonical encoding, a content hash | Works | `49-ir-vocabulary`. `47-ir-encoding-proof` (ran `cd80dd9cb`, 12 November) proves in Verus that decoding inverts encoding |
| The step agrees with Quint's simulator, and with Lean's model of the step | Works on the samples | `49-quint-walks-the-step` (heavy), `49-lean-meaning` |

## 2. Admission

`temper-admission` is a program of its own. For each rule, the explorer searches first, then cvc5 proves it and the small checker must accept the proof. Then come vacuity (every move can happen), fixed seeds under faults, and, for a new version, a check that no stored record is stranded. A rule is **proven** only on an accepted proof, for any number of records; **runtime-enforced** only if it is a safety rule inside one actor, which every move then checks; otherwise **refused**: shown false, liveness unproven, or across actors with nothing covering it.

| Capability | State | Evidence |
|---|---|---|
| The three outcomes, judged by the checker and not the solver | Works | `43-small-checker`: a Verus proof of `verdict_of`, cvc5 proofs, and a mutation corpus the checker must refuse. UniKon (`604b1e7db`): one app's 5 rules proven, a per-record liveness rule among them |
| Vacuity and seeds | Works for apps without modules | `85-vacuity-and-seeds`. Apps with modules get "seed checks not run" in their verdict. The fix is reviewed but not on main |
| New versions | In part | `44-serve-evolves`: a version that would strand a record is refused, naming the fix, and one proposed over a version not yet served is refused. `49-evolution-check` covers a fixed family of changes and proves nothing for every version: a new rule false for an old state, and a state that can never move, are refused or named as not checked. Read, not run: a record takes one converter, not each later version's in turn |
| Bounded | — | The explorer's search, to the bounds it names, and 8 seeds |
| Trusted | — | docs/TRUSTED-BASE.md: every kernel crate outside the core, Verus with its bundled Z3, rustc, Lean, Cedar, wasmtime and temperd. Rule proofs trust no solver: the small checker judges cvc5's proofs, and Z3 can only refuse. Module and core proofs rest on Verus's Z3 |
| Known gaps | — | Verus proves a module's `cfg!` branch for the host, while a node runs the wasm32 one, so a proved module can answer what its contract forbids. A probe on a workspace showed it on 13 November; the fix, which refuses `cfg` in module source, is on `work/module-cfg`, not on main. None of the 29 source files of UniKon's 12 module apps uses `cfg` (a search). Read, not run: `line!()`, `file!()` and `module_path!()` may differ the same way, and an app with no rules skips the search over its sends |

## 3. WASM modules and Verus

A module is Rust code a move calls. Admission proves it with Verus against a specification generated from its contract, builds it with the pinned rustc and module compiler, and names the artefact's hash in the verdict. The lock doesn't yet pin Verus's macro library, the toolchain's lib directory or vstd.

| Capability | State | Evidence |
|---|---|---|
| Proved or refused, built, loaded by hash, and run over HTTP | Works, but for section 2's `cfg!` gap | `49-module-proofs`, `49-module-build`, `49-module-compile-pinned`, `49-module-load`, `44-serve-wasm` |
| A fresh instance for each call, holding only its declared inputs | Works | `49-module-host`, `-inputs` and `-imports` (ran `8229a8cb4`, 12 November) |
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
| Commits, with reads intact after `kill -9` | In part | `44-serve-runs`, `49-log-chain` (ran `8229a8cb4`). Red (heavy): `49-log-checked-at-its-position`, which holds that each move is checked at the log position it fills |
| Timers | In part | `44-serve-messages`: a timer fires with nothing asking, across `kill -9`. Red (heavy): `49-a-fire-applies-once`, `49-one-timer-kind` |
| Messages within an app | In part | `44-serve-messages`. Red (heavy): `49-messages-between-actors` |
| Messages between apps | Not built | Nothing delivers them (docs/NOT-WIRED.md) |
| Claims on unique values | In part | On main, but not shown on a node or in the suite: the suite's claims judges are on a branch (docs/DST-CLAIMS.md, S-COMMIT-04) |
| Outside calls, made after the commit and only to declared destinations | In part | `44-serve-outside` (a refusal), `44-declared-destinations`. A service's reply on a node: not shown. A fix for a queued call that ends unsent is reviewed, not on main |
| Keys sent only where their destination declares | Works | `44-key-places`. UniKon (`3530d8075`): no key value appeared in any log, answer, journal or store |
| The vault: sealed, versioned keys over HTTP | Works | `44-vault-runs`, `44-serve-calls-https` |

## 6. Several nodes, and faults

| Capability | State | Evidence |
|---|---|---|
| Two nodes on one bucket, both restarted | Works without faults | `44-serve-two-nodes` |
| temperd's host facts: one handler at a time, all-or-nothing writes, restores, takeover | Not shown | The conformance kit was retired, since it ran a stand-in actor (docs/DST-CLAIMS.md, S-LOG-06) |
| The barrier: a change counts once every node has it | Not built | Until then, nodes act on grants heard up to 10 s before (`temper-host`; read, not run). The same window for the tenant's log is reviewed, not on main |
| The whole system under faults | Not shown | The storm fails all 15 seeds at main. 12 install nothing under faults. One known cause is DST finding 202: every request first asks the cluster's and its tenant's logs, so one faulted holder fails every request in flight. Step 1 of its fix is on main. In the other 3 seeds, the final audit had no receipt to judge, so its floor of one fails. On seeds that passed at earlier commits, few moves committed, and several invariants had nothing to judge |

## 7. Tenants and sign-in

The platform makes tenants, and each binds the issuers it accepts. A caller signs in with an ES256 token from a bound issuer; v2 verifies it and issues none (`43-no-issuer`). Policy is Cedar.

| Capability | State | Evidence |
|---|---|---|
| A token acts only in its issuer's tenant | In part | `44-serve-runs`. In the suite: not covered yet (docs/DST-CLAIMS.md, S-AUTH-02) |
| Roles given and taken through the grants routes, decided by Cedar | Works | `44-serve-runs` (also after a restart), `49-no-raising` |
| All state keyed by tenant and app | In part | `48-scope` is red at main, with one finding, in `temper-io`'s listener |

## 8. API and CLI

| Capability | State | Evidence |
|---|---|---|
| Moves at `<Set>('<id>')/App.<Action>`, reads by key, platform routes, typed refusals | Works | `44-serve-runs`, `44-serve-status-tenant`, docs/FIRST-RUN.md |
| OData `$filter`, `$orderby`, `$top`, `$expand` | In part | Coded. Not shown: the two scenarios that used them, red on all 19 seeds run at main, were retired |
| `temper-v2`, the repo's tool | In part | The background checks run `check` and `dst`. `70-plants`, which runs `plant`, is red |
| A CLI for users and authors; inbound TLS | Not built | Callers use plain HTTP (`44-listener`) |

## 9. The deterministic simulator

`temper-sim` runs v2's production code on temperd's engine, with a simulated bucket, disk, network and clock, under one seed. Its suite's storm draws 3–5 nodes, 6 apps and 26 fault kinds (all but disk corruption), and judges 24 invariants after every step.

| Capability | State | Evidence |
|---|---|---|
| Runs production code | Works, with differences | `47-sim-runs-production`. Read, not run: the simulator lists the bucket on every request, where a node remembers; draws nonces and the vault's values from the seed; and asks for grants before every door ask, where a node asks once per request. No suite file runs the listener or HTTP parsing |
| One seed gives one trace | In part | `60-dst` ran each first seed and red seed twice, and no trace differed. Red (heavy): `47-determinism`, the linter that keeps outside values out |
| The storm's invariants | Not shown | Section 6 |
| The older scenarios | Retired | At main, 325 of the 450 had a red seed. docs/DST-CLAIMS.md replaces them |
| The promises it holds | In part | docs/DST-CLAIMS.md (read, not run): of 71, 1 covered, 4 partly, 66 not yet, 35 of those judged only by the retired scenarios |
| Finding bugs in v2's code and the pinned runtime | Works | docs/DST-FINDINGS.md, part 1 |

## 10. Models and proofs

| Capability | State | Evidence |
|---|---|---|
| Stateright models, searched in full at fixed sizes | Works | `73`, `75`, `76` (ran `28dd061cb`, 12 November), `79`. Read, not run: some pinned sizes miss what a model claims, and some checks run model copies with known holes |
| A Verus proof of the protocol's safety core, for any size | In part | `74`, `77`, `78` (ran `46ecfd584`, 9 November), over a hand-written model of the protocol, not the Rust. It leaves out the barrier, message order (M-2) and liveness |
| Verus in the core crates | In part | `49-core-proofs` (heavy): 2,551 verified, 0 errors, but the check fails on a missing row in docs/TRUSTED-BASE.md. By a scan of the source, about 36 of about 1,100 kernel functions are in Verus, and the commit path isn't proved. No planted bug has yet been shown to make a core proof fail |
| Lean | In part | `49-lean-checker`, and `49-lean-explorer` (ran `29edc7402`, 12 November): the checker's rules and the explorer's safety search. `49-lean-translation` (heavy, ran `23179cd67`, 9 November): a small IR of 4 rule forms, not yet tied to the Rust question builder |
| The program checked against the protocol | In part | `72-trace-check-against-the-model`, on the simulator's host steps only. Its other half replays two hand-written logs, since no QA run writes one yet. Red (`028beb1fd`): `71-trace-check-canaries` |
| Liveness over whole runs | Not built | Read, not run: liveness is checked only where nothing is left to do. An app's liveness proof assumes the kernel's own: a due timer fires, a queued follow-on ends, an outside call ends. No check holds those over runs |

## 11. UniKon

| Capability | State | Evidence |
|---|---|---|
| Apps admitted, deployed and answering | 38 of 44 | A full run at `3530d8075` (12 November): 37 answered, 819 of 857 moves passed, all read the same after `kill -9`. One more answered alone at `604b1e7db`. No full count since |
| Apps with modules | 12 of the 38 | Passed by the stand-in reviewer, with seed checks not run (section 2). With module seeds, reviewed but not on main, 11 of the 12 pass, and the 12th waits on up to 8 more seeds |
| The other 6 | Not yet | 4 use patterns v2 leaves out on purpose (text-named records, two roles in one statement, v1 id forms, two types messaging each other), to be ported the v2 way. 1 needs a child's move to read its group, which is v2's to fix. 1 fails the seed check, fixed on a branch |

## 12. Not built yet

| What | Evidence |
|---|---|
| A tool for authors to write a spec's generated part | `temper-bundle` is not on main (docs/NOT-WIRED.md) |
| A release | `84-release-integrity`, which holds that what ships is what was built and tested, is red (heavy, `e2cd69c67`) |
| A latency ratchet for the 50 ms p99 target; a parity tool against v1 | No check runs either |
| Checks red | At main: `48-scope` (state keyed by scope), `49-kernel-generic` (the kernel keys on no app's names), `49-no-waits-in-a-step` (a step waits on nothing), `60-dst` (the simulator). Heavy: `45-app-input` (no input crashes kernel code), `47-determinism`, `49-a-fire-applies-once`, `49-bundle-hash`, `49-core-proofs`, `49-log-checked-at-its-position`, `49-messages-between-actors`, `49-one-owner` (one owner per kernel concern), `49-one-timer-kind`. At `028beb1fd`: `61-no-unrun-code` (every kernel function runs in a check), `70-plants`, `71-trace-check-canaries`, and the continuous seeds |

## How it fits with Temper v1

v2 is an experiment toward the guarantees v1 sets out, with v1's concepts: an actor per entity, transition tables, Cedar, an OData subset. It runs on temperd: upstream main, vendored in `vendor/temperd` with the patches its `VENDORED.md` lists. It was written to replace `nerdsane/temper`, the public line UniKon runs on, not `upstream/temper`. Its choices, offered for discussion:
- one Quint file per app;
- a rule across records is covered at install, by an entity group, a claim or a proof, or the app is refused;
- admission refuses rather than warns, with no switch to turn that off;
- one step function serves the runtime, the simulator, the explorer and the prover;
- long work is held in workflow records, with no replay.
