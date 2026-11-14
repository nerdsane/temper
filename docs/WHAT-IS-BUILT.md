# What is built

What Temper v2 does today, and the evidence behind each claim, for the Temper v1 team. As of Saturday 14 November 2026, 1:40 pm New York, main at `0eabe2504`.

**Where the evidence comes from.**
- **The background checks** run every check on main's tip after each landing, and block nothing. By each check's newest answer at 1:21 pm New York (the build records' run/background-view.txt), 17 of the 123 checks with an answer fail. Those answers are the after-each-landing part's run at `d663ceb1a` on ws-1 (1,063 s), the heavy part's at `918d8fba9` on ws-6 (4,081 s), and the continuous part's on ws-6, whose newest answers for `61-no-unrun-code`, `70-plants` and the further and new seeds are at `e58e930bb`. `613e1487a`, `1a6d924ae`, `13c57ea68`, `32cc28d58` and `f47918ea0` landed after `d663ceb1a`, and nothing has answered at them yet but `44-serve-runs` (ok at the first two); the heavy part's run at `613e1487a` and the continuous part's at `1c563c3e3` and `613e1487a` are going. A row below names a check without a commit when it is one of those answers, and names the commit where it cites another run.
- **A pass kept** from an earlier commit, because nothing the check reads had changed, names that commit.
- **Landings** come with runs of their own, named in their commit messages. A row that cites one says which run and which machine, and where the commit message names no machine, so does the row.
- **The storm's pass counts** come from run/storm-compare.sh, which runs storm seeds 0–63 and seeds 0–7 of every other scenario at a commit and its base, each bounded at 300 s; its logs are the build records' run/logs/storm-compare/.
- **UniKon** counts ran on the laptop that holds UniKon's apps. The corpus runs over UniKon's ports run hourly on that laptop too.
- **Works** means the named check passes on its test setup. Nothing here runs in service.
- **Read, not run**: found by reading code. **Not shown**: nothing ran.
- docs/DST-CLAIMS.md says, promise by promise, what the simulator's suite holds, and docs/DST-FINDINGS.md each bug found and what found it.

## 1. Apps: Quint to IR to transition table

An app is one Quint file, plus any Rust modules it names. v2's own parser reads it, and the skin lowers it to the IR, which holds the transition table: each action's source statuses, guard, effects and follow-ons. One step function runs that table for the runtime, simulator, explorer and prover.

| Capability | State | Evidence |
|---|---|---|
| The parser matches the pinned Quint | Works | `49-quint-parser`. The corpus run at `08325faba` (laptop, 12:42 pm New York): on 480 UniKon port files and 15,207 other inputs the two parsers agree, and of 104,672 hostile inputs none panicked or overflowed its stack |
| The skin lowers the subset and refuses the rest, naming line and reason | In part | `49-quint-skin` (heavy). The corpus run at `08325faba` (laptop): of 653 files and 28,856 definitions compared with Quint, v2 refuses 133 files whole and 1,573 definitions Quint takes. It takes one file whole that Quint refuses as a type error (x2ad5678a7ea, "Couldn't unify row and empty"), a port the UniKon count has answering, and that run's skin part says fail on it |
| The IR: closed kinds, a canonical encoding, a content hash | Works | `49-ir-vocabulary`. `47-ir-encoding-proof` proves in Verus that decoding inverts encoding |
| The step agrees with Quint's simulator, and with Lean's model of it | Works on the samples | `49-quint-walks-the-step` (heavy), `49-lean-meaning` |
| Entity groups: a child's move reads its group | In part | `49-group-reads`. A child's guard or effect reads its parent, the siblings its module imports and the other records of its own type in its group (decision 204 (c), `04182576b`); in a group three types deep, a middle record reads its group's records of each child type, as the step does (`c2cf6d87f`). Not yet: two-way reads between sibling types, a View of a type two levels away, and a middle record's own children apart from its group's (docs/NOT-WIRED.md) |
| A skin that writes the IR and reads none of it | In part | `49-one-owner` (heavy) is red at `918d8fba9` with three lines. One, the skin reading `ManyOp::MakeList` back out of an outline's lowering (lower_app.rs:2402), is gone at `a040fd132`, which landed after that run: red at `e2bdb4cd8` with its three lines and two lines at `5028bdb38`, by its stream's runs, whose message names no machine (the build records' run/logs/reds-215/). The two left are "one syntax tree in 2 places" pairs, in temper-ir's encoding and temper-step's printed form, which wait on Sesh's answers to the 12 November held questions |

## 2. Admission

`temper-admission` is a program of its own. For each rule, the explorer searches first, then cvc5 proves it and the small checker must accept the proof. Then come vacuity (every move can happen), fixed seeds under faults and, for a new version, a check that no stored record is stranded. A rule is **proven** only on an accepted proof, for any number of records; **runtime-enforced** only if it is a safety rule inside one actor, checked on every move; otherwise **refused**: shown false, liveness unproven, or across actors with nothing covering it.

| Capability | State | Evidence |
|---|---|---|
| The three outcomes, judged by the checker, not the solver | Works | `43-small-checker`: a Verus proof of `verdict_of`, cvc5 proofs, a mutation corpus the checker must refuse. UniKon, a laptop run at `604b1e7db`: one app's 5 rules proven, a per-record liveness rule among them |
| Vacuity and seeds | Works | `85-vacuity-and-seeds`. An app with modules runs its seeds (8, or up to 16 for a set that missed a kind of fault) on the modules admission compiled, and is refused if no seed calls one or a fault kind it must reach is missed |
| The suite's held verdicts are what admission writes | Red | `85-suite-verdicts-are-admissions` fails at every answer from `c55ec46ca` to `d663ceb1a`: `scenarios/suite/apps/teller.verdict`'s sheet lines differ from what admission journals on teller.qnt now. It passed at `90755d3a2`. Between the two landed `d72520d1d`, serve's draws in the simulator, whose message says the admission seed set's runs of an app with outside work move, and teller is the suite's app with outside calls: that this is the cause is read, not run |
| Seeds past the set (decision 202) | In part | A set of 8 that passed but missed a kind of fault runs up to 8 more seeds, one at a time, each of which must pass and be the seed asked, and the verdict names them and every kind missed. `85-vacuity-and-seeds` holds lamp to exactly its 8, and refuses `rare-call.qnt` after seeds 1–16, naming the kind it never reached. A bundle admitted on seeds past the set is shown only on one app outside the repo: UniKon's xff2f965e50a, refused at 8 for no takeover and admitted on seeds 1–10 (a laptop run at `94e15a0fe`) |
| New versions | In part | `44-serve-evolves`: a version that would strand a record, or one proposed over a version not yet served, is refused. `49-evolution-check` covers a fixed family of changes, not every version: a new rule false for an old state, and a state that can never move, are named as not checked. Read, not run: a record takes one converter, not each later one in turn |
| Admission runs only the programs its tool lock pins | Works | `44-admission-no-modes`. Its red, a seed program run from a path that was no tool's field, is fixed at `dda910ba1` (on main since `90755d3a2`): red then green in one log on ws-9 (the build records' run/logs/reds-215/44-admission-no-modes-dda910ba1.log) |
| Bounded | — | The explorer's search, to the bounds it names, and 8 seeds, or up to 16 for a set that missed a kind of fault |
| Trusted | — | docs/TRUSTED-BASE.md: the kernel crates outside the core, Verus and its bundled Z3, rustc, Lean, Cedar, wasmtime, temperd. Rule proofs trust no solver: the checker judges cvc5's proofs, and Z3 can only refuse. Module and core proofs rest on Verus's Z3 |
| Known gaps | — | An app that sends but has no rules gets no search over its sends, and its verdict names that step as not run (`85-suite-verdicts-are-admissions`, on the suite's relay app). Since `7cccb9285`, an `Id` input of a child type is offered children under its parent's slots, there or not, at each text the instance gives an input and one fresh part, and each child of its type the state holds; a part of a guard's own, such as `child_id(v.id, "a")`, is met only where the app makes it. A request's own first move on a child type is still offered only the slot ids, which name no parent, so the search makes no child by a request (docs/NOT-WIRED.md; S-IR-04, S-IR-05, S-IR-06, S-VERIFY-04). With that landing, `85-vacuity-and-seeds` admits pick-a-seat.qnt, which main's code refused as never enabled, and refuses pick-any-seat.qnt and pick-named-seat.qnt for an intent to a seat that isn't there, on its branch's workspace at `e1050e51a`, and its pre-push passed at `6dd2d0953` on ws-5 |
| A spawn makes only the record's own children, under its own id | Works | DST finding 231, fixed at `a4f1271d6`: the one loader refuses a spawn whose id isn't `child_id(v.id, part)` or whose type's parent isn't the spawning record's type, so admission refuses what the hosted kernel already refused at commit, and the explorer agrees with the kernel. On its branch's tree on ws-4, at `4c5f328ff`, `49-ir-vocabulary` (two of its Breaks hold the new refusal's two halves) and 13 other checks exit 0, and at `46704c66f` `49-core-proofs` does. Open: an intent onto a child's first move under another record's id, which the hosted kernel holds today, and a root's spawn of its grandchild, which v2 refuses and SPEC's words don't (docs/NOT-WIRED.md) |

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
| Commits, with reads intact after `kill -9` | In part | `44-serve-runs`, `49-log-chain`. `49-log-checked-at-its-position` (each move checked at the position it fills) is red (heavy) with no answer: its proof verifies (89 verified, 0 errors, kept), but its run of the storm's seeds failed another way (the tail it prints shows seed 61, where the end audit held no receipt), so the check could not judge it |
| Timers | In part | `44-serve-messages`: a timer fires with nothing asking, across `kill -9`. Red (heavy): `49-a-fire-applies-once`, with no answer: its proof (90 verified, 0 errors, kept), its model and its races hold, but its storm run failed another way, as above. And `49-one-timer-kind`, on its own finding: `commit.rs` lines 4003–4004 arm and cancel the wake timer outside a commit's follow-ons |
| Messages within an app | In part | `44-serve-messages`. `49-messages-between-actors` is red (heavy) with no answer: its proof (89 verified, 0 errors, kept) and model hold (M-1, M-2, M-3 and M-5 checked to the slice, and M-2 and M-3 each failing with its rule taken out), its program's intent-chain case holds, but its storm run failed another way, as above. Its proof and model are of the protocol, not the kernel's wake bookkeeping, where DST finding 225 was (fixed) |
| Messages between apps | Not built | Nothing delivers them (docs/NOT-WIRED.md) |
| Claims on unique values | Not shown | Coded on main. Not shown on a node, and the suite's judge of S-COMMIT-04 claims nothing yet (docs/DST-CLAIMS.md) |
| Outside calls, after the commit and to declared destinations only | In part | `44-serve-outside` (a refusal), `44-declared-destinations`. A service's reply on a node: not shown. A queued call that ended unsent is fixed (DST finding 211). A resend begun past the time its target keeps keys is no longer sent (finding 228, `c5b29c386`): storm seeds 4 and 55 fail before the fix and pass after it, on ws-5. Since `ba33aad73` the storm's judge holds every attempt past the first to that window, counted from the effect's first ask: on `b6171eaa8`'s code with 228's fix taken out (a scratch build, never pushed), storm seed 55 breaks on it at transition 56929, and with the fix in, seeds 4, 45, 55, 94, 107 and 142 pass and 156 fails on the audit's floor as before (300 s a seed, ws-3). Left open: the window is counted on commit times, so a holder whose clock is behind or ahead of the asker's can still send late (finding 228's open edge, and finding 236, which has no fix on main yet) |
| Keys sent only where their destination declares | Works | `44-key-places`. UniKon, the laptop count at `a1a013eeb`: of the two apps given test key values, no file in the bucket or the vault store held one |
| The vault: sealed, versioned keys over HTTP | Works | `44-vault-runs`, `44-serve-calls-https` |
| A nonce seals under a key once | Works in the simulator | DST finding 233, fixed at `918d8fba9`: a node's vault keys and nonces, its request nonces and its backoff jitter are keyed on a number each life of the node draws from this host's randomness as it boots (rustls's provider, as its TLS draws its own: `temper_egress::vault::drawn_on_this_host`, since `a6735953f` and `19355c0d3`, on main since `db6043ed8`), not on its boot's wall ms. The written schedule `a_life_begun_where_its_last_life_began` boots a node twice at one wall ms: seeds 2 and 3 break `a_nonce_seals_under_a_key_once` at `97187c84e` and pass at `00d3c21d1` (ws-3, ws-4), and its plant breaks it on every seed of 0–15 at `5068c5c26`. Read, not run: the simulator gives each life its number from the seed, so no scenario shows serve's own draw, and a process resumed twice from one snapshot would repeat its draws. `46-limits` went red at `d663ceb1a` on the fix's own line (a bare 8 in temper-egress's vault.rs, from `a6735953f`), and `43-no-issuer`, red at `9bea4a197` while serve drew through temper_sdk, passes at `d663ceb1a` |

## 6. Several nodes, and faults

| Capability | State | Evidence |
|---|---|---|
| Two nodes on one bucket, both restarted | Works without faults | `44-serve-two-nodes` |
| temperd's host facts: one handler at a time, all-or-nothing writes, restores, takeover | Not shown | The conformance kit was retired, since it ran a stand-in actor (docs/DST-CLAIMS.md, S-LOG-06) |
| A changed byte on a node's disk is caught, and the actor restored from the bucket | In part | DST finding 6, fixed in safe Rust in the vendored storage (decision 216), on main since `6c4355918`, with follow-ups at `ffe4c5155` (on main at `1a6d924ae`). The storm of every invariant draws no `DiskCorrupted`, so it doesn't show it: at `5047db482` against main `1c563c3e3`, storm-compare gives 146 the same and none different, 6 past the 300 s bound at both. The commits storm, on main since `32cc28d58`, draws it with the disk's faults (decision 209): at its tip `91537d884`, with the fix in, seeds 0–63, 300 s each, on ws-5, 61 pass, and seeds 30, 48 and 50 fail `a_log_has_no_gap` at the run's end, on a copy a fault changed that its node never read again, held for Sesh (the build records' run/held-for-sesh.md, 14 Nov, 11:33 AM, and run/logs/storms/7a-final-91537d884-64.log). Without the fix, at 7a's earlier tip `f74a6b292`, 19 of 64 passed (ws-8) |
| The barrier: a change counts once every node has it | Not built | Until then, a node decides a caller's request under the grants and the tenant's platform log it last heard for at most 10 s, on its own monotonic clock, counted from the ask its adopted answer answered (S-POLICY-04; decisions 178, 200, 210; DST finding 209). 209's two cut-off schedules break at seeds 3 and 6 on main's code (`07560bd10`, ws-2) and pass at the fix (`1881db74f` and `e6c227a86`, ws-10) |
| The whole system under faults | Not shown | Since decision 207 the storm installs its apps with the seed's faults held, then starts them before its first step, and since `3a42444d0` and `1a9447fd8` nothing but the install path's requests enters a node while they are held, by any of the five ways a request enters one, each refusing in its own words. Storm seeds 0–63 at main `1c563c3e3`: 39 pass and 25 hold no receipt for the end audit to judge (receipts: 0, so its floor of one fails), and none fails another way (ws-4 and ws-10). The same 64 outcomes at `e2bdb4cd8` (ws-9), at `fd2e40ce8` in two runs of 900 s a seed (ws-4, ws-10), and at `6aed70e81`, the judges' speed cuts, on main since `613e1487a` (ws-4, ws-10). Before, at setup-first's `3108a7723` (ws-2), 37 passed, 26 held no receipt and 1 failed another way. Since `13c57ea68` a node's clock that the Takeover fault creeps ahead goes at most 22,000 ms ahead (`WIDEST_CREEP_MS`), so no two nodes' clocks are further apart than SPEC's stated skew of 30,000 ms: storm seeds 0–63 with and without the cap, 39 pass and 25 hold no receipt at each, seed 2 moving from a pass to no receipt and seed 47 the other way (ws-7; the build records' run/logs/finding-236/). Storm seed 5 passes since the suite's front counts an ask's time from when the door hands it to its actor, as serve does (`d4a0fd707`, on main since `c55ec46ca`). The price of installing with the faults held: less of each run is under faults, and CrashInCommit lands on 3 seeds where it landed on 25, Takeover on 44 where it landed on 51. In the background checks' 60-dst at `d663ceb1a` (ws-1), the storm passes 7 of the 14 seeds it runs (0–3, 5, 38 and 55), and the other 7 (9, 10, 13, 22, 33, 34, 61) hold no receipt for the end audit; of the 10 written schedules, each fails seeds 0–2 having tested nothing (its setup installed nothing under its faults, or no try placed its race), but for the life schedule's seed 2, which passes; and the model-trace replay passes. A second storm, the commits and logs storm (`commits_and_logs_hold_through_a_storm`, decision 208's first), is on main since `32cc28d58`: it draws disk corruption with the disk's faults, sets up before its faults, and its quiet phase asks again each move whose caller was told nothing. At `91537d884` (ws-5), 61 of seeds 0–63 pass (section 6's finding 6 row), and 15 of its 16 reach floors hold; the one that doesn't, `a_read_holds_its_log_at_its_position`, judged no read on any seed, as the counter's policy refuses every read. Plants on its 61 clean seeds there: S-COMMIT-02's key conflict that commits anyway broke 33 (`a_repeat_gets_its_first_receipt` first on 32), S-COMMIT-03's key reused with other params 48 (that judge first on 30, the audit on 18), S-DOOR-03's vault draws alike 18 (`a_nonce_seals_under_a_key_once` first on each), and S-COMMIT-02's failed listing none, which is not traced |

## 7. Tenants and sign-in

The platform makes tenants, and each binds the issuers it accepts. A caller signs in with an ES256 token from a bound issuer; v2 verifies it and issues none (`43-no-issuer`). Policy is Cedar.

| Capability | State | Evidence |
|---|---|---|
| A token acts only in its issuer's tenant | In part | `44-serve-runs`. In the suite: not covered yet (docs/DST-CLAIMS.md, S-AUTH-02) |
| Roles given and taken through the grants routes, decided by Cedar | Works | `44-serve-runs` (also after a restart), `49-no-raising` |
| All state keyed by tenant and app | Works | `48-scope`. Its red, an `Arc` sharing a trait object in `temper-io`'s listener, is fixed at `683cbcf57` (on main since `90755d3a2`): red then green in one log on ws-9 (run/logs/reds-215/48-scope-683cbcf57.log) |

## 8. API and CLI

| Capability | State | Evidence |
|---|---|---|
| Moves at `<Set>('<id>')/App.<Action>`, reads by key, platform routes, typed refusals | Works | `44-serve-runs`, `44-serve-status-tenant`, docs/FIRST-RUN.md |
| OData `$filter`, `$orderby`, `$top`, `$expand` | Not shown | Coded. The two scenarios that used them were retired with the older scenarios |
| `temper-v2`, the repo's tool | In part | The background checks run `check` and `dst`. `70-plants`, which runs `plant`, is red (continuous, at `e58e930bb`). Since `a6df58a16`, `plant` keeps a storm plant's clean answers by commit and scenarios binary: two calls of S-LOG-02's plant on ws-4, with a seed's bound cut to 3 minutes on scratch commits, ran seeds 2–5, 7 and 8 again on the second call with main's tool, and no seed with this one |
| Setting up a machine for admission and the checks | In part | `tools/setup/setup.sh` installs the pinned tools from their public sources (`58f5a3929`). docs/SETUP.md says it ran on 14 November in a new, empty home on a workspace it doesn't name, every tool at its pinned bytes; no check runs it. The pinned TLC has no public source now: the workspaces' jar came from the build's laptop, and it is kept off GitHub (decision 218 (e), `08325faba`). SPEC.md and DECISIONS.md are at the root since `e2c3df0be`, copied whole from the build records (decision 218) |
| A CLI for users and authors; inbound TLS | Not built | Callers use plain HTTP (`44-listener`) |

## 9. The deterministic simulator

`temper-sim` runs v2's production code on temperd's engine, with a simulated bucket, disk, network and clock, under one seed. Read, not run, at main: its suite's storm draws 3–5 nodes, installs 6 apps, draws 26 fault kinds and the outside world's failures (disk corruption is off), and holds every step to 31 invariants; the commits storm, since `32cc28d58`, draws disk corruption too. Since `137155c56` (decision 208) the storm is data, each judge hears each commit once, and the judges read each log a step changed from its node. Since `1c563c3e3` (decision 217) a judge reads a node's log as an observer of its disk, outside every connection the node has, so its read counts no disk read, takes no fault and moves no page of SQLite's shared cache: storm-compare of `9e5a7ea1b` against `ad6cde0d8`, 139 the same in exit, trace hash and judged lines, none different, 5 past the bound at both (ws-4, ws-10), and each of the plants run there caught on the same seeds at both.

| Capability | State | Evidence |
|---|---|---|
| Runs production code | Works, with differences | `47-sim-runs-production`. Read, not run: unlike a node, the simulator gives each life of a node the number its nonces, vault values and jitter are drawn under from the seed, where a node draws it from its host's randomness as it boots (DST-FINDINGS 233), and asks for grants before every door ask. No suite file runs the listener or HTTP parsing |
| One seed gives one trace | In part | `60-dst` runs each scenario's seeds 0–2 and each seed scenarios/suite/RED.md names, the first and each RED.md seed twice, and at `d663ceb1a` no two runs of a seed differed. Red (heavy): `47-determinism`, the linter that keeps outside values out of the code a run reaches. It printed 163 findings at `b7451d1f2`, 113 at `d72520d1d` and 115 at `918d8fba9`, 78 of those from its structure lints; the two more at `918d8fba9` are serve's life drawn through temper_sdk, which `a6735953f` and `19355c0d3` take out, after that run. A thread-local cache of names the speed stream made (`aea3dc9ec`) was taken back out (`6aed70e81`), as this linter refuses a thread-local's reads in the simulator and the scenarios. What is left needs the linter's lists changed, which waits for Sesh |
| The storm runs faster, judging the same | Works | Storm seeds 0–63, the seeds' times summed on 4-core slots, each run against its base in one run with every seed's exit, trace hash and judged lines compared: 2,716 s at `58f5a3929` and 1,351 s at `ad6cde0d8`, the judges' first cuts (ws-10); 1,522 s at `1c563c3e3` and 918 s at `6aed70e81`, a look reading each log once (on main since `613e1487a`; 146 the same, none different, 6 past the 300 s bound at both; ws-4, ws-10); and 1,011 s at `613e1487a` and 972 s at `8c10ab55d`, each name's runtime form kept for the run (on main since `f47918ea0`; 146 the same, none different, 6 past the bound at both; ws-4, ws-10). Sums from two runs differ with the machines' load, as 613e1487a's two show. At opt-level 0, which a scenario run no longer takes, the same seeds give the same outcomes and take 4.46 times as long: `fd2e40ce8` at both levels, 900 s a seed, 139 the same, none different, 4.34 times on storm seeds 0–63 (ws-4, ws-10; the build records' run/unit-notes/speed-handoff.md). `60-no-phase-without-faults`' runtime canary step keeps its trees warm since `fd2e40ce8`: 567 s cold and 143 s warm on ws-4, where main's script took 1,295 s cold, with the same three canaries caught on the same lines. Not cut yet: `70-plants`, whose continuous runs take 4,702 to 12,717 s (ws-6) |
| The storm's invariants | Not shown | Section 6 |
| The older scenarios | Retired | Decision 204 (a). In the per-commit run at `12d937200` on ws-1, 325 of the 450 had a red seed. docs/DST-CLAIMS.md replaces them |
| The promises it holds | In part | docs/DST-CLAIMS.md (read, not run): of 71, 1 covered, 6 partly, 64 not yet, 33 of those judged only by the retired scenarios |
| Finding bugs in v2's code and the pinned runtime | In part | docs/DST-FINDINGS.md, Part 1, read, and nothing run again for this: its table counts 116 of its 118 bugs, of which today's suite found 6, retired scenarios on production code under the fault the bug needed 13 (drawn from the seed 11, placed by the script 2), retired scenarios and checks that needed no fault 34, a stand-in or a parallel implementation 9, and use, other checks, the model checker, reviews and audits 54. The two after the table: 209 was found by reading, and 228 by the storm with its setup before its faults |

## 10. Models and proofs

| Capability | State | Evidence |
|---|---|---|
| Stateright models, searched in full at fixed sizes | Works | `73` and `76` (kept from `814b750dc`), `75` (kept from `d5e361552`), `79`. Read, not run: some sizes the checks pin miss what a model claims (docs/MODELS.md) |
| A Verus proof of the protocol's safety core, for any size | In part | `74` and `78` (kept from `403985be2`), `77` (kept from `ba33aad73`), over a hand-written model, not the Rust. Not the barrier, message order (M-2) or liveness |
| Verus in the core crates | In part | `49-core-proofs` is red at `918d8fba9` (heavy, ws-6, 1,240 s): "Verus on temper-quint-parser was stopped by the hang guard at 900 s, with no verdict". Since `23956c7e9` a stop by that guard says so and exits 2, where before it read as the proof failing. That proof passes, 612 verified and 0 errors, in 1,132 s on ws-9 at load 30 to 50 (its stream's run at `d5e361552`), and the check passed at `8a06974f4` (heavy, ws-6, 996 s), so whether it answers turns on the machine's load; the 900 s waits for Sesh. 36 of about 1,070 kernel functions are in Verus (a count, docs/MODELS.md), and the commit path isn't proved. No planted bug has yet made a core proof fail |
| Lean | In part | `49-lean-checker`: the checker's rules. `49-lean-explorer` (kept from `814b750dc`): the safety search only. `49-lean-translation` (heavy, kept from `d72520d1d`): 4 rule forms, not tied to the Rust question builder |
| The program checked against the protocol | In part | `72-trace-check-against-the-model`: its protocol copy agrees with the log model over 600 walks. It runs the storm's host steps through the trace check, and is red because storm seed 61 fails first, so the trace check gave no answer. Its QA half replays two hand-written logs. `71-trace-check-canaries` passes (heavy), holding only the two canaries on 72's walk, so nothing now shows that each of the trace check's guards can fail |
| Liveness over whole runs | Not built | Read, not run: checked only where nothing is left to do. App liveness proofs assume the kernel's own (timers fire, follow-ons and outside calls end), and no check holds that over runs |

docs/MODELS.md says what each model and proof states, checks and leaves out, and which are needed and not built.

## 11. UniKon

The newest count is the laptop's run at main `a1a013eeb`, from about 8:11 to 8:33 am New York on 14 November (run/first-run-ports/unikon-count/a1a013eeb/ in the build records). Module review in it is the stand-in.

| Capability | State | Evidence |
|---|---|---|
| Apps admitted, deployed and answering | 40 of 44 | Through the front: 877 of 958 tried moves passed, and all 40 read the same after `kill -9` and a restart. The same 40 as at `3fe8d0c2a`, none lost or new |
| Apps with modules | 13 of the 40 | A 14th, xb7666ba9e37, is refused at admission: all 7 of its rules are rejected-false, since its receiver refuses a send that v1 drops, which waits for journal-only sends (SPEC S-WORK-12; decision 211) |
| The other 3 | Not yet | The port generator refuses them: x52dc78acb7e reads its siblings and its own type by fields, which needs reference fields typed as ids; xfe755d6ca15 also waits for journal-only sends; xb4402594894 has 432 places of 40 kinds to port |

## 12. Not built yet

| What | Evidence |
|---|---|
| A tool for authors to write a spec's generated part | `temper-bundle` is not on main (docs/NOT-WIRED.md) |
| A release | None made. `84-release-integrity` (what ships is what was built and tested) passes (heavy, 632 s) |
| A latency ratchet for the 50 ms p99 target; a parity tool against v1 | No check runs either |
| Other checks red | After each landing, at `d663ceb1a`: `46-limits` (section 5), `60-dst` (section 6), `72-trace-check-against-the-model` (section 10) and `85-suite-verdicts-are-admissions` (section 2). Heavy, at `918d8fba9`: `45-app-input` (one line: temper-kernel's `written_under` drops a store failure with ok, a design item for the ActorMachine seam), `47-determinism` (section 9), `49-bundle-hash` (temper-policy builds the built-in policy statements, which must come only from an admitted bundle), `49-core-proofs` (section 10), `49-one-owner` (section 1), and `49-a-fire-applies-once`, `49-log-checked-at-its-position`, `49-messages-between-actors` and `49-one-timer-kind` (section 5). Continuous, at `e58e930bb`: `61-no-unrun-code` (every kernel function runs in a check), `70-plants`, and the further and new seeds. Passing again since the last refresh of this page: `44-admission-no-modes`, `48-scope`, `49-kernel-generic` and `49-no-waits-in-a-step` (fixed in `90755d3a2`, each red then green on ws-9), `43-no-issuer`, and `60-no-phase-without-faults` (`d663ceb1a`, ws-1, 701 s, its runtime canaries included) |

## How it fits with Temper v1

v2 is an experiment toward the guarantees v1 sets out, with v1's concepts: an actor per entity, transition tables, Cedar, an OData subset. It runs on temperd: upstream main, vendored in `vendor/temperd` with the patches its `VENDORED.md` lists. It was written to replace `nerdsane/temper`, the public line UniKon runs on, not `upstream/temper`. Its choices, offered for discussion:
- one Quint file per app;
- a rule across records is covered at install, by an entity group, a claim or a proof, or the app is refused;
- admission refuses rather than warns, with no switch to turn that off;
- one step function for the runtime, the simulator, the explorer and the prover;
- long work in workflow records, with no replay.
