# What ties the trace check to the models

`crates/temper-sim/src/protocol.rs` is a copy of the protocol in the words of the program's steps. This keeps it from drifting from the model. It is not a scenario and proves nothing about the program: it holds one description to the other.

`checks/72-trace-check-against-the-model` builds `src/main.rs`, which compiles three things together: the log model's own `model.rs` and `props.rs` under `models/kernel/stateright/log/`, and the trace check's `protocol.rs`. Nothing is copied. It takes seeded walks of the model, and at each state it asks both for every step:

- **What the model allows, the copy must allow.** Each model step becomes the protocol steps it stands for, and the copy must take them all.
- **What the model forbids, the copy must refuse, on the steps they share.** A `StoreReceive` that does not fill its area's next spot, whether it is past that spot or has been filled, a `Recheck` of a write that is not stored or under an epoch that has moved on, a reply through the recheck on a replaced holder, and a load or a request on a node the model has as a follower.

A change to the model's guards that the copy does not make fails the check, and so does a change to the copy. If the model's types or step names change, the walk stops compiling, and a check that cannot run has failed.

## What it does not reach

- **Where the program does more than the model's one write in flight.** The model has one write in flight. The runtime pipelines commits, starts handlers once it has loaded rather than once the first snapshot is stored, and may reopen its own copy. The copy allows these on purpose (the trace check's README, retired by decision 204 (a), says so: `git show 12d937200:scenarios/sim/trace_check/README.md`), so a model step forbidden only because of them is not asked about.
- **`Unload` and `Load`.** The model unloads an actor and keeps its epoch. The runtime's eviction and reclaim raise it, so the two do not line up step for step, and the walks run with no unloads.
- **Timers, messages, claims, calls and the barrier.** Their models are not walked: the copy judges no step of theirs but `G-CONFIRMED`, `G-LIVE` and `G-DUE`, which are not tied to the timers or messages models by this.

`replay <file>` reads a log of protocol steps, as `protocol_log.rs` writes them, and replays it through the same copy. That is the way in for the logs QA runs write on a live cluster. No live cluster writes one yet.
