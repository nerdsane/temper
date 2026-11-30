# What ties the board model to the code's control actor

`src/main.rs` compiles the board model's own `model.rs` and `props.rs`, from `kernel/stateright/board-held` (the copy that keeps a restore's window per life, so it holds at two restarts; the first `board`, retired on 13 November under decision 204 (b), failed two properties there with no plant), with `temper-kernel`, takes seeded walks of the model's control steps, and asks each step of the machine a host makes, `ServedMachine`, over rows in memory at the seam (`Txn`). At each step the two must agree on whether it wrote a row, what the pointer names and at what position, and how each admission stands. So a change to the model's guards that the code doesn't make fails `checks/79-models-of-the-rest`, and so does a change to the code. If the model's types or the machine's change, it stops compiling, and that fails too.

It holds `only_an_admitted_bundle_deploys`, `a_deploy_commits_only_from_its_parent` and `a_start_with_no_end_ends_unknown`, and what the model's commit and restart steps do to them. It's not a scenario, draws no faults of the simulator's and proves nothing about a node: `the_pointer_moves_from_its_head_under_faults` and its neighbours are what hold the production machine under faults.

## What it doesn't reach

The rest of the board model: the row, the drain, an older life and the barrier are in `temper_host::pointers`, and this doesn't walk them. It should go on to them, with no node in memory: `Pointers::turn` is a function of a board and what `NodeFacts` says. A deploy's answer says `ControlReply::Waiting` here and nothing is asked of it, since no node stands under these rows.

The model's numbering differs by one from the machine's: 0 is before anything in the model, and the machine's first row is at position 0.

What dead holders left on the wire is kept oldest first, one for each older life, as `board-held` keeps it. The walks restart at most once, so that queue never holds two.
