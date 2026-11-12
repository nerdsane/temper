# Red

Records are created only by their initial action, and a registry actor keeps each unique value to one record (S-COMMIT-04), on the real machine through the simulator. Each scenario ran at the commit below, through `ws-run`, on a build workspace. There the machine commits a move that gives a value as any other, and the signatures in `crates/temper-kernel/src/claims.rs` exist with their bodies unfinished, each saying so. Each failed on its own assertion on four seeds of four, with main merged in and S-COMMIT-03 on it, and `each_value_stays_with_one_record_under_faults` under the seed's faults.

scenario=only_an_initial_action_makes_a_record seed=1 commit=615d9063e38a742d1afd3151ab9c62e9f52676a6 assertion=transition 52: a create with no id drew none
scenario=two_creates_of_one_value_make_one_record seed=1 commit=615d9063e38a742d1afd3151ab9c62e9f52676a6 assertion=transition 108: two creates of one value must be one commit and one typed conflict naming left0: they ended [Some(Applied { position: 0 }), Some(Applied { position: 0 })]
scenario=a_grant_for_one_value_is_not_taken_for_another seed=1 commit=615d9063e38a742d1afd3151ab9c62e9f52676a6 assertion=transition 80: a create gives a value of a unique key, and must name its claims before anything else: it answered Some(Ok(Applied { position: 0 }))
scenario=only_the_attempt_that_asked_takes_a_taken_answer seed=1 commit=615d9063e38a742d1afd3151ab9c62e9f52676a6 assertion=transition 80: a create gives a value of a unique key, and must name its claims before anything else: it answered Some(Ok(Applied { position: 0 }))
scenario=a_claim_is_released_only_once_its_move_cannot_commit seed=1 commit=615d9063e38a742d1afd3151ab9c62e9f52676a6 assertion=transition 80: a create gives a value of a unique key, and must name its claims before anything else: it answered Some(Ok(Applied { position: 0 }))
scenario=a_value_given_up_is_released_after_its_move seed=1 commit=615d9063e38a742d1afd3151ab9c62e9f52676a6 assertion=transition 122: a rename onto a value holder holds answered Applied { position: 1 }
scenario=a_move_whose_position_moved_runs_again seed=1 commit=615d9063e38a742d1afd3151ab9c62e9f52676a6 assertion=transition 94: a rename gives a value of a unique key, and must name its claims before anything else: it answered Some(Ok(Applied { position: 1 }))
scenario=each_value_stays_with_one_record_under_faults seed=1 commit=615d9063e38a742d1afd3151ab9c62e9f52676a6 assertion=transition 168: acct1 at 0: Register gave acct1 a new email and carries no claim on it

The builder found two of these could not pass on any correct machine, so both were fixed at the last commit before the machine and took a new red there, below, through `ws-run`. Each failed on its own assertion on four seeds of four. The other six did not change, nor did `accounts.rs`.

- `only_an_initial_action_makes_a_record` asked the registry's log to be empty after its own first create had claimed a value. It now asks that the moves that could not commit added nothing to that log.
- `each_value_stays_with_one_record_under_faults` runs without a full disk, as the timers' and the messages' scenarios do and for their reason: a due timer on a full disk spends no retry and runs again with no time passing, so a drive through it never ends, and a claim's wake-up is a due timer. It also read each actor once from node 1, which may be stopped, and then judged an actor no node had loaded as an empty log. It now asks from one node a round, up to eight rounds, with what stopped replaced between rounds, until every actor and the registry have answered in one round, and judges the logs only then.

scenario=only_an_initial_action_makes_a_record seed=1 commit=0130875c29b6c95703ee34db8b46e0dc8abd9978 assertion=transition 52: a create with no id drew none
scenario=each_value_stays_with_one_record_under_faults seed=1 commit=0130875c29b6c95703ee34db8b46e0dc8abd9978 assertion=transition 168: acct1 at 0: Register gave acct1 a new email and carries no claim on it

The builder found the machine held a move only to an actor named by its record's id, and the door names an actor `<Set>-<id>` (`crates/temper-api/src/route.rs`), so a move that claims failed there and no scenario ran it. `a_value_is_claimed_under_the_name_the_door_gives_its_actor` runs the same claims under the door's names, and at the commit below it fails on its own assertion on four seeds of four, through `ws-run`.

scenario=a_value_is_claimed_under_the_name_the_door_gives_its_actor seed=1 commit=18bdfa73b7f3335cda09aae7e299d81c619085f2 assertion=transition 179: two creates of one value, and neither committed: [Some(Refused { reason: KeyHeld { key: Name("email"), by: None } }), None]

## What the builder fills in

`crates/temper-kernel/src/claims.rs` is the contract these run against. A bare `MoveRequest` is how a task asks the actor: it answers `RefusedFor::NeedsClaims` with the claims, its epoch and its position, writing nothing, or refuses, or, for a move that gives no value, commits. `ClaimRequest` and `ClaimAnswer` go to the holder actor, and `GrantedMove` back to the actor. `MoveMachine::handle` sends them to `decide_claim` and `commit_with_grants`, and the one machine serves the registry actor as it does a record's. `ClaimedMove` is the task as a pure step, whose bytes a scenario carries as a node's shell would. `TaskStep::Ask`'s `after_ms` is how it waits for its own earlier claim to settle. `claims_in` says what a commit holds of claims, which is all the scenarios read of them, so how a commit stores them is the builder's.

`only_an_initial_action_makes_a_record` red's on the digest, since an action on an absent id is already not found on this machine. It holds that part anyway, for the plant that puts get-or-create back.

`a_value_given_up_is_released_after_its_move` needs the release message delivered (S-WORK-05), which main does not do yet.

## What no scenario here holds

Each waits on something not on the machine's path, and goes in `docs/NOT-WIRED.md` with the build:

- The conflict names the holder "when the caller may read it". The task asks the holder under the caller's read door, and every caller of this app may read, so withholding the name is untested.
- A value sealed under an erased user's key no longer counts as held (S-LOG-08). Here only: a registry actor's rows and every actor's name hold no personal value in the clear.
- A value stays held for good if its release message ends unknown unapplied, which takes a message's whole bound.
- Each attempt of a re-run move is authorized afresh, by the one `decide`, and this app runs under no policy door.
- The typed conflict for an id stays `RecordExists` and `ChildExists`, as the scenarios of other units already match them. `RecordExists` names no record, since the caller gave the id, and `ChildExists` names the type.
- The logs after the faults, on a seed where no round of eight has every actor answer. On the machine that is 18 of seeds 0 to 999: 41, 95, 187, 240, 274, 336, 594, 631, 639, 668, 717, 735, 824, 832, 870, 927, 928 and 996. There an actor with a log, the registry or an account, goes on answering `NeverRan(BudgetUsed)` or `NeverRan(Refused(ShuttingDown))` with every fault over, and why is not known yet. Those seeds judge the logs only at the look that did read them, if any.

## A value given up, by the kernel's own follow-on

The kernel gave up a value by a message of its own, with the slot under an input key it made and matched by name. `Planned::GiveUp` is at the commit below with nothing making it yet, so a commit that gives up a value still holds that message. This ran on a build workspace, through `ws-run`.

scenario=a_value_given_up_goes_by_the_kernels_own_follow_on seed=0 commit=98a2ae7195a727d52ce58695182eae2e085d9272 assertion=transition 199: the commit at 1 gave up one value and holds [Message { action: Name("kernel_commit"), to: Id { record: Name("Account"), id: OpaqueId(registry-Account-email) }, input: {Name("slot"): Text(8a1b078c061dc4d9acf67a6c42938524f6770e25208ccf1b7e0a3f76e6bb07cf)}, paths: OutcomePaths { applied: None, failed: None, unknown: None, refused: None } }]

The scenario as it now stands draws the seed's faults once the give-up is in its commit. So it took a new red: at the commit below the kernel leaves a message of no kind of its own in the give-up's place. The commit after this line puts the give-up back byte for byte.

scenario=a_value_given_up_goes_by_the_kernels_own_follow_on seed=0 commit=784d2306d2b83d06855364f865d8f8e96003ce36 assertion=transition 199: the commit at 1 gave up one value and holds [Message { action: Name("Account"), to: Id { record: Name("Account"), id: OpaqueId(registry-Account-email, 22) }, input: {}, paths: OutcomePaths { applied: None, failed: None, unknown: None, refused: None } }]

The scenario then brought both logs back with a read once the faults end, since a log no node has loaded has none to read. So it took a new red, the same way, at the commit below. The commit after this line puts the give-up back byte for byte.

scenario=a_value_given_up_goes_by_the_kernels_own_follow_on seed=0 commit=19051e5b88bd18ecc37526f907666f0e92a085d0 assertion=transition 199: the commit at 1 gave up one value and holds [Message { action: Name("Account"), to: Id { record: Name("Account"), id: OpaqueId(registry-Account-email, 22) }, input: {}, paths: OutcomePaths { applied: None, failed: None, unknown: None, refused: None } }]

`a_first_create_through_the_door_claims_its_value_once` came from using Temper as a user (`docs/used-as-a-user/user-big-app.md`, finding 65): on a real `temper-serve` every first move on a unique key answered 503 `DispatchTransient`. These scenarios send each ask to its actor, and a real node's route sends each through the door, so this one sends every ask of its task through `Sim::call`. It ran on the code as main had it, through `ws-run`, and failed on both seeds of two. The commit after it is the fix in `told_on_nothing`, where it passed on both. The same two seeds, at the commit below.

scenario=a_first_create_through_the_door_claims_its_value_once seed=0 commit=b5f76e7c7425adea196ffae8126520d087254364 assertion=transition 433: a create with nobody else asking abandoned claims of its own: [Abandoned { claim: ClaimId("cc71b9d81b989edd6c7c2489b547e16a81b64c2d61eeccc3a2c23767e5c6d30d") }], after 7 asks
scenario=a_first_create_through_the_door_claims_its_value_once seed=1 commit=b5f76e7c7425adea196ffae8126520d087254364 assertion=transition 433: a create with nobody else asking abandoned claims of its own: [Abandoned { claim: ClaimId("cc71b9d81b989edd6c7c2489b547e16a81b64c2d61eeccc3a2c23767e5c6d30d") }], after 7 asks

`a_first_create_through_the_door_claims_its_value_once` took a new red when its bound got a name of its own. 46-limits read `MOST_ASKS`, 40, as a second copy of the board's `DEPLOY_ANSWER_ASKS`, 40, and it is the scenario's own bound on the asks a lone create needs, so it is `LONE_CREATE_ASKS`. At the commit below, c46474668's code is out of commit.rs, so a first move that names its claims stays at the door, and both seeds fail as the first red did. The commit after this line puts that code back byte for byte.

scenario=a_first_create_through_the_door_claims_its_value_once seed=0 commit=298741c52d8034fe69277d00e72cd4824543f171 assertion=transition 433: a create with nobody else asking abandoned claims of its own: [Abandoned { claim: ClaimId("cc71b9d81b989edd6c7c2489b547e16a81b64c2d61eeccc3a2c23767e5c6d30d") }], after 7 asks
scenario=a_first_create_through_the_door_claims_its_value_once seed=1 commit=298741c52d8034fe69277d00e72cd4824543f171 assertion=transition 433: a create with nobody else asking abandoned claims of its own: [Abandoned { claim: ClaimId("cc71b9d81b989edd6c7c2489b547e16a81b64c2d61eeccc3a2c23767e5c6d30d") }], after 7 asks

Stream D's restorer r3 (decision 183) put back three loosenings the history audit found with no words of Sesh's (scratchpad/history/loosenings.md rows 29, 30 and 83): `each_value_stays_with_one_record_under_faults` draws every default fault kind, a full disk among them, as decision 104 ordered ("taking the `DiskFull` filter off"), and judges its log rules after each look whether or not every actor answered it, and `a_value_given_up_goes_by_the_kernels_own_follow_on` draws every default fault kind too; both ran at the commit below with thirteen plants applied together (plant writer p1's two, plant writer p9's nine, and two of the repo's; the commit's message lists them) and failed on plant writer p9's `S-WORK-03--restarted-node-never-elects.patch` (a node's core rule on scanner election), and the commit after these lines takes every plant out, production back to 8c72881f6 byte for byte.

scenario=each_value_stays_with_one_record_under_faults seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 188: node 3 broke a core rule: elect is true, with next read None
scenario=each_value_stays_with_one_record_under_faults seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 148: node 2 broke a core rule: elect is true, with next read None
scenario=each_value_stays_with_one_record_under_faults seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 116: node 1 broke a core rule: elect is true, with next read None
scenario=a_value_given_up_goes_by_the_kernels_own_follow_on seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 346: node 1 broke a core rule: elect is true, with next read None
scenario=a_value_given_up_goes_by_the_kernels_own_follow_on seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 447: node 2 broke a core rule: elect is true, with next read None
scenario=a_value_given_up_goes_by_the_kernels_own_follow_on seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 430: node 1 broke a core rule: elect is true, with next read None

With the plants out, `a_value_given_up_goes_by_the_kernels_own_follow_on`'s restored text failed seed 8 of 0-19 (at 4e557be9f, twice: "transition 3522: with no fault drawn, a task could not tell how its move ended", DST-FINDINGS 165), so its file is back at main's text with its `DiskFull` filter, and the restored check, every default fault with a full disk among them as decision 104 ordered ("taking the `DiskFull` filter off"), is the known-failing `a_value_given_up_goes_by_its_follow_on_under_every_fault` in this folder's `KNOWN_FAILING`, seed 8, out of `--list` until finding 165 is fixed; the lines above for it, at 9617eaaca, are that restored text's.

The known-failing variant restored above did not land with this batch: its restored text has phases that draw no faults, and checks/dst-guards/fault-free.txt may only shrink (the lead, decision 183), so it waits until those phases draw the seed's faults. The gate scenarios above landed; its lines stop counting.

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_claim_is_released_only_once_its_move_cannot_commit` seeds 0,1: "the dead task's claim's release had not come 1000000 ms on,". Cause: a claim release or binding under faults in waits (F: reproduce and triage).
- `a_move_whose_position_moved_runs_again` seeds 0,1,2: "with no fault drawn, a task could not tell how its move ende". Cause: under faults in waits (F: reproduce and triage).
- `only_the_attempt_that_asked_takes_a_taken_answer` seeds 0,1: "the lost attempt's claim's release had not come 1000000 ms o". Cause: a claim release or binding under faults in waits (F: reproduce and triage).

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_claim_is_released_only_once_its_move_cannot_commit` seeds 2: "claimer was asked from node 1 and did not answer". Cause: a claim release or binding under faults in waits (F: reproduce and triage).
- `a_first_create_through_the_door_claims_its_value_once` seeds 0,2: "a create of a fresh value through the door, with nobody else". Cause: under faults in waits (F: reproduce and triage).
- `a_grant_for_one_value_is_not_taken_for_another` seeds 0,1,2: "a create gives a value of a unique key, and must name its cl". Cause: a claim release or binding under faults in waits (F: reproduce and triage) (seeds 0,1); under faults in waits (F: reproduce and triage) (seeds 2).
- `a_value_given_up_goes_by_the_kernels_own_follow_on` seeds 0: "with no fault drawn, a task could not tell how its move ende". Cause: under faults in waits (F: reproduce and triage).
- `a_value_given_up_is_released_after_its_move` seeds 0,2: "with no fault drawn, a task could not tell how its move ende". Cause: under faults in waits (F: reproduce and triage).
- `a_value_is_claimed_under_the_name_the_door_gives_its_actor` seeds 0,1,2: "two creates of one value, and neither committed: [None, None". Cause: under faults in waits (F: reproduce and triage).
- `only_an_initial_action_makes_a_record` seeds 0,1,2: "with no fault drawn, a task could not tell how its move ende". Cause: under faults in waits (F: reproduce and triage) (seeds 0,1); a claim release or binding under faults in waits (F: reproduce and triage) (seeds 2).
- `only_the_attempt_that_asked_takes_a_taken_answer` seeds 2: "attempt 2 on a free value ended None". Cause: under faults in waits (F: reproduce and triage).
- `two_creates_of_one_value_make_one_record` seeds 0,1,2: "two creates of one value, and neither committed: [None, None". Cause: under faults in waits (F: reproduce and triage).
