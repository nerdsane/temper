# Red

That the simulator keeps to its standard. Each scenario ran at the commit below, where the seam and the host were real and `temper-sim` was its surface with nothing behind it: no step ran, no fault fired and every trace hash was a constant. Each failed on its own assertion.

scenario=seed_replays_to_an_identical_trace seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=no transitions ran
scenario=sample_bug_is_caught_and_replays seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=the bug went uncaught over 24 seeds from 1
scenario=every_fault_kind_fires seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=no fault landed during a recovery
scenario=rule_broken_for_a_moment_is_caught seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=a rule broken for a moment went unseen
scenario=recovery_bug_is_found_while_faults_stay_on seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=the recovery bug went unfound over 12 seeds from 1
scenario=plant_faults_off_before_restart_is_caught seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=the plant never ran: no node died
scenario=plant_hashmap_decision_changes_the_trace seed=1 commit=77a9360ee3bdd00125f782599fc166eb0f6c0783 assertion=seed 1 gave one trace twice, with a decision in hash order
