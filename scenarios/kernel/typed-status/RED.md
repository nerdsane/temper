# Red

Typed app status (S-CLUSTER-07), through the production API on real nodes. Each scenario ran at the commit below, where `GET /status` and `GET /status/<app>` are no route, and failed on its own assertion that the platform reads a status.

scenario=a_status_says_what_each_app_stands_as seed=0 commit=4811680943b0cc00da6052b637ede70d3a5e7915 assertion=/status was answered 404 {"code":"undeclared_route"}
scenario=a_failure_stays_typed_in_its_actor_or_app seed=0 commit=4811680943b0cc00da6052b637ede70d3a5e7915 assertion=/status was answered 404 {"code":"undeclared_route"}
scenario=a_wait_on_a_status_costs_nothing seed=0 commit=4811680943b0cc00da6052b637ede70d3a5e7915 assertion=/status/6f975a03c365100fee98037f396bc42 was answered 404 {"code":"undeclared_route"}
scenario=a_status_stays_typed_under_faults seed=0 commit=4811680943b0cc00da6052b637ede70d3a5e7915 assertion=/status was answered 404 {"code":"undeclared_route"}

Since dd4e2b5e the route that makes an app tells its control actor its first owner, a grant move on that actor's log (S-POLICY-09), and answers only once it has, so a new app's control actor is loaded and the app is ready (S-CLUSTER-03) until its idle time passes. `a_status_says_what_each_app_stands_as` and `a_wait_on_a_status_costs_nothing` read a new app as asleep, so both failed on main once that change reached them (`docs/DST-FINDINGS.md`, finding 89). Both now read a new app as ready, the first also that its maker is its one owner and that past its idle time it is asleep with no node holding it. At the commit below the route tells the control actor nothing, for that commit only, and each failed on its own assertion on seeds 0 and 1, through `ws-run`. A first red at a4d6746a was taken on a version that rustfmt lays out otherwise, and a second at 7bfb9f0a before main took scenarios out of the crate's `main.rs`, so it was taken again below, on main as it then stood.

scenario=a_status_says_what_each_app_stands_as seed=0 commit=7157fc2aae817b40fa63bc85cd15a9e1089512bd assertion=notes, just made, whose control actor took its first owner should read ready, and reads {"version":"a3af54709d1c17bd9df73ef20c7ffe9e1f745c01b08d673977ad7d665dffd0ca","app":"6f975a03c365100fee98037f396bc42","tenant":"eaca29d548843eae4646f3be4859ff31","readable_name":"notes","state":"asleep","failed_actors":[],"bundle":null,"next_due_ms":null,"nodes":[]}
scenario=a_status_says_what_each_app_stands_as seed=1 commit=7157fc2aae817b40fa63bc85cd15a9e1089512bd assertion=notes, just made, whose control actor took its first owner should read ready, and reads {"version":"a3af54709d1c17bd9df73ef20c7ffe9e1f745c01b08d673977ad7d665dffd0ca","app":"6f975a03c365100fee98037f396bc42","tenant":"eaca29d548843eae4646f3be4859ff31","readable_name":"notes","state":"asleep","failed_actors":[],"bundle":null,"next_due_ms":null,"nodes":[]}
scenario=a_wait_on_a_status_costs_nothing seed=0 commit=7157fc2aae817b40fa63bc85cd15a9e1089512bd assertion=a new app, whose control actor took its first owner, in the list a wait was answered with should read ready, and reads {"app":"80494265de4ab94076dd3046d8bed22","tenant":"eaca29d548843eae4646f3be4859ff31","readable_name":"fresh","state":"asleep","failed_actors":[],"bundle":null,"next_due_ms":null,"nodes":[]},
scenario=a_wait_on_a_status_costs_nothing seed=1 commit=7157fc2aae817b40fa63bc85cd15a9e1089512bd assertion=a new app, whose control actor took its first owner, in the list a wait was answered with should read ready, and reads {"app":"80494265de4ab94076dd3046d8bed22","tenant":"eaca29d548843eae4646f3be4859ff31","readable_name":"fresh","state":"asleep","failed_actors":[],"bundle":null,"next_due_ms":null,"nodes":[]},

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the gate's seeds on `work/dstp-c-waits` a6733a763, these
scenarios fail where main's own run does not. They stay in the gate, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_failure_stays_typed_in_its_actor_or_app` seeds 0,1,2: "6f575988fc751ff919085bfa62d6c733's log can't be read, and th". Cause: under faults in waits (F: reproduce and triage) (seeds 0); one ask under faults, none again under its key (B: the one client) (seeds 1,2).
- `a_status_says_what_each_app_stands_as` seeds 0,1: "node 2 should read {"node":2,"kernel_commit":"aaaaaaaaaaaaaa". Cause: a timer promise under faults in waits (F: reproduce and triage) (seeds 0); a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps) (seeds 1).
- `a_wait_on_a_status_costs_nothing` seeds 0,1,2: "nothing moved in a long wait, and a shell heard it may have". Cause: under faults in waits (F: reproduce and triage) (seeds 0,2); one ask under faults, none again under its key (B: the one client) (seeds 1).
