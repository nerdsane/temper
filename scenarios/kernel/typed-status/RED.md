# Red

Typed app status (S-CLUSTER-07), through the production API on real nodes. Each scenario ran at the commit below, where `GET /status` and `GET /status/<app>` are no route, and failed on its own assertion that the platform reads a status.

scenario=a_status_says_what_each_app_stands_as seed=0 commit=bf5e5d0ed607aa66bcebd2b2fe83b9139d54f959 assertion=/status was answered 404 {"code":"undeclared_route"}
scenario=a_failure_stays_typed_in_its_actor_or_app seed=0 commit=bf5e5d0ed607aa66bcebd2b2fe83b9139d54f959 assertion=/status was answered 404 {"code":"undeclared_route"}
scenario=a_wait_on_a_status_costs_nothing seed=0 commit=bf5e5d0ed607aa66bcebd2b2fe83b9139d54f959 assertion=/status/6f975a03c365100fee98037f396bc42 was answered 404 {"code":"undeclared_route"}
scenario=a_status_stays_typed_under_faults seed=0 commit=bf5e5d0ed607aa66bcebd2b2fe83b9139d54f959 assertion=/status was answered 404 {"code":"undeclared_route"}
