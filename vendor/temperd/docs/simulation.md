# Simulation framework

This page covers what every storm shares: `storm` in [ownership.md](ownership.md) and [storage.md](storage.md), `exec_storm` in [execution.md](execution.md), and `messaging_storm`, which carries messages between nodes over a simulated network. The code is in `crates/dst/src/scenarios/`:

| File | Contents |
| --- | --- |
| `mod.rs` | Written races, `storm`, its step generators and `recover`. |
| `swarm.rs` | `Swarm`, `StormKind`, `ExecKind`, `MessagingKind` and `Weighted`, the one weighted choice every storm and tour uses. |
| `quiet.rs` | The quiet phase. |
| `execution.rs` | `exec_storm` and `exec_recover`. |
| `../timers_scenarios.rs` | The timer storm and its recovery phase. See [timers.md](timers.md). |
| `messaging.rs` | `messaging_storm`, `messaging_recover` and the client that retries. |
| `tours.rs` | Schedules for the storage models to follow. |

`crates/dst/src/schedule.rs` has `Schedule` and `stream_seed`, and `crates/dst/src/checks.rs` has what the harness checks after every step.

## Streams

A storm draws each kind of choice from its own stream. `Schedule::stream(seed, label)` seeds a stream from the run's seed and a label, mixed by `stream_seed` (FNV-1a over the label, then SplitMix64's finaliser).

| Label | What it draws |
| --- | --- |
| `swarm` | The run's configuration. See below. |
| `class` | The kind of the next step. |
| `pick` | Which enabled step of that kind runs. |
| `work` | The workload's values: programs, ids, targets. |
| `fault` | The faults' values: skew, power-loss seeds, pause and crash choices, time moves. |
| `limits` | Execution's limits (`exec_tuning_for`). |
| `net-limits` | Messaging's limits (`messaging_tuning_for`). |
| `quiet`, `recover` | The phases after the faults. |
| `disk` | SQLite's random generator on each node's disk, mixed with the node. |

Drawing more from one stream moves no draw of another. A change to the workload leaves the faults where they were, and a new stream moves no old one. The option lists still come from the cores' state, so a change to a core can still change a run from that point on.

A saved schedule does not depend on any of this. `Cluster::trace` records the steps, and `replay` runs them.

`each_stream_has_a_seed_of_its_own_and_the_mix_is_stable` pins two values of `stream_seed`. A change to the mix or to a label moves every storm seed, and with it every seed these docs quote.

## Swarm

`Swarm::storm(seed)`, `Swarm::execution(seed)` and `Swarm::messaging(seed)` draw one configuration per seed from the `swarm` stream. Each storm has its own enum of step kinds, `StormKind`, `ExecKind` and `MessagingKind`, and matches on it with no wildcard, so a kind cannot be drawn by a storm that does not handle it. A kind left out of its weight table is never built, and the compiler warns.

| Setting | Values |
| --- | --- |
| Nodes | 2, 3 or 4. Nodes 1 and 2 always boot. |
| Lease | 3 s, 10 s (twice as likely) or 20 s. Renewal at 33% of it. |
| Request limit | A 20th, a 5th or a 3rd of the lease, and at least 100 ms. |
| Retry delay | 50 ms, 250 ms or 1 s. |
| Widest clock skew | 1 s, 8 s or twice the lease. |
| Pauses, crashes, power losses | Each on in 3 seeds of 4. A stopped process is always restarted. |
| Loss, damage, hiding, lease jumps, skew, handoffs, blocked handlers, disk errors, shutdowns | Each on in 3 seeds of 4. |
| Rate of losses, node faults and skew | 1, 2 or 4 times the base rate. |

The ownership timeouts are `temperd_ownership::Timing`. Production uses `Timing::default()`, which is `LEASE_MS`, `RENEW_MS`, `REQUEST_MS` and `RETRY_MS`. `temperd_storage::Config::timing` carries them to `Node`, and storage's request limits start from the same request time. `Tuning::timing` and `Tuning::disk_seed` travel in `Step::Configure`, so a replay uses them. Both have serde defaults, so schedules saved before them still load.

`Swarm::messaging` turns more off, because few messages live long enough under every fault to cross the network, get refused and cross it again. Odd seeds have no pauses, crashes, power losses, lease jumps or shutdowns. Seeds with a remainder of 3 modulo 4 also have no network faults.

`temperd-dst storm SEED STEPS` prints the seed's swarm.

## Core rules

`Ownership::validate`, `Storage::validate`, `Execution::validate`, `Timers::validate` and `Messaging::validate` check the rules that hold after every step of each core. They only read. The harness calls them on every node after every `Step`, and a broken rule ends the run with the schedule.

| Core | Rules |
| --- | --- |
| Ownership | Live if and only if it holds a lease. Only a live process holds actors. A stopped process has no requests. `lease_busy` matches the one lease write in flight. Each request matches its actor's state. A claiming actor has one request. A held actor checks if and only if one check or handoff write is in flight, has replies and checks only after its restore, and never checks while a retry waits. |
| Storage | Each request belongs to an activation held here. One request per actor, and `in_flight` agrees. No retry waits while a request is out. Nothing is built, bound or closing before the install. Durable, built and committed commits are in order. Unconfirmed files are consecutive, above the durable TXID, in `covers`, and end at the newest file built. No unbound reply is covered by a file. A stored final snapshot means closing and nothing left to upload. |
| Timers | A stopped process holds no work. Each entry PUT belongs to the open run of a loaded actor, with one out per actor. The election and the listing each have the one request their flags say. An open entry's name carries the actor's epoch and a sequence already handed out. A scan stays within its first wakes, and a backoff within its limits. |
| Execution | Not admitting while shutting down. The count of actors waiting for room is right. The queue holds each actor once, and exactly the actors marked queued. A queued actor has not begun loading. An activation exists exactly from the claim's win to the unload. No handler, hook or held reply without one. A handler runs only in `Ready`, and a hook only in a build. A failed hook or a sent close means `Closing`. Every piece of outstanding work belongs to its actor. |
| Messaging | A stopped core has no sends. A route names another node. A send's target is never this node as a peer. A send stays under the refusal limit, and may wait only after a refusal. A resolving send is in its lookup. An opening send's connection is opening, and a waiting send's connection is open. A waiting send has an attempt out. A send waits out a delay only inside its budget. A send picking a node has a refusal and a read of the leases out. The waiting counts per peer are right. Each lookup has one read out, and each such read has a lookup. Each message held here waits on exactly one thing, and the held count is right. |

Each rule set caught a planted bug at seed 0 of its storm: a check that stays marked after an unknown result (ownership), `in_flight` not cleared on a response (storage), and a room-waiting count that stops going down (execution). For Messaging, on its first failing seed: a held count that stops going down (seed 0), a waiting count per peer that stops going down (seed 1), and a give-up that writes a holder (seed 3).

## Code probes

Each core records the rare branches it takes, such as a lease read back after an unknown write, a claim lost to a peer unseen, a listing over several pages, or a hook past its limit. A probe decides nothing, so adding one changes no run. The crate `temperd-probe` has the `probes!` macro and `Reached`, a bit per probe. Each core declares its probes once with `probes!`, which gives the enum, `ALL` and each probe's name from one list, so no probe can be left out of `ALL`: `temperd_ownership::probe::Probe`, `temperd_storage::core::Probe` and `temperd_execution::core::Probe`. Each core's `probes()` lists the ones taken.

The harness adds every probe a node took to `Cluster::coverage`, after each step and before a node dies. `temperd-dst soak`, `soak-execution` and `soak-messaging` print how many runs took each, then the probes no run took. `all_probes` lists them all.

The storm tests require the probes no run took to equal a written list, `NEVER_TAKEN`, so a probe that starts or stops being taken fails the test. A fix to a rare branch should start with a probe on it, so that a sweep shows a storm reaches it.

## Quiet phase

`storm` ends its faults with `quiet` before `recover`. Paused nodes resume. Nodes that are down or stopped restart, and a close whose final snapshot is stored finishes, as a supervisor and Execution would do. No live node is restarted. Then, within 12 leases plus twice the widest skew:

1. Every reply handled on an activation that still runs on a live node is released.
2. Each actor takes a write on the nodes running now. A node claims it if nobody serves it. A client's claim is offered only when nothing else can run, so time moves while claims are routed. A write whose node loses the actor is sent again under a new id.

`drive_until` runs both waits. It fails, naming what is missing, if the time budget or its limit of 20,000 steps runs out first.

`recover` then kills every node, as before. Without the quiet phase, a node that is up but wedged would die in `recover` before anything noticed. `exec_storm` already had this check in `exec_recover`.

## Results

Measured on November 5, 2026.

| Run | Result |
| --- | --- |
| `storm`, seeds 0 to 999, with swarm, rules, probes and the quiet phase | All pass. |
| `storm` soak, 400 seeds of 1,000 steps | 237,447 steps, audit clean. Every required path reached, 400 of 400 through the quiet phase. 10 probes never taken, the same 10 as before the swarm. |
| `exec_storm`, 200 seeds of 1,500 steps | All pass, after the fix below. 11 probes are never taken. |
| `messaging_storm` soak, 5,000 seeds of 1,500 steps, on November 6, 2026 | 5,071,390 steps, audit clean, no rule broken. 62,810 replies, 231,707 never ran, 70,336 unknown. 16 probes never taken over 5,000 seeds, 19 over the 200 seeds the test runs. |
| `scripts/check.sh` | Exits 0. |
| Before the swarm: `storm` soak, 400 seeds, and `exec_storm`, 200 seeds, with rules and probes | All pass. No rule broke on the earlier schedules. |

Probes no storm takes: a lease record naming another node, a peer lease naming another node, epoch exhaustion, a regressing TXID, a refused eviction, an unknown object name, a listed object gone, a different file under a TXID, and a conflicted upload that reads back missing. `storm` also never sees a handoff write conflict. `exec_storm` never sees a commit failure, or a file waiting behind an upload. The first five need a fault the simulator does not model or would mean a bug. No storm injects a commit failure, so only written tests cover that path.

With the swarm, random schedules stopped reaching "a reload waited for a rollback", which 4 of 200 seeds reached before. `exec_storm` starts some seeds with `reload_behind`, a written race. It now covers rollbacks as well as commits, captures and checkpoints. While the rival claims, node 1's requests wait until the claim has landed, so that node 1's check fails after it. Before, node 1's check could land first and pass, and the race reached its path only for checkpoints.

The startup probe failed in 400 of 400 `storm` seeds. One lost or failed response during the probe stops the process, because the probe cannot tell a store that ignores conditions from a transient error. A supervisor restarts it.

## Defects found

**`exec_storm` seed 169: a renewal with a deadline of now. Fixed.** `Ownership::send` gives a lease renewal `min(request_ms, remaining / 2)`. In seed 169 (lease 10 s, request limit 3,333 ms) three read-backs of node 3's first lease write take about a whole lease. The last one finds the write landed, and `accept_lease` takes a lease with 1 ms left. The renewal is already due, so the next timer sends one with a deadline of 0 ms. `next_wakeup_ms` then returns 0, and the harness stops the run: a node must not ask for another timer at once after one ran. At the next timer the core would give the renewal up as failed before anything could answer it. Production timing makes the case unlikely, not impossible. `Ownership::send` now gives a request at least 1 ms, so the next timer finds the lease expired and the node stops as usual.

## Limits

- Rules are checked after each `Step`. A state inside one `Node::pump` or `Engine::step` that breaks a rule and is repaired before the step ends is not seen.
- The swarm moved every storm seed. The results in [storage.md](storage.md) and [execution.md](execution.md), including the soak seeds 973 and 3497 that caught planted bugs, were measured before it and point at other runs now.
- The quiet phase covers `storm`. It does not check how fast a cluster recovers, only that it does within its budget.
- Swarm values are a fixed menu. Nothing searches the space between them.
