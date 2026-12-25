# Execution

Execution runs the actors a node owns. It loads an actor when a message needs it, runs one handler at a time, holds each reply until a crash can no longer undo what it shows, and unloads the actor when it goes idle. `models/execution.qnt` and `models/execution_flow.qnt` are the specification, and `scripts/check.sh` runs every gate.

| Crate | Contents |
| --- | --- |
| `crates/execution` | `core.rs`: `Execution::step(now, event) -> Vec<Effect>`, with no I/O, clock reads or tasks. `engine.rs`: `Engine`, which joins `Execution` to `Node` and is the only thing either executor calls. `actor.rs`: `Actor` and `Ctx`, what an actor's author writes against. `run.rs`: the handler future and its panic boundary. |
| `crates/runtime` | The production executor, with real threads, real files and a real store client, any `ObjectStore`. `src/spawn.rs` is the only place that starts a thread or a task. |
| `crates/loopback` | A loopback S3 server around `MemoryBucket`, shared by the S3 contract test and the real-thread test. |
| `crates/dst` | `exec.rs`: the simulator's executor, which polls real handler futures from a seeded schedule. Also the audit, the Quint driver and the journals. |

## How it joins the layers below

`Execution` and `Node` never call each other. `Engine::step` turns each one's output into the other's input, and everything that touches the outside world leaves as an `Output`. A recorded list of inputs replays to the same outputs, so what the simulator covers applies to the code production runs.

| `Node` tells Execution | Execution's event |
| --- | --- |
| The lease is ready | `LeaseReady` |
| Ownership routes the actor elsewhere | `Route` |
| A claim won | `ClaimWon` |
| The first file of a load exists | `Installed` |
| A reply passed its ownership check | `Release` |
| The actor must go | `Unload` |
| The node lost its lease | `Stopped` |
| A final snapshot is stored | `FinalStored` |

| Execution asks `Node` to | Effect |
| --- | --- |
| Claim an actor | `Claim` |
| Hold a reply behind a commit | `Hold` |
| Unload, as an eviction or a handoff | `Close`, `Evict`, `Handoff` |

`Hold` carries a ticket, which is the number `Node` knows a reply by. Execution keeps the reply's bytes and the messages its handler sent. `Node` decides when the ticket may leave, which is once the bucket holds the commit and an ownership check that began after that has passed.

`Engine` has three scheduling rules of its own, because they need both sides' state. A capture runs when an actor has commits no file holds. A checkpoint runs after 1,000 new log frames, or after 60 s for an actor that has gone quiet. A compaction runs when an actor's log is at its limit with no handler running.

## How a message runs

1. A message arrives and waits in the actor's mailbox. A full mailbox refuses it at once.
2. An actor with no activation is claimed, restored, and runs its activation hook, which builds the instance. A node loads 64 actors at once and holds 10,000. The claim, the restore and the start hook each hold one of the 64 places; the activation hook holds none, as a rebuild holds none, because a hook may wait on another actor's load. On 1 December the production node's woken starts held every place while their hooks waited for their app's pointer, and the control actor that pointer comes from queued behind them until the 30 s hook limit cut them off. A full node makes the message wait up to 5 s for room, and at most 1,024 actors may wait.
3. The handler runs. Its database calls and its messages to other actors stay inside one SQLite transaction and one outbox.
4. A handler that returns OK commits. The core makes a ticket holding the reply and the outbox, and the next message may start.
5. A handler that fails rolls back. Its error goes through the gate like a reply, because the text of an error can reveal state, and the instance is rebuilt before the next message.
6. The capturer builds a file and the uploader stores it. An ownership check that began after that passes, and `Release` lets the ticket's reply and sends leave, in the order they were made.
7. After 5 minutes with nothing to do, the actor uploads a final snapshot, unless its newest file is already a stored snapshot of every commit, closes its database and drops its instance.

A fence ends an activation. It comes from a failed check, a lost claim, a storage failure or a lost lease. Held replies and sends fail with an unknown outcome, because the changes may survive. Messages in the mailbox are refused, because no handler ran them, and a sender may send those again. Anything still running stays tracked as leftover work, and the actor cannot reload on this node until the leftover work ends.

### Locks and threads

Each actor has a `Slot` with a writer lock and a capturer lock. Every `Ctx` call takes the writer lock for that call alone, and the guard is not `Send`, so a handler that kept it across an await would not compile. One lock for every call is required, because SQLite can reset the log whenever it writes frames, and a spill of uncommitted pages during a handler writes frames (`walFrames` calls `walRestartLog` in `sqlite3.c`, and the spill path in `pagerStress` reaches it).

The capturer's `acquire` starts its read and copies the log under the writer lock, then parses the copy after the lock is free. `pass` and `release` take no writer lock. `checkpoint` and `compact` hold it for as long as they run.

| Group | Default | Runs |
| --- | --- | --- |
| Core thread | 1 | `Engine::step`, one call at a time. Nothing here blocks. |
| Control runtime | 2 threads | Lease, owner record and check requests, and the tasks that wait for handlers. |
| File runtime | 4 threads | Uploads, downloads and listings of actors' files. |
| Handler pool | 16 threads | Handler and hook futures. |
| Commit lane | 4 threads | Commit and rollback. |
| Restore lane | 4 threads | Install, capture, checkpoint, compaction and closing a database. |

Finding the next timer looks at every actor, so the core thread does it when its queue is empty, and every 50 ms while results keep coming. At most 10,000 messages wait for the core thread. Past that a message is refused with `AtCapacity` at once, because every result queues behind those messages, including the lease's.

## Models

| File | Contents |
| --- | --- |
| `execution.qnt` | Model 1. One node, 3 actors and 5 messages: mailboxes, handlers, the gate, loads, unloads, limits and the log limit. Storage and ownership are abstracted. |
| `execution_flow.qnt` | Model 2. 2 nodes, 2 actors and 4 messages, with each handler sending a message to the other actor. Any node may claim at any moment. |
| `execution_scenarios.qnt`, `execution_flow_scenarios.qnt` | Scripted runs of each design path, each failure and each rule removal. |
| `execution_races.qnt` | Race scripts for TLC to check in every order. |
| `execution_mbt.qnt`, `execution_mbt_scenarios.qnt` | Schedules for Rust to follow. |
| `execution_observations.qnt`, `execution_flow_observations.qnt` | Replay journals of real runs. |

| Script | Check |
| --- | --- |
| `scripts/execution_models.py` | Scenarios, each race under TLC with and without its rule, and an exhaustive search of Model 2. In `check.sh`. |
| `scripts/execution_conformance.py` | Both directions between Rust and the models. In `check.sh`. |
| `scripts/execution_controls.py` | Removes each rule and requires unscripted random search to find the violation. Runs each witness and the unmodified protocol under the same search. Not in `check.sh`. |
| `scripts/execution_refinement.py` | Replays Model 2 runs through `ownership.qnt`. Not in `check.sh`. |
| `scripts/execution_planted_bugs.py` | Plants bugs in scratch copies and records what notices. Not in `check.sh`. |

## Determinism

`cargo determinism check` passes on every crate here with `--all-targets`. `temperd-execution`, `temperd-dst` and `temperd-simdisk` have no opt-outs and do not depend on `temperd-runtime`. `crates/runtime/src/spawn.rs` has two annotated opt-outs, one for a thread and one for a task, and `scripts/check_opt_outs.sh` fails on a third or on one anywhere else. The real-thread test starts its threads through `spawn.rs` and reads the clock through `temper_sdk`, so it needs no opt-outs of its own.

The linter used to list `std::thread::spawn` and `tokio::spawn` only. A compile test showed it caught 3 of 15 ways to start a thread or a task. It now lists all 15, `determinism/linter/tests/ui/concurrency` covers them, and `check.sh` fails if an older install finds fewer on `scripts/spawn_forms`.

## Simulation

`Cluster` runs an `Engine` on each node with real SQLite on `SimDisk`, on one thread. `crates/dst/src/exec.rs` is the executor. Handler futures are real, and each poll is a `Step` drawn from a seed, so a schedule can put any event between any two pieces of work. Beyond storage's steps, a schedule can run a commit or a capture part at a chosen moment, hold a handler's thread, fail a disk call, and fail a hook.

`Audit` reads the client history, applied store operations and what each handler saw, and reads no state of `Execution`. On top of storage's rules, it fails a run on these.

- a message that starts beside a live handler, starts twice, or starts after it was refused
- an instance whose memory differs from saved state when a handler starts
- a reply or an error that was never released, or a message that ends twice
- a ticket that leaves out of order
- a message delivered from a failed handler, or before its handler was released
- a refusal after a handler started

The harness adds three checks of its own, which read the engine's state. A count must stay under the mailbox, load and loaded limits. An actor that left a node must leave nothing behind. After a timer step, a node must not ask for another timer at once.

```sh
temperd-dst soak-execution SEEDS STEPS
temperd-dst replay SCHEDULE.json
```

Each storm seed draws its own configuration, and `Execution::validate` runs on every node after every step, with the cores below it. The code probes of all three cores join the run's coverage, and the test requires the probes no storm takes to equal a written list. See [simulation.md](simulation.md).

`crates/dst/tests/execution.rs` has written schedules for failures F1 to F8 and for the three-message walkthrough. `crates/dst/tests/execution_storm.rs` runs 200 seeds of 1,500 steps with every fault on, ends each with a recovery phase in which every accepted message reaches exactly one outcome, and asserts that 37 named paths are each reached. It also shows that a seed and a saved schedule each replay exactly.

## Model-based tests

Quint picks schedules from Model 1 and the real cluster follows them (`crates/dst/src/execution_mbt.rs`). After each step the driver compares stage, activation, mailbox, the running message, tickets, work in flight, log state, each message's status, and the bucket. A failure writes a schedule that replays its prefix.

```sh
python3 scripts/execution_conformance.py mbt
temperd-dst drive-execution TRACE.itf.json
```

## Trace validation

Real runs write journals of facts (`crates/dst/src/execution_observations.rs`), and the observation models replay them with `checked(fact)`. A journal fails on the first fact the model does not allow or whose values differ.

```sh
python3 scripts/execution_conformance.py journals
temperd-dst capture-execution SEED SCHEDULE.json OBSERVATIONS.json
temperd-dst capture-execution-flow SEED SCHEDULE.json OBSERVATIONS.json
```

Journals cannot express these things, so they lie outside what trace validation checks.

- A handler's writes and sends are reported from its program when it returns.
- Log length in a tour is the model's count of frames, and SQLite's count differs.
- Failed requests and retries do not appear.
- Time jumps happen only when the cluster is quiet, and timers are facts with no clock.
- A rival takes an actor all at once and waits for no restore under way.
- A stopped node's requests make no progress, and a node rejoins only by crash and boot.
- Model 1 has one node. Model 2 has no hooks, loads, limits or closes.
- A commit failure is excluded from the tours, and a stale commit makes no fact.
- An `Unload` from a storage failure is a fact the models reject, so a journal stops there.
- Model 2's restore is atomic, so a journal moves each restore to the moment its last listing page was read. A fenced owner's file can land after that moment.

## Results

Measured on November 5, 2026, with change files in LTX. `scripts/check.sh` exits 0. These results came before each storm seed drew its own configuration. With it, seed 169 found a defect in the ownership core, since fixed. See [simulation.md](simulation.md).

| Check | Result |
| --- | --- |
| Scenarios | 52 in Model 1 and 13 in Model 2 pass. |
| TLC races | 8 scripts, distinct states in brackets, fence during an await (50), ticket added during a check (20), message during closing (7), reload beside leftover work (29), error behind an upload (19), lost claim during a load (9), failed handler beside a capture (4), commits against the log limit (110). No violation. Each reports a violation of its named property with its rule removed. |
| Whole model | Model 2 at 2 epochs: 1,073,842 distinct states, depth 43, no violation, in `check.sh`. At 3 epochs: 77,811,068 distinct states, depth 51, no violation, 6,479 s, by hand, on these same model files. Model 1 has no exhaustive run, because it does not finish. |
| Rule-removal search | 26 of 27 found by unscripted search. The search missed 1 within its limit: `NO_LOG_LIMIT` breaking `logBounded`. The scripted scenarios catch every removal, this one included. |
| Witnesses | 14 of 14 fired under the same search. |
| Unmodified protocol, by search | Model 1: 400 traces of 100 steps on each of 3 seeds, 554 to 582 s each. Model 2: 4,000 traces of 60 steps on each of 3 seeds, 179 to 183 s each. No violation. |
| Replay through `ownership.qnt` | 200 traces, 400 actor replays. Every step accepted. A disagreeing state was rejected. |
| Model-based | 72 traces, 12 of them written schedules, with 4,407 states matched. All 4 false states noticed. |
| Trace validation | 24 journals with 1,507 facts through Model 1, and 24 with 855 through Model 2. All 7 and 4 false journals rejected, and so was a run with forged checks. |
| Storms | 200 seeds of 1,500 steps in `check.sh`, with 37 required paths. Soak: 20,000 seeds of 1,500 steps, 19,392,741 steps, audit clean, every message ended in all 20,000, 829 s. A second soak of 5,000 seeds of 1,000 steps also passed. |
| Real threads | The real-thread test passes in debug and release, including a flood of messages that leaves renewals on time and a killed node that restarts with every answered write. See below for capacity and the log. |

Added on December 2, 2026, after the table above, for the rule that an activation hook holds no load place: the property `hookLeavesLoadRoom` (in `safety`) and its switch `HOOK_HOLDS_PLACE`. `hookLeavesLoadRoomTest` passes, and fails on the model before the rule. `ctlHookHoldsPlaceTest` shows the switch violates the property. The TLC race "activation hook beside a load" reaches 15 distinct states with no violation, and reports a violation of `hookLeavesLoadRoom` with the switch on. Model 1 now has 54 scenarios. This ran with quint 0.33.0 and Apalache 0.62.1, not the pinned 0.33.1 and 0.62.4. The rule-removal search was not rerun with the new row.

Added on December 2, 2026, for two rules about a load with no message (a wake's or a read's), after a review found a restarted node's write and its apps' control actors queued behind thousands of wakes: a load a message asked for goes before every load with none, and a load with no message takes at most all but the last `loading_limit` places, and at least one. Model 1 gains the action `wake` and, in `safety`, `askedLoadHasRoom` (switch `WAKES_TAKE_ALL`) and `messagesLoadFirst` (switch `WAKES_GO_FIRST`). `hookLeavesLoadRoom` is restated against `beginLoad`'s guard, which the old form never read: an actor a message waits for may begin its load whenever fewer than `LOADING_LIMIT` claim or restore and the node has a place. Model 1 has 59 scenarios, all passing, and 30 of 30 rule removals are found by unscripted search, `NO_LOG_LIMIT` among them. 15 of 15 witnesses fire. The TLC races "wakes that take every place" and "a wake ahead of a message" reach 38 distinct states each with no violation, and each reports a violation of its property with its switch on. The protocol search ran 400 traces of 100 steps on each of 3 seeds with no violation. Same tools as above, at v2's commit 5454b5d29. In the core, waiting loads sit in two lines, `asked` and `wakes`. The tests `a_message_s_load_goes_before_wakes_queued_ahead_of_it`, `a_message_for_a_queued_wake_moves_its_load_ahead_of_the_other_wakes` and `wakes_leave_the_last_load_places_to_messages` fail on the core before the change (run with 223395cd6's `core.rs` and `validate.rs` put back: all three red), and all 89 of `temperd-execution`'s tests pass at 90360b38f. `temperd-dst`'s free lane fails the same 5 tests at 90360b38f and at main (d1f3c1dc0), among them `execution_storm` and two wake storms, so whether the new probe `WakeLeftRoom` joins a storm's `NEVER_TAKEN` list was not seen.

Added on December 10, 2026 (v2's own patch, P0-C): a load a request at the node's edge waits on goes before the loads of the nodes' own work. A `Message` carries `live`, set where a caller's ask enters a node (`Node::ask_for_a_request`; its frame carries it as tag 11) and by a start hook's pointer read for a live load, and false for what the nodes do on their own: a handler's sends, an index pass's asks, outside work's asks, wakes. Waiting loads sit in three lines, in the order they load: `Live` (a live message waits), `Asked` (messages wait, none live), `Wake` (none waits). `Live` and `Asked` both have every place, so the room rule is still keyed on a message waiting, and Model 1's `messagesLoadFirst` and `askedLoadHasRoom` hold as they were: the model leaves the order among message loads open, and the core now picks it. `validate` checks no load waits in a later line than its mailbox asks for. On a node whose load places were held by background message loads, a record read at its door waited for every one of them in turn (P0-B: 65 s reads on one app's node, take-up `queued` up to 7,384 ms on `a production node`). `temperd-dst`'s `a_live_load_goes_before_the_nodes_own_work` holds the one load place with a background claim, queues five more background loads and then a live one, and checks the live load is claimed next.

Added the same day, after the review of v2's 2424be4d9, for the room a wake takes: a wake held out of the last places waits in its line with no wait for room, since the node is not full, so it is not refused after `room_wait_ms` and its waits do not count against `room_waiters`; an idle actor is closed for it only when loaded actors number exactly the places wakes may take, where one close frees one; and `has_room` no longer counts queued wakes, since a message's load goes before theirs. Before this, a wake flood pushed `room_waiting` past `room_waiters` on a node that was not full, so once messages filled the last places every new message was refused at once, `has_room` said a node with free places had none, and one wake on a node of 64 places or fewer could close every idle actor and still not load. `askedLoadHasRoom` now also says that no load with no message may begin once `WAKE_PLACES` actors are loaded, whoever holds them. The tests `queued_wakes_leave_room_for_a_message`, `a_wake_held_out_of_the_last_places_has_no_wait_for_room` and `a_wake_closes_no_idle_actor_when_that_frees_no_place_for_it` fail on the core before the change.

### What each limit measured

| What | Measured |
| --- | --- |
| 10,000 loaded actors, debug build | 70,024 files (7.0 per actor), 2,733 MiB resident (279 KiB per actor), 178,806 ms to load, longest core step 54 ms. |
| 10,000 loaded actors, release build | 70,230 files (7.0 per actor), 2,733 MiB resident (279 KiB per actor), 94,110 ms to load, longest core step 25 ms. |
| A file limit of 30,000, the design's number, release build | 4,247 actors loaded. The next message was refused as `Refused(Fenced)`, so a caller hears that the node lost the actor when the node is out of files. This is a limit, and it tells the caller the wrong thing. |
| A call beside a long checkpoint, release build | Slowest call beside 128 MiB checkpoints: 85 ms. |
| An actor whose hook always fails, release build | 20 messages, 20 refused by the failed hook, in 18,210 ms. Each message that arrives starts another attempt, which cost 22 GET, 1 LIST and 59 PUT requests, about 3 PUTs and 1 GET per message. Attempts do not slow down, so a sender that keeps sending keeps paying. |
| A full mailbox, release build | 1,000 messages of 1 KiB: 0 MiB more resident. 1,000 messages of 1 MiB: 2,008 MiB, because the test sends JSON numbers at about 2 bytes per byte. A mailbox's limit counts messages whatever their size, so at this rate 10,000 actors with full mailboxes of 1 MiB messages would need about 19 TiB. A node was not run to that failure. |
| A 240 MiB restore without its downloads, release build | 1,996 ms with repeated value (3 MiB stored) and 2,355 ms with values that do not compress (242 MiB stored). It runs on the restore lane, so it does not hold the core thread. |

Log growth, 6,000 writes at full speed in release. The limit chosen is 1,024 frames, above the 1,000-page checkpoint trigger.

| Limit, frames | 512 B values: peak frames | KiB | Writes/s | 16 KiB values: peak frames | KiB | Writes/s |
| --- | --- | --- | --- | --- | --- | --- |
| none | 7,525 | 30,276 | 2,799 | 9,954 | 40,049 | 886 |
| 65,536 | 7,525 | 30,276 | 2,764 | 9,954 | 40,049 | 811 |
| 16,384 | 7,525 | 30,276 | 2,703 | 9,954 | 40,049 | 877 |
| 4,096 | 4,096 | 16,480 | 2,949 | 4,101 | 16,500 | 928 |
| 1,024 | 1,024 | 4,120 | 3,544 | 1,030 | 4,144 | 1,120 |
| 256 | 260 | 1,046 | 3,519 | 266 | 1,070 | 1,238 |

### Planted bugs

`scripts/execution_planted_bugs.py` plants one bug at a time in a scratch copy and runs each test type regardless of the others. The written column counts failing tests. The storm column is the 200-seed test, and a bug it misses also gets a soak of 1,000 seeds. The model-based column counts failing traces of 42, and the journals column rejected journals of 24. The real-thread test, the opt-out check and the linter run only on the runtime group. A blank cell means that test did not run on that bug. The unchanged code runs first and passes all of them.

| Bug | Group | Written | Storm | Soak | Model-based | Journals | Real threads | Opt-out check | Linter |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A failed handler's changes commit | Rule removals in Rust | 8 | 3 |  | 7 | 0 |  |  |  |
| A handler's error leaves without waiting for durability or a check | Rule removals in Rust | 11 | 3 |  | 13 | 5 |  |  |  |
| An actor with held replies counts as idle | Rule removals in Rust | 2 | 0 | Yes | 12 | 1 |  |  |  |
| An actor with waiting messages counts as idle | Rule removals in Rust | 1 | 0 | 0 | 0 | 0 |  |  |  |
| A refused close still asks for its idle timer | Rule removals in Rust | 1 | 0 | Yes | 0 | 0 |  |  |  |
| A deadline after the return still asks for a timer | Rule removals in Rust | 1 | 3 |  | 0 | 0 |  |  |  |
| A log reset that cannot run yet still asks for a timer | Rule removals in Rust | 0 | 1 |  | 0 | 0 |  |  |  |
| A batch of replies leaves in reverse order | Rule removals in Rust | 1 | 0 | 0 | 0 | 0 |  |  |  |
| A reply that arrives during a check leaves with that check | Rule removals in Rust | 5 | 3 |  | 5 | 0 |  |  |  |
| A handler past its limit that returned OK keeps its sends | Rule removals in Rust | 0 | 1 |  | 0 | 0 |  |  |  |
| A failed handler's actor takes the next message with no rebuild | Rule removals in Rust | 8 | 3 |  | 13 | 1 |  |  |  |
| A node loads past its limit | Rule removals in Rust | 5 | 3 |  | 21 | 9 |  |  |  |
| A node loads any number at once | Rule removals in Rust | 3 | 2 |  | 30 | 9 |  |  |  |
| Handlers start however long the log is | Rule removals in Rust | 3 | 1 |  | 2 | 1 |  |  |  |
| A second handler starts while one runs | Rule removals in Rust | 21 | 3 |  | 3 | 0 |  |  |  |
| A reply's check starts before its file is stored | Rule removals in Rust | 51 | 3 |  | 37 | 20 |  |  |  |
| A reload starts beside leftover work | Rule removals in Rust | 6 | 1 |  | 1 | 0 |  |  |  |
| A routed actor's waiting messages disappear | Rule removals in Rust | 1 | 2 |  | 0 | 0 |  |  |  |
| A handler's sends leave at its commit | Rule removals in Rust | 4 | 3 |  | 15 | 20 |  |  |  |
| A check passes whatever the owner record says | Rule removals in Rust | 7 | 2 |  | 5 | 4 |  |  |  |
| A message that may have run is refused, so its sender sends it again | Rule removals in Rust | 5 | 3 |  | 5 | 2 |  |  |  |
| A failed check still lets held sends out | Rule removals in Rust | 1 | 3 |  | 1 | 3 |  |  |  |
| The engine gives Node the wrong ticket number | Engine joins | 22 | 3 |  | 40 | 2 |  |  |  |
| The engine does not tell Execution about an Unload | Engine joins | 3 | 2 |  | 5 | 1 |  |  |  |
| A held reply waits for the commit before its own | Engine joins | 20 | 3 |  | 37 | 20 |  |  |  |
| A second capture starts while one is in flight | Engine joins | 0 | 1 |  | 1 | 13 |  |  |  |
| A handler's panic is not caught | Rust only | 4 | 3 |  | 0 | 0 |  |  |  |
| A handler past its limit is not cancelled | Rust only | 2 | 1 |  | 3 | 0 |  |  |  |
| The engine's own disk work does not hold a reload back | Rust only | 1 | 0 | 0 | 0 | 0 |  |  |  |
| Only the actor at the front of the queue counts as waiting for room | Rust only | 3 | 0 | 0 | 0 | 0 |  |  |  |
| A commit from before a fence finishes whichever handler runs now | Rust only | 1 | 0 | 0 | 0 | 0 |  |  |  |
| An activation hook can write | Rust only | 21 | 3 |  | 39 | 6 |  |  |  |
| A handler's Ctx still works after its actor left | Rust only | 1 | 0 | 0 | 0 | 0 |  |  |  |
| A commit runs on the core thread | Runtime | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| The capturer holds the writer lock while it builds a file | Runtime | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 |
| The capturer parses the whole log under the writer lock | Runtime | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 |
| A task starts outside spawn.rs | Runtime | 0 | 0 | 0 | 0 | 0 | 0 | 0 | Yes |
| An opt-out appears outside spawn.rs | Runtime | 0 | 0 | 0 | 0 | 0 | 0 | Yes | 0 |
| A large file gets the same 2 s as a small request | Runtime | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Any number of messages may wait for the core thread | Runtime | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 |
| A steady stream of results keeps timers from running | Runtime | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 |

These rows ran at `ec92879`, on a 16-core machine with two other planted-bug scripts beside this one, at a load of 22 to 32. Of the 41 bugs, written tests caught 31, storms 25, model-based tests 21 and journals 16, and the soak caught 2 of the bugs the storms missed. Nothing caught `commit-on-core`: in that run two real-thread tests failed on it, `a_capture_leaves_the_writer_lock_free` and `a_large_commit_leaves_the_core_thread_free`, and in two more runs of that bug alone, at a load of about 3.5, nothing noticed it. Its row records those two quiet runs. Whether those two tests fail under that load with no bug planted is untested either way. Written tests alone caught `evict-with-mailbox`, `reload-beside-tracked-work`, `waiters-front-only`, `stale-committed`, `ctx-after-fence`, `fixed-request-limit`. Storms alone caught `wakeup-past-blocked-reset`, `keep-failed-sends`. The real-thread test alone caught `pass-holds-writer`, `acquire-parses-locked`, `no-queue-limit`, `starved-timers`. The opt-out check alone caught `opt-out-outside`. The linter alone caught `spawn-outside`.

Two rule removals have no bug here. `WAIT_FOR_ANSWER` has no Rust form, because `Ctx` has no call that waits for an answer. `SEND_BEFORE_DURABLE` is the same bug as `send-early` in Rust.

The same person chose the bugs and wrote the tests, so these rates are not an estimate of how many unknown bugs the tests would catch.

## Limits

- **Real S3:** the real-thread test uses a loopback server around `MemoryBucket`, so it checks the adapter's requests and shows nothing about AWS. `crates/s3/tests/real_s3.rs` has not been run.
- **G1:** one handler at a time holds per node. After a takeover an old handler may still run, with saved state and sends fenced.
- **A blocked handler after a storage failure:** the owner record and live lease remain, so other nodes get `Route` back to this node, and no node can serve the actor until the handler ends or the node dies. `a_blocked_handler_behind_a_storage_failure_keeps_every_node_from_the_actor` shows it.
- **Out of files:** a node past its file limit answers `Refused(Fenced)`, which tells the caller the node lost the actor. It has no separate error for this.
- **A queue for a load place:** when a node has room and all its load places are in use, further actors wait with no limit on their number and no timer. A burst for many unloaded actors is bounded by memory alone.
- **The node's own work can wait without end:** live loads go first, so while requests keep every load place busy, a background message's load waits, as a wake's does behind messages. Its sender's budget ends it as never-ran.
- **A wake can wait without end:** loads a message asked for go first, so while they keep every load place busy, a wake's load waits, and its timer runs late. It would show as wakes whose time in the queue keeps growing while messages' loads wait under a second. No test measures how long a wake waits behind messages, and nothing moves a wake ahead after so many messages. A wake held out of the last places has no timer on that wait either: when messages hold places past them, it waits until enough actors unload, up to `idle_ms`.
- **Mailbox size:** a mailbox's limit counts messages whatever their size, so 1,000 large messages hold that many bytes. A node was not run to failure on this.
- **A hook that always fails:** each message that arrives starts another attempt, and attempts do not slow down.
- **A hook on a first load:** a hook reads and cannot write, so it must tolerate missing tables on an actor's first load. A schema step is needed later.
- **The simulator's one thread:** a race inside the real locks cannot appear in a storm. The real-thread test samples those, with no proof of any order.
- **Model-based exclusions:** the driver leaves out a lost claim on a node whose peers look dead, a commit failure, a failed check on a closing actor, the order of several waiters, and time jumps while an upload is out.
- **Storage's request limit:** a limit that scales with a file's size means a lost read can take about 67 s to notice. A retried upload is not cancelled on the client.
- **One lease expiry:** a 128 MiB commit lost its lease once on a loaded machine, before the bucket's runtime split in two. All later runs passed, and the cause is unproven.
- **A commit on the core thread:** the planted bug `commit-on-core` passes every test on a quiet machine, because a commit writes little on a healthy disk, and no test slows a real disk.
- **Not built:** delivery between nodes, typed handlers, durable sends and durable timers.
- **Coverage:** every result covers only the executions it explored. None proves a property for all schedules.
