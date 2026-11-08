# Red

One move, one commit (S-COMMIT-01), on the real machine through the simulator. Each scenario ran at the commit below, where `MoveMachine` commits a move as one row, but drops its follow-ons and every record but the one it names, stamps it with the holder's clock alone, writes no key, bundle, control or platform position, next due time or trace context into the row, and refuses a kernel move. Each failed on its own assertion. S-LOG-01's route is proven, so it has no scenario here.

scenario=timer_lands_in_the_commit_that_arms_it seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 72: made on node 1, Wait at position 0: its move went into a timed status and its commit holds no expiry due 604800000 ms on: it holds []
scenario=spawned_children_land_in_their_parents_commit seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 86: parent on node 1, AddLines at position 1: its move writes 2 lines beside its order, and its commit holds ["Order parent"]
scenario=commit_time_never_goes_back seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 101: clocked on node 1, Touch at position 1: its commit time 3000 is before the actor's last, 5000
scenario=commit_holds_the_whole_move seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 72: whole on node 1, Open at position 0: its commit keeps the key "", which no request sent
scenario=kernel_commit_is_one_append_as_the_platform seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 88: a commit the kernel makes on its own did not commit: it answered Ok(Refused)
