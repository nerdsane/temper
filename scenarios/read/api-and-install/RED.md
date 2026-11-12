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

On the one client with faults drawn in every wait (`work/dstp-B3-api-and-install` @ 36745d7df, on
`work/real-client-pf` @ aeb90268e: the world's own `ask_now` and `Shell::raw`, the replies DST-FINDINGS 157 found
matched by a request's bytes alone, removed; the API's turns, the first start and `copies_of_log`'s read of a log ask
through the node's door by crates/temper-scenarios/src/client.rs), seeds 0-19 once (run ai-36745d7df, ws-4, 06:14-06:18
UTC, 11 Nov): 228 of 240 red, every one a request of the script's own setup or body under the seed's faults (row B3-9
of run/unit-notes/dst-pathologies.md): a request answered 503 "unavailable" (202, 4 of them "failed":"store") or
"unknown" (1, a_first_move_on_anothers_app_records_the_mover seed 3) where a tenant, a binding, an app, a deploy, a
proposal, a parcel, a list, a read that selects, `$metadata`, a readable name's redirect, a move, a check, an authorize,
a grant or a refusal was asked, the cluster's first start unanswered (24), or authorize's answer "unknown" (seed 7). a_first_move's seeds 3 and
10 were asked by that script's own asker, which draws no fault (row B3-5). The world runs three nodes under `Options::default()`'s faults, which every wait
now meets. Stream F traced a red of this kind (typed-status's seed 5, F-10): a full disk, then a partition from the
bucket that nothing could answer through; not production's. At 40d89e771, where what `under_faults` leaves is asked
out of the workload's reach (run ai-40d89e771, ws-4, 06:42-06:45 UTC), the same 228 seeds fail with the same traces. At 8a8411e40,
where `copies_of_log` reads the nodes' copies as at main again (its read through the client, for DST-FINDINGS 163, is
held for Sesh on `work/dstp-B3-finding-163`), seeds 0-19 once (run ai-8a8411e40, ws-9, 09:06-09:17 UTC) give the same 228
lines, which name it, since the world changed after 36745d7df: each_log_names_its_head_on_a_receipt's seeds 9 and 10, the only two that reach its check of the logs' copies, pass,
so finding 163's "no copy of {actor}'s log holds the heads" shows at none of these seeds. a_first_move's seeds 3 and 10
were asked by that script's own asker, which draws no fault of its own (row B3-5); the faults they met are the seed's,
drawn while the world's other asks waited. No assertion changed. At the base, main 8c72881f6, with the world's own client, seeds 0-19 once (main-8c72881f6, ws-4): none red.
With a planted door that answers an actor with files as one with none (scratch, never committed), seeds 0-2: here all
36 fail "a tenant should have gone through, and got 401 {"code":"unknown_issuer"}"; at the base the plant passes, the
world's asks having gone past the door.

scenario=what_is_outside_the_subset_is_refused_by_name seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a list with ?$select=nope should have been refused as unknown_property naming nope, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a list with ?$select=nope should have been refused as unknown_property naming nope, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=what_is_outside_the_subset_is_refused_by_name seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a list with ?$orderby=weight%20desc should have been refused as undeclared_index naming weight, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a list with ?$filter=nope%20eq%20'x' should have been refused as unknown_property naming nope, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=9 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a list with ?$filter=label%20eq%207 should have been refused as bad_query_value naming $filter, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a list with ?$select=nope should have been refused as unknown_property naming nope, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=what_is_outside_the_subset_is_refused_by_name seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=ann made the app and her ownership was taken, and her deploy answered 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=cara's deploy, an owner by grant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=cara's own app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=/grants/take of subject-ann's ownership should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=/grants of subject-cara's ownership should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=9 commit=8a8411e408e6b50e9d810546467509745190628d assertion=cara's deploy, an owner by grant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=cara's deploy, an owner by grant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=17 commit=8a8411e408e6b50e9d810546467509745190628d assertion=cara's deploy, an owner by grant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=cara's own app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=$metadata should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=an_app_is_described_from_what_it_serves seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=$metadata should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=$metadata below tdata should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=9 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a readable name should redirect to its id: 503 {"code":"unavailable"} [("content-type", "application/json")]
scenario=an_app_is_described_from_what_it_serves seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=$metadata should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=an_app_is_described_from_what_it_serves seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=17 commit=8a8411e408e6b50e9d810546467509745190628d assertion=$metadata should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_app_is_described_from_what_it_serves seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=$metadata before any deploy should have been refused as no_bundle, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a move whose status comes as its JSON form should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a move whose status comes as its JSON form should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_request_says_what_it_was_built_for seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a move whose status comes as its JSON form should have gone through, and got 503 {"code":"unavailable","failed":"store","words":"the store could not answer"}
scenario=a_request_says_what_it_was_built_for seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a first move should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=9 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a first move should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a move whose status comes as its JSON form should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_request_says_what_it_was_built_for seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=17 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a first move should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a read of the proposal under way should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a proposal should reach the gate: 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a stranger's check should have been refused as not_allowed, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_proposal_may_only_check seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a check of what the gate refuses, which is an answer should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a move with nothing deployed should have been refused as no_bundle, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=9 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the proposal's end, past its caller's wait should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a stranger's check should have been refused as not_allowed, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_proposal_may_only_check seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=17 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a check of what the gate refuses, which is an answer should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a check of what the gate admits should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a proposal of a refused count is refused by admission, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_refusal_says_what_to_do_instead seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a check of no spec should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a proposal of a refused count is refused by admission, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_refusal_says_what_to_do_instead seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=17 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a check of no spec should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a check of what the gate refuses, which is an answer should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel with a log should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel with a log should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_range_of_commits_is_an_owners_alone seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel with a log should have gone through, and got 503 {"code":"unavailable","failed":"store","words":"the store could not answer"}
scenario=a_range_of_commits_is_an_owners_alone seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=another tenant's read of it should have been refused as no_such, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel with a log should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_range_of_commits_is_an_owners_alone seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel to read should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel to read should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_read_takes_what_the_subset_lets_it seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel to read should have gone through, and got 503 {"code":"unavailable","failed":"store","words":"the store could not answer"}
scenario=a_read_takes_what_the_subset_lets_it seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a read that selects should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel to read should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_read_takes_what_the_subset_lets_it seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=17 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a read of what no move made should have been refused as no_such_record, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=an app should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=an app should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=each_log_names_its_head_on_a_receipt seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=an app should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a read of a proposal should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=an app should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the same app again should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=each_log_names_its_head_on_a_receipt seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a stranger's grant should have been refused as not_an_owner, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=an app should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=17 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the same app again should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the same app again should have gone through, and got 503 {"code":"unavailable"}
scenario=each_log_names_its_head_on_a_receipt seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the same app again should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel to ask about should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel to ask about should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=authorize_answers_each_move_and_writes_nothing seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel to ask about should have gone through, and got 503 {"code":"unavailable","failed":"store","words":"the store could not answer"}
scenario=authorize_answers_each_move_and_writes_nothing seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=move 1 should say allowed false, and said Object([("set", Text("Parcel")), ("id", Text("here")), ("action", Text("make")), ("unknown", Bool(true))])
scenario=authorize_answers_each_move_and_writes_nothing seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=9 commit=8a8411e408e6b50e9d810546467509745190628d assertion=another person's ask should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a parcel to ask about should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=authorize_answers_each_move_and_writes_nothing seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a new version over a stored record should have been refused as new_version_not_checked_yet, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a check of a first version should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_first_version_is_compared_with_nothing_stored seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a move under the first version, which stores a record should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=9 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a move under the first version, which stores a record should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_first_version_is_compared_with_nothing_stored seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=17 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a move under the first version, which stores a record should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_version_is_compared_with_nothing_stored seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a move with nothing deployed should have been refused as no_bundle, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=0 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a tenant should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=1 commit=8a8411e408e6b50e9d810546467509745190628d assertion=ann's app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=2 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=3 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the move that made c2 should have gone through, and got 503 {"code":"unknown"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=4 commit=8a8411e408e6b50e9d810546467509745190628d assertion=ann's app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=5 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_first_move_on_anothers_app_records_the_mover seed=6 commit=8a8411e408e6b50e9d810546467509745190628d assertion=ann's app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=7 commit=8a8411e408e6b50e9d810546467509745190628d assertion=ann's grant of ownership to cara, by her subject should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=8 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=10 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the move that made a1 should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=11 commit=8a8411e408e6b50e9d810546467509745190628d assertion=ann's app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=12 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=13 commit=8a8411e408e6b50e9d810546467509745190628d assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=14 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the cluster's first start got no answer
scenario=a_first_move_on_anothers_app_records_the_mover seed=15 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=16 commit=8a8411e408e6b50e9d810546467509745190628d assertion=ann's app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=17 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=18 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}
scenario=a_first_move_on_anothers_app_records_the_mover seed=19 commit=8a8411e408e6b50e9d810546467509745190628d assertion=the owner's deploy should have gone through, and got 503 {"code":"unavailable"}

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the gate's seeds on `work/dstp-c-waits` 3363c84c8, these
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

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the gate's seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the gate, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_first_move_on_anothers_app_records_the_mover` seeds 2,10,17: "the move that made e1 should have gone through, and got 503". Cause: one ask under faults, none again under its key (B: the one client).
- `a_first_version_is_compared_with_nothing_stored` seeds 1,6: "a move under the first version, which stores a record should". Cause: one ask under faults, none again under its key (B: the one client).
- `a_proposal_may_only_check` seeds 10,17: "a read of the proposal under way should have gone through, a". Cause: one ask under faults, none again under its key (B: the one client).
- `a_range_of_commits_is_an_owners_alone` seeds 2,11: "the owner's deploy should have gone through, and got 503 {"c". Cause: one ask under faults, none again under its key (B: the one client).
- `a_read_takes_what_the_subset_lets_it` seeds 3,6: "the owner's deploy should have gone through, and got 503 {"c". Cause: one ask under faults, none again under its key (B: the one client).
- `a_refusal_says_what_to_do_instead` seeds 11,17: "a tenant should have gone through, and got 503 {"code":"unav". Cause: one ask under faults, none again under its key (B: the one client).
- `an_app_is_described_from_what_it_serves` seeds 1,10: "a readable name should redirect to its id: 503 {"code":"unav". Cause: one ask under faults, none again under its key (B: the one client).
- `an_owner_by_grant_deploys_and_one_taken_does_not` seeds 11: "a tenant should have gone through, and got 503 {"code":"unav". Cause: one ask under faults, none again under its key (B: the one client).
- `authorize_answers_each_move_and_writes_nothing` seeds 2,3,11: "the owner's deploy should have gone through, and got 503 {"c". Cause: one ask under faults, none again under its key (B: the one client).
- `each_log_names_its_head_on_a_receipt` seeds 3,7: "an app should have gone through, and got 503 {"code":"unavai". Cause: one ask under faults, none again under its key (B: the one client).
- `what_is_outside_the_subset_is_refused_by_name` seeds 1,3,11: "a first move on a depot should have gone through, and got 50". Cause: one ask under faults, none again under its key (B: the one client).

## Red another way with a stopped node's exit (sim-core-2, the lead's Q2, 11 November)

Since be84d450e, which lands with this section, a node whose runtime stops ends that life, as a real node's `std::process::exit(1)` does on `Event::Stopped`. A run then takes one more crash step after each stop, so every later draw of its seed moves, and which seeds fail, and how, moves with it. The lead read the change by failure kind, not seed by seed (about 6:08 pm, 11 November). These scenarios are frozen under decision 189, so this is a record, not a fix: no scenario, assertion or bound here changed.

What ran: each scenario of this folder that pre-push found red here and not on main at the tip (run/logs/sc2-q2/prepush-at-79b0da5dc.log), by `temper-v2 dst` at seeds 0 to 2 and at each seed its folder's RED.md names. A scenario that only went green was not run. It ran on ws-10, at 79b0da5dc (the exit on main, with this section's first cut) and at its base, main fd0748d24 (run/logs/sc2-q2/moved-at-79b0da5dc-and-fd0748d24.log). Each pair at seeds 0 to 2 whose words changed, with numbers set aside, is below:

- `a_first_move_on_anothers_app_records_the_mover` seed 0, red another way. Now: "ann's grant of ownership to cara, by her subject should have gone through, and got 503 {"code":"unavailable"}". At the base: "the move that made c2 should have gone through, and got 503 {"code":"unavailable"}".
- `a_first_move_on_anothers_app_records_the_mover` seed 1, red another way. Now: "the owner's deploy should have gone through, and got 503 {"code":"unavailable"}". At the base: "eve made e1 on another's app, and that move's commit names b648d7b93dc4decf78a8cc22caf3a085beb10be155b0739daf1b511d59e2bac0, of whom the tenant's log holds 0 identity records, not one".
- `a_first_move_on_anothers_app_records_the_mover` seed 2, red another way. Now: "cara made c1 on another's app, and that move's commit names dba5416efa3c07e5490b9d3df04ba939050fdcf5ebf734681e47c94fd625b330, of whom the tenant's log holds 0 identity records, not one". At the base: "the move that made c1 should have gone through, and got 503 {"code":"unavailable"}".
- `a_first_version_is_compared_with_nothing_stored` seed 0, red another way. Now: "a new version over a stored record should have been refused as new_version_not_checked_yet, and got 503 {"code":"unavailable"}". At the base: "the owner's deploy should have gone through, and got 503 {"code":"unavailable"}".
- `a_first_version_is_compared_with_nothing_stored` seed 1, red another way. Now: "a binding should have gone through, and got 503 {"code":"unavailable"}". At the base: "a check of a first version should have gone through, and got 503 {"code":"unavailable"}".
- `a_first_version_is_compared_with_nothing_stored` seed 2, newly red: "the app should have gone through, and got 503 {"code":"unavailable"}".
- `an_app_is_described_from_what_it_serves` seed 0, red another way. Now: "an ask about nothing should have gone through, and got 503 {"code":"unavailable"}". At the base: "$metadata should have gone through, and got 503 {"code":"unavailable"}".
- `an_app_is_described_from_what_it_serves` seed 1, red another way. Now: "a binding should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's deploy should have gone through, and got 503 {"code":"unavailable"}".
- `an_app_is_described_from_what_it_serves` seed 2, red another way. Now: "the app should have gone through, and got 503 {"code":"unavailable"}". At the base: "the owner's deploy should have gone through, and got 503 {"code":"unavailable"}".
- `an_owner_by_grant_deploys_and_one_taken_does_not` seed 0, red another way. Now: "ann made the app and her ownership was taken, and her deploy answered 503 {"code":"unavailable"}". At the base: "/grants/take of subject-ann's ownership should have gone through, and got 503 {"code":"unavailable"}".
- `an_owner_by_grant_deploys_and_one_taken_does_not` seed 1, red another way. Now: "a binding should have gone through, and got 503 {"code":"unavailable"}". At the base: "/grants of subject-cara's ownership should have gone through, and got 503 {"code":"unavailable"}".
- `an_owner_by_grant_deploys_and_one_taken_does_not` seed 2, newly red: "the app should have gone through, and got 503 {"code":"unavailable"}".
- `a_proposal_may_only_check` seed 0, red another way. Now: "a proposal should reach the gate: 503 {"code":"unavailable"}". At the base: "a move with nothing deployed should have been refused as no_bundle, and got 503 {"code":"unavailable"}".
- `a_proposal_may_only_check` seed 1, newly red: "a binding should have gone through, and got 503 {"code":"unavailable"}".
- `a_proposal_may_only_check` seed 2, red another way. Now: "the app should have gone through, and got 503 {"code":"unavailable"}". At the base: "a stranger's check should have been refused as not_allowed, and got 503 {"code":"unavailable"}".
- `a_range_of_commits_is_an_owners_alone` seed 0, red another way. Now: "another tenant's read of it should have been refused as no_such, and got 503 {"code":"unavailable"}". At the base: "a stranger's read of a range of commits should have been refused as not_allowed, and got 503 {"code":"unavailable"}".
- `a_range_of_commits_is_an_owners_alone` seed 1, newly red: "a binding should have gone through, and got 503 {"code":"unavailable"}".
- `a_range_of_commits_is_an_owners_alone` seed 2, red another way. Now: "the app should have gone through, and got 503 {"code":"unavailable"}". At the base: "a stranger's read of a range of commits should have been refused as not_allowed, and got 503 {"code":"unavailable"}".
- `a_read_takes_what_the_subset_lets_it` seed 1, newly red: "a binding should have gone through, and got 503 {"code":"unavailable"}".
- `a_read_takes_what_the_subset_lets_it` seed 2, red another way. Now: "the app should have gone through, and got 503 {"code":"unavailable"}". At the base: "a read of it should have gone through, and got 503 {"code":"unavailable"}".
- `a_refusal_says_what_to_do_instead` seed 1, newly red: "a binding should have gone through, and got 503 {"code":"unavailable"}".
- `a_refusal_says_what_to_do_instead` seed 2, red another way. Now: "the app should have gone through, and got 503 {"code":"unavailable"}". At the base: "a proposal of a refused count is refused by admission, and got 503 {"code":"unavailable"}".
- `a_request_says_what_it_was_built_for` seed 0, red another way. Now: "a first move should have gone through, and got 503 {"code":"unknown"}". At the base: "a first move should have gone through, and got 503 {"code":"unavailable"}".
- `a_request_says_what_it_was_built_for` seed 1, newly red: "a binding should have gone through, and got 503 {"code":"unavailable"}".
- `a_request_says_what_it_was_built_for` seed 2, red another way. Now: "the app should have gone through, and got 503 {"code":"unavailable"}". At the base: "a move whose status is none of its kinds should have been refused as bad_input, and got 503 {"code":"unavailable"}".
- `authorize_answers_each_move_and_writes_nothing` seed 1, newly red: "a binding should have gone through, and got 503 {"code":"unavailable"}".
- `authorize_answers_each_move_and_writes_nothing` seed 2, red another way. Now: "the app should have gone through, and got 503 {"code":"unavailable"}". At the base: "an ask about six moves should have gone through, and got 503 {"code":"unavailable"}".
- `what_is_outside_the_subset_is_refused_by_name` seed 0, green now. At the base: "a list with ?$select=label,nope should have been refused as unknown_property naming nope, and got 503 {"code":"unavailable"}".
- `what_is_outside_the_subset_is_refused_by_name` seed 1, newly red: "a binding should have gone through, and got 503 {"code":"unavailable"}".
- `what_is_outside_the_subset_is_refused_by_name` seed 2, red another way. Now: "the app should have gone through, and got 503 {"code":"unavailable"}". At the base: "a list with ?$filter=note%20eq%20'x' should have been refused as undeclared_index naming note, and got 503 {"code":"unavailable"}".
- Beyond seeds 0 to 2, at the seeds this file names, 130 more pairs moved, in `a_first_move_on_anothers_app_records_the_mover`, `a_first_version_is_compared_with_nothing_stored`, `a_proposal_may_only_check`, `a_range_of_commits_is_an_owners_alone`, `a_read_takes_what_the_subset_lets_it`, `a_refusal_says_what_to_do_instead`, `a_request_says_what_it_was_built_for`, `an_app_is_described_from_what_it_serves`, `an_owner_by_grant_deploys_and_one_taken_does_not`, `authorize_answers_each_move_and_writes_nothing`, `what_is_outside_the_subset_is_refused_by_name`. Each is in the log, where it failed, with its whole words. Seeds 0 to 2 are the gate's, and the ones pre-push compared. Of those, these are to trace:
- `an_owner_by_grant_deploys_and_one_taken_does_not` seed 3, newly red: "/grants of subject-cara's ownership should have gone through, and got 422 {"code":"bad_grant"}". To trace: no failure at the base names it.
- `an_owner_by_grant_deploys_and_one_taken_does_not` seed 8, newly red: "/grants of subject-cara's ownership should have gone through, and got 422 {"code":"bad_grant"}". To trace: no failure at the base names it.

Each pair newly red at seeds 0 to 2, as `dst` printed it at 79b0da5dc:

scenario=a_first_version_is_compared_with_nothing_stored seed=2 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=an_owner_by_grant_deploys_and_one_taken_does_not seed=2 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=the app should have gone through, and got 503 {"code":"unavailable"}
scenario=a_proposal_may_only_check seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_range_of_commits_is_an_owners_alone seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_read_takes_what_the_subset_lets_it seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_refusal_says_what_to_do_instead seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=a_request_says_what_it_was_built_for seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=authorize_answers_each_move_and_writes_nothing seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=a binding should have gone through, and got 503 {"code":"unavailable"}
scenario=what_is_outside_the_subset_is_refused_by_name seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=a binding should have gone through, and got 503 {"code":"unavailable"}

## Frozen reds of owners out, step 3b and C1 (decision 191 (l), (p) B1, C1 and D; owners-kernel, about 10:21 pm, 11 Nov)

Run by `temper-v2 dst all --seeds 1` on ws-8 at work/kernel-owners-door 8adef4fcd and at main's code 41ae3bb30 (main 6f1cf1040 with only checks/44-vault-runs and docs/first-run/vault.qnt taken from the joint branch). Under decision 191 (p) D they are recorded as frozen reds and their files are not edited. Owner: none to fix (frozen); D deletes them once the suite covers S-POLICY-09, S-LOG-11 and S-EVOLVE-01.

Red at the tip and green at main's code, in the tip's words, cut at 200 characters:

- `a_first_move_on_anothers_app_records_the_mover` seeds 5,17: "ann's grant of ownership to cara, by her subject should have gone through, and got 403 {"code":"not_allowed"}". Why: an ownership grant, an owner the control actor names, or the last-owner rule: step 3b takes owners out of the kernel (decision 191 (l)), so no app gives an ownership grant (Grantable::Ownership stays only as dead vocabulary, the lead's (b)) and no owner is named or kept.
- `a_first_version_is_compared_with_nothing_stored` seeds 9,10,11,12: "a new version over a stored record should have been refused as new_version_not_checked_yet, and got 403 {"code":"not_allowed"}". Why: after the app's first deploy, who may propose is that version's policy (S-POLICY-09), which permits no one here, so the proposal is not_allowed before the pointer is read.
- `a_proposal_may_only_check` seeds 3,9,10: "a read of the proposal under way should have gone through, and got 403 {"code":"not_allowed"}". Why: reading a proposal is ReadProposals, which since step 3b the policy of the version the pointer names decides, and this bundle permits no one (S-POLICY-09).
- `an_app_is_described_from_what_it_serves` seeds 3: "a stranger read 1 lines of a sheet of 1". Why: the app's maker read the whole sheet as its owner did; since owners went only the approver reads the whole sheet (S-POLICY-08), so the maker reads what a stranger does.
- `an_owner_by_grant_deploys_and_one_taken_does_not` seeds 5,7,9,10,12,14: "/grants of subject-cara's ownership should have gone through, and got 403 {"code":"not_allowed"}". Why: an ownership grant, an owner the control actor names, or the last-owner rule: step 3b takes owners out of the kernel (decision 191 (l)), so no app gives an ownership grant (Grantable::Ownership stays only as dead vocabulary, the lead's (b)) and no owner is named or kept.
- `each_log_names_its_head_on_a_receipt` seeds 0,1,5,8,11,12,17: "a read of a proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: reading a proposal is ReadProposals, which since step 3b the policy of the version the pointer names decides, and this bundle permits no one (S-POLICY-09).

Red on main already and red another way at the tip, main's words then the tip's, each cut at 120 characters:

- `a_first_move_on_anothers_app_records_the_mover` seeds 0,8,10,11: main "ann's grant of ownership to cara, by her subject should have gone through, and got 503 {"code":"unavailable"}"; tip "ann's grant of ownership to cara, by her subject should have gone through, and got 403 {"code":"not_allowed"}". Why: an ownership grant, an owner the control actor names, or the last-owner rule: step 3b takes owners out of the kernel (decision 191 (l)), so no app gives an ownership grant (Grantable::Ownership stays only as dead vocabulary, the lead's (b)) and no owner is named or kept.
- `a_proposal_may_only_check` seeds 7,8,12: main "the proposal's end, past its caller's wait should have gone through, and got 503 {"code":"unavailable"}"; tip "a read of the proposal under way should have gone through, and got 403 {"code":"not_allowed"}". Why: reading a proposal is ReadProposals, which since step 3b the policy of the version the pointer names decides, and this bundle permits no one (S-POLICY-09).
- `an_app_is_described_from_what_it_serves` seeds 0,5,8,9,10,11: main "an ask about nothing should have gone through, and got 503 {"code":"unavailable"}"; tip "a stranger read 1 lines of a sheet of 1". Why: the app's maker read the whole sheet as its owner did; since owners went only the approver reads the whole sheet (S-POLICY-08), so the maker reads what a stranger does.
- `an_owner_by_grant_deploys_and_one_taken_does_not` seeds 0,3,8,11: main "ann made the app and her ownership was taken, and her deploy answered 503 {"code":"unavailable"}"; tip "/grants of subject-cara's ownership should have gone through, and got 403 {"code":"not_allowed"}". Why: an ownership grant, an owner the control actor names, or the last-owner rule: step 3b takes owners out of the kernel (decision 191 (l)), so no app gives an ownership grant (Grantable::Ownership stays only as dead vocabulary, the lead's (b)) and no owner is named or kept.
- `each_log_names_its_head_on_a_receipt` seeds 2,4: main "a stranger's grant should have been refused as not_an_owner, and got 503 {"code":"unavailable"}"; tip "a read of a proposal should have gone through, and got 403 {"code":"not_allowed"}". Why: reading a proposal is ReadProposals, which since step 3b the policy of the version the pointer names decides, and this bundle permits no one (S-POLICY-09).
