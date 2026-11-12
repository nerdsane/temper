# Red

Platform logs (S-LOG-11) and the ids and lifetime of tenants and apps (S-TENANT-09). Each scenario ran at the commit below on the real path through the simulator: real nodes, the real host, and the production types of `temper_kernel::platform`, whose `PlatformMachine` was not built yet and refused every request. So each ask reached the machine and came back as a refusal, and each scenario failed on its own assertion that a move the platform may make should have committed. Every scenario failed so on seeds 1, 2 and 3.

scenario=a_rotated_key_stays_rotated seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=platform_facts_live_in_their_logs seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=record_platform_issuer by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=a_decision_names_the_positions_it_read seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=who_may_do_what_is_one_closed_table seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=ids_are_the_kernels_and_never_come_back seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=a_deleted_tenant_is_gone_for_good seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=a_deleted_app_is_gone_for_good seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=only_a_person_makes_an_app seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=readable_names_are_per_owner seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=caller_text_moves_no_key seed=1 commit=8d28e7f048155999451ee73907585fe97143aa99 assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }

## Red again, once the scenarios were corrected

The machine's first run showed six defects in these scenarios, so `script.rs`, `load.rs` and each scenario's steps changed, and the lines above no longer count. The lines below are from the corrected scenarios, on a tree with no machine: the commit they name branches from dba21c12, the last commit before it, so `PlatformMachine` still refuses every request. Each scenario ended on its own assertion that a move the platform may make should have committed.

scenario=a_rotated_key_stays_rotated seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=platform_facts_live_in_their_logs seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=record_platform_issuer by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=a_decision_names_the_positions_it_read seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=who_may_do_what_is_one_closed_table seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=ids_are_the_kernels_and_never_come_back seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=a_deleted_tenant_is_gone_for_good seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=a_deleted_app_is_gone_for_good seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=only_a_person_makes_an_app seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=readable_names_are_per_owner seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }
scenario=caller_text_moves_no_key seed=1 commit=53158ebfdc442d0982f7672beb53340a9443ec6e assertion=create_tenant by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on cluster-platform should have committed, and got Refused { reason: NotAllowed, read: [] }

## One scenario again, after its own file changed

`platform_facts_live_in_their_logs.rs` gained a type alias for lint, so it needs a red of its own. The machine is built now, so the commit below removes what the scenario is about: `record_identity` commits with no identity record in it, and the next commits put that back exactly.

scenario=platform_facts_live_in_their_logs seed=1 commit=df87e96f42cbed8677b9d05f2ad88ea97eff513a assertion=an identity record is not in the tenant's log

Main then changed `crates/temper-scenarios/src/main.rs`, which the line above can't outlast, so this is the same red again with main merged in.

scenario=platform_facts_live_in_their_logs seed=1 commit=c93f4408c4d1f1d491c5fe6b1051bc37223f5a6b assertion=an identity record is not in the tenant's log

## Two scenarios again, after the workload changed

`load.rs`, which all ten share, now goes on asking for a delete until one is answered, so every red above is out of date. The machine is built, so the commit below removes what two of these scenarios are about: a node's join commits with no record in it, and a tenant's delete commits with no key destroyed. The commits after it put that back exactly. The other eight still owe a red for this change.

scenario=a_deleted_tenant_is_gone_for_good seed=1 commit=b70ccd0e7b3233c81a6f2faaf1afeaebfd0f44d0 assertion=a tenant's delete left its key tdc88c0cdb296e7d50b720b13e951a41c-/data whole
scenario=platform_facts_live_in_their_logs seed=1 commit=b70ccd0e7b3233c81a6f2faaf1afeaebfd0f44d0 assertion=a node's join is not in the cluster's log

`load.rs` changed once more after those two, by one line clippy asked for, so these are the same two reds again, and the ones that count.

scenario=a_deleted_tenant_is_gone_for_good seed=1 commit=ee82e74f69ae9e91e51d0e2ebe71ddab8237dcc2 assertion=a tenant's delete left its key tdc88c0cdb296e7d50b720b13e951a41c-/data whole
scenario=platform_facts_live_in_their_logs seed=1 commit=ee82e74f69ae9e91e51d0e2ebe71ddab8237dcc2 assertion=a node's join is not in the cluster's log

## Four scenarios again: a vault key names its app

The platform machine resolved a vault name across the whole tenant, which S-DOOR-03 forbids. So `platform_facts_live_in_their_logs.rs`, `a_deleted_tenant_is_gone_for_good.rs`, `a_deleted_app_is_gone_for_good.rs` and `caller_text_moves_no_key.rs` now send an app with each vault move, and hold that a key resolves only in its own scope. The commit below has a vault key's new type, and a machine that refuses both vault moves. These four lines are the ones that count for these four.

scenario=platform_facts_live_in_their_logs seed=1 commit=fc08fa397d1f6294d1391311f347682a34354a56 assertion=record_vault_entry by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on tf3599d8fca3e7ae5df18367b81649965-platform should have committed, and got Refused { reason: BadInput { why: "a vault's key names its app, and this machine can't resolve one yet" }, read: [PlatformPosition { log: "tf3599d8fca3e7ae5df18367b81649965-platform", position: 6 }] }
scenario=a_deleted_tenant_is_gone_for_good seed=1 commit=fc08fa397d1f6294d1391311f347682a34354a56 assertion=record_vault_entry by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "a vault's key names its app, and this machine can't resolve one yet" }, read: [PlatformPosition { log: "tdc88c0cdb296e7d50b720b13e951a41c-platform", position: 4 }] }
scenario=a_deleted_app_is_gone_for_good seed=1 commit=fc08fa397d1f6294d1391311f347682a34354a56 assertion=record_vault_entry by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "a vault's key names its app, and this machine can't resolve one yet" }, read: [PlatformPosition { log: "tdc88c0cdb296e7d50b720b13e951a41c-platform", position: 3 }] }
scenario=caller_text_moves_no_key seed=1 commit=fc08fa397d1f6294d1391311f347682a34354a56 assertion=record_vault_entry by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None } on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "a vault's key names its app, and this machine can't resolve one yet" }, read: [PlatformPosition { log: "tdc88c0cdb296e7d50b720b13e951a41c-platform", position: 5 }] }

## One key, one write, every row, a deleted tenant under faults, and the rules on every view

The audit of this unit found these. Each scenario below changed, or is new, and `script.rs` and `load.rs` changed with them, so only the lines below count for these four. Each ran on the real path through the simulator.

Two things were wrong in the code, and neither is fixed by these commits. A retry after another move under its key ran again, and made a second app. The same key, caller and move with other input was told the first receipt and did nothing, so a rotation read as done while the old keys stayed. S-LOG-11 puts a platform log under the commit rules of any other actor, where one key with another action, other params or another principal is a typed conflict that writes nothing. `PlatformRefusal::KeyConflict` is here for that, and no move uses it yet. The scenario fails on the code as it stands, at the commit below. The view's rule fires first, as the rename under the create's key commits.

scenario=another_move_under_a_key_is_no_second_delivery seed=0 commit=514435c415188042bfb7a4b2f348dc299a56c5d3 assertion=transition 166: tdc88c0cdb296e7d50b720b13e951a41c-platform holds one key at 1 and 2: Caller("4")

Green needs: the first commit under a key kept, not the last, input compared as resolved (`handle` commits no input today, so a commit's digest covers nothing), and everything else under that key refused as `KeyConflict`.

The table now takes its actions from `PlatformAction::ALL` with no wildcard in `cell`, so a new action does not build without a row. Its three missing rows were right in the code, so the commits below take each out, and the commit after these lines puts them back.

Anyone may ask whose a pair is.

scenario=every_row_of_the_table_is_held seed=0 commit=5b1fb8f4e2caaa432c89651e5bd54aecf55a3b76 assertion=resolve_issuer by Nobody on cluster-platform: the table says not allowed, and it answered Refused { reason: BadInput { why: "this move takes other inputs" }, read: [PlatformPosition { log: "cluster-platform", position: 3 }] }

A person may revoke an identity.

scenario=every_row_of_the_table_is_held seed=0 commit=31f41b93eeba411ec409dea04e3321e4635a21bd assertion=revoke_identity by Person on tdc88c0cdb296e7d50b720b13e951a41c-platform: the table says not allowed, and it answered Refused { reason: BadInput { why: "this move takes other inputs" }, read: [PlatformPosition { log: "tdc88c0cdb296e7d50b720b13e951a41c-platform", position: 2 }] }

Anyone may read a standing.

scenario=every_row_of_the_table_is_held seed=0 commit=861f2506a76b099c4599831a2d8ce89985af9325 assertion=read_standing by Person on tdc88c0cdb296e7d50b720b13e951a41c-platform: the table says not allowed, and it answered Refused { reason: BadInput { why: "this move takes other inputs" }, read: [PlatformPosition { log: "tdc88c0cdb296e7d50b720b13e951a41c-platform", position: 2 }] }

A deleted tenant's log is asked while the faults are on, for a read or a move, and must say it is gone. Its script takes any refusal, so a log that says it never was passes the script and fails here, at the answer, under the seed's faults.

scenario=a_deleted_tenant_is_gone_for_good seed=0 commit=5b1fb8f4e2caaa432c89651e5bd54aecf55a3b76 assertion=transition 1891: a deleted tenant's log answered Refused { reason: NoSuch, read: [PlatformPosition { log: "t52713d89eabb580481a6c102045fd8f1-platform", position: 0 }] }

The rules on every view run in every look and every script here, on rows nobody was answered about. Each below fails inside a node, and the last is the id drawn with no epoch, which until now only `two_holders_of_one_position_draw_two_ids` caught, with its faults off.

A tenant's delete destroys a deleted app's keys again.

scenario=every_view_of_a_platform_log_holds_its_rules seed=0 commit=31f41b93eeba411ec409dea04e3321e4635a21bd assertion=transition 1606: t426371e4cac07f99924b22cdc9e9858d-platform destroys t426371e4cac07f99924b22cdc9e9858d-ac1809b2c4cca62b6212f942c2c90bb1d-/app at 6 and 11

A rename changes an app's installing owner.

scenario=every_view_of_a_platform_log_holds_its_rules seed=0 commit=861f2506a76b099c4599831a2d8ce89985af9325 assertion=transition 1280: t6f575988fc751ff919085bfa62d6c733-platform at 3 has app 41d1b786fb1c574a27c43631a9697833 installed by Some(User(OpaqueId("whoever renamed it"))), and it was Some(User(OpaqueId("ann")))

A deleted tenant's log still takes moves.

scenario=every_view_of_a_platform_log_holds_its_rules seed=2 commit=14d80d01c8592ef9275f53c9ba4c8355c0cfe203 assertion=transition 2189: tf3599d8fca3e7ae5df18367b81649965-platform holds rotate_keys at 5, after its tenant's delete at 4

An id is drawn from its log and position alone.

scenario=every_view_of_a_platform_log_holds_its_rules seed=0 commit=349923cfcf344f5e71e6a680dd22a84d43e86be6 assertion=transition 2430: the id Text("be8f2a9e5c37f4816c47e290b703bb45") was drawn by two moves: ("cluster-platform", Caller("75")) and ("cluster-platform", Caller("78"))

The simulator changed under all of these: the Takeover fault keeps a platform request on the log it names (DST finding 15), and the look now fails if an answer comes from any other log, where it used to pass over one.

Left as they are: `two_holders_of_one_position_draw_two_ids` runs with no drawn faults, since it stages one set interleaving. The second half of `the_key_table_does_what_a_commit_names` still runs `KeyTable` on a map in the scenario with a hand-played crash, the same on every seed, so that half is no DST. It covers S-LOG-04, which is held, and it stays until a key table runs on a simulated store, as taking it out now would lose the one thing that fails when a key's object goes before its id.

## What these do not reach yet

Each waits on a machine that is not there, so no scenario here can run it. Whoever counts these rows should know they rest on it.

- A read of an app's own records after a delete, on an app's own actors, and its routes, URLs and schema description: no actor machine or API serves them yet. Here what a delete must do shows in the platform log: the journaled key destruction, and that the log's own readers and movers refuse.
- The key table's objects: the store that holds them has no shell yet, so a key's destruction shows only as its `KeyDestroyed` in the commit, not as a key that no longer opens, and the 90 days stay out of reach.
- An owner who is not the installer: current owners are grants in the control actor, which runs on no simulator yet, so these scenarios' owner is always the one who installed the app.
- S-TENANT-09's default that a message a deleted app already sent still lands, and its outcome is dropped and counted: it needs messages between apps (S-WORK-06).
- S-LOG-11's chaining: a commit row holds no chain yet (S-LOG-07), so no scenario here looks at one. These hold a platform log to the one commit schema, whole positions and fencing across a change of holder, and its chain goes unchecked until the commit row has one.

## What wrong platform and door code passed

Wrong changes that passed every scenario, from `docs/DST-STRENGTH.md`. The commit named below took these out of code that exists: a cell of a platform log's table, its answer to a second delivery, a binding made once, a tenant's delete of a person's key, a platform commit's time, the epoch in a drawn id, a 303's method, an escape decoded past once, an unknown outcome, and multicast addresses. Each scenario ran there and failed on its own assertion. The commit after these lines puts the code back byte for byte. So they show that each scenario can fail on what it is for, on the same simulator and machine it now passes on, and not a run before the code was first written. They ran on a build workspace through `ws-run`.

A person may read a binding.

scenario=every_row_of_the_table_is_held seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=read_binding by Person on t2818b2d04341f256411a618435b54387-platform: the table says not allowed, and it answered Refused { reason: BadInput { why: "this move takes other inputs" }, read: [PlatformPosition { log: "t2818b2d04341f256411a618435b54387-platform", position: 2 }] }

A second delivery is decided again.

scenario=one_request_delivered_twice_is_one_move seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=transition 92: cluster-platform holds one request's key at 0 and 1, each as create_tenant

A pair is bound a second time.

scenario=a_platform_move_takes_only_what_it_says seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=bind_issuer by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None, agent_kind: None } on t2818b2d04341f256411a618435b54387-platform should have been refused, and got Applied { position: 3, read: [PlatformPosition { log: "t2818b2d04341f256411a618435b54387-platform", position: 2 }, PlatformPosition { log: "cluster-platform", position: 0 }], made: {} }

A tenant's delete leaves its people's keys.

scenario=a_delete_destroys_each_key_once seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=a tenant's delete had to destroy ["t2818b2d04341f256411a618435b54387-/data", "t2818b2d04341f256411a618435b54387-/identity", "t2818b2d04341f256411a618435b54387-/user/6b657074", "t2818b2d04341f256411a618435b54387-ae0c1f4468b25df34ba805a3606de7613-/app"], and destroyed ["t2818b2d04341f256411a618435b54387-/data", "t2818b2d04341f256411a618435b54387-/identity", "t2818b2d04341f256411a618435b54387-ae0c1f4468b25df34ba805a3606de7613-/app"]

A platform commit is timed by its holder's clock alone.

scenario=a_platform_log_keeps_its_commit_time seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=cluster-platform's commit at 1 is timed before the one at 0

An id is drawn from its log and position alone, with no epoch.

scenario=two_holders_of_one_position_draw_two_ids seed=0 commit=f44911db0d3b1a79d574e7b902dd96c5f8d0dd39 assertion=transition 184: the tenant id Text("a6b712bda0f996e5fe1ce950252cc9b6") was drawn by two moves: Caller("2") and Caller("3")

## What more wrong code passed

Wrong changes that passed every scenario, from `docs/DST-STRENGTH.md`. The commit named below took these out of code that exists: a key's destroying in its order, a node's join recorded once, an unknown outcome of a call, and credentials in a `Location`. Each scenario ran there and failed on its own assertion. The commit after these lines puts the code back byte for byte. So they show that each scenario can fail on what it is for, on the same simulator and machine it now passes on, and not a run before the code was first written. They ran on a build workspace through `ws-run`. `door_says_failed_only_when_nothing_left` changed after its line above, to stop once it has seen enough, so the line here is the one that counts.

A key's object goes before its id is on the list.

scenario=the_key_table_does_what_a_commit_names seed=0 commit=c4b9f331f8f84508da02327cf463f6b8d9c05789 assertion=destroying tdc88c0cdb296e7d50b720b13e951a41c-/user/616e6e takes [Delete { object: "cluster-one/keys/tdc88c0cdb296e7d50b720b13e951a41c-/user/616e6e" }, Write { object: "cluster-one/destroyed-keys/tdc88c0cdb296e7d50b720b13e951a41c-/user/616e6e", bytes: [] }]

A node joins a second time, and its certificate is replaced.

scenario=a_platform_fact_is_recorded_once seed=0 commit=c4b9f331f8f84508da02327cf463f6b8d9c05789 assertion=join_node by Principal { kind: Platform, id: OpaqueId("platform"), acting_for: None, agent_kind: None } on cluster-platform should have been refused, and got Applied { position: 2, read: [PlatformPosition { log: "cluster-platform", position: 1 }], made: {} }

## Another move under one key

A wrong change that passed every scenario, from `docs/DST-STRENGTH.md`. The commit named below had a platform log answer another move under one key with the first move's receipt. The scenario ran there and failed on its own assertion. The commit after these lines puts the code back byte for byte. So it shows that this scenario can fail on what it is for, and not a run before the code was first written. It ran on a build workspace through `ws-run`.

Another move under one key is told the first move's receipt.

scenario=another_move_under_a_key_is_no_second_delivery seed=0 commit=4430f7b22c4a91f12e9f84ee2075aab36c23804f assertion=transition 144: tdc88c0cdb296e7d50b720b13e951a41c-platform answered two moves at position 1: (4, Name("create_app"), Principal { kind: Person, id: OpaqueId("ann"), acting_for: None, agent_kind: None }) and (4, Name("rename_app"), Principal { kind: Person, id: OpaqueId("ann"), acting_for: None, agent_kind: None })

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=ids_are_the_kernels_and_never_come_back seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=create_tenant by Principal { kind: Platform, id: OpaqueId(platform), acting_for: None, agent_kind: None } on cluster-platform should have committed, and got Refused { reason: NoSuch, read: [] }
scenario=one_request_delivered_twice_is_one_move seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: create_tenant on cluster-platform should have committed: Refused { reason: NoSuch, read: [] }

## What a caller sends stops at its type

S-DOOR-09 and C-03, on the real machine, before `crates/temper-kernel/src/facts.rs`: a platform log commits what is only text with something in it, a key with anything beside its parts, and an app's id in whatever form it came.

scenario=caller_text_stops_at_its_type seed=1 commit=4a47a5001c757537229857031c279fc19c659a7c assertion=record_platform_issuer by Principal { kind: Platform, id: OpaqueId(platform, 8), acting_for: None, agent_kind: None } on cluster-platform should have been refused, and got Applied { position: 4, read: [PlatformPosition { log: "cluster-platform", position: 3 }], made: {} }
scenario=caller_text_stops_at_its_type seed=2 commit=4a47a5001c757537229857031c279fc19c659a7c assertion=record_platform_issuer by Principal { kind: Platform, id: OpaqueId(platform, 8), acting_for: None, agent_kind: None } on cluster-platform should have been refused, and got Applied { position: 4, read: [PlatformPosition { log: "cluster-platform", position: 3 }], made: {} }
scenario=caller_text_stops_at_its_type seed=3 commit=4a47a5001c757537229857031c279fc19c659a7c assertion=record_platform_issuer by Principal { kind: Platform, id: OpaqueId(platform, 8), acting_for: None, agent_kind: None } on cluster-platform should have been refused, and got Applied { position: 4, read: [PlatformPosition { log: "cluster-platform", position: 3 }], made: {} }

## Two scenarios build on main again, and count a new holder's rows

The builder found three things wrong in two scenarios here once main was merged in. `another_move_under_a_key_is_no_second_delivery` gave back its tenant's log as main's `Text` where it says `String`, so it did not build, and counted 0 rows on a log no node had loaded, which is how a log with no pending work stands after its holder dies and before anyone asks it, so a create delivered again under a new holder read as taking its log from 0 to 3 rows on a correct machine. Its holder's death now ends with a read of the pair's binding, so a new holder has loaded the log before its rows are counted. `every_row_of_the_table_is_held` had no row for six actions main added, so it did not build, and one flag per row, the cluster's log or a tenant's, which can't say that both take `read_commit`. Each row now says each log apart. Nothing either asserts is weaker.

Both ran on the real path through the simulator, on a branch from before the one-write machine (f0593ea25) with main merged in.

One key is one write. The machine isn't there, so a rename under the create's key commits beside it.

scenario=another_move_under_a_key_is_no_second_delivery seed=0 commit=2880f56ae39faf7391dd04c0713d772a28680c99 assertion=transition 166: tdc88c0cdb296e7d50b720b13e951a41c-platform holds one key at 1 and 2: Caller("4")

Every row of the table. Main has each row right, so the commit below takes one out, a tenant's log taking `read_commit`, which the old table could not say, and the commit after these lines puts it back.

scenario=every_row_of_the_table_is_held seed=0 commit=e9e63ebacd723c5df233dd3016e1ebb7e02058d2 assertion=read_commit by Platform on tdc88c0cdb296e7d50b720b13e951a41c-platform: the table says it gets past it, and it answered Refused { reason: NotAllowed, read: [PlatformPosition { log: "tdc88c0cdb296e7d50b720b13e951a41c-platform", position: 2 }] }

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `another_move_under_a_key_is_no_second_delivery` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).
- `one_request_delivered_twice_is_one_move` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).

## Delivered through the one client (triage, 11 November)

The two lines above failed on a first delivery its caller heard may have run, which the script read as never answered:
at main d67155b5d, "the caller's node died" (seed 0 of each) and "this node lost the actor" (seeds 1 and 2). SPEC lets a
caller settle that unknown by sending the same request under its key again (S-COMMIT-03), and decision 164 (h)'s one
client does that, for as long as a node promises its caller (60 s, and 5 s to hear its last try's end). From
de3e91450 both scenarios' `deliver` asks through it, first from the node the script names, and every assertion is as it
was. one_request_delivered_twice_is_one_move passes seeds 1 and 2 there. These still fail, each later in its script,
on what the client was told:

- another_move seed 0: each of three tries of a rotation was told it may have run ("the connection broke" twice, then
  "this node stopped"), under a crash, a crash between writes, a stalled holder and three store requests timed out,
  until its 60 s were gone.
- another_move seed 1: a rotation was told "this node lost the actor", then `NeverRan(Refused(LoadFailed))`, then
  `NeverRan(Refused(AtCapacity))` twice from two nodes, under a clock skew, until its 60 s were gone.
- another_move seed 2: a binding was told its handler failed, "database or disk is full", under a full disk. A write
  whose handler failed is not asked again (decision 164 (h)).
- one_request seed 0: a binding's second delivery, sent from node 2 at 19.3 s, heard no end of its one try by 84.8 s.

Causes, as far as known: seeds 0 of each wait past a node's promise under faults that keep coming, and seed 2 is a told
failure of a scripted write; both are the question held for Sesh on the one client's bound and on told handler failures
(run/held-for-sesh.md, stream B's real-client row). Seed 1's refusals at capacity, with a handful of actors on three
nodes, are not explained yet (F: reproduce and triage).

scenario=another_move_under_a_key_is_no_second_delivery seed=0 commit=de3e91450729d9249261f0067eb2901bc75d7c7a assertion=transition 710: rotate_keys on t426371e4cac07f99924b22cdc9e9858d-platform was never answered
scenario=another_move_under_a_key_is_no_second_delivery seed=1 commit=de3e91450729d9249261f0067eb2901bc75d7c7a assertion=transition 732: rotate_keys on t426371e4cac07f99924b22cdc9e9858d-platform was never answered
scenario=another_move_under_a_key_is_no_second_delivery seed=2 commit=de3e91450729d9249261f0067eb2901bc75d7c7a assertion=transition 184: bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform was never answered
scenario=one_request_delivered_twice_is_one_move seed=0 commit=de3e91450729d9249261f0067eb2901bc75d7c7a assertion=transition 672: bind_issuer on t426371e4cac07f99924b22cdc9e9858d-platform was never answered

## Frozen reds of owners out, step 3b and C1 (decision 191 (l), (p) B1, C1 and D; owners-kernel, about 10:47 pm, 11 Nov)

Run by `temper-v2 dst all --seeds 1` on ws-8 at work/kernel-owners-door d3a6351e5 and at main's code 41ae3bb30 (main 6f1cf1040 with only checks/44-vault-runs and docs/first-run/vault.qnt taken from the joint branch). Under decision 191 (p) D they are recorded as frozen reds and their files are not edited. Owner: none to fix (frozen); D deletes them once the suite covers S-POLICY-09, S-LOG-11 and S-EVOLVE-01.

Red at the tip and green at main's code, in the tip's words, cut at 200 characters:

- `a_delete_destroys_each_key_once` seeds 0: "rename_app by Principal { kind: Person, id: OpaqueId(bob, 3), acting_for: None, agent_kind: None } on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: NotAll". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `a_deleted_app_is_gone_for_good` seeds 0,1: "delete_app by Principal { kind: Person, id: OpaqueId(ann, 3), acting_for: None, agent_kind: None } on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: NotAll". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `a_platform_move_takes_only_what_it_says` seeds 0: "delete_app by Principal { kind: Platform, id: OpaqueId(platform, 8), acting_for: None, agent_kind: None } on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason:". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `caller_text_stops_at_its_type` seeds 0,1,2,3: "which is not red: exit 1 with no failed assertion: ))] was refused as NotAllowed". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `every_row_of_the_table_is_held` seeds 0: "write_vault_key by Person on tdc88c0cdb296e7d50b720b13e951a41c-platform: the table says it gets past it, and it answered Refused { reason: NotAllowed, read: [PlatformPosition { log: "tdc88c0cdb296e7d5". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `every_view_of_a_platform_log_holds_its_rules` seeds 0,2: "over 32 seeds under faults no app's rename was answered: Shown { tenants_made: 131, bound: 75, rotated: 44, keys_read_after_rotation: 55, apps_made: 39, apps_renamed: 0, apps_deleted: 0, tenants_delet". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `ids_are_the_kernels_and_never_come_back` seeds 0,1: "delete_app by Principal { kind: Platform, id: OpaqueId(platform, 8), acting_for: None, agent_kind: None } on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason:". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `one_request_delivered_twice_is_one_move` seeds 0: "transition 744: rename_app on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed: Refused { reason: NotAllowed, read: [PlatformPosition { log: "tdc88c0cdb296e7d50b720b13e951a41c-platform". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `platform_facts_live_in_their_logs` seeds 0,1: "rename_app by Principal { kind: Person, id: OpaqueId(ann, 3), acting_for: None, agent_kind: None } on tf3599d8fca3e7ae5df18367b81649965-platform should have committed, and got Refused { reason: NotAll". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `readable_names_are_per_owner` seeds 0,1: "rename_app by Principal { kind: Person, id: OpaqueId(ann, 3), acting_for: None, agent_kind: None } on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: NotAll". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `the_key_table_does_what_a_commit_names` seeds 0: "delete_app by Principal { kind: Person, id: OpaqueId(bob, 3), acting_for: None, agent_kind: None } on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: NotAll". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).

## Frozen reds of RecordVaultEntry taken by no log (owners-kernel, about 3:15 pm, 12 Nov; decision 189)

work/owners-kernel-record-vault-entry fcfdfdc94 makes no platform log take `PlatformAction::RecordVaultEntry`: it sealed a vault value on the tenant's log with no control actor's decision, and nothing in production sends it (the review of 9f9984c6d's notes). Each scenario below needs that move applied on the tenant's log as the platform, so each is refused NotAllowed there and goes red. Read from the code, not run before the landing (LANDING.md rule 13); the background checks' run after the push names each red's words. Their files are not edited. Owner: none to fix (frozen); D deletes them, with the action's name, once the suite covers S-DOOR-03's vault writes.
- `platform_facts_live_in_their_logs`: its line 151, `script.applied(&tenant.log, &the_platform(), PlatformAction::RecordVaultEntry, key)`.
- `caller_text_moves_no_key`: its line 127, the user-scoped key applied.
- `a_deleted_app_is_gone_for_good`: its lines 69 to 74, the key applied before the app's delete.
- `a_deleted_tenant_is_gone_for_good`: its lines 62 to 67, the key applied before the tenant's delete.
