# Temper v2 architecture

How the code is laid out, for agents building it. SPEC.md says what v2 promises. This file says where each thing lives. If the two seem to conflict, SPEC wins: stop and return `cannot_as_specified`.

## The idea

Everything that decides anything is a pure step: `(state, input) -> (state, effects)`. No clock, thread, file, socket or random source can compile in that code. Shells only move bytes. The simulator and the release binary run the same steps and differ only in what moves the bytes.

## Layers, top to bottom

| Layer | What it does | Crate |
|---|---|---|
| App | One Quint file plus the Rust modules it names | written by authors |
| Quint skin | Our own parser for the accepted subset. Lowers to the IR. Refuses anything else | `temper-quint` |
| IR | Closed kinds and value types, canonical encoding, content hash. The transition table lives here: per action, its source statuses, guard, effects and follow-ons | `temper-ir` |
| Step | The one interpreter of the table, written once over a value trait. Values for the runtime, simulator and explorer; solver terms for the prover | `temper-step` |
| Checking | Loader checks, explorer, obligation builder, the small proof checker, the verdict | `temper-check` |
| Actor machine | Decide and fold for one actor: commits with keys and receipts, dedup, timers, messages, claims, the calls journal, grants; the kernel-run actors (control, registry, index). Pure over a small transaction interface | `temper-kernel` |
| Host | Runs the actor machine on the runtime: maps its transaction interface onto the runtime's handler context; apps, pointers, node start | `temper-host` |
| Runtime | Ownership, leases, takeover, one handler at a time, SQLite per actor, change files on a bucket, reply gate, messaging, timers, its simulated bucket, disk and network. A pinned copy in `vendor/` | `vendor/temperd` |
| API | Pure request handling: routes, OData subset, tokens, policy request, offered moves, typed refusals. HTTP framing lives in the shell | `temper-api` |
| Door | The one way out: destinations, redirects, secrets, keys | `temper-egress` |
| Modules | The WASM host | `temper-wasm` |
| Policy | Evaluates the IR's typed policy with Cedar | `temper-policy` |
| I/O | The only crate that touches files, environment, processes or clocks | `temper-io` |
| Simulator | Seeded scheduler over the runtime's real engine and its simulated bucket, disk, network and clock. Runs real v2 actors on real nodes | `temper-sim` |
| Serve | The serving binary. Links no solver or verifier | `temper-serve` |
| Admission | The install gate binary. Pipes SMT-LIB text to solvers, runs Verus and rustc | `temper-admission` |

Core crates: `temper-ir`, `temper-step`, `temper-check`, `temper-kernel`, `temper-quint`. They are no_std with alloc, declare no features, and have no dependencies outside the core, so they can be proved with Verus and built for a target with no operating system.

## The seam

The actor machine sees only this: run one request or one due timer in one transaction, with `now`, get, put, delete, list, send, set timer and cancel timer. Everything takes effect together, only if the machine returns Ok. A reply and its sends leave only once durable and only if the holder still owns the actor.

The machine relies on these facts from the host, each with a conformance scenario: one handler at a time per actor; all-or-nothing; every answered write is in every later restore; a replaced holder's work never becomes visible; a timer is delivered at least once while set, even on an unloaded actor, and a give-up is recorded; a lost node's actors with pending work are taken over with nothing else asking.

## Rules that the checks enforce

- Only `temper-step` and the obligation builder in `temper-check` may match on IR kinds.
- Only `temper-egress` depends on an HTTP client, apart from the pinned runtime's own bucket client.
- Only `temper-io` calls files, the environment or processes.
- `temper-serve` links no solver, verifier or module compiler.
- `temper-check` depends on no runtime, store or serving crate.
- Node and the JVM run only in the build and the gate.
- Kernel crates forbid unsafe code and lint suppressions.
- Every limit is one typed value with a unit and a reason.

## Names

Code uses plain words a reader can follow: `store_receive`, `holder_epoch`, `each_message_is_decided_at_most_once`. Where a function implements a protocol step or property, its doc comment names it, so the trace check and a reader can map one to the other. No one-letter types, no opaque abbreviations.
