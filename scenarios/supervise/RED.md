# Red before green: a supervisor replaces only a node still there

What `temper-scenarios --run a_supervisor_replaces_only_a_node_still_there --seed <s>` printed for seeds 0 to 31 at
b59ad0c4c5 (main f03d12f1c1 with this scenario, before the fix), on the warm pool (warm submit
v2-cred-cutoff-20261201T215807Z-32543, 16 CPUs), 1 December 2026. Every seed failed on a step of the supervisor's own
plan that a fault had made stale. These are the two that end LoseNode -> the supervisor's Crash -> "node never booted"
(C-09). The other 30 end "node not booted" after a Crash or PowerLoss fault, and are listed apart in the Forum with
their replays (a Forum post and its follow-up).

## The supervisor crashes a node a fault has lost (C-09)

scenario=a_supervisor_replaces_only_a_node_still_there seed=8 commit=b59ad0c4c54cebd74be5f7479b24ecc4035f91db trace=41298883aeea0341 assertion=transition 2559: node never booted
scenario=a_supervisor_replaces_only_a_node_still_there seed=9 commit=b59ad0c4c54cebd74be5f7479b24ecc4035f91db trace=2b8be096cb3f1695 assertion=transition 9526: node never booted

Seed 8's replay (`--steps`): the scenario rebooted nodes 3, 4 and 5 with their first startup write timed out (2525 to
2533), crashed node 1 (2542), and the supervisor booted it (2543). While node 1 recovered, the seed drew LoseNode(3)
(2548), and the supervisor's planned Crash(3) (2559) found no node. Seed 9: Crash(1) 9505, Boot(1) 9506, LoseNode(3)
9509, Crash(3) 9526.
