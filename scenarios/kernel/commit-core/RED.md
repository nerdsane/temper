# Red

One move, one commit (S-COMMIT-01), on the real machine through the simulator. Each scenario ran at the commit below, where `MoveMachine` commits a move as one row, but drops its follow-ons and every record but the one it names, stamps it with the holder's clock alone, writes no key, bundle, control or platform position, next due time or trace context into the row, and refuses a kernel move. Each failed on its own assertion. S-LOG-01's route is proven, so it has no scenario here.

scenario=timer_lands_in_the_commit_that_arms_it seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 72: made on node 1, Wait at position 0: its move went into a timed status and its commit holds no expiry due 604800000 ms on: it holds []
scenario=spawned_children_land_in_their_parents_commit seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 86: parent on node 1, AddLines at position 1: its move writes 2 lines beside its order, and its commit holds ["Order parent"]
scenario=commit_time_never_goes_back seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 101: clocked on node 1, Touch at position 1: its commit time 3000 is before the actor's last, 5000
scenario=commit_holds_the_whole_move seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 72: whole on node 1, Open at position 0: its commit keeps the key "", which no request sent
scenario=kernel_commit_is_one_append_as_the_platform seed=1 commit=763102e917b92105b7db0ba7a75f9074b8ac9167 assertion=transition 88: a commit the kernel makes on its own did not commit: it answered Ok(Refused)

The lines above can no longer count: a README beside another unit's scenarios changed on main after 763102e, and the ledger reads any such change as the scenario having changed. So the machine's commit path was put back to unfinished, by the holder's clock alone with no key, follow-on or next due time, and a refused kernel move, and the same five scenarios ran again at the commit below, each failing on its own assertion on five seeds of five. The commit after these lines puts the built code back as it was. To count, a landing must find nothing changed under `scenarios/` and `crates/temper-scenarios/` since this commit but a new file, a `RED.md`, another scenario's own file or a line added to a `mod.rs`, or these lines go the way of those above.

scenario=timer_lands_in_the_commit_that_arms_it seed=1 commit=234b92b3ad3dd0a24502b34fce38835a8be4fee2 assertion=transition 72: made on node 1, Wait at position 0: its move went into a timed status and its commit holds no expiry due 604800000 ms on: it holds []
scenario=spawned_children_land_in_their_parents_commit seed=1 commit=234b92b3ad3dd0a24502b34fce38835a8be4fee2 assertion=transition 86: parent on node 1, AddLines at position 1: its move writes 2 lines beside its order, and its commit holds ["Order parent"]
scenario=commit_time_never_goes_back seed=1 commit=234b92b3ad3dd0a24502b34fce38835a8be4fee2 assertion=transition 101: clocked on node 1, Touch at position 1: its commit time 3000 is before the actor's last, 5000
scenario=commit_holds_the_whole_move seed=1 commit=234b92b3ad3dd0a24502b34fce38835a8be4fee2 assertion=transition 72: whole on node 1, Open at position 0: its commit keeps the key "", which no request sent
scenario=kernel_commit_is_one_append_as_the_platform seed=1 commit=234b92b3ad3dd0a24502b34fce38835a8be4fee2 assertion=transition 88: a commit the kernel makes on its own did not commit: it answered Ok(Refused { reason: CouldNotRun { why: "the kernel commits nothing on its own yet" } })

A timer's fire is a move too, and the built code does not hold that yet: a fire keeps the key `Caller("")`, which a caller could send and every fire shares, and its arming is never consumed, so the fire's commit and every later one still name that timer as next due. This ran on the built code, on five seeds of five, and waits for the builder.

scenario=a_fire_is_one_append_of_the_whole_move seed=0 commit=7cc9daaed61ed6b7d719cdca70b472b5faec9b0e assertion=transition 113: fired on node 1, Expired at position 2: its commit keeps the key Caller(""), and a fire's is one no caller can send

The lines above can no longer count either: the scenarios moved from wrappers of their own around the real machine to `MachineFrom`, so that they hold no `impl ActorMachine`, which `checks/47-determinism` refuses outside the sample folders. That edited `orders.rs`, which six of them share, and `a_fire_is_one_append_of_the_whole_move.rs`. What each scenario asserts did not change.

So these are a second kind of red, and they say less than a first one. The code already existed: it was on main when these ran. The commit below took the commit path back to unfinished on purpose, by the holder's clock alone with no key, follow-on, next due time, trace context or platform position, keeping only the record a move names, and refusing a kernel move. Each scenario then failed on its own assertion on five seeds of five, with that behaviour missing. The commit after these lines puts the built code back byte for byte. They show that each scenario can fail on what it is for, on the same simulator and machine it now passes on. They do not show a run before the code was first written.

These ran on a build workspace, through `ws-run`, so the simulator's record of them is in that workspace's clone, and not in any other checkout's results.

`every_move_is_checked_at_the_position_it_fills` has no line here. S-LOG-01's route is proven, so it needs none, and on this path it failed on its key and not on a position, so a line would claim more than this path shows. Its lines on a position are at the end of this file.

scenario=timer_lands_in_the_commit_that_arms_it seed=0 commit=ad8d89f54399914eff1e1cb78a09f568d7542ae0 assertion=transition 72: made on node 1, Wait at position 0: its move went into a timed status and its commit holds no expiry due 604800000 ms on: it holds []
scenario=spawned_children_land_in_their_parents_commit seed=0 commit=ad8d89f54399914eff1e1cb78a09f568d7542ae0 assertion=transition 86: parent on node 1, AddLines at position 1: its move writes 2 lines beside its order, and its commit holds ["Order parent"]
scenario=commit_time_never_goes_back seed=0 commit=ad8d89f54399914eff1e1cb78a09f568d7542ae0 assertion=transition 101: clocked on node 1, Touch at position 1: its commit time 3000 is before the actor's last, 5000
scenario=commit_holds_the_whole_move seed=0 commit=ad8d89f54399914eff1e1cb78a09f568d7542ae0 assertion=transition 72: whole on node 1, Open at position 0: its commit keeps the key "", which no request sent
scenario=kernel_commit_is_one_append_as_the_platform seed=0 commit=ad8d89f54399914eff1e1cb78a09f568d7542ae0 assertion=transition 88: a commit the kernel makes on its own did not commit: it answered Ok(Refused { reason: CouldNotRun { why: "the kernel commits nothing on its own yet" } })
scenario=a_fire_is_one_append_of_the_whole_move seed=0 commit=ad8d89f54399914eff1e1cb78a09f568d7542ae0 assertion=transition 268: 2 timers were due by now, and the log holds 0 fires

The DST audit of this unit found no bug in the code on main, and found wrong code no scenario here caught: a fire's writes and follow-ons, what a kernel commit holds, a row that does not stay, and a fire decided on an older state. The scenarios for those came after the code, so their red is the second kind too. Each commit below took one behaviour out of `crates/temper-kernel/src/commit.rs`, `dst` failed there on a committed tree, and the commit after its line puts the code back exactly. They show that each scenario can fail on what it is for, on the same simulator and machine it now passes on. They do not show a run before the code was first written. These ran on a build workspace, through `ws-run`, so the simulator's record of them starts in that workspace's clone.

A fire's commit holds none of its follow-ons:

scenario=a_fire_commits_its_writes_and_follow_ons seed=1 commit=51ff0f19b8857ac1165352c6a9243ac71aebeaac assertion=transition 107: fired on node 1, Expired at position 2: its action leaves [ArmTimer { timer: Name("reminder"), at: Time(Time(Int { negative: false, magnitude: [33, 52] })), input: {} }, CancelTimer { timer: Name("deadline") }, Message { action: Name("Told"), to: Id { record: Name("Shipment"), id: OpaqueId("s1") }, input: {}, paths: OutcomePaths { applied: None, failed: None, unknown: None, refused: None } }, Intent { action: Name("Settled"), on: None, input: {} }], and its commit holds []

A fire's commit holds none of its writes:

scenario=a_fire_commits_its_writes_and_follow_ons seed=1 commit=0b2262653c382af25c96dfb268f2e6d920d220da assertion=transition 107: fired on node 1, Expired at position 2: its move wrote 2 records, and its commit holds []

What a fire wrote stays out of the fold:

scenario=a_fire_commits_its_writes_and_follow_ons seed=1 commit=ecaf2a14000593e07fbcbd32fc24c17d6830d2e6 assertion=transition 138: Release on fired should find what the last commit left and refuse: it answered Ok(Applied { position: 3 })

A kernel commit keeps its holder's clock alone:

scenario=a_kernel_commit_holds_its_time_due_and_bundle seed=1 commit=f89bb92c6350a8f6fcafa30bf24745f210efdf4e assertion=transition 117: ledgered on node 1, kernel_commit at position 2: its commit time 3000 is before the actor's last, 5000

A kernel commit names no next due time:

scenario=a_kernel_commit_holds_its_time_due_and_bundle seed=1 commit=94d7c9baf6865e2800212b2b3e54f4e83f94d439 assertion=transition 102: ledgered on node 1, kernel_commit at position 1: its commit says the actor is next due at None, and its log holds {"deadline", "expiry"} armed, the soonest at Some(7000)

A kernel commit blanks its bundle and control position:

scenario=a_kernel_commit_holds_its_time_due_and_bundle seed=1 commit=62ab77521d3345730884e1b88e93e290de22f7aa assertion=transition 102: ledgered on node 1, kernel_commit at position 1: its commit says it ran under ""

The fold reads two rows, so every later move fills the position after them:

scenario=a_row_stays_once_written seed=1 commit=27160dc4ce9fdbba3035bdf2b53042a80c777a31 assertion=transition 116: kept on node 1: position 2 held Hold under the key Caller("kept-2"), and now holds Touch under the key Caller("kept-3")

A fire is decided on the log one row back:

scenario=a_fire_is_checked_at_the_position_it_fills seed=1 commit=09d9822756666bf225fa90c9cdb45b8800e12a15 assertion=transition 107: held on node 1, Expired at position 2: on the state at the position it fills it writes [WrittenRecord { record: Name("Order"), id: OpaqueId("held"), fields: {Name("created"): Time(Time(Int { negative: false, magnitude: [] })), Name("first_line"): Sum { variant: Name("None"), payload: None }, Name("reminded"): Time(Time(Int { negative: false, magnitude: [] })), Name("seen"): Time(Time(Int { negative: false, magnitude: [1, 244] })), Name("seen_then"): Time(Time(Int { negative: false, magnitude: [1, 244] })), Name("status"): Sum { variant: Name("Lapsed"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [13, 172] }))} }, WrittenRecord { record: Name("Line"), id: OpaqueId("4:heldlapse"), fields: {Name("created"): Time(Time(Int { negative: false, magnitude: [13, 172] })), Name("status"): Sum { variant: Name("Fresh"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [13, 172] }))} }], and its commit holds [WrittenRecord { record: Name("Order"), id: OpaqueId("held"), fields: {Name("created"): Time(Time(Int { negative: false, magnitude: [] })), Name("first_line"): Sum { variant: Name("None"), payload: None }, Name("reminded"): Time(Time(Int { negative: false, magnitude: [] })), Name("seen"): Time(Time(Int { negative: false, magnitude: [] })), Name("seen_then"): Time(Time(Int { negative: false, magnitude: [] })), Name("status"): Sum { variant: Name("Lapsed"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [13, 172] }))} }, WrittenRecord { record: Name("Line"), id: OpaqueId("4:heldlapse"), fields: {Name("created"): Time(Time(Int { negative: false, magnitude: [13, 172] })), Name("status"): Sum { variant: Name("Fresh"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [13, 172] }))} }]

## What wrong kernel code passed

Wrong changes that passed every scenario, from `docs/DST-STRENGTH.md`. The commit named below took these out of code that exists: a guard's reading, every rule check, the stamp of a move with no effect, the order of a commit's follow-ons, the whole of a long log, the retries of a timer delivered early, the host's record of a give-up, a blob's size in a row, what the kernel gives an input, the type of a record a read names, the calendar's own refusal, and the door to a scope. Each scenario ran there and failed on its own assertion. The commit after these lines puts the code back byte for byte. So they show that each scenario can fail on what it is for, on the same simulator and machine it now passes on, and not a run before the code was first written. They ran on a build workspace through `ws-run`.

A guard goes unread, so a move past it commits.

scenario=a_move_is_refused_by_what_its_app_declares seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 102: declared on node 1, Deposit at position 1: Deposit of 0 committed past the guard that says "an amount is more than nothing"

No generated rule check runs, so a move that breaks a rule commits.

scenario=a_rule_refuses_what_would_break_it seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 86: ruled on node 1, Withdraw at position 1: it left a balance of -1, under the first rule

A move with no effect leaves its record's updated time as it was.

scenario=a_commit_stamps_each_record_it_writes_once seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 87: stamped on node 1, Note at position 1: it wrote Account stamped updated at Some(Time(Int { negative: false, magnitude: [] })), and its time is Time(Int { negative: false, magnitude: [3, 232] })

A move's follow-ons are stored backwards.

scenario=a_commit_holds_each_follow_on_as_declared seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 86: followed on node 1, ArmAndDrop at position 1: its commit names None next due, and its log's rows leave {Name("payday"): Time(Int { negative: false, magnitude: [7, 208] })} armed

A fold reads one page of its log.

scenario=a_long_log_is_read_whole seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 668: deposit 41 answered position 40, the log's next being 41

A blob's size is lost when a row is read.

scenario=a_row_reads_back_as_it_was_written seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 86: kinds on node 1, Everything at position 1: its effect wrote Blob(Blob { hash: [7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7], size: Bytes(4242) }) on file, and its row holds Some(Blob(Blob { hash: [7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7], size: Bytes(0) }))

What the kernel gives an input is the platform's, not the verified caller's.

scenario=an_action_takes_only_its_closed_input seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 136: Sign on signed should have committed, and answered Ok(Refused { reason: BadInput { why: "InputRefusal { key: \"for_whom\", reason: NoServerValue }" } })

A read finds a record of any type under that id.

scenario=a_read_finds_only_the_record_it_names seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 132: a read of Entry named, which is not there, answered Found { fields: {Name("balance"): Int(Int { negative: false, magnitude: [7] }), Name("created"): Time(Time(Int { negative: false, magnitude: [] })), Name("seen"): Time(Time(Int { negative: false, magnitude: [] })), Name("status"): Sum { variant: Name("Active"), payload: None }, Name("updated"): Time(Time(Int { negative: false, magnitude: [] }))}, reflects: Reflects { actor: "named", position: Some(2) } }, on a log whose last position is 2

A time off the calendar is put down to the effect that read it.

scenario=a_time_off_the_calendar_is_no_effects_fault seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 103: a move off the calendar was refused for EffectCannotApply { effect: Name("year") }, which is no effect's doing

An activation goes on past a name in no scope.

scenario=an_actor_in_no_scope_serves_nothing seed=0 commit=a82e73073753263d0f934f98a478ac49071decaa assertion=transition 113: an app's machine under a name no handle wrote answered 3 moves

## What wrong fires passed

Wrong changes that passed every scenario, from `docs/DST-STRENGTH.md`. The commit named below took these out of code that exists: the trace context a fire takes from its arming, and the order a fold spends a fire's arming and what its move armed. Each scenario ran there and failed on its own assertion. The commit after these lines puts the code back byte for byte. So they show that each scenario can fail on what it is for, on the same simulator and machine it now passes on, and not a run before the code was first written. They ran on a build workspace through `ws-run`.

A fire loses the trace context its arming stored.

scenario=a_fire_takes_what_its_arming_stored seed=0 commit=674acc94851d2c7e79b7805351ac399a9995061a assertion=transition 108: takes on node 1, the fire at position 2: it holds the trace context [], and its arming stored [116, 114, 97, 99, 101, 32, 111, 102, 32, 115, 99, 114, 105, 112, 116, 45, 50]

A fold spends a fire's arming after what its own move armed, so a timer that arms itself fires once.

scenario=a_fire_that_arms_itself_keeps_firing seed=0 commit=674acc94851d2c7e79b7805351ac399a9995061a assertion=transition 347: a timer whose fire arms it, armed 60000 ms ago and due every 2000 ms, has fired 1 times

`answers_hold_under_heavy_load` ran at the commit below with the driver in `temper-sim` put back to unfinished: a client whose attempt fails asks something new instead of asking again under the same key, and `Options::work_between_faults` does nothing. It failed on its floor. The commit after this line puts the driver back.

scenario=answers_hold_under_heavy_load seed=0 commit=7a8496f70b80bb393f054d078a39e9911e7649d8 assertion=over 3 seeds under faults callers were answered 194 times over 3 runs, under its floor of 190 a run: Shown { runs: 3, answered: 194, answered_on_a_repeat: 0, attempts_lost: 4654, receipts: 201, repeats_replayed: 15, restores_checked: 176, killed_in_recovery: 337, harm: 3165, harm_in_recovery: 2492, fires: 0, stops: 499, lease_ms: 40000, transitions: 76088, elapsed_ms: 7357241 }

The builder of messages between actors found that `a_fire_commits_its_writes_and_follow_ons` required every timer set on the actor to be an arming in the log, while a commit that leaves an intent or a message now has the machine's own wake-up `.work` too, which S-WORK-01 says is no timer of the IR's. So it compares declared names now, and the line above for it can no longer count. Its red is the second kind again, since the code is on main. The commit below took the same behaviour out of `crates/temper-kernel/src/commit.rs`, and it failed on the same assertion on all three seeds from 0 to 2. A later commit on that branch puts the code back exactly. It says what the lines above for this scenario say, and no more. This ran on a build workspace, through `ws-run`, so the simulator's record of it starts in that workspace's clone.

scenario=a_fire_commits_its_writes_and_follow_ons seed=0 commit=c677143f174426e142338848178bbe267de87bee assertion=transition 108: fired on node 1, Expired at position 2: its action leaves [ArmTimer { timer: Name("reminder"), at: Time(Time(Int { negative: false, magnitude: [33, 52] })), input: {} }, CancelTimer { timer: Name("deadline") }, Message { action: Name("Told"), to: Id { record: Name("Shipment"), id: OpaqueId("s1") }, input: {}, paths: OutcomePaths { applied: None, failed: None, unknown: None, refused: None } }, Intent { action: Name("Settled"), on: None, input: {} }], and its commit holds []

## A repeat and a failure's sentence

Wrong changes that passed every scenario, from `docs/DST-STRENGTH.md`. The commit named below had a repeat's params leave out the record they are for, and gave the store's failure the runtime's sentence. Each scenario ran there and failed on its own assertion. The commit after these lines puts the code back byte for byte. So they show that each scenario can fail on what it is for, and not a run before the code was first written. They ran on a build workspace through `ws-run`.

A repeat's params leave out the record they are for, so one key on another record reads as a repeat.

scenario=a_repeat_must_ask_what_its_first_asked seed=0 commit=245c02bea957d940a0e57e483a6eba54fb28b4db assertion=transition 130: one key on another record answered Replayed { position: 3 }, and the first it holds is at 3

The store's failure says the runtime's sentence.

scenario=a_failure_says_its_own_sentence seed=0 commit=245c02bea957d940a0e57e483a6eba54fb28b4db assertion=transition 52: Store says "the runtime could not answer", which names no store

## Under the door

These four add actions to the books' app, and now give those actions `books::everyone_moves`' permits, so they run under a real default deny and each asserts what it did. Editing a scenario needs a new red, so the commit named below took out what each tests, on a tree with no door and main merged in. Each failed on its own assertion. The commit after these lines puts the code back byte for byte.

A time off the calendar is put down to the effect that read it.

scenario=a_time_off_the_calendar_is_no_effects_fault seed=0 commit=f31ef6bdf38cab301895718f9d97637412760852 assertion=transition 105: a move off the calendar was refused for EffectCannotApply { effect: Name("year") }, which is no effect's doing

What the kernel gives an input is the platform's, not the verified caller's.

scenario=an_action_takes_only_its_closed_input seed=0 commit=f31ef6bdf38cab301895718f9d97637412760852 assertion=transition 138: Sign on signed should have committed, and answered Ok(Refused { reason: BadInput { why: "InputRefusal { key: \"for_whom\", reason: NoServerValue }" } })

A blob's size is lost when a row is read.

scenario=a_row_reads_back_as_it_was_written seed=0 commit=f31ef6bdf38cab301895718f9d97637412760852 assertion=transition 88: kinds on node 1, Everything at position 1: its effect wrote Blob(Blob { hash: [7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7], size: Bytes(4242) }) on file, and its row holds Some(Blob(Blob { hash: [7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7], size: Bytes(0) }))

A fold spends a fire's arming after what its own move armed, so a timer that arms itself fires once.

scenario=a_fire_that_arms_itself_keeps_firing seed=0 commit=f31ef6bdf38cab301895718f9d97637412760852 assertion=transition 349: a timer whose fire arms it, armed 60000 ms ago and due every 2000 ms, has fired 1 times

`answers_hold_under_heavy_load` again at the commit below, once it also held each order's real log, read by a look that a check let go, and with the driver put back to unfinished as before. It failed on its floor. A later commit puts the driver back.

scenario=answers_hold_under_heavy_load seed=0 commit=3dd5cb99e8857aec5f36995b6318911e8ee43b4f assertion=over 3 seeds under faults callers were answered 146 times over 3 runs, under its floor of 190 a run: Shown { runs: 3, answered: 146, answered_on_a_repeat: 0, attempts_lost: 4777, receipts: 148, repeats_replayed: 4, restores_checked: 196, killed_in_recovery: 302, harm: 3456, harm_in_recovery: 2759, fires: 0, give_ups: 0, ended_with_nothing_asking: 0, chosen_deliveries: 0, real_rows: 187, longest_real_log: 11, stops: 515, lease_ms: 40000, transitions: 77274, elapsed_ms: 7872010 }

## Under the door, on this main

Main's merge changed `crates/temper-scenarios/src/heavy.rs`, so the lines at `f31ef6bd` stop counting. These ran as they stand at the commit below, where no machine has a door and a machine with none moves nothing, on seed 1, through `ws-run`.

scenario=a_fire_that_arms_itself_keeps_firing seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 76: Open on keeps should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=a_row_reads_back_as_it_was_written seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 76: Open on kinds should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=a_time_off_the_calendar_is_no_effects_fault seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 76: Open on dated should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=an_action_takes_only_its_closed_input seed=1 commit=7f1576e9b4e0fddf9f8b130e58358502bc9e8401 assertion=transition 76: Open on signed should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })

The builder of messages between actors found that `a_rule_refuses_what_would_break_it` took the first commit caused by `Tell` for its fire. `Tell` leaves a `Settle` intent too, and now that intents are delivered, that intent's commit runs first and is caused by the same position. So the scenario looks for the commit caused by `Tell` that holds a fire now, and the lines above for it can no longer count. A commit caused by `Tell` that holds no fire was never what it asks about, and a fire that names no rule, writes a record or leaves its arming still fails on the same assertion. Its red is the second kind again, since the code is on main. The commit below drops a refused fire's refusal in `crates/temper-kernel/src/commit.rs`, on a branch from the last commit before that machine, and the scenario failed on that assertion on all three seeds from 0 to 2. A later commit on that branch puts the code back exactly. It says what the lines above for this scenario say, and no more. This ran on a build workspace, through `ws-run`, so the simulator's record of it starts in that workspace's clone.

scenario=a_rule_refuses_what_would_break_it seed=0 commit=10b5c801ccad54c18bbc27e8c457ca8d9f5b487d assertion=transition 274: a fire that would break a rule committed CommitRecord { position: 10, action: Name("Mature"), cause: Move(TimerFire), principal: Principal { kind: AgentForPerson, id: OpaqueId("agent-1"), acting_for: Some(OpaqueId("person-1")), agent_kind: None }, commit_time: Time(Int { negative: false, magnitude: [15, 160] }), written: [], key: Kernel([231, 18, 165, 100, 20, 160, 149, 195, 79, 98, 64, 112, 51, 72, 164, 213, 33, 44, 86, 9, 175, 107, 107, 169, 35, 15, 67, 189, 243, 236, 92, 199]), params_digest: [], bundle: "bundle-of-books", control_position: 11, platform_positions: [], follow_ons: [], follow_on_keys: [], next_due: None, trace_context: [116, 114, 97, 99, 101, 32, 111, 102, 32, 115, 99, 114, 105, 112, 116, 45, 49, 52], refused: None, fired: Some(Name("payday")), caused_by: Some(9), asked_effects: [], effect_journal: [] }

What a guard says, at a commit that takes its behaviour out: a quotient takes its dividend's sign. The next commit but one puts it back.

scenario=a_guard_means_what_it_says seed=1 commit=d2dd0d4b79b3abab41765c2afd59c8ab6ce95e79 assertion=transition 118: DivideDivisorNegative by ann must end as Holds, and it answered Refused { reason: Guard { sentence: Sentence("says no") } }

Under a real default deny, `a_guard_means_what_it_says` now gives its app the permits its callers need, and asserts what it did. The other four passed before their last red lines reached the first parent, so each took a line of comment and a new red. Here no host hands a machine its door, so no move commits, on seed 1, through `ws-run`.

scenario=a_guard_means_what_it_says seed=1 commit=af45c51e1437b7eaed0bf7b3fefbf77b2810df1c assertion=transition 84: DivideDown by ann must end as Holds, and it answered Refused { reason: NoSuchRecord }
scenario=a_fire_that_arms_itself_keeps_firing seed=1 commit=af45c51e1437b7eaed0bf7b3fefbf77b2810df1c assertion=transition 76: Open on keeps should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=a_row_reads_back_as_it_was_written seed=1 commit=af45c51e1437b7eaed0bf7b3fefbf77b2810df1c assertion=transition 76: Open on kinds should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=a_time_off_the_calendar_is_no_effects_fault seed=1 commit=af45c51e1437b7eaed0bf7b3fefbf77b2810df1c assertion=transition 76: Open on dated should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=an_action_takes_only_its_closed_input seed=1 commit=af45c51e1437b7eaed0bf7b3fefbf77b2810df1c assertion=transition 76: Open on signed should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=a_commit_holds_each_follow_on_as_declared seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: Open on followed should have committed, and answered Ok(Refused { reason: NoKey })
scenario=a_commit_stamps_each_record_it_writes_once seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: Open on stamped should have committed, and answered Ok(Refused { reason: NoKey })
scenario=a_guard_means_what_it_says seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 84: DivideDown by ann must end as Holds, and it answered Refused { reason: NoKey }
scenario=a_move_is_refused_by_what_its_app_declares seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: Deposit was refused for NoKey, and what stops it is NoSuchRecord
scenario=a_read_finds_only_the_record_it_names seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: Open on named should have committed, and answered Ok(Refused { reason: NoKey })
scenario=a_repeat_must_ask_what_its_first_asked seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: Open on keyed should have committed, and answered Ok(Refused { reason: NoKey })
scenario=a_row_reads_back_as_it_was_written seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: Open on kinds should have committed, and answered Ok(Refused { reason: NoKey })
scenario=a_rule_refuses_what_would_break_it seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: Open on ruled should have committed, and answered Ok(Refused { reason: NoKey })
scenario=an_action_takes_only_its_closed_input seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=transition 76: Open on signed should have committed, and answered Ok(Refused { reason: NoKey })

## A grant in a box

`FollowOn::Grant` holds its change in a box, because each id now says where its last child part stands, which took the follow-on past what clippy lets it hold inline. `a_row_reads_back_as_it_was_written` builds one, so its file changed by that one call. It ran with a commit's follow-ons left out, and failed on its own assertion.

scenario=a_row_reads_back_as_it_was_written seed=0 commit=2a7cd75a2af947c2f79339fab84ba8f9c710a8a7 assertion=transition 97: kinds on node 1, Everything at position 1: its action declares [Message { action: Name("Told"), to: Id { record: Name("Audit"), id: OpaqueId(the-audit, 9) }, input: {Name("amount"): Int(Int { negative: false, magnitude: [21] })}, paths: OutcomePaths { applied: Some(Name("HeardOne")), failed: None, unknown: Some(Name("UnsureOne")), refused: Some(Name("TurnedOne")) } }, Intent { action: Name("Settle"), on: None, input: {Name("amount"): Int(Int { negative: false, magnitude: [21] })} }, ToOtherApp { alias: Name("elsewhere"), action: Name("Noted"), foreign_id: Some(ForeignId { alias: Name("elsewhere"), id: OpaqueId(their-id, 8) }), input: {Name("amount"): Int(Int { negative: false, magnitude: [21] })}, paths: OutcomePaths { applied: Some(Name("HeardTwo")), failed: None, unknown: Some(Name("UnsureTwo")), refused: Some(Name("TurnedTwo")) } }, ToOtherApp { alias: Name("elsewhere"), action: Name("Begun"), foreign_id: None, input: {Name("amount"): Int(Int { negative: false, magnitude: [21] })}, paths: OutcomePaths { applied: Some(Name("HeardThree")), failed: None, unknown: Some(Name("UnsureThree")), refused: Some(Name("TurnedThree")) } }, OutsideCall { destination: Name("a_destination"), request: Text(a scope), paths: OutcomePaths { applied: Some(Name("HeardFour")), failed: None, unknown: Some(Name("UnsureFour")), refused: Some(Name("TurnedFour")) } }, ModuleCall { module: Name("a_module"), input: Int(Int { negative: false, magnitude: [21] }), paths: OutcomePaths { applied: Some(Name("HeardFive")), failed: None, unknown: Some(Name("UnsureFive")), refused: Some(Name("TurnedFive")) } }, Grant { gives: true, holder: User(OpaqueId(person-4, 8)), what: Group(GroupRef(Name("a_group"))), scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: false, holder: User(OpaqueId(person-4, 8)), what: Role(RoleRef(Name("a_role"))), scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: true, holder: User(OpaqueId(person-4, 8)), what: ConsequenceClass(Name("a_class")), scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: false, holder: User(OpaqueId(person-4, 8)), what: KeyUse { module: Name("a_module"), destination: Name("a_destination") }, scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: true, holder: User(OpaqueId(person-4, 8)), what: Ownership, scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: false, holder: User(OpaqueId(person-4, 8)), what: Approver, scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }], and its row holds []
Merging main's S-IR-03 changed the files of three of these, for the type, beside the door's permits, so each needs a new red. Here again no host hands a machine its door, on seed 1, through `ws-run`.

scenario=a_guard_means_what_it_says seed=1 commit=3a1319fbda57714e878afcf0fa847c87c890f144 assertion=transition 84: DivideDown by ann must end as Holds, and it answered Refused { reason: NoSuchRecord }
scenario=a_row_reads_back_as_it_was_written seed=1 commit=3a1319fbda57714e878afcf0fa847c87c890f144 assertion=transition 76: Open on kinds should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })
scenario=an_action_takes_only_its_closed_input seed=1 commit=3a1319fbda57714e878afcf0fa847c87c890f144 assertion=transition 76: Open on signed should have committed, and answered Ok(Refused { reason: EngineError { why: "no host has handed this machine a policy door" } })

## A grant in a box, on the door's file

The door changed this scenario's file for the IR's types while the box above was on its way, so the merged file was seen by neither red. It ran once more with a commit's follow-ons left out, and failed on its own assertion.

scenario=a_row_reads_back_as_it_was_written seed=1 commit=620c0fb5527bfad552be65499297a0cb211a52f6 assertion=transition 94: kinds on node 1, Everything at position 1: its action declares [Message { action: Name("Told"), to: Id { record: Name("Audit"), id: OpaqueId(the-audit, 9) }, input: {Name("amount"): Int(Int { negative: false, magnitude: [21] })}, paths: OutcomePaths { applied: Some(Name("HeardOne")), failed: None, unknown: Some(Name("UnsureOne")), refused: Some(Name("TurnedOne")) } }, Intent { action: Name("Settle"), on: None, input: {Name("amount"): Int(Int { negative: false, magnitude: [21] })} }, ToOtherApp { alias: Name("elsewhere"), action: Name("Noted"), foreign_id: Some(ForeignId { alias: Name("elsewhere"), id: OpaqueId(their-id, 8) }), input: {Name("amount"): Int(Int { negative: false, magnitude: [21] })}, paths: OutcomePaths { applied: Some(Name("HeardTwo")), failed: None, unknown: Some(Name("UnsureTwo")), refused: Some(Name("TurnedTwo")) } }, ToOtherApp { alias: Name("elsewhere"), action: Name("Begun"), foreign_id: None, input: {Name("amount"): Int(Int { negative: false, magnitude: [21] })}, paths: OutcomePaths { applied: Some(Name("HeardThree")), failed: None, unknown: Some(Name("UnsureThree")), refused: Some(Name("TurnedThree")) } }, OutsideCall { destination: Name("a_destination"), request: Text(a scope), paths: OutcomePaths { applied: Some(Name("HeardFour")), failed: None, unknown: Some(Name("UnsureFour")), refused: Some(Name("TurnedFour")) } }, ModuleCall { module: Name("a_module"), input: Int(Int { negative: false, magnitude: [21] }), paths: OutcomePaths { applied: Some(Name("HeardFive")), failed: None, unknown: Some(Name("UnsureFive")), refused: Some(Name("TurnedFive")) } }, Grant { gives: true, holder: User(OpaqueId(person-4, 8)), what: Group(GroupRef(Name("a_group"))), scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: false, holder: User(OpaqueId(person-4, 8)), what: Role(RoleRef(Name("a_role"))), scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: true, holder: User(OpaqueId(person-4, 8)), what: ConsequenceClass(Name("a_class")), scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: false, holder: User(OpaqueId(person-4, 8)), what: KeyUse { module: Name("a_module"), destination: Name("a_destination") }, scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: true, holder: User(OpaqueId(person-4, 8)), what: Ownership, scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }, Grant { gives: false, holder: User(OpaqueId(person-4, 8)), what: Approver, scope: Some(Text(a scope)), expiry: Some(Time(Time(Int { negative: false, magnitude: [1, 163, 24, 92, 80, 0] }))), budget: Some(Int(Int { negative: false, magnitude: [21] })), paths: OutcomePaths { applied: Some(Name("HeardSix")), failed: None, unknown: Some(Name("UnsureSix")), refused: Some(Name("TurnedSix")) } }], and its row holds []

`answers_hold_under_heavy_load` runs with 4 times the bucket's ceiling, more steps and more last asks, since seeds 114 and 115 fell short of its floors by chance and a floor doesn't move for that. Its file changed, so it ran again at the commit below, with `Options::bucket_ceiling` doing nothing and the driver unfinished, and failed on its floor. The next commit but one puts them back.

scenario=answers_hold_under_heavy_load seed=0 commit=141ddbbeba769fc61dab1fc3d7f7d98c7b72a3c2 assertion=over 3 seeds under faults callers were answered 158 times over 3 runs, under its floor of 190 a run: Shown { runs: 3, answered: 158, answered_on_a_repeat: 0, attempts_lost: 5679, receipts: 216, repeats_replayed: 8, restores_checked: 206, killed_in_recovery: 368, harm: 3720, harm_in_recovery: 2974, fires: 0, give_ups: 0, ended_with_nothing_asking: 0, chosen_deliveries: 0, real_rows: 274, longest_real_log: 15, stops: 579, lease_ms: 40000, transitions: 90516, elapsed_ms: 9246643 }

## It sends traceparents of its own

A trace context that is no traceparent is ignored now, as W3C says, so this sends real ones and is seen failing again on what it holds: e0409eaee has a commit hold a traceparent as nothing, and the next commit puts it back.

scenario=commit_holds_the_whole_move seed=0 commit=e0409eaeefa6468a9f1d08ee05b559e85e93fab7 assertion=transition 74: whole on node 1, Open at position 0: its commit does not hold its trace context
scenario=commit_holds_the_whole_move seed=1 commit=e0409eaeefa6468a9f1d08ee05b559e85e93fab7 assertion=transition 74: whole on node 1, Open at position 0: its commit does not hold its trace context
scenario=commit_holds_the_whole_move seed=2 commit=e0409eaeefa6468a9f1d08ee05b559e85e93fab7 assertion=transition 76: whole on node 1, Open at position 0: its commit does not hold its trace context

## A frame arriving twice, back in the seed's faults

`books.rs` left `MessageDuplicated` out of the seed's faults for DST findings 19 and 20, and since d58fcf1e and 67924c51 a copy of a frame its node has read runs nothing, so the nine scenarios that run on its `under_faults` (`a_commit_stamps_each_record_it_writes_once`, `a_commit_holds_each_follow_on_as_declared`, `an_action_takes_only_its_closed_input`, `a_fire_takes_what_its_arming_stored`, `a_row_reads_back_as_it_was_written`, `a_move_is_refused_by_what_its_app_declares`, `a_rule_refuses_what_would_break_it`, `a_fire_that_arms_itself_keeps_firing`, `a_long_log_is_read_whole`) now take every fault `Options::default` draws. With the copy check taken out of `Messaging::arrived` at 34a1d899, none of them failed on seeds 0 to 29, nor `a_commit_holds_each_follow_on_as_declared` on seeds 30 to 199, so there is no line for them here: they now draw the fault, and nothing here says they catch a copy that runs. `confirmed-outcomes`' `RED.md` has the lines that do.

## A child's id as the wire writes it

Each of these wrote a child's id down as `<length>:<parent><own>`. Each now says `<parent>.<own>`, SPEC's form, with the step still writing the old one.

scenario=a_repeat_must_ask_what_its_first_asked seed=1 commit=0dfb80024d3bca665ea066eb8b13140a92abacfc assertion=transition 118: a move on a child should have committed
scenario=a_read_finds_only_the_record_it_names seed=1 commit=0dfb80024d3bca665ea066eb8b13140a92abacfc assertion=transition 126: a read of Entry named.p answered Absent { reflects: Reflects { actor: "named", position: Some(2) } }
scenario=a_commit_holds_each_follow_on_as_declared seed=1 commit=0dfb80024d3bca665ea066eb8b13140a92abacfc assertion=transition 169: followed on node 1, Tell at position 5: its commit holds [Message { action: Name("Told"), to: Id { record: Name("Audit"), id: OpaqueId(the-audit, 9) }, input: {Name("amount"): Int(Int { negative: false, magnitude: [7] }), Name("by"): User(OpaqueId(person-1, 8))}, paths: OutcomePaths { applied: Some(Name("Heard")), failed: Some(Name("Unheard")), unknown: Some(Name("Unsure")), refused: Some(Name("Turned")) } }, Intent { action: Name("Settle"), on: Some((Name("Entry"), Id { record: Name("Entry"), id: OpaqueId(8:followedp, 11) })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }, ArmTimer { timer: Name("payday"), at: Time(Time(Int { negative: false, magnitude: [23, 112] })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }] and its action declares [Message { action: Name("Told"), to: Id { record: Name("Audit"), id: OpaqueId(the-audit, 9) }, input: {Name("amount"): Int(Int { negative: false, magnitude: [7] }), Name("by"): User(OpaqueId(person-1, 8))}, paths: OutcomePaths { applied: Some(Name("Heard")), failed: Some(Name("Unheard")), unknown: Some(Name("Unsure")), refused: Some(Name("Turned")) } }, Intent { action: Name("Settle"), on: Some((Name("Entry"), Id { record: Name("Entry"), id: OpaqueId(followed.p, 8) })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }, ArmTimer { timer: Name("payday"), at: Time(Time(Int { negative: false, magnitude: [23, 112] })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }]

Again on main's code at a later merge, with nothing of this work's under `crates/`, so the red is the one just before its green.

scenario=a_repeat_must_ask_what_its_first_asked seed=1 commit=68ed0021e2d7d1165d475186192365cca233d62d assertion=transition 118: a move on a child should have committed
scenario=a_read_finds_only_the_record_it_names seed=1 commit=68ed0021e2d7d1165d475186192365cca233d62d assertion=transition 126: a read of Entry named.p answered Absent { reflects: Reflects { actor: "named", position: Some(2) } }
scenario=a_commit_holds_each_follow_on_as_declared seed=1 commit=68ed0021e2d7d1165d475186192365cca233d62d assertion=transition 169: followed on node 1, Tell at position 5: its commit holds [Message { action: Name("Told"), to: Id { record: Name("Audit"), id: OpaqueId(the-audit, 9) }, input: {Name("amount"): Int(Int { negative: false, magnitude: [7] }), Name("by"): User(OpaqueId(person-1, 8))}, paths: OutcomePaths { applied: Some(Name("Heard")), failed: Some(Name("Unheard")), unknown: Some(Name("Unsure")), refused: Some(Name("Turned")) } }, Intent { action: Name("Settle"), on: Some((Name("Entry"), Id { record: Name("Entry"), id: OpaqueId(8:followedp, 11) })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }, ArmTimer { timer: Name("payday"), at: Time(Time(Int { negative: false, magnitude: [23, 112] })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }] and its action declares [Message { action: Name("Told"), to: Id { record: Name("Audit"), id: OpaqueId(the-audit, 9) }, input: {Name("amount"): Int(Int { negative: false, magnitude: [7] }), Name("by"): User(OpaqueId(person-1, 8))}, paths: OutcomePaths { applied: Some(Name("Heard")), failed: Some(Name("Unheard")), unknown: Some(Name("Unsure")), refused: Some(Name("Turned")) } }, Intent { action: Name("Settle"), on: Some((Name("Entry"), Id { record: Name("Entry"), id: OpaqueId(followed.p, 8) })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }, ArmTimer { timer: Name("payday"), at: Time(Time(Int { negative: false, magnitude: [23, 112] })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }]

Again at a later merge, where main had changed shared files of the scenarios crate and, for read-door, this scenario's own file: the scenarios as they stand, over main's code with nothing of this work's under `crates/`.

scenario=a_repeat_must_ask_what_its_first_asked seed=1 commit=9071e878aeaa5ece7d3caad0099a5ba283029a59 assertion=transition 118: a move on a child should have committed
scenario=a_read_finds_only_the_record_it_names seed=1 commit=9071e878aeaa5ece7d3caad0099a5ba283029a59 assertion=transition 126: a read of Entry named.p answered Absent { reflects: Reflects { actor: "named", position: Some(2) } }
scenario=a_commit_holds_each_follow_on_as_declared seed=1 commit=9071e878aeaa5ece7d3caad0099a5ba283029a59 assertion=transition 169: followed on node 1, Tell at position 5: its commit holds [Message { action: Name("Told"), to: Id { record: Name("Audit"), id: OpaqueId(the-audit, 9) }, input: {Name("amount"): Int(Int { negative: false, magnitude: [7] }), Name("by"): User(OpaqueId(person-1, 8))}, paths: OutcomePaths { applied: Some(Name("Heard")), failed: Some(Name("Unheard")), unknown: Some(Name("Unsure")), refused: Some(Name("Turned")) } }, Intent { action: Name("Settle"), on: Some((Name("Entry"), Id { record: Name("Entry"), id: OpaqueId(8:followedp, 11) })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }, ArmTimer { timer: Name("payday"), at: Time(Time(Int { negative: false, magnitude: [23, 112] })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }] and its action declares [Message { action: Name("Told"), to: Id { record: Name("Audit"), id: OpaqueId(the-audit, 9) }, input: {Name("amount"): Int(Int { negative: false, magnitude: [7] }), Name("by"): User(OpaqueId(person-1, 8))}, paths: OutcomePaths { applied: Some(Name("Heard")), failed: Some(Name("Unheard")), unknown: Some(Name("Unsure")), refused: Some(Name("Turned")) } }, Intent { action: Name("Settle"), on: Some((Name("Entry"), Id { record: Name("Entry"), id: OpaqueId(followed.p, 8) })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }, ArmTimer { timer: Name("payday"), at: Time(Time(Int { negative: false, magnitude: [23, 112] })), input: {Name("amount"): Int(Int { negative: false, magnitude: [7] })} }]

## Its script sends traceparents

A trace context that is no traceparent is ignored since abd68cad7, so its script sends real ones (ca8b14097) and is seen failing again on what it is about: 801ea359e has a commit hold a traceparent as nothing, and the next commit puts it back.

scenario=a_fire_takes_what_its_arming_stored seed=0 commit=801ea359ef05c4ac7b9d126918f1f4edb3846409 assertion=transition 128: a fire ran as Principal { kind: AgentForPerson, id: OpaqueId(agent-1, 7), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None } with the trace [], armed by Principal { kind: AgentForPerson, id: OpaqueId(agent-1, 7), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None } with [48, 48, 45, 102, 49, 102, 98, 97, 50, 98, 50, 102, 52, 53, 102, 51, 48, 99, 52, 52, 48, 101, 53, 98, 52, 55, 50, 48, 98, 56, 97, 54, 56, 101, 50, 45, 101, 50, 51, 49, 97, 52, 49, 97, 51, 54, 98, 57, 97, 52, 53, 99, 45, 48, 49]
scenario=a_fire_takes_what_its_arming_stored seed=1 commit=801ea359ef05c4ac7b9d126918f1f4edb3846409 assertion=transition 128: a fire ran as Principal { kind: AgentForPerson, id: OpaqueId(agent-1, 7), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None } with the trace [], armed by Principal { kind: AgentForPerson, id: OpaqueId(agent-1, 7), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None } with [48, 48, 45, 102, 49, 102, 98, 97, 50, 98, 50, 102, 52, 53, 102, 51, 48, 99, 52, 52, 48, 101, 53, 98, 52, 55, 50, 48, 98, 56, 97, 54, 56, 101, 50, 45, 101, 50, 51, 49, 97, 52, 49, 97, 51, 54, 98, 57, 97, 52, 53, 99, 45, 48, 49]
scenario=a_fire_takes_what_its_arming_stored seed=2 commit=801ea359ef05c4ac7b9d126918f1f4edb3846409 assertion=transition 133: a fire ran as Principal { kind: AgentForPerson, id: OpaqueId(agent-1, 7), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None } with the trace [], armed by Principal { kind: AgentForPerson, id: OpaqueId(agent-1, 7), acting_for: Some(OpaqueId(person-1, 8)), agent_kind: None } with [48, 48, 45, 102, 49, 102, 98, 97, 50, 98, 50, 102, 52, 53, 102, 51, 48, 99, 52, 52, 48, 101, 53, 98, 52, 55, 50, 48, 98, 56, 97, 54, 56, 101, 50, 45, 101, 50, 51, 49, 97, 52, 49, 97, 51, 54, 98, 57, 97, 52, 53, 99, 45, 48, 49]

## every_move_is_checked_at_the_position_it_fills, red on a position

Two commits took the kernel's checking at the position away. At 2d4ef0a7, `plants/S-LOG-01/the-fold-reads-two-rows.patch` was in, and this scenario passed seeds 0, 1 and 2, on traces other than the clean tree's. That fold writes over a row that already stands, so each commit left in the log was decided on exactly the rows before it, which is what this scenario holds; `a_row_stays_once_written` sees that one. At the commit below, a caller's move was decided on the log one row back and committed at the tip, as `plants/S-LOG-01/a-fire-is-decided-one-row-back.patch` does for a fire, and every seed of 0 to 15 failed. The commit after it puts the kernel back exactly.

scenario=every_move_is_checked_at_the_position_it_fills seed=0 commit=e6ab63b6b21ced53391c92d59a66a2dd6f309491 assertion=transition 90: a move into the status its own move left did not commit: it answered Ok(Refused { reason: NoSuchRecord })
scenario=every_move_is_checked_at_the_position_it_fills seed=1 commit=e6ab63b6b21ced53391c92d59a66a2dd6f309491 assertion=transition 90: a move into the status its own move left did not commit: it answered Ok(Refused { reason: NoSuchRecord })
scenario=every_move_is_checked_at_the_position_it_fills seed=2 commit=e6ab63b6b21ced53391c92d59a66a2dd6f309491 assertion=transition 92: a move into the status its own move left did not commit: it answered Ok(Refused { reason: NoSuchRecord })

## Asked as a node's door asks (DST-FINDINGS 110)

Every send now goes to the actor the door names for its receiver's type and id, `<Set>-<id>`, as on a node (`work/lang-names`, 2fd0cacbc, DST-FINDINGS 110). These two asked each order by its id alone and read the shipment's log under its id alone, so the shipment's actor was one nothing expected. Each now asks each order as a node's door does and names each actor as the door does, through the kernel's `name_at_the_door`, in its own file, since `books.rs` doesn't change and `orders.rs` and `fires.rs` didn't need to. No assertion changed its point. `a_fire_takes_what_its_arming_stored` is not among them: it passes with the fix as it stands (seed 0 at 31d97d5cc). It failed at 2fd0cacbc only because that tree held its file from before ca8b14097. So a scenario asked that way passes before the fix too: there a sender the door named already sent to the door's name. Each red is at the commit below, which takes the door's naming out of `name_to_send_to` for that one commit, as it was before 7f4f1a651, so every send goes to its receiver's id alone. Each failed there on its own assertion on seeds 0, 1 and 2, through `ws-run`. Two commits later the line is back byte for byte.

scenario=commit_holds_the_whole_move seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 143: s1 on node 1, Told at position 0: its commit wrote a record of another actor: ["Shipment s1"]
scenario=commit_holds_the_whole_move seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 143: s1 on node 1, Told at position 0: its commit wrote a record of another actor: ["Shipment s1"]
scenario=commit_holds_the_whole_move seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 145: s1 on node 1, Told at position 0: its commit wrote a record of another actor: ["Shipment s1"]
scenario=a_fire_is_checked_at_the_position_it_fills seed=0 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 163: s1 on node 1, Told at position 0: no record this run asks or tells is named s1 at the door
scenario=a_fire_is_checked_at_the_position_it_fills seed=1 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 163: s1 on node 1, Told at position 0: no record this run asks or tells is named s1 at the door
scenario=a_fire_is_checked_at_the_position_it_fills seed=2 commit=62be959b2b4650b8d72f4a08e90f66727e17bf38 assertion=transition 177: s1 on node 1, Told at position 0: no record this run asks or tells is named s1 at the door

Stream D's restorer r3 (decision 183) put back four loosenings the history audit found with no words of Sesh's (scratchpad/history/loosenings.md rows 13, 14, 37 and 75): `a_fire_is_one_append_of_the_whole_move` passes 5 s once for the fires it waits on and holds the timers set beside a log equal to those the log holds armed, `answers_hold_under_heavy_load` runs 24,000 steps with 64 asks made again, and `a_fire_commits_its_writes_and_follow_ons` passes over only the kernel's own wake-up among the timers set; each ran at the commit below with thirteen plants applied together (plant writer p1's two, plant writer p9's nine, and two of the repo's; the commit's message lists them), and the first failed on plant writer p1's `S-COMMIT-01--a-fire-reads-its-arming-and-leaves-it.patch`, the second on plant writer p9's `S-WORK-03--restarted-node-never-elects.patch` (a node's core rule on scanner election) and the third on the repo's `plants/S-COMMIT-01/a-fire-holds-none-of-its-follow-ons.patch`, and the commit after these lines takes every plant out, production back to 8c72881f6 byte for byte.

scenario=a_fire_is_one_append_of_the_whole_move seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 111: fired on node 1, Reminded at position 3: its commit says the actor is next due at Some(2000), and its log holds armed []
scenario=a_fire_is_one_append_of_the_whole_move seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 115: fired on node 1, Reminded at position 3: its commit says the actor is next due at Some(2000), and its log holds armed []
scenario=a_fire_is_one_append_of_the_whole_move seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 117: fired on node 1, Reminded at position 3: its commit says the actor is next due at Some(2000), and its log holds armed []
scenario=answers_hold_under_heavy_load seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=seed 0, transition 238: node 2 broke a core rule: elect is true, with next read None
scenario=answers_hold_under_heavy_load seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=seed 1, transition 376: node 2 broke a core rule: elect is true, with next read None
scenario=answers_hold_under_heavy_load seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=seed 2, transition 588: node 1 broke a core rule: elect is true, with next read None
scenario=a_fire_commits_its_writes_and_follow_ons seed=0 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 112: fired on node 1, Expired at position 2: its action leaves [ArmTimer { timer: Name("reminder"), at: Time(Time(Int { negative: false, magnitude: [29, 76] })), input: {} }, CancelTimer { timer: Name("deadline") }, Message { action: Name("Told"), to: Id { record: Name("Shipment"), id: OpaqueId(s1, 2) }, input: {}, paths: OutcomePaths { applied: None, failed: None, unknown: None, refused: None } }, Intent { action: Name("Settled"), on: None, input: {} }], and its commit holds []
scenario=a_fire_commits_its_writes_and_follow_ons seed=1 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 121: fired on node 1, Expired at position 2: its action leaves [ArmTimer { timer: Name("reminder"), at: Time(Time(Int { negative: false, magnitude: [29, 76] })), input: {} }, CancelTimer { timer: Name("deadline") }, Message { action: Name("Told"), to: Id { record: Name("Shipment"), id: OpaqueId(s1, 2) }, input: {}, paths: OutcomePaths { applied: None, failed: None, unknown: None, refused: None } }, Intent { action: Name("Settled"), on: None, input: {} }], and its commit holds []
scenario=a_fire_commits_its_writes_and_follow_ons seed=2 commit=9617eaacaddbf001136594a7bcbdb04d5df1efd2 assertion=transition 113: fired on node 1, Expired at position 2: its action leaves [ArmTimer { timer: Name("reminder"), at: Time(Time(Int { negative: false, magnitude: [29, 76] })), input: {} }, CancelTimer { timer: Name("deadline") }, Message { action: Name("Told"), to: Id { record: Name("Shipment"), id: OpaqueId(s1, 2) }, input: {}, paths: OutcomePaths { applied: None, failed: None, unknown: None, refused: None } }, Intent { action: Name("Settled"), on: None, input: {} }], and its commit holds []

History row 37 did not land with this batch: answers_hold_under_heavy_load stays at main's text (28,000 steps, 128 asks again), and the three red lines above for it at 9617eaaca do not count. Its rule-11 review held the restored values as narrowing the faulted run; the row waits for Sesh in run/held-for-sesh.md.

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `a_fire_commits_its_writes_and_follow_ons` seeds 0,1,2: "1 timers were due by now, and the logs hold 0 fires". Cause: a timer promise under faults in waits (F: reproduce and triage).
- `a_fire_is_checked_at_the_position_it_fills` seeds 0,1: "1 timers were due by now, and the logs hold 0 fires". Cause: a timer promise under faults in waits (F: reproduce and triage).
- `a_fire_is_one_append_of_the_whole_move` seeds 0: "2 timers were due by now, and the log holds 0 fires". Cause: a timer promise under faults in waits (F: reproduce and triage).
- `a_fire_takes_what_its_arming_stored` seeds 0: "node 1 has no log of takes to read". Cause: under faults in waits (F: reproduce and triage).
- `a_fire_that_arms_itself_keeps_firing` seeds 0,1,2: "node 1 has no log of keeps to read". Cause: under faults in waits (F: reproduce and triage).
- `a_kernel_commit_holds_its_time_due_and_bundle` seeds 0,2: "ledgered was asked from node 1 and said NeverRan(NoConnectio". Cause: a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps) (seeds 0); under faults in waits (F: reproduce and triage) (seeds 2).
- `a_rule_refuses_what_would_break_it` seeds 0: "node 1 has no log of ruled to read". Cause: under faults in waits (F: reproduce and triage).
- `commit_time_never_goes_back` seeds 0: "clocked was asked from node 1 and said NeverRan(NoConnection". Cause: a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps).

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_commit_holds_each_follow_on_as_declared` seeds 0,1,2: "followed was asked from node 1 and said NeverRan(Refused(Shu". Cause: under faults in waits (F: reproduce and triage).
- `a_commit_stamps_each_record_it_writes_once` seeds 0,1: "stamped was asked from node 1 and said NeverRan(Refused(Shut". Cause: under faults in waits (F: reproduce and triage).
- `a_fire_is_checked_at_the_position_it_fills` seeds 2: "Order-held was asked from node 1 and said NeverRan(NoConnect". Cause: a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps).
- `a_fire_is_one_append_of_the_whole_move` seeds 1,2: "Remind did not commit: it answered None, and a caller heard". Cause: a script step on a node a fault in a wait took down or stalled (A1/D: send now refuses; apply still steps) (seeds 1); a timer promise under faults in waits (F: reproduce and triage) (seeds 2).
- `a_fire_takes_what_its_arming_stored` seeds 1,2: "takes was asked from node 1 and said Unknown("this node lost". Cause: under faults in waits (F: reproduce and triage).
- `a_guard_means_what_it_says` seeds 0,1,2: "with no fault drawn, only 0 of 113 were answered". Cause: under faults in waits (F: reproduce and triage).
- `a_kernel_commit_holds_its_time_due_and_bundle` seeds 1: "node 1 has no log of ledgered to read: None". Cause: under faults in waits (F: reproduce and triage).
- `a_long_log_is_read_whole` seeds 0,1,2: "long was asked from node 1 and said NeverRan(Refused(Shuttin". Cause: under faults in waits (F: reproduce and triage).
- `a_move_is_refused_by_what_its_app_declares` seeds 0,1: "declared was asked from node 1 and said NeverRan(Refused(Shu". Cause: under faults in waits (F: reproduce and triage).
- `a_row_reads_back_as_it_was_written` seeds 0,1: "kinds was asked from node 1 and said NeverRan(Refused(Shutti". Cause: under faults in waits (F: reproduce and triage).
- `a_row_stays_once_written` seeds 0,1: "kept was asked from node 1 and said NeverRan(Refused(Shuttin". Cause: under faults in waits (F: reproduce and triage).
- `a_rule_refuses_what_would_break_it` seeds 1: "ruled was asked from node 1 and said Unknown("this node lost". Cause: under faults in waits (F: reproduce and triage).
- `an_action_takes_only_its_closed_input` seeds 0,1: "signed was asked from node 1 and said NeverRan(Refused(Shutt". Cause: under faults in waits (F: reproduce and triage).
- `commit_holds_the_whole_move` seeds 0,1,2: "Order-whole was asked from node 1 and said NeverRan(Refused(". Cause: under faults in waits (F: reproduce and triage).
- `commit_time_never_goes_back` seeds 1,2: "the holder's clock passed the last commit, 6175, and reads 9". Cause: under faults in waits (F: reproduce and triage).
- `every_move_is_checked_at_the_position_it_fills` seeds 0,1,2: "held was asked from node 1 and said NeverRan(Refused(Shuttin". Cause: under faults in waits (F: reproduce and triage).
- `kernel_commit_is_one_append_as_the_platform` seeds 0,1: "booked was asked from node 1 and said NeverRan(Refused(Shutt". Cause: under faults in waits (F: reproduce and triage).
- `spawned_children_land_in_their_parents_commit` seeds 0,1: "parent was asked from node 1 and said NeverRan(Refused(Shutt". Cause: under faults in waits (F: reproduce and triage).
- `timer_lands_in_the_commit_that_arms_it` seeds 0,1,2: "made was asked from node 1 and said NeverRan(Refused(Shuttin". Cause: under faults in waits (F: reproduce and triage).

## Red another way with a stopped node's exit (sim-core-2, the lead's Q2, 11 November)

Since be84d450e, which lands with this section, a node whose runtime stops ends that life, as a real node's `std::process::exit(1)` does on `Event::Stopped`. A run then takes one more crash step after each stop, so every later draw of its seed moves, and which seeds fail, and how, moves with it. The lead read the change by failure kind, not seed by seed (about 6:08 pm, 11 November). These scenarios are frozen under decision 189, so this is a record, not a fix: no scenario, assertion or bound here changed.

What ran: each scenario of this folder that pre-push found red here and not on main at the tip (run/logs/sc2-q2/prepush-at-79b0da5dc.log), by `temper-v2 dst` at seeds 0 to 2 and at each seed its folder's RED.md names. A scenario that only went green was not run. It ran on ws-10, at 79b0da5dc (the exit on main, with this section's first cut) and at its base, main fd0748d24 (run/logs/sc2-q2/moved-at-79b0da5dc-and-fd0748d24.log). Each pair at seeds 0 to 2 whose words changed, with numbers set aside, is below:

- `a_commit_holds_each_follow_on_as_declared` seed 0, red another way. Now: "transition 52: followed was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: followed was asked from node 1 and said Unknown("the caller's node died")".
- `a_commit_holds_each_follow_on_as_declared` seed 1, newly red: "transition 359: a move cancelled a timer and armed it, and its commit names Some(Time(Int { negative: false, magnitude: [117, 48] })) next due, with [] set beside it".
- `a_commit_stamps_each_record_it_writes_once` seed 0, red another way. Now: "transition 52: stamped was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: stamped was asked from node 1 and said Unknown("the caller's node died")".
- `a_commit_stamps_each_record_it_writes_once` seed 1, newly red: "transition 210: node 1 has no log of stamped to read".
- `a_fire_commits_its_writes_and_follow_ons` seed 0, red another way. Now: "transition 52: fired was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: fired was asked from node 1 and said Unknown("the caller's node died")".
- `a_fire_commits_its_writes_and_follow_ons` seed 1, red another way. Now: "transition 537: 1 timers were due by now, and the logs hold 0 fires". At the base: "transition 389: the timer a fire armed should have fired after 5 and been refused: None".
- `a_fire_is_checked_at_the_position_it_fills` seed 0, red another way. Now: "transition 52: Order-held was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: Order-held was asked from node 1 and said Unknown("the caller's node died")".
- `a_fire_is_one_append_of_the_whole_move` seed 0, red another way. Now: "transition 52: Wait did not commit: it answered None, and a caller heard Some("NeverRan(NoConnection)")". At the base: "transition 52: Wait did not commit: it answered None, and a caller heard Some("Unknown(\"the caller's node died\")")".
- `a_fire_takes_what_its_arming_stored` seed 0, red another way. Now: "transition 52: takes was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: takes was asked from node 1 and said Unknown("the caller's node died")".
- `a_fire_takes_what_its_arming_stored` seed 1, green now. At the base: "transition 415: two armings stood to fire here, and the log holds 3 fires".
- `a_fire_that_arms_itself_keeps_firing` seed 0, red another way. Now: "transition 52: keeps was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: keeps was asked from node 1 and said Unknown("the caller's node died")".
- `a_fire_that_arms_itself_keeps_firing` seed 1, green now. At the base: "transition 724: node 1 has no log of keeps to read".
- `a_guard_means_what_it_says` seed 0, red another way. Now: "transition 98: with no fault drawn, only 0 of 113 were answered". At the base: "transition 77: DivideDown by ann must end as Holds, and it answered Refused { reason: NoSuchRecord }".
- `a_kernel_commit_holds_its_time_due_and_bundle` seed 0, red another way. Now: "transition 380: ledgered was asked from node 1 and said Unknown("this node lost the actor")". At the base: "transition 371: ledgered was asked from node 1 and said Handler("database or disk is full")".
- `a_long_log_is_read_whole` seed 0, red another way. Now: "transition 52: long was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: long was asked from node 1 and said Unknown("the caller's node died")".
- `a_move_is_refused_by_what_its_app_declares` seed 0, red another way. Now: "transition 52: declared was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: declared was asked from node 1 and said Unknown("the caller's node died")".
- `an_action_takes_only_its_closed_input` seed 0, red another way. Now: "transition 52: signed was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: signed was asked from node 1 and said Unknown("the caller's node died")".
- `an_action_takes_only_its_closed_input` seed 1, newly red: "transition 237: signed was asked from node 1 and said the caller's node died".
- `a_row_reads_back_as_it_was_written` seed 0, red another way. Now: "transition 52: kinds was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: kinds was asked from node 1 and said Unknown("the caller's node died")".
- `a_row_reads_back_as_it_was_written` seed 1, red another way. Now: "transition 655: kinds was asked from node 2 and said the caller's node died". At the base: "transition 310: kinds was asked from node 2 and said NeverRan(Refused(ShuttingDown))".
- `a_row_stays_once_written` seed 0, red another way. Now: "transition 52: kept was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: kept was asked from node 1 and said Unknown("the caller's node died")".
- `a_rule_refuses_what_would_break_it` seed 0, red another way. Now: "transition 52: ruled was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: ruled was asked from node 1 and said Unknown("the caller's node died")".
- `a_rule_refuses_what_would_break_it` seed 1, red another way. Now: "transition 236: ruled was asked from node 1 and said the caller's node died". At the base: "transition 479: node 1 has no log of ruled to read".
- `commit_holds_the_whole_move` seed 0, red another way. Now: "transition 52: Order-whole was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: Order-whole was asked from node 1 and said Unknown("the caller's node died")".
- `commit_time_never_goes_back` seed 0, red another way. Now: "transition 261: a holder's clock stepped back and its commit's time went from 20336 to 41336". At the base: "transition 166: clocked was asked from node 1 and said Unknown("this node lost the actor")".
- `every_move_is_checked_at_the_position_it_fills` seed 0, red another way. Now: "transition 52: held was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: held was asked from node 1 and said Unknown("the caller's node died")".
- `kernel_commit_is_one_append_as_the_platform` seed 0, red another way. Now: "transition 52: booked was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: booked was asked from node 1 and said Unknown("the caller's node died")".
- `kernel_commit_is_one_append_as_the_platform` seed 1, newly red: "transition 349: bookkeeper was asked from node 1 and said the caller's node died".
- `spawned_children_land_in_their_parents_commit` seed 0, red another way. Now: "transition 52: parent was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: parent was asked from node 1 and said Unknown("the caller's node died")".
- `spawned_children_land_in_their_parents_commit` seed 1, green now. At the base: "transition 456: parent was asked from node 2 and said Unknown("this node stopped")".
- `timer_lands_in_the_commit_that_arms_it` seed 0, red another way. Now: "transition 52: made was asked from node 1 and said NeverRan(NoConnection)". At the base: "transition 52: made was asked from node 1 and said Unknown("the caller's node died")".

Each pair newly red at seeds 0 to 2, as `dst` printed it at 79b0da5dc:

scenario=a_commit_holds_each_follow_on_as_declared seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=transition 359: a move cancelled a timer and armed it, and its commit names Some(Time(Int { negative: false, magnitude: [117, 48] })) next due, with [] set beside it
scenario=a_commit_stamps_each_record_it_writes_once seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=transition 210: node 1 has no log of stamped to read
scenario=an_action_takes_only_its_closed_input seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=transition 237: signed was asked from node 1 and said the caller's node died
scenario=kernel_commit_is_one_append_as_the_platform seed=1 commit=79b0da5dc52112fc7cb90766a0cef1f7be1c594c assertion=transition 349: bookkeeper was asked from node 1 and said the caller's node died
