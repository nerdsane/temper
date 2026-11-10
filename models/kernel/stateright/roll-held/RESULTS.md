# Results of the roll model, held

Run on workspace-temper-v2-3 through `run/ws-run`, under `ulimit -v 12000000`, 10 November 2026: the searches at 08:13 to 08:15 UTC at `19c8c2a8a` and again at 08:15 to 08:16 at `3248ba04d`, whose only change to this model is the order of two rules' lists of what they break (so `races` prints the property read off the state first), and the races and plants at 08:16 to 08:18 UTC at `3248ba04d`. Later commits change only this folder's documents. Every search below ran to its end; none stopped and none hit the memory cap. No check runs this model yet: its rows for `checks/models-of-the-rest/results.txt` wait for Sesh's words on branch `work/models-held-c-nr-pins`.

## Searches

Four threads each.

| Arguments | States | Generated | Properties | Witnesses not reached |
|---|---:|---:|---|---|
| `--size=default` | 51 | 130 | 10 hold | `a_rollback_runs_before_a_new_kind`, `a_node_joins` |
| `--size=rollback` | 99 | 271 | 10 hold | `a_node_joins` |
| `--size=join` | 51 | 126 | 10 hold | `a_rollback_runs_before_a_new_kind` |
| `--size=rollback --set NODES=4 --set ROLLBACKS=2 --set JOINERS=1` | 1,735 | 8,660 | 10 hold | none |

These are `../roll`'s counts, and its witnesses unreached at the same sizes (`default` has no rollback and no joiner, `rollback` no joiner, `join` no rollback). With every rule in, a new node always speaks the previous protocol and the holder always runs, so neither `speaks_from` nor the guard on a move splits or cuts a state.

## Each rule taken out

`races`, each the shortest run, one thread, at the size named.

| Rule out | What fails | Steps | States searched |
|---|---|---:|---:|
| `a_node_stops_only_with_its_actors_moved` | `no_node_stops_holding_an_actor` | 1 | 6 |
| `one_node_at_a_time` | `at_most_one_node_is_down` | 2 | 19 |
| `a_new_kind_waits_for_every_node` | `no_node_holds_what_it_cannot_read` | 1 | 16 |
| `a_node_speaks_the_previous_release` | `every_two_running_nodes_share_a_protocol` | 2 | 13 |
| `going_back_ends_with_a_new_kind` | `no_older_release_starts_on_what_it_cannot_read` (at `rollback`) | 9 | 103 |
| `a_node_joins_by_a_journaled_move` | `each_running_node_is_a_member` (at `join`) | 1 | 11 |

6 rules taken out, 0 not as required. At `19c8c2a8a`, with the lists in `../roll`'s order, the same two rules failed `every_two_running_nodes_can_talk` (2) and `each_member_has_a_journaled_join` (1), as on `../roll`: each rule out breaks the ghost property and the state-read one at the same length.

## The round's plants

`plants.py`, run by the round's harness (`../plant-round-2/plants.py`, as on `main`): each plant an exact edit to a scratch copy, a full search on one thread, and each property that fails searched again for its shortest run (`--stop=`).

| Plant | Size | On `../roll` (the round) | Here |
|---|---|---|---|
| `control`, `control-rollback`, `control-join` | each named | holds | holds: 51, 99, 51 states |
| `control-bounds-lifted` | `rollback` NODES=4 ROLLBACKS=2 JOINERS=1 | holds (and the round's two probes hold there) | holds, 1,735 states, every new property in |
| `stop-drops-the-actor` | `default` | NOT CAUGHT | `the_actor_is_always_held` (1), `at_rest_the_roll_has_finished` (7) |
| `stop-drops-the-actor-unguarded` (with this model's guard on a move out too, as on `../roll`) | `default` | not run | `the_actor_is_always_held` (1) |
| `join-without-reading-the-journal` | `join` | NOT CAUGHT | `each_running_node_is_a_member` (1) |
| `a-joiner-starts-on-the-old-release` | `join` | `no_node_holds_what_it_cannot_read` (8), `no_older_release_starts_on_what_it_cannot_read` (9) | the same, (8) and (9) |
| `move-onto-a-stopped-node` | `default` | `no_node_stops_holding_an_actor` (2) | the same (2) |
| `new-kind-counts-a-stopped-node-as-reading` | `default` | `no_older_release_starts_on_what_it_cannot_read` (7) | the same (7) |
| `new-kind-counts-a-stopped-node-as-reading-rollback` | `rollback` | the same (7) | the same (7) |
| `rollback-ignores-one-at-a-time` | `rollback` | `at_most_one_node_is_down` (4) | the same (4) |
| `rollback-of-the-holder` | `rollback` | `no_node_stops_holding_an_actor` (4) | the same (4) |
| `rollback-after-the-new-kind-by-one` | `rollback` ROLLBACKS=2 | `no_older_release_starts_on_what_it_cannot_read` (9) | the same (9) |
| `a-joiner-speaks-only-the-new-protocol` (not the round's) | `join` | not run; `../roll` has no protocol to edit | `every_two_running_nodes_share_a_protocol` (2) |
| `a-restarted-node-speaks-only-the-new-protocol` (not the round's) | `default` | not run, as above | `every_two_running_nodes_share_a_protocol` (2) |

Every plant of the round is caught: the two it found unguarded by the properties its findings asked for, at the probes' length (1 and 1), and the rest as on `../roll`, at the same lengths. The two plants that are not the round's take `a_node_speaks_the_previous_release` out by roads its ghost doesn't watch (a joiner, and a restart that leaves the ghost's branch as it is), and in each `every_two_running_nodes_can_talk` holds while the property read off what each node speaks fails. Witnesses unreached in each row are the size's, as in its control.

## What did not run

No tie or scenario: nothing on `main` has a node-protocol version for `speaks_from` to stand for, and no check walks this model against any code, as for `../roll`. No size with five nodes, two joiners or a third rollback. No plant agent other than the one who wrote this model has tried what it adds.
