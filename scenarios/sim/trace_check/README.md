# The trace check (C-11)

Every run of the simulator is replayed through a runnable copy of the protocol, step by step. A step the design does not allow fails the run, with its seed, and the seed replays it. No scenario can leave it out, because the check sits in `Sim::take`, the one path every step of a run goes through. It judges a step before anything else can fail the run, so a bug the runtime's own audits would also catch still shows here.

- `crates/temper-sim/src/protocol.rs` is the copy of the protocol. It only judges a recorded sequence of steps. It decides nothing, computes no reply or record, and the program never reads it.
- `crates/temper-sim/src/recording.rs` turns what the program did into those steps. What the store did it reads from the store: a landed write is an object in the bucket that was not there before, and a read's finding is the record there at that moment. What a run did it reads from the executor's reports as they reach the engine. What a caller hears it reads from the router, where the caller hears it.
- `crates/temper-sim/src/protocol_log.rs` writes a step as a line of text and reads it back, so a log can be replayed through the same copy.
- `models/trace-tie` compiles the copy with the log model's own source, and walks the model, holding the copy to it both ways.

What keeps it honest:

| What | Shows that | Runs |
|---|---|---|
| `planted_step_fails_the_run` | Every guard holds. A real run gets a plant on actors its load never touches: every step but the last must pass, and the last must be refused, by the rule named. | `checks/60-dst` |
| `every_protocol_step_is_judged` | A real load under every fault breaks no rule, and brings each fact each way it can arrive. A rule resting on a fact that never arrives, or on a forged one, fails here. | `checks/60-dst` |
| `rare_steps_are_judged` | The program, taken on purpose through what a load rarely reaches (a reused copy, a handoff, a late file, a sibling far ahead, a caller on another node whose frame arrives twice), breaks no rule and brings those facts. | `checks/60-dst` |
| `a_log_replays_as_the_run_did` | A real run's steps, as lines, replay to the same counts through a fresh copy, and the same log with a fact taken out is refused. | `checks/60-dst` |
| `guard-canaries/trace-check/*.patch` | Real bugs in production code fail through the trace check by the rule named, and each way of loosening a rule, keeping less state or forging a fact fails a scenario. | `checks/71` |
| The sweeps in `checks/71` | Each guard in `protocol.rs` turned off in turn fails `planted_step_fails_the_run`, and each fact taken away in turn fails a scenario. Guards added later are swept with nothing to write. | `checks/71` |
| `models/trace-tie` | What the log model allows the copy allows, and what the model forbids on the steps they share the copy refuses. | `checks/72` |

## What it judges now

The fence at the reply (`FENCE = RecheckOwnerBeforeReply`) is the case, as in SPEC. Names are those of `models/kernel/kernel-protocol.md`.

| Protocol step | Where the fact comes from | What must hold |
|---|---|---|
| `Crash(n)` | a node going down, by whichever step, or a process that stopped | wipes what the node held, and whatever was leaving it |
| The store's half of `Acquire` | the bucket's owner record changed under a `Put` | G-BUMP: a claim moves the epoch on by exactly one, and a write that names no owner leaves it alone |
| The node's half of `Acquire` | ownership's `Restore` | SC-1: the store granted this epoch to this holder |
| `Recover(n, a)` | storage's `Installed`, with its plan | SC-1(b). G-LOAD: from an area with a stored first file, none older than the newest when the claim was won, through every file it held then and no file it does not hold. A reused copy only if this holder closed the hold just before it |
| `Request`, `StartFire` | `Work::Start`, `Work::StartTimer`, `Work::StartLibrary` | `Serving`: this node holds the actor under this hold, and has loaded it, with no other run open. S-COMMIT-01: the database shows what the last commit left |
| A timer's fire | the row in the run's own transaction as it began, and the timer that run took | G-LIVE: a row held it. G-DUE: the clock reached its deadline |
| The commit | the database through its own connection, just before and just after the commit job | S-COMMIT-01: the commit leaves what the run wrote, and nothing else |
| `stage` | `Held`, with the executor's report of its commit and its sends | `Serving`: one record out of one open run, on a node that holds the actor. G-ACK: a ticket is used once |
| `stage`, of a file | storage's `Built` | SC-1(b). G-POS: the next position. SNAP-FIRST: the first is a snapshot |
| `stage`, naming a file | storage's `Bound` | G-ACK: the outcome is waiting, and the file was built and holds its commit |
| `StoreReceive` | a file's key in the bucket that was not there before, and what its pages hold | SC-1(b): the area's epoch was granted to the sender. G-ACK: it built that file. G-POS: the next position. The snapshot flag is as built, and the commit its pages hold is the one the program said |
| The program's `Durable` | storage's `Durable` | G-ACK: the store holds every file through that one |
| The read in `Recheck` | a `Get` of an owner record reaching the bucket | what it found is what the store holds |
| `Recheck(n, a, p)` | ownership's `Release` | G-RECHECK: this holder's own read, of this actor's record, found this holder at this epoch; the node still holds the actor; the check lets something go; the store held each outcome's file before the read reached it. G-ACK: each outcome was waiting |
| `confirmed`, an answer | `Reply`, except a typed unknown | G-ACK: its outcome passed a `Recheck` on this transition, and this is its one answer |
| `confirmed`, a message | `Deliver`, by its target and id | G-CONFIRMED: the record that sent it passed a `Recheck` on this transition, and it has not left already |
| What a caller hears | `Output::Respond`, `Output::Finish`, `Output::DeliveryEnded`, with a reply or a handler's error | G-ACK: those words passed on this node on this transition, once. Or, for an answer that crossed the network, its stream carried those words |
| `Unload(n, a)` | ownership's `Unload`, `Evicted`, `HandedOff` | wipes the node's hold on the actor, and whatever of it was leaving |

## What it does not judge yet

Nothing here is claimed. Each waits on the unit that builds it.

- **Everything about a record.** `valid` and `fold`, one commit per move beyond S-COMMIT-01 above, G-DEDUP, G-FP, G-FRESH, G-CP, G-WAKE, and `Request`'s answers (receipt, conflict, refused). The kernel's commit path does not exist yet, so the step `temper-sim` sees is a run of any actor, not a move.
- **Messages:** `Deliver`, `Receive`, `ReceiveReply`, `EndUnknown`, G-ORDER, G-MDEDUP, G-STALE, G-SCHEMA. Those are the kernel's, on top of the host. Only the runtime's send leaving is judged, as G-CONFIRMED, and what its caller hears.
- **Claims** (4.4), **the control actor, the barrier and leases** (4.5, G-LEASE among them), **outside calls** (4.6), and **`Snapshot`, `Ship` and `Compact`** (4.7, G-SNAPCOVER). The runtime deletes no file behind a snapshot yet, so nothing happens there to judge.
- **Which caller an answer belongs to, and what it says.** An answer is judged by its words and the node and stream it went through. That the words are this run's, and reach the caller whose message ran, is not tied to the run: `all_or_nothing` and the scenarios with a caller hold that.
- **A refused message that had run.** A refusal says no handler ran, and the sender may send it again. The check does not judge this: `replaced_holder_reply_and_sends_never_leave` does.
- **Timers beyond G-LIVE and G-DUE.** That a timer is delivered while set, and its give-up, are liveness, and stay with the conformance kit. Which fire applies once is the kernel's.
- **QA's logs.** C-11 asks for the logs QA runs write on a live cluster to be checked too. A log can be replayed (`trace-tie replay <file>`) and that replay is held by `a_log_replays_as_the_run_did` and `checks/72`, but no live cluster writes one yet, and nothing in the checks reads one. Whatever writes them must take the store's steps from the store, as the recording does here, or the rules rest on the program's word.
- **A fact forged with nothing to contradict it.** The recording's facts are checked against each other and the store wherever there is a second source. Where there is none (a timer row's deadline, a commit's digests, which later file a reply is tied to), a forged value passes on a clean tree, and it is the real bug in `guard-canaries/trace-check/` for that rule that then goes uncaught and fails `checks/71`. `Serving`'s one run and G-LIVE have no such real bug yet, only their plants and the sweep.
- **That the copy matches every model.** `models/trace-tie` ties it to the log model, for the steps they share, on seeded walks: that is checked, and not proved. Its README says what it leaves out. The other models are not walked. What this copy adds beyond the log model (`Serving`'s one run, S-COMMIT-01, G-LIVE and G-DUE, what a caller hears) has only its plants and its canaries behind it.
- **C-11's row.** Its route is `proven`, and the rest of that route is the models' own checks and the Verus proof over the host's facts, which are `kernel-models-on-host`'s. `promises/held.txt` keeps the row unmet until then, whatever this check does.

## Where the program and the protocol's text differ

The check lets these through on purpose. Each is a reading the lead may want to change.

- **Handlers before the first snapshot.** Under `NEW_OWNER_SNAPSHOT = BeforeFirstReply`, `Recover` stays `Recovering` until the new owner's `Snap` is stored and rechecked. The runtime starts handlers as soon as it has loaded the actor, and holds their outcomes behind the same check. The check counts the node as `Holder` once loaded, and holds the promise at the reply instead: the first file is a snapshot, and nothing leaves until its file is stored. The seam's start hook may close this when it is built.
- **A reused local copy.** G-LOAD says from the store, never the disk alone. The runtime reopens its local file after an eviction, when the epoch shows that nobody has claimed since. The check lets a `Reused` load through only when this holder's own hold came just before and it stored everything.
- **Files, not records.** The protocol stages one record at a time. The runtime puts whatever has committed into one file, so G-POS holds for files, and a record's outcome names the first file that holds its commit.
- **Pipelined writes.** The log model has one write in flight. The runtime lets the next run start while a file is on its way, so only one run at a time is judged.
- **G-LEASE.** `barrier_can_tell_a_node_can_no_longer_reply` is known failing: a node answers after its lease has run out. Judging G-LEASE today would fail every run with a stalled holder, so that fact stays with the conformance kit until someone rules on it.

## Adding a step

No existing scenario or check needs an edit, so adding a step needs no one's approval beyond what the files it touches ask for, as long as its scenario comes in a directory of its own.

1. In `protocol.rs`: a variant of `ProtocolStep`, its fact in `fact()` and in `FACTS_OF_THE_LOAD` or `FACTS_OF_THE_SCRIPT`, and one function with its guards, each through `when!` or `refuse!`. `checks/71` sweeps them with nothing to write.
2. In `protocol_log.rs`: one arm in `line_of` and one in `step_of`.
3. In `recording.rs`: one line, from what the store or the program did to the step. Read the store, not the program's word about it, wherever the store shows it.
4. A new scenario with a table of `Plant`s, at least one for each guard, run by `trace_check::every_plant_caught`, in a directory of its own with its `RED.md`, and a line for it in `crates/temper-scenarios/src/main.rs`. Every step of a plant but its last must be legal.
5. If the mixed load does not reach the step, extend `MixedLoad` in `crates/temper-scenarios/src/trace_check.rs`, or take the program there in a script. `every_protocol_step_is_judged` and `rare_steps_are_judged` fail until a real run does.
6. If a model has this step, add it to the walk in `models/trace-tie/src/main.rs`.
