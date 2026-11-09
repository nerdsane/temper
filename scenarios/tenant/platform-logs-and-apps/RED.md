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

## What these do not reach yet

Each waits on a machine that is not there, so no scenario here can run it. Whoever counts these rows should know they rest on it.

- A read of an app's own records after a delete, on an app's own actors, and its routes, URLs and schema description: no actor machine or API serves them yet. Here what a delete must do shows in the platform log: the journaled key destruction, and that the log's own readers and movers refuse.
- The key table's objects: the store that holds them has no shell yet, so a key's destruction shows only as its `KeyDestroyed` in the commit, not as a key that no longer opens, and the 90 days stay out of reach.
- An owner who is not the installer: current owners are grants in the control actor, which runs on no simulator yet, so these scenarios' owner is always the one who installed the app.
- S-TENANT-09's default that a message a deleted app already sent still lands, and its outcome is dropped and counted: it needs messages between apps (S-WORK-06).
- S-LOG-11's chaining: a commit row holds no chain yet (S-LOG-07), so no scenario here looks at one. These hold a platform log to the one commit schema, whole positions and fencing across a change of holder, and its chain goes unchecked until the commit row has one.
