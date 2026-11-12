# Red

Who is calling (S-AUTH-01, S-AUTH-02, S-AUTH-03, S-AUTH-08). Each scenario ran on the real path through the simulator: real nodes, the real host, the real `PlatformMachine` and `MoveMachine`, and the production door in `temper_kernel::caller`, whose bodies are not built yet. Issuers are programs outside v2, each with a real P-256 key the seed draws, so what they sign is a real ES256 credential. Each scenario failed on its own assertion on seeds 1, 2 and 3. Twelve stop at the first thing this unit lands that is missing, a binding whose marks are off unless set. `platform_names_stay_out_of_tenant_reach` runs admission first and stops there, on a bundle that names `GenerateCedarPolicy` and is admitted.

scenario=two_principals_forge_nothing seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=a_follow_on_acts_as_its_cause_stored seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=principal_ids_are_opaque seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=an_erased_person_comes_back_new seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=a_credential_acts_only_in_its_tenant seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=verification_answers_three_ways seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=marks_say_what_a_binding_yields seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=only_a_managing_binding_lets_an_agent_touch_an_app seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=key_sets_are_checked_where_they_enter seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=a_pair_is_bound_in_one_tenant seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=platform_names_stay_out_of_tenant_reach seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=an action named GenerateCedarPolicy should have been refused for naming the platform, and got Ok(())
scenario=kinds_come_from_the_binding_alone seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=policy_sees_the_kind seed=1 commit=44ff1984ed89d2cc3c3a4a82b0e2b2522ebc78c2 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }

## Red again, for a verifier that ships

`platform_names_stay_out_of_tenant_reach` gave its bundle's route a verifier named `hmac_sha256`. The loader has refused any verifier but `hmac` since cea8a587, so the scenario stopped at its first admission and asked nothing about platform names. Its one word changed, and it ran with the loader's refusal of a platform name unfinished.

scenario=platform_names_stay_out_of_tenant_reach seed=1 commit=6d0d61554f00b6b9ebe35f4aeb041a68e87d726f assertion=an action named GenerateCedarPolicy should have been refused for naming the platform, and got Ok(())

## What the door's shape asks

A scenario moves bytes and no more. `CallerDoor::begin` and `CallerDoor::heard` say what to ask of which log, so which logs are read, in what order and by what actions is the builder's. A reply that never came reaches `heard` as `None`. `PendingAsk` stays `Clone`, and `Verification`, `Verifying` and `VerifiedCaller` stay `PartialEq`. A credential is a compact ES256 JWS, with its `kid` in the header, `iss`, `aud`, `sub` and `exp` in seconds, and optional `client_id` and `agent_kind`. A binding's keys are hex `x` and `y`, as `scenarios/tenant/platform-logs-and-apps/script.rs` writes them, and that file's six-input bind still has to work.

## Not here

- Two tenants binding one pair at once: S-COMMIT-04's claim steps, which first-path adds, so S-AUTH-02's row stays not met until then.
- An input, filter or key given as a subject and turned into the id at the door, and every answer naming the caller's own id (S-AUTH-01's default): no API exists to carry them.
- A module's output never setting a principal, and no module receiving a raw credential: no module host exists. `two_principals_forge_nothing` holds that no row of any log holds a raw credential or a subject.
- A hook a bundle invokes: the IR has no way to say so, so admission is held on a bundle naming a platform hook or type.

## Red again, on the tree that goes green

Main moved under the first red, and with it files these scenarios share, so each ran again at the door's unfinished surface on the merged tree, and each failed on its own assertion on seed 1.

scenario=two_principals_forge_nothing seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=a_follow_on_acts_as_its_cause_stored seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=principal_ids_are_opaque seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=an_erased_person_comes_back_new seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=a_credential_acts_only_in_its_tenant seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=verification_answers_three_ways seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=marks_say_what_a_binding_yields seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=only_a_managing_binding_lets_an_agent_touch_an_app seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=key_sets_are_checked_where_they_enter seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=a_pair_is_bound_in_one_tenant seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=platform_names_stay_out_of_tenant_reach seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=an action named GenerateCedarPolicy should have been refused for naming the platform, and got Ok(())
scenario=kinds_come_from_the_binding_alone seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }
scenario=policy_sees_the_kind seed=1 commit=e4cd92381dc6c2f55c0db2b7391786a8f2f615e9 assertion=bind_issuer on tdc88c0cdb296e7d50b720b13e951a41c-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [] }

## A verifier the kernel ships

`platform_names_stay_out_of_tenant_reach` named a route's verifier `hmac_sha256`, and `SHIPPED_VERIFIERS` lists only `hmac`, so the loader refused the bundle it must admit. It now names `hmac`. Editing a scenario needs a new red, so the commit named below took out the refusal of a bundle that names the platform, and the scenario failed on its own assertion. The commit after this line puts the code back byte for byte.

scenario=platform_names_stay_out_of_tenant_reach seed=0 commit=f31ef6bdf38cab301895718f9d97637412760852 assertion=an action named GenerateCedarPolicy should have been refused for naming the platform, and got Ok(())

## Red again, for what the audit found no scenario held

An audit of the green tree found code these scenarios never held: removing it, or breaking it, left all thirteen green, and the door's steps never ran while a fault was on. So each was added to, `world.rs` with them, and `the_door_holds_under_faults` is new. What was added: the platform issuer's forged, expired and tenant-naming credentials; a credential on another tenant's route; what is no credential at all, on a declared route too and past `PRESENTED_BYTES`; another algorithm over the binding's own key; a deleted tenant's credential; the named-tenant check again in `move_from`; a tenant's pair of the platform's issuer; a pair bound to one app that tries to make or change one; one issuer and subject in two tenants and under two root keys; the sealed subject, by its hex in every row and by opening only under that person's key; an id erased before its first write; a blank issuer on the first-start record; complete inputs for what only the platform writes, each refused as `NotAllowed`; and arming the notes' timer in the workload, with the last arming fired once the faults are over.

The door is on main, so nothing but `subject_in` was missing from the code. To see each scenario as it now stands fail with the door missing, commit dabef74c took `CallerDoor::begin` back to unbuilt, and it comes to unavailable for every request. The commit after this one takes that back. Each failed at its first verification, so a red here shows the door missing and does not reach what was added. On the door as it is on main, the scenarios ran on seeds 1, 2 and 3 after this red: thirteen passed, and `principal_ids_are_opaque` failed on `subject_in`.

scenario=two_principals_forge_nothing seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=a_follow_on_acts_as_its_cause_stored seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=principal_ids_are_opaque seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=an_erased_person_comes_back_new seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=a_credential_acts_only_in_its_tenant seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=a's person should have verified, and got Unavailable
scenario=verification_answers_three_ways seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=marks_say_what_a_binding_yields seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=only_a_managing_binding_lets_an_agent_touch_an_app seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=key_sets_are_checked_where_they_enter seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=a_pair_is_bound_in_one_tenant seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=platform_names_stay_out_of_tenant_reach seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=kinds_come_from_the_binding_alone seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=a subject with a service prefix should have verified, and got Unavailable
scenario=policy_sees_the_kind seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable
scenario=the_door_holds_under_faults seed=1 commit=2d75b1beeb92d7d9b330f42237915645992a574c assertion=ann should have verified, and got Unavailable

`CallerDoor::subject_in` is the one thing still to build: given a tenant, a person's id and the text of an identity record's `sealed_subject`, the subject it opens to under that person's key, and `None` under anyone else's. It is there unbuilt, answering `None`.

## A verifier the kernel ships, on this main

Main's merge changed `crates/temper-scenarios/src/heavy.rs`, so the line at `f31ef6bd` stops counting. This ran as it stands at the commit below, with `check_no_kernel_name` letting a bundle name the platform for that run, on seed 1, through `ws-run`.

scenario=platform_names_stay_out_of_tenant_reach seed=1 commit=b6e2ab539b6111058739eb9789a33ecfa0caad13 assertion=an action named GenerateCedarPolicy should have been refused for naming the platform, and got Ok(())

Each of these at a commit that takes its behaviour out: any algorithm a credential's header names is taken, and a rotation loses its binding's app. The next commit but one puts them back.

scenario=a_credential_is_read_one_way seed=1 commit=2bbfea14514a2b2a07633473afe5c5e4966f5a55 assertion=no algorithm at all must be refused as BadSignature, and got Verified(VerifiedCaller { principal: Principal { kind: Person, id: OpaqueId("def088666fab96abae72437cc35ff2675400d02e1107b120e9806b3e5b3cc4be"), acting_for: None, agent_kind: None }, acts_in: Tenant(TenantId(293140221965130210559008686370511234076)), verified_under: Some(IssuerAudience { issuer: "https://raw.example/site", audience: "records" }), agent_kind: None, read: [PlatformPosition { log: "cluster-platform", position: 3 }, PlatformPosition { log: "tdc88c0cdb296e7d50b720b13e951a41c-platform", position: 0 }], identity: Some(PersonBehind { tenant: TenantId(293140221965130210559008686370511234076), log: "tdc88c0cdb296e7d50b720b13e951a41c-platform", id: OpaqueId("def088666fab96abae72437cc35ff2675400d02e1107b120e9806b3e5b3cc4be"), first: OpaqueId("def088666fab96abae72437cc35ff2675400d02e1107b120e9806b3e5b3cc4be"), generation: 0, issuer: "https://raw.example/site", subject: [115, 117, 98, 106, 101, 99, 116, 45, 100, 101, 101, 45, 55, 55] }) })
scenario=a_binding_keeps_what_it_was_bound_with seed=1 commit=2bbfea14514a2b2a07633473afe5c5e4966f5a55 assertion=a rotation left a binding's app at None

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=a_credential_is_read_one_way seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=create_tenant on cluster-platform should have committed, and got Refused { reason: NoSuch, read: [] }
scenario=key_sets_are_checked_where_they_enter seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=create_tenant on cluster-platform should have committed, and got Refused { reason: NoSuch, read: [] }
scenario=platform_names_stay_out_of_tenant_reach seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=create_tenant on cluster-platform should have committed, and got Refused { reason: NoSuch, read: [] }

## A verifier is a closed type

`platform_names_stay_out_of_tenant_reach` builds a route, and a route's verifier is now `VerifierKind::RequestSignature` and no name, so its file follows that with no assertion changed. Editing a scenario needs a new red, so the commit named below took out the refusal of a bundle that names the platform, and the scenario failed on its own assertion. The commit after this line puts the code back byte for byte. This ran on a build workspace, through `ws-run`.

scenario=platform_names_stay_out_of_tenant_reach seed=0 commit=ac3b971310e5e35717aed4a833912642af1fde21 assertion=an action named GenerateCedarPolicy should have been refused for naming the platform, and got Ok(())

The scenarios crate then lost a dependency and the variant its name, so this red again, at a commit that took out the same refusal. The commit after this line puts it back byte for byte.

scenario=platform_names_stay_out_of_tenant_reach seed=0 commit=321957fea3caed5c4b35d69d3e147de2d03b6890 assertion=an action named GenerateCedarPolicy should have been refused for naming the platform, and got Ok(())

## A message the pace lets by

The background checks' `60-dst` at a24e6008 failed `a_follow_on_acts_as_its_cause_stored` on seed 18, and it failed so on main from 81a1efcd, the push that brought B-10's pace (e2f2b16b), with d97cb46a before it passing. The note's overdue nudge started eight times in one millisecond, each attempt rolling back on a full disk. The ninth was turned away by its pace, and the message that went next was refused by the vendored turns audit, which predated the pace (DST-FINDINGS 72). The audit change came in d0103fb8, with this scenario's file unchanged. Seed 18 failed so at the commit below, which is an ancestor of it, through `ws-run`, and is named here so that every run of many seeds tries it.

scenario=a_follow_on_acts_as_its_cause_stored seed=18 commit=56a3ae8f6216a4ab36d4d1681765e6cda2c7e6e1 assertion=transition 4036: two messages ran in a row on t00000000000000000000000000000001-a00000000000000000000000000000001-nudged-note while a timer was due

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_follow_on_acts_as_its_cause_stored` seeds 18: "nudged-note answered and no node holds it". Cause: under faults in waits (F: reproduce and triage).
- `a_pair_is_bound_in_one_tenant` seeds 0: "ann, on the other audience should have verified, and got Una". Cause: one ask under faults, none again under its key (B: the one client).
- `only_a_managing_binding_lets_an_agent_touch_an_app` seeds 0: "ann under a pair of one app should have verified, and got Un". Cause: one ask under faults, none again under its key (B: the one client).
- `verification_answers_three_ways` seeds 0: "a person of a deleted tenant should have been refused as Unk". Cause: one ask under faults, none again under its key (B: the one client).

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_binding_keeps_what_it_was_bound_with` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 0,1); one ask under faults, none again under its key (B: the one client) (seeds 2).
- `a_credential_acts_only_in_its_tenant` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 0,1); one ask under faults, none again under its key (B: the one client) (seeds 2).
- `a_credential_is_read_one_way` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).
- `a_follow_on_acts_as_its_cause_stored` seeds 0,1: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).
- `a_pair_is_bound_in_one_tenant` seeds 1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 1); one ask under faults, none again under its key (B: the one client) (seeds 2).
- `an_erased_person_comes_back_new` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 0,1); one ask under faults, none again under its key (B: the one client) (seeds 2).
- `key_sets_are_checked_where_they_enter` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 0,1); one ask under faults, none again under its key (B: the one client) (seeds 2).
- `kinds_come_from_the_binding_alone` seeds 0,1: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).
- `marks_say_what_a_binding_yields` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).
- `only_a_managing_binding_lets_an_agent_touch_an_app` seeds 1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 1); one ask under faults, none again under its key (B: the one client) (seeds 2).
- `platform_names_stay_out_of_tenant_reach` seeds 0,1: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).
- `policy_sees_the_kind` seeds 0,1: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).
- `principal_ids_are_opaque` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 0,1); one ask under faults, none again under its key (B: the one client) (seeds 2).
- `the_door_holds_under_faults` seeds 0,1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage) (seeds 0,1); one ask under faults, none again under its key (B: the one client) (seeds 2).
- `two_principals_forge_nothing` seeds 0,1: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).
- `verification_answers_three_ways` seeds 1,2: "create_tenant on cluster-platform was never answered". Cause: under faults in waits (F: reproduce and triage).

## Red with a stopped node's exit (A1, the lead's Q2)

When a node's runtime stops, the simulator now ends that life there and then, as a real node's `std::process::exit(1)` does on `Event::Stopped` (the commit before this one). Before, the stopped node's program went on, and nothing replaced it while any of its process's requests were out. That gives a node one more way to go down between a move that committed and its caller hearing so. Crash faults and a holder's death were ways already. The caller's next try under the same key then hears `Replayed { position }`, the first receipt S-COMMIT-03 promises for a repeat. This folder's world takes only `Applied` as a commit (world.rs, `moved` and its callers), so it fails there. That is the scenario holding a commit to its first try's answer, not a wrong answer. The folder is frozen under decision 189, and the rebuilt suite reads a keyed repeat's answer as the same move.

Run on ws-7 at the exit commit and at its base c64b9c025, seeds 0 to 9 (run/logs/a1-q2/):
- seeds 0 and 6 are red with the exit alone, each hearing Replayed for a move that committed;
- seed 8 is red at the base alone ("nudged-note answered and no node holds it");
- seeds 1, 4 and 5 are red at both.

scenario=a_follow_on_acts_as_its_cause_stored seed=0 commit=0eede2fa704d assertion=Edit by Principal { kind: Person, id: OpaqueId(1494238ffca34787b837fbf4ba8402b6a919f1daea9ed86ffbe8218cf91803c2, 64), acting_for: None, agent_kind: None } should have committed, and got Replayed { position: 2 }
scenario=a_follow_on_acts_as_its_cause_stored seed=6 commit=3a8cf9f66 assertion=Remind by Principal { kind: Person, id: OpaqueId(2f46e3aa343dcadd0f80bd7f77006dd4762060be2d94a886eac180327be570f4, 64), acting_for: None, agent_kind: None } should have committed, and got Replayed { position: 1 }

The seed 0 line above names 0eede2fa704d, which no ref holds, so it can't count (the review of 33b57b6fd, point 3). The same red, as `dst` printed it at 79b0da5dc, the exit on main (run/logs/sc2-q2/moved-at-79b0da5dc-and-fd0748d24.log):

scenario=a_follow_on_acts_as_its_cause_stored seed=0 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=Edit by Principal { kind: Person, id: OpaqueId(1494238ffca34787b837fbf4ba8402b6a919f1daea9ed86ffbe8218cf91803c2, 64), acting_for: None, agent_kind: None } should have committed, and got Replayed { position: 2 }

## Red another way with a stopped node's exit (sim-core-2, the lead's Q2, 11 November)

Since be84d450e, which lands with this section, a node whose runtime stops ends that life, as a real node's `std::process::exit(1)` does on `Event::Stopped`. A run then takes one more crash step after each stop, so every later draw of its seed moves, and which seeds fail, and how, moves with it. The lead read the change by failure kind, not seed by seed (about 6:08 pm, 11 November). These scenarios are frozen under decision 189, so this is a record, not a fix: no scenario, assertion or bound here changed.

What ran: each scenario of this folder that pre-push found red here and not on main at the tip (run/logs/sc2-q2/prepush-at-79b0da5dc.log), by `temper-v2 dst` at seeds 0 to 2 and at each seed its folder's RED.md names. A scenario that only went green was not run. It ran on ws-10, at 79b0da5dc (the exit on main, with this section's first cut) and at its base, main fd0748d24 (run/logs/sc2-q2/moved-at-79b0da5dc-and-fd0748d24.log). Each pair at seeds 0 to 2 whose words changed, with numbers set aside, is below:

- `a_credential_is_read_one_way` seed 0, red another way. Now: "bind_issuer on t426371e4cac07f99924b22cdc9e9858d-platform was never answered". At the base: "yan erased again, having written nothing should have verified, and got Unavailable". Traced by sim-core-2's diagnostic prints (scratch commits 4e70a6f26, 86c9450bf and 30a318322, never pushed; run/logs/sc2-bind-issuer/): the world sends bind_issuer `ATTEMPTS` (4) times, and each is lost. Attempt 0 (node 3, 243860 ms) goes with node 3's exit when its lease expires at 245860 ms; attempt 1 (node 3, 270215 ms) with Crash(3) at 282701 ms; attempt 2 (node 3, 295701 ms) with NetBreak(3, 1) at 296701 ms; attempt 3 (node 2, 320892 ms), just resumed, is taken by node 2 as a stale holder at epoch 5, after node 1 held epoch 6, and is not answered. The frozen world then gives up, so this is no production bug.
- `a_credential_is_read_one_way` seed 1, newly red: "dee, while a log moved on, got Unavailable". Traced (run/unit-notes/suite-reads-triage.md): verifications were answered Unavailable while nodes died under faults, which the scenario's own doc allows. An honest effect, not a finding. At the base the same scenario hears Unavailable where an erase should have verified, at seed 0.
- `a_credential_is_read_one_way` seed 2, green now. At the base: "claim_pair on cluster-platform was never answered".
- `policy_sees_the_kind` seed 0, red another way. Now: "Approve by Principal { kind: Person, id: OpaqueId(1ebdcecb9035646808374525af07dd8e2d8126c0518f8bde8062ca3074e3962b, 64), acting_for: None, agent_kind: None } should have committed, and got Replayed { position: 2 }". At the base: "Edit by Principal { kind: AgentForPerson, id: OpaqueId(e5c27d24558976d5ca1f6e07c0bccca28b99279010e286bdbc48abedd7853bea, 64), acting_for: Some(OpaqueId(94cf95aad9a90b4d9988679208464cc4b568d9594f415812fb1c9bf58acd7e10, 64)), agent_kind: None } should have committed, and got Replayed { position: 1 }".
- `the_door_holds_under_faults` seed 0, newly red: "someone to erase should have verified, and got Unavailable". Traced (run/unit-notes/suite-reads-triage.md): verifications were answered Unavailable while nodes died under faults, which the scenario's own doc allows. An honest effect, not a finding. At the base its seed 2 says the same of a revoke.
- `the_door_holds_under_faults` seed 1, newly red: "t261c6b3e229663c314935bf7c4b2343d-platform answered and no node holds it". Traced (run/unit-notes/suite-reads-triage.md): a node answered after its lease ran out, which SPEC allows, then stopped and exited, so no node held the actor. An honest effect, not a finding. `a_follow_on_acts_as_its_cause_stored` seed 18 says the same of nudged-note, at both.
- `the_door_holds_under_faults` seed 2, green now. At the base: "someone to revoke should have verified, and got Unavailable".
- `two_principals_forge_nothing` seed 0, newly red: "Edit by Principal { kind: Person, id: OpaqueId(012b9b08a85712498851590fe86615d194c8773959bbed5f28e71b3cdbe3b201, 64), acting_for: None, agent_kind: None } should have committed, and got Replayed { position: 3 }". The caller's repeat under its key heard the first receipt, as `a_follow_on_acts_as_its_cause_stored` seeds 0 and 6 do in the section above.
- `a_follow_on_acts_as_its_cause_stored` seeds 0 and 6 are named in the section above. Its seed 4 is not a seed this file names, so it did not run here. In A1's run against c64b9c025 (run/logs/a1-q2/fault-readers-cut-and-base-and-c09-plants-at-3a8cf9f66.log), seed 4 was red at both, but another way. With the exit: "bind_issuer on t426371e4cac07f99924b22cdc9e9858d-platform was never answered". At c64b9c025: "Write by Principal { kind: Person, id: OpaqueId(727619eb5753b8e58adde5f61ef5f24ede3dbc27e4995203e24a5e02c8841b8c, 64), acting_for: None, agent_kind: None } should have committed, and go" (the log cuts the line there). To trace, with `a_credential_is_read_one_way` seed 0's same words.

Each pair newly red at seeds 0 to 2, as `dst` printed it at 79b0da5dc:

scenario=a_credential_is_read_one_way seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=dee, while a log moved on, got Unavailable
scenario=the_door_holds_under_faults seed=0 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=someone to erase should have verified, and got Unavailable
scenario=the_door_holds_under_faults seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=t261c6b3e229663c314935bf7c4b2343d-platform answered and no node holds it
scenario=two_principals_forge_nothing seed=0 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=Edit by Principal { kind: Person, id: OpaqueId(012b9b08a85712498851590fe86615d194c8773959bbed5f28e71b3cdbe3b201, 64), acting_for: None, agent_kind: None } should have committed, and got Replayed { position: 3 }

## Frozen reds of owners out, step 3b and C1 (decision 191 (l), (p) B1, C1 and D; owners-kernel, about 10:47 pm, 11 Nov)

Run by `temper-v2 dst all --seeds 1` on ws-8 at work/kernel-owners-door d3a6351e5 and at main's code 41ae3bb30 (main 6f1cf1040 with only checks/44-vault-runs and docs/first-run/vault.qnt taken from the joint branch). Under decision 191 (p) D they are recorded as frozen reds and their files are not edited. Owner: none to fix (frozen); D deletes them once the suite covers S-POLICY-09, S-LOG-11 and S-EVOLVE-01.

Red at the tip and green at main's code, in the tip's words, cut at 200 characters:

- `a_binding_keeps_what_it_was_bound_with` seeds 0,1: "delete_app on t426371e4cac07f99924b22cdc9e9858d-platform should have committed, and got Refused { reason: BadInput { why: "this move takes other inputs" }, read: [PlatformPosition { log: "t426371e4cac". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
- `only_a_managing_binding_lets_an_agent_touch_an_app` seeds 0,1: "delete-app by an agent for its owner, under the mark, was refused". Why: a rename, a delete or a vault key's write asked straight of the tenant's platform log, which since C1 takes them only from the platform, carrying the position of the app's control actor that decided them (decision 191 (p) C1, S-LOG-11).
