# Messaging

Messaging carries a message from any node to the node that owns its actor and brings back the reply. It finds the owner, keeps a route, follows refusals and tells the sender whether the message may have run.

The one rule most of this code protects: a message goes out again only when the sending node holds a proof that the earlier attempt reached no handler. There are two proofs. A connection could not be opened, so nothing left the node. Or the receiving node refused the message, which it does only before a handler starts. Anything else ends with an error that says a handler may have run.

| Crate | Contents |
| --- | --- |
| `crates/messaging` | `core.rs`: `Messaging::step(now, event) -> Vec<Effect>`, with no I/O or clock reads. `core/validate.rs`: the rules that hold after every step. `core/probe.rs`: its code probes. `router.rs`: `Router`, which joins the core and `Engine` and is all the simulator and production call. `retry.rs`: the optional helper. `wire.rs`: what goes on the network, hand-written with `prost`, because `protoc` is not installed. |
| `crates/runtime` | `net.rs`: gRPC over mutual TLS, on a thread group of its own. `Runtime::start_with_messaging` runs a `Router` on the core thread, and `Runtime::start` still runs an `Engine`. |
| `crates/ownership` | The conditional write that gives up a record. |
| `crates/execution` | The flag that lets a message wait for room, and the `Overloaded` and `OutOfFiles` reasons. |
| `crates/dst` | `messaging.rs`: the simulated network, the audit and the storm client. `messaging_mbt.rs`, `messaging_observations.rs`, and the storms in `scenarios/`. |

## How a message runs

1. Code on a node hands over a message. With no route, the node reads the actor's ownership record and, if the record names another node, that node's lease. Everything waiting on one actor shares this lookup.
2. A live lease names the owner, and the node remembers that as a route. A route stays until a connection fails or a refusal shows it is wrong. `MailboxFull`, `LoadFailed` and `OutOfFiles` leave it. It has no expiry. A lookup whose lease names another address than an open connection reaches closes that connection, as a break does, and opens one to the new address.
3. The message goes in an envelope over a long-lived connection with mutual TLS. A record that names nobody, this node or a node whose lease has lapsed means this node may claim the actor, and the message stays on this node with no network.
4. The owner checks that it holds the actor and hands the message to Execution. The handler runs, its changes reach the bucket, an ownership check passes and the reply leaves on the same call.
5. The sender hands over the reply.

A handler's own sends take the same path. They leave once the handler's changes are safe, and nothing waits for an answer.

## How a send ends

| Ending | What it means | Where it comes from |
| --- | --- | --- |
| A reply | The handler ran and its changes are safe. | Execution's `Outcome::Ok`. |
| `Handler` | The handler returned an error, and the actor is as it was. | Execution's `Outcome::HandlerError`. |
| `NeverRan` | No handler ran, and the message is safe to send again. | A refusal, a failed open, a spent budget, or a limit below. |
| `Unknown` | A handler may have run. | A broken connection with an attempt out, a caller's time limit with an attempt out, this node stopping with an attempt out, an answer that says nothing, or Execution's `Outcome::Unknown`. |

What a refusal does depends on who is waiting.

| Refusal | With a caller | With a budget |
| --- | --- | --- |
| `Moved` | Follow it, up to three refusals in all. | The same. |
| `AtCapacity` | Forget the route, read the leases and go to the node showing the most room, up to three refusals in all. With no node showing room, send once more with `may_wait_for_room` set, which takes Execution's wait of up to 5 s with at most 1,024 waiters. | The same. |
| `Fenced`, `ShuttingDown`, `Overloaded`, `WrongRelease` | End at once. | Forget the route and wait, then look up again. |
| `CannotRun` | Forget the route, read the leases and go to a node whose lease lists the actor type, up to three refusals in all. | The same. |
| `MailboxFull` | End at once. The same for a send with no waiter. | Only the helper's budget waits, and the route stands. |
| `LoadFailed`, `OutOfFiles` | End at once. | End at once, because a hook that always fails should cost one attempt. |

`ShuttingDown` from a send's own node has one more step with a budget. The refusal comes before any claim or handler, so it is a proof, and the send waits and looks up again as above. While the record still names this node its handoff has not ended, so it keeps waiting. Once nothing names this node the send goes to the picker, leaving this node out, and spends no refusal on it. The picker also leaves out any other node that has refused this send as shutting down. With no other node to pick, the send keeps its delays and ends with its budget. A `Response` from a node shutting down takes this path.

A send with a caller ends at once with the never-ran error when waiting is all it could do. A send with no waiter, `has_caller` false through `Deliver`, has a budget of 20 s, with delays of 100 ms doubling to 2 s. Failures it gets to ride out are a failed connection and the refusals above that can clear up. When the next delay would pass the budget, it ends with `BudgetUsed` and adds one to `handler_send_errors`. The helper `send_with_budget` asks for the same waiting on behalf of a client.

A full node with no idle actor refuses at once. If the record of an actor it evicted still names it, other nodes would keep sending that actor back here, so it gives up the record with a conditional write, naming no owner and keeping the epoch, and then refuses. The write applies only when Execution has no slot for the actor, and a message that arrives during it waits for it to end.

A node whose release lacks a message or an actor type refuses before any claim or handler, as [rolling-deploys.md](rolling-deploys.md) says. An injected `Release` answers, because an address and a body are opaque here, and a node with none takes every message. A node the record names, with no such actor type, gives up the record first, the way a full node does.

The picker keeps nodes that can run the actor, skips every node that has refused this send as full, unable to run it or shutting down, and takes the most room. A lease that lists no types counts as able to run anything. When no capable node shows room, the message may wait on one. When no node can run it, a send with a budget waits and a send with none ends as `CannotRun`. A sender with no such type, whose record does not name it, goes straight to the picker and spends no refusal.

## Wakes

A timer's wake takes the same send loop with placement, and it has no caller, no budget and no wait for room. It travels as a `Kind::Wake` frame, whose body is the entry's key, and the arriving node's core hands it to the engine as `Input::Wake`. A wake past a limit, one refused for lack of room with no node showing room, one that no node can run, or one lost with its connection is dropped. A wake a node cannot run takes the path a wake refused for lack of room takes, to a node whose lease lists its type. The next scan does the retrying.

Timers and Execution speak of an actor and not of one wake, so what they say answers every wake waiting on that actor.

| What happened | Who says | The wake's answer |
| --- | --- | --- |
| The actor is loaded here. | `Timers`: `WakeTaken` | Ok |
| This node claimed the actor. | `Execution`: `WakeClaimed` | Ok |
| It came before the node had a lease, or a load was refused. | `WakeDropped`, and Execution's `refuse_wake` | `Fenced`, which ends it |
| The record names another node. | `WakeMoved` | `Moved`, which it follows |

A wake ends at the claim, so a load that fails after its claim says nothing to the scanner. The rest of Timers is in [timers.md](timers.md).

## Limits a message meets

| Limit | Value | Past it |
| --- | --- | --- |
| Message size | 4 MiB | `TooLarge`. |
| Sends waiting on one peer | 10,000 | `TooManyWaiting`. |
| Arrivals waiting for a lookup | 10,000 | Refused as `Overloaded`. |
| The core thread's queue of arrivals | Set by the runtime | Refused as `Overloaded` before it reaches the core, so a flood cannot hold up lease renewals. |
| Refusals that name a new owner or a full node | 3 | `NeverRan` with the last refusal. |
| Failed opens before a send stops following new lookups | 2 | With a caller, `NoConnection`. With a budget, a delay. |
| Time to open a connection | 5 s | `OpenFailed`. |
| A peer that stops answering | 10 s of quiet and 10 s for a ping | The connection breaks, and each waiter gets the unknown error. |

## The transport

An explicit `Endpoint::connect` that fails becomes `OpenFailed`, and a message is sent only on a connection that opened this way. Any failed call counts as `Broke`, whatever its status says, because a call that failed may have run. A broken channel is dropped, and the next message opens a new one.

tonic reconnects a channel by itself, and a caller cannot see that from the channel. So a call named `Watch` stays open for the life of each connection, and its end is how a node hears that an idle connection has broken. A message sent in the moment between a break and its news goes once on whatever the channel does next, and the sender hears the unknown error if that fails.

h2 closes a connection when small DATA frames sit unread past a budget, which is half the target connection window. At tonic's default of 64 KiB that is about 100 frames, and a burst of 10,000 small messages closed the connection and ended every call on it. tonic has no setting for the budget, so `CONNECTION_WINDOW` is 16 MiB. `STREAM_WINDOW` is 4 MiB plus 64 KiB, so a whole message needs no round trip to finish. `MAX_STREAMS` and `CHANNEL_BUFFER` are 20,000, above the 10,000 a peer may have waiting.

Every node's certificate carries the name `temperd`, because lease addresses change and the authority is what a peer has to prove. rustls has two cryptography providers in this build, because the S3 client's crates turn on a second one, so `use_ring` chooses.

`crates/runtime/tests/tonic_behaviour.rs` records what tonic does in each case, over mutual TLS. No resend is what its runs measured, and the transport stays safe if tonic does resend, because a failed call never stands as proof.

### Wire tags

Tags in `wire.rs` are fixed once a build runs across nodes. A refusal with a reason this build does not know reads as `MailboxFull`, which proves nothing ran. It ends a send, unless the send's client asked the helper for a budget: that one waits and tries again until its budget is used. Reason 11 was `AtItsCap`, which an actor at its database's size cap refused with until that wait went (v2's own patch, removed 14 December): it stays unused, and a build that still sends it is read as `MailboxFull`, as any reason this build does not know. A `Moved` that names nobody reads as `Fenced`. Tag 11, `live`, says a request at the sending node's edge waits on the message, so its load goes before the node's own work (v2's own patch, P0-C); an older build sends none and reads none, and a frame without it reads as false.

## Models

| Model | Question | Size |
| --- | --- | --- |
| `models/messaging.qnt` | Model 1. Does a message run at most once, and does a sender hear the truth, as ownership moves underneath? One sending node, two messages, one actor on three nodes. | 18 properties with a rule switch each, 19 races |
| `models/messaging_placement.qnt` | Model 2. Does a sender find room, and does a node stopping end each send? Several sending nodes and actors, with lease counts that lag. | 8 properties with rule switches, 9 switches in all, 2 more properties with none (`atMostOnce`, `neverRanMeansNotRun`), and `everySendEnds` under weak fairness, once faults have stopped |
| `scripts/messaging_refinement.py` | Model 3. Do the steps of Model 1 replay through `ownership.qnt` and `execution.qnt`? | Traces through both, with 5 negative controls |

A rule switch removes one rule, and TLC must report a violation of the property that rule protects. An unscripted search with no script then runs each switch on several seeds, because an earlier biased search hid two removals that only 1 seed of 4 found. Witnesses claim a path is never taken, so a search that breaks one has taken that path.

| Rule switch | Property that breaks |
| --- | --- |
| `RESEND_AFTER_BREAK` | `atMostOnce` |
| `RESEND_ON_LIMIT` | `oneLiveCopy` |
| `RESEND_UNKNOWN` | `atMostOnce` |
| `REFUSE_AFTER_START` | `refusedNeverRan`, `retryMeansNotRun` |
| `REUSE_ID` | `okMeansHandled` |
| `NO_END_ON_BREAK` | `waitHasLifeline` |
| `NO_REFUSAL_LIMIT` | `attemptsBounded` |
| `ACCEPT_ANYWHERE` | `ranOnOwner` |
| `KEEP_ROUTE` | `refusalsNeedAMove` |
| `KEEP_RECORD_WHEN_FULL` | `noBounce` |
| `RETRY_WITH_CALLER` | `callerEndsAtOnce` |
| `NO_BUDGET` | `budgetBounded` |
| `GIVE_UP_BLIND` | `recordOutlivesHolder` |
| `GIVE_UP_RAISES_EPOCH` | `everyEpochClaimed` |
| `FULL_WAITS_WITHOUT_BUDGET` | `fullEndsWithoutBudget` |
| `FULL_ENDS_HELPER` | `helperWaitsOutFull` |
| `HOOK_WAITS` | `hookEndsAtOnce` |
| `NO_LOADED_LIMIT` | `loadedBounded` |
| `PASS_WITHOUT_PROOF` | `noPassWithoutProof` |
| `DRAIN_HOLDS_CALLER`, `DRAIN_NO_BUDGET` | `drainEnds` |
| `IGNORE_FULL_FLAG` | `waitOnlyWithFlag` |
| `WAIT_FIRST` | `waitOnlyWhenAllFull` |
| `PICK_LAST_ONLY` | `refusedNodesSkipped`, on bounds with two nodes full at once. It is not in `scripts/messaging_controls.py`, whose default bounds can't fill two nodes |
| `STOP_KEEPS_SENDS` | `stopEndsSends`, `everySendEnds` |
| `DRAIN_STAYS_HERE` | `drainedSendLeaves` |
| `KEEP_OLD_CONNECTION` | `newAddressNewConnection`, in the race script only |

Model 1 has no address, so `replaceProcess` stands for a process replaced with its port open. It is outside `step`, so only the race "process replaced with its port open" takes it, and the whole-model searches keep their reach. Model 2 hands off and stops in one step, so an actor free after a handoff with its node still sending is modelled as an actor nobody owned. It does not model the picker skipping another stopping node, which only a Rust test covers.

Wakes have no model. The plan puts them in the Rust tests of the join, because Model 1 has no wake kind.

## Results

These are from `scripts/check.sh` and `scripts/check_fast.py` at `ec92879`, which agree on all 17 stage groups and all 555 tests that ran. The only differences are two log lines and how far the ownership search reached before its time limit. `check.sh` exited 0 in 8,367 s and `check_fast.py` in 3,925 s, on two machines, so those two times do not compare.

| Check | Result |
| --- | --- |
| Scenarios | 63 in Model 1 and 23 in Model 2 |
| Rule switches under TLC | Each reports the property in the table above |
| Rule switches in the search with no script | 25 of 25 pairs of switch and property, from 24 switches because `REFUSE_AFTER_START` breaks two, on 4 of 4 seeds, 5,000 traces of 100 steps per seed |
| Model 1, one message, 2 claims, 2 refusals | 26,949,544 distinct states, depth 39, no violation, 1,071 s under `check.sh` and 1,053 s under `check_fast.py` against a limit of 1,200 s |
| Model 2, two messages | 523,808 distinct states, depth 34, no violation |
| Model 2, three messages | 116,047,240 distinct states, depth 62, no violation, 860 s |
| `everySendEnds` | Holds on 523,808 states at two messages, once faults have stopped, under weak fairness, and `STOP_KEEPS_SENDS` breaks it |
| Ownership with evict and give-up | 2,443,399 states under `check.sh` and 2,127,102 under `check_fast.py`, stopped by its time limit of 300 s, so this reach follows machine speed and load, and no violation in 4 seeds of 20,000 traces |
| Witnesses | 23 of 24 broken, and `witnessWaited` is covered by `allFullWaitsTest` |
| Refinement replay | 200 ownership replays accepted. Of 598 Execution replays, 557 ran to the end and 41 stopped early at a step `execution.qnt` cannot express, so the rest of those 41 was not checked. 5 negative controls rejected |
| Model-based | 1,635 traces, 103,043 checkpoints, 35 written schedules, and all 7 and 12 false states noticed |
| Journals | 20 written and 24 seeded, 788 facts, all 15 false journals rejected at the false fact, forged checks rejected at fact 9 |
| Free tests | 516, 0 failed, 1 ignored. One is `real_s3`, which compiles to nothing with no bucket, so its pass says nothing |
| Real-time tests | 39, 0 failed, 19 ignored |

Model 1 reaching its limit fails the gate: `expect_clean` exits when a run stops at a limit. [gate-speed-report.md](gate-speed-report.md) records 970 to 1,166 s in earlier runs, and the limit reached at 16,436,329 states with Model 2 beside it. The ownership search reports a stop and carries on, and so does `messaging_models.py --only reach`, which the gate does not run.

The search in every order covers one message in Model 1, at 2 refusals, 1 failed open and 1 retry. Neither gate searches three refusals, the real limit, or two messages in Model 1 in every order. They get races, scenarios and random search. A 15-minute run of two messages on November 5, on an older tree, stopped at its limit at 116,885 states with no violation. Model 2's three messages use 2 refusals and 1 retry.

Random model-based traces reached some paths only a few times: `giveUp` 8, `giveUpUnknown` 6, `roomOut` 3, `roomFreed` 7, `unknownArrive` 2, `dropWire` 27, `fence` 18, `breakConn` 96, and 1 trace reached a shared open.

On msg-fixes at `9ccfff3`, November 9, a send can leave its own stopping node, which grows Model 2: two messages 1,239,824 distinct states, depth 44, no violation, 15 s. Three messages 441,146,136 distinct states, depth 77, no violation, 4,133 s, so that search has a limit of 5,400 s. With the skip-every-refused rule as well, at `b07d1a1`, it reached 441,568,984 distinct states, no violation, 4,653 s. It is no longer in either gate: run `scripts/messaging_models.py --only long` when Messaging's rules change, because nothing runs it for you. The gate still searches two messages in Model 2 in every order. Model 1 is unchanged at 26,949,544 states, 1,048 s, because `replaceProcess` is outside `step`. `everySendEnds` holds on 1,239,824 states.

### Soaks

Run by hand at `ec92879`, because the soak is outside the gate.

| Soak | Result |
| --- | --- |
| `soak-messaging 5000 1500` | Audit passed over 5,074,903 steps: 62,512 replies, 231,981 never ran, 70,296 unknown, 237,729 lookup reads, 57,379 lease reads, 29,063 past a peer's limit, 3,565 past the arrival limit, 43,475 handler send errors, highest 60 waiting on a peer and 24 arrivals held. 19 probes never taken. |
| `soak-wakes 5000 2000` | Exit 0 in 298 s, 9,375,109 steps, 53,914 firings, 25,319 wakes ended, audit clean, every timer ended, longest recovery 1,008,848 ms. |

While step 8 was being built, the wake soak found two things. Seed 293 found a wake reaching a rebooted node before its lease, which was dropped with nothing said, so its send never ended. `WakeDropped` fixes it. Seed 4693 found a limit: with one waiting send allowed per peer, a later key never got through, because a scan sends in key order and earlier keys filled the limit each time. The wake storm keeps its limits at 64 or more, the Messaging storm still draws limits as low as 1, and the real limit is 10,000.

The real limit can fill too. [timers.md](timers.md) has the measurements, from a release build at `25f718c` on November 8 and not from `ec92879`: it filled only against a peer claiming under about 17 actors a second with more than 10,000 entries due, a wake sent again adds a second waiting send for its entry, and every actor got its wake after the peer recovered. Those runs do not rule out a case where the starvation lasts. Arun decides what to do about it, and behaviour has not changed.

`soak-messaging` never took 19 probes, and `soak-wakes` never took 23: 12 in the lower layers, 2 in Timers and 9 in Messaging. Neither took these 16:

- Ownership: a lease record naming another node, a peer lease naming another node, an epoch exhausted, a regressing TXID, an eviction refused as not idle, a give-up for an actor it holds.
- Storage: an unknown name in a listing, a listed object gone, a file waiting behind an upload, a different file holding the TXID, a conflicted upload read back missing.
- Execution: a commit that failed.
- Messaging: an owner's lease naming another node, an answer for another process, an answer that says nothing, an arrival with no body.

### What each test measured on the real network

These ran in one process, over mutual TLS on loopback, against a loopback bucket, in an unoptimized build. The numbers come from `check_fast.py` at `ec92879`, where this lane ran last, one test at a time, with the load falling from 7.66 to 1.52. `check.sh` does not keep this output. The 8 tests in `timer_workload` run each node as its own process instead, also on loopback, and they ran and passed in both gates at `ec92879`. [timers.md](timers.md) has what the ignored `measure_*` tests in the same file measured, in a release build at `25f718c` on November 8, step 9's own commit on its branch, before it was cherry-picked onto `messaging`. Nothing here ran across real machines or against real S3.

| Case | Measured |
| --- | --- |
| A connection killed before the request, after the node heard | The never-ran error. |
| Killed before the frame arrived, after it, and during the reply | The unknown error, with 0, 1 and 1 handler starts. |
| A stalled open | The never-ran error at 5.01 s. |
| 600 calls racing cuts, over 151 connections | 450 replies, 150 unknown, most starts of one id 1. |
| A peer that stops reading | The wait ended at 19.97 s. |
| 652,200 sends at a stalled peer in 8,601 ms | Longest renewal gap 3,350 ms against a renewal time of 3,300 ms, longest core step 9 ms, 490,002 past the limit. |
| Real load with a node killed | 78,492 sends and 9,690 from handlers, 3,692 sent by the killed node, 66,889 rows. Ends: 71,054 replies, 11,379 never ran, 152 unknown, and those include handlers' messages. 20 handler errors counted, most starts of one id 1, in memory and in every table. |
| 10,000 sends waiting on one connection | All got a stream in 351 ms, and all were answered in 2.49 s. |
| 64 messages just under 4 MiB waiting on one actor | Resident memory rose from 35.3 MiB to 565.9 MiB, with sender and owner in one process, and they drained in 19.1 s. The longest owner step was 2 ms. |
| Another authority's certificate, none, or no TLS | No handler ran. |
| A node showing another authority's certificate while trusting the right one | It sees an open that worked and then the unknown error, because TLS 1.3 tells it only after its handshake. |
| A wake crossing to the node its record names | The timer fired 3,190 ms after it was set for 3,000 ms. |

tonic over mutual TLS, 6 of 6 cases as `tonic_behaviour.rs` records them: a connect to a closed port fails from `connect`, a lazy first call gets `Unavailable`, a cut in flight gets `Unknown` with the handler started, the next call right after a cut gets `Unknown` with the handler not started and no new connection, a second later it works over 1 new connection, a peer gone for good gets `Unavailable`, and keepalive of 500 ms plus 500 ms ended a call in 961 ms. Of 2,000 calls racing cuts, 1,000 worked, 999 got `Unknown` and 1 got `Cancelled`, most starts of one call 1, and 500 of the failed calls had started their handler.

### Seeds

Quint's Rust backend can give two seeds close together nearly the same traces. `messaging_controls.spread` derives seeds so they are far apart. Rates reported below count seeds from it.

### Storms, core rules and probes

`messaging_storm` carries sends over a simulated network with `NetCarry`, `NetLose`, `NetAnswer` and `NetRefuseOpen` steps, with connection faults, kills, partitions and stalls. `Swarm::messaging(seed)` draws each seed's nodes, between 2 and 4, its timing and its fault level. Quiet seeds and a crowded mode reach paths faults hide. `routed_storm` runs the timer storm with wakes carried through each node's router and no test step carrying one. `peers_look_dead` covers lookups.

`Messaging::validate` runs on every node after every step. The audit is independent code that watches the network, and it counts waits for a budget. The storms' lists of untaken probes are exact, so a probe that starts or stops being taken fails the test.

A storm measures its client's burst of retries, lease reads, lookup reads and the counts past each limit. Over 5,000 seeds of 1,500 steps at `ec92879`: lookup reads 237,729, lease reads 57,379, 29,063 sends past a peer's limit, 3,565 arrivals past a node's, 43,475 handler send errors, a highest of 60 sends waiting on a peer and 24 arrivals held, 3,132 sends ended at the refusal limit, and 108,458 client retries.

### Planted bugs

`scripts/messaging_planted_bugs.py` plants one bug at a time in a scratch copy, with no test-only branch in production code, and runs unit, written, storm, model-based and journal tests on every bug regardless of the others. A bug the storms miss also gets a soak of 1,000 seeds. The real network test runs on every transport bug and on any bug nothing else noticed, and a failure there has to happen twice. Yes means that test type failed. Hung means it gave no result within its time limit, and the script kills its whole process group. A bug that does not compile gets no row and fails the run. These rows ran at `ec92879`, on two 16-core machines. The first 46 bugs ran on one with this script alone, and the last 30 on another with other planted-bug scripts beside them, at a load of about 27. None of the last 30 rests on a real-time test alone, and by bug and test type they match earlier runs of this script.

**Rule switches**

| Bug | Unit | Written | Storm | Model-based | Journal | Soak | Real network | Probe list |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| RESEND_AFTER_BREAK: a broken connection sends the message again | Yes | Yes | Yes | Yes | Yes | not run | not run |  |
| RESEND_ON_LIMIT: a caller's limit with an attempt out sends another | Yes |  | Yes | Yes | Yes | not run | not run |  |
| RESEND_UNKNOWN: an unknown answer sends the message again | Yes | Yes | Yes |  | Yes | not run | not run |  |
| REFUSE_AFTER_START: a start with an unknown end answers as refused | Yes | Yes | Yes |  | Yes | not run | not run |  |
| REUSE_ID: every send uses one sequence number | Yes | Yes | Yes | Yes | Yes | not run | not run |  |
| NO_END_ON_BREAK: a broken connection leaves its waiters waiting | Yes | Yes | Yes | Yes |  | not run | not run |  |
| NO_REFUSAL_LIMIT: refusals never end a send | Yes |  | Yes |  |  | not run | not run |  |
| ACCEPT_ANYWHERE: a node takes a message whose record names another | Yes |  |  |  |  |  | not run |  |
| KEEP_ROUTE: a fence or a stopping node leaves the route in place | Yes |  |  | Yes | Yes |  | not run | Yes |
| KEEP_RECORD_WHEN_FULL: a full node keeps the record that names it | Yes | Yes | Yes | Yes | Yes | not run | not run |  |
| RETRY_WITH_CALLER: a send with a caller gets a budget | Yes | Yes | Yes |  |  | not run | not run |  |
| NO_BUDGET: a budget never runs out | Hung | Yes | Yes | Yes |  | not run | not run |  |
| GIVE_UP_BLIND: giving up does not check the record's tag |  | Yes | Yes |  | Yes | not run | not run |  |
| GIVE_UP_BLIND: giving up does not check that this node holds nothing |  | Yes |  |  |  |  | not run |  |
| GIVE_UP_RAISES_EPOCH: giving up raises the epoch |  | Yes |  |  | Yes |  | not run |  |
| FULL_WAITS_WITHOUT_BUDGET: a full mailbox makes any budgeted send wait | Yes |  |  | Yes | Yes |  | not run |  |
| FULL_ENDS_HELPER: a full mailbox ends the helper's send | Yes | Yes | Yes | Yes | Yes | not run | not run |  |
| HOOK_WAITS: a failed hook draws on the budget | Yes | Yes |  | Yes | Yes |  | not run |  |
| NO_LOADED_LIMIT: a node always says it has room | Yes | Yes | Yes |  | Yes | not run | not run |  |
| PASS_WITHOUT_PROOF: placing moves sends that have an attempt out | Yes | Yes | Yes |  |  | not run | not run |  |
| DRAIN_HOLDS_CALLER: a stopping node's refusal holds a send with a caller | Yes | Yes | Yes |  |  | not run | not run |  |
| DRAIN_NO_BUDGET: a stopping node's refusal spends no budget |  | Yes | Yes |  |  | not run | not run |  |
| IGNORE_FULL_FLAG: a full node lets a message wait with no flag | Yes |  |  |  |  |  | not run | Yes |
| WAIT_FIRST: a sender asks to wait with another node showing room | Yes | Yes | Yes | Yes | Yes | not run | not run |  |
| STOP_KEEPS_SENDS: stopping leaves its sends open | Yes | Yes | Yes |  |  | not run | not run |  |

**The transport**

| Bug | Unit | Written | Storm | Model-based | Journal | Soak | Real network | Probe list |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A failed call counts as proof that nothing ran | Yes |  |  |  |  |  | Yes |  |
| A failed call with status Unavailable counts as proof that nothing ran | Yes |  |  |  |  |  |  |  |
| The core ends waiters on a break with the never-ran error | Yes | Yes | Yes | Yes | Yes | not run | Yes |  |
| No Watch call, so nothing hears an idle connection break |  |  |  |  |  |  | Yes |  |
| The window settings are gone from both ends |  |  |  |  |  |  | Yes |  |
| A report about a connection that has gone counts as news | Yes |  |  |  |  |  |  |  |
| A channel is used again after it broke |  |  |  |  |  |  | Yes |  |
| A lazy channel stands in for an explicit connect |  |  |  |  |  |  | Yes |  |
| The sender sends no keepalive pings |  |  |  |  |  |  | Yes |  |
| The server does not ask for a client certificate |  |  |  |  |  |  | Yes |  |
| The server's size limit sits below the 4 MiB message limit |  |  |  |  |  |  | Yes |  |
| A flood of arrivals can outrun the core thread's queue | Yes |  |  |  |  |  |  |  |

**Other bugs**

| Bug | Unit | Written | Storm | Model-based | Journal | Soak | Real network | Probe list |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A caller's limit with an attempt out says never-ran | Yes |  | Yes | Yes | Yes | not run | not run |  |
| Stopping with an attempt out says never-ran | Yes | Yes | Yes |  |  | not run | not run |  |
| An empty answer says never-ran | Yes |  |  |  |  |  | not run |  |
| A handler's error goes back as a reply | Yes |  | Yes |  |  | not run | not run |  |
| A fence decodes as a full node | Yes |  | Yes | Yes | Yes | not run | not run |  |
| A node over its arrival limit says it is full | Yes |  |  |  |  |  | not run |  |
| A sender does not check a message's size | Yes |  | Yes |  |  | not run | not run |  |
| No limit on sends waiting for a peer | Yes |  |  |  |  |  | not run | Yes |
| No limit on arrivals waiting for a lookup | Yes |  |  |  |  |  | not run | Yes |
| An answer to an earlier process counts | Yes |  |  |  |  |  | not run |  |
| An answer counts with no attempt out | Yes |  |  |  |  |  | not run |  |
| An open has no time limit in the core | Yes |  | Yes |  |  | not run | not run |  |
| The copy of the leases never goes stale | Yes | Yes |  |  |  |  | not run | Yes |
| Placing can pick the node that refused | Yes | Yes | Yes |  |  | not run | not run |  |
| Placing can pick a node with an expired lease | Yes | Yes |  |  |  |  | not run |  |
| Placing picks the node with the least room | Yes | Yes |  |  |  |  | not run |  |
| A lookup trusts a record whose holder's lease has lapsed | Yes | Yes |  |  | Yes |  | not run | Yes |
| A failed record read counts as no owner | Yes |  | Yes |  |  | not run | not run |  |
| A failed open leaves the route in place | Yes |  |  | Yes |  |  | not run |  |
| A broken connection leaves the route in place | Yes |  |  | Yes | Yes |  | not run |  |
| Every message takes its own lookup | Yes | Yes | Yes |  |  | not run | not run |  |
| A message passes a give-up still being written | Yes | Yes | Yes |  |  | not run | not run |  |
| A refusal naming this node is treated as any other peer | Yes | Yes | Yes |  |  | not run | not run |  |
| Failed opens never end a send | Yes | Yes | Yes | Yes | Yes | not run | not run |  |
| The delay does not double | Yes | Yes | Yes | Yes | Yes | not run | not run |  |
| The delay has no upper limit | Yes | Yes |  |  |  |  | not run | Yes |
| The flag to wait for room does not reach the wire | Yes | Yes |  |  |  |  | not run |  |

**Wakes**

| Bug | Unit | Written | Storm | Model-based | Journal | Soak | Real network | Probe list |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A wake crosses the network as a message | Yes | Yes | Yes |  |  | not run | not run |  |
| A wake with no node showing room waits on the full node | Yes | Yes | Yes |  |  | not run | not run |  |
| A refused wake does not look for another node | Yes | Yes | Yes |  |  | not run | not run |  |
| A wake spends a budget in place of leaving it to the next scan | Yes |  |  |  |  |  | not run | Yes |
| A scan's wake goes to this node's engine and never to the network |  | Yes | Yes |  |  | not run | not run |  |
| A wake before the lease says nothing | Yes |  |  |  |  |  | not run |  |
| A wake that reached a loaded actor says nothing | Yes |  | Yes |  |  | not run | not run |  |
| A wake that claimed its actor says nothing | Yes | Yes | Yes |  |  | not run | not run |  |
| A refused wake says nothing to its sender | Yes |  | Yes |  |  | not run | not run |  |
| A wake that found another owner does not follow it | Yes |  |  |  |  |  | not run |  |
| Only the first wake waiting on an actor hears how it ended | Yes |  | Yes |  |  | not run | not run |  |
| Stopping leaves its wakes unanswered | Yes |  |  |  |  |  | not run |  |

Of the 76 bugs, unit tests caught 63 and hung on 1, written tests caught 38, storms 40, model-based tests 18 and journals 21. The soak ran on the 36 bugs the storms missed, at 1,000 seeds, and caught 0. The real network test ran on 12 and caught 9. The exact probe list changed on 8, which says a run changed and no rule saw harm.

Every bug was noticed by at least one test type.

These rows and counts are from `ec92879`. A run at `21b5cea` has 82 bugs, each noticed by at least one test type: unit tests 71, storms 43, written tests 38, journals 21, model-based tests 18, the probe list 9 and the real network test 9. Seven plants were pointed at code step 8 had moved. That script runs the real network test only on some bugs, so `keep-old-connection` was run against `a_replaced_process_with_its_port_open_keeps_no_peer_from_its_replacement` by hand, and the test failed after 60 s.

The first run missed 8 bugs, and each missed for a reason worth keeping:

- `unavailable-never-ran`: no test made a call end in `Unavailable`, because `Watch` usually hears a break first. A unit test now runs all 17 status codes through `call_ended`. No real test produces this status on an open connection.
- `no-windows`: the 10,000-send test is throttled, so frames never sat unread. `a_burst_of_small_messages_arriving_at_once_keeps_its_connection` holds 9,000 small messages behind a stalled proxy and releases them together. Without the windows the connection closes.
- `no-generation-check`: a stale report needs a timing no real test can force. A unit test covers `current`, and removing a call to it would still go unnoticed.
- `no-queue-guard`: the limit is 10,000, and no test filled it on the arrival side. A unit test polls the arrival path past a small limit.
- `answer-at-any-stage`: no test sent an answer with no attempt out. A unit test does now.
- `give-up-holds`: Execution answers first for an actor it holds, so no run reaches this branch. A test now drives the ownership core directly, and the probe stays untaken in storms.
- `ignore-full-flag`: every Execution test set the flag to true, so only the probe list changed. A unit test now sends with it false.
- `break-keeps-route`: this one was a mistake in the plant. `open_failed` forgets routes as well, so the line it removed changed nothing. The plant now keeps the route through both, and two unit tests, the model-based tests and 2 of 32 journals fail on it.

The same person chose the bugs and wrote the tests, so these rates are not an estimate of how many unknown bugs the tests would catch.

## What the tests leave out

- **Across machines:** every real test runs on one machine on loopback, against a loopback bucket. Most run all their nodes in one process, and `timer_workload` runs each node as its own process. Nothing has run across real machines or against real S3.
- **Model-based exclusions:** one send at a time looks up, opens or waits out a delay, one send with a budget at a time, no `budgetEnd`, and a caller's time limit ends a wait only when the other send has ended. `models/messaging_mbt.qnt` has the reasons. A failure of one open shared by two sends has a unit test only.
- **Journals cannot express:** two reads of one lookup with the world moving between them, a read that fails, races between concurrent claims, a load that loses one, a node fencing on its own lapse with no other claim, the limits, and time. `models/messaging_observations.qnt` has the reasons.
- **Unit tests only:** three transport branches are reached only by unit tests: a call that ends in `Unavailable` on an open connection, a stale report, and an arrival past the queue limit. For the stale report, removing a call to `is_current` would still go unnoticed.
- **Model 2:** it has failed opens and no broken connections. A stop ends a send as unknown where Rust says never-ran with no attempt out.
- **Wakes:** no model, no model-based test and no journal. They have unit tests, written schedules, storms, a soak, one real network test in one process, and the tests in `timer_workload` across real processes.
- **Coverage:** every result covers only the executions it explored. None proves a property for all schedules or all sizes.

## How the code differs from the plan

Model 1:

- It includes `mayWait`, `roomwait` and the budget, with stages `backoff` and `roomwait`.
- `OPEN_LIMIT` counts failed opens in a row before a send stops following new lookups. `waitLimit` applies only to callers.
- A full named node with the flag waits, and it does not give up the record. A capacity refusal forgets the route. After a delay, a known target opens with no lookup. `Fenced` refusals do not count toward the three.
- A give-up applies when the record's epoch is the one seen and no slot holds the actor. A third ending, `giveUpUnknown`, covers a write with an unknown outcome.
- A broken connection ends the route.
- Rule switches added: `NO_BUDGET`, `GIVE_UP_BLIND`, `GIVE_UP_RAISES_EPOCH`, `STOP_KEEPS_SENDS`, `FULL_WAITS_WITHOUT_BUDGET`, `FULL_ENDS_HELPER` and `HOOK_WAITS`. Property added: `everySendEnds`.
- The later-message mark is checked by scenarios and a Rust test.
- Ownership has no reclaim step.
- A capacity refusal that ends a send keeps the model's `route` and drops it in Rust.

Rust against the models:

- `Event::Send` carries `local`. `Effect::GiveUp` and ownership's event carry `epoch`. `Event::Stop` exists.
- A `Moved` naming this node does a lookup. An attempt on this node after a delay or a pick also does a lookup first.
- A budget ends only when the next delay would pass it. The model's route to itself is no route in Rust.
- `has_room` is true when a node admits nothing, because `receive` then refuses with the reason that is true.
- Rust claims before a hook fails where the model does not. A node's own stop with no other claim is a fence the model lacks. A node with a stale lease says moved where the model says fenced. A connection can open after its sends have gone.
- A handler's message that spends its budget is counted and reported as `Event::DeliveryEnded`, and not logged. The design says logged.
- The helper retries `MailboxFull`, by Arun's decision, so the schedule in the plan's section 11 changed. `real_threads.rs` expects `Overloaded`.

The harness:

- Its steps are `NetCarry`, `NetRefuseOpen`, `NetLose` and `NetAnswer`.
- Storms use fault levels by seed, a crowded mode, and 2 to 4 nodes. `peers_look_dead` covers lookups.
- Replay takes no lower-model step for full and hook refusals.
- `Counts` adds `refusal_limit_ended` and `connected`. Ownership's lease timeout gained `.max(1)`.
- `Step::LoadDirectly` only sets up one race by hand.

The transport:

- `Watch`, the window values, `use_ring`, the dependencies and `Brain` are new since the plan. Recording stays on an `Engine`-only node.
- A wrong certificate reads as an open and then `Unknown`. A message in the break window goes once.

Wakes:

- A wake ends at the claim or at a loaded actor. A load that fails after the claim drops it with nothing said.
- `WakeRefused` answers `Fenced`. A wake is placed only when refused, so there is no spreading until a node is full, as section 6 of the plan says. The timers plan expected placement to spread wakes, and it does not: see Limits.
- `WakeMoved` gained the address. The size limit does not apply. The audit treats wakes as frames of their own and not as messages. The wake storm's limits stay at 64 or more, below which seed 4693 starved an actor.
- A wake's send has `has_caller` false and no budget. The plan's note said true.

## Limits

- **Mailbox bytes:** a mailbox has a limit on messages and none on bytes. 64 messages of just under 4 MiB took resident memory from 35.3 MiB to 565.9 MiB, with sender and owner in one process. That is 531 MiB more for 256 MiB of messages.
- **`OutOfFiles`:** the reason, its wire tag and its row in the table above exist, and nothing produces it yet. A node out of file descriptors reports SQLite's "unable to open database file", with no `os error 24` in it, so matching an error from the OS would miss it. In runs before `ec92879`, at `ulimit -n 1500` with 154 actors and 1,498 files open, answers came back as `Refused(Fenced)`, and the same failure on `a_thousand_loaded_actors_all_answer` showed at a soft limit of 1,024 on an ssh login and went away at 8,192. Execution still produces `Fenced`, which a budget waits out.
- **A wake past a limit:** see [timers.md](timers.md). A scan sends in key order, so wakes that fill a limit on every scan can keep a later key out. Seed 4693 showed this at a limit of 1. At the real 10,000, measured at `25f718c`, the limit filled only against a peer claiming under about 17 actors a second with more than 10,000 entries due, and every actor got its wake after recovery.
- **Where wakes load:** a woken actor no node owns loads on the scanner's node until that node refuses it for lack of room. After a whole-cluster restart, measured at `25f718c`, 1,000 of 1,000 woken actors loaded on the scanner's node.
- **A send that spends its budget:** a send with no waiter ends with `Event::DeliveryEnded` and adds to `handler_send_errors`. Nothing else hears of it.
- **Lease loss under load:** a stream of messages less than 1 ms apart used to starve the core thread's timers, so a live node with a partly idle core stopped renewing and lost its lease. Each empty queue reset the fixed-rate look for timers, and a message ended each wait for one. An empty queue now takes a due timer itself, and `a_stream_with_gaps_under_a_millisecond_leaves_renewals_on_time` fails without that. `real_load_with_a_node_killed_starts_each_handler_at_most_once` now asserts its renewal gaps. Before the fix, at `opt-level = 1` alone with its own scratch directory, it failed 10 of 36, and renewal gaps reached 9,685 ms. After it, 36 of 36 passed with no lease lost and a longest gap of 3,332 ms. Unoptimized, 12 of 12 passed alone with a longest gap of 3,351 ms, and 72 of 72 with three copies at once, at loads up to 70, with a longest gap of 4,574 ms. Those runs had temporary logging, on loopback with about 25 s of load, not on real S3. The test has no limit on its send rate. At `opt-level = 1`, most runs before the fix sent 220,000 to 400,000 messages, and all 36 after it sent under 400,000. The counts of 3.1 to 4.1 million recorded earlier are not typical work: where raw logs exist, runs that high are almost all refusals, mostly from a node that had already stopped, which frees the test's loop. In that retest, every failure with copies at once had a separate cause: copies shared a scratch directory, and 38 of 41 sharers failed, against 0 of the other 103 runs. Each copy now creates its own scratch directory, and takes the next name if one is taken. **A node past expiry:** the serving path does not look at the lease, and a peer can take an actor from the moment of expiry, so a node can still handle messages until a timer step, a claim, a give-up or a lease answer stops it. Nothing leaves in that time without a passing ownership check, including a handler that changes nothing: see `f6_past_expiry_a_handler_that_changes_nothing_cannot_reply_or_send_after_a_takeover`.
- **Real S3:** not run.
- **A node's new address:** connections are kept per node number, and only a lookup can replace one. A send that follows a `Moved` naming the new address, or one holding an older route or copy of the leases, still goes out on the connection as it is, and the refusal it hears leads to that lookup. A connection still opening to the old address is left to open. Replacing a connection ends every call waiting on it with the unknown error, as a break does. Two lookups that overlap across a change of address can finish out of order, and the late one puts the old address back until the next refusal.
- **A `Response` during a planned shutdown:** the node still has to live until the send ends. It goes to another node only if this process is still running when the actor is free, and nothing holds the process open for it.

During drain the router refuses new, unbudgeted caller sends before consulting
a cached route. Existing sends, handler deliveries and budgeted work retain
their usual paths. The two-node simulated schedule holds a remote write open
across shutdown and checks that only that write runs. The busy_node model
bounds outstanding sends at two and clock steps at two (30 states, both
controls violated). It does not model network delivery.

### Explicit transport selection

Existing constructors use mutual TLS. With `Runtime::start_configured`,
`Node::start_configured` or `Builder::runtime_features`, select
`RuntimeFeatures::peer_transport` explicitly. `PeerTransport::Plaintext`
requires all three TLS fields to be empty and provides neither encryption
nor peer authentication. Use it only within a separately secured network.
A TLS failure never retries over HTTP. Every peer must use the same mode.
The timed loopback test checks both directions and rejects mixed settings.
