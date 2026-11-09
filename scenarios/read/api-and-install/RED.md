# Red

The API and the install gate (S-READ-03, S-VERIFY-01), at a commit whose API holds no IR and reads no option, no pin and no If-Match, runs no check of a proposal, asks nothing of a move and redirects no name.

scenario=what_is_outside_the_subset_is_refused_by_name seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a list with ?$search=x should have been refused as unknown_query_option naming $search, and got 404 {"code":"undeclared_route"}

scenario=an_app_is_described_from_what_it_serves seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=$metadata before any deploy should have been refused as no_bundle, and got 404 {"code":"undeclared_route"}

scenario=a_request_says_what_it_was_built_for seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a move whose status comes as its JSON form should have gone through, and got 404 {"code":"undeclared_route"}

scenario=a_proposal_may_only_check seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a check of what the gate admits should have gone through, and got 404 {"code":"undeclared_route"}

scenario=a_read_takes_what_the_subset_lets_it seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a parcel to read should have gone through, and got 400 {"code":"bad_input","why":"InputRefusal { key: \"kind\", reason: WrongType }","refused_by":{"kind":"input","action":"make","key":"kind","problem":"wrong_type"},"would_pass":{"kind":"input_its_schema_takes"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the input of make at kind: its value is not of the key's type; input its schema takes would pass. No decision would change this."}

scenario=authorize_answers_each_move_and_writes_nothing seed=1 commit=2815d973ef73b23f3da972d3c59d239ba0d67b0d assertion=a parcel to ask about should have gone through, and got 400 {"code":"bad_input","why":"InputRefusal { key: \"kind\", reason: WrongType }","refused_by":{"kind":"input","action":"make","key":"kind","problem":"wrong_type"},"would_pass":{"kind":"input_its_schema_takes"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by the input of make at kind: its value is not of the key's type; input its schema takes would pass. No decision would change this."}

scenario=a_range_of_commits_is_an_owners_alone seed=1 commit=01a3e16830b644c8edabe750b2ad74606aee4ea3 assertion=a stranger's read of a range of commits should have been refused as not_allowed, and got 404 {"code":"undeclared_route","names":"GET /apps/6f975a03c365100fee98037f396bc42/tdata/Parcel('c')/$commits"}

A first version's evolution check (S-VERIFY-01, S-EVOLVE-02), at a commit whose gate names that step as not run for every bundle, with no line saying what it compared.

scenario=a_first_version_is_compared_with_nothing_stored seed=1 commit=9002c77b991f569f081bcb00f91e3a2cf0a2f985 assertion=a first version, with nothing stored, should have its evolution check run, and the gate says it did not run: ["the evolution check against stored records", "the vacuity and seed checks"]
