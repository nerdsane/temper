# Red lines for the hooks scenarios (S-DOOR-05)

At the red no door takes `POST /tenants/<t>/apps/<a>/hooks/<path>`, so every delivery to the waits app's routes is
answered 404 `undeclared_route` and each scenario stops at its first delivery. Each line is what `temper-v2 dst <scenario>
--seed 0 --seeds 2` printed at d6bb5cbf2f (the red, on main 5fa048ec4e) with scenarios/suite/apps/waits.verdict taken
from the green, 81ec2e098a, so the red reads its four routes as the green does, on box zj41s47x5bw46m5h0fej9
(16 CPUs), 24 November 2026. Earlier lines, at 56c320e0ea on 22 November, were made before the rebase onto
5fa048ec4e.

scenario=a_delivery_moves_once_per_event seed=0 commit=d6bb5cbf2f275e7758d8559802997d69d294bd04 assertion=transition 14560: the first delivery to opened was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/opened"}, not 200 Some("recorded")
scenario=a_delivery_moves_once_per_event seed=1 commit=d6bb5cbf2f275e7758d8559802997d69d294bd04 assertion=transition 9555: the first delivery to opened was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/opened"}, not 200 Some("recorded")
scenario=a_delivery_no_move_takes_is_ignored seed=0 commit=d6bb5cbf2f275e7758d8559802997d69d294bd04 assertion=transition 14560: a delivery to opened of an event no move takes was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/opened"}, not 200 Some("ignored")
scenario=a_delivery_no_move_takes_is_ignored seed=1 commit=d6bb5cbf2f275e7758d8559802997d69d294bd04 assertion=transition 9555: a delivery to opened of an event no move takes was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/opened"}, not 200 Some("ignored")
scenario=an_unverified_delivery_moves_nothing seed=0 commit=d6bb5cbf2f275e7758d8559802997d69d294bd04 assertion=transition 14677: a delivery to poked with the wrong token was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/poked"}, not 401 Some("not_verified")
scenario=an_unverified_delivery_moves_nothing seed=1 commit=d6bb5cbf2f275e7758d8559802997d69d294bd04 assertion=transition 9673: a delivery to poked with the wrong token was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/poked"}, not 401 Some("not_verified")

At the green, 81ec2e098a, all 600 runs (the three scenarios on seeds 0-199) pass on the same box.
