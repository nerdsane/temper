# Ownership

`models/ownership.qnt` is the specification. Run every gate with:

```sh
scripts/check.sh
```

| Crate | Contents |
| --- | --- |
| `crates/ownership` | The protocol. `Ownership::step(now, event) -> Vec<Effect>`. No I/O, clock reads or tasks. `Now::sample` reads time through the SDK. `store.rs` holds `Operation`, `Response` and `ObjectStore`, the trait every store implements. |
| `crates/dst` | The simulation harness, the audit, the Quint driver and the observation journal. |
| `crates/s3` | `Bucket`, which runs `Operation`s with the AWS SDK. A deployment can use it or `PostgresStore`. |
| `crates/postgres` | `PostgresStore`, which runs `Operation`s as SQL on one table. `docs/postgres.md` describes it. |

## The store interface

A node calls its store in two places: the runtime carries out each `Operation` an engine sends, and a start raises the boot counter. Both go through `ObjectStore`, defined beside `Operation` in `crates/ownership/src/store.rs`:

```rust
pub trait ObjectStore: fmt::Debug + Send + Sync {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a>; // a boxed future of `Response`
}
```

It is called as `store.execute(&op).await`. A node holds its store as an `Arc<dyn ObjectStore>`. `Runtime::start`, `Runtime::start_with_messaging` and `temperd`'s `Builder::bucket` take any type that implements it, so a caller that passes a `Bucket` writes what it wrote before. An `Arc` of a store is a store too. What the trait asks of a store is what the layers above already assume of S3: each call is one indivisible step with nothing held open between calls, and any failure answers `Response::Failed`, an unknown outcome.

The simulator doesn't use the trait. Its store, `MemoryBucket`, answers synchronously inside `Cluster`, and stays as it was.

Results, measured on 5dfe059:

- `crates/temperd/tests/memory_store.rs` runs a node on a map written in the test that implements `ObjectStore`, with no S3 client or server in the run. It gets its boot number, takes deposits, and a second start under the same number, on an empty folder, gets boot 2 from the same map and finds the balance there. It does not compile without the trait.
- Every existing test and both example apps compile with no edit, because the signatures are generic.

What the tests leave out:

- The contract scripts in `crates/s3/tests/contract.rs` still compare `Bucket` with `MemoryBucket` directly. They don't run through `ObjectStore`.
- The in-memory store in the test doesn't check checksums, so a refused upload isn't exercised on it.
- `Bucket` and `PostgresStore` are the stores behind the trait that do real I/O. The test's map answers at once, so slow answers and the request limit are exercised only on S3 and Postgres.

## Determinism

`cargo determinism check -p temperd-ownership -p temperd-storage -p temperd-simdisk -p temperd-dst -p temperd-s3 --all-targets` passes with no `#[expect]` opt-outs, and `scripts/check.sh` fails if one appears. The cargo frontend in `determinism/cargo` is left out of `default-members` because it reads its configuration from the environment.

`crates/s3` and its contract test use Tokio and real time. They are outside the simulation.

## Simulation

`Cluster` runs on one thread with no real I/O.

- **Store:** `MemoryBucket` applies conditional creates and compare-and-swaps atomically. ETags are content hashes, as on S3.
- **Time:** each node has a `NodeClock` implementing the SDK's `Clock`, installed with `scope` while that node runs. A paused node's monotonic clock stands still while its wall clock moves. `Step::SkewWall` moves one wall clock.
- **Scheduling:** a `Step` applies a request to the store, delivers its response, loses the response of an applied request, or drops an unapplied one. Each is a separate choice, so a write can land after its sender paused, crashed or gave up.
- **Randomness:** `Schedule` draws from the SDK's seeded entropy, with one stream per kind of choice. A seed determines the run and its configuration (`Swarm`: nodes, timeouts, skew and faults), and `Cluster::trace` is a JSON schedule that reproduces it. See [simulation.md](simulation.md).
- **Timeouts:** `Ownership::with_timing` takes a `Timing`. Production uses `Timing::default()`, the constants `LEASE_MS`, `RENEW_MS`, `REQUEST_MS` and `RETRY_MS`. Storms vary them per seed.
- **Storage:** each node runs real actor storage on an in-memory disk. See [storage.md](storage.md).

`Audit` observes applied store operations and the client history, independently of the core. It fails a run on:

- two owners in one epoch
- a handler running without a claim
- a reply not eligible when its check was submitted, or whose GET did not name its activation
- a reply not durable
- an upload or a restore that loses acknowledged history
- a non-linearizable client history

After every step the harness also runs `Ownership::validate` on every node, and adds the core's code probes to the run's coverage. See [simulation.md](simulation.md).

```sh
temperd-dst storm SEED STEPS [SCHEDULE.json]   # one run
temperd-dst soak SEEDS STEPS                   # many runs, with counts per protocol path
temperd-dst replay SCHEDULE.json               # step through a saved run
```

`crates/dst/tests/storm.rs` asserts that storms reach each protocol path, that the probes no storm takes are exactly the listed ones, that a seed reproduces a run, and that a saved schedule replays exactly. `crates/dst/tests/ownership.rs` holds written schedules for specific races and the negative controls, which inject a forged check, an unchecked read, a lossy restore and a store that ignores conditions, and require the audit or startup probe to reject them.

## Model-based tests

`models/mbt.qnt` imports the specification and generates schedules. `mbt::drive_itf` executes each input from the ITF trace, then compares the owner, epoch and histories in the store, each node's mode and restored state, and each client operation.

| Init | Schedule |
| --- | --- |
| `mbtInit` | Node 2 takes over from node 1, with both clients interleaved. |
| `lateInit` | A passing check is held across a takeover. A later read on the old owner must not use it. |
| `raceInit` | After a handoff, both nodes claim. One wins and the other forwards. |

Rust releases a passing batch inside the check callback, so the driver holds a passing response until the model's `release` and delivers a failing one at `checkResponse`.

## Trace validation

`Cluster::record_observations` journals facts from a run: applied writes, owner reads, the batch each check froze, restored histories, handler views and replies. `scripts/conformance.py` turns a journal into a Quint run of `checked(fact)` from `models/observations.qnt`, which takes the matching specification action, compares the observed values and asserts `safety` after every fact. A rejection names the first failing fact and its Rust step.

The suite journals seeded takeovers, seeded handoff races, a lost claim response, a late read and a late upload.

```sh
python3 scripts/conformance.py check [--seed N --traces N --rust-traces N]
temperd-dst capture SEED SCHEDULE.json OBSERVATIONS.json
python3 scripts/conformance.py validate OBSERVATIONS.json
python3 scripts/conformance.py from-rust SCHEDULE.json
```

The suite also requires five negative controls to fail: a false owner in a model trace, a stale reply and a wrong returned history edited into a journal, and journals from real Rust runs with a forged check or an unchecked read. Those last two run with `Audit::record_only`, so trace validation has to find the defect without the audit's help.

## Node identity

The operator gives a node its number. The bucket gives each start its boot number. A process is the two together, and `Ownership` takes it as `Process { node, boot }`.

`boot::Raise` in `crates/ownership/src/boot.rs` raises `boots/<node>.json` with one read and one conditional write: `Absent` if there is no counter yet, or `Matches` the ETag it read. `System`'s builder runs it last in `start`, after every setting has been checked, so a start with a bad setting spends no number. A start that cannot reach its bucket returns `StartError::NoBootNumber` and does not start. It tries five times, each with `REQUEST_MS` and with `RETRY_MS` between, and a conflict counts as a try.

A write whose answer was lost is read again and never trusted, because a write that landed and one that did not look the same from here. A number is therefore sometimes skipped, and never given twice. `models/boot_counter.qnt` checks this against late-landing writes, lost answers and racing starts, with `scripts/boot_model.py`, and the switches that drop the condition or trust a lost write both violate it.

The counter sits outside `nodes/`, because Messaging lists `nodes/` to find leases.

Each start leaves two things in the bucket: the raised counter, and one object from the startup probe, `probes/<node>/<boot>`. Nothing cleans up the probes.

### Two processes with one number

Don't do this. Each running node needs its own number. No check at start can tell a second process from a restart, so a second process is treated as a restart:

1. It raises the counter, gets a higher boot number and takes over the lease at once, with no wait.
2. The first process's actors fail their ownership checks from then on, so it can't answer as an owner.
3. At its next renewal, within `RENEW_MS`, its write conflicts. It logs that it stopped, closes its port and abandons its handlers. A call waiting on it ends with an unknown outcome, and a later call ends as never-ran with `ShuttingDown`.
4. Peers holding a connection see it break, read the lease again and reach the second process.

This is safe, and it won't run properly. Nothing acknowledged is lost, and a supervisor that restarts whichever process stopped makes the two take turns stopping each other, every few seconds. Each process logs both ends of its life:

```text
temperd: node 7 boot 3 started
temperd: node 7 boot 3 stopped: could not establish the node lease
```

`System::stopped` tells the application the same thing, so a process can exit and let its supervisor start it again. A node number whose boot number keeps climbing, with this stop line, is what two processes with one number look like. `crates/temperd/tests/real_threads.rs` runs this, with separate data directories and with one shared.

### A deleted counter

The counter starts again from 1. The startup probe for that number is still in the bucket, so the start logs `S3 startup conditional-write probe failed` and stops, rather than run under a number that already ran. Each such start raises the counter, so restarts walk past the old numbers and one runs. A number with no probe is not caught: the probes were deleted too, or the earlier process died before its probe landed, in which case it never held a lease.

### The startup check under a failing store

The startup probe's four writes (Create if absent, a Duplicate that must be refused, a Replace of the stored version, a Stale replace that must be refused) and the lease read after them each go to the store once. Before 1 December any request that failed, a lost answer or a timeout included, stopped the start, so under a slow or faulty store a node could stop and restart without end (t-v2-startup-check-stops-on-one-store-failure: v2's `a_node_rides_out_one_failed_write_of_its_startup_check` failed on every seed).

Now a failed request is asked again `retry_ms` later (`lease.rs` `retry_check`, probe `StartupCheckRetried`); the node holds no lease while it checks, so it can wait. A Duplicate or a Stale can never store against a store that keeps its conditions, so it is sent again as it was. A Create or a Replace may have landed, so it is read back first: each probe write carries the start's nonce, 128 bits drawn at random for that start alone (through the determinism SDK: from the machine in production, from the node's seed in a simulation, `Event::Start { nonce }`), beside the step, and the start goes on only if the object is its own write of that step (`StartupCheckOwnWriteLanded`). Anything else stops it as before. A Create or Replace refused after a lost answer is also read back, as it may have been refused for its own earlier write landing late. The lease read is retried only while the node starts, and so is the lease write: a write whose answer was lost goes back to the lease read, and the write after it is conditional on what that read finds, whether the lost one landed or not. A refused lease write still stops the start.

A store that refuses a request of the start for good stops it with what the store said, rather than ask forever (`Response::Refused`, probe `StartupStoreRefused`): S3's 4xx but 409, 412 and 429, a 501 such as a store without conditional writes, or an answer with no ETag. A 403 for a skewed clock counts. Every other caller takes a refusal as a failure, as before. The Postgres store has no refusals yet: its errors are all failures, so a misconfigured Postgres store retries the check forever.

The runtime refuses to start a node whose determinism configuration is seeded, since every start of that process would draw the same nonce: it stops with `a start's nonce would come from a seeded determinism configuration, not the machine`.

`models/startup_probe.qnt` checks that no two starts pass under one number with two starts and two lost answers (3,486 distinct states) and three starts and one (4,620), that a store ignoring conditions still passes no start, that taking any probe of the right step as one's own (`TRUST_CONTENT`) breaks the rule, and that the check as it was (`STOP_ON_LOSS`) never passes a start whose answer was lost. Run it with `scripts/startup_probe_model.py`.

Each retry is told as `Effect::CheckAskedAgain` with its step and what came back, and the runtime logs it (`startup check: the probe create failed (...), so it is asked again`), so a start the store holds up shows in the log rather than as a hang. Retries have no limit: the node holds no lease while it checks. In production the nonce comes from the SDK's passthrough entropy, which std seeds from the operating system once per process through one 64-bit `RandomState` hash, so a nonce carries about 64 bits of the machine's randomness, not 128; it is not a cryptographic generator, and it need not be, as the nonce only has to differ between two starts, not stay secret.

Left open (the Opus review of 48dbe76ec3): the model holds no lease read or write, no `Contended`, and ETags as fresh counters where real stores hash the contents, which differ only if two writes' contents do, that is, under one nonce; a deadline does not cancel the runtime's store request, so each retry against a hung store leaves one more request outstanding; and the simulator's nonce draw takes the first value of each life's stream, so seeds recorded before it may replay differently.

## Limits

- Conformance covers one actor, nodes 1 and 2, and at most three epochs. Storms cover two to four nodes and two actors, but only the audit and the core rules check them.
- The journal rejects clock skew, local timer callbacks, dropped requests and any lost response other than a landed claim's. Those paths are tested in the simulation only, since the model has no corresponding transitions.
- The model reads the owner and the peer's lease atomically, while Rust reads them in two requests. Journaled schedules do not advance time between the two, because the model could otherwise reject a valid run.
- `crates/s3` is tested against a loopback server around `MemoryBucket`. Nothing here runs against AWS S3.
- Liveness is checked by the quiet phase and the recovery at the end of each storm. See [simulation.md](simulation.md).
- A claim may start from Messaging's lookup when it found no owner record (`claimFromLookup`, `Event::Claim { known: Some(OwnerRead::Absent) }`), and then writes epoch 1 with no read first. TLC checks that path only from `init`: it must reach the step, and must report `safety` violated once the write's condition is removed (`unconditionalClaimFromLookup`). Its own TLC search runs from `readyInit`, where a record already exists, so the safe side of this path is checked by the random search from `init` and by the DST storms, not by TLC. `Step::Claim` and the conformance journal claim with `known: None`, so they do not exercise it. `dst/tests/messaging.rs` `a_first_claim_reads_the_owner_record_once` does.

Serve raises the stored boot counter above the current lease boot, including
a legacy wall timestamp ahead of the local clock. An unreadable lease or an
exhausted counter stops startup. A fresh start must replace a strictly older
lease by tag. A live process adopting after revocation can reacquire its own
lease with a new revision. Conditional-write probe failures identify the
phase and retain the store error.

The lease_start model checks two competing starts above a legacy lease (27
states, both controls violated). The counter CAS is atomic in this model.
The separate boot_counter model covers lost answers. Older binaries do not
honor the boot fence. Never overlap versions on one node number or delete
the lease, probes or counter to force a restart.
