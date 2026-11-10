# The roll model, held to what its plants found

`../roll` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, its findings RO-1 and RO-2) found that model doesn't read. It stands beside `../roll`, as C-11's default puts anything new: `../roll` is as it was, and its rows in `checks/models-of-the-rest/results.txt` are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../roll`'s: three nodes on one release, one actor, a new release rolled one node at a time, a new entry kind, a way back, and a node that joins (S-CLUSTER-01, S-EVOLVE-04, S-LOG-11). That README says what it leaves out; all of it holds here. This one says what is new.

## What is new

`../roll`'s README says `every_two_running_nodes_can_talk` and `each_member_has_a_journaled_join` read ghosts the rule's own branch sets, so those two say only that no other step gets there; the round showed what that costs (RO-2), and that nothing says the actor stays held through the roll (RO-1). Here each promise is read off the state:

| Finding | SPEC | New here | What the round's plant does now |
|---|---|---|---|
| RO-1. Nothing says the actor stays held through the roll | S-CLUSTER-01: the roll moves "each actor off a node before that node stops" | `the_actor_is_always_held`: some node holds the actor in every state. A move takes the actor only from the node that holds it and runs, since one from no holder is a takeover, which this model leaves out (a guard, not a rule: with every rule in, the holder always runs, so no state changes) | `stop-drops-the-actor` fails it in one step; with the new guard on a move out too (`-unguarded`, a later move takes it up from no holder, as on `../roll`), it still fails in one |
| RO-2. A join's property reads a ghost only the rule's own branch sets | S-CLUSTER-01 and S-LOG-11: "a node joins only by a move the cluster's platform log holds" | `each_running_node_is_a_member`: every node that isn't absent is in `joined`, the platform log's members | `join-without-reading-the-journal` fails it in one step |
| RO-2, its other half: `every_two_running_nodes_can_talk` has the same shape | S-CLUSTER-01: nodes talk "in a versioned node protocol that a node of the previous release also speaks" | each node's `speaks_from`, the oldest node-protocol version it speaks, set where it starts or joins (it speaks every version from that one to its release's), and `every_two_running_nodes_share_a_protocol`: any two running nodes' ranges meet | this model's `a-joiner-speaks-only-the-new-protocol` and `a-restarted-node-speaks-only-the-new-protocol`, the rule taken out by roads the ghost doesn't watch, fail it; `../roll`'s ghost property holds under both |

`../roll`'s properties are all kept, ghosts and all: with a rule out, its old property and the new one both say so. `races` names both in each rule's list, the new one first, so the run it prints is one a property read off the state finds, not the rule's own ghost.

## Promises and what fails without each rule

`roll-held-model rules` lists `../roll`'s 6 rules, with no new one; two of them now name the new property beside the old:

| Rule | SPEC | What fails without it |
|---|---|---|
| `a_node_speaks_the_previous_release` | S-CLUSTER-01, S-EVOLVE-04 | `every_two_running_nodes_share_a_protocol`, then `every_two_running_nodes_can_talk` |
| `a_node_joins_by_a_journaled_move` | S-CLUSTER-01, S-LOG-11 | `each_running_node_is_a_member`, then `each_member_has_a_journaled_join` |
| `a_node_stops_only_with_its_actors_moved` | S-CLUSTER-01 | `no_node_stops_holding_an_actor` (and `the_actor_is_always_held` reads the same rule another way: a stop that drops the actor) |

## How the code is tied

As `../roll`: S-EVOLVE-04's check waits for a previous release to exist, no scenario covers S-CLUSTER-01, and no check walks this model against any code. A search of `crates/` and `vendor/temperd/crates/messaging` on `main` (10 November) finds no node-protocol version for `speaks_from` to stand for.

## Runs

`RESULTS.md` has what each run found. No check runs this model yet: its rows for `checks/models-of-the-rest/results.txt` wait for Sesh's words on branch `work/models-held-c-nr-pins`. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=rollback
cargo run --release --offline --locked -- check --size=join
cargo run --release --offline --locked -- races
python3 -I plants.py                                       # the round's plants, aimed at this model
```
