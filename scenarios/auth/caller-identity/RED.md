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
