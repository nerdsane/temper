# The roll model

S-CLUSTER-01's roll and S-EVOLVE-04: a new kernel release goes one node at a time, each stopped only once its actors have moved, a new entry kind waits until every node can read it, the two releases can talk, going back ends once a new kind is written, and a node joins only by a journaled move. No other model reads this. It is small, checked to a stated size, and proves nothing for any size.

## What it is

Up to three nodes on one release, one actor, and one new release. Each step is one of those promises' moves, and at rest the roll has finished with the actor held. `props.rs` reads the state. `every_two_running_nodes_can_talk` and `each_member_has_a_journaled_join` read ghosts the rule's own branch sets, so those two say only that no other step gets there. It's the thinnest of these: a real roll's costs and order are for DST.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `a_node_stops_only_with_its_actors_moved` | S-CLUSTER-01 | `no_node_stops_holding_an_actor` |
| `one_node_at_a_time` | S-CLUSTER-01 | `at_most_one_node_is_down` |
| `a_new_kind_waits_for_every_node` | S-EVOLVE-04 | `no_node_holds_what_it_cannot_read` |
| `a_node_speaks_the_previous_release` | S-CLUSTER-01, S-EVOLVE-04 | `every_two_running_nodes_can_talk` |
| `going_back_ends_with_a_new_kind` | S-EVOLVE-04 | `no_older_release_starts_on_what_it_cannot_read` |
| `a_node_joins_by_a_journaled_move` | S-CLUSTER-01, S-LOG-11 | `each_member_has_a_journaled_join` |

The rules are the author's own. No plant agent has tried this model.

## What it leaves out

Faults during a roll, a takeover in place of a move, what a release's IR or journal really changes, a certificate, more than one actor, and how a node drains (`vendor/temperd/crates/runtime`'s drain and `drain_hands_actors_off` hold that on the runtime).

## How the code is tied

S-EVOLVE-04's check waits for a previous release to exist, as its entry says, and no scenario covers S-CLUSTER-01. `drain_hands_actors_off` holds the drain under S-LOG-06. No check walks this model against any of it.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=rollback
cargo run --release --offline --locked -- check --size=join
cargo run --release --offline --locked -- races
```
