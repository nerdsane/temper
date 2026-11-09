# What ties the board model to the real control actor

`src/main.rs` compiles the board model's own `model.rs` and `props.rs` with `temper-kernel`, takes seeded walks of the model's control steps, and asks each step of the real machine a host makes, `ServedMachine`, over rows in memory at the seam (`Txn`). At each step the two must agree on whether it wrote a row, what the pointer names and at what position, and how each admission stands. So a change to the model's guards that the code doesn't make fails `checks/79-models-of-the-rest`, and so does a change to the code. If the model's types or the machine's change, it stops compiling, and that fails too.

It holds `only_an_admitted_bundle_deploys`, `a_deploy_commits_only_from_its_parent` and `a_start_with_no_end_ends_unknown`, and what the model's commit and restart steps do to them. It's not a scenario, draws no faults of the simulator's and proves nothing about a node: `the_pointer_moves_from_its_head_under_faults` and its neighbours are what hold the real machine under faults.

## What it doesn't reach

The rest of the board model isn't on `main`: the row, the drain, an older life and the barrier are on `work/deploy-board`. When they land this should go on to `temper_host::pointers`, with no node in memory: `Pointers::turn` is a function of a board and what `NodeFacts` says. `ControlReply::Waiting` says nothing of a deploy's answer here, since no node has adopted one on `main`.

The model's numbering differs by one from the machine's: 0 is before anything in the model, and the machine's first row is at position 0.
