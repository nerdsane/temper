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

Two bugs real Quint exposed, each failing on its own assertion at the commit below with the machine serving and no fix in. `child_id` starts from its parent's id, so a guard that asks whether a child's table holds it read false, and a label under a part it had went on to the spawn. A row in the kernel holds the two times the kernel keeps on it, so a rule across moves that compared two rows whole read false once a move had set one.

scenario=a_quint_guard_finds_a_child_by_its_id seed=1 commit=581e7bcf2d31756e8bc87775f37efae2318a44d0 assertion=transition 102: a label under a part it has should be refused by "It is a new label.", and it answered Refused { reason: ChildExists { record: Name("Label") } }
scenario=a_quint_rule_compares_rows_by_their_fields seed=1 commit=581e7bcf2d31756e8bc87775f37efae2318a44d0 assertion=transition 124: scripted-shelf: retire was refused for RuleBroken { rule: Name("retiring_changes_nothing_else"), sentence: Sentence("Retiring a shelf changes nothing else.") } on the log at Some(1), and the step says otherwise

The registry's own file changed for its floor, so it took a new red at the commit below, the machine put back to unfinished for that run, and the second commit after it puts the machine back.

scenario=a_quint_registry_runs_under_faults seed=1 commit=2c79803c70e64315ef6bc45db8e1c9587c8dc192 assertion=transition 90: repository-1: repoint was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise

All of these scenarios share `table_workload.rs`, which changed so that a first move draws among first moves, and the registry's own file went back to the shared floor of 20. So each took a new red at the commit below, the machine put back to unfinished for those runs, and the second commit after it puts the machine back.

scenario=a_quint_move_is_what_the_step_says seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 158: parcel-2: revise was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_apps_answers_survive_recovery seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 158: parcel-2: revise was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_apps_rules_hold_on_every_commit seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 76: book did not commit: it answered Refused { reason: CouldNotRun { why: "a node does not serve what it holds yet" } }
scenario=a_quint_repeat_gets_its_first_receipt seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 76: book did not commit: it answered Refused { reason: CouldNotRun { why: "a node does not serve what it holds yet" } }
scenario=a_quint_timer_fires_on_its_own seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 76: book did not commit: it answered Refused { reason: CouldNotRun { why: "a node does not serve what it holds yet" } }
scenario=a_quint_counter_runs_under_faults seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 90: counter-1: start was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_registry_runs_under_faults seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 90: tooldefinition-1: register was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_shop_runs_under_faults seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 90: customer-1: join was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_fuse_past_any_deadline_gives_up seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 76: scripted-fuse: light was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise
scenario=a_quint_guard_finds_a_child_by_its_id seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 76: book did not commit: it answered Refused { reason: CouldNotRun { why: "a node does not serve what it holds yet" } }
scenario=a_quint_rule_compares_rows_by_their_fields seed=1 commit=e7f770671bcf8b43fb0fea7d2f207c6f0317d69f assertion=transition 76: scripted-shelf: put_up was refused for CouldNotRun { why: "a node does not serve what it holds yet" } on the log at None, and the step says otherwise

## Under the door

`watching.rs` now holds each move to the app's real door as well as to the step, through `through_the_door` and a `CedarDoor` over the app's own statements, as the machine's is. A refusal the door decided on a clock or on rows a guard reads before it runs can't be asked of the step, so `compare_refusals` skips those and holds the rest. The samples gained what their timers and guards need: `attempt_missed`, a person's read of `Label`, `burn` and `go_off`, each in the `.qnt` and its const alike. The shop's statements show each form and permit few moves, so `Sample.permits_every_move` appends a permit of every action to a person and an agent on the loaded app, for the shop alone, its forbids still winning, with its floor and `checks/quint-skin/shop/shop.qnt` as they were. Nothing here asserts less. Each ran at the commit below, with main merged in, where the real door's types are in their crates and no machine has a door, so a move the door refuses commits, and the watcher's door says so. One seed each, through `ws-run`. The door on every machine turns these green.

scenario=a_quint_move_is_what_the_step_says seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 103: parcel-1 on node 2, at 1: print_label committed None and the step refuses it for PolicyRefused
scenario=a_quint_apps_answers_survive_recovery seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 103: parcel-1 on node 2, at 1: print_label committed None and the step refuses it for PolicyRefused
scenario=a_quint_apps_rules_hold_on_every_commit seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 148: scripted-parcel on node 1, at 3: revise committed None and the step refuses it for PolicyRefused
scenario=a_quint_repeat_gets_its_first_receipt seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 148: repeated-parcel on node 1, at 3: revise committed None and the step refuses it for PolicyRefused
scenario=a_quint_timer_fires_on_its_own seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 525: timed-parcel on node 1, at 5: archive committed None and the step refuses it for PolicyRefused
scenario=a_quint_fuse_past_any_deadline_gives_up seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 2004: fuse-1 on node 3, at 0: light committed None and the step refuses it for PolicyRefused
scenario=a_quint_counter_runs_under_faults seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 293: counter-4 on node 3, at 0: start committed None and the step refuses it for PolicyRefused
scenario=a_quint_registry_runs_under_faults seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 278: tooldefinition-3 on node 3, at 1: delist committed None and the step refuses it for PolicyRefused
scenario=a_quint_guard_finds_a_child_by_its_id seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 144: labelled-parcel on node 1, at 3: scan committed None and the step refuses it for PolicyRefused
scenario=a_quint_rule_compares_rows_by_their_fields seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 204: shelf-1 on node 3, at 1: retire committed None and the step refuses it for PolicyRefused
scenario=a_quint_shop_runs_under_faults seed=1 commit=33062c555bedbaba1c33aa5f6c8352d3d6161019 assertion=transition 194: customer-1 on node 1, at 4: greet committed None and the step refuses it for PolicyRefused

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=a_quint_apps_rules_hold_on_every_commit seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: scripted-parcel: book was refused for NoKey on the log at None, and the step says otherwise
scenario=a_quint_guard_finds_a_child_by_its_id seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: labelled-parcel: book was refused for NoKey on the log at None, and the step says otherwise
scenario=a_quint_repeat_gets_its_first_receipt seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: repeated-parcel: book was refused for NoKey on the log at None, and the step says otherwise
scenario=a_quint_rule_compares_rows_by_their_fields seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: scripted-shelf: put_up was refused for NoKey on the log at None, and the step says otherwise
scenario=a_quint_timer_fires_on_its_own seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: timed-parcel: book was refused for NoKey on the log at None, and the step says otherwise

A Quint app holds to what its text says, at a commit that takes its behaviour out: a Quint `<` reads as at most. The next commit but one puts it back.

scenario=a_quint_app_does_what_its_text_says seed=1 commit=08f982056db071831b3539ad5ffbecb70b5f2720 assertion=transition 364: is_less on guards answered Applied { position: 13 }

`a_quint_app_does_what_its_text_says` now says its statements already permit its moves, which the sample's new field asks, and asserts what it did. Here no host hands a machine its door, so no move commits, on seed 1, through `ws-run`.

scenario=a_quint_app_does_what_its_text_says seed=1 commit=af45c51e1437b7eaed0bf7b3fefbf77b2810df1c assertion=transition 76: guards: open was refused for EngineError { why: "no host has handed this machine a policy door" } on the log at None, and the step says otherwise

An app as a store holds it: the bytes of what the one loader made, read back through the IR's one decoder. At the commit below no stored bytes read as a bundle, so no actor of the app starts.

scenario=a_stored_bundle_runs_what_the_loader_made seed=1 commit=da8626342c2f58e236d5aabd63cb814cb8650e16 assertion=the run committed 0 moves, and it should have at least 20: 0 answered as applied, 0 as replayed, 0 refused, 1268 not answered {"NeverRan(BudgetUsed)": 172, "NeverRan(NoConnection)": 185, "NeverRan(Refused(Fenced))": 65, "NeverRan(Refused(LoadFailed))": 499, "NeverRan(Refused(ShuttingDown))": 19, "Unknown(\"the connection broke\")": 65, "Unknown(\"this node stopped\")": 226, "the caller's node died": 37}

A verdict is all a node has to go by, so what it serves comes from the verdict that lets it. At the commit below a verdict that admits a bundle holds nothing to serve.

scenario=an_admitting_verdict_holds_what_a_node_serves seed=1 commit=bb684bd937d2362687d53b8858b443d4e01cba10 assertion=a verdict that admits a bundle holds nothing to serve

`an_admitting_verdict_holds_what_a_node_serves` now says its statements already permit its moves, which the sample's new field asks, and asserts what it did. Here no host hands a machine its door, on seed 1, through `ws-run`.

scenario=an_admitting_verdict_holds_what_a_node_serves seed=1 commit=96fd03c18c56677eb6afbbbbb331ceb04d100b8d assertion=transition 90: note-1: write was refused for EngineError { why: "no host has handed this machine a policy door" } on the log at None, and the step says otherwise

`a_stopped_rule_refuses_every_move` runs on a branch beside main, for Sesh's answer on a rule its search stopped short of: with the machine as it stands and `verdict_of` not yet changed, it stops at the verdict that makes such a rule runtime-enforced.

scenario=a_stopped_rule_refuses_every_move seed=1 commit=8ccf933f7417b802b422aa4b90e5929a325fd5eb assertion=a one-actor rule its search stopped short of, with no proof, should be runtime-enforced, and it is Rejected(NotYetProven)

The same scenario took another actor's message, so its file changed and it took a new red, the machine put back to where a message ran no checks. A commit a message left at the rule's edge is what stopped it.

scenario=a_stopped_rule_refuses_every_move seed=1 commit=9a49ed568728e65b0a9a04adad84d1bac66d75b8 assertion=transition 1321: edge-tally on node 1, at 68: add at 68 leaves the rule count_stays_low broken

Sesh, decision 99: policy decides first. `watching.rs`, the judge these share, now asks the real door first, by the kernel's own `asked_first`, then the step and the door, as the machine must. The lead's word for this is decision 106. At the commit below the machine still runs the step first, so a caller with no permit hears the step's refusal where the judge says the policy's, on every seed tried.

scenario=a_quint_move_is_what_the_step_says seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 918: parcel-7: scan was refused for NoSuchRecord on the log at None, and the step says otherwise
scenario=a_quint_move_is_what_the_step_says seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 429: parcel-3: print_label was refused for NoSuchRecord on the log at None, and the step says otherwise
scenario=a_quint_apps_answers_survive_recovery seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 918: parcel-7: scan was refused for NoSuchRecord on the log at None, and the step says otherwise
scenario=a_quint_apps_answers_survive_recovery seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 429: parcel-3: print_label was refused for NoSuchRecord on the log at None, and the step says otherwise
scenario=a_quint_apps_rules_hold_on_every_commit seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 695: scripted-parcel: scan was refused for Guard { sentence: Sentence(A label is scanned five times at most.) } on the log at Some(9), and the step says otherwise
scenario=a_quint_apps_rules_hold_on_every_commit seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 651: parcel-1: print_label was refused for Guard { sentence: Sentence(A label has a part.) } on the log at Some(0), and the step says otherwise
scenario=a_quint_repeat_gets_its_first_receipt seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 695: repeated-parcel: scan was refused for Guard { sentence: Sentence(A label is scanned five times at most.) } on the log at Some(9), and the step says otherwise
scenario=a_quint_repeat_gets_its_first_receipt seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 636: parcel-1: print_label was refused for Guard { sentence: Sentence(A label has a part.) } on the log at Some(0), and the step says otherwise
scenario=a_quint_fuse_past_any_deadline_gives_up seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 2027: scripted-fuse: burn was refused for Guard { sentence: Sentence(Only the spark lights the far end.) } on the log at Some(1), and the step says otherwise
scenario=a_quint_fuse_past_any_deadline_gives_up seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 2111: scripted-fuse: burn was refused for Guard { sentence: Sentence(Only the spark lights the far end.) } on the log at Some(1), and the step says otherwise
scenario=a_quint_counter_runs_under_faults seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 167: counter-3: start was refused for Guard { sentence: Sentence(A count starts at zero or more.) } on the log at None, and the step says otherwise
scenario=a_quint_counter_runs_under_faults seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 155: counter-1: bump was refused for WrongStatus on the log at Some(1), and the step says otherwise
scenario=a_quint_timer_fires_on_its_own seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 2833: parcel-4: revise was refused for Guard { sentence: Sentence(A parcel has a hundred attempts at most.) } on the log at Some(3), and the step says otherwise
scenario=a_quint_timer_fires_on_its_own seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 1046: parcel-2: load was refused for WrongStatus on the log at Some(1), and the step says otherwise
scenario=a_quint_registry_runs_under_faults seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 559: tooldefinition-4: bump was refused for WrongStatus on the log at Some(1), and the step says otherwise
scenario=a_quint_registry_runs_under_faults seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 162: tooldefinition-1: bump was refused for WrongStatus on the log at Some(1), and the step says otherwise
scenario=a_quint_guard_finds_a_child_by_its_id seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 625: labelled-parcel: revise was refused for Guard { sentence: Sentence(A parcel has a hundred attempts at most.) } on the log at Some(8), and the step says otherwise
scenario=a_quint_guard_finds_a_child_by_its_id seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 261: parcel-1: revise was refused for NoSuchRecord on the log at None, and the step says otherwise
scenario=a_quint_rule_compares_rows_by_their_fields seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 469: shelf-3: put_up was refused for Guard { sentence: Sentence(A shelf has a slot.) } on the log at None, and the step says otherwise
scenario=a_quint_rule_compares_rows_by_their_fields seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 529: shelf-2: retire was refused for WrongStatus on the log at Some(1), and the step says otherwise
scenario=a_stored_bundle_runs_what_the_loader_made seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 167: counter-3: start was refused for Guard { sentence: Sentence(A count starts at zero or more.) } on the log at None, and the step says otherwise
scenario=a_stored_bundle_runs_what_the_loader_made seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 155: counter-1: bump was refused for WrongStatus on the log at Some(1), and the step says otherwise
scenario=an_admitting_verdict_holds_what_a_node_serves seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 445: note-9: amend was refused for NoSuchRecord on the log at None, and the step says otherwise
scenario=an_admitting_verdict_holds_what_a_node_serves seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 14771: note-97: amend was refused for NoSuchRecord on the log at None, and the step says otherwise
scenario=a_quint_shop_runs_under_faults seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 1451: cart-13: add_line was refused for Guard { sentence: Sentence(A line has a part.) } on the log at Some(0), and the step says otherwise
scenario=a_quint_shop_runs_under_faults seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 4376: visit-38: visit was refused for WrongStatus on the log at Some(1), and the step says otherwise

## A verifier no kernel ships

A verifier is no name an app declares: the loader reads `hmac` into a closed type of the IR, and refuses any other word. The commit below holds the scenario and the skin's reason for that refusal, while the IR still holds a name and the loader's checks still refuse it, so a route's word never comes to that reason. This ran on a build workspace, through `ws-run`.

scenario=a_verifier_no_kernel_ships_is_refused seed=0 commit=d905b9ab56e56b9d2450fbfa10c6c41ec59838dc assertion=a route whose verifier is no_such_verifier was not refused by the skin: Checks(LoaderRefusal { kind: Door, within: Name("paid_hook"), problem: VerifierNotShipped(Name("no_such_verifier")) })

The scenario as it now stands names no crate of the skin's, since only the checking crate's one loader may depend on one, and draws what a shop draws. So it took a new red: the commit below has the closed type and took out the skin's refusal, so any word reads as the one verifier. The commit after this line puts that back byte for byte.

scenario=a_verifier_no_kernel_ships_is_refused seed=0 commit=321957fea3caed5c4b35d69d3e147de2d03b6890 assertion=a route whose verifier is no_such_verifier was admitted

A move's message reaches a record of another actor, and its end comes back to the sender, as a node's program runs one. At the commit below the router drops what a handler sends, as a node with no Messaging did, since `temperd_runtime::node` started the engine alone and its event loop dropped `Event::Deliver`. The next commit but one puts the router back and starts a node with Messaging.

scenario=a_quint_message_reaches_another_actor seed=1 commit=22a1c171acb3cf9713dd285be3c05821fbbbb74d assertion=transition 2018: 3 errands were sent to Desk-d1 and no message landed: the logs hold only {Name("open_desk"), Name("send"), Name("tidy")}

The same, again on main's tree, since `watching.rs`, the judge it shares, changed on main after the line above. The next commit but one puts the router back.

scenario=a_quint_message_reaches_another_actor seed=1 commit=58198536840a98d2bb8e838372405a728bef4cd7 assertion=transition 2018: 3 errands were sent to Desk-d1 and no message landed: the logs hold only {Name("open_desk"), Name("send"), Name("tidy")}

The same, with the scenario as `cargo fmt` writes it, at a merge with main that holds what the scenarios crate shares now. The next commit but one puts the router back.

scenario=a_quint_message_reaches_another_actor seed=1 commit=cf2f99a53563dc23417516c78d9f7b3133c7fcde assertion=transition 2018: 3 errands were sent to Desk-d1 and no message landed: the logs hold only {Name("open_desk"), Name("send"), Name("tidy")}

## Decision 146: a make, and a follow-on on the status its move leaves

Four scenarios on two public samples, `texts/tours.qnt` (a make, a make if missing, one id on several types) and `texts/pagers.qnt` (a follow-on that depends on the status its move leaves), through the one loader, the real door and the real machine as a node's program runs them, with a holder killed by the script and the seed's faults after. Each ran at the commit below, which is main at `5830b69ff` with only these scenarios, their two helpers (`held_logs.rs`, `touring.rs`) and the two samples added, where the Temper library has no make, so the one loader refuses `tours.qnt` at its first `Make` as an unknown name, and the Quint skin refuses any follow-on list that is not literal, so it refuses `pagers.qnt` at the touch's `if` as `FollowOnNotLiteral`. That refusal is the assertion each failed on, on seeds 0, 1 and 2. What each asserts past the load is in `work/build/run/unit-notes/lang-146.md` in the records repo and in each file's head; none of it has run yet. These ran on a build workspace, through `ws-run`.

scenario=a_quint_make_lands_once_under_retries_and_crashes seed=0 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=a_quint_make_lands_once_under_retries_and_crashes seed=1 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=a_quint_make_lands_once_under_retries_and_crashes seed=2 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=a_quint_make_if_missing_on_a_record_there_changes_nothing seed=0 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=a_quint_make_if_missing_on_a_record_there_changes_nothing seed=1 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=a_quint_make_if_missing_on_a_record_there_changes_nothing seed=2 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=two_quint_types_sharing_an_id_stay_two_records seed=0 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=two_quint_types_sharing_an_id_stay_two_records seed=1 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=two_quint_types_sharing_an_id_stay_two_records seed=2 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=a_quint_follow_on_goes_by_the_status_its_move_left seed=0 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused pagers.qnt: Spec(Refusal { location: Location { line: 43, column: 13 }, reason: FollowOnNotLiteral, naming: None })
scenario=a_quint_follow_on_goes_by_the_status_its_move_left seed=1 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused pagers.qnt: Spec(Refusal { location: Location { line: 43, column: 13 }, reason: FollowOnNotLiteral, naming: None })
scenario=a_quint_follow_on_goes_by_the_status_its_move_left seed=2 commit=df885b046118f4d233ba1d8783f75d454b81bc11 assertion=the one loader refused pagers.qnt: Spec(Refusal { location: Location { line: 43, column: 13 }, reason: FollowOnNotLiteral, naming: None })

## Red of a personal value by an undeclared door

The sheet showed the flow as not declared, and nothing refused it.

scenario=a_personal_value_leaves_only_by_a_declared_door seed=0 commit=cfe28386685879c13b4596348f14c97b1f49e199 assertion=a personal value goes out by a door not declared to carry it, and the one loader took that

Again on the merge commit below, since `watching.rs`, which these scenarios share, changed on main for policy first while this waited, before the code.

scenario=a_personal_value_leaves_only_by_a_declared_door seed=0 commit=e6b7545b7c099895f8a75a54e8383e535e1c6de1 assertion=a personal value goes out by a door not declared to carry it, and the one loader took that

Again on main as it stood when this was ready to land, since `running.rs` and `table_workload.rs`, which these scenarios share, changed on main while it waited: at the commit below the loader's door checks leave out the personal flows', for that one commit, and the commit after this line puts the call back byte for byte (decision 106). The run's state at that commit records seeds 0, 1 and 2 failing on an assertion. Its printed lines were lost with the connection, so the assertion below is the scenario's one sentence for that failure, as the runs above printed it.

scenario=a_personal_value_leaves_only_by_a_declared_door seed=0 commit=9e9a5beb50892e0ae6904a311c18312fb8ac0ca8 assertion=a personal value goes out by a door not declared to carry it, and the one loader took that
scenario=a_personal_value_leaves_only_by_a_declared_door seed=1 commit=9e9a5beb50892e0ae6904a311c18312fb8ac0ca8 assertion=a personal value goes out by a door not declared to carry it, and the one loader took that
scenario=a_personal_value_leaves_only_by_a_declared_door seed=2 commit=9e9a5beb50892e0ae6904a311c18312fb8ac0ca8 assertion=a personal value goes out by a door not declared to carry it, and the one loader took that

## Asked as a node's door asks (DST-FINDINGS 110)

Every send now goes to the actor the door names for its receiver's type and id, `<Set>-<id>`, as on a node (`work/lang-names`, 2fd0cacbc, DST-FINDINGS 110). `a_stopped_rule_refuses_every_move` asked the tally and the feeder by their ids alone and read their logs under those, so the feeder's message went to an actor nothing read. It now asks and reads both as a node's door does, through `scripted_on` and the kernel's `name_at_the_door`. No assertion changed its point. So a scenario asked that way passes before the fix too: there a sender the door named already sent to the door's name. Each red is at the commit below, which takes the door's naming out of `name_to_send_to` for that one commit, as it was before 7f4f1a651, so every send goes to its receiver's id alone. Each failed there on its own assertion on seeds 0, 1 and 2, through `ws-run`. Two commits later the line is back byte for byte.

scenario=a_stopped_rule_refuses_every_move seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1374: a message that would break the rule came, and no commit of it says the rule refused it
scenario=a_stopped_rule_refuses_every_move seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1382: a message that would break the rule came, and no commit of it says the rule refused it
scenario=a_stopped_rule_refuses_every_move seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 1336: a message that would break the rule came, and no commit of it says the rule refused it

## The whole-form fixture holds a Make and a MakeIfMissing

`checks/49-quint-skin`'s read-or-refused wants the whole-form fixture to hold every follow-on the library lists, and decision 146 adds `Make` and `MakeIfMissing`. So the shop's `remind` makes a customer under the order's code and makes it again only if missing, in `checks/quint-skin/shop/shop.qnt` and, byte for byte, in `texts/shop.rs`, and the order's `Msg` gains `DoJoin`. The two scenarios that load the shop run that text. At the commit below the library's text lists neither form, as a tree before decision 146's makes does, so the one loader refuses the shop naming `Make`, and each failed there on its own assertion on seeds 0, 1 and 2, through `ws-run`. Two commits later the two lines are back in the library byte for byte.

scenario=a_quint_shop_runs_under_faults seed=0 commit=fbb78bfd043ec6ae9c3991ae27f5bd82d4498c18 assertion=the one loader refused shop.qnt: Spec(Refusal { location: Location { line: 314, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=a_quint_shop_runs_under_faults seed=1 commit=fbb78bfd043ec6ae9c3991ae27f5bd82d4498c18 assertion=the one loader refused shop.qnt: Spec(Refusal { location: Location { line: 314, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=a_quint_shop_runs_under_faults seed=2 commit=fbb78bfd043ec6ae9c3991ae27f5bd82d4498c18 assertion=the one loader refused shop.qnt: Spec(Refusal { location: Location { line: 314, column: 7 }, reason: UnknownName, naming: Some(Name("Make")) })
scenario=a_verifier_no_kernel_ships_is_refused seed=0 commit=fbb78bfd043ec6ae9c3991ae27f5bd82d4498c18 assertion=a route whose verifier is no_such_verifier was refused as UnknownName
scenario=a_verifier_no_kernel_ships_is_refused seed=1 commit=fbb78bfd043ec6ae9c3991ae27f5bd82d4498c18 assertion=a route whose verifier is no_such_verifier was refused as UnknownName
scenario=a_verifier_no_kernel_ships_is_refused seed=2 commit=fbb78bfd043ec6ae9c3991ae27f5bd82d4498c18 assertion=a route whose verifier is no_such_verifier was refused as UnknownName

## A message sent only while an optional Id holds an Id: `SendToRecordIfAny`

The watchers sample (`texts/watchers.qnt`) gives a ticket `watcher: Opt[DeskId]`. A nudge sends `SendToRecordIfAny({ to: t.watcher, msg: DoHear({ from: "a nudge" }), paths: told_paths })` and then asks for its count by an intent. Passing a ticket on tells the desk that watched it before the move. The whole-form fixture holds the form too, so read-or-refused finds it once the library lists it: the shop's `remind` greets the order's customer by `SendToRecordIfAny({ to: if (v.self.total > 0) Some(v.self.customer) else None, msg: DoGreet({ note: "reminded" }), paths: no_paths })`, in `checks/quint-skin/shop/shop.qnt` and, byte for byte, in `texts/shop.rs`. So the shop scenarios move again too.

No code on this tree knows the form. At the commit below the one loader refuses both texts, naming it, and all four scenarios failed there on their own assertions, on seeds 0, 1 and 2, through `ws-run`. Against pinned Quint 0.33.0, each text with the library as it stands fails on that one name alone. With the library given the one line `| SendToRecordIfAny({ to: Opt[Id], msg: m, paths: Paths })`, both typecheck. The shop was checked with its own generated part. The watchers were checked with a hand-written `Do` in each module standing in for that part, its move values alone, since no tool here writes the marked part outside the loader. The ticket's `Msg` is the desk's whole `Do`, as in `docs/first-run/errands.qnt`, since Quint keeps one name for each variant across a file's modules.

These scenarios first had a red at d82a91102 on `work/if-any-red`, off another base. That one can't count here, so these are the reds. `a_quint_message_if_any_is_sent_exactly_when_its_field_holds_an_id` now reads the script's tickets' and desks' logs from their holders, woken if they sleep, and then every other log a node up holds. The if-any-code builder found that once the faults end the nodes may hold none of them, and the scenario then counted nothing.

What each asserts once the texts load:

- `a_quint_message_if_any_goes_to_the_desk_its_field_names`: scripted nudges and hand-overs, each committing exactly one message to the desk the field named before the move, at step 0, then the count, or the count alone. A hand-over from no desk sends nothing and leaves the new desk named. A desk nobody opened is still where the message goes, and refuses it there for `NoSuchRecord`. Each message is decided once by the desk it names and by no other, and ends once in its ticket's log by `told`, or `turned` for the refusal. Each count comes once, and no log is under a bare id. The first ticket's holder dies once the script is done, then the seed's workload runs under its faults and goes quiet.
- `a_quint_message_if_any_is_sent_exactly_when_its_field_holds_an_id`: after the seed's workload under its faults, every nudge and hand-over on those logs is held to its ticket as the log held it before the move. Every decision of such a message is in the actor the door names for the desk its commit planned. Both kinds, sent and left out, must be among them.
- `a_quint_shop_runs_under_faults` and `a_verifier_no_kernel_ships_is_refused`: as before, on the shop that now holds the form.

scenario=a_quint_message_if_any_goes_to_the_desk_its_field_names seed=0 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=the one loader refused watchers.qnt: Spec(Refusal { location: Location { line: 126, column: 7 }, reason: UnknownName, naming: Some(Name("SendToRecordIfAny")) })
scenario=a_quint_message_if_any_goes_to_the_desk_its_field_names seed=1 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=the one loader refused watchers.qnt: Spec(Refusal { location: Location { line: 126, column: 7 }, reason: UnknownName, naming: Some(Name("SendToRecordIfAny")) })
scenario=a_quint_message_if_any_goes_to_the_desk_its_field_names seed=2 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=the one loader refused watchers.qnt: Spec(Refusal { location: Location { line: 126, column: 7 }, reason: UnknownName, naming: Some(Name("SendToRecordIfAny")) })
scenario=a_quint_message_if_any_is_sent_exactly_when_its_field_holds_an_id seed=0 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=the one loader refused watchers.qnt: Spec(Refusal { location: Location { line: 126, column: 7 }, reason: UnknownName, naming: Some(Name("SendToRecordIfAny")) })
scenario=a_quint_message_if_any_is_sent_exactly_when_its_field_holds_an_id seed=1 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=the one loader refused watchers.qnt: Spec(Refusal { location: Location { line: 126, column: 7 }, reason: UnknownName, naming: Some(Name("SendToRecordIfAny")) })
scenario=a_quint_message_if_any_is_sent_exactly_when_its_field_holds_an_id seed=2 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=the one loader refused watchers.qnt: Spec(Refusal { location: Location { line: 126, column: 7 }, reason: UnknownName, naming: Some(Name("SendToRecordIfAny")) })
scenario=a_quint_shop_runs_under_faults seed=0 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=the one loader refused shop.qnt: Spec(Refusal { location: Location { line: 316, column: 7 }, reason: UnknownName, naming: Some(Name("SendToRecordIfAny")) })
scenario=a_quint_shop_runs_under_faults seed=1 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=the one loader refused shop.qnt: Spec(Refusal { location: Location { line: 316, column: 7 }, reason: UnknownName, naming: Some(Name("SendToRecordIfAny")) })
scenario=a_quint_shop_runs_under_faults seed=2 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=the one loader refused shop.qnt: Spec(Refusal { location: Location { line: 316, column: 7 }, reason: UnknownName, naming: Some(Name("SendToRecordIfAny")) })
scenario=a_verifier_no_kernel_ships_is_refused seed=0 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=a route whose verifier is no_such_verifier was refused as UnknownName
scenario=a_verifier_no_kernel_ships_is_refused seed=1 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=a route whose verifier is no_such_verifier was refused as UnknownName
scenario=a_verifier_no_kernel_ships_is_refused seed=2 commit=2090f0203fce891495ac18e35ecca56afa47034f assertion=a route whose verifier is no_such_verifier was refused as UnknownName

Restored (decision 183, stream D, from the loosenings found in main's history): `a_stopped_rule_refuses_every_move` counts a scripted move committed only if it answered Applied, or Replayed once it had asked again under its key, and a first asking told Replayed fails (row 88's assertion half; its retries are stream B's to replace). At the commit below, with plant writer p4's S-VERIFY-06--a-rule-across-moves-reads-after-as-before in (scratchpad/plants/p4/patches/), it fails as below, through the stream D queue on ws10; the commit after this one takes the plant out.

scenario=a_stopped_rule_refuses_every_move seed=0 commit=d73f300c0da788e87797a5cd54efe58afd42f2b3 assertion=transition 1030: edge-tally on node 1, at 64: take_back at 64 leaves the rule count_never_falls broken
scenario=a_stopped_rule_refuses_every_move seed=1 commit=d73f300c0da788e87797a5cd54efe58afd42f2b3 assertion=transition 1030: edge-tally on node 1, at 64: take_back at 64 leaves the rule count_never_falls broken
scenario=a_stopped_rule_refuses_every_move seed=2 commit=d73f300c0da788e87797a5cd54efe58afd42f2b3 assertion=transition 1032: edge-tally on node 1, at 64: take_back at 64 leaves the rule count_never_falls broken
scenario=a_stopped_rule_refuses_every_move seed=305 commit=d73f300c0da788e87797a5cd54efe58afd42f2b3 assertion=transition 1030: edge-tally on node 1, at 64: take_back at 64 leaves the rule count_never_falls broken

History row 88 (a_stopped_rule_refuses_every_move: one ask, Replayed not taken for committed) did not land with this batch: main rewrote that file (lang-names) after its red, so it stays at main's text and the restoration is to be made again on it, red first.

## DST findings 173: two senders of two types under one id mint one follow-on key (stream F)

`a_message_from_each_of_two_types_one_id_is_taken_twice` ran through `temper-v2 dst` on workspace 3 at the commit below, which is main 0ba8c4d16 with the scenario and its app (`texts/messengers.qnt`) added, seeds 0 to 3, each twice. Each failed on its own assertion: the runner and the courier sharing the id `x` each sent `Desk-d1` a message from its first move, under one caller key at one place in their logs, and the desk took only the runner's. The kernel keys a commit's follow-ons by the sender's record id alone, so the two messages had one key, and the desk took the courier's as the runner's repeat.

scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=0 commit=7d054bdc52370dadf408247e787904fc871a2302 assertion=transition 1400: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]
scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=1 commit=7d054bdc52370dadf408247e787904fc871a2302 assertion=transition 1392: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]
scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=2 commit=7d054bdc52370dadf408247e787904fc871a2302 assertion=transition 1144: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]
scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=3 commit=7d054bdc52370dadf408247e787904fc871a2302 assertion=transition 1392: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]

The same scenario, now judging the desk after the seed's run with its faults (it had a pass of its own with no faults, which `checks/60-no-phase-without-faults` named), at the commit below, where the kernel's follow-on keys are main's again: seeds 0 to 3, each twice, on workspace 3, each the same failure.

scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=0 commit=ccb5825ccf1468fc295108fab4a9809e1f3714e4 assertion=transition 31877: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]
scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=1 commit=ccb5825ccf1468fc295108fab4a9809e1f3714e4 assertion=transition 33498: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]
scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=2 commit=ccb5825ccf1468fc295108fab4a9809e1f3714e4 assertion=transition 31767: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]
scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=3 commit=ccb5825ccf1468fc295108fab4a9809e1f3714e4 assertion=transition 30454: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]

The same scenario, now reading the desk's history and each sender as a caller reads them, through the shared client (`client::ask`) with the seed's faults still on and no phase without them, at the commit below, where the kernel's follow-on keys are main's again: seeds 0 to 3, each twice, on workspace 4. Seeds 0, 2 and 3 failed on the desk's takes, as before. Seed 1 failed otherwise: the desk's history went to the client four times, each for as long as a node promises its caller, and was never served; the last it was told is `Unavailable { code: Runtime }`. With the kernel's fix (35b26df46) seeds 0 to 19 pass, each twice, seed 1 among them.

scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=0 commit=6fc0ad59a9f696ebd2bc8f9d100ce17ee241187f assertion=transition 33722: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]
scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=1 commit=6fc0ad59a9f696ebd2bc8f9d100ce17ee241187f assertion=transition 40558: Desk-d1's history went to the client 4 times under the seed's faults, and the last it was told is Some(Unavailable { code: Runtime, reflects: Reflects { actor: "Desk-d1", position: None } })
scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=2 commit=6fc0ad59a9f696ebd2bc8f9d100ce17ee241187f assertion=transition 31864: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]
scenario=a_message_from_each_of_two_types_one_id_is_taken_twice seed=3 commit=6fc0ad59a9f696ebd2bc8f9d100ce17ee241187f assertion=transition 31532: a runner and a courier sharing the id x each sent Desk-d1 a message, and it took ["1:Some(Text(a runner))"]

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_message_from_each_of_two_types_one_id_is_taken_twice` seeds 2: "Desk-d1's history went to the client 4 times under the seed'". Cause: a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps).
- `a_quint_app_does_what_its_text_says` seeds 0: "guards was asked and said the caller's node died". Cause: under faults in waits (F: reproduce and triage).
- `a_quint_follow_on_goes_by_the_status_its_move_left` seeds 0: "Pager-q was asked and said the caller's node died". Cause: under faults in waits (F: reproduce and triage).
- `a_quint_make_if_missing_on_a_record_there_changes_nothing` seeds 0,1: "Tour-c was asked and said the caller's node died". Cause: under faults in waits (F: reproduce and triage) (seeds 0); a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps) (seeds 1).
- `a_quint_message_if_any_goes_to_the_desk_its_field_names` seeds 0: "Ticket-t-alone was asked and said the caller's node died". Cause: under faults in waits (F: reproduce and triage).
- `a_quint_timer_fires_on_its_own` seeds 0: "two attempts were due and 1 fired". Cause: a timer promise under faults in waits (F: reproduce and triage).
- `a_stopped_rule_refuses_every_move` seeds 0,305: "Tally-edge-tally was asked 8 times and said NeverRan(NoConne". Cause: a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps).

## Frozen reds under decision 191 (p) 3: a make's id is typed (made-ids stream, 11 November)

A make's id is the maker's own id or one the kernel mints, and never text (decision 191 (p) 3). These three scenarios' fixture,
texts/tours.qnt, makes its tickets, passes and venues under ids taken from a tour's fields (`t.code`, `t.venue`), which typed made
ids refuse, so the one loader refuses it before anything runs. They are frozen (decision 189) and tours.qnt is not edited, at the
lead's ruling (about 5:20 pm): they are recorded here as frozen reds, red at work/made-ids-typed 62c032d69 on
ws-3 by run/pre-push.sh, and stay so until the suite covers their promises (S-COMMIT-01, S-COMMIT-04, S-WORK-05) and D deletes
them. One record per natural key, a venue of one name across tours, is what a declared unique value's claim is for (S-COMMIT-04).
checks/quint-skin/apps/tours.qnt is the same app with typed make ids, which checks/49-quint-walks-the-step and 49-quint-skin read.

- `a_quint_make_lands_once_under_retries_and_crashes` seeds 0,1,2: "the one loader refused tours.qnt: Spec(Refusal { location: Location { line: 238, column: 7 }, reason: TypeMismatch { expected: Id, found: Str }". Cause: its fixture makes records under ids taken from fields, which typed made ids refuse (decision 191 (p) 3).
- `a_quint_make_if_missing_on_a_record_there_changes_nothing` seeds 0,1,2: the same refusal. Cause: the same.
- `two_quint_types_sharing_an_id_stay_two_records` seeds 0,1,2: the same refusal. Cause: the same.
