# Red before green: what a node draws

Each line is what `temper-v2 dst` printed on the red commit, while the harness scoped a fresh `Config::seeded(0)`
around every poll, clock sample and turn on a node (`vendor/temperd/crates/dst`). Run on W-dst-sim's build sandbox
(Tensorlake `v2-dst-sim-build`, 16 CPUs), 21 November 2026. Seeds 1 and 2 failed the same way there, on the same value.

## What a node draws is its own (C-17)

scenario=what_a_node_draws_is_its_own seed=0 commit=23ced4fb6eb29283e6a0d96d64f7dd95ec181e9a assertion=seed 0's node 1, life 1, draw 1 drew 0x99ec5f36cb75f2b4, as seed 0's node 1, life 1, draw 0 did: the simulator handed two places one stream
