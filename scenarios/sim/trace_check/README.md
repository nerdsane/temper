# The trace check (C-11)

Every run of the simulator is replayed through a runnable copy of the protocol, step by step. A step the design does not allow fails the run, with its seed, and the seed replays it. No scenario can leave it out, because the check sits in `Sim::take`, the one path every step of a run goes through.

- `crates/temper-sim/src/protocol.rs` is the copy of the protocol. It only judges a recorded sequence of steps. It decides nothing, computes no reply or record, and the program never reads it.
- `crates/temper-sim/src/recording.rs` turns what the production nodes said, and what the store holds, into those steps.
- `planted_step_fails_the_run` plants a step the design does not allow into a real run's recording, one for each guard. The run must fail by that guard's name.
- `every_protocol_step_is_judged` runs a real load under every fault with nothing planted. It must find nothing illegal, and real runs must reach every step, so no rule is about nothing.
- `guard-canaries/trace-check/` holds real bugs in production code, and ways for the check itself to go soft. `checks/71-trace-check-canaries` applies each one on every gate run, and the named scenario must fail saying what the patch's header says.

## What it judges now

The fence at the reply (`FENCE = RecheckOwnerBeforeReply`) is the case, as in SPEC. Names are those of `models/kernel/kernel-protocol.md`.

| Protocol step | What the program said | What must hold |
|---|---|---|
| `Crash(n)` | a crash, a power loss, a crash in a commit, or a process that stopped | wipes what the node held |
| `Acquire(n, a)` | ownership's `Restore` | G-BUMP: the store shows that epoch, and its epoch never goes back. SC-1: one grantee per epoch |
| `Recover(n, a)` | storage's `Installed` | SC-1(b): the hold was granted. G-LOAD: the restore starts no older than the newest first snapshot known stored |
| `Request`, `StartFire` | `Work::Start`, `Work::StartTimer`, `Work::StartLibrary` | `Serving`: this node holds the actor under this epoch, and has loaded it |
| `stage` | `Held` | a record comes out of a run |
| `stage`, of a file | storage's `Built` | into its own epoch's area, at the next position (G-POS), the first being a snapshot (SNAP-FIRST) |
| `stage`, naming a file | storage's `Bound` | the outcome is waiting (G-ACK) |
| `StoreReceive` | storage's `Durable` | SC-1(b), and a file that was built (G-ACK) |
| `Recheck(n, a, p)` | a read of the owner record reaching the store, then ownership's `Release` | G-RECHECK: the read found this holder at this epoch, and the store held each outcome's file before the read reached it. G-ACK: each outcome was waiting |
| `confirmed` | `Reply`, except a typed unknown | G-ACK: its outcome passed a `Recheck` |
| `confirmed` | `Deliver` | G-CONFIRMED: a `Recheck` for that actor passed on that transition |
| `Unload(n, a)` | ownership's `Unload`, `Evicted`, `HandedOff` | wipes the node's hold on the actor |

## What it does not judge yet

Nothing here is claimed. Each waits on the unit that builds it.

- **Everything about a record.** `valid` and `fold`, one commit per move, G-DEDUP, G-FP, G-FRESH, G-CP, G-LIVE, G-DUE, and `Request`'s answers (receipt, conflict, refused). The kernel's commit path does not exist yet, so the step `temper-sim` sees is a run of any actor, not a move. SPEC's own plant for this check, a production commit path that writes a timer row after the commit, cannot be planted until then.
- **Messages:** `Deliver`, `Receive`, `ReceiveReply`, `EndUnknown`, G-ORDER, G-MDEDUP, G-STALE, G-SCHEMA. Only the runtime's send leaving is judged, as `confirmed`.
- **Claims** (4.4), **the control actor, the barrier and leases** (4.5, G-LEASE among them), **outside calls** (4.6), and **`Snapshot`, `Ship` and `Compact`** (4.7, G-SNAPCOVER).
- **QA's logs.** C-11 asks for the logs QA runs write on a live cluster to be checked too. The replay has only ever seen the simulator's recording, and no such log exists yet.
- **That this copy matches the models.** It is a copy by hand, with the models' names and the shape of their steps, and it does not call them. Nothing yet fails when a model changes and this does not.
- **One handler at a time per node.** The output does not show every way a run ends, so the check does not track it. The host fact has its own scenario.

## Where the program and the protocol's text differ

The check lets these through on purpose. Each is a reading the lead may want to change.

- **Handlers before the first snapshot.** Under `NEW_OWNER_SNAPSHOT = BeforeFirstReply`, `Recover` stays `Recovering` until the new owner's `Snap` is stored and rechecked. The runtime starts handlers as soon as it has loaded the actor, and holds their outcomes behind the same check. The check counts the node as `Holder` once loaded, and holds the promise at the reply instead: the first file is a snapshot, and nothing leaves until its file is stored. The seam's start hook may close this when it is built.
- **A reused local copy.** G-LOAD says from the store, never the disk alone. The runtime reopens its local file after an eviction, when the epoch shows that nobody has claimed since. The check lets a `reused` load through.
- **Files, not records.** The protocol stages one record at a time. The runtime puts whatever has committed into one file, so G-POS holds for files.
- **G-LEASE.** `barrier_can_tell_a_node_can_no_longer_reply` is known failing: a node answers after its lease has run out. Judging G-LEASE today would fail every run with a stalled holder, so that fact stays with the conformance kit until someone rules on it.

## Adding a step

No existing scenario or check needs an edit, so adding a step needs no one's approval, as long as its scenario comes in a directory of its own.

1. In `protocol.rs`: a variant of `ProtocolStep`, its name in `name()` and `JUDGED`, and one function with its guards.
2. In `recording.rs`: one line, from what the program says to the step.
3. A new scenario with a table of `Plant`s, one for each guard, run by `trace_check::every_plant_caught`, in a directory of its own with its `RED.md`, and a line for it in `crates/temper-scenarios/src/main.rs`.
4. If the mixed load does not reach the step, extend `MixedLoad` in `crates/temper-scenarios/src/trace_check.rs`. `every_protocol_step_is_judged` fails until a real run does.
