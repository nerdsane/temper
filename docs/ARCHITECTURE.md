# Temper v2 architecture

How the code is laid out, for agents building it. SPEC.md says what v2 promises. This file says where each thing lives. If the two seem to conflict, SPEC wins: stop and return `cannot_as_specified`.

## The idea

Everything that decides anything is a pure step: `(state, input) -> (state, effects)`. No clock, thread, file, socket or random source can compile in that code. Shells only move bytes. The simulator and the release binary run the same steps and differ only in what moves the bytes.

## Layers, top to bottom

| Layer | What it does | Crate |
|---|---|---|
| App | One Quint file plus the Rust modules it names | written by authors |
| Quint skin | Our own parser for the accepted subset. Lowers to the IR. Refuses anything else | `temper-quint-parser` (text to tree), `temper-quint` (lowering) |
| IR | Closed kinds and value types, canonical encoding, content hash. The transition table lives here: per action, its source statuses, guard, effects and follow-ons | `temper-ir` |
| Step | The one interpreter of the table, written once over a value trait. Values for the runtime, simulator and explorer; solver terms for the prover | `temper-step` |
| Checking | Loader checks, explorer, obligation builder, the small proof checker, the verdict, the policy sheet | `temper-check` |
| Actor machine | Decide and fold for one actor: commits with keys and receipts, dedup, timers, messages, claims, the calls journal, grants; the kernel-run actors (control, registry, index). Pure over a small transaction interface. The log's one schema, sealing and the key table's decisions live here too; a shell moves the table's bytes | `temper-kernel` |
| Host | Runs the actor machine on the runtime: maps its transaction interface onto the runtime's handler context; apps, pointers, node start | `temper-host` |
| Runtime | Ownership, leases, takeover, one handler at a time, SQLite per actor, change files on a bucket, the recheck before each reply leaves, messaging, timers and the pace each app's overdue ones keep on a node, its simulated bucket, disk and network. A pinned copy in `vendor/` | `vendor/temperd` |
| API | Pure request handling: routes, OData subset, tokens, policy request, offered moves, typed refusals. HTTP framing lives in the shell | `temper-api` |
| Egress | Enforces destination and redirect restrictions and sends outbound HTTP requests with the configured credentials | `temper-egress` |
| Modules | The WASM host, with no compiler: it runs what admission compiled, through the one crate that may use `unsafe` to load it, with what both engines share and what a module may import in a crate of its own | `temper-wasm`, `temper-module-load`, `temper-module-engine` |
| Policy | Evaluates the IR's typed policy with Cedar | `temper-policy` |
| I/O | The only crate that touches files, environment, processes or clocks | `temper-io` |
| Simulator | Seeded scheduler over the runtime's production engine and its simulated bucket, disk, network and clock. Runs production v2 actors on production nodes | `temper-sim` |
| Serve | The serving binary. Links no solver or verifier | `temper-serve` |
| Admission | The install checks' binary. Pipes SMT-LIB text to solvers, runs Verus and rustc | `temper-admission` |
| App source | A program outside the node, which no node links: it resolves a ref to one immutable id and the bundle's bytes, and claims their hash, which the bundle route recomputes (decision 190). Its first source is a git directory on disk, read by the git binary | `temper-source` |
| Module compiler | Compiles a module for the engine a node runs it on, a program in a workspace of its own, so no feature in the root workspace can bring a compiler into serving | `tools/module-compile` |

Core crates: `temper-ir`, `temper-step`, `temper-check`, `temper-kernel`, `temper-quint`, `temper-quint-parser`. They are no_std with alloc and declare no features. Beyond each other, a core crate may use only the outside no_std crates on its `uses` line in `checks/crates.txt`. So they can be built for a target with no operating system, and so Verus can read them. Much of them is not proved yet: `checks/49-core-proofs` prints what is not, and `docs/TRUSTED-BASE.md` lists what a proof trusts.

## Following a request

- **App declarations.** Quint's `integrations` lists inbound routes, outbound destinations and secret handles. `temper-quint` lowers these to `App::integrations` in `temper-ir`. The policy sheet lists outbound destinations in `PolicySheet::destinations`.
- **Authentication and authorization.** `temper_kernel::caller::Authenticator` verifies the caller's identity. `temper_kernel::policy::Authorizer` decides what that caller may do or read. `temper-policy` implements it with Cedar.
- **Node requests.** `temper_host::intercept::intercept` can answer a request before activating its actor. `temper_kernel::claims` encodes the actor's name. The simulator handles incoming requests in `temper-sim/src/ingress.rs` and implements `InterceptIo` in `temper-sim/src/egress_io.rs`. Bucket listings use `IoId::Listing`.
- **Outbound calls.** A calling module imports `egress-call` through WIT. `temper_egress::egress::Egress` checks the destination and sends the request. The simulator supplies the network in `temper-sim/src/outside.rs`.

## The seam

The actor machine sees only this, in two parts. The transaction: run one request or one due timer in one transaction, with `now`, `epoch`, get, put, delete, list, send, set timer and cancel timer. A refused request returns Ok and writes nothing of its own; a refused message returns Ok and commits a record holding its key (S-COMMIT-02, S-WORK-05). Err means the machine could not run, and nothing commits. Writes and timers take effect together, only on Ok. A reply leaves only once they are durable and the holder still owns the actor, and a reply the runtime blocks reaches its caller as a typed unknown. Sends leave after that same check and may be lost, so a message's durable copy is in the commit that holds it, and what is pending is what folding the log gives. The node part: lease state and revocation; a start hook that can store the first snapshot, recheck ownership and read the app's pointer from the control actor's holder; membership and placement; drain, and unload or pin; the record of a give-up; the barrier's signal; a lost-ownership signal; and a way for a node-local task to ask an actor it holds through the transaction, which is how outside attempts and calling modules' runs journal and get their go-ahead.

What the machine relies on from the host. None has a conformance scenario now: the kit that held them, `scenarios/host`, was retired with the other old scenarios (decision 204 (a)), and `docs/DST-CLAIMS.md` lists S-LOG-06 as not covered yet. The pinned runtime does not keep four of the facts the seam asks of it yet, each an open finding in `docs/DST-FINDINGS.md`: 3 (the barrier's signal that a node can no longer reply), 4 (the lost-ownership signal), 5 (a start hook that stores the first snapshot) and 6 (answered writes on a disk that returns what no one wrote).

- One handler at a time per node. After a takeover an old handler may still run, but its replies and unconfirmed sends never leave; a copy of a confirmed message, or one attempt already journaled, that passed the check may still leave. Its late writes can be restored in two ways: if the next owner dies before its first snapshot, and, with no failure at all, if a file lands after the claim but before the new owner's listing. The machine must cope with both.
- Writes and timers are all-or-nothing.
- Every answered write is in every later restore, and no restore after a later owner's first snapshot holds what the replaced owner wrote after that snapshot.
- A timer is delivered at least once while set, even on an unloaded actor, and a give-up is recorded.
- A lost node's actors with pending work, idle ones included, are taken over with nothing else asking.
- For one app, a way to tell that every node has adopted a change or can no longer reply for that app's actors.
- The node transport keeps SPEC's mutual TLS, timeouts, caps and versioned protocol (S-CLUSTER-01). No scenario or check holds this yet: the simulator replaces the transport, so it needs a check on a running cluster of nodes, which is not built yet.

The retired kit covered the node part too, but for hearing each commit an actor confirms, a point-in-time read, membership and pin. No conformance scenario holds the node part now, and no covers line names S-LOG-06, but the suite's storm and written schedules run through parts of it: takeovers, a start's wait for its app's grants (`a_start_waits_for_its_apps_grants`), the barrier a deploy asks (`a_deploy_asks_once`) and a new holder's inherited rows (`a_fire_on_the_rows_a_new_holder_inherited`).

## Rules that the checks enforce

- Only `temper-step` and the obligation builder in `temper-check` may interpret IR kinds, computing a next record or an obligation from them. The loader's checks, the encoder, the API generator, the policy sheet and the check generator only read the IR's typed lists. One loader function in `temper-check` calls the skin.
- Only `temper-egress` depends on an HTTP client, apart from the pinned runtime's own bucket client and node transport.
- Only `crates/temper-io/src/net.rs` dials. What takes a connection lives in `crates/temper-io/src/listen.rs`, and what serves calls that and names no socket.
- Only `temper-io` calls files, the environment or processes.
- `temper-serve` links no solver, verifier or module compiler.
- `temper-check` depends on no runtime, store or serving crate.
- Node and the JVM run only in the build and the checks.
- A kernel binary ships only through `checks/release-integrity/release.rs`, which stamps what it was built from into it (`temper_ir::built_from`). No crate reads its commit while compiling.
- Kernel crates, which mean v2's own crates and exclude `vendor/temperd`, forbid unsafe code and lint suppressions, but for the one call in `temper-module-load`, which `checks/49-one-unsafe-call` holds as it is. The pinned runtime is held by C-13 and B-13, and named in C-12's trusted base. The conformance kit that also held it was retired (decision 204 (a)).
- Every limit is one typed value with a unit and a reason.

## Names

Code uses plain words a reader can follow: `store_receive`, `holder_epoch`, `each_message_is_decided_at_most_once`. Where a function implements a protocol step or property, its doc comment names it, so the trace check and a reader can map one to the other. No one-letter types, no opaque abbreviations.
