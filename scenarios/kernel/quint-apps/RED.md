# Red

Real Quint apps on the real machine, under faults. Each scenario ran at the commit below, where the one loader's `App` reaches each actor through `HeldBundle` and `ServedMachine`, and `ServedMachine` answers every request `CouldNotRun`, so nothing a Quint app asks commits and no timer fires. Each failed on its own assertion. Sesh, 9 November: "pull real quint into the simulator now, don't wait for first-path".

These ran on a build workspace, through `ws-run`, so the simulator's record of them is in that workspace's clone.

scenario=a_quint_move_is_what_the_step_says seed=1 commit=3f412a5f73b72150bb877ec6c5d7e8e983a3b73a assertion=transition 136: parcel-1: print_label was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_apps_answers_survive_recovery seed=1 commit=3f412a5f73b72150bb877ec6c5d7e8e983a3b73a assertion=transition 136: parcel-1: print_label was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_apps_rules_hold_on_every_commit seed=1 commit=3f412a5f73b72150bb877ec6c5d7e8e983a3b73a assertion=transition 74: book did not commit: it answered Refused { reason: CouldNotRun { why: "a node does not serve what it holds yet" } }
scenario=a_quint_repeat_gets_its_first_receipt seed=1 commit=3f412a5f73b72150bb877ec6c5d7e8e983a3b73a assertion=transition 74: book did not commit: it answered Refused { reason: CouldNotRun { why: "a node does not serve what it holds yet" } }
scenario=a_quint_timer_fires_on_its_own seed=1 commit=3f412a5f73b72150bb877ec6c5d7e8e983a3b73a assertion=transition 74: book did not commit: it answered Refused { reason: CouldNotRun { why: "a node does not serve what it holds yet" } }
scenario=a_quint_counter_runs_under_faults seed=1 commit=3f412a5f73b72150bb877ec6c5d7e8e983a3b73a assertion=transition 88: counter-1: start was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_registry_runs_under_faults seed=1 commit=3f412a5f73b72150bb877ec6c5d7e8e983a3b73a assertion=transition 88: repository-1: repoint was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_shop_runs_under_faults seed=1 commit=3f412a5f73b72150bb877ec6c5d7e8e983a3b73a assertion=transition 114: customer-2: join was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_fuse_past_any_deadline_gives_up seed=1 commit=3f412a5f73b72150bb877ec6c5d7e8e983a3b73a assertion=transition 74: scripted-fuse: light was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise

The registry's own file changed for its floor, so it took a new red at the commit below, the machine put back to unfinished for that run, and the second commit after it puts the machine back.

scenario=a_quint_registry_runs_under_faults seed=1 commit=2c79803c70e64315ef6bc45db8e1c9587c8dc192 assertion=transition 90: repository-1: repoint was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
