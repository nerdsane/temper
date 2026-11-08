# Known failing, by fact

These facts from the seam do not hold on the pinned runtime. `temper-scenarios --known-failing` lists them, `--list` leaves them out, and `--run` runs them. None declares a covers line until someone with the authority rules on it. This is news for the seam, and no scenario here papers over it.

`known_failing_facts_still_fail`, which `--list` does name, runs each that fails on every seed, on the seed it is given, and fails if one passes or fails another way, so a change to any of them is noticed and a change to the schedule moves nothing. It says the simulator still finds these failures and nothing about the facts holding, so it covers C-09 and no fact's promise. Whether it should also count for S-LOG-06 is for whoever rules on these.

## timer_runs_with_no_faults_at_all and timer_is_delivered_while_set: "a timer is delivered at least once while set, even on an unloaded actor"

`temper-scenarios --run timer_runs_with_no_faults_at_all --seed 0`. It fails on every seed tried, with no fault of any kind: of three actors on three nodes, each idle and unloaded, only the one on the scanner's node runs its timer, in 45 simulated minutes.

A scan on one node finds a timer's wake entry and hands the wake to its own node, as the release runtime does. If the actor's owner record names another live node, the load is refused, the route ownership gives reaches nobody, and the entry stays for a later scan to do the same. The node the record names never hears. On one node the wake and the record agree, so this needs more than one.

`temper-scenarios --run timer_is_delivered_while_set --seed 66` is the same fact under faults, which move ownership about and so hide it: it fails on 3 of seeds 0 to 299. It fails on few seeds and which ones moves with any change to the schedule, so `known_failing_facts_still_fail` does not hold it to a seed, and `timer_runs_with_no_faults_at_all` is what keeps the fact on the list. An earlier version of this simulator hid it fully, by sending a wake to the holder, which the release runtime does not do.

The vendored docs call this a known limit (`vendor/temperd/docs/timers.md`, "Limits"). Whether to patch the runtime or keep this as it stands is the lead's call.

## timer_give_up_is_recorded: "a give-up is recorded"

`temper-scenarios --run timer_give_up_is_recorded --seed 0`. It fails on every seed tried.

A timer out of retries has its row deleted, and nothing else is written. The run that gave up rolled back its own writes, the seam tells the machine nothing, and no row says it happened.

## barrier_can_tell_a_node_can_no_longer_reply: "a way to tell that every node has adopted a change or can no longer reply for that app's actors"

`temper-scenarios --run barrier_can_tell_a_node_can_no_longer_reply --seed 0`. It fails on every seed tried, on one schedule.

The pinned runtime offers no such signal. The nearest thing a barrier could read is a node's lease, and this is how far that goes. Node 1 stalls until its lease has run out on every other clock, no one claims its actor, and it wakes.

- If it looks at its timers first, it stops, and answers nothing. The scenario checks this part and it holds (`lease_lapse_stops_the_node` too).
- If it runs a message first, it answers, because its ownership check still passes.

So the window is the time between a woken node's first message and its next look at its timers. The release loop looks at its timers every 50 ms while busy, so the window is narrow. The simulated schedule that shows it holds that look back, which `Pause` makes easy by freezing the node's monotonic clock. The finding is narrower than "a node with no lease can answer freely": a node with no lease can answer for up to about that long, and nothing tells a barrier when that has passed.

## lost_ownership_is_signalled: "a lost-ownership signal"

`temper-scenarios --run lost_ownership_is_signalled --seed 0`. It fails on every seed tried.

A holder replaced while it is alive and idle hears nothing. The release runtime tells whoever runs a node only of handed-off actors, stops and failed replies, and it drops the rest of what ownership says (`vendor/temperd/crates/runtime/src/lib.rs`, `Output::Owner(_)`). A holder with a run in hand does hear, through that run's reply.

## start_hook_can_store_its_first_snapshot: "a start hook that can store the first snapshot, recheck ownership and read the app's pointer"

`temper-scenarios --run start_hook_can_store_its_first_snapshot --seed 0`. It fails on every seed tried.

The only hook is activation, whose context refuses writes: "this context is read-only". It has no way to reach ownership or another actor either. The runtime does store a first snapshot of its own, which `restore_after_first_snapshot_excludes_replaced_work` checks, but the machine cannot put a record into it or do anything else before it serves.

## corrupted_disk_keeps_answered_writes: "every answered write is in every later restore", on a disk that returns what no one wrote

`temper-scenarios --run corrupted_disk_keeps_answered_writes --seed 0`. It fails on every seed tried.

A byte changed in a node's database file goes unnoticed. The next snapshot carries it to the bucket, where the file holds what its owner never committed, and the harness's audit ends the run on that: "TXID 4's rows hash to ..., and its owner's to ...". Before the audit compared every row, a run under random damage went on to a later restore that lacked a write that was answered. The bucket refuses a damaged upload by its checksum, and that fault is in the ordinary set, but nothing checks what a node reads from its own disk.

The same byte changed in the log file is another failure with no scenario of its own: the holder's capture runs again and again with no time passing and finds nothing to store, so a reply waiting on it never leaves and nothing stops the node.

Because of this, damage to a local disk runs only in this scenario, off in `Options::default` and left out of `every_fault_kind_fires`. The harness's standard names corruption among the faults, so whoever rules on this fact also rules on whether the ordinary set gets it back.

## Not run

These have no scenario, because the simulator cannot reach them or the pinned runtime has nothing to run. Each is a part of the seam that does not exist on the pinned runtime or cannot be checked here, so none of them holds yet.

- "The node transport keeps mutual TLS, timeouts, caps and a versioned protocol." The simulator replaces the transport, so it needs a check on the real one, by another route.
- A way for a node-local task to hear each commit an actor it holds confirms. The pinned runtime has nothing to call: what it tells whoever runs a node (`vendor/temperd/crates/runtime/src/lib.rs`, `Event`) names a caller's own reply, a handed-off actor and a stop, and it drops what the engine says of commits (`Output::Held`, `Output::Notice`).
- A point-in-time read of an actor's stored files, and creating an actor from a given database image. The pinned runtime has neither. A restore reads the newest files of its actor and nothing else.
- Membership. The pinned runtime has no membership list of its own to ask. `any_node_reaches_the_holder` covers placement as far as it goes: the node first asked claims the actor, and any other reaches it there.
- Pin. Nothing in the pinned runtime keeps an actor loaded. `idle_actor_unloads_and_comes_back` covers unload, which only an idle timer or a need for room can cause.
- Validating each run's trace against the formal model. That is not built here. A trace check is a unit of its own.
