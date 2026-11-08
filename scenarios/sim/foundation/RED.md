# Red

Every scenario here failed on its own assertion at commit `ad55579847d5`, where the seam and the host were real and `temper-sim` was its surface with nothing behind it: no steps ran, no fault fired and the trace hash was a constant.

| Scenario | Seed | Assertion |
| --- | --- | --- |
| seed_replays_to_an_identical_trace | 1 | no transitions ran |
| sample_bug_is_caught_and_replays | 1 | the bug went uncaught over 24 seeds from 1 |
| every_fault_kind_fires | 1 | never fired over 16 seeds: [CrashRestart, CrashInCommit, StalledHolder, Takeover, MessageLost, MessageDelayed, MessageDuplicated, MessageReordered, StoreReplyLost, TornWrite, LostFsync, ClockSkew]; fired {} |
| rule_broken_for_a_moment_is_caught | 1 | a rule broken for a moment went unseen |
| recovery_bug_is_found_while_faults_stay_on | 1 | the recovery bug went unfound over 12 seeds from 1 |
| plant_faults_off_before_restart_is_caught | 1 | the plant never ran: no node died |
| plant_hashmap_decision_changes_the_trace | 1 | seed 1 gave one trace twice, with a decision in hash order |
