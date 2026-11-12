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

## A run goes on until a holder comes back

`the_chain_stays_whole_across_restarts` seed 36 failed at a24e6008 and at f69445b1 with "no holder came up on a log a caller had a head of". The seed drew sixteen faults in its 4,000 steps and none that brings a holder back, so nothing in a chain was wrong and nothing was tested through a recovery (DST-FINDINGS 87). `chained.rs` now goes on under the same seed's schedule, faults and all, for at most three more runs of its steps, until the scenario's floor of faults is met, and `a_head_in_an_answer_is_the_logs` asks for no more than it had. Both changed, so they ran at the commit below, the one change on top of the scenarios as they now stand being, again, a commit that names the head of the position before the one it follows. It is a red for one commit, and the next one puts that line back. Each failed on an assertion, with no crash and no mismatch, through `ws-run`. Seed 36 is named here so that every run of many seeds tries it.

scenario=the_chain_stays_whole_across_restarts seed=0 commit=fdeb9747fe303298b95750387729f672255a247c assertion=transition 175: node 3: three's log came to BrokenAt(0)
scenario=the_chain_stays_whole_across_restarts seed=1 commit=fdeb9747fe303298b95750387729f672255a247c assertion=transition 225: node 2: one's log came to BrokenAt(0)
scenario=the_chain_stays_whole_across_restarts seed=2 commit=fdeb9747fe303298b95750387729f672255a247c assertion=transition 243: node 3: two's log came to BrokenAt(0)
scenario=the_chain_stays_whole_across_restarts seed=3 commit=fdeb9747fe303298b95750387729f672255a247c assertion=transition 410: node 3: two's log came to BrokenAt(0)
scenario=the_chain_stays_whole_across_restarts seed=36 commit=fdeb9747fe303298b95750387729f672255a247c assertion=transition 243: node 1: three's log came to BrokenAt(0)
scenario=a_head_in_an_answer_is_the_logs seed=0 commit=fdeb9747fe303298b95750387729f672255a247c assertion=transition 175: node 3: three's log came to BrokenAt(0)
scenario=a_head_in_an_answer_is_the_logs seed=1 commit=fdeb9747fe303298b95750387729f672255a247c assertion=transition 225: node 2: one's log came to BrokenAt(0)
scenario=a_head_in_an_answer_is_the_logs seed=2 commit=fdeb9747fe303298b95750387729f672255a247c assertion=transition 243: node 3: two's log came to BrokenAt(0)
scenario=a_head_in_an_answer_is_the_logs seed=3 commit=fdeb9747fe303298b95750387729f672255a247c assertion=transition 410: node 3: two's log came to BrokenAt(0)

## Frozen reds of owners out, step 3b and C1 (decision 191 (l), (p) B1, C1 and D; owners-kernel, about 10:47 pm, 11 Nov)

Run by `temper-v2 dst all --seeds 1` on ws-8 at work/kernel-owners-door d3a6351e5 and at main's code 41ae3bb30 (main 6f1cf1040 with only checks/44-vault-runs and docs/first-run/vault.qnt taken from the joint branch). Under decision 191 (p) D they are recorded as frozen reds and their files are not edited. Owner: none to fix (frozen); D deletes them once the suite covers S-POLICY-09, S-LOG-11 and S-EVOLVE-01.

Red on main already and red another way at the tip, main's words then the tip's, each cut at 120 characters:

- `a_head_in_an_answer_is_the_logs` seeds 0,1,2,3: main "transition 4428: too little was answered to say anything: Reached { receipts: 0, repeats: 0, reads: 0, ranges: 21, walks"; tip "transition 815: a range of three refused its owner". Why: a range of an actor's commits is the part AppCommits, which since step 3b only whom the app's policy names may read (S-LOG-07); an owner is no one the kernel knows.
- `the_chain_stays_whole_across_restarts` seeds 0,1,2,3,36: main "transition 17390: no holder came up on a log a caller had a head of: Reached { receipts: 0, repeats: 0, reads: 0, ranges"; tip "transition 815: a range of three refused its owner". Why: a range of an actor's commits is the part AppCommits, which since step 3b only whom the app's policy names may read (S-LOG-07); an owner is no one the kernel knows.
