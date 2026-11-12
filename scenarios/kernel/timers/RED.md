# Red

Due timers fire even when nothing else happens (S-WORK-03), on the one real machine through the simulator (`MachineFrom<TicketsApp>`), with no wrapper. Each scenario ran at the commit below, where a timer on an unloaded actor runs only if the scanner's node holds it, and a timer out of retries has its row deleted, with nothing recorded and no `GiveUp` commit made. Each failed on its own assertion. `lost_nodes_timers_fire_with_nothing_asking` fails on seeds 1 and 2 of the first five, `armings_end_under_every_fault` on seeds 0 and 4, and the rest on all five. S-WORK-01's route is structure and S-WORK-02's is proven, so they have no scenario here.

scenario=timer_fires_on_an_unloaded_actor seed=0 commit=a0f5024edd9f4a42df0b56133366abb5d08a9970 assertion=transition 4747: t1 unloaded with a timer due 30000 ms after it was armed, and 1200000 ms after 20000 ms, with no request, it had not fired
scenario=timers_fire_after_every_node_restarts seed=0 commit=a0f5024edd9f4a42df0b56133366abb5d08a9970 assertion=transition 8330: r1 was armed, every node restarted, and in 1912735 ms with no request it had not fired
scenario=lost_nodes_timers_fire_with_nothing_asking seed=1 commit=a0f5024edd9f4a42df0b56133366abb5d08a9970 assertion=transition 6292: node 1 was lost holding l1, and in 1994213 ms with no request no other node fired it
scenario=log_with_a_live_arming_has_its_timer seed=0 commit=a0f5024edd9f4a42df0b56133366abb5d08a9970 assertion=transition 10703: n-doomed's log leaves {Name("doom"): Arming { armed_at: 0, due: Time(Int { negative: false, magnitude: [117, 48] }) }} live 2075765 ms in with no timer beside it, and nothing will ever fire it
scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=0 commit=a0f5024edd9f4a42df0b56133366abb5d08a9970 assertion=transition 58366: 1 deliveries of doomed's timer failed, and in 14978043 ms no view of its log held a give-up
scenario=actor_that_cannot_run_delays_only_its_own_timers seed=0 commit=a0f5024edd9f4a42df0b56133366abb5d08a9970 assertion=transition 1499: h1 was due at 30000 ms beside an actor the machine can't run, and at 330000 ms had not fired

The same seven, run again at the commit below once main had changed the scenarios crate's list, which the ledger reads as a change to every scenario. The code they are red on had not changed: each failed on the same assertion on the same seed.

scenario=timer_fires_on_an_unloaded_actor seed=0 commit=48885c9263a8b6675e7b21ad09e85fbad9b4fd4b assertion=transition 4747: t1 unloaded with a timer due 30000 ms after it was armed, and 1200000 ms after 20000 ms, with no request, it had not fired
scenario=timers_fire_after_every_node_restarts seed=0 commit=48885c9263a8b6675e7b21ad09e85fbad9b4fd4b assertion=transition 8330: r1 was armed, every node restarted, and in 1912735 ms with no request it had not fired
scenario=lost_nodes_timers_fire_with_nothing_asking seed=1 commit=48885c9263a8b6675e7b21ad09e85fbad9b4fd4b assertion=transition 6292: node 1 was lost holding l1, and in 1994213 ms with no request no other node fired it
scenario=log_with_a_live_arming_has_its_timer seed=0 commit=48885c9263a8b6675e7b21ad09e85fbad9b4fd4b assertion=transition 10703: n-doomed's log leaves {Name("doom"): Arming { armed_at: 0, due: Time(Int { negative: false, magnitude: [117, 48] }) }} live 2075765 ms in with no timer beside it, and nothing will ever fire it
scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=0 commit=48885c9263a8b6675e7b21ad09e85fbad9b4fd4b assertion=transition 58366: 1 deliveries of doomed's timer failed, and in 14978043 ms no view of its log held a give-up
scenario=actor_that_cannot_run_delays_only_its_own_timers seed=0 commit=48885c9263a8b6675e7b21ad09e85fbad9b4fd4b assertion=transition 1499: h1 was due at 30000 ms beside an actor the machine can't run, and at 330000 ms had not fired

`armings_end_under_every_fault` was left out of the tree for a time, since it held every log to the longest view any node had held of it, and a tail no one was answered for can be lost with its node, so a longer view of a lost branch outlived the real log and its arming read as live for good. Its text was at 48885c9, and it is back below, on the real log.

The six that stay, and the one that holds the machine to what a delivery may fire, run again at the commit below, once main had changed the scenarios crate's list again. There the machine's fire checks nothing of its arming, a timer out of retries has its row deleted with nothing recorded, and a wake for an actor another node owns reaches nobody. Each failed on its own assertion.

scenario=timer_fires_on_an_unloaded_actor seed=0 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=transition 4747: t1 unloaded with a timer due 30000 ms after it was armed, and 1200000 ms after 20000 ms, with no request, it had not fired
scenario=timers_fire_after_every_node_restarts seed=0 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=transition 8330: r1 was armed, every node restarted, and in 1912735 ms with no request it had not fired
scenario=lost_nodes_timers_fire_with_nothing_asking seed=1 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=transition 6292: node 1 was lost holding l1, and in 1994213 ms with no request no other node fired it
scenario=log_with_a_live_arming_has_its_timer seed=0 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=transition 11030: n-doomed's log leaves {Name("doom"): Arming { armed_at: 0, due: Time(Int { negative: false, magnitude: [117, 48] }) }} live 2064002 ms in with no timer beside it, and nothing will ever fire it
scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=0 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=transition 58499: 3 deliveries of doomed's timer failed, and in 14944010 ms no view of its log held a give-up
scenario=actor_that_cannot_run_delays_only_its_own_timers seed=0 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=transition 1499: h1 was due at 30000 ms beside an actor the machine can't run, and at 330000 ms had not fired
scenario=a_delivery_fires_only_a_live_due_arming seed=0 commit=a2201cf974ee6360c80dc7f697d58dd8f887a201 assertion=transition 170: the fire at 2 committed at Time(Int { negative: false, magnitude: [46, 224] }), before its arming's due time Time(Int { negative: false, magnitude: [117, 48] })

## The real log, read from before anyone asked

A log is now read by asking to see it, and nothing in it may be newer than the asking, so `armings_end_under_every_fault` is back and `timers_fire_after_every_node_restarts` reads its fire from the log. That first went into `tickets.rs`, so every scenario beside it ran again at the commit below, where the machine's fire checks nothing of its arming, a timer out of retries has its row deleted with nothing recorded, and a wake for an actor another node owns reaches nobody. Each failed on its own assertion. On the first twenty seeds `armings_end_under_every_fault` fails on 0, 1, 5, 6, 9, 10 and 19.

scenario=armings_end_under_every_fault seed=0 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=transition 9508: w3's Expire at position 2, committed at Time(Int { negative: false, magnitude: [36, 144, 172] }), came only once a request asked at 2374261 ms: with nothing asking it had not happened
scenario=armings_end_under_every_fault seed=1 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=transition 10714: w2's Expire at position 1, committed at Time(Int { negative: false, magnitude: [33, 22, 176] }), came only once a request asked at 2148496 ms: with nothing asking it had not happened
scenario=timers_fire_after_every_node_restarts seed=0 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=transition 8453: r1's Expire at position 1, committed at Time(Int { negative: false, magnitude: [29, 125, 191] }), came only once a request asked at 1912735 ms: with nothing asking it had not happened
scenario=timer_fires_on_an_unloaded_actor seed=0 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=transition 4747: t1 unloaded with a timer due 30000 ms after it was armed, and 1200000 ms after 20000 ms, with no request, it had not fired
scenario=lost_nodes_timers_fire_with_nothing_asking seed=1 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=transition 6292: node 1 was lost holding l1, and in 1994213 ms with no request no other node fired it
scenario=log_with_a_live_arming_has_its_timer seed=0 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=transition 11030: n-doomed's log leaves {Name("doom"): Arming { armed_at: 0, due: Time(Int { negative: false, magnitude: [117, 48] }) }} live 2064002 ms in with no timer beside it, and nothing will ever fire it
scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=0 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=transition 58499: 3 deliveries of doomed's timer failed, and in 14944010 ms no view of its log held a give-up
scenario=actor_that_cannot_run_delays_only_its_own_timers seed=0 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=transition 1499: h1 was due at 30000 ms beside an actor the machine can't run, and at 330000 ms had not fired
scenario=a_delivery_fires_only_a_live_due_arming seed=0 commit=14b9a71569c6bad90315d4a5b220888cc5f0ba6b assertion=transition 170: the fire at 2 committed at Time(Int { negative: false, magnitude: [46, 224] }), before its arming's due time Time(Int { negative: false, magnitude: [117, 48] })

The seed that found a fire no view had read, on the scenario as it stood at the commit named. Node 3 committed r3's fire, and was lost before a view of it could be read, and the real log held the fire. It stays here so that every run of many seeds tries it.

scenario=timers_fire_after_every_node_restarts seed=838 commit=3ad38a68cb6bf509585b7526f8d2dc5b1162c808 assertion=transition 7061: r3 was armed, every node restarted, and in 1956868 ms with no request it had not fired

The same again at the commit below, with the same behaviour out, once `tickets.rs` took rustfmt's form. Each failed on the same assertion on the same seed.

scenario=armings_end_under_every_fault seed=0 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=transition 9508: w3's Expire at position 2, committed at Time(Int { negative: false, magnitude: [36, 144, 172] }), came only once a request asked at 2374261 ms: with nothing asking it had not happened
scenario=armings_end_under_every_fault seed=1 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=transition 10714: w2's Expire at position 1, committed at Time(Int { negative: false, magnitude: [33, 22, 176] }), came only once a request asked at 2148496 ms: with nothing asking it had not happened
scenario=timers_fire_after_every_node_restarts seed=0 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=transition 8453: r1's Expire at position 1, committed at Time(Int { negative: false, magnitude: [29, 125, 191] }), came only once a request asked at 1912735 ms: with nothing asking it had not happened
scenario=timer_fires_on_an_unloaded_actor seed=0 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=transition 4747: t1 unloaded with a timer due 30000 ms after it was armed, and 1200000 ms after 20000 ms, with no request, it had not fired
scenario=lost_nodes_timers_fire_with_nothing_asking seed=1 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=transition 6292: node 1 was lost holding l1, and in 1994213 ms with no request no other node fired it
scenario=log_with_a_live_arming_has_its_timer seed=0 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=transition 11030: n-doomed's log leaves {Name("doom"): Arming { armed_at: 0, due: Time(Int { negative: false, magnitude: [117, 48] }) }} live 2064002 ms in with no timer beside it, and nothing will ever fire it
scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=0 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=transition 58499: 3 deliveries of doomed's timer failed, and in 14944010 ms no view of its log held a give-up
scenario=actor_that_cannot_run_delays_only_its_own_timers seed=0 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=transition 1499: h1 was due at 30000 ms beside an actor the machine can't run, and at 330000 ms had not fired
scenario=a_delivery_fires_only_a_live_due_arming seed=0 commit=6fce4e936fbb32c9c2a8adcc6490c97341977a2a assertion=transition 170: the fire at 2 committed at Time(Int { negative: false, magnitude: [46, 224] }), before its arming's due time Time(Int { negative: false, magnitude: [117, 48] })

## What no view saw, read from the log

`lost_nodes_timers_fire_with_nothing_asking` said no other node fired a ticket when the node that had fired it crashed before any view read the fire, as seed 184 did at 29baab93 with the fire in the log. `timer_out_of_retries_ends_in_a_journaled_give_up` could say the same of a give-up. Each now reads the real log where a view did not see, from before anyone asked, and the first holds the fire to after the loss by `WIDEST_SKEW_MS`, on the committer's clock. They ran with a due timer's delivery doing nothing, so each failed on its own assertion. Seed 184 is named here so that every run tries it.

scenario=lost_nodes_timers_fire_with_nothing_asking seed=1 commit=77ab99d25e62e82162eb7648fafdc5cbb08e8adc assertion=transition 6512: node 1 was lost holding l1, and in 2004314 ms with no request no other node fired it
scenario=lost_nodes_timers_fire_with_nothing_asking seed=184 commit=77ab99d25e62e82162eb7648fafdc5cbb08e8adc assertion=transition 6558: node 1 was lost holding l1, and in 2023283 ms with no request no other node fired it
scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=1 commit=77ab99d25e62e82162eb7648fafdc5cbb08e8adc assertion=transition 57980: 1 deliveries of doomed's timer failed, and in 15020405 ms its log held no give-up

## What wrong kernel code passed

Wrong changes that passed every scenario, from `docs/DST-STRENGTH.md`. The commit named below took these out of code that exists: a guard's reading, every rule check, the stamp of a move with no effect, the order of a commit's follow-ons, the whole of a long log, the retries of a timer delivered early, the host's record of a give-up, a blob's size in a row, what the kernel gives an input, the type of a record a read names, the calendar's own refusal, and the door to a scope. Each scenario ran there and failed on its own assertion. The commit after these lines puts the code back byte for byte. So they show that each scenario can fail on what it is for, on the same simulator and machine it now passes on, and not a run before the code was first written. They ran on a build workspace through `ws-run`.

A delivery before its time puts its timer back with no retries left.

scenario=an_early_delivery_keeps_the_timers_retries seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 410: a timer delivered early was given up after 2 runs in all, with 8 retries owed

A give-up's commit leaves the host's record of it behind.

scenario=a_give_up_is_one_commit_of_its_arming seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 2180: the actor's commits hold the give-ups, and the host still keeps ["gave-up/doom", "gave-up/doom_too"]

`timers_fire_once_under_heavy_load` ran at the commit below with the driver in `temper-sim` put back to unfinished: a client whose attempt fails asks something new instead of asking again under the same key, and `Options::work_between_faults` does nothing. It failed on its floor. The commit after this line puts the driver back.

scenario=timers_fire_once_under_heavy_load seed=0 commit=7a8496f70b80bb393f054d078a39e9911e7649d8 assertion=over 3 seeds under faults callers were answered 181 times over 3 runs, under its floor of 320 a run: Shown { runs: 3, answered: 181, answered_on_a_repeat: 0, attempts_lost: 4777, receipts: 97, repeats_replayed: 4, restores_checked: 208, killed_in_recovery: 378, harm: 3168, harm_in_recovery: 2574, fires: 53, stops: 448, lease_ms: 40000, transitions: 76893, elapsed_ms: 7365839 }

The same again at the commit below, with the same behaviour out, once the read had moved to `real_log.rs` and `tickets.rs` was back as main has it, and past main's change to the scenarios crate. Each failed on the same assertion on the same seed.

scenario=armings_end_under_every_fault seed=0 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=transition 9508: w3's Expire at position 2, committed at Time(Int { negative: false, magnitude: [36, 144, 172] }), came only once a request asked at 2374261 ms: with nothing asking it had not happened
scenario=armings_end_under_every_fault seed=1 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=transition 10714: w2's Expire at position 1, committed at Time(Int { negative: false, magnitude: [33, 22, 176] }), came only once a request asked at 2148496 ms: with nothing asking it had not happened
scenario=timers_fire_after_every_node_restarts seed=0 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=transition 8453: r1's Expire at position 1, committed at Time(Int { negative: false, magnitude: [29, 125, 191] }), came only once a request asked at 1912735 ms: with nothing asking it had not happened
scenario=timer_fires_on_an_unloaded_actor seed=0 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=transition 4747: t1 unloaded with a timer due 30000 ms after it was armed, and 1200000 ms after 20000 ms, with no request, it had not fired
scenario=lost_nodes_timers_fire_with_nothing_asking seed=1 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=transition 6292: node 1 was lost holding l1, and in 1994213 ms with no request no other node fired it
scenario=log_with_a_live_arming_has_its_timer seed=0 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=transition 11030: n-doomed's log leaves {Name("doom"): Arming { armed_at: 0, due: Time(Int { negative: false, magnitude: [117, 48] }) }} live 2064002 ms in with no timer beside it, and nothing will ever fire it
scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=0 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=transition 58499: 3 deliveries of doomed's timer failed, and in 14944010 ms no view of its log held a give-up
scenario=actor_that_cannot_run_delays_only_its_own_timers seed=0 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=transition 1499: h1 was due at 30000 ms beside an actor the machine can't run, and at 330000 ms had not fired
scenario=a_delivery_fires_only_a_live_due_arming seed=0 commit=485191b8242aec18c771ac05a6ef7a563e48af83 assertion=transition 170: the fire at 2 committed at Time(Int { negative: false, magnitude: [46, 224] }), before its arming's due time Time(Int { negative: false, magnitude: [117, 48] })

## Under the door

These two add actions to the books' app, and now give those actions `books::everyone_moves`' permits, so they run under a real default deny and each asserts what it did. Editing a scenario needs a new red, so the commit named below took out what each tests, on a tree with no door and main merged in. Each failed on its own assertion. The commit after these lines puts the code back byte for byte.

A delivery before its time puts its timer back with no retries left.

scenario=an_early_delivery_keeps_the_timers_retries seed=0 commit=f31ef6bdf38cab301895718f9d97637412760852 assertion=transition 420: a timer delivered early was given up after 2 runs in all, with 8 retries owed

A give-up's commit leaves the host's record of it behind.

scenario=a_give_up_is_one_commit_of_its_arming seed=0 commit=f31ef6bdf38cab301895718f9d97637412760852 assertion=transition 2174: the actor's commits hold the give-ups, and the host still keeps ["gave-up/doom", "gave-up/doom_too"]

`timers_fire_once_under_heavy_load` passed 12 seeds with a fire's checks, the give-up and the wake's way out, as `armings_end_under_every_fault` and the rest went red on. It now takes doomed tickets, a host's chosen deliveries and each ticket's real log, read with nothing asking first. It ran at the commit below with those three taken out as they were at 485191b8, and failed on its own assertion. The next commit puts them back exactly. `docs/DST-STRENGTH.md` says what each of the three does alone.

scenario=timers_fire_once_under_heavy_load seed=0 commit=5b41d18d5d00fa482499ce728b798bc63b7e6c77 assertion=seed 0, transition 7715: load-7-2 on node 2 at epoch 4: the fire at 9 committed at Time(Int { negative: false, magnitude: [2, 94, 73] }), before its arming's due time Time(Int { negative: false, magnitude: [2, 151, 59] })

The same again at the commit below, with the same three out, once its floor for nodes killed in recovery had moved under the worst three seeds in a row, since a seed of two hundred went below it. It failed on the same assertion on the same seed. The next commit puts them back exactly.

scenario=timers_fire_once_under_heavy_load seed=0 commit=eb9ca8f483f17273b6d3a4af72153d5cf5714cab assertion=seed 0, transition 7715: load-7-2 on node 2 at epoch 4: the fire at 9 committed at Time(Int { negative: false, magnitude: [2, 94, 73] }), before its arming's due time Time(Int { negative: false, magnitude: [2, 151, 59] })

## Under the door, on this main

Main's merge changed `crates/temper-scenarios/src/heavy.rs`, so the lines at `f31ef6bd` stop counting. These ran as they stand at the commit below, where no machine has a door and a machine with none moves nothing, on seed 1, through `ws-run`.

scenario=a_give_up_is_one_commit_of_its_arming seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 76: Open on doomed should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=an_early_delivery_keeps_the_timers_retries seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 76: Open on early should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })

These two passed before their last red lines reached the first parent, so each took a line of comment and a new red. Here no host hands a machine its door, so no move commits, on seed 1, through `ws-run`.

scenario=a_give_up_is_one_commit_of_its_arming seed=1 commit=af45c51e1437b7eaed0bf7b3fefbf77b2810df1c assertion=transition 76: Open on doomed should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=an_early_delivery_keeps_the_timers_retries seed=1 commit=af45c51e1437b7eaed0bf7b3fefbf77b2810df1c assertion=transition 76: Open on early should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })

`a_409_on_a_timers_entry_loses_no_timer` ran at the commit below, where a 409 on a timer's entry read as a conflict, which says an earlier send reached the bucket, so the armed timer's reply went out with no entry stored:

scenario=a_409_on_a_timers_entry_loses_no_timer seed=0 commit=070b38d26714a8ad1cb83f17091055331f05b71e assertion=transition 84: t00000000000000000000000000000001-a00000000000000000000000000000001-c1 has a restorable timer at 30000 and no stored entry covers it

On Sesh's ruling a look of `timers_fire_once_under_heavy_load` runs at most 5 seeds, every floor as it stands (finding 43), so its file changed. It ran at the commit below with a fire's checks, the give-up and the wake's way out, as at 5b41d18d, and failed on its own assertion. The next commit puts them back exactly.

scenario=timers_fire_once_under_heavy_load seed=0 commit=ee22039913553289fea10b4619157d805c7c485c assertion=seed 0, transition 17150: load-0-2 on node 1 at epoch 7: the fire at 9 committed at Time(Int { negative: false, magnitude: [8, 27, 199] }), before its arming's due time Time(Int { negative: false, magnitude: [8, 77, 77] })

`timers_fire_once_under_heavy_load` runs with 4 times the bucket's ceiling, and its floors are back at ANSWERED 320, RECEIPTS 160 and KILLED_IN_RECOVERY 11, which were lowered to fit bad seeds. Its file changed, so it ran again at the commit below, with `Options::bucket_ceiling` doing nothing, the driver unfinished, and a fire's checks, the give-up and the wake's way out. It failed on its own assertion. The next commit but one puts them back.

scenario=timers_fire_once_under_heavy_load seed=0 commit=141ddbbeba769fc61dab1fc3d7f7d98c7b72a3c2 assertion=seed 1, transition 33847: load-0-1's real log leaves {Name("doom"): Arming { armed_at: 0, due: Time(Int { negative: false, magnitude: [30, 180, 203] }) }} live 3231350 ms in, 1200000 ms after the clients stopped asking

Stream D's restorer r3 (decision 183) put back loosenings the history audit found with no words of Sesh's (scratchpad/history/loosenings.md rows 15, 17, 23 and 59): `tickets.rs` lost `faults_here`'s `DiskFull` filter, as decision 104 ordered ("taking the `DiskFull` filter off"), and its `watch` passes time once on every node with no node brought back each minute, `a_delivery_fires_only_a_live_due_arming` draws duplicated frames again, and `timer_out_of_retries_ends_in_a_journaled_give_up` fails once the host has held no timer of the doomed ticket for 15 minutes with no give-up in its log; every scenario here shares `tickets.rs`, so each ran at the commit below with thirteen plants applied together (plant writer p1's two, plant writer p9's nine, and two of the repo's; the commit's message lists them), failing on plant writer p9's `S-WORK-03--restarted-node-never-elects.patch` (a node's core rule on scanner election), plant writer p9's `S-WORK-03--409-on-an-entry-taken-as-stored.patch`, plant writer p9's `S-WORK-03--wake-skips-an-unloaded-actor.patch`, the repo's `plants/S-WORK-03/messages-always-go-ahead-of-a-due-timer.patch` or plant writer p1's `S-COMMIT-01--a-fire-reads-its-arming-and-leaves-it.patch` as its lines say, and the commit after these lines takes every plant out, production back to 8c72881f6 byte for byte.

scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 758: node 3 broke a core rule: elect is true, with next read None
scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 388: node 3 broke a core rule: elect is true, with next read None
scenario=timer_out_of_retries_ends_in_a_journaled_give_up seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 616: node 2 broke a core rule: elect is true, with next read None
scenario=armings_end_under_every_fault seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 275: node 1 broke a core rule: elect is true, with next read None
scenario=armings_end_under_every_fault seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 346: node 3 broke a core rule: elect is true, with next read None
scenario=armings_end_under_every_fault seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 449: w4 on node 1, Reminded at position 3: its commit says the actor is next due at Some(Time(Int { negative: false, magnitude: [56, 173] })), and what its log leaves live says Some(Time(Int { negative: false, magnitude: [117, 48] }))
scenario=lost_nodes_timers_fire_with_nothing_asking seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 1288: node 3 broke a core rule: elect is true, with next read None
scenario=lost_nodes_timers_fire_with_nothing_asking seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 819: node 2 broke a core rule: elect is true, with next read None
scenario=lost_nodes_timers_fire_with_nothing_asking seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 680: node 2 broke a core rule: elect is true, with next read None
scenario=timers_fire_after_every_node_restarts seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 514: node 3 broke a core rule: elect is true, with next read None
scenario=timers_fire_after_every_node_restarts seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 499: node 3 broke a core rule: elect is true, with next read None
scenario=timers_fire_after_every_node_restarts seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 498: node 3 broke a core rule: elect is true, with next read None
scenario=a_409_on_a_timers_entry_loses_no_timer seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 84: t00000000000000000000000000000001-a00000000000000000000000000000001-c1 has a restorable timer at 30000 and no stored entry covers it
scenario=a_409_on_a_timers_entry_loses_no_timer seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 84: t00000000000000000000000000000001-a00000000000000000000000000000001-c1 has a restorable timer at 30000 and no stored entry covers it
scenario=a_409_on_a_timers_entry_loses_no_timer seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 86: t00000000000000000000000000000001-a00000000000000000000000000000001-c1 has a restorable timer at 30000 and no stored entry covers it
scenario=log_with_a_live_arming_has_its_timer seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 331: node 2 broke a core rule: elect is true, with next read None
scenario=log_with_a_live_arming_has_its_timer seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 523: n1 on node 1, Remind at position 6: its commit says the actor is next due at Some(Time(Int { negative: false, magnitude: [66, 30] })), and what its log leaves live says Some(Time(Int { negative: false, magnitude: [73, 42] }))
scenario=log_with_a_live_arming_has_its_timer seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 386: two messages ran in a row on t00000000000000000000000000000001-a00000000000000000000000000000001-n2 while a timer was due
scenario=a_give_up_is_one_commit_of_its_arming seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 3280: node 1 has no log of doomed to read
scenario=a_give_up_is_one_commit_of_its_arming seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 3272: node 1 has no log of doomed to read
scenario=a_give_up_is_one_commit_of_its_arming seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 2656: node 1 has no log of doomed to read
scenario=an_early_delivery_keeps_the_timers_retries seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 3136: node 1 has no log of early to read
scenario=an_early_delivery_keeps_the_timers_retries seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 3128: node 1 has no log of early to read
scenario=an_early_delivery_keeps_the_timers_retries seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 2514: node 1 has no log of early to read
scenario=timer_fires_on_an_unloaded_actor seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 4752: t1 unloaded with a timer due 30000 ms after it was armed, and 1200000 ms after 20000 ms, with no request, it had not fired
scenario=timer_fires_on_an_unloaded_actor seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 4752: t1 unloaded with a timer due 30000 ms after it was armed, and 1200000 ms after 20000 ms, with no request, it had not fired
scenario=timer_fires_on_an_unloaded_actor seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 3734: t1 unloaded with a timer due 30000 ms after it was armed, and 1200000 ms after 20000 ms, with no request, it had not fired
scenario=actor_that_cannot_run_delays_only_its_own_timers seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 1470: h1 was due at 30000 ms beside an actor the machine can't run, and at 330000 ms had not fired
scenario=actor_that_cannot_run_delays_only_its_own_timers seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 210: node 1 broke a core rule: elect is true, with next read None
scenario=actor_that_cannot_run_delays_only_its_own_timers seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 219: node 2 broke a core rule: elect is true, with next read None
scenario=timers_fire_once_under_heavy_load seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=seed 0, transition 1088: two messages ran in a row on t00000000000000000000000000000001-a00000000000000000000000000000001-load-5-0 while a timer was due
scenario=timers_fire_once_under_heavy_load seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=seed 1, transition 196: node 2 broke a core rule: elect is true, with next read None
scenario=timers_fire_once_under_heavy_load seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=seed 2, transition 422: load-7-0 at epoch 1, Expire at position 1: its commit says it is next due at Some(Time(Int { negative: false, magnitude: [118, 234] })), and what its log leaves live says None

`a_delivery_fires_only_a_live_due_arming`'s import was then laid out as rustfmt lays it, so it ran again at the commit below, with the same thirteen plants in, and failed on plant writer p1's `S-COMMIT-01--a-fire-reads-its-arming-and-leaves-it.patch`; the commit after these lines takes every plant out, production back to 8c72881f6 byte for byte.

scenario=a_delivery_fires_only_a_live_due_arming seed=0 commit=bb7ab0abaa0a75679bae4534dad69eafa1ad5d1f assertion=transition 143: quiet-ticket on node 1, Reminded at position 3: its commit says the actor is next due at Some(Time(Int { negative: false, magnitude: [46, 224] })), and what its log leaves live says None
scenario=a_delivery_fires_only_a_live_due_arming seed=1 commit=bb7ab0abaa0a75679bae4534dad69eafa1ad5d1f assertion=transition 145: quiet-ticket on node 1, Reminded at position 3: its commit says the actor is next due at Some(Time(Int { negative: false, magnitude: [46, 224] })), and what its log leaves live says None
scenario=a_delivery_fires_only_a_live_due_arming seed=2 commit=bb7ab0abaa0a75679bae4534dad69eafa1ad5d1f assertion=transition 133: quiet-ticket on node 1, Reminded at position 3: its commit says the actor is next due at Some(Time(Int { negative: false, magnitude: [46, 224] })), and what its log leaves live says None

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_delivery_fires_only_a_live_due_arming` seeds 0: "quiet-ticket was due 2 fires of Reminded, and they never cam". Cause: a timer promise under faults in waits (F: reproduce and triage).
- `a_give_up_is_one_commit_of_its_arming` seeds 0,1,2: "node 1 has no log of doomed to read". Cause: under faults in waits (F: reproduce and triage).

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_409_on_a_timers_entry_loses_no_timer` seeds 0: "c1 was asked from node 1 and said NeverRan(Refused(ShuttingD". Cause: under faults in waits (F: reproduce and triage).
- `a_delivery_fires_only_a_live_due_arming` seeds 1: "quiet-ticket was due 1 fires of Reminded, and they never cam". Cause: a timer promise under faults in waits (F: reproduce and triage).
- `armings_end_under_every_fault` seeds 0,1,2: "w1 was asked from node 1 and said NeverRan(Refused(ShuttingD". Cause: under faults in waits (F: reproduce and triage).
- `log_with_a_live_arming_has_its_timer` seeds 0,1: "n2 was asked from node 1 and said the caller's node died". Cause: under faults in waits (F: reproduce and triage).
- `lost_nodes_timers_fire_with_nothing_asking` seeds 0,1,184: "l1 was asked from node 1 and said NeverRan(Refused(ShuttingD". Cause: under faults in waits (F: reproduce and triage).
- `timer_out_of_retries_ends_in_a_journaled_give_up` seeds 0: "doomed was asked from node 1 and said NeverRan(Refused(Shutt". Cause: under faults in waits (F: reproduce and triage).
- `timers_fire_after_every_node_restarts` seeds 0,1,2,838: "r1 was asked from node 1 and said NeverRan(Refused(ShuttingD". Cause: under faults in waits (F: reproduce and triage) (seeds 0,838); a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps) (seeds 1,2).
