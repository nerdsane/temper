# Red before green: a wake lists and claims once, and is told once

What `temper-v2 dst <scenario> --seed 0 --seeds 4` printed at fb5d4ee100, the red commit of v2-host/wake-once (this
branch's scenarios before the door keeps one listing per life), on the warm pool (temper-v2-warm, 16 CPUs), 28 November
2026. Seeds 0 to 3 failed. At the head it passes on seeds 0 to 199, and S-CLUSTER-02/a-woken-actor-listed-again is
caught by it.

## A woken actor is listed again by each ask (S-CLUSTER-02)

scenario=a_wake_lists_and_claims_once seed=0 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 14373: a node told more listings of the desk than its door made: told {1: 5, 2: 1}, listed {1: 1, 2: 1}, by node [(1, 5)]
scenario=a_wake_lists_and_claims_once seed=1 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 9758: a node told more listings of the desk than its door made: told {1: 4, 2: 1, 3: 1}, listed {1: 1, 2: 1, 3: 1}, by node [(1, 4)]
scenario=a_wake_lists_and_claims_once seed=2 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 13373: a node told more listings of the desk than its door made: told {1: 5, 3: 1}, listed {1: 1, 3: 1}, by node [(1, 5)]
scenario=a_wake_lists_and_claims_once seed=3 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 13562: a node told more listings of the desk than its door made: told {1: 5, 2: 1}, listed {1: 2, 2: 1}, by node [(1, 5)]

## A wake waited on by asks at once is told under each of them (S-OBSERVE-04, S-CLUSTER-02, B-06)

`a_wake_is_told_once` (told_once.rs), run by the scenarios binary as `temper-v2 dst` runs it (`--run a_wake_is_told_once --seed <n>`,
in an empty directory with no environment) at eb155dfc0e, its red commit, on the warm pool (temper-v2-warm, 16 CPUs), 28
November 2026, before `Woken::told_within`. Seeds 0 to 7 failed the same way, 0 to 3 recorded here: told.rs told a wake
under every ask whose time held its claim.

scenario=a_wake_is_told_once seed=0 commit=eb155dfc0eb62003fd68baae9b74bead294c6e74 assertion=transition 14397: a wake's actor.restore on node 1 starting at Some(161614000000) ns was told 3 times, under the asks ["8dac52b8e1d89006", "91273e7d18f2b43f", "0a6bd9ac5310d310"]
scenario=a_wake_is_told_once seed=1 commit=eb155dfc0eb62003fd68baae9b74bead294c6e74 assertion=transition 9612: a wake's actor.restore on node 1 starting at Some(122844000000) ns was told 2 times, under the asks ["9fbf5033c3d19bc9", "a5bfc3928705b113"]
scenario=a_wake_is_told_once seed=2 commit=eb155dfc0eb62003fd68baae9b74bead294c6e74 assertion=transition 13358: a wake's actor.restore on node 1 starting at Some(186116000000) ns was told 2 times, under the asks ["56a4098d19d1c5d5", "99fa7b7b60bc50ce"]
scenario=a_wake_is_told_once seed=3 commit=eb155dfc0eb62003fd68baae9b74bead294c6e74 assertion=transition 13469: a wake's actor.restore on node 1 starting at Some(157260000000) ns was told 5 times, under the asks ["a7cc3c83020677eb", "e012f16e5e5de7ad", "dafb2467562656c8", "1ba060cd845d93ee", "7f37c743d8447182"]
