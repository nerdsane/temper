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

## Ring 6: deliveries under the seed's faults (task t-v2-hooks, Forum a Forum post)

The scenarios at 6b0b5474c8, merged with main 2f1bfb6b35 at 25859c541e, make every delivery and redelivery under the seed's faults, signed by the provider in the scenario, and judge again once the faults end. On box 6i26pvwahg9a1r297t1it, seeds 0-15 at 25859c541e: `a_delivery_moves_once_per_event` fails on all 16 because a caller's Idempotency-Key can collide with a hook's reserved key; `a_delivery_no_move_takes_is_ignored` fails on all 16 because the door's ignored answer is not JSON (its values were written unquoted). `an_unverified_delivery_moves_nothing` passes on all 16: its red is the S-DOOR-05 plant.

scenario=a_delivery_moves_once_per_event seed=0 commit=25859c541e62dbd99c3fe9df04eac2c0e042e14a assertion=transition 26452: a delivery of p3 to poked was answered 409 {"code":"key_conflict","refused_by":{"kind":"request"},"would_pass":{"kind":"another_key"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by what the request carried; another idempotency key would pass. No decision would change this."}, not 200 with one of ["recorded"]
scenario=a_delivery_moves_once_per_event seed=1 commit=25859c541e62dbd99c3fe9df04eac2c0e042e14a assertion=transition 17964: a delivery of p3 to poked was answered 409 {"code":"key_conflict","refused_by":{"kind":"request"},"would_pass":{"kind":"another_key"},"how_to_ask":{"kind":"no_decision_helps"},"words":"Refused by what the request carried; another idempotency key would pass. No decision would change this."}, not 200 with one of ["recorded"]
scenario=a_delivery_no_move_takes_is_ignored seed=0 commit=25859c541e62dbd99c3fe9df04eac2c0e042e14a assertion=transition 15528: a delivery to opened of an event no move takes, under the faults, was answered 200 {"outcome":ignored,"route":opened}, not 200 with one of ["ignored"]
scenario=a_delivery_no_move_takes_is_ignored seed=1 commit=25859c541e62dbd99c3fe9df04eac2c0e042e14a assertion=transition 9469: a delivery to opened of an event no move takes, under the faults, was answered 200 {"outcome":ignored,"route":opened}, not 200 with one of ["ignored"]

## Optional parts left out (task hook-optional, Forum a Forum post)

At the red, `heard_hook_checked` refuses a whole delivery `malformed_body` when any part a route maps to an input is absent, so `an_absent_optional_part_is_none` fails at the delivery that leaves out its optional `tag`. Each line is what `temper-v2 dst an_absent_optional_part_is_none --seed 0 --seeds 4` printed at 5303e4224e (main 25a7eeffed, with the noted waits' table in inv_policy) on a warm box, 26 November 2026.

scenario=an_absent_optional_part_is_none seed=0 commit=5303e4224e8fd54f7785db470ee3a78f1f8007aa assertion=transition 18255: a delivery leaving out its optional tag, under the faults, was answered 400 {"code":"malformed_body"}, not 200 recorded or replayed
scenario=an_absent_optional_part_is_none seed=1 commit=5303e4224e8fd54f7785db470ee3a78f1f8007aa assertion=transition 11541: a delivery leaving out its optional tag, delivered again once the faults ended, was answered 400 {"code":"malformed_body"}, not 200 recorded or replayed
scenario=an_absent_optional_part_is_none seed=2 commit=5303e4224e8fd54f7785db470ee3a78f1f8007aa assertion=transition 14464: a delivery leaving out its optional tag, delivered again once the faults ended, was answered 400 {"code":"malformed_body"}, not 200 recorded or replayed
scenario=an_absent_optional_part_is_none seed=3 commit=5303e4224e8fd54f7785db470ee3a78f1f8007aa assertion=transition 13194: a delivery leaving out its optional tag, under the faults, was answered 400 {"code":"malformed_body"}, not 200 recorded or replayed
