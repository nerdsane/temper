# Red

That every run is replayed through the protocol, and a step the design does not allow fails it. Each scenario ran at the commit below, where `temper-sim` recorded each run's steps in the protocol's words and handed them to a judge that allowed everything and counted nothing. Each failed on its own assertion.

scenario=planted_step_fails_the_run seed=0 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=a second node takes an epoch already granted: seed 0 went uncaught
scenario=planted_step_fails_the_run seed=1 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=a second node takes an epoch already granted: seed 1 went uncaught
scenario=planted_step_fails_the_run seed=2 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=a second node takes an epoch already granted: seed 2 went uncaught
scenario=every_protocol_step_is_judged seed=0 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=over 8 seeds, never judged: every step the check lists
scenario=every_protocol_step_is_judged seed=1 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=over 8 seeds, never judged: every step the check lists
scenario=every_protocol_step_is_judged seed=2 commit=c66b0aa3378db7c2ae40246568df96b51e5fa311 assertion=over 8 seeds, never judged: every step the check lists

That a run's steps are judged on what the store did and what a caller heard, and not on the program's word. Each scenario, in its final form, ran at the commit below, where `temper-sim` recorded each run's steps from the store, the executor's reports and the router, and handed them to a judge switched off at its one entry, which allowed everything and counted nothing. Each failed on its own assertion. The plants are the auditor's and each guard's, and the rules were written before this commit, so this shows the scenarios fail with no rule behind them, not the order they were written in.

scenario=planted_step_fails_the_run seed=0 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=a takeover that does not move the epoch on: seed 0 went uncaught
scenario=planted_step_fails_the_run seed=1 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=a takeover that does not move the epoch on: seed 1 went uncaught
scenario=planted_step_fails_the_run seed=2 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=a takeover that does not move the epoch on: seed 2 went uncaught
scenario=every_protocol_step_is_judged seed=0 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=over 8 seeds, never judged: ["Transition", "Crash/died", "Crash/stopped", "EpochWritten/claim", "Acquire", "Recover/new", "Recover/restored", "Request", "StartFire", "Fires", "RunEnds", "Commit", "Stage/with a caller", "Stage/no caller", "Stage/with sends", "StageFile/snapshot", "StageFile/change", "Bind", "StoreReceive/snapshot", "StoreReceive/change", "Durable", "ReadEpochRecord/its own", "ReadEpochRecord/another's", "ReadEpochRecord/none", "Recheck", "Answer/reply", "Answer/handler's error", "SendLeaves", "WireAnswer", "CallerHears/here", "CallerHears/wire"]; judged but not listed: []
scenario=every_protocol_step_is_judged seed=1 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=over 8 seeds, never judged: ["Transition", "Crash/died", "Crash/stopped", "EpochWritten/claim", "Acquire", "Recover/new", "Recover/restored", "Request", "StartFire", "Fires", "RunEnds", "Commit", "Stage/with a caller", "Stage/no caller", "Stage/with sends", "StageFile/snapshot", "StageFile/change", "Bind", "StoreReceive/snapshot", "StoreReceive/change", "Durable", "ReadEpochRecord/its own", "ReadEpochRecord/another's", "ReadEpochRecord/none", "Recheck", "Answer/reply", "Answer/handler's error", "SendLeaves", "WireAnswer", "CallerHears/here", "CallerHears/wire"]; judged but not listed: []
scenario=every_protocol_step_is_judged seed=2 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=over 8 seeds, never judged: ["Transition", "Crash/died", "Crash/stopped", "EpochWritten/claim", "Acquire", "Recover/new", "Recover/restored", "Request", "StartFire", "Fires", "RunEnds", "Commit", "Stage/with a caller", "Stage/no caller", "Stage/with sends", "StageFile/snapshot", "StageFile/change", "Bind", "StoreReceive/snapshot", "StoreReceive/change", "Durable", "ReadEpochRecord/its own", "ReadEpochRecord/another's", "ReadEpochRecord/none", "Recheck", "Answer/reply", "Answer/handler's error", "SendLeaves", "WireAnswer", "CallerHears/here", "CallerHears/wire"]; judged but not listed: []
scenario=rare_steps_are_judged seed=0 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=never judged: ["EpochWritten/no owner", "Recover/reused", "StoreReceive/after its epoch moved on", "Unload/lost", "Unload/evicted", "Unload/handed off"]
scenario=rare_steps_are_judged seed=1 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=never judged: ["EpochWritten/no owner", "Recover/reused", "StoreReceive/after its epoch moved on", "Unload/lost", "Unload/evicted", "Unload/handed off"]
scenario=rare_steps_are_judged seed=2 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=never judged: ["EpochWritten/no owner", "Recover/reused", "StoreReceive/after its epoch moved on", "Unload/lost", "Unload/evicted", "Unload/handed off"]
scenario=a_log_replays_as_the_run_did seed=0 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=a claim the store never took: the log was accepted
scenario=a_log_replays_as_the_run_did seed=1 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=a claim the store never took: the log was accepted
scenario=a_log_replays_as_the_run_did seed=2 commit=7cbd4cc3424fd0c65351cf74e4bb108c23cf88ad assertion=a claim the store never took: the log was accepted

That a send leaves only with a released success, on the audit's reading of which run sent it. The first run of the background checks on main failed these seeds with the same words. Each scenario, in its final form, ran at the commit below, where the harness's audit kept only the last run to send each message. A frame that arrives twice runs a relay twice on one process, and each run sends its own copy of one message, so the first run's released send was judged by the second run's reply, which was still waiting.

scenario=a_log_replays_as_the_run_did seed=187 commit=12a1b097f8c509e480e82b73b77eb3ffd760745b assertion=transition 1434: message 97 left before its run's reply was released
scenario=a_log_replays_as_the_run_did seed=192 commit=12a1b097f8c509e480e82b73b77eb3ffd760745b assertion=transition 760: message 36 left before its run's reply was released
scenario=a_log_replays_as_the_run_did seed=194 commit=12a1b097f8c509e480e82b73b77eb3ffd760745b assertion=transition 1821: message 116 left before its run's reply was released

The first run of the background checks on main also failed this seed, in the scenario's earlier form. The run passed no check at all, and the test named the file it took out by a check that passed. Kept so that it is tried on every run of many seeds.

scenario=a_log_replays_as_the_run_did seed=199 commit=801f91579c4a3b51aa0e866c71516d4992bb8fb5 assertion=a file the store never took: the run had no such line

The script, with a caller on another node whose frame arrives twice, ran at the commit below, which still had the audit that kept only the last run to send each message. It is the same defect as seeds 187, 192 and 194 above, and here it shows on about three seeds in four.

scenario=rare_steps_are_judged seed=1 commit=0abba452a3c02e0bede71869a461deebba28dbfa assertion=transition 404: message 21 left before its run's reply was released
scenario=rare_steps_are_judged seed=2 commit=0abba452a3c02e0bede71869a461deebba28dbfa assertion=transition 410: message 21 left before its run's reply was released
