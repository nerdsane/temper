# Red

S-WORK-07 and S-DOOR-12, on the one real machine through the simulator (`MachineFrom<PaymentsApp>`), with the real door's client over the simulator's outside world. Each scenario ran at the commit below, with the types it reads in `crates/temper-kernel/src/effects.rs`, `crates/temper-egress/src/effects.rs` and `Options::outside` in `crates/temper-sim/src/lib.rs`, and their bodies not yet doing the work: a commit stores no effect's key and journals no attempt, and no node runs any outside work. Each failed on its own assertion, on seeds 0, 1 and 2, past its script's moves, which commit on the real machine and, under `every_asked_effect_reaches_the_door`, through the seed's faults.

scenario lines, by `temper-v2 dst <scenario> --seed 0`:

scenario=effect_key_is_stored_and_kept_on_every_attempt seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: keyed's stand-in did not hear 1 requests for a move that committed
scenario=new_holder_journals_a_start_with_no_end_unknown seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: keyed's stand-in did not hear 1 requests for a move that committed
scenario=each_answer_takes_its_own_path seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 300000 ms: keyed's stand-in did not hear 11 requests for a move that committed
scenario=at_most_once_is_never_sent_twice seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: the effect transient asked has journaled no outcome
scenario=retries_end_inside_every_window seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: no dial went to an unreachable destination for a move that committed
scenario=retry_wakes_by_a_seam_timer_through_a_restart seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: the first attempt's end was never journaled
scenario=each_destination_holds_its_own_deadline seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: long's stand-in did not hear 1 requests for a move that committed
scenario=one_effect_per_record_in_flight seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: the first effect of a record never went out
scenario=final_outcome_is_never_performed_again seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: the effect p1 asked has journaled no outcome
scenario=every_repeat_carries_its_label seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: bare's stand-in did not hear 1 requests for a move that committed
scenario=status_query_settles_an_unknown_before_any_resend seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: queried's stand-in did not hear 2 requests for a move that committed
scenario=a_query_that_does_not_settle_lets_the_resend_go seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: answered_otherwise: the effect and its query were never heard
scenario=every_asked_effect_reaches_the_door seed=0 commit=9487573d5fbe05771af53bc16e013b719d54f7c7 assertion=after 60000 ms: an effect a confirmed move asked for, with the faults over, did not reach its door

With `effect_leaves_only_after_its_commit_is_confirmed` left out until its fix lands, at the commit below:

scenario=effect_key_is_stored_and_kept_on_every_attempt seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: keyed's stand-in did not hear 1 requests for a move that committed
scenario=new_holder_journals_a_start_with_no_end_unknown seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: keyed's stand-in did not hear 1 requests for a move that committed
scenario=each_answer_takes_its_own_path seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 300000 ms: keyed's stand-in did not hear 11 requests for a move that committed
scenario=at_most_once_is_never_sent_twice seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: the effect transient asked has journaled no outcome
scenario=retries_end_inside_every_window seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: no dial went to an unreachable destination for a move that committed
scenario=retry_wakes_by_a_seam_timer_through_a_restart seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: the first attempt's end was never journaled
scenario=each_destination_holds_its_own_deadline seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: long's stand-in did not hear 1 requests for a move that committed
scenario=one_effect_per_record_in_flight seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: the first effect of a record never went out
scenario=final_outcome_is_never_performed_again seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: the effect p1 asked has journaled no outcome
scenario=every_repeat_carries_its_label seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: bare's stand-in did not hear 1 requests for a move that committed
scenario=status_query_settles_an_unknown_before_any_resend seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: queried's stand-in did not hear 2 requests for a move that committed
scenario=a_query_that_does_not_settle_lets_the_resend_go seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: answered_otherwise: the effect and its query were never heard
scenario=every_asked_effect_reaches_the_door seed=0 commit=6f8adfe30d8e021dad66efdd0090e2dae1c89c0f assertion=after 60000 ms: an effect a confirmed move asked for, with the faults over, did not reach its door

`effect_leaves_only_after_its_commit_is_confirmed` back, with its fix: it held off every bucket request, the wake entry's PUT included, and S-WORK-01's wake-up makes the asking commit wait for that PUT, so a correct machine never ended the move's transaction. It now holds off only the commit's files (`IoId::Storage`). Red at the commit below, which has no machine: on top of `0a83e002`, with `ecec5e89` merged in, so that `crates/temper-scenarios/src/workload.rs` is already main's and the scenarios crate between this red and green only gains lines, which `0a83e002` alone doesn't give. Run through `ws-run`, so the simulator's record of it is in that workspace's clone. It failed the same way on seeds 0 to 3.

scenario=effect_leaves_only_after_its_commit_is_confirmed seed=0 commit=cf30434e4082b8c43725750e170b1ab5b6e4f633 assertion=after 60000 ms: keyed's stand-in did not hear 1 requests for a move that committed

What the scenarios pin for whoever builds this, since none of them can change between red and green:

- Each node up runs its outside work, which takes a turn on every transition unless its node is stalled, dies with its node, and starts again when the node boots (`Options::outside`). A scenario gives no task of its own.
- A request is a record of `method`, `path` and `body`, each text. Its path goes below the destination's prefix, as a descriptor's does. A status query is a GET of the declared path, below the prefix too, so `/status` under `/v1/` is `/v1/status`.
- Every attempt and every query carries the stored key in `temper_egress::effects::KEY_HEADER`, whether or not the destination honours keys.
- Any 2xx from a query says done. An `applied` path's move takes the keys of its input schema, decoded from the answer's JSON object, a query's done answer included. A `refused` path's move takes what `Refused::next_move` gives. A `failed` or an `unknown` path's move takes no input.
- `CommitRecord::effects_asked` and `CommitRecord::effect_entries` are the only way any scenario reads an effect, and an outcome's entry sits in the commit of the move it feeds, with the cause `Cause::EffectAnswer`.

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=each_answer_takes_its_own_path seed=0 commit=f38459681d8a00000751fb2192116bb5a45c287d assertion=case_toomany on toomany answered Ok(Refused { reason: NoKey })

`docs/DST-STRENGTH.md`, "The door round": at the commit below an effect's answer asks no door, so what no statement permits writes. The commit after this line puts the code back. Through `ws-run`, on seed 1.

scenario=an_answer_no_statement_permits_writes_nothing seed=1 commit=0a7dcf86f5684a848265cec5685077638773ebd8 assertion=transition 137: paying-script on node 1 at position 2: paid wrote a record, and no statement permits it

The same at the commit below, with main merged in, through `ws-run`, on seed 1.

scenario=an_answer_no_statement_permits_writes_nothing seed=1 commit=f771d37c5a705c84d040b287e8e217bbd2b61ad8 assertion=transition 137: paying-script on node 1 at position 2: paid wrote a record, and no statement permits it

The same at the commit below, with policy first merged in and its own ask taken out as its red took it out, through `ws-run`, on seed 1.

scenario=an_answer_no_statement_permits_writes_nothing seed=1 commit=4cf00c11d0e12ce4d0ef72400afa4d86961244fe assertion=transition 137: paying-script on node 1 at position 2: paid wrote a record, and no statement permits it

`a_stuck_call_delays_only_its_own_record`, S-WORK-07 and its default that a child record has a slot of its own, which `docs/NOT-WIRED.md` and `models/kernel/stateright/effect-slots` name. An order and its shipment share one actor. The order asks a call that hangs past every deadline, then a second call, and the seed's faults run over that with a workload of orders and shipments that each ask a call. Then the shipment asks a call to the same destination, which must come to its outcome within a minute while both of the order's effects still wait. On main, `EffectsSoFar::first` is one queue for the actor's log, so the shipment's call waits behind the order's. It failed on that assertion on seeds 0 to 3, past the faults, with every rule on every transition holding, at the commit below, run through `ws-run`:

scenario=a_stuck_call_delays_only_its_own_record seed=0 commit=18ed63e96bbc3c7008959c7252ab34eecef59bdc assertion=after 60000 ms: the child's call came to no outcome while its parent's call to the same destination hung
scenario=a_stuck_call_delays_only_its_own_record seed=1 commit=18ed63e96bbc3c7008959c7252ab34eecef59bdc assertion=after 60000 ms: the child's call came to no outcome while its parent's call to the same destination hung
scenario=a_stuck_call_delays_only_its_own_record seed=2 commit=18ed63e96bbc3c7008959c7252ab34eecef59bdc assertion=after 60000 ms: the child's call came to no outcome while its parent's call to the same destination hung
scenario=a_stuck_call_delays_only_its_own_record seed=3 commit=18ed63e96bbc3c7008959c7252ab34eecef59bdc assertion=after 60000 ms: the child's call came to no outcome while its parent's call to the same destination hung

What it pins for whoever builds this:

- A shipment is named by the id the step's `ChildId` gives it, `OpaqueId::child`, which is `<length>:<parent><part>` on main. `OpaqueId::of_child`, the door's `<parent>.<own>`, names no spawned child yet (`docs/NOT-WIRED.md`, "`actor_of_record` reads the door's ..."), so a move on `o1.ship` is refused `NoSuchRecord`. The scenario sends a shipment's moves to its order's actor, which takes them because its log wrote that record.
- An effect's `AskedEffect::record` is the record whose move asked it, and its outcome's move writes that record and no other, under its own record type's declared path.
- Of one record, an effect waits for every earlier effect of that record, and no attempt starts while another of that record is open. Effects of different records of one actor don't wait for each other.

`a_nodes_ask_ends_at_its_limit`, S-WORK-07: a node's outside work asks its actor as a real node does, through `Node::ask`, which sends with Messaging's budget (`ASK_WITHIN_MS`) and waits `ASK_WITHIN_MS + HEAR_ITS_END_MS` for the end, then says a handler may have run, and an end that comes later reaches no one. On a scripted run, the one node that holds a record asks the start of an effect's attempt while its disk writes nothing for 70 s, five past that limit. On main the simulator's node asks have no caller limit and no core budget, so the work's ask of the start was still waiting after 70 s, and would hear the late go-ahead. It failed on that assertion on seeds 0 to 3 at the commit below, run through `ws-run` on workspace-temper-v2-7 (DST-FINDINGS 151):

scenario=a_nodes_ask_ends_at_its_limit seed=0 commit=6d3c2d808f8999a9723ca4742e3fac145bf7d4f6 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended [], where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=1 commit=6d3c2d808f8999a9723ca4742e3fac145bf7d4f6 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended [], where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=2 commit=6d3c2d808f8999a9723ca4742e3fac145bf7d4f6 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended [], where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=3 commit=6d3c2d808f8999a9723ca4742e3fac145bf7d4f6 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended [], where a real node's ask ends may-have-run at its limit of 65000 ms

Its file changed once since (its ends said in words, which the compiler counts as read, and the tree's format), so it ran red again at the commit below, with `crates/temper-sim/src/lib.rs` put back to the prep's, whose node asks have no caller limit and no core budget as on main; the same four traces as above, through `ws-run` on workspace-temper-v2-7:

scenario=a_nodes_ask_ends_at_its_limit seed=0 commit=67f83ee9f08edb884f27539019e9fd7db76389d9 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=1 commit=67f83ee9f08edb884f27539019e9fd7db76389d9 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=2 commit=67f83ee9f08edb884f27539019e9fd7db76389d9 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=3 commit=67f83ee9f08edb884f27539019e9fd7db76389d9 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms

Its file changed once more, at a reviewer's word under rule 11: every end of the start's ask is recorded, not only the first, and what the outside work asks of the record next, once the start ended may-have-run, must not be the end of that start's attempt, which only a step that had its go-ahead asks. So it ran red again at the commit below, with `crates/temper-sim/src/lib.rs` and `sustained.rs` put back to main's (f793732b2) but for the constant it names, through `ws-run` on workspace-temper-v2-2:

scenario=a_nodes_ask_ends_at_its_limit seed=0 commit=cea132fda4c3897739803521dd148bf1f9da2311 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=1 commit=cea132fda4c3897739803521dd148bf1f9da2311 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=2 commit=cea132fda4c3897739803521dd148bf1f9da2311 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=3 commit=cea132fda4c3897739803521dd148bf1f9da2311 assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms

And once more, at a second reviewer's word: the work's every ask after the start ended may-have-run is read, not only its first, and an end of that start's attempt with no start of it asked again since is the late answer reaching the work. Its plant, `plants/S-WORK-07/a-late-answer-reaches-the-outside-work.patch`, lets the late go-ahead reach the work, and the scenario catches it: below, after the four red lines, is what `temper-v2 plant S-WORK-07` said at b62cd898b, through `ws-run` on workspace-temper-v2-2. It ran red again at the commit below, with `crates/temper-sim/src/lib.rs` and `sustained.rs` main's (f793732b2) but for the constant it names, through `ws-run` on workspace-temper-v2-2:

scenario=a_nodes_ask_ends_at_its_limit seed=0 commit=4dcf6cdd8ef423a66fbf62d388f1c2a9128ec0ee assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=1 commit=4dcf6cdd8ef423a66fbf62d388f1c2a9128ec0ee assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=2 commit=4dcf6cdd8ef423a66fbf62d388f1c2a9128ec0ee assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms
scenario=a_nodes_ask_ends_at_its_limit seed=3 commit=4dcf6cdd8ef423a66fbf62d388f1c2a9128ec0ee assertion=after 70000 ms of its holder's disk writing nothing, the outside work's ask of the start had ended with nothing heard, where a real node's ask ends may-have-run at its limit of 65000 ms

S-WORK-07/a-late-answer-reaches-the-outside-work: caught by a_nodes_ask_ends_at_its_limit: a_nodes_ask_ends_at_its_limit seed 0 trace 17c04a660c5d146cd71ea8ea1f968920 FAILED: after its ask of the start ended may-have-run, the outside work asked Some("End { key: \"c8340084e1bcf54b92b51f6068a978a2cb7c47e14e2f90d1062eca9bce32a479\", attempt: 1, heard: Answered([123, 34, 114, 101, 99, 101, 105, 112, 116, 34, 58, 34, 114, 45, 49, 34, 125]), jitter: 2101845856552683965 }") of slow with no start of that attempt asked again: it went on as if the start's late answer had reached it | a_nodes_ask_ends_at_its_limit seed 1 trace 46fbed7316144934c577080ce7fe2fd0 FAILED: after its ask of the start ended may-have-run, the outside work asked Some("End { key: \"c8340084e1bcf54b92b51f6068a978a2cb7c47e14e2f90d1062eca9bce32a479\", attempt: 1, heard: Answered([123, 34, 114, 101, 99, 101, 105, 112, 116, 34, 58, 34, 114, 45, 49, 34, 125]), jitter: 7741366785916737760 }") of slow with no start of that attempt asked again: it went on as if the start's late answer had reached it | a_nodes_ask_ends_at_its_limit seed 2 trace 16a64c19d25d3d37f1d7a6e01930b3d0 FAILED: after its ask of the start ended may-have-run, the outside work asked Some("End { key: \"c8340084e1bcf54b92b51f6068a978a2cb7c47e14e2f90d1062eca9bce32a479\", attempt: 1, heard: Answered([123, 34, 114, 101, 99, 101, 105, 112, 116, 34, 58, 34, 114, 45, 49, 34, 125]), jitter: 16957024410525487745 }") of slow with no start of that attempt asked again: it went on as if the start's late answer had reached it | a_nodes_ask_ends_at_its_limit seed 3 trace ca5de5a673952c711463c959e337e36c FAILED: after its ask of the start ended may-have-run, the outside work asked Some("End { key: \"c8340084e1bcf54b92b51f6068a978a2cb7c47e14e2f90d1062eca9bce32a479\", attempt: 1, heard: Answered([123, 34, 114, 101, 99, 101, 105, 112, 116, 34, 58, 34, 114, 45, 49, 34, 125]), jitter: 6495427970419202569 }") of slow with no start of that attempt asked again: it went on as if the start's late answer had reached it | dst: 1 scenario(s), 200 seed(s) each

## The world's own caller, before the scenarios' one client

The world's own caller (Sesh, decision 164 (h); FOR-SESH-SHORT 46). `ask_under` and `log_read_through` sent to the first node up and let 60 s pass with no fault drawn (`Sim::pass`). They sent again up to four times on any end but an answer. `send_only` sent once to a node of its own choosing. At main 68b46d719, before the folder moved onto the scenarios' one client, every scenario here ran at seeds 0 to 19 on a build workspace through `ws-run`, and none failed. That run is base-main-68b46d719 on ws-5. This folder's files there are as at main e0069c0fb, though the code below them has moved on. So main shows no red of this caller to record here, and the runs after the move are at the end of this file.

The move below takes only the world's asks onto the one client. Its own waits stay on `Sim::pass`, and so do their rows in checks/dst-guards/fault-free.txt. Stepping them under the seed's schedule is held for Sesh, on its review (held-for-sesh.md, 11 Nov, about 4:54 am: `land/dstp-B1-outside-effects` @ 954c725e6).

With the move (the commit before this one), every scenario here ran at seeds 0 to 19 twice at 595f778d7, on ws-7 through `ws-run` (land3-6f4e94e74), and all 340 runs passed, the same both times.

## Its red: a plant only the moved world catches

A caller's write fails its handler every other time it reaches a commit: a spurious failure of a valid write. It is an ad hoc plant in the kernel's `append_commit`, crates/temper-kernel/src/commit.rs: a counter of caller requests, and `Err(MachineError("a planted handler failure"))` on every odd one. Main's caller sent a write again on any end but an answer, so it hid the failure. The one client gives a write's handler failure back, as decision 164 (h) has it ("every other answer passed back unchanged"). Run at seeds 0 to 19 once, on ws-7 through `ws-run` (p5-oe-mn):

- at main e0069c0fb, with the world's own caller: all 480 runs of this folder's and module-node's scenarios passed, so the old caller did not catch it;
- on the moved world at 595f778d7: 180 of its 340 runs failed, in 9 of its 17 scenarios, each with the write that failed its handler named, for example effect_key_is_stored_and_kept_on_every_attempt seed 0: pay_keyed on p2 was never answered.

## retries_end_inside_every_window held to the stated bound (stream D, decision 183)

Inventory row E-W59, history rows 24 and 26: red at the commit below with `resend_window` in crates/temper-kernel/src/effects.rs planted at 10 days (`EFFECT_RETRY_WINDOW.value().0 * 10 / 3`), past the 3-day `EFFECT_RETRY_WINDOW` the keyed destination is now held to; the next commit takes the plant out.

scenario=retries_end_inside_every_window seed=0 commit=86fa3594b9ef56dd1ddf1335ddef77bf70cf10e9 assertion=13 attempts went out past the stated bound of 259200000 ms
scenario=retries_end_inside_every_window seed=1 commit=86fa3594b9ef56dd1ddf1335ddef77bf70cf10e9 assertion=13 attempts went out past the stated bound of 259200000 ms
scenario=retries_end_inside_every_window seed=2 commit=86fa3594b9ef56dd1ddf1335ddef77bf70cf10e9 assertion=12 attempts went out past the stated bound of 259200000 ms

## Red of 169 (A) before its hold (stream A1, decision 183)

With 169 (A), a simulated node runs serve's node program as it starts (`temper_host::program::node_program`), and so
hears the commits it confirms only once that program has run off its handlers, as serve's node does. The simulator does
not yet hold a caller until then, as serve's listener does (169 (b), the next piece). So a commit a caller makes before
its node's start has ended is told to no one, which serve's listener never lets happen. At 8b00ee608, through `ws-run` on
ws-10, at seeds 0 to 2, against main c9097f2de's same seeds, this is the one red here that main does not have:

- `an_answer_no_statement_permits_writes_nothing` seeds 0, 2: "the far side answered paying-script, and no view of its log
  holds that answer's refusal" (transitions 597 and 485). Its script pays at once after the run's start, so, by reading,
  its payment commits before node 1's program has run off its handlers and its effect is never started. It passed at
  seeds 0 to 2 with the hold (db6254b21, ws-7), which is (b): it goes when (b) lands.
