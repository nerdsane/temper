# The log model

One actor's log on the host as it is, in a small Stateright model of its own. It follows `../../kernel-protocol.md` sections 3, 4.1, 4.2, 4.7, 4.9 and 5, with FENCE = `RecheckOwnerBeforeReply` and NEW_OWNER_SNAPSHOT = `BeforeFirstReply` (2.2) as the main case, not as a second value: the kernel runs as actors on a host with one handler at a time, durable replies and a fence at the reply. RESULTS.md says what each run found.

## The host, as modelled

- **One handler at a time.** Request, Read and Recheck run only while `serving`: the node holds the actor, has it loaded and has no write in flight.
- **No fence at the store.** `store_receive` takes any epoch's write into that epoch's area, at its next spot (G-POS). It never looks at the current epoch.
- **The fence is at the reply.** `recheck` releases a reply only once the write is stored and a fresh read of the epoch record finds the node's own epoch. `sync` is the other outcome: the node finds another's epoch and its reply is refused for good.
- **Takeover.** `acquire` is one conditional write that moves the epoch on, a node's own reclaim included. `recover` reads `restore(a)` after that and stages it as a `Snap`, the first record of the new owner's area. The node serves once the `Snap` is stored and rechecked.
- **`restore(a)`.** The list in the `Snap` that starts the highest epoch's area that starts with one, followed by the rest of that area.

## Properties

| Id | Function in `src/props.rs` | Protocol |
|---|---|---|
| SC-1 | `one_holder_per_epoch` | SC-1 |
| SC-5r | `an_answered_commit_is_in_every_later_restore` | SC-5 as FENCE's row replaces it. Reads count too: a list a read returned starts every later restore. |
| SC-2r | `a_write_stored_after_a_later_snap_is_never_restored` | SC-2 as FENCE's row replaces it |
| SC-3 | `one_commit_per_key` | SC-3, WINDOW none, over `restore(a)` |
| S-4 | `a_holder_has_loaded_everything_before_it_serves` | S-4: a loaded Holder of the current epoch holds `restore(a)`, less only its own write in flight |
| R-1 | `a_read_sees_every_earlier_answer` | the recheck on reads (G-RECHECK) |
| L-2q | `at_rest_every_key_has_its_receipt` | L-1 and L-2 as quiescence (5.3) |
| X-1 | `no_client_is_told_of_a_write_stored_after_its_holder_was_replaced` | not a protocol property: the check of the seam's words "a replaced holder's work never becomes visible". It fails: finding F-L1. |

## What is left out, and why

- **Other actors.** Every property is per actor. A batch across actors is not on this host.
- **Clocks and the lease.** The properties here rest on no clock (protocol section 1). A takeover has no clock guard.
- **`cp`, `adopted` and the barrier.** They belong to the barrier model.
- **The dedup window.** WINDOW is none.
- **`Ship` and the off-path copy.** The bucket is both the confirming copy and the long-term one, so `copy` is the log.
- **`recoverTail`.** A new owner stages only its `Snap`; a write found on the store is in its list or dropped.
- **`Snapshot` and `Compact` as steps.** The `Snap` carries the whole list, so with their rules in place they change no restored list. Their rules are race models.
- **Pipelined writes.** One write in flight, as protocol section 7 says. The rule pipelining adds is a race model.
- **The local disk.** No step reads it. The rule is a race model.
- **Restore as one atomic read.** A restore that reads in parts is safe by argument, not by a run: whatever it misses landed after the epoch moved, so no recheck released it.

## Not checked against the host's code

The host's facts come from the seam in the build's ARCHITECTURE page and from the protocol's FENCE row. This unit did not open the host's sources, so the model's readings below are for a conformance scenario to check:

- every reply passes the ownership check, including a reply from a handler that wrote nothing (F-L2);
- a restore picks areas by epoch and takes a write only at its next spot;
- a cached snapshot and a deletion of an old area follow the rules of F-L3.

## Sizes and runs

| Size | Nodes | Keys | Crashes, steals, drops, reads, unloads |
|---|---|---|---|
| `default` | 3 | 2 | 1, 1, 1, 1, 1 |
| `two-nodes` | 2 | 2 | 1, 1, 1, 1, 1 (protocol 4.10's LOG slice) |
| `small` | 2 | 1 | 1, 1, 0, 1, 0 |
| `two-crashes` | 2 | 2 | 2, 1, 1, 1, 1 |
| `two-steals` | 2 | 2 | 0, 2, 1, 1, 1 |
| `three-keys` | 2 | 3 | 1, 1, 1, 1, 1 |

```sh
../run.sh log check                                       # the default size: about a minute, more with other runs on the machine
../run.sh log check --size=two-nodes --mode=shortest --stop=X-1
../run.sh log/races check                                 # every race, with its rule and without
../run.sh log/races check --race=reply_rechecks_owner_after_the_store
```

## Race models

`races/` has one tiny model per tricky rule, each with a field `rule` that removes it. With the rule in place every property must hold and every witness be reached. With it removed some property must fail, and the run prints the shortest run. RESULTS.md has the table.
