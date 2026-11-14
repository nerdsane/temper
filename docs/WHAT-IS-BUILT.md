# What is built

What Temper v2 does today, and the evidence behind each claim, for the Temper v1 team. As of Saturday 14 November 2026, main at `05da1ddc0`.

**Where the evidence comes from.**
- **The background checks** run every check on main's tip after each landing, and block nothing. The outputs quoted here are from their runs at `a1a013eeb`: the after-each-landing part on ws-1 (1,303 s), the heavy part on ws-6 (3,716 s), and the continuous part on ws-6, whose newest answers for `61-no-unrun-code`, `70-plants` and the further seeds are at `28ad08a22`. A row below names a check without a commit when it is that run's answer, and names the commit where a newer run's answer is what it cites. At `a1a013eeb`, 20 of the 123 checks with an answer failed. At 9:10 am New York, by each check's newest answer (after-each-landing at `d5e361552` and `403985be2` on ws-1, heavy at `b7451d1f2` and `8a06974f4` on ws-6), 20 fail again, not quite the same 20: `49-core-proofs` and `60-no-phase-without-faults` pass, and `85-suite-verdicts-are-admissions` fails, since refreshed (section 2) (the build records' run/background-view.txt).
- **A pass kept** from an earlier commit, because nothing the check reads had changed, names that commit.
- **Landings after `a1a013eeb`** came with runs of their own, named in their commit messages: the storm reshape (`137155c56`), the storm's run-time hold (`3a42444d0`), DST finding 228's fix (`c5b29c386`), the one-owner fix with the line limit at 88,469 (`422462e97`), DST finding 231's fix (`a4f1271d6`), the storm's held entries (`1a9447fd8`) and the explorer's child ids (`7cccb9285`). Their rows say which run and which machine, and where a commit message names no machine, so do they.
- **UniKon** counts ran on the laptop that holds UniKon's apps. The corpus runs over UniKon's ports run hourly on that laptop too.
- **Works** means the named check passes on its test setup. Nothing here runs in service.
- **Read, not run**: found by reading code. **Not shown**: nothing ran.
- docs/DST-CLAIMS.md says, promise by promise, what the simulator's suite holds.

## 1. Apps: Quint to IR to transition table

An app is one Quint file, plus any Rust modules it names. v2's own parser reads it, and the skin lowers it to the IR, which holds the transition table: each action's source statuses, guard, effects and follow-ons. One step function runs that table for the runtime, simulator, explorer and prover.

| Capability | State | Evidence |
|---|---|---|
| The parser matches the pinned Quint | Works | `49-quint-parser` (kept from `3fe8d0c2a`). The corpus run at `a1a013eeb` (laptop, 11:42 UTC): on 480 UniKon port files and 15,207 other inputs the two parsers agree, and of 104,672 hostile inputs none panicked or overflowed its stack |
| The skin lowers the subset and refuses the rest, naming line and reason | In part | `49-quint-skin` (heavy). The corpus run at `a1a013eeb` (laptop): of 650 files and 28,856 definitions compared with Quint, v2 refuses 130 files whole and 1,573 definitions Quint takes. It takes one file whole that Quint refuses as a type error, a port the UniKon count has answering |
| The IR: closed kinds, a canonical encoding, a content hash | Works | `49-ir-vocabulary`. `47-ir-encoding-proof` proves in Verus that decoding inverts encoding |
| The step agrees with Quint's simulator, and with Lean's model of it | Works on the samples | `49-quint-walks-the-step` (heavy), `49-lean-meaning` |
| Entity groups: a child's move reads its group | In part | `49-group-reads`. A child's guard or effect reads its parent, the siblings its module imports and the other records of its own type in its group (decision 204 (c), `04182576b`); in a group three types deep, a middle record reads its group's records of each child type, as the step does (`c2cf6d87f`). Not yet: two-way reads between sibling types, a View of a type two levels away, and a middle record's own children apart from its group's (docs/NOT-WIRED.md) |

## 2. Admission

`temper-admission` is a program of its own. For each rule, the explorer searches first, then cvc5 proves it and the small checker must accept the proof. Then come vacuity (every move can happen), fixed seeds under faults and, for a new version, a check that no stored record is stranded. A rule is **proven** only on an accepted proof, for any number of records; **runtime-enforced** only if it is a safety rule inside one actor, checked on every move; otherwise **refused**: shown false, liveness unproven, or across actors with nothing covering it.

| Capability | State | Evidence |
|---|---|---|
| The three outcomes, judged by the checker, not the solver | Works | `43-small-checker`: a Verus proof of `verdict_of`, cvc5 proofs, a mutation corpus the checker must refuse. UniKon, a laptop run at `604b1e7db`: one app's 5 rules proven, a per-record liveness rule among them |
| Vacuity and seeds | Works | `85-vacuity-and-seeds`. `85-suite-verdicts-are-admissions` went red at `c5b29c386`, finding 228's fix: the suite's teller app calls outside, and when its resends go changed, so its held verdict was no longer what admission journals (run back to back on ws-9 at `3e843d055` and `c5b29c386`, by the stream that refreshed it). Its held records are refreshed at `76e12e838`, in main since `05da1ddc0`, where the background checks have not answered yet. An app with modules runs its seeds (8, or up to 16 for a set that missed a kind of fault) on the modules admission compiled, and is refused if no seed calls one or a fault kind it must reach is missed |
| Seeds past the set (decision 202) | In part | A set of 8 that passed but missed a kind of fault runs up to 8 more seeds, one at a time, each of which must pass and be the seed asked, and the verdict names them and every kind missed. `85-vacuity-and-seeds` holds lamp to exactly its 8, and refuses `rare-call.qnt` after seeds 1–16, naming the kind it never reached. A bundle admitted on seeds past the set is shown only on one app outside the repo: UniKon's xff2f965e50a, refused at 8 for no takeover and admitted on seeds 1–10 (a laptop run at `94e15a0fe`) |
| New versions | In part | `44-serve-evolves`: a version that would strand a record, or one proposed over a version not yet served, is refused. `49-evolution-check` covers a fixed family of changes, not every version: a new rule false for an old state, and a state that can never move, are named as not checked. Read, not run: a record takes one converter, not each later one in turn |
| Bounded | — | The explorer's search, to the bounds it names, and 8 seeds, or up to 16 for a set that missed a kind of fault |
| Trusted | — | docs/TRUSTED-BASE.md: the kernel crates outside the core, Verus and its bundled Z3, rustc, Lean, Cedar, wasmtime, temperd. Rule proofs trust no solver: the checker judges cvc5's proofs, and Z3 can only refuse. Module and core proofs rest on Verus's Z3 |
| Known gaps | — | An app that sends but has no rules gets no search over its sends, and its verdict names that step as not run (`85-suite-verdicts-are-admissions`, on the suite's relay app). Since `7cccb9285`, an `Id` input of a child type is offered children under its parent's slots, there or not, at each text the instance gives an input and one fresh part, and each child of its type the state holds; a part of a guard's own, such as `child_id(v.id, "a")`, is met only where the app makes it. A request's own first move on a child type is still offered only the slot ids, which name no parent, so the search makes no child by a request (docs/NOT-WIRED.md; S-IR-04, S-IR-05, S-IR-06, S-VERIFY-04). With that landing, `85-vacuity-and-seeds` admits pick-a-seat.qnt, which main's code refused as never enabled, and refuses pick-any-seat.qnt and pick-named-seat.qnt for an intent to a seat that isn't there, on its branch's workspace at `e1050e51a`, and its pre-push passed at `6dd2d0953` on ws-5 |
| A spawn makes only the record's own children, under its own id | Works | DST finding 231, fixed at `a4f1271d6`: the one loader refuses a spawn whose id isn't `child_id(v.id, part)` or whose type's parent isn't the spawning record's type, so admission refuses what the hosted kernel already refused at commit, and the explorer agrees with the kernel. On its branch's tree on ws-4, at `4c5f328ff`, `49-ir-vocabulary` (two of its Breaks hold the new refusal's two halves) and 13 other checks exit 0, and at `46704c66f` `49-core-proofs` does. Open: an intent onto a child's first move under another record's id, which the hosted kernel holds today, and a root's spawn of its grandchild, which v2 refuses and SPEC's words don't (docs/NOT-WIRED.md) |
| Red | — | `44-admission-no-modes`: admission's library runs a program in `vacuity::answer_of` that is no tool's field, so nothing compares it with the lock |

## 3. WASM modules and Verus

A module is Rust code a move calls. Admission proves it with Verus against a specification from its contract, builds it with the pinned rustc and module compiler, and names the artefact's hash in the verdict. Read, not run: the lock doesn't yet pin Verus's macro library, the toolchain's lib directory or vstd.

| Capability | State | Evidence |
|---|---|---|
| Proved or refused, built, loaded by hash, run over HTTP | Works | `49-module-proofs`, `49-module-build`, `49-module-compile-pinned`, `49-module-load`, `44-serve-wasm` |
| A module source that reads where it is built is refused | Works | `49-module-proofs`: `cfg!` and cfg attributes (Verus checks for the host, rustc builds wasm32), and `line!()`, `file!()`, `module_path!()` and `column!()`, also under another name (docs/DST-FINDINGS.md, 219 and 220). Read, not run: none of the 29 module sources of the 12 module ports generated at `ae2a7d481` (laptop) uses any of them |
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
| Commits, with reads intact after `kill -9` | In part | `44-serve-runs`, `49-log-chain`. `49-log-checked-at-its-position` (each move checked at the position it fills) is red (heavy) with no answer: its proof verifies (89 verified, 0 errors, kept), but storm seeds 55 and 61 failed other ways, so the check could not judge them |
| Timers | In part | `44-serve-messages`: a timer fires with nothing asking, across `kill -9`. Red (heavy): `49-a-fire-applies-once`, with no answer: its proof (90 verified) and its model hold, but storm seeds 55 and 61 failed other ways. And `49-one-timer-kind`, on its own finding: `commit.rs` lines 3999–4000 arm and cancel the wake timer outside a commit's follow-ons |
| Messages within an app | In part | `44-serve-messages`. `49-messages-between-actors` is red (heavy) with no answer: its proof and model hold (M-1, M-2, M-3 and M-5 checked to the slice, and M-2 and M-3 each failing with its rule taken out), its program's intent-chain case holds, but storm seeds 55 and 61 failed other ways. Its proof and model are of the protocol, not the kernel's wake bookkeeping, where DST finding 225 was (fixed) |
| Messages between apps | Not built | Nothing delivers them (docs/NOT-WIRED.md) |
| Claims on unique values | Not shown | Coded on main. Not shown on a node, and the suite's judge of S-COMMIT-04 claims nothing yet (docs/DST-CLAIMS.md) |
| Outside calls, after the commit and to declared destinations only | In part | `44-serve-outside` (a refusal), `44-declared-destinations`. A service's reply on a node: not shown. A queued call that ended unsent is fixed (DST finding 211). A resend begun past the time its target keeps keys is no longer sent (finding 228, `c5b29c386`): storm seeds 4 and 55 fail before the fix and pass after it, on ws-5 |
| Keys sent only where their destination declares | Works | `44-key-places`. UniKon, the laptop count at `3fe8d0c2a`: of the two apps given test key values, no file in the bucket or the vault store held one |
| The vault: sealed, versioned keys over HTTP | Works | `44-vault-runs`, `44-serve-calls-https` |

## 6. Several nodes, and faults

| Capability | State | Evidence |
|---|---|---|
| Two nodes on one bucket, both restarted | Works without faults | `44-serve-two-nodes` |
| temperd's host facts: one handler at a time, all-or-nothing writes, restores, takeover | Not shown | The conformance kit was retired, since it ran a stand-in actor (docs/DST-CLAIMS.md, S-LOG-06) |
| The barrier: a change counts once every node has it | Not built | Until then, a node decides a caller's request under the grants and the tenant's platform log it last heard for at most 10 s, on its own monotonic clock, counted from the ask its adopted answer answered (S-POLICY-04; decisions 178, 200, 210; DST finding 209). 209's two cut-off schedules break at seeds 3 and 6 on main's code (`07560bd10`, ws-2) and pass at the fix (`1881db74f` and `e6c227a86`, ws-10) |
| The whole system under faults | Not shown | Since decision 207 the storm installs its apps with the seed's faults held, then starts them before its first step, and since `3a42444d0` and `1a9447fd8` nothing but the install path's requests enters a node while they are held, by any of the five ways a request enters one, each refusing in its own words. Storm seeds 0–63: 37 pass, 26 hold no receipt for the end audit to judge (receipts: 0, so its floor of one fails), and 1 fails another way, at setup-first's `3108a7723` on ws-2, against 22 passing and 34 installing nothing at main `e58e930bb` on ws-10 (`19faf29d3`). The same 64 outcomes at `f223a84e2` with the run-time hold (ws-8), with the storm reshape against main `a1a013eeb` (ws-4, `137155c56`), and with the held entries at `2088d4917` (ws-2), where no seed tripped a refusal. The price: the install path runs with the faults held, so less of each run is under faults, and CrashInCommit lands on 3 seeds where it landed on 25, Takeover on 44 where it landed on 51. In the background checks' 60-dst at `d5e361552` (ws-1), the storm passes 6 of the 12 seeds it runs (0–3 and the RED.md seeds 38 and 55; 55 since 228's fix), and the other 6 (5, 13, 22, 33, 34, 61) hold no receipt for the end audit; the 9 written schedules fail seeds 0–2, each having tested nothing (its setup installed nothing under its faults, or no try placed its race), and the model-trace replay passes |

## 7. Tenants and sign-in

The platform makes tenants, and each binds the issuers it accepts. A caller signs in with an ES256 token from a bound issuer; v2 verifies it and issues none (`43-no-issuer`). Policy is Cedar.

| Capability | State | Evidence |
|---|---|---|
| A token acts only in its issuer's tenant | In part | `44-serve-runs`. In the suite: not covered yet (docs/DST-CLAIMS.md, S-AUTH-02) |
| Roles given and taken through the grants routes, decided by Cedar | Works | `44-serve-runs` (also after a restart), `49-no-raising` |
| All state keyed by tenant and app | In part | `48-scope` is red, with one finding: in `temper-io`'s listener, an `Arc` shares a trait object |

## 8. API and CLI

| Capability | State | Evidence |
|---|---|---|
| Moves at `<Set>('<id>')/App.<Action>`, reads by key, platform routes, typed refusals | Works | `44-serve-runs`, `44-serve-status-tenant`, docs/FIRST-RUN.md |
| OData `$filter`, `$orderby`, `$top`, `$expand` | Not shown | Coded. The two scenarios that used them were retired with the older scenarios |
| `temper-v2`, the repo's tool | In part | The background checks run `check` and `dst`. `70-plants`, which runs `plant`, is red (continuous, at `28ad08a22`). Since `a6df58a16`, `plant` keeps a storm plant's clean answers by commit and scenarios binary: two calls of S-LOG-02's plant on ws-4, with a seed's bound cut to 3 minutes on scratch commits, ran seeds 2–5, 7 and 8 again on the second call with main's tool, and no seed with this one |
| A CLI for users and authors; inbound TLS | Not built | Callers use plain HTTP (`44-listener`) |

## 9. The deterministic simulator

`temper-sim` runs v2's production code on temperd's engine, with a simulated bucket, disk, network and clock, under one seed. Read, not run, at main: its suite's storm draws 3–5 nodes, installs 6 apps, draws 26 fault kinds and the outside world's failures (disk corruption is off), and holds every step to 30 invariants. Since `137155c56` (decision 208) the storm is data, each judge hears each commit once, and the judges read each log a step changed from its node.

| Capability | State | Evidence |
|---|---|---|
| Runs production code | Works, with differences | `47-sim-runs-production`. Read, not run: unlike a node, the simulator gives each life of a node the number its nonces, vault values and jitter are drawn under from the seed, where a node draws it from the operating system's randomness as it boots (DST-FINDINGS 233), and asks for grants before every door ask. No suite file runs the listener or HTTP parsing |
| One seed gives one trace | In part | `60-dst` runs each scenario's first seed, and each seed scenarios/suite/RED.md names, twice, and no two runs of a seed differed. Red (heavy): `47-determinism`, the linter that keeps outside values out of the code a run reaches. It printed 187 findings at `a1a013eeb` (143 from its structure lints) and 163 at `b7451d1f2`, where its first two landings today took out the loader checks' raw pointers and what the host and the two programs reached of the vault (the background checks' heavy run on ws-6, as its stream's run on ws-9 said). Its stream's run on ws-9 counts 109 at `87835c948`, which landed in `05da1ddc0` (temper-serve's own locks and waits, and temper-source's missing row); in both landings the storm and schedule seeds compared ended as before. What is left needs the linter's lists changed, which waits for Sesh |
| The storm's invariants | Not shown | Section 6 |
| The older scenarios | Retired | Decision 204 (a). In the per-commit run at `12d937200` on ws-1, 325 of the 450 had a red seed. docs/DST-CLAIMS.md replaces them |
| The promises it holds | In part | docs/DST-CLAIMS.md (read, not run): of 71, 1 covered, 6 partly, 64 not yet, 33 of those judged only by the retired scenarios |
| Finding bugs in v2's code and the pinned runtime | In part | docs/DST-FINDINGS.md, Part 1, read, and nothing run again for this: its table counts 114 of its 116 bugs, of which today's suite found 6, retired scenarios on production code under the fault the bug needed 13 (drawn from the seed 11, placed by the script 2), retired scenarios and checks that needed no fault 34, a stand-in or a parallel implementation 9, and use, other checks, the model checker, reviews and audits 52. The two after the table: 209 was found by reading, and 228 by the storm with its setup before its faults |

## 10. Models and proofs

| Capability | State | Evidence |
|---|---|---|
| Stateright models, searched in full at fixed sizes | Works | `73` and `76` (kept from `9dd4631e2`), `75` (kept from `10c242dab`), `79`. Read, not run: some sizes the checks pin miss what a model claims (docs/MODELS.md) |
| A Verus proof of the protocol's safety core, for any size | In part | `74`, `77`, `78` (kept from `46ecfd584`), over a hand-written model, not the Rust. Not the barrier, message order (M-2) or liveness |
| Verus in the core crates | In part | `49-core-proofs` passes at `8a06974f4` (heavy, ws-6, 996 s). At `a1a013eeb` it was red: temper-ir (162), temper-step (637) and temper-kernel (103) verified with 0 errors, and then "the Verus proof of temper-quint-parser fails: it did not get as far as a result", and the record doesn't say why. At `bdec758f3` (`422462e97`'s branch), a run whose log names no machine had it pass in 1,112 s: temper-ir 162, temper-step 637, temper-kernel 103, temper-quint-parser 612, temper-quint 43 and temper-check 995 verified, 0 errors. 36 of about 1,070 kernel functions are in Verus (a count, docs/MODELS.md), and the commit path isn't proved. No planted bug has yet made a core proof fail |
| Lean | In part | `49-lean-checker`: the checker's rules. `49-lean-explorer` (kept from `29edc7402`): the safety search only. `49-lean-translation` (heavy, kept from `517d092e6`): 4 rule forms, not tied to the Rust question builder |
| The program checked against the protocol | In part | `72-trace-check-against-the-model`: its protocol copy agrees with the log model over 600 walks. It runs the storm's host steps through the trace check, and is red because storm seeds 55 and 61 fail first, so the trace check gave no answer. Its QA half replays two hand-written logs. `71-trace-check-canaries` passes (heavy), holding only the two canaries on 72's walk, so nothing now shows that each of the trace check's guards can fail |
| Liveness over whole runs | Not built | Read, not run: checked only where nothing is left to do. App liveness proofs assume the kernel's own (timers fire, follow-ons and outside calls end), and no check holds that over runs |

docs/MODELS.md says what each model and proof states, checks and leaves out, and which are needed and not built.

## 11. UniKon

The newest count is the laptop's run at main `3fe8d0c2a`, from about 2:37 to 2:58 am New York on 14 November (run/first-run-ports/unikon-count/3fe8d0c2a/ in the build records). Module review in it is the stand-in. `a1a013eeb` came after it, and moves no stored part of any port, none being three types deep (read, not run: `c2cf6d87f`).

| Capability | State | Evidence |
|---|---|---|
| Apps admitted, deployed and answering | 40 of 44 | Through the front: 877 of 958 tried moves passed, and all 40 read the same after `kill -9` and a restart. The same 40 as at `e58e930bb` |
| Apps with modules | 13 of the 40 | A 14th, xb7666ba9e37, is refused at admission: all 7 of its rules are rejected-false, since its receiver refuses a send that v1 drops, which waits for journal-only sends (SPEC S-WORK-12; decision 211) |
| The other 3 | Not yet | The port generator refuses them: x52dc78acb7e reads its siblings and its own type by fields, which needs reference fields typed as ids; xfe755d6ca15 also waits for journal-only sends; xb4402594894 has 432 places of 40 kinds to port |

## 12. Not built yet

| What | Evidence |
|---|---|
| A tool for authors to write a spec's generated part | `temper-bundle` is not on main (docs/NOT-WIRED.md) |
| A release | None made. `84-release-integrity` (what ships is what was built and tested) passes (heavy, 252 s) |
| A latency ratchet for the 50 ms p99 target; a parity tool against v1 | No check runs either |
| Other checks red | After each landing: `85-suite-verdicts-are-admissions` (section 2), `46-limits` (a bare 3 in temper-admission's modules.rs), `49-kernel-generic` (three places in temper-ir and temper-check compare a value with a literal of their own), `49-no-waits-in-a-step` (a trait object in temper-kernel's served.rs). Heavy: `45-app-input` (recursive functions in temper-quint's type checker that never spend their depth limit), `49-bundle-hash` (temper-policy builds policy statements that must come only from an admitted bundle), `49-one-owner` (meanings read outside their one owner, and one syntax tree in two places; at `bdec758f3`, in a run whose log names no machine, the three in the loader's checks are gone and six remain). Continuous: `61-no-unrun-code` (every kernel function runs in a check) at `28ad08a22`, the further seeds at `e58e930bb` and the new seeds at `a1a013eeb`. `60-no-phase-without-faults`, red at `c5b29c386` after the storm reshape's merge, passes again with the held entries (at `d5e361552`, ws-1, 770 s, its runtime canaries included). The rows above name the rest |

## How it fits with Temper v1

v2 is an experiment toward the guarantees v1 sets out, with v1's concepts: an actor per entity, transition tables, Cedar, an OData subset. It runs on temperd: upstream main, vendored in `vendor/temperd` with the patches its `VENDORED.md` lists. It was written to replace `nerdsane/temper`, the public line UniKon runs on, not `upstream/temper`. Its choices, offered for discussion:
- one Quint file per app;
- a rule across records is covered at install, by an entity group, a claim or a proof, or the app is refused;
- admission refuses rather than warns, with no switch to turn that off;
- one step function for the runtime, the simulator, the explorer and the prover;
- long work in workflow records, with no replay.
