# Red

S-MODULE-11, S-MODULE-09 and S-WORK-07 of a calling module's run on a node, on the one real machine through the simulator, with the real host running what admission compiled and a stand-in at the one declared destination's address that does not honour keys. Each scenario first takes the seed's faults, with runs of each module among them. Each ran at the commit below, which is main (dac0c88c0) with these scenarios and their modules: no host has a door to link, so each node refuses the app's modules when it loads them, the app's actors fail their start as a malformed bundle, and no move that asks for a run commits.

scenario lines, by `temper-v2 dst <scenario> --seed 0`, on workspace-temper-v2-3:

scenario=a_calling_module_asks_once_and_takes_its_answer seed=0 commit=39dc4fd4cd135e469c916358b493935755a1b4e5 assertion=ask_asks_once on t00000000000000000000000000000005-a00000000000000000000000000000017-once: no answer in 4 tries, and its actor's start on each node says [Failed { why: MalformedBundle }, Starting, Starting]
scenario=a_run_past_its_most_calls_sends_nothing_more seed=0 commit=39dc4fd4cd135e469c916358b493935755a1b4e5 assertion=ask_asks_twice on t00000000000000000000000000000005-a00000000000000000000000000000017-one-call: no answer in 4 tries, and its actor's start on each node says [Failed { why: MalformedBundle }, Starting, Starting]
scenario=under_faults_each_run_sends_each_call_once seed=0 commit=39dc4fd4cd135e469c916358b493935755a1b4e5 assertion=ask_asks_once on t00000000000000000000000000000005-a00000000000000000000000000000017-last: no answer in 4 tries, and its actor's start on each node says [Failed { why: MalformedBundle }, Starting]

The same three were red at 0308134a3, before rustfmt and before a move with no answer said what its actor's start says, with `no answer in 4 tries` alone. `checks/49-module-load` passed at 39dc4fd4c, so `modules/compiled.rs` is what `temper-module-compile fixtures` writes for the two `.wat` beside it.
