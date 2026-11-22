# Red lines for the hooks scenarios (S-DOOR-05)

At the red no door takes `POST /tenants/<t>/apps/<a>/hooks/<path>`, so every delivery to the waits app's routes is
answered 404 `undeclared_route` and each scenario stops at its first delivery. Each line is what the `temper-scenarios`
binary printed for `--run <scenario> --seed <n>` at 56c320e0ea (the red, d7a569ef29, with waits.verdict refreshed for
its four routes), run as `temper-v2 dst` runs it (`env -i`, an empty directory), on box 63rftxtvwduk6olciy17q
(16 CPUs), 22 November 2026. The scenarios and every suite file they share are, from that commit on, as they stand at
green: the red was re-made after the first one (651cb36613), since the green had changed them.

scenario=a_delivery_moves_once_per_event seed=0 commit=56c320e0ea70bcf1ba9003c2fc15da8a53b5eed4 assertion=transition 14539: the first delivery to opened was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/opened"}, not 200 Some("recorded")
scenario=a_delivery_moves_once_per_event seed=1 commit=56c320e0ea70bcf1ba9003c2fc15da8a53b5eed4 assertion=transition 9566: the first delivery to opened was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/opened"}, not 200 Some("recorded")
scenario=a_delivery_no_move_takes_is_ignored seed=0 commit=56c320e0ea70bcf1ba9003c2fc15da8a53b5eed4 assertion=transition 14539: a delivery to opened of an event no move takes was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/opened"}, not 200 Some("ignored")
scenario=a_delivery_no_move_takes_is_ignored seed=1 commit=56c320e0ea70bcf1ba9003c2fc15da8a53b5eed4 assertion=transition 9566: a delivery to opened of an event no move takes was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/opened"}, not 200 Some("ignored")
scenario=an_unverified_delivery_moves_nothing seed=0 commit=56c320e0ea70bcf1ba9003c2fc15da8a53b5eed4 assertion=transition 14667: a delivery to poked with the wrong token was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/poked"}, not 401 Some("not_verified")
scenario=an_unverified_delivery_moves_nothing seed=1 commit=56c320e0ea70bcf1ba9003c2fc15da8a53b5eed4 assertion=transition 9691: a delivery to poked with the wrong token was answered 404 {"code":"undeclared_route","names":"POST /tenants/eaca29d548843eae4646f3be4859ff31/apps/fa17baaed1e118a5fd67fec683635861/hooks/poked"}, not 401 Some("not_verified")

At the green, 323519f580, all 600 runs (the three scenarios on seeds 0-199) pass on the same box.
