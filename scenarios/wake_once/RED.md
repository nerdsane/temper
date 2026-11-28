# Red before green: a refusal no record could escape pays nothing, and a wake lists and claims once

What `temper-v2 dst <scenario> --seed 0 --seeds 4` printed at fb5d4ee100, the red commit of v2-host/wake-once (this
branch's scenarios before the door asks its pre-wake refusal and keeps one listing per life), on the warm pool
(temper-v2-warm, 16 CPUs), 28 November 2026. Seeds 0 to 3 of each failed. At the head, each passes on seeds 0 to 199.

## A refusal lists, claims and wakes its actor first (S-CLUSTER-02, S-READ-02)

scenario=a_refusal_says_nothing_of_existence seed=0 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 14733: a refusal no record could escape listed its actor's files first: ["node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-0-here", "node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-0-gone", "node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-0-gone"]
scenario=a_refusal_says_nothing_of_existence seed=1 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 9892: a refusal no record could escape listed its actor's files first: ["node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-1-here", "node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-1-gone", "node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-1-gone"]
scenario=a_refusal_says_nothing_of_existence seed=2 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 13376: a refusal no record could escape listed its actor's files first: ["node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-2-here", "node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-2-gone", "node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-2-gone"]
scenario=a_refusal_says_nothing_of_existence seed=3 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 13466: a refusal no record could escape listed its actor's files first: ["node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-3-here", "node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-3-gone", "node 1 listed teaca29d548843eae4646f3be4859ff31-aede208a4adf2cf6fe88350b08f783444-Desk-wo-3-gone"]

## A woken actor is listed again by each ask (S-CLUSTER-02)

scenario=a_wake_lists_and_claims_once seed=0 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 14373: a node told more listings of the desk than its door made: told {1: 5, 2: 1}, listed {1: 1, 2: 1}, by node [(1, 5)]
scenario=a_wake_lists_and_claims_once seed=1 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 9758: a node told more listings of the desk than its door made: told {1: 4, 2: 1, 3: 1}, listed {1: 1, 2: 1, 3: 1}, by node [(1, 4)]
scenario=a_wake_lists_and_claims_once seed=2 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 13373: a node told more listings of the desk than its door made: told {1: 5, 3: 1}, listed {1: 1, 3: 1}, by node [(1, 5)]
scenario=a_wake_lists_and_claims_once seed=3 commit=fb5d4ee100b46c3b92e393def7abc27bf4cbc4a8 assertion=transition 13562: a node told more listings of the desk than its door made: told {1: 5, 2: 1}, listed {1: 2, 2: 1}, by node [(1, 5)]

## The property: no refusal before a wake meets a request the step would permit (S-CLUSTER-02)

`a_pre_wake_refusal_meets_no_permit` (no_permit.rs) is new with the check it holds, so its red is its plants, each run
by `temper-v2 plant` at the head on the seeds in checks/dst-seeds:

- S-CLUSTER-02/a-pre-wake-check-ignores-a-condition: caught by a_pre_wake_refusal_meets_no_permit: a_pre_wake_refusal_meets_no_permit seed 0 trace f66e5d7c8145cec0 FAILED: app 3 of seed 0: a read by Principal { kind: Person, id: OpaqueId(p2, 2), acting_for: Some(OpaqueId(p2, 2)), agent_kind: None } under Authority { grants: [HeldGrant { holder: OpaqueId(p2, 2), gives: Ownership }] } was refused before a wake, and the step's ask lets it through on ["Some({Name(\"note\"): Text(n1), Name(\"owner\"): 
- S-CLUSTER-02/a-routed-move-read-as-a-kernel-callers: caught by a_pre_wake_refusal_meets_no_permit: a_pre_wake_refusal_meets_no_permit seed 0 trace cbf29ce484222325 FAILED: app 0 of seed 0: a move was refused before a wake in one of its forms and not the other: ["a move edit by Principal { kind: AgentForPerson, id: OpaqueId(agent-of-p1, 11), acting_for: Some(OpaqueId(p1, 2)), agent_kind: None } with grants InWindow", "a move edit by Principal { kind: AgentForPerson, id: OpaqueId(agent-of-p2, 11),

The other plants of these scenarios, caught the same way at the head:

- S-CLUSTER-02/a-refusal-lists-before-it-refuses: caught by a_refusal_says_nothing_of_existence
- S-CLUSTER-02/a-woken-actor-listed-again: caught by a_wake_lists_and_claims_once

## A wake waited on by asks at once is told under each of them (S-OBSERVE-04, S-CLUSTER-02, B-06)

`a_wake_is_told_once` (told_once.rs), run by the scenarios binary as `temper-v2 dst` runs it (`--run a_wake_is_told_once --seed <n>`,
in an empty directory with no environment) at eb155dfc0e, its red commit, on the warm pool (temper-v2-warm, 16 CPUs), 28
November 2026, before `Woken::told_within`. Seeds 0 to 7 failed the same way, 0 to 3 recorded here: told.rs told a wake
under every ask whose time held its claim.

scenario=a_wake_is_told_once seed=0 commit=eb155dfc0eb62003fd68baae9b74bead294c6e74 assertion=transition 14397: a wake's actor.restore on node 1 starting at Some(161614000000) ns was told 3 times, under the asks ["8dac52b8e1d89006", "91273e7d18f2b43f", "0a6bd9ac5310d310"]
scenario=a_wake_is_told_once seed=1 commit=eb155dfc0eb62003fd68baae9b74bead294c6e74 assertion=transition 9612: a wake's actor.restore on node 1 starting at Some(122844000000) ns was told 2 times, under the asks ["9fbf5033c3d19bc9", "a5bfc3928705b113"]
scenario=a_wake_is_told_once seed=2 commit=eb155dfc0eb62003fd68baae9b74bead294c6e74 assertion=transition 13358: a wake's actor.restore on node 1 starting at Some(186116000000) ns was told 2 times, under the asks ["56a4098d19d1c5d5", "99fa7b7b60bc50ce"]
scenario=a_wake_is_told_once seed=3 commit=eb155dfc0eb62003fd68baae9b74bead294c6e74 assertion=transition 13469: a wake's actor.restore on node 1 starting at Some(157260000000) ns was told 5 times, under the asks ["a7cc3c83020677eb", "e012f16e5e5de7ad", "dafb2467562656c8", "1ba060cd845d93ee", "7f37c743d8447182"]
