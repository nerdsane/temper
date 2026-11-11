# Red

The API and the install gate (S-READ-03, S-VERIFY-01), at a commit whose API holds no IR and reads no option, no pin and no If-Match, runs no check of a proposal, asks nothing of a move and redirects no name.

scenario=what_is_outside_the_subset_is_refused_by_name seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a list with ?$search=x should have been refused as unknown_query_option naming $search, and got 404 {"code":"undeclared_route"}

scenario=an_app_is_described_from_what_it_serves seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=$metadata before any deploy should have been refused as no_bundle, and got 404 {"code":"undeclared_route"}

scenario=a_request_says_what_it_was_built_for seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a move whose status comes as its JSON form should have gone through, and got 404 {"code":"undeclared_route"}

scenario=a_proposal_may_only_check seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a check of what the gate admits should have gone through, and got 404 {"code":"undeclared_route"}

scenario=a_read_takes_what_the_subset_lets_it seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a parcel to read should have gone through, and got 400 {"code":"bad_input","why":"InputRefusal { key: \"kind\", reason: WrongType }","refused_by":{"kind":"input","action":"make","key":"kind","problem":"wrong_type"},"would_pass":{"kind":"input_its_schema_takes"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the input of make at kind: its value is not of the key's type; input its schema takes would pass. No decision would change this."}

scenario=authorize_answers_each_move_and_writes_nothing seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a parcel to ask about should have gone through, and got 400 {"code":"bad_input","why":"InputRefusal { key: \"kind\", reason: WrongType }","refused_by":{"kind":"input","action":"make","key":"kind","problem":"wrong_type"},"would_pass":{"kind":"input_its_schema_takes"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the input of make at kind: its value is not of the key's type; input its schema takes would pass. No decision would change this."}

scenario=a_refusal_says_what_to_do_instead seed=1 commit=4c9ebf2d369f7b8251424d18ac63575b8831935b assertion=a check of a refused count should say what to do instead, "keep a count by message, or read it from an index", and got 200 {"bundle":"2548fdde46039e4caf5d1ede477ff2d59ca2307808167c1332b2e80d6dd8e961","admitted":false,"steps_not_run":["parse and type-check into canonical IR","a verdict for every rule","the evolution check against stored records","the modules the spec names, each proved and built from its own source","module review","the vacuity and seed checks"],"rules":[],"refused_at":"parse and type-check into canonical IR: Checks(LoaderRefusal { kind: Rule, within: Name(\"counted\"), problem: CountOutsideTheAggregateForms })"}

scenario=each_log_names_its_head_on_a_receipt seed=1 commit=3e69e273e6bb15ea8e6f1a238ea8865a44391ac2 assertion=a new tenant's answer should name the head of its log at its position, and got 200 {"tenant":"eaca29d548843eae4646f3be4859ff31","log":"teaca29d548843eae4646f3be4859ff31-platform"}

scenario=a_range_of_commits_is_an_owners_alone seed=1 commit=01a3e16830b644c8edabe750b2ad74606aee4ea3 assertion=a stranger's read of a range of commits should have been refused as not_allowed, and got 404 {"code":"undeclared_route","names":"GET /apps/6f975a03c365100fee98037f396bc42/tdata/Parcel('c')/$commits"}

A first version's evolution check (S-VERIFY-01, S-EVOLVE-02), at a commit whose gate names that step as not run for every bundle, with no line saying what it compared.

scenario=a_first_version_is_compared_with_nothing_stored seed=1 commit=9002c77b991f569f081bcb00f91e3a2cf0a2f985 assertion=a first version, with nothing stored, should have its evolution check run, and the gate says it did not run: ["the evolution check against stored records", "the vacuity and seed checks"]

`an_owner_by_grant_deploys_and_one_taken_does_not` came from `docs/used-as-a-user/user-team.md`: who may deploy was the app's installing owner on the platform log, so an owner by grant was refused and a maker whose ownership was taken still deployed.

scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=0 commit=808985454f30ccd088ab26b0512c813f8b96ad2e assertion=ann made the app and her ownership was taken, and her deploy answered 200 {"bundle":"ec33238976e6c7f0c6da10657aa8da3492519066401c7a0dc08ceb76a0696414","position":5,"nodes_confirmed":true,"chain_head":"15560a8add7b17d755d6872c05f7dbe262d55707ddf8cffd5c3ca92c014ad430"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=1 commit=808985454f30ccd088ab26b0512c813f8b96ad2e assertion=ann made the app and her ownership was taken, and her deploy answered 200 {"bundle":"ec33238976e6c7f0c6da10657aa8da3492519066401c7a0dc08ceb76a0696414","position":5,"nodes_confirmed":true,"chain_head":"62b0162e1ccef660f9dbb94853b2661571b85e1a69f0a0e88f822305de8486a6"}

`each_log_names_its_head_on_a_receipt` again, once it keeps its heads under a type alias (clippy type_complexity), with a platform log's and a control actor's answers naming an empty head for one commit.

scenario=each_log_names_its_head_on_a_receipt seed=0 commit=53fca71f71f39e01c9908f0254928b0e021e94fb assertion=a new tenant's answer should name the head of its log at its position, and got 200 {"tenant":"261c6b3e229663c314935bf7c4b2343d","log":"t261c6b3e229663c314935bf7c4b2343d-platform","position":1,"chain_head":""}
scenario=each_log_names_its_head_on_a_receipt seed=1 commit=53fca71f71f39e01c9908f0254928b0e021e94fb assertion=a new tenant's answer should name the head of its log at its position, and got 200 {"tenant":"eaca29d548843eae4646f3be4859ff31","log":"teaca29d548843eae4646f3be4859ff31-platform","position":1,"chain_head":""}

## A person who made no app moves on another's (decision 163, S-AUTH-01)

`a_first_move_on_anothers_app_records_the_mover`, at main b8020e13c with only the scenario added: Cara, who never made an app, makes a parcel on Ann's, and the commit her move's receipt names is under an id of which her tenant's log holds no identity record, since temper-api made one only after a person's first app.

scenario=a_first_move_on_anothers_app_records_the_mover seed=0 commit=3b09c5e09c7da1cdd4bfcbf870da72b5d28a0a66 assertion=cara made c1 on another's app, and that move's commit names 3131fd85c7ad049a994f8f700af44ec5a65df99b4d2cc550a040cf11b9822be7, of whom the tenant's log holds 0 identity records, not one
scenario=a_first_move_on_anothers_app_records_the_mover seed=1 commit=3b09c5e09c7da1cdd4bfcbf870da72b5d28a0a66 assertion=cara made c1 on another's app, and that move's commit names 9c0aac80d34a3c0704b375caa182fb064cf8e44d4705101db23cd77d68fa2635, of whom the tenant's log holds 0 identity records, not one
scenario=a_first_move_on_anothers_app_records_the_mover seed=2 commit=3b09c5e09c7da1cdd4bfcbf870da72b5d28a0a66 assertion=cara made c1 on another's app, and that move's commit names dba5416efa3c07e5490b9d3df04ba939050fdcf5ebf734681e47c94fd625b330, of whom the tenant's log holds 0 identity records, not one

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the gate's seeds on `work/dstp-c-waits` b86836918, these
scenarios fail where main's own run does not. They stay in the gate, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_proposal_may_only_check` seeds 0: "the proposal's end, past its caller's wait should have gone". Cause: one ask under faults, none again under its key (B: the one client).
- `a_read_takes_what_the_subset_lets_it` seeds 0: "a read of no set should have been refused as undeclared_set". Cause: one ask under faults, none again under its key (B: the one client).
- `a_request_says_what_it_was_built_for` seeds 0: "a repeat under the If-Match its first attempt made stale sho". Cause: one ask under faults, none again under its key (B: the one client).
- `an_app_is_described_from_what_it_serves` seeds 0: "the kernel's list of routes should have gone through, and go". Cause: one ask under faults, none again under its key (B: the one client).
- `an_owner_by_grant_deploys_and_one_taken_does_not` seeds 0: "/grants/take of subject-ann's ownership should have gone thr". Cause: one ask under faults, none again under its key (B: the one client).
- `each_log_names_its_head_on_a_receipt` seeds 0: "a read of a proposal should have gone through, and got 503 {". Cause: one ask under faults, none again under its key (B: the one client).
- `what_is_outside_the_subset_is_refused_by_name` seeds 0: "POST /apps/a331ad2abb6ef1f5e5db4e15dbeb5a34/tdata/Depot('p')". Cause: one ask under faults, none again under its key (B: the one client).
