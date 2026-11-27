# Red before green: simulate anywhere (unit 4, S-READ-10)

What `temper-v2 dst a_forecast_is_what_the_moves_then_do --seeds 3 --twice` printed at 242c5d9e17, before
`POST /apps/{app}/simulations` existed, on the warm pool (temper-v2-warm-9, 16 CPUs), 26 November 2026. Seeds 0 to 2 all
failed the same way, twice: the first simulation of a caller's own moves was answered `undeclared_route`, not a forecast.

## A forecast is what the moves then do (S-READ-10)

scenario=a_forecast_is_what_the_moves_then_do seed=0 commit=242c5d9e175757dad77bf58ac30255c7500be436 assertion=transition 15615: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10
scenario=a_forecast_is_what_the_moves_then_do seed=1 commit=242c5d9e175757dad77bf58ac30255c7500be436 assertion=transition 9774: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10
scenario=a_forecast_is_what_the_moves_then_do seed=2 commit=242c5d9e175757dad77bf58ac30255c7500be436 assertion=transition 16089: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10

## Second red: the fields compared without their stamps, through more faults (S-READ-10)

What the same command printed at 928772aab1, which compares a forecast's fields without `created` and `updated` and
asks 16 times over 12 tries, still before the route existed (temper-v2-warm-13), 26 November 2026. Seeds 0 to 2 failed
as the first red did, twice.

scenario=a_forecast_is_what_the_moves_then_do seed=0 commit=928772aab18dadd2f3ced26d7bab385fe7755329 assertion=transition 15615: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10
scenario=a_forecast_is_what_the_moves_then_do seed=1 commit=928772aab18dadd2f3ced26d7bab385fe7755329 assertion=transition 9774: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10
scenario=a_forecast_is_what_the_moves_then_do seed=2 commit=928772aab18dadd2f3ced26d7bab385fe7755329 assertion=transition 16089: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10

## Third red: a liveness tail at the run's end (S-READ-10)

What the same command printed at fc123c2228, which ends the run with `Sim::quiet` once every forecast is held to the
real moves, still before the route existed (warm pool), 26 November 2026. Seeds 0 to 2 failed as before, twice.

scenario=a_forecast_is_what_the_moves_then_do seed=0 commit=fc123c222892a098777bcadef2efcd393d227885 assertion=transition 15615: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10
scenario=a_forecast_is_what_the_moves_then_do seed=1 commit=fc123c222892a098777bcadef2efcd393d227885 assertion=transition 9774: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10
scenario=a_forecast_is_what_the_moves_then_do seed=2 commit=fc123c222892a098777bcadef2efcd393d227885 assertion=transition 16089: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10

## Fourth red: an agent as its own person is refused (S-READ-10)

What the same command printed at 7c8a23499a, which adds a simulation by the person's agent of a move as that person,
which must be refused `not_your_move`, still before the route existed (warm pool), 26 November 2026. Seeds 0 to 2
failed as before, twice.

scenario=a_forecast_is_what_the_moves_then_do seed=0 commit=7c8a23499a0ffdd285c244c3343071df72cfd686 assertion=transition 15615: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10
scenario=a_forecast_is_what_the_moves_then_do seed=1 commit=7c8a23499a0ffdd285c244c3343071df72cfd686 assertion=transition 9774: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10
scenario=a_forecast_is_what_the_moves_then_do seed=2 commit=7c8a23499a0ffdd285c244c3343071df72cfd686 assertion=transition 16089: a simulation of Counter('sim-c-0')'s own moves by its caller was answered 404 {"code":"undeclared_route","names":"POST /apps/64d4b0eb7c3da6f4df2b4ee6c47e43cf/simulations"}, not a forecast: S-READ-10
