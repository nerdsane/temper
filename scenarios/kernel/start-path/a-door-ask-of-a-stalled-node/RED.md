# Red: a door's ask of a stalled node

`a_read_of_no_platform_log_claims_nothing` failed on 7 of seeds 240 to 439 on main at the commit below, its file unchanged, through `ws-run`: "response delivery to paused node", the harness refusing a step. The scenario says each of a door's listings fails (`Sim::fail_listings`), and `Sim::door_lists` then drops each of the door's asks of the bucket itself, with `Step::Drop`. It checked that the ask was unanswered and that no cut held it, but not that its node was running: the seed's schedule, which goes on while a listing is out, had stalled the node (`Pause`), and the harness delivers no outcome to a paused node's request, a drop included, as its own steps never offer one (`Cluster::deliverable`). No production code decided anything wrong here: the simulator took a step the harness says cannot happen. The next commit drops a stalled node's ask once it runs again.

scenario=a_read_of_no_platform_log_claims_nothing seed=315 commit=93c99fd1b9f53ff5f0dce1c4e48e68995589b5b5 assertion=transition 103: response delivery to paused node
scenario=a_read_of_no_platform_log_claims_nothing seed=331 commit=93c99fd1b9f53ff5f0dce1c4e48e68995589b5b5 assertion=transition 109: response delivery to paused node
scenario=a_read_of_no_platform_log_claims_nothing seed=336 commit=93c99fd1b9f53ff5f0dce1c4e48e68995589b5b5 assertion=transition 112: response delivery to paused node
scenario=a_read_of_no_platform_log_claims_nothing seed=354 commit=93c99fd1b9f53ff5f0dce1c4e48e68995589b5b5 assertion=transition 104: response delivery to paused node
scenario=a_read_of_no_platform_log_claims_nothing seed=393 commit=93c99fd1b9f53ff5f0dce1c4e48e68995589b5b5 assertion=transition 113: response delivery to paused node
scenario=a_read_of_no_platform_log_claims_nothing seed=405 commit=93c99fd1b9f53ff5f0dce1c4e48e68995589b5b5 assertion=transition 110: response delivery to paused node
scenario=a_read_of_no_platform_log_claims_nothing seed=408 commit=93c99fd1b9f53ff5f0dce1c4e48e68995589b5b5 assertion=transition 111: response delivery to paused node
