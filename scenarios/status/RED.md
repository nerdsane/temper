# Red before green: a restarted node loads each actor of its older life once

What `temper-v2 dst a_node_loads_each_actor_of_its_older_life_once --seed 0 --seeds 4` printed at eed338d37c, before
`temperd_execution::facts::standing` read the owner record, on the warm pool (warm-6, 16 CPUs), 30 November 2026. Seeds 0
to 3 all failed the same way: a counter this life had loaded and stored, then put out to make room, read as the older
life's again and was loaded again (a production node, 30 November: every Arni Ops request timed out from 03:35Z).

## The look at the older life loads an actor it already settled (S-EVOLVE-03)

scenario=a_node_loads_each_actor_of_its_older_life_once seed=0 commit=eed338d37cf5faaed5481f0154f78bf86984fe9a assertion=transition 21513: teaca29d548843eae4646f3be4859ff31-a1262ff49a05b7e13748be9fe5a79a7be-Counter-once-11 was claimed again at epoch 3, after its own life stored it at epoch 2 (the older life's was 1): the look loaded an actor it had already settled
scenario=a_node_loads_each_actor_of_its_older_life_once seed=1 commit=eed338d37cf5faaed5481f0154f78bf86984fe9a assertion=transition 16694: teaca29d548843eae4646f3be4859ff31-a1262ff49a05b7e13748be9fe5a79a7be-Counter-once-39 was claimed again at epoch 3, after its own life stored it at epoch 2 (the older life's was 1): the look loaded an actor it had already settled
scenario=a_node_loads_each_actor_of_its_older_life_once seed=2 commit=eed338d37cf5faaed5481f0154f78bf86984fe9a assertion=transition 20275: teaca29d548843eae4646f3be4859ff31-a1262ff49a05b7e13748be9fe5a79a7be-Counter-once-0 was claimed again at epoch 3, after its own life stored it at epoch 2 (the older life's was 1): the look loaded an actor it had already settled
scenario=a_node_loads_each_actor_of_its_older_life_once seed=3 commit=eed338d37cf5faaed5481f0154f78bf86984fe9a assertion=transition 20354: teaca29d548843eae4646f3be4859ff31-a1262ff49a05b7e13748be9fe5a79a7be-Counter-once-12 was claimed again at epoch 3, after its own life stored it at epoch 2 (the older life's was 1): the look loaded an actor it had already settled
