# Red

An actor's log as a hash chain (S-LOG-07), on the real machine through the simulator, under the seed's faults. The chain's code was on main before these scenarios, so they ran at the commit below, where a commit names the head of the position before the one it follows, the one change on top of the scenarios as they stand. It is a red for one commit, and the next one puts that line back. Each failed on an assertion on all 4 seeds, with no crash and no mismatch, through `ws-run`.

scenario=the_chain_stays_whole_across_restarts seed=0 commit=a626eebd079785ffe26e2b548b553adf3b3978cb assertion=transition 175: node 3: three's log came to BrokenAt(0)
scenario=the_chain_stays_whole_across_restarts seed=1 commit=a626eebd079785ffe26e2b548b553adf3b3978cb assertion=transition 225: node 2: one's log came to BrokenAt(0)
scenario=the_chain_stays_whole_across_restarts seed=2 commit=a626eebd079785ffe26e2b548b553adf3b3978cb assertion=transition 243: node 3: two's log came to BrokenAt(0)
scenario=the_chain_stays_whole_across_restarts seed=3 commit=a626eebd079785ffe26e2b548b553adf3b3978cb assertion=transition 410: node 3: two's log came to BrokenAt(0)
scenario=a_head_in_an_answer_is_the_logs seed=0 commit=a626eebd079785ffe26e2b548b553adf3b3978cb assertion=transition 175: node 3: three's log came to BrokenAt(0)
scenario=a_head_in_an_answer_is_the_logs seed=1 commit=a626eebd079785ffe26e2b548b553adf3b3978cb assertion=transition 225: node 2: one's log came to BrokenAt(0)
scenario=a_head_in_an_answer_is_the_logs seed=2 commit=a626eebd079785ffe26e2b548b553adf3b3978cb assertion=transition 243: node 3: two's log came to BrokenAt(0)
scenario=a_head_in_an_answer_is_the_logs seed=3 commit=a626eebd079785ffe26e2b548b553adf3b3978cb assertion=transition 410: node 3: two's log came to BrokenAt(0)

These found no bug in the chain. Run at e1ffdf71 on the real code, seeds 2 and 3 failed with `HeadDiffersAt` on a node that no longer held the actor, whose tail held what no caller was told. That was the scenarios' mistake, so a former holder's copy is now held to the chain alone. S-LOG-07's route is QA, so these meet no row: they hold the code it runs on under faults, as `checks/49-log-chain` does off the simulator.
