# What is built

What Temper v2 does today, and the evidence behind each claim, for the Temper v1 team. As of 13 November 2026.

The check answers cited are the background checks' run after main's landing at `2f229acfe`. That landing came after the older scenarios were retired at `96ad8e0bf`, which made `49-a-fire-applies-once`, `49-messages-between-actors`, `49-log-checked-at-its-position` and `72` run the storm, and took `71`'s 50 canaries.

**Reading the evidence.**
- **Works** means the named check passes on its test setup. Nothing here runs in service.
- An unmarked check passed at `2f229acfe`; "red" marks one that failed there. A pass kept from an earlier commit, because nothing the check reads had changed, gives that commit.
- **heavy** is the slow checks' machine. Its newest finished run is at `8f0cbdd87`, after the retirement and before module seeds landed.
- docs/DST-CLAIMS.md says, promise by promise, what the simulator's suite holds.
- **UniKon** counts ran on the laptop that holds UniKon's apps.
- **Read, not run**: found by reading code. **Not shown**: nothing ran.

## 1. Apps: Quint to IR to transition table

An app is one Quint file, plus any Rust modules it names. v2's own parser reads it, and the skin lowers it to the IR, which holds the transition table: each action's source statuses, guard, effects and follow-ons. One step function runs that table for the runtime, simulator, explorer and prover.

| Capability | State | Evidence |
|---|---|---|
| The parser matches the pinned Quint | Works | `49-quint-parser`. On the UniKon ports at `9dd4631e2`: Quint's answer on 480 files and 15,207 other inputs |
| The skin lowers the subset and refuses the rest, naming line and reason | In part | `49-quint-skin` on the samples (heavy). On the UniKon ports at `9dd4631e2`, of 641 files compared, v2 refuses 121 whole and 1,573 definitions Quint accepts. It accepts one file Quint refuses as a type error, an app counted as answering |
| The IR: closed kinds, a canonical encoding, a content hash | Works | `49-ir-vocabulary`. `47-ir-encoding-proof` proves in Verus that decoding inverts encoding |
| The step agrees with Quint's simulator, and with Lean's model of it | Works on the samples | `49-quint-walks-the-step` (heavy), `49-lean-meaning` |

## 2. Admission

`temper-admission` is a program of its own. For each rule, the explorer searches first, then cvc5 proves it and the small checker must accept the proof. Then come vacuity (every move can happen), fixed seeds under faults and, for a new version, a check that no stored record is stranded. A rule is **proven** only on an accepted proof, for any number of records; **runtime-enforced** only if it is a safety rule inside one actor, checked on every move; otherwise **refused**: shown false, liveness unproven, or across actors with nothing covering it.

| Capability | State | Evidence |
|---|---|---|
| The three outcomes, judged by the checker, not the solver | Works | `43-small-checker`: a Verus proof of `verdict_of`, cvc5 proofs, a mutation corpus the checker must refuse. UniKon (`604b1e7db`): one app's 5 rules proven, a per-record liveness rule among them |
| Vacuity and seeds | Works | `85-vacuity-and-seeds`, `85-suite-verdicts-are-admissions`. Since `2f229acfe`, an app with modules runs its seeds (8, or up to 16 for a set that missed a kind of fault) on the modules admission compiled, and is refused if no seed calls one or a fault kind it must reach is missed |
| Seeds past the set (decision 202) | In part | A set of 8 that passed but missed a kind of fault runs up to 8 more seeds, one at a time, each of which must pass and be the seed asked, and the verdict names them and every kind missed. `85-vacuity-and-seeds` holds lamp to exactly its 8, and refuses `rare-call.qnt` after seeds 1–16, naming the kind it never reached. A bundle admitted on seeds past the set is shown only on one app outside the repo, a UniKon port refused at 8 for no takeover and admitted at seed 10. Of 23 small shapes tried (one to eight record types, guarded or door-refused moves, outside calls at rates from always to 1 in 1,728), 18 reached every kind by seed 8, and 5 with rare outside calls reached no failed outside call in any of seeds 1–16. None missed a kind in seeds 1–8 and reached it by seed 16 |
| New versions | In part | `44-serve-evolves`: a version that would strand a record, or one proposed over a version not yet served, is refused. `49-evolution-check` covers a fixed family of changes, not every version: a new rule false for an old state, and a state that can never move, are named as not checked. Read, not run: a record takes one converter, not each later one in turn |
| Bounded | — | The explorer's search, to the bounds it names, and 8 seeds, or up to 16 for a set that missed a kind of fault |
| Trusted | — | docs/TRUSTED-BASE.md: the kernel crates outside the core, Verus and its bundled Z3, rustc, Lean, Cedar, wasmtime, temperd. Rule proofs trust no solver: the checker judges cvc5's proofs, and Z3 can only refuse. Module and core proofs rest on Verus's Z3 |
| Known gaps | — | An app that sends but has no rules gets no search over its sends, and its verdict names that step as not run (`85-suite-verdicts-are-admissions`, on the suite's relay app). An `Id` input of a child type is offered only root-shaped slot ids, so the search runs no move whose input names a stored child, and a child type's first move only on the slot ids, which name no parent, so the search makes no child by a request (docs/NOT-WIRED.md; S-IR-04, S-IR-05, S-IR-06) |

## 3. WASM modules and Verus

A module is Rust code a move calls. Admission proves it with Verus against a specification from its contract, builds it with the pinned rustc and module compiler, and names the artefact's hash in the verdict. Read, not run: the lock doesn't yet pin Verus's macro library, the toolchain's lib directory or vstd.

| Capability | State | Evidence |
|---|---|---|
| Proved or refused, built, loaded by hash, run over HTTP | Works | `49-module-proofs`, `49-module-build`, `49-module-compile-pinned`, `49-module-load`, `44-serve-wasm` |
| A module source that reads where it is built is refused | Works | `49-module-proofs`: `cfg!` and cfg attributes (Verus checks for the host, rustc builds wasm32), and `line!()`, `file!()`, `module_path!()` and `column!()`, also under another name. Both were found on 13 November (docs/DST-FINDINGS.md, 219 and 220). No UniKon module source uses any of them (a search of 29 files) |
| A fresh instance per call, holding only its declared inputs | Works | `49-module-host`, `49-module-inputs`, `49-module-imports` |
| A trap takes the failure path; a call survives `kill -9` | Works | `44-serve-modules`, under a verdict the check writes itself |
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
| Commits, with reads intact after `kill -9` | In part | `44-serve-runs`, `49-log-chain`. `49-log-checked-at-its-position` (each move checked at the position it fills) is red (heavy) with no answer: its proof verifies, but storm seeds failed other ways, so the check gives no answer. Seed 2 passed with nothing broken, and the record doesn't say how much it judged there |
| Timers | In part | `44-serve-messages`: a timer fires with nothing asking, across `kill -9`. Red (heavy): `49-a-fire-applies-once`, with no answer: its proof and model hold, but storm seeds failed other ways, so the check gives no answer; seed 2 passed with nothing broken, and the record doesn't say how much it judged there. And `49-one-timer-kind`, on its own finding: `commit.rs` "calls temper_kernel::Txn::set_timer: only a move's commit arms, cancels or replaces a timer" |
| Messages within an app | In part | `44-serve-messages`. `49-messages-between-actors` is red (heavy) with no answer: its proof and model hold, but storm seeds failed other ways, so the check gives no answer; seed 2 passed with nothing broken, and the record doesn't say how much it judged there. Its proof and model are of the protocol and reach none of the kernel's wake bookkeeping, where a move an intent ran, or a message's unknown end ran, lost the wake-up for the work its commit asked (docs/DST-FINDINGS.md, 225); its program on the production machine now runs those moves, since no storm app asks an intent at all |
| Messages between apps | Not built | Nothing delivers them (docs/NOT-WIRED.md) |
| Claims on unique values | Not shown | Coded on main. Not shown on a node, or in the suite, whose claims judges are on a branch (docs/DST-CLAIMS.md, S-COMMIT-04) |
| Outside calls, after the commit and to declared destinations only | In part | `44-serve-outside` (a refusal), `44-declared-destinations`. A service's reply on a node: not shown. A queued call that ended unsent is fixed (docs/DST-FINDINGS.md, 211) |
| Keys sent only where their destination declares | Works | `44-key-places`. UniKon (`3530d8075`): no key value appeared in any log, answer, journal or store |
| The vault: sealed, versioned keys over HTTP | Works | `44-vault-runs`, `44-serve-calls-https` |

## 6. Several nodes, and faults

| Capability | State | Evidence |
|---|---|---|
| Two nodes on one bucket, both restarted | Works without faults | `44-serve-two-nodes` |
| temperd's host facts: one handler at a time, all-or-nothing writes, restores, takeover | Not shown | The conformance kit was retired, since it ran a stand-in actor (docs/DST-CLAIMS.md, S-LOG-06) |
| The barrier: a change counts once every node has it | Not built | Until then, nodes act on grants heard up to 10 s before (`temper-host`; read, not run). The same window for the tenant's log is on main since `a6063dbfa`, after the runs cited |
| The whole system under faults | Not shown | The storm passes 1 of its 15 seeds at `2f229acfe` (seed 2). At `404fd12e2`, the outside-call judges judged nothing on that seed (docs/DST-CLAIMS.md). 9 install nothing under faults, down from 12 at `12d937200` since the simulator's door lists the bucket by a node's rule (`73df9678e`). One known cause is DST finding 202: every request first asks the cluster's and its tenant's logs, so one faulted holder fails every request in flight. Steps 1 and 2 of its fix are on main, step 2 after the runs cited. In the other 5, the end audit had no receipt to judge (receipts: 0), so its floor of one fails. Seeds that passed earlier committed few moves, leaving several invariants nothing to judge. 6 of the suite's 7 other scenarios fail seeds 0–2 at `2f229acfe`; the model-trace replay passes |

## 7. Tenants and sign-in

The platform makes tenants, and each binds the issuers it accepts. A caller signs in with an ES256 token from a bound issuer; v2 verifies it and issues none (`43-no-issuer`). Policy is Cedar.

| Capability | State | Evidence |
|---|---|---|
| A token acts only in its issuer's tenant | In part | `44-serve-runs`. In the suite: not covered yet (docs/DST-CLAIMS.md, S-AUTH-02) |
| Roles given and taken through the grants routes, decided by Cedar | Works | `44-serve-runs` (also after a restart), `49-no-raising` |
| All state keyed by tenant and app | In part | `48-scope` is red, with one finding, in `temper-io`'s listener |

## 8. API and CLI

| Capability | State | Evidence |
|---|---|---|
| Moves at `<Set>('<id>')/App.<Action>`, reads by key, platform routes, typed refusals | Works | `44-serve-runs`, `44-serve-status-tenant`, docs/FIRST-RUN.md |
| OData `$filter`, `$orderby`, `$top`, `$expand` | Not shown | Coded. The two scenarios that used them, red on all 19 seeds run at `12d937200`, were retired |
| `temper-v2`, the repo's tool | In part | The background checks run `check` and `dst`. `70-plants`, which runs `plant`, is red (at `028beb1fd`) |
| A CLI for users and authors; inbound TLS | Not built | Callers use plain HTTP (`44-listener`) |

## 9. The deterministic simulator

`temper-sim` runs v2's production code on temperd's engine, with a simulated bucket, disk, network and clock, under one seed. Its suite's storm draws 3–5 nodes, 6 apps and 26 fault kinds (all but disk corruption), and judges 26 invariants after every step. The runs cited, at `2f229acfe`, had 24; the other two landed at `9dd4631e2` and name no promise yet.

| Capability | State | Evidence |
|---|---|---|
| Runs production code | Works, with differences | `47-sim-runs-production`. Read, not run: unlike a node, the simulator draws nonces and vault values from the seed, and asks for grants before every door ask. No suite file runs the listener or HTTP parsing |
| One seed gives one trace | In part | `60-dst` ran 14 of the storm's seeds, and each other scenario's first seed, twice, and no trace differed. Red (heavy): `47-determinism`, the linter that keeps outside values out |
| The storm's invariants | Not shown | Section 6 |
| The older scenarios | Retired | At `12d937200`, 325 of the 450 had a red seed. docs/DST-CLAIMS.md replaces them |
| The promises it holds | In part | docs/DST-CLAIMS.md (read, not run): of 71, 1 covered, 5 partly, 65 not yet, 34 of those judged only by the retired scenarios |
| Finding bugs in v2's code and the pinned runtime | In part | docs/DST-FINDINGS.md, part 1, read, and nothing was run again for this: of its 114 bugs, today's suite found 6, retired scenarios on production code under the fault the bug needed 13 (drawn from the seed 11, placed by the script 2), retired scenarios and checks that needed no fault 34, a stand-in or a parallel implementation 9, and use, other checks, the model checker, reviews and audits 52. Each retired world but the host kit drove production code through a client of its own, which a stricter reading counts as a parallel implementation, moving most of the 13 and the 34 there. By audit G's reading of the entries, the suite's RED.md, the simulator audit and docs/DST-CLAIMS.md, a suite judge showed 8 of the bugs, a judge's rule holds 2 more though no run shows the storm reaching them, and 11 are held in part |

## 10. Models and proofs

| Capability | State | Evidence |
|---|---|---|
| Stateright models, searched in full at fixed sizes | Works | `73` and `76` (ran `2f9bdf828`), `75` (ran `10c242dab`), `79`. Read, not run: some sizes the checks pin miss what a model claims (docs/MODELS.md) |
| A Verus proof of the protocol's safety core, for any size | In part | `74`, `77`, `78` (ran `46ecfd584`, 9 November), over a hand-written model, not the Rust. Not the barrier, message order (M-2) or liveness |
| Verus in the core crates | In part | `49-core-proofs` (heavy) verified 2,551 with 0 errors at `28ad08a22`, failing on a missing TRUSTED-BASE row; at `517d092e6` it stopped on two changed promise pins. `838dd8c40` fixed both. At `8f0cbdd87`, after it, it is red again: "the Verus proof of temper-quint-parser fails: it did not get as far as a result", and the record doesn't say why. The check gives Verus 900 s, and `838dd8c40`'s own first try failed that limit under load, then passed in 653 s. 36 of about 1,070 kernel functions are in Verus (a count, docs/MODELS.md), and the commit path isn't proved. No planted bug has yet made a core proof fail |
| Lean | In part | `49-lean-checker`: the checker's rules. `49-lean-explorer` (ran `29edc7402`, 12 November): the safety search only. `49-lean-translation` (heavy, kept from `517d092e6`): 4 rule forms, not tied to the Rust question builder |
| The program checked against the protocol | In part | `72-trace-check-against-the-model`: its protocol copy agrees with the log model over 600 walks. It now runs the storm's host steps through the trace check, and is red because the storm's seeds fail first, so the trace check gave no answer. Its QA half replays two hand-written logs. `71-trace-check-canaries` passes (heavy), holding only the two canaries on 72's walk, so nothing now shows that each of the trace check's guards can fail |
| Liveness over whole runs | Not built | Read, not run: checked only where nothing is left to do. App liveness proofs assume the kernel's own (timers fire, follow-ons and outside calls end), and no check holds that over runs |

docs/MODELS.md says what each model and proof states, checks and leaves out, and which are needed and not built.

## 11. UniKon

| Capability | State | Evidence |
|---|---|---|
| Apps admitted, deployed and answering | 39 of 44, at `517d092e6` | A full count through the front at `517d092e6` (13 November): 868 of 948 tried moves passed, and all 39 read the same after `kill -9` and a restart. No full count since module seeds landed |
| Apps with modules | 13 of the 39 | Passed by the stand-in reviewer. At `ae2a7d481`, with module seeds on main, admission took 11 of the 12 module apps counted by `604b1e7db`, and refused xff2f965e50a: its 8 seeds reach no takeover. With decision 202's up to 8 more seeds, xff2f965e50a is admitted on seeds 1–10 (a laptop run at `94e15a0fe`, outside the repo). The 13th, x2bc4cf6d1c4, wasn't in that run |
| The other 5 | Not yet | 4 use patterns v2 leaves out (a record named by text, two roles in one statement, v1 id forms, two types messaging each other), to be ported the v2 way; one of them also needs a child's move to read its group, v2's to fix. 1 fails the seed check (docs/DST-FINDINGS.md, 122), whose fix isn't on main |

## 12. Not built yet

| What | Evidence |
|---|---|
| A tool for authors to write a spec's generated part | `temper-bundle` is not on main (docs/NOT-WIRED.md) |
| A release | `84-release-integrity` (what ships is what was built and tested) is red (heavy, `8f0cbdd87`): admission would not run there, since that machine's module compiler was already the build module seeds later pinned. No run since |
| A latency ratchet for the 50 ms p99 target; a parity tool against v1 | No check runs either |
| Other checks red | At `2f229acfe`: `45-assertion-backends` (each judgement made in one place), `46-limits` (no bare numbers in kernel code), `49-kernel-generic` (no app's names in the kernel), `49-no-waits-in-a-step` (a step waits on nothing), `60-dst` (the simulator's scenarios). Heavy: `45-app-input` (no input crashes kernel code), `49-bundle-hash` (a bundle's identity is the hash the kernel computes), `49-one-owner` (one owner per kernel concern). At `028beb1fd`: `61-no-unrun-code` (every kernel function runs in a check) and the continuous seeds. The rows above name the rest |

## How it fits with Temper v1

v2 is an experiment toward the guarantees v1 sets out, with v1's concepts: an actor per entity, transition tables, Cedar, an OData subset. It runs on temperd: upstream main, vendored in `vendor/temperd` with the patches its `VENDORED.md` lists. It was written to replace `nerdsane/temper`, the public line UniKon runs on, not `upstream/temper`. Its choices, offered for discussion:
- one Quint file per app;
- a rule across records is covered at install, by an entity group, a claim or a proof, or the app is refused;
- admission refuses rather than warns, with no switch to turn that off;
- one step function for the runtime, the simulator, the explorer and the prover;
- long work in workflow records, with no replay.
