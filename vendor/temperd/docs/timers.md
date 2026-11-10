# Timers

A durable timer lets an actor ask to run code at a future time. The code runs even if the actor was unloaded, its node died or the whole cluster restarted. Each timer is a row in the actor's database, and it reaches the bucket inside change files. A wake entry is an empty object in the bucket whose key names a minute and an actor, so a scan can find an unloaded actor whose timer is coming due. Key names are `wake/YYYY-MM-DD/HH/MM/<actor>/<epoch>-<sequence>`, and they name no node.

The one rule most of this code protects: while an actor has a timer, the bucket holds an entry whose minute is at or before the earliest deadline.

| Crate | Contents |
| --- | --- |
| `crates/timers` | `core.rs`: `Timers::step(now, event) -> Vec<Effect>`, with no I/O or clock reads. It names entries, tracks each loaded actor's earliest deadline, retires entries, scans and elects the scanner. `core/validate.rs`: the rules that hold after every step. `core/probe.rs`: its code probes. `names.rs`: keys, minutes, the covering test and the backoff, as pure functions. |
| `crates/storage` | `db.rs`: the reserved tables `_temperd_timers` and `_temperd_wake`, and the timer methods on `Txn`. |
| `crates/execution` | Timer and library runs on the handler slot, the turn rule, and a commit waiting for its entry. `Engine` joins `Execution`, `Node` and `Timers`. |
| `crates/runtime` | The real-thread executor. With Messaging, a wake goes to the Router. A node started with `Runtime::start`, which has no Messaging, loops a wake back as its own input. |
| `crates/dst` | `timers_audit.rs`, `timers_scenarios.rs`, `timers_mbt.rs`, `timers_observations.rs`, and `Step::DeliverWake`, a test step that hands a wake to a node with no Router, which `wakes.rs` and `wakes_storm.rs` do not use. |

## How a timer runs

1. A handler sets a timer, and the row joins its transaction.
2. The handler returns. If the change needs a new entry, `Timers` sends its PUT and the transaction stays open. The commit waits for the bucket's answer. A PUT with an unknown outcome is sent again until 30 s have passed, a `Conflict` (S3's 412) means an earlier send landed, and a run past the limit rolls back. S3's 409 says the write met another operation in progress, and says nothing about an earlier send, so the adapter answers `Contended` and the PUT is sent again as for an unknown outcome. Every other caller treats `Contended` as `Conflict`.
3. The commit, its file, the ownership check and the reply follow as for any run.
4. The actor unloads. The entry stays.
5. The elected scanner lists `wake/` every 60 s in key order and stops at the first key not due. Each due entry produces a wake, up to 1,000 first wakes a scan. A wake sent again for an entry already woken backs off from 60 s, doubling to 10 min, and it does not count toward that limit.
6. The wake goes where a message for the actor would go: to this node if Execution holds the actor, or else by the route, or by a lookup of the owner record and its lease. The node it reaches looks again and hands it to Execution if the record names that node or nobody, and refuses it as moved if the record names another, which the wake follows. If the record moves between that look and Execution's load, the load is refused and the entry stays, so a later scan's wake finds the new owner. A node that admits nothing, because it has stopped or is shutting down, refuses it with the reason it would give a message, and the sender drops its route, so the next scan looks again. A wake has no reply and no budget, so a failure of any kind ends it, the entry stays, and a later scan sends another, after the scan's backoff. A wake that met a peer's waiting limit never left, so it owes no backoff, and the next scan sends it.
7. A node loads the actor. At or after the deadline, the library runs the timer when the handler slot is free, with the row chosen by a query in the transaction.
8. The handler succeeds, and its commit deletes the row. An entry no longer needed goes on that run's ticket and is deleted after the ticket's check passes.

Three library runs take the handler slot and run no author code. `Retry` follows a failed firing, spends a retry and moves the deadline by a backoff of 2 s doubling to 2 min, or marks the row as given up and leaves a row naming the timer, and the next run of it is the actor's `on_give_up`. `Reconcile` stores a new entry when the current one woke the actor early. `Cleanup` retires an entry that is not the current one. These three go ahead of messages and timers and take no turn. A due timer and a waiting message take turns.

The scanner holds `wake/scanner.json`, renewed every 20 s and expiring after 60 s. Every node reads it every 20 s, and the first to find it expired wins with a conditional write. Two scanners at once send duplicate wakes, which do no harm.

## Why the order matters

| Rule | What fails without it | Rule switch |
| --- | --- | --- |
| The entry is stored before the commit. | The file lands, the PUT is lost and the node crashes, which leaves a saved timer with no entry. | `ENTRY_WITH_FILE` |
| An entry is deleted only after a passing check. | A replaced owner saves a file under an old epoch and deletes the entry the new owner needs. | `DELETE_WHEN_SAVED` |
| The entry's sequence number lives in memory. | A rollback reuses a name, and a late delete removes the entry a later run relies on. | `REUSE_NAME_AFTER_ROLLBACK` |

A rolled-back run's entry goes at once, because no saved state names it. That includes a run holding its entry when its check fails.

## Models

| Model | Question | Size |
| --- | --- | --- |
| `models/timer_firing.qnt` | Which timer runs next, and what does a failure or a crash leave in the table? One actor on one node, with no bucket. | 13 properties, 14 rule switches |
| `models/timer_entries.qnt` | Does a restorable timer always have an entry while owners change? One actor, three nodes and a network that holds requests. | 5 properties, 9 rule switches |
| `models/timer_scan.qnt` | Does a due timer eventually fire in every fair run, with its wake going where the owner record says or where a route remembers? One actor, two nodes, a wake that can be lost or meet a dead node, an old owner or a node stopped with its process up. | 1 temporal property, 5 rule switches |

Model 1 has three copies of the timer table: the open transaction, the local database and what a restart returns. A commit moves a change to the local database, and only a stored file survives a crash. So a firing can repeat after a crash, and `storedFiringNotRepeated` forbids a repeat only once the firing is stored, on one owner. All of Model 1's properties hold per state, so a model where nothing fires breaks none of them. Model 3 and storm recovery check that a due timer runs.

`scripts/bounded_tlc.py` keeps the limits on every TLC run in a watcher process in its own session. It kills the run's whole process group at the time limit or the size limit, when the disk has under 20 GiB free, or when its caller dies, and it removes the run's temp folder. `quint verify` starts Java children that outlive `quint`, so killing `quint` alone is not enough. An early draft left one running for 12 hours until it filled the disk.

## Results

Measured on November 5 and 6, 2026, on the tree merged with main at `3619c01`. `scripts/check.sh` exits 0, in 3,540 s. The TLC runs come from before the merge, and the model files have not changed since.

| Check | Result |
| --- | --- |
| Scenarios | 35 in Model 1 and 29 in Model 2 pass. |
| TLC races | 6 scripts finished, distinct states in brackets: entry and file (15), old owner's late file (62), rollback and next entry (2,149), wake and new change (5,309), wake and open change (1,096), failure and next firing (306). Each of the 6 removals reports its violation. About 12 s each, in `check.sh`. |
| Model 3 | Measured on November 8, on our copy, with the owner record, the wake, a route and a stopped node added. `timerFires` holds, 13,750 distinct states, finished. Removals: `SCANNER_NEVER_REPLACED` (14,326 states), `SCAN_FROM_NOW` (56,638), `DELETE_ENTRY_ON_WAKE` (4,918), `WAKE_STAYS_ON_SCANNER` (9,888), `STOPPED_TAKES_WAKE` (13,578). |
| Whole model, small | Model 1: 364,301 states, finished, no violation. Model 2: 24,516,505 states, finished, no violation, 1712 s. Removals found at 1,073, 800,114 and 21,406 states. By hand, with `timers_tlc.py`. |
| Whole model, medium | No violation in either. Model 1 stopped at 60 minutes with 26,742,192 states seen and 1,587,164 queued. Model 2 stopped at 90 minutes with 91,826,522 states seen and 46,802,582 queued. |
| Unscripted search | 138 of 138 switch and seed pairs found a violation, across 23 switches and 6 seeds. The slowest took 102 s, for MESSAGES_FIRST. |
| Witnesses | All 17 reached on all 6 seeds, the slowest in 48 s. |
| Unmodified protocol, by search | Clean on 6 seeds for each of Models 1 and 2, with 800 traces a seed. |
| Replay through `ownership.qnt` | 200 traces and 10,723 steps accepted, with 787 claims, 430 of them while the old owner still ran. The replay rejected a false state, and it rejected 147 of 200 traces with SKIP_CHECK. |
| Model-based | 60 traces at 4,515 checkpoints for Model 1, and 60 at 2,392 for Model 2. All 4 and all 3 false states noticed. |
| Trace validation | 24 journals with 1,040 facts through Model 1, and 24 with 1,200 through Model 2. All 7 and all 6 false journals rejected at the false fact. |
| Storms | 120 seeds of 2,000 steps in `check.sh`, with 34 required paths, all reached. Soak: 5,000 seeds, 8,573,128 steps, 33,956 firings, audit clean, every timer on the 6 ordinary actors ended, 165 s on a release build. Recovery does not wait for the poison actor, whose activation hook fails for good. |
| Storms over Messaging | Measured on November 8, on our copy. 400 seeds of 4,000 steps on three nodes or more with a router, with no step standing in for a wake: audit clean, every timer on the 6 ordinary actors and the one only a wake loads ended, 1,615 wakes reached Execution and 1,473 ended short of it, longest recovery 409 s of simulated time. A wake was told the actor had moved in 23 runs and a stopped node refused one in 63. One storm in four leaves stopped nodes up, and one in four starts with a route gone out of date. Those starts also run with no steps after them, on all 100 of their seeds. A soak of 5,000 seeds, by hand: no failure, 21,738 firings, longest recovery 699 s. These do not hold the exact list of probes the storms above do. With a stopped node's refusal taken out, the 50 seeds that start with a stopped owner all fail with no steps after them, and 2 of the 50 fail as full storms, since the rest of a storm mostly takes the route away. |
| Real threads | A timer fires in a loaded actor with its entry stored before the reply and deleted afterwards. A timer set before a shutdown wakes its actor on the restarted node with no message. |
| Real processes | 8 tests in the real-time lane and 11 measurements. See below. |

### Seeds

`scripts/timers_seeds.py` derives each `quint run` seed with SHA-256. Quint's Rust backend can give two seeds nearly the same traces. At 300 traces a seed, the earlier list `0x7,0x11,0x22,0x33,0x44,0x55` had one such pair on Model 1: `0x11` and `0x22` share 287 traces, so it was 5 seeds there. No other pair shares more than 1, and on Model 2 no pair shares any. The overlap does not follow nearness on these models: 42 and 47 share all 300 on Model 2, 41 and 42 share 0, and the thread count changes nothing. On the new list no pair shares more than 4 of 300 on Model 1, or any on Model 2.

| Rate | Earlier list | New list |
| --- | --- | --- |
| Switch and seed pairs that found a violation | 138 of 138 | 138 of 138 |
| Witnesses reached on all 6 seeds | 17 of 17 | 17 of 17 |
| Slowest switch search | 52 s, `TIMERS_FIRST` | 102 s, `MESSAGES_FIRST` |
| Protocol, clean seeds | 12 of 12 | 12 of 12 |

No switch dropped below all seeds, and no witness stopped being reached. The earlier list's overlap made its rates count one seed twice on Model 1.

### Storms, core rules and probes

Timer storms use the harness in [simulation.md](simulation.md). `Swarm::timers(seed)` draws each seed's nodes, timeouts, skew and fault mix, and `TimerKind` lists its steps. `Timers` takes its request and retry times from the seed's `Timing`. The recovery phase already leaves a wedged node with an unfired timer, so these storms have no separate quiet phase. On 5,000 seeds the swarm found no new failure.

`Timers::validate` runs on every node after every step. A stopped process holds no work. Each entry PUT belongs to the open run of a loaded actor, with one out per actor. The election and the listing each have the one request their flags say. An open entry's name carries the actor's epoch and a sequence already handed out. A scan stays within its first wakes, and a backoff stays within its limits.

The core has 33 probes. `timer_storms_keep_the_audit_clean_and_reach_every_required_path` requires its 15 untaken probes to be exact. Over 5,000 seeds, 13 probes across all cores are never taken, two of them in the timers core: a run planned after its actor left, and a scanner record that does not parse.

### What each limit measured

| Risk in the plan | Measured |
| --- | --- |
| G5 in the worst case | 13.0 min of simulated time from the faults stopping to the last firing, the longest of 5,000 seeds. It stacks a dead scanner, lost wakes, backed-off entries and a wake limit as low as 1. |
| A wake burst past the limit | With a limit of 2 first wakes a scan and 7 actors due in one minute, not all had fired after 3 minutes, and all had fired within 3 more minutes. |
| A poison actor | 9 wakes in a simulated hour, each one a claim. The wake backs off to one every 10 min. |
| An entry PUT stalling a busy actor | 43.5 changes a second at a 20 ms bucket, and 18.5 at 50 ms. The table below has the rest. |
| One scanner's limit at real size | 1,000 first wakes a minute. 12,000 actors due in one minute had all fired 705 s after their deadline. |
| S3's 3,500 PUTs a second per prefix | Not measured. Nothing here runs against real S3. |

### Across real processes

`crates/runtime/tests/timer_workload/mod.rs` runs each node as its own operating-system process, on real threads and real files, over gRPC with mutual TLS on loopback. The bucket is the loopback server. Nothing carries a wake but the Router, and a kill is SIGKILL. The file is part of the `messaging` test binary, so its tests take the real-time lane.

| Test | What it shows |
| --- | --- |
| `one_scanner_process_wakes_actors_held_by_other_processes` | A scan on node 1 loads actors on nodes 2 and 3 with no message. Each fires once, at or after its deadline, on its holder, and each entry is deleted. Only node 1 sends wakes. |
| `with_no_scanner_an_unloaded_actor_stays_unloaded_and_its_entry_stays` | The control for that test: with the election off, nothing fires and the entries stay. |
| `killing_the_scanner_process_moves_the_scan_to_another_process` | F2 with the scanner dead. Another process takes the record and sends the wakes. |
| `killing_a_holder_process_moves_its_actors_when_its_lease_ends` | F2 with the holder dead. Its actors fire elsewhere once its lease ends. |
| `a_whole_cluster_killed_and_replaced_fires_what_came_due` | F5. Every process dies past the deadlines, and new nodes with new names and empty disks fire everything from the bucket. |
| `each_change_that_needs_an_entry_waits_for_its_put` | With entry PUTs at 20 ms, 60 changes take at least 1,200 ms. A later deadline stores nothing. |
| `a_stuck_entry_put_holds_its_own_actor_and_no_other` | A PUT that gets no answer fails its message at the entry limit, and another actor on the node keeps working. |
| `a_due_timer_takes_its_turn_beside_a_flood_of_messages` | With hundreds of messages waiting, a due timer goes ahead of them. |

`scripts/timers_step9_controls.py` plants 8 faults in a scratch copy and runs the tests that should notice each one. All 13 pairs of fault and test failed as they should, and the unchanged tests passed. The first version of the flood test passed with a message-first bug planted, because a closed loop of 64 messages leaves the mailbox empty between batches. The test now keeps 900 waiting and counts the messages that start past the deadline.

The measurements ran on one 16-core machine with nothing else working on it, in a release build, on November 8, 2026. They are ignored tests in the same file, and each prints lines that start `RESULT`. Added latency comes from `Store::delay` in the loopback bucket. No request crossed a real network, and real S3 will behave differently.

#### What an entry PUT costs a busy actor

One actor took 32 messages at a time, with another actor beside it sending one at a time. The added latency applies to every bucket request. A new entry for each message means each sets a timer in an earlier minute than the last. Due at once means each sets a timer for now, as an API server would, which fires and clears the entry, so the next needs a new one.

| Added latency | Kind of message | Messages a second | Reply p50 | Reply p99 | Entry PUTs a message |
| --- | --- | --- | --- | --- | --- |
| None | No timer | 3,552 | 8 ms | 29 ms | 0 |
| None | Timer, entry covers it | 2,273 | 12 ms | 39 ms | 0 |
| None | New entry each | 997 | 29 ms | 64 ms | 1 |
| None | Due at once | 662 | 44 ms | 79 ms | 1 |
| 20 ms | No timer | 567 | 51 ms | 176 ms | 0 |
| 20 ms | Timer, entry covers it | 531 | 52 ms | 194 ms | 0 |
| 20 ms | New entry each | 43.5 | 708 ms | 824 ms | 1 |
| 20 ms | Due at once | 42.5 | 727 ms | 829 ms | 1 |
| 50 ms | No timer | 254 | 109 ms | 386 ms | 0 |
| 50 ms | Timer, entry covers it | 243 | 111 ms | 432 ms | 0 |
| 50 ms | New entry each | 18.5 | 1,675 ms | 1,894 ms | 1 |
| 50 ms | Due at once | 18.4 | 1,691 ms | 1,900 ms | 1 |

**The four rows with no added latency were not reproduced on November 10, 2026.** The same test at the same commit, `ec92879`, run three times on each of two quiet machines, gave these ranges:

| Kind of message, no added latency | Messages a second | Reply p50 | Reply p99 |
| --- | --- | --- | --- |
| No timer | 3,481 to 4,141 | 7.0 to 8.3 ms | 15.6 to 22.8 ms |
| Timer, entry covers it | 2,672 to 2,764 | 10.2 to 10.6 ms | 24.7 to 26.4 ms |
| New entry each | 980 to 1,157 | 26.2 to 31.1 ms | 43.0 to 48.8 ms |
| Due at once | 676 to 797 | 38.3 to 43.8 ms | 55.4 to 68.6 ms |

Every p99 is below the table's, by 6 to 24 ms. The rows with 20 ms and 50 ms of added latency came out within a few percent of the table on rate and p50. The code is the same commit, so the difference is the machine or its load on November 8, which was not recorded. These rows are limited by the machine's processors, and their p99 follows load closely. Read the table's first four rows as one run under unknown load. `docs/postgres.md`, "Reply times", has the runs.

A change that needs a new entry runs at most one per PUT round trip, as decision 1 expected: 50 a second at 20 ms and 20 at 50 ms were the ceilings. Against a message with no timer it costs a factor of 13 to 14 at either latency. A timer the current entry covers costs little. The stall stays on its own actor: the actor beside it had a reply p50 of 44 ms against 45 ms beside a busy actor with no timer at 20 ms, and 104 ms against 106 ms at 50 ms. Its p99 reads higher beside the new-entry runs, 173 ms and 383 ms, and those runs have 50 samples, so that p99 is the slowest of them, which appears to be the actor's first load. The longest step on the core thread was 1 ms throughout.

An entry PUT the bucket never answers holds its actor for 31,254 ms at the real limit of 30 s. The limit is checked when a request ends, so it can run over by up to a request's own limit. Eight messages behind it on the same actor waited 31,256 ms, and they then succeeded. The actor beside it stayed at a p50 of 2.4 ms and a maximum of 4.9 ms.

#### How late a timer fires

| Case | p50 | p99 | Most |
| --- | --- | --- | --- |
| Loaded, 900 messages waiting, 20 timers | 0 ms | 14 ms | 14 ms, with at most 1 message past the deadline |
| Unloaded, idle time 300 s, scan 60 s, 120 timers | 1 ms | 26 s | 30 s |
| Unloaded, idle time 5 s, scan 60 s, 120 timers, first run | 28 s | 56 s | 56 s |
| Unloaded, idle time 5 s, scan 60 s, 120 timers, second run | 84 s | 114 s | 114 s |

G5's second and minute hold at production's settings. An idle time shorter than a scan breaks the minute. The entry names a minute, so a scan can wake the actor ahead of its deadline, and the actor then unloads and waits for the wake's backoff of 60 s. The two runs at 5 s differ because of where the scan falls in the minute. Production's idle time is 300 s.

#### How many actors one scanner can wake

Actors held by two other nodes, all due in one minute, at production's settings but for an idle time of 5 s, so that they unload first.

| Actors | 10% fired | 50% | All fired | Most sends waiting on one peer | Longest core step | Longest lease renewal gap |
| --- | --- | --- | --- | --- | --- | --- |
| 1,000 | 16 s | 17 s | 18 s | 325 | 2 ms | 3.3 s |
| 3,000 | 18 s | 78 s | 141 s | 682 | 3 ms | 3.3 s |
| 12,000 | 102 s | 345 s | 705 s | 500 | 4 ms | 3.3 s |

The limit is the 1,000 first wakes a scan, once a minute, and the nodes keep up with it. A lease renews every 3.3 s, so the gaps show renewals on time. The test bucket lists 3 keys a page where S3 lists 1,000, so a scan here makes about 330 times as many LIST requests.

#### The limit on waiting sends

A scan's wake waits on its peer until the actor is claimed there, and a wake sent again adds a second send for the same entry. So the sends waiting on a peer grow whenever a scan adds more than the peer claims. A peer that claims fewer than about 17 actors a second, with more entries due than the limit, can reach the limit of 10,000.

| Peer, with 12,000 actors due unless noted | Most sends waiting | Passed the limit | Fired before the bucket recovered | After the bucket recovered |
| --- | --- | --- | --- | --- |
| Healthy, 12,000 actors over two peers | 500 | 0 | All | Not needed |
| Owner writes take 1.5 s, inside the 2 s request limit, 6,000 actors | 1,000 | 0 | All, by 387 s | Not needed |
| Owner writes take 1 s, and the peer loads one actor at a time | 10,000, by 334 s | 91 sends | 331 | All in 333 s |
| Owner writes take 5 s, past the 2 s request limit | 10,000, in 764 s | 1,619 sends, 1,599 of them after recovery began | None in 764 s, with 26,732 wakes dropped | All in 414 s |

The real limit can fill. It took a peer whose claims have stopped keeping up, and in these runs every actor got its wake once the peer recovered, so what seed 4693 found at a limit of 1 did not last here. These runs do not show a case where the limit keeps a key out for good, and they do not rule one out.

#### Where woken actors load

1,000 actors were held by two nodes. Both were killed, and four new nodes started after the deadlines. All 1,000 fired on one node, the scanner, within 1.6 s of the first node starting. The other three took none. Messaging places an actor elsewhere only when a node refuses it for lack of room, so a woken actor no node owns stays on the scanner's node until that node has loaded 10,000 actors.

### Planted bugs

`scripts/timers_planted_bugs.py` plants one bug at a time in a scratch copy, with no test-only branch in production code, and runs each test type regardless of the others. A bug the storm test misses also gets a soak of 1,000 seeds. Yes means that test type failed on the bug. Hung means the tests ran past their limit of 1,800 s, which is not counted as a catch. The probe list column means the storm test failed at its exact list of probes alone. Any change of behavior can do that, so it is not counted as a catch either.

| Bug | Unit | Written | Storm | Model-based | Journal | Soak | Probe list |
| --- | --- | --- | --- | --- | --- | --- | --- |
| The minute uses a local offset | Yes | Yes | Yes | Yes | Yes |  |  |
| A scan stops one minute early | Yes | Yes |  |  |  | No | Yes |
| A scan drops the continuation token | Yes |  |  |  |  | No | Yes |
| A failed entry PUT counts as stored | Yes | Yes | Yes |  |  |  |  |
| A conflict on an entry PUT fails the handler | Yes |  |  |  |  | No | Yes |
| The sequence resets after a rebuild | Yes |  | Yes | Yes |  |  |  |
| The core's earliest deadline is not updated after a rollback's rebuild |  |  |  |  |  | No |  |
| A scanner read's answer leaves the election marked as running | Yes | Yes | Yes |  |  |  |  |
| A retire goes out at the commit | Yes | Yes | Yes | Yes | Yes |  |  |
| A failure's attempt is not saved |  | Yes | Yes | Yes | Yes |  |  |
| A library write of the current entry does not set the write flag |  | Yes | Yes |  |  |  |  |
| A scan stops at a key it cannot parse | Yes |  |  |  |  | No |  |
| A reconcile skips its test at run start |  |  |  |  |  | No | Yes |
| An actor name with a slash is not encoded | Yes |  | Yes |  |  |  |  |
| A wake takes a mailbox place | Yes | Yes | Yes | Yes |  |  |  |
| A reconcile runs while a handler runs | Yes | Yes | Yes |  |  |  |  |
| The backoff uses the monotonic clock |  |  | Yes |  | Yes |  |  |
| ENTRY_WITH_FILE: a commit does not wait for its entry | Yes | Yes | Yes | Yes |  |  |  |
| SKIP_ENTRY_ON_EARLIER: an earlier deadline gets no new entry | Yes |  | Yes | Yes | Yes |  |  |
| ENTRY_ROUNDS_UP: an entry's minute rounds up | Yes | Yes | Yes | Yes | Yes |  |  |
| WAKE_DELETES_AT_ONCE: a wake from another entry deletes it with no check | Yes | Yes | Yes | Yes |  |  |  |
| REUSE_NAME_AFTER_ROLLBACK: a rollback gives its name back | Yes |  |  | Yes |  | Yes |  |
| CLEANUP_ON_ARRIVAL: a cleanup does not look at the saved name |  | Yes | Yes |  |  |  |  |
| FIRE_EARLY: a timer runs before its deadline |  | Yes | Yes | Yes | Yes |  |  |
| ANY_ORDER: the latest due deadline runs first |  |  | Yes |  |  |  |  |
| KEEP_ROW_AFTER_FIRE: a success leaves its row |  | Yes | Hung | Yes | Yes |  |  |
| NO_RETRY_SPEND: a failure spends no retry |  | Yes | Yes | Yes | Yes |  |  |
| RETRY_FOREVER: no retries left does not end it |  | Yes | Yes | Yes | Yes |  |  |
| RETRY_NOT_FIRST: a message goes ahead of a retry run | Yes |  | Yes |  |  |  |  |
| NO_BACKOFF: a retry does not wait |  | Yes | Yes | Yes | Yes |  |  |
| TIMERS_FIRST: a timer never gives way to a message | Yes |  | Yes |  |  |  |  |
| MESSAGES_FIRST: a message never gives way to a timer | Yes |  | Yes | Yes |  |  |  |
| SCANNER_NEVER_REPLACED: an expired record is never taken | Yes | Yes | Yes |  |  |  |  |
| SCAN_FROM_NOW: a new scanner starts at this minute | Yes | Yes | Yes |  |  |  |  |
| DELETE_ENTRY_ON_WAKE: a wake removes its entry | Yes | Yes | Yes |  |  |  |  |

These rows ran at `ec92879`, on a 16-core machine with two other planted-bug scripts beside this one. Of the 35 bugs, unit tests caught 23, written tests 21, storm tests 27, model-based tests 16, journal tests 11. The soak ran on the 7 bugs the storm test missed and caught 1 of them. The exact probe list changed on 4 bugs, which says that the run changed and that the audit saw nothing wrong, so those do not count as catches. Nothing caught 2, which are "The core's earliest deadline is not updated after a rollback's rebuild" and "A reconcile skips its test at run start". Unit tests alone caught "A scan drops the continuation token", "A conflict on an entry PUT fails the handler", "A scan stops at a key it cannot parse". Storm tests alone caught "ANY_ORDER: the latest due deadline runs first". The bug "KEEP_ROW_AFTER_FIRE: a success leaves its row" made the storm test hang, because a row that is never deleted fires forever, so it is marked Hung and not counted. Written tests finished on it, with 15 failing.

Two bugs passed every test that looks for a fault. One skips updating the Timers core's earliest deadline after a rebuild. A rebuild reopens the same committed database, so reading the code says the value it skips is the value already held, and this bug as planted appears to have no effect a test could see. The other runs a reconcile with no test at its start. An unneeded reconcile still follows the entry rule, so it costs one extra PUT and one retire, and only the probe list noticed it.

Since the merge the model-based traces use derived seeds, and they catch 16 bugs where seed 47 caught 19, so the choice of seed moves that count. A planted bug in the election's flag shows `Timers::validate` can fail: seed 0 stops at "node 1 broke a core rule: 0 scanner reads, with electing true".

The same person chose the bugs and wrote the tests, so these rates are not an estimate of how many unknown bugs the tests would catch.

## What the tests leave out

- **Model-based exclusions:** an out-of-date hint, a timer handler's own writes in Model 1, an unload, a lost PUT while its sender lives, and any rollback except when a check comes next and passes. Time jumps only when nothing is in the network.
- **Wakes over Messaging:** `models/messaging.qnt` and its journals and traces have no wake. Model 3 has one, in the abstract. The core's written tests, `storm_over_messaging`, four written schedules and the real-thread tests are what run a wake's real path.
- **Journals cannot express:** a message-less run that finds nothing due because of a stale hint, a rollback's error ticket in Model 2, a handler's writes as they happen, a store with commits after its capture, a restore as anything but one step, retries and lost requests, and the scanner and wakes. Model 3 has no journal.
- **Model 1:** no entries, no time bounds, a backoff of one tick, and no reconcile or cleanup in the turn rule. The audit's rule on turns and storm recovery cover those.

## How the code differs from the plan

- Execution's effects are `PlanEntry`, `EntryStored`, `EntryFailed`, `Retire` and the like. `Input::Load` and `Output::WakeMoved` exist, because a wake can arrive at a node that is not the owner.
- The simulator's steps are `Scan`, `DeliverWake`, `WakeArrives`, `Load` and `LoseWake`, because `Step::Wake` was taken. With a router on a node, `Scan`'s wakes travel as frames and these other steps are not used. `ExecTuning.scanner` is off by default, so Execution's journals do not change.
- The test actor takes a count of failures with each setting, in place of `FailNextFiring`.
- `names.rs` came with step 4, because the core needs it and it touches no database.
- A failed check rolls back a run holding its entry and deletes that entry. Model 2 says so too.
- A due timer found at commit counts for the turn rule at once, and an empty timer run takes no turn. Model-based tests and storms found both as bugs.
- Library runs go on the runtime's commit lane, so a long one does not hold the core thread.
- `Config.elect` lets a test leave the scanner election out.
- A wake before the node had a lease used to be ignored, so with a router its sender would have waited for ever. Soak seed 293 found this. It now answers as refused, and `a_wake_before_the_lease_is_ready_says_it_was_dropped` keeps it.
- A lease renewal with 1 ms of lease left got a request limit of 0 and asked for the next timer at once. Soak seed 393 found this before the merge, main fixed the same line from its own seed 169, and this branch takes main's form. `a_renewal_with_one_millisecond_left_does_not_ask_for_a_timer_at_once` stays, because main's fix has no written test of its own.

## Limits

- **Across machines:** a wake crosses nodes through the Router in the simulator, and across real processes over gRPC with mutual TLS on loopback in `timer_workload`. No run has crossed real machines.
- **Placement:** a woken actor no node owns loads on the scanner's node. A node with no room refuses it, and the scanner reads leases and sends it to the node with the most room. It gets no wait for room and no time budget, and any ending other than a loaded actor drops the wake, so the next scan does the retrying. After a whole-cluster restart, 1,000 of 1,000 woken actors loaded on the scanner's node. A node with no Messaging still loads only on itself and drops a wake for an actor another node owns.
- **A wake's end:** a wake ends at the claim or at a loaded actor, so a load that fails after its claim says nothing to the scanner. The next scan offers it again, after the backoff of 60 s doubling to 600 s.
- **A scanner cut off from its peers:** an elected scanner that can reach the bucket and not the other nodes keeps its record, so no other node scans. While that lasts, a timer on an unloaded actor another node owns does not run, though that node is up and joined to the rest. In the simulator no such timer ran in 3 hours on 20 of 20 seeds. It runs within the backoff once the split ends. Nothing here tells a scanner to give up its record for this, and a wake looped back had the same limit.
- **A stopped node stays up:** nothing here ends the process of a node that has stopped, and it rejoins only by a crash and a boot. `Event::Stopped` says so to whoever runs the node, and acting on it is theirs. A wake that reaches it is refused, and once its lease has run out a lookup lets another node take the actor.
- **A drain whose process stays up:** a node shutting down refuses a wake and goes on renewing its lease while its process lives. So a timer on an unloaded actor whose record names it waits until the process exits, which is how a drain ends.
- **A wake's share of a peer:** wakes stop at half of a peer's waiting limit, so that callers always have the other half. Past that a wake never leaves and the next scan sends it, a minute later. At the default of 10,000 no run has come near this. With the limit scaled down to 4, twelve due at once on one peer all ran within 12 minutes, on 100 of 100 seeds.
- **Routes:** a wake adds to the scanner's route table, which has no size limit and no expiry, as a send does. A scanner comes to hold a route for every actor it has woken on another node. Not measured.
- **What an arriving wake is trusted for:** a node checks that a wake's entry is a wake key naming its actor, and nothing about who sent it beyond the transport's certificate. A peer with a certificate can have a node delete an entry of that actor's other than its current one, which is less than a node's bucket credentials can do.
- **Giving up:** a timer out of retries keeps its row, marked, until the actor has run `on_give_up`, and a row under `GAVE_UP_PREFIX` names it until the actor forgets it.
- **Audit:** its turn and mailbox rules read Execution's own view, so those two depend on the code they check.
- **Real S3:** the bucket here is `MemoryBucket` or a loopback server around it. `crates/s3/tests/real_s3.rs` has not been run.
- **Other scripts:** `storage_models.py` and `execution_models.py` start TLC with no watcher. They use `subprocess.run(timeout=...)`, which kills `quint` and leaves its Java children running. Their sizes finish within their limits, so this has not happened, but a timeout or a killed caller would leave Java running.
- **Coverage:** every result covers only the executions it explored. None proves a property for all schedules or all sizes.
