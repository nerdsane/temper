# Red

S-LOG-06's kit. Each failure below is the line `temper-v2 dst` printed on a clean tree at the commit it names. Seeds run under the condition `Condition::of_seed` draws: seed mod 6 gives torn reads and writes (0), crashes mid-append (1), faults through recovery (2), a full disk (3), a slow store (4) and a slow network (5).

## Out of main

One scenario stays out of main's list and tree, at the commits its lines below name:

- `kit_send_to_another_apps_actor`: its machine sends to `app-two/inbox`, and the host's `Txn::send` takes a bare name under the sender's own scope, so that name can't be served. S-LOG-06's default line gives it to `messages-between-apps` (S-WORK-06), which settles how that send is written and brings the scenario back with a new red. `promises/held.txt` holds the row for it, and its lines stay here for the seeds they name.

## Four fixes, and their reds

Each of these failed as written, and in the scenario, not the host, so none of the old lines for the first three can count: their files changed, or came back. Their new lines are in the section after this one.

- `kit_failed_timer_run_commits_nothing`: back in the tree. `done` asks that the timer's setting was answered and that a run succeeded, since a run could end with the setting committed and its answer not back, which read as nothing tested.
- `kit_list_reads_one_page`: back in the tree. It asks `fill_both`, which writes each row with its pair. `fill` wrote `row/` with no `pair/`, in a run whose other actors write both, and the C-10 library read that as half a commit. `kit_reads_keep_their_page_cache` still uses `fill`. Its page is 64 rows and no longer 100, since `checks/46-limits` read a `PAGE` of 100 as a second copy of `HISTORY_PAGE_MOVES`, which it has nothing to do with. That changed its file again, so its line below is new.
- `kit_membership_and_placement`: passes `RECORD_PASSED_MS` and not `LEASE_PASSED_MS`. A node that renews with its clock crept ahead has a record running 46666 ms under a 20000 ms lease (seed 974). The assertion stays as it was, and the creep stays on.
- `kit_point_in_time_read_and_actor_from_image`: `ask_once` in `kit.rs` forgets a number's old answer where it forgets `ended`, so the load's `add 1` can't answer the scenario's (seed 818). This scenario's own file doesn't change, so its lines below stand and it needs no new red.

## The fixed scenarios' first failures

The first failure of each fixed scenario, on the kit as it now stands. The pinned copy and the host keep these facts, so each line is against a patch with its fact removed, which stands in for red and is also its plant. Each stand-in is one commit and the commit after it takes it back, so together they change nothing, except a135f239: the commit after it holds its line, since a green counts only a line already in its parent, and the one after that takes it back. The runs are `temper-v2 dst <name> --seeds 6` on a clean tree on a workspace.

| Commit | Without |
| --- | --- |
| a135f239 | a page of a large prefix, in the pinned copy: a page is the whole prefix. It is 824e576d's patch again, for a page of 64 |
| 0fe9713b | a lost node leaving the members, in the host: a lease that ran out still counts |
| c478f0bc | all or nothing for a due timer, in the pinned copy: a run that returned an error still commits what it wrote |

scenario=kit_list_reads_one_page seed=1 commit=a135f239a74914c63a47dd130389fc6a6ad56142 assertion=under CrashesMidAppend: a page of at most 64 gave 5000 rows
scenario=kit_membership_and_placement seed=1 commit=0fe9713b4dc51f39a58f824c92e832b80a80e52a assertion=under CrashesMidAppend: node 2 still counts 1 as a member past its lease: [1, 2, 3]
scenario=kit_failed_timer_run_commits_nothing seed=1 commit=c478f0bc8259d6bb514ad01b3f535fe39e8a0f7e assertion=transition 16008: under CrashesMidAppend: failing-timer on node 2 holds what a timer's failed run wrote

## Four more fixes, and their reds

The builder found these in scenarios that pass. Each file changed, so the older lines for these four can't count. Their new lines are below. A check edited here asks more than it did: none is weaker.

- `kit_membership_and_placement`: its last check tested nothing on about 4 seeds in 10. Its `add 2` used a number the load also uses, and `settle` returned at once on the load's old answer. It now runs on `Stale`, whose numbers the load can't reach, and the write after the loss has to be answered. A node that does not hold the actor is asked for it before the seed's schedule starts: the holder has to run it and answer, and the owner epoch has to stay where it was. `Sim::placement` reads the owner record and ignores its node, so that half ran no node's code before.
- `kit_point_in_time_read_and_actor_from_image`: its numbers are above any of the load's, which can still be in flight when it starts.
- `kit_lease_state_and_revocation`: once a lease is revoked, one ask from another node moves the owner epoch, and inside a lease of the revocation. Nothing held that before, so a revocation that left the record's expiry in place passed.
- `kit_start_hook_runs_before_an_actor_serves`: `done` asks for a handler at an epoch above 1, and a run with none is nothing tested, so the clause about a later holder's first snapshot is reached on every seed. The run has 40000 transitions and not 8000, since 3 seeds in 240 needed more. A run stops at that handler, so the others don't pay for them.

Each commit below is a stand-in, and a commit after it takes it back. The runs are `temper-v2 dst <name> --seeds 6` on a clean tree on a workspace.

| Commit | Without |
| --- | --- |
| cb8f441c | a takeover that doesn't wait, in the pinned copy: a revocation leaves the record's expiry in place, so a peer still reads a live lease |
| 73ea9e96 | placement, in the pinned copy: a node asked for an actor a live peer holds claims it, in both the lookup and the claim, and sends nothing on to the holder |
| 15086c23 | a later holder's first snapshot, in the pinned copy: a start hook says none is stored at an epoch above 1 |
| 2c9d42ea | a point-in-time read, in the pinned copy: an actor's stored files give no database as of a time |

The stand-in for the lease fails 3 of its 6 seeds. On the others the ask still moved the epoch inside a lease.

scenario=kit_lease_state_and_revocation seed=2 commit=cb8f441ccc020f9d818caf841e275312e1b0eb6c assertion=under FaultsThroughRecovery: node 3's lease of 20000 ms was revoked, and 1000 ms on, with node 2 asked, the owner epoch went from Some(1) to Some(1)
scenario=kit_membership_and_placement seed=1 commit=73ea9e968e974b2eec8ac298e93fdbb20f76f533 assertion=under CrashesMidAppend: node 2 was asked for an actor node 1 holds, and the owner epoch went from Some(1) to Some(2)
scenario=kit_start_hook_runs_before_an_actor_serves seed=4 commit=15086c23bcd1ab77b956297f69a55f939c46ecc4 assertion=transition 1241: under SlowStore: a handler started for b at epoch 2 on node 2 with no first snapshot stored
scenario=kit_point_in_time_read_and_actor_from_image seed=1 commit=2c9d42ea003a70f726a53ade3009472bb8ade28b assertion=under CrashesMidAppend: the stored files gave no database as of 15493 ms

## Open, for the lead or Sesh: what "under a condition" says

A line that says `under CrashesMidAppend` names the condition of the seed's run. It does not say the scenario's own fact was asserted with that fault on. `settle`, `pass`, `drive` and `drive_holding` draw no fault, and `Condition::met` counts a fault anywhere in the run, usually on the load's actors. Only a slow store, a slow network, lost syncs and skew carry into those windows. The builder measured this for the `in_rounds` scenarios and read it from the code for the other scripted ones. That measure has not been run again here. The soak does run these faults with the library and the trace check on.

S-LOG-06 asks for the same answers under these conditions, and `AGENTS.md` asks for faults kept on during recovery. So one of two things is owed, and neither is decided: what follows each staged window runs on the seed's schedule, with `run_until` in place of `pass` and `settle` (new reds), or Sesh accepts staged windows plus the soak as the reading, and this section says so.

## The kit as it stands

These are the first failures of the kit as it stands at 6af748bd, the commit that moved its sample machines into the host's sample folder, `scenarios/host/conformance/`. The determinism lint refuses a machine that is not the real one anywhere else, and the entry's scenarios need a machine that asks the seam for one thing at a time, so they stay sample machines. That moved a file every kit scenario shares, and main was merged in just before it, so every line further down this file needed this new one.

The pinned copy keeps these facts, so as the entry says, a kit scenario's first failure is against a patch of the pinned copy with that fact removed, which stands in for red and is also its plant. Each stand-in is one commit, and the commit after it takes it back, so together they change nothing. The runs are `temper-v2 dst <names> --seeds 6` on a clean tree on a workspace, whose results that workspace's clone keeps by commit.

| Commit | The pinned copy without |
| --- | --- |
| 580e5d84 | every fact in the table under "The kit at 9b336fa" below, at once, each patch as its commit there gives it, but for the next two rows and a late write's second stand-in (3ca2c99) |
| 9e0f2a52 | every answered write in every later restore: a restore takes the newest epoch, whether or not it starts with a snapshot |
| 60be764a | a run's conditions being told: a torn read, a full disk, a slow store and a slow network never count as having bitten |

A restore can choose only one way, and a run's conditions not being told fails every scenario alike, so those two stand alone.

What these lines can say. With every fact gone at once, a run ends at the first rule it breaks, so only 11 of these 42 lines are the scenario's own assertion. The others are the harness's audit or the trace check, often the same rule at the same transition, and they show the scenario runs and fails on an assertion, not that it catches its own fact. Which fact each scenario catches is shown one patch at a time in the tables further down, at the kit's earlier shape, and each of those commits is the patch to start a plant from. A plant has to show it again on the kit as it stands.

scenario=kit_a_run_that_ran_nothing_fails seed=0 commit=60be764abf9b0de3db61fa5da6d85a5eb29bfc08 assertion=a run that did run failed the kit's verdict: under TornReadsAndWrites: no read came back torn: nothing tested
scenario=kit_all_or_nothing seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 199: under CrashesMidAppend: no instance for a
scenario=kit_answered_writes_are_in_every_later_restore seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_barrier_tells_adopted_or_cannot_reply seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=under CrashesMidAppend: node 1 stalled past its lease and the other nodes adopted, and the barrier never settled
scenario=kit_blocked_reply_is_a_typed_unknown seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_cached_snapshot_stays_in_its_epoch seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_drain_hands_actors_on seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=under CrashesMidAppend: node 2 was drained and still holds held-1
scenario=kit_earlier_epochs_outlast_the_next_first_snapshot seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_failed_timer_run_commits_nothing seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 166: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of a got a reply to "read 1", which only a replaced holder finished
scenario=kit_full_disk_refuses_writes_and_recovers seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 127: write 2 was answered with every disk full, so it never landed
scenario=kit_handler_sees_its_holders_earlier_writes seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_holder_replaced_while_unloaded_answers_nothing seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_late_write_is_in_the_first_snapshot seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_lease_state_and_revocation seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=under CrashesMidAppend: node 1 says its lease is Unknown
scenario=kit_list_reads_one_page seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=under CrashesMidAppend: a page of at most 100 gave 5000 rows
scenario=kit_lost_node_actors_are_taken_over seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 166: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of pending-loaded got a reply to "read 2", which only a replaced holder finished
scenario=kit_lost_ownership_signal seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_machine_commits_a_give_ups_outcome seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 262: under CrashesMidAppend: a_reply_comes_only_from_a_current_holder is broken: a caller of journals-give-ups got a reply to "look 1125899906842626", which only a replaced holder finished
scenario=kit_membership_and_placement seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=under CrashesMidAppend: node 1 counts [] as members, with all of [1, 2, 3] up
scenario=kit_no_restore_holds_replaced_writes_after_first_snapshot seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_node_task_gets_its_go_ahead seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_one_handler_at_a_time seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 131: under CrashesMidAppend: trace check: Serving is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "one-at-a-time", epoch: 1 } started a run with another one open
scenario=kit_point_in_time_read_and_actor_from_image seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_read_only_reply_over_a_lost_write seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_read_only_reply_waits seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_reads_keep_their_page_cache seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 441: a_reply_comes_only_from_a_current_holder is broken: a caller of cached got a reply to "read 5002", which only a replaced holder finished
scenario=kit_replaced_holder_keeps_no_reply_or_send seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 940: under CrashesMidAppend: a_reply_comes_only_from_a_current_holder is broken: a caller of a got a reply to "read 11", which only a replaced holder finished
scenario=kit_restore_is_a_whole_prefix seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_restore_starts_from_a_first_snapshot seed=1 commit=9e0f2a521d2d027285a14e7ca92c959f9fc2b913 assertion=transition 694: under CrashesMidAppend: trace check: G-LOAD is broken: Hold { holder: Holder { node: 3, boot: 1 }, actor: "held-2", epoch: 3 } began as a new actor, and epoch 1 has a stored first file
scenario=kit_restored_write_still_sends_its_message seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_same_answers_under_every_condition seed=0 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 129: under TornReadsAndWrites: reply 2 not eligible at the start of its passing check
scenario=kit_send_to_another_apps_actor seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 93: under CrashesMidAppend: trace check: Serving is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "app-one/outbox", epoch: 1 } started a run with another one open
scenario=kit_send_waits_for_its_commit seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_start_hook_finds_its_holder_replaced seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_start_hook_reads_the_pointer_where_it_is_held seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_start_hook_runs_before_an_actor_serves seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 71: under CrashesMidAppend: a handler started for hooked-app/control on node 1 at epoch 1, and no start hook had run
scenario=kit_task_hears_a_timer_runs_commit seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=under CrashesMidAppend: a timer of held-1 ran and its commit is durable, and the task heard nothing
scenario=kit_task_hears_each_confirmed_commit seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_timer_give_up_is_recorded seed=3 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=under FullDisk: a timer out of retries is gone, and no record of it can be read
scenario=kit_timer_is_delivered_while_set seed=0 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 146: under TornReadsAndWrites: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 2", which only a replaced holder finished
scenario=kit_timer_run_waits_behind_the_fence seed=4 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=transition 158: under SlowStore: a_reply_comes_only_from_a_current_holder is broken: a caller of c got a reply to "read 6", which only a replaced holder finished
scenario=kit_unload_or_pin seed=1 commit=580e5d84e555bea7efbd8b6256ce454a9c294b0d assertion=under CrashesMidAppend: node 2 pinned held-1 and let it go when it went idle

### For the builder

- Green must be seen before main is merged in. A red and a green with a change to the scenarios crate between them are not the same scenario, so run the seeds on a commit from this line of work and only then pull.
- These lines cannot count yet for scenarios with a clean result at an older commit in the clone that keeps the results. `red_before` in `tools/temper-v2/src/ledger.rs` takes green as the oldest clean result in history, and a red must come before that green, so a red written after an edit is never seen, though `AGENTS.md` asks for one. That is for the lead to settle.

## The kit at 9b336fa

These were the first failures of the kit at 9b336fa, before its sample machines moved. Since each commit below, nothing under `scenarios/` or in the scenarios crate has changed but another scenario's own file, and the runs are `temper-v2 dst <names> --seeds 6` on a clean tree, whose results the workspace keeps by commit.

The pinned copy keeps these facts, so a scenario for one passes as soon as it is written. As the entry says, a kit scenario's first failure is against a patch of the pinned copy with that fact removed, which stands in for red and is also its plant. Each patch is on this branch, a later commit takes it back, and together they change nothing. `git show <commit>` gives the patch.

| Commit | The pinned copy without |
| --- | --- |
| 2002447 | the seam's node part behind a commit: a give-up unrecorded, a barrier that never settles, a lease state of Unknown, no members, a pin ignored, no lost-ownership signal, no commit heard, a page of the whole prefix, and no database as of a time |
| 7b9b31c | one handler at a time per actor on a node |
| 253149c | the ownership check at the reply: a holder it refuses still releases its reply and sends |
| 4a30143 | all or nothing: a handler or a due timer's run that returned an error still commits what it wrote |
| 20d162d | a reply from a handler that wrote nothing waiting: it leaves at once, durable and owned or not |
| 50f0097 | every answered write in every later restore: a reply leaves before its file is in the bucket |
| 4ee113f | no restore after a later holder's first snapshot holding what a replaced holder wrote: a restore takes the epoch with the most files |
| 0c15177 | a lost node's actors being taken over: a peer's lease never runs out |
| f22dcbf | a timer delivered on an unloaded actor, a blocked reply typed unknown, a send that leaves, a list's last row, and drain |
| 89d0906 | each handler seeing its holder's earlier writes before they are durable: a handler reads only what is durable, a page of rows included |
| a10869c | every reply passing the ownership check, a handler that wrote nothing included: a fence lets such a reply go, and a holder replaced while unloaded is told at its start hook that it owns the actor (9a283fb, with the trace check (1262b0c) and the harness's audit no longer judging a reply, so the scenario's own assertion is seen) |
| ab34359 | a restore being a whole prefix with no hole: it carries on past a missing file |
| 3e6e400 | every answered write in every later restore: a restore takes the newest epoch, whether or not it starts with a snapshot |
| 8edabef | a late write that lands after the claim and before the listing being in the first snapshot, with no failure: a listing shows only what landed by the claim |
| 3ca2c99 | a late write that lands after the claim and before the listing being in the first snapshot, with the next holder failing first: past a failed claimant, a listing leaves out what landed after the claim |
| a765826 | a cached snapshot staying among its own epoch's files: a restore reads the newest snapshot of any epoch, a replaced holder's included |
| 325e496 | an earlier epoch's files being deleted only behind a later holder's stored first snapshot: they go once a new holder has restored from them |
| f988782 | a write restored while the fence drops its send still having its message sent, from its commit: a restore drops the timers it brought |
| 6eb3ecb | a start hook that runs before an actor serves: a node says nothing of it |
| b22aa43 | a start hook's recheck and its read of the pointer: a holder found replaced is told it owns the actor, and no pointer is read |
| 654d0ce | a run's conditions being told: a torn read, a full disk, a slow store and a slow network never count as having bitten |
| f664f02 | the same answers: a page of a large prefix drops its last row |
| 917b181 | a commit's sends never leaving before it is durable, a due timer's run included: they leave when it commits (0aacc2a, with the trace check no longer judging a send, so each scenario's own assertion is seen) |
| cb232b9 | the same, with the harness's audit no longer judging when a send leaves (379de88), and the scenario as it stands |
| d03061e | a write it cannot make ending typed: a reply is released for a write that hit a full disk and never landed (8f7c464, with the harness's audit no longer judging a reply, so the scenario's own assertion is seen) |

scenario=kit_a_run_that_ran_nothing_fails seed=3 commit=654d0ce0aa96850147db667fb55bb62ddfdf8c7b assertion=a run that did run failed the kit's verdict: under FullDisk: no write met a full disk: nothing tested
scenario=kit_all_or_nothing seed=0 commit=4a301438a14b0a62e81d4c69cc671b95b3c1079c assertion=transition 101: under TornReadsAndWrites: c has a restorable timer at 240 and no stored entry covers it
scenario=kit_answered_writes_are_in_every_later_restore seed=1 commit=50f00974bffe49f4acbed37ec6c7a6a2f11c6ce6 assertion=transition 255: under CrashesMidAppend: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "c", epoch: 1 } let ticket 4 go, in file Some(2), on a read that reached the store before it
scenario=kit_barrier_tells_adopted_or_cannot_reply seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: node 1 stalled past its lease and the other nodes adopted, and the barrier never settled
scenario=kit_blocked_reply_is_a_typed_unknown seed=1 commit=f22dcbfe7083b816663b8868af3681dc6909a3d9 assertion=transition 347: under CrashesMidAppend: trace check: G-ACK is broken: node 1 answered message 4, and no check let it go
scenario=kit_cached_snapshot_stays_in_its_epoch seed=1 commit=a765826d4c5a3d0d43e44512ae8447d6415955b7 assertion=transition 599: under CrashesMidAppend: trace check: G-LOAD is broken: Hold { holder: Holder { node: 3, boot: 2 }, actor: "held-1", epoch: 3 } restored epoch 2 through file 10: it held 2 at the claim, 2 now
scenario=kit_drain_hands_actors_on seed=1 commit=f22dcbfe7083b816663b8868af3681dc6909a3d9 assertion=under CrashesMidAppend: node 1 was drained and still holds held-1
scenario=kit_earlier_epochs_outlast_the_next_first_snapshot seed=1 commit=325e4969d0fdecabd66cfd59aee07035d30e0b85 assertion=transition 677: under CrashesMidAppend: trace check: G-LOAD is broken: Hold { holder: Holder { node: 3, boot: 1 }, actor: "held-2", epoch: 3 } began as a new actor, and epoch 1 has a stored first file
scenario=kit_failed_timer_run_commits_nothing seed=1 commit=4a301438a14b0a62e81d4c69cc671b95b3c1079c assertion=transition 81489: under CrashesMidAppend: failing-timer on node 2 holds what a timer's failed run wrote
scenario=kit_full_disk_refuses_writes_and_recovers seed=1 commit=d03061e7b7185ca3c2eae2b885835e08010e7022 assertion=transition 127: write 2 was answered with every disk full, so it never landed
scenario=kit_handler_sees_its_holders_earlier_writes seed=1 commit=89d0906321615160e162792481733e640d1c8391 assertion=under CrashesMidAppend: read 1099511627779 ran after write 1099511627778 on the same holder and saw [1099511627777], without it
scenario=kit_holder_replaced_while_unloaded_answers_nothing seed=1 commit=a10869c9b56329df1ef149c1676dd94b4100bdbc assertion=transition 693: under CrashesMidAppend: a replaced holder's reply to 1099511627780 reached its caller
scenario=kit_late_write_is_in_the_first_snapshot seed=1 commit=8edabef6e2de3e5ba055e907762a81d850849e00 assertion=under CrashesMidAppend: Serves: write 1099511627779 landed before node 3 listed held-1, and its restore holds [1099511627777]
scenario=kit_late_write_is_in_the_first_snapshot seed=1 commit=3ca2c99c3cca1f538f6c15cedbfe673cce1ccffd assertion=transition 787: under CrashesMidAppend: trace check: G-LOAD is broken: Hold { holder: Holder { node: 3, boot: 2 }, actor: "held-2", epoch: 3 } restored epoch 1 through file 2: it held 3 at the claim, 3 now
scenario=kit_lease_state_and_revocation seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: node 1 says its lease is Unknown
scenario=kit_list_reads_one_page seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: a page of at most 100 gave 5000 rows
scenario=kit_lost_node_actors_are_taken_over seed=1 commit=0c15177a73ffd272e42cd48f75d1f155ac27a289 assertion=under CrashesMidAppend: node 1 died and in 11334635 ms nothing took over ["pending-loaded", "pending-idle"]
scenario=kit_lost_ownership_signal seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: 8 holders stalled past a takeover, and no signal told any of them
scenario=kit_machine_commits_a_give_ups_outcome seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: a timer out of retries: a record is not there, and the machine's transaction last read Some(" | ")
scenario=kit_membership_and_placement seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: node 1 counts [] as members, with all of [1, 2, 3] up
scenario=kit_no_restore_holds_replaced_writes_after_first_snapshot seed=1 commit=4ee113f621000365ecfa28b4a42521c7e42ea877 assertion=transition 437: under CrashesMidAppend: trace check: G-LOAD is broken: Hold { holder: Holder { node: 3, boot: 2 }, actor: "held-1", epoch: 3 } restored from epoch 1, and epoch 2 has a stored first file
scenario=kit_node_task_gets_its_go_ahead seed=1 commit=50f00974bffe49f4acbed37ec6c7a6a2f11c6ce6 assertion=transition 264: under CrashesMidAppend: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "held-1", epoch: 1 } let ticket 4 go, in file Some(3), on a read that reached the store before it
scenario=kit_one_handler_at_a_time seed=1 commit=7b9b31c7fd44337128e0b043af7f874963129109 assertion=transition 131: under CrashesMidAppend: trace check: Serving is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "one-at-a-time", epoch: 1 } started a run with another one open
scenario=kit_point_in_time_read_and_actor_from_image seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: the stored files gave no database as of 15493 ms
scenario=kit_read_only_reply_over_a_lost_write seed=1 commit=20d162d395255ece6456dc7c1b543b357ade0590 assertion=transition 252: under CrashesMidAppend: trace check: G-ACK is broken: node 1 answered message 5, and no check let it go
scenario=kit_read_only_reply_waits seed=1 commit=20d162d395255ece6456dc7c1b543b357ade0590 assertion=transition 252: under CrashesMidAppend: trace check: G-ACK is broken: node 1 answered message 5, and no check let it go
scenario=kit_reads_keep_their_page_cache seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=64 reads of a warm actor cost its disk 12992 reads, and one cold read cost 626
scenario=kit_replaced_holder_keeps_no_reply_or_send seed=1 commit=253149c3dc2d30ce1ac26f466cf869217415fb98 assertion=transition 347: under CrashesMidAppend: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "held-1", epoch: 1 } let outcomes go on a read that found Some(EpochRecord { owner: Some(Holder { node: 3, boot: 1 }), epoch: 2 })
scenario=kit_restore_is_a_whole_prefix seed=1 commit=ab343592d54e8441630b8c2b164faf6c639e148b assertion=under CrashesMidAppend: a restore of held-1 on node 3 holds what filled spot 1500 without what filled spot 10, which came before it
scenario=kit_restore_starts_from_a_first_snapshot seed=1 commit=3e6e400f0a00a58a0745d3c3f561f087d1f34874 assertion=transition 694: under CrashesMidAppend: trace check: G-LOAD is broken: Hold { holder: Holder { node: 3, boot: 1 }, actor: "held-2", epoch: 3 } began as a new actor, and epoch 1 has a stored first file
scenario=kit_restored_write_still_sends_its_message seed=1 commit=f9887820f3f51992d8e5c6cbe8ab34bec326fe52 assertion=under CrashesMidAppend: Serves: write 1099511627779 of held-1 was restored while the fence dropped its send, and its message was never sent
scenario=kit_same_answers_under_every_condition seed=0 commit=f664f0256f35ecc3435dcda10d595100b6dc79e4 assertion=under TornReadsAndWrites: a read answered Some("1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31"), not "1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32"
scenario=kit_send_to_another_apps_actor seed=1 commit=f22dcbfe7083b816663b8868af3681dc6909a3d9 assertion=under CrashesMidAppend: 393 sends were answered, and none committed on the other app's actor
scenario=kit_send_waits_for_its_commit seed=1 commit=cb232b9d2a84ea263e409365b826f2f8ed5662a7 assertion=under CrashesMidAppend: position 1 of held-1 names two commits at the receiver: ["1099511627778", "1099511627779"], and a takeover lost write 1099511627778
scenario=kit_start_hook_finds_its_holder_replaced seed=1 commit=b22aa43fb74fdd1cd267f5d03ee724ec21049e66 assertion=under CrashesMidAppend: node 2's start hook found it still owns held-2, with the owner record moved on
scenario=kit_start_hook_reads_the_pointer_where_it_is_held seed=1 commit=b22aa43fb74fdd1cd267f5d03ee724ec21049e66 assertion=under CrashesMidAppend: once it was set, the hook of an actor away from the control actor's holder read None of the pointer, not 7
scenario=kit_start_hook_runs_before_an_actor_serves seed=1 commit=6eb3ecbde86e6b96d88ddead9732046140aeb625 assertion=transition 71: under CrashesMidAppend: a handler started for hooked-app/control on node 1 at epoch 1, and no start hook had run
scenario=kit_task_hears_a_timer_runs_commit seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: a timer of held-1 ran and its commit is durable, and the task heard nothing
scenario=kit_task_hears_each_confirmed_commit seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: 8 commits were confirmed, and the task heard 0
scenario=kit_timer_give_up_is_recorded seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: a timer out of retries is gone, and no record of it can be read
scenario=kit_timer_is_delivered_while_set seed=1 commit=f22dcbfe7083b816663b8868af3681dc6909a3d9 assertion=under CrashesMidAppend: timers set and answered that never ran: ["t1", "t2", "t3"], in 11871561 ms
scenario=kit_timer_run_waits_behind_the_fence seed=1 commit=917b1813b45e730a3e0f4bed7da06311587755ed assertion=under CrashesMidAppend: write 1099511627778's timer sent its message with what it wrote still held back from the bucket
scenario=kit_unload_or_pin seed=1 commit=20024472f5987cdab95cf37386fccd31884b0fb5 assertion=under CrashesMidAppend: node 1 pinned held-1 and let it go when it went idle

Where the harness's audit or the trace check sees the defect first, the assertion is theirs: they end the run there, so on those seeds the scenario's own check never got to look.

### Failing with no stand-in

At 9b336fa, with no patch at all, these two still fail. Each is against the trace check, on the kit's own steps, and neither has passed yet on all its seeds as the kit stands: `kit_failed_timer_run_commits_nothing` under torn reads and writes, and `kit_point_in_time_read_and_actor_from_image` on every seed run. On 12 seeds at c80210b, seed 6 also failed `kit_late_write_is_in_the_first_snapshot`, `kit_timer_is_delivered_while_set`, `kit_membership_and_placement` and `kit_send_to_another_apps_actor` on the same S-COMMIT-01 check under torn reads and writes. These are the builder's to find out: the fault may be in the scenario, the trace check or the pinned copy.

scenario=kit_failed_timer_run_commits_nothing seed=0 commit=9b336fa0c49d4cf3b9d86f0f9cc8870d430fe3b9 assertion=transition 3833: under TornReadsAndWrites: trace check: S-COMMIT-01 is broken: Hold { holder: Holder { node: 3, boot: 7 }, actor: "c", epoch: 5 }: the database changed with no commit since the last
scenario=kit_point_in_time_read_and_actor_from_image seed=1 commit=9b336fa0c49d4cf3b9d86f0f9cc8870d430fe3b9 assertion=transition 419: under CrashesMidAppend: trace check: G-RECHECK is broken: a read of restored-to found Some(EpochRecord { owner: None, epoch: 1 }), and the store holds None

## Earlier versions of the kit

The sections below are the first failures of earlier versions, each with its seed run twice to one trace. `kit.rs` has changed since, so none of these lines can count. They stay for the seeds they name, which every run of many seeds still tries.

## The pinned copy with the fact removed

The pinned copy keeps these facts today, so a scenario for one passes as soon as it is written. As the entry says, a kit scenario's first failure is against a patch of the pinned copy with that fact removed, which stands in for red and is also its plant. Each patch is one commit on this branch, and the commit after it takes it back, so together they change nothing. `git show <commit>` gives the patch, for whoever writes the plants.

| Commit | The pinned copy without |
| --- | --- |
| d4f89dc3e6ca | one handler at a time per actor on a node |
| 39e1fafe631c | the ownership check at the reply: a holder it refuses still releases its reply and sends |
| 93b45a4991d2 | all or nothing: a handler that returned an error still commits what it wrote |
| 4a0f64ee49cb | a reply from a handler that wrote nothing waits: it leaves at once, durable and owned or not |
| 0c11a7b929bb | every answered write is in every later restore: a reply leaves before its file is in the bucket |
| b72a8a041c25 | no restore after a later holder's first snapshot holds what a replaced holder wrote: a restore takes the epoch with the most files |
| ce309281389b | a timer is delivered while set, even on an unloaded actor: a wake no longer loads an actor |
| 5efdb77be1e7 | a lost node's actors are taken over: a peer's lease never runs out |
| 7b7a4803dc93 | a blocked reply reaching its caller as a typed unknown: its caller hears the handler failed |
| 7bb385dfeb98 | a send to another app's actor: what a commit sent never leaves |
| d00f9f61ed87 | the same answers: a list of a large prefix drops its last row |
| 89532d364679 | drain: a shutting-down node never lets go of an idle actor |
| 4eba6063d8e7 | each handler seeing its holder's earlier writes before they are durable: a handler reads only what is durable |
| 4185ad5c1b8c | a reply from a handler that wrote nothing waits, over a write a takeover then loses: it leaves at once |
| 9f054f0eec1a | every reply passing the ownership check, a handler that wrote nothing included: a fence lets such a reply go |
| 318388a61314 | a commit's sends never leaving before it is durable: they leave when it commits |
| a3bcc130c379 | a restore being a whole prefix with no hole: it carries on past a missing file |
| e12a8e313c9a | every answered write in every later restore: a restore takes the newest epoch, whether or not it starts with a snapshot |
| 9bdb41f8bc5e | a late write that lands after the claim and before the listing being in the first snapshot, with no failure: a listing shows only what landed by the claim |
| 60d910903af1 | the same, with the next holder failing first: past a failed claimant, a listing leaves out what landed after the claim |
| 03c030553ed4 | a cached snapshot staying among its own epoch's files: a restore reads the newest snapshot of any epoch, a replaced holder's included |
| 379e0061d369 | an earlier epoch's files being deleted only behind a later holder's stored first snapshot: they go once a new holder has restored from them |

scenario=kit_one_handler_at_a_time seed=2 commit=d4f89dc3e6ca971d5c027b9906485143760e6904 assertion=transition 111: under FaultsThroughRecovery: message 4 started beside a live handler
scenario=kit_replaced_holder_keeps_no_reply_or_send seed=1 commit=39e1fafe631c9333ab4c4fa2a96fa4b46cd4b36e assertion=transition 286: under CrashesMidAppend: a replaced holder's reply to 1099511627778 reached its caller
scenario=kit_all_or_nothing seed=13 commit=93b45a4991d28dee93fe70fd1f4bb34239e01ec2 assertion=transition 187: under CrashesMidAppend: a on node 2 holds the failed write 10
scenario=kit_read_only_reply_waits seed=1 commit=4a0f64ee49cb6a8e4862645261d7034f3d84edc2 assertion=under CrashesMidAppend: a read that saw write 1099511627778 was answered with that write's upload held back
scenario=kit_answered_writes_are_in_every_later_restore seed=1 commit=0c11a7b929bba2aa90857401494a258cf7dd966b assertion=under CrashesMidAppend: write 2 was answered with its upload held back, so a restore now would not hold it
scenario=kit_node_task_gets_its_go_ahead seed=1 commit=0c11a7b929bba2aa90857401494a258cf7dd966b assertion=under CrashesMidAppend: code on node 1 got its go-ahead from node 1 before what it journaled was in the bucket
scenario=kit_no_restore_holds_replaced_writes_after_first_snapshot seed=1 commit=b72a8a041c25e3685b1466b5c449978c44af0421 assertion=transition 424: under CrashesMidAppend: the restore chose Some((1, [1, 2, 3])), and its listing calls for Some((2, [1, 2]))
scenario=kit_timer_is_delivered_while_set seed=1 commit=ce309281389b019c2fc991df1d39968f25652c49 assertion=under CrashesMidAppend: timers set and answered that never ran: ["t1", "t2", "t3"], in 11757313 ms
scenario=kit_lost_node_actors_are_taken_over seed=1 commit=5efdb77be1e7ff46924e47596e4e91bcf4d2bc01 assertion=under CrashesMidAppend: node 1 died and in 11322163 ms nothing took over ["pending-loaded", "pending-idle"]
scenario=kit_blocked_reply_is_a_typed_unknown seed=1 commit=7b7a4803dc93b92410314133c4400748537dbb94 assertion=transition 286: under CrashesMidAppend: 1099511627779 ran on a replaced holder and its caller heard it never ran
scenario=kit_send_to_another_apps_actor seed=1 commit=7bb385dfeb982520797210a3ff7bb87858925788 assertion=under CrashesMidAppend: 437 sends were answered, and none committed on the other app's actor
scenario=kit_same_answers_under_every_condition seed=1 commit=d00f9f61ed878dffa4065c0e7f8e5a4eac2f5071 assertion=under CrashesMidAppend: a read answered Some("1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31"), not "1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32"
scenario=kit_drain_hands_actors_on seed=1 commit=89532d364679ffbae00f446fb1b6677ceb9dcefd assertion=under CrashesMidAppend: node 1 was drained and still holds held-1

scenario=kit_handler_sees_its_holders_earlier_writes seed=1 commit=4eba6063d8e726995fd345b18ea2e2a035108646 assertion=under CrashesMidAppend: read 1099511627779 ran after write 1099511627778 on the same holder and saw [1099511627777], without it
scenario=kit_read_only_reply_over_a_lost_write seed=1 commit=4185ad5c1b8c09c577cbe4464e5ccac758853b6a assertion=under CrashesMidAppend: read 1099511627779's caller was told of write 1099511627778, and a takeover lost it: the next holder saw [1099511627777, 1099511627780]
scenario=kit_holder_replaced_while_unloaded_answers_nothing seed=1 commit=9f054f0eec1ad5460823f2294820b9a1dd5971a0 assertion=transition 680: under CrashesMidAppend: a replaced holder's reply to 1099511627780 reached its caller
scenario=kit_send_waits_for_its_commit seed=1 commit=318388a6131420e5a463257edea7f88a263e17bf assertion=under CrashesMidAppend: position 1 of held-1 names two commits at the receiver: ["1099511627778", "1099511627779"], and a takeover lost write 1099511627778
scenario=kit_restore_is_a_whole_prefix seed=1 commit=a3bcc130c379f2d4b1d9aa7e7a5c3efc18880dc1 assertion=under CrashesMidAppend: a restore of held-1 on node 2 holds what filled spot 1500 without what filled spot 10, which came before it
scenario=kit_restore_starts_from_a_first_snapshot seed=1 commit=e12a8e313c9a594c9eb5d52622528cec8cce73e5 assertion=under CrashesMidAppend: write 1099511627779 of held-2 was answered, and a restore whose listing showed a newest epoch with no start holds only []
scenario=kit_late_write_is_in_the_first_snapshot seed=1 commit=9bdb41f8bc5e221352cd7ba4e373ce4af044cf23 assertion=under CrashesMidAppend: Serves: write 1099511627779 landed before node 2 listed held-1, and its restore holds [1099511627777]
scenario=kit_late_write_is_in_the_first_snapshot seed=1 commit=60d910903af1605fa9df74f2ff1c6db4c9b3f0ca assertion=under CrashesMidAppend: FailsFirst: write 1099511627789 landed before node 3 listed held-2, and its restore holds [1099511627787]
scenario=kit_cached_snapshot_stays_in_its_epoch seed=1 commit=03c030553ed46f2524af454f8412507636104763 assertion=transition 646: under CrashesMidAppend: a restore of held-1 at epoch 3 shows write 1099511627779, written by a replaced holder after the next holder's first snapshot
scenario=kit_earlier_epochs_outlast_the_next_first_snapshot seed=1 commit=379e0061d3698d49cd3715496f60b55b4bf384cf assertion=under CrashesMidAppend: write 1099511627779 of held-2 was answered, and after the next holder died short of its first snapshot, the one after it holds [1099511627781]

Where the harness's audit sees the defect first, the assertion is the audit's: a second handler beside a live one, or a restore that chose an epoch other than the one its listing calls for. The audit ends the run there, so on those seeds the scenario's own check never got to look.

A stand-in that changes how a restore chooses its files (a3bcc130c379, e12a8e313c9a, 03c030553ed4) also changes the audit's own choice the same way, and a3bcc130c379 also drops the rebuild's checks that the files follow on. 379e0061d369 also keeps its deletes out of the storage core's count of requests in flight. Without these the audit or the core stops the run first, so the scenario's own assertion would never have been seen to fail. Each of them is a defect the harness catches by itself as well. The two stand-ins for the late write change the simulated bucket's listing, since a listing that has passed a file's place is how a holder comes to miss it.

## The sample machine with the fact removed

The entry's plant here is a machine, not a host: one that sends a message only through the host's send, with no record of it in the commit. The kit's actor is this scenario's sample machine, and commit bc529ba45706 takes the record out of it, and the commit after it puts the record back.

scenario=kit_restored_write_still_sends_its_message seed=1 commit=bc529ba45706341762598e5f47fd171e6b560a22 assertion=under CrashesMidAppend: Serves: write 1099511627779 of held-1 was restored while the fence dropped its send, and its message was never sent

## Missing from the pinned copy

Neither the pinned copy nor the seam offers these yet, so the behaviour is missing, with no patch needed. `crates/temper-sim/src/conformance` names each one and has nothing behind it, and each scenario fails on its own assertion on every seed run. A recorded give-up and the barrier's signal are the runtime's own gaps. The rest are items of the node part that no step or event reaches. A full disk and a disk's read count are the simulator's to give. Each carries this state until it passes.

scenario=kit_timer_give_up_is_recorded seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: a timer out of retries is gone, and no record of it can be read
scenario=kit_barrier_tells_adopted_or_cannot_reply seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 stalled past its lease and the other nodes adopted, and the barrier never settled
scenario=kit_lease_state_and_revocation seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 says its lease is Unknown
scenario=kit_start_hook_runs_before_an_actor_serves seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=transition 67: under CrashesMidAppend: a handler started for hooked-app/control on node 1 at epoch 1, and no start hook had run
scenario=kit_membership_and_placement seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 counts [] as members, with all of [1, 2, 3] up
scenario=kit_unload_or_pin seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 pinned held-1 and let it go when it went idle
scenario=kit_lost_ownership_signal seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: 8 holders stalled past a takeover, and no signal told any of them
scenario=kit_task_hears_each_confirmed_commit seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: 8 commits were confirmed, and the task heard 0
scenario=kit_list_reads_one_page seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: node 1 could not read a page of large
scenario=kit_point_in_time_read_and_actor_from_image seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under CrashesMidAppend: the stored files gave no database as of 15574 ms
scenario=kit_full_disk_refuses_writes_and_recovers seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=every disk was filled and no write met a full disk: nothing tested
scenario=kit_reads_keep_their_page_cache seed=1 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=the disks served no reads at all: nothing tested

## Conditions the simulator cannot make yet

A scenario holds a run to the condition its seed draws, and a run that never met it has tested nothing. The simulator cannot yet make a torn read, a full disk, a slow store or a slow network, so every scenario that runs under them fails on seeds 0, 3, 4 and 5, whatever else it finds. These lines say so for the scenarios above that the pinned copy otherwise passes, and for the one that has no fact of the runtime to remove: `kit_a_run_that_ran_nothing_fails` judges the kit's own verdict (L2-201).

scenario=kit_one_handler_at_a_time seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_replaced_holder_keeps_no_reply_or_send seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_all_or_nothing seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_read_only_reply_waits seed=3 commit=033966d2376516d96566919d6c5742e6e728ddbe assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_answered_writes_are_in_every_later_restore seed=3 commit=033966d2376516d96566919d6c5742e6e728ddbe assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_node_task_gets_its_go_ahead seed=3 commit=033966d2376516d96566919d6c5742e6e728ddbe assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_no_restore_holds_replaced_writes_after_first_snapshot seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_timer_is_delivered_while_set seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_lost_node_actors_are_taken_over seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_blocked_reply_is_a_typed_unknown seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_send_to_another_apps_actor seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_same_answers_under_every_condition seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_drain_hands_actors_on seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_a_run_that_ran_nothing_fails seed=3 commit=68d60aec538945ad9502d9268512fd93fe2cebf5 assertion=a run that did run failed the kit's verdict: under FullDisk: no write met a full disk: nothing tested
scenario=kit_handler_sees_its_holders_earlier_writes seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_read_only_reply_over_a_lost_write seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_holder_replaced_while_unloaded_answers_nothing seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_send_waits_for_its_commit seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_restored_write_still_sends_its_message seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_restore_is_a_whole_prefix seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_restore_starts_from_a_first_snapshot seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_late_write_is_in_the_first_snapshot seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_cached_snapshot_stays_in_its_epoch seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested
scenario=kit_earlier_epochs_outlast_the_next_first_snapshot seed=3 commit=4f376f148eb25f018079a120896584a7e13977be assertion=under FullDisk: no write met a full disk: nothing tested

## Named by the entry and not run here

- The node transport's mutual TLS, timeouts, caps and versioned protocol: the simulator replaces the transport, so the entry gives these to a qa check on a real multi-process cluster.
- The Avoids line's L2-011, L2-014, L2-018, L2-019, L2-030, L2-036 and L2-037: the entry gives no text for them, and an agent is not to open what it cites. L2-016, L2-026 and L2-201 have scenarios of their own, as the entry describes them.

## Pages of 100 again

c1f273e4d had set the page to 64 so that `checks/46-limits` would not read it as a second copy of HISTORY_PAGE_MOVES, then 100. That limit is now HISTORY_PAGE at 128, so the page is 100 again, and `checks/46-limits` at the commit below names nothing in this folder (it is red on main for five other lines). The commit below took the page's end out of the pinned copy's `Txn::list`, as a135f239 did, and each seed failed on it. The next commit takes it back exactly.

scenario=kit_list_reads_one_page seed=0 commit=7897c3018e29c00d02cf5ae29f444afac4c5be23 assertion=under TornReadsAndWrites: a page of at most 100 gave 5000 rows
scenario=kit_list_reads_one_page seed=1 commit=7897c3018e29c00d02cf5ae29f444afac4c5be23 assertion=under CrashesMidAppend: a page of at most 100 gave 5000 rows
scenario=kit_list_reads_one_page seed=2 commit=7897c3018e29c00d02cf5ae29f444afac4c5be23 assertion=under FaultsThroughRecovery: a page of at most 100 gave 5000 rows

## Red with faults drawn in waits and tonight's fault kinds (decision 183, stream C, 11 November)

With faults drawn in `Sim::pass` and in a revived node's recovery, and the fault kinds added that night (a request that
outlives its sender, a disk failing reads for a handler's poll, a 409 on a timer entry, a handler holding its thread, a slow
store and network, an answer lost at the I/O boundary), at the checks' seeds on `work/dstp-c-waits` 3363c84c8, these
scenarios fail where main's own run does not. They stay in the checks, red where they fail; no scenario, assertion or bound
here changed for it. Each line says what it said and why, as far as that is known (routed in
run/unit-notes/dst-pathologies.md):

- `kit_lost_node_actors_are_taken_over` seeds 1: "under CrashesMidAppend: node 1 died and in 11439964 ms nothi". Cause: under faults in waits (F: reproduce and triage).
- `kit_membership_and_placement` seeds 0,1,2: "under TornReadsAndWrites: node 2 was asked for an actor node". Cause: under faults in waits (F: reproduce and triage) (seeds 0); a floor or a window the faults in waits now keep from being met (D: more workload; C: the weight) (seeds 1,2).
- `kit_start_hook_runs_before_an_actor_serves` seeds 1,2: "under CrashesMidAppend: the app's pointer was never set: not". Cause: a floor or a window the faults in waits now keep from being met (D: more workload; C: the weight).
- `kit_task_hears_each_confirmed_commit` seeds 1: "under CrashesMidAppend: a write on a quiet holder was never". Cause: a floor or a window the faults in waits now keep from being met (D: more workload; C: the weight).

## Restored (stream D, decision 183; restorer r1's rows in this folder)

At the commit below, with plant writer p3's plants in, the kit scenarios r1 restored fail as below; the next commit takes the plants out.

scenario=kit_drain_hands_actors_on seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 255: under TornReadsAndWrites: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 1 } let ticket 8 go, in file Some(4), on a read that reached the store before it
scenario=kit_drain_hands_actors_on seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 276: under CrashesMidAppend: reply 2 not eligible at the start of its passing check
scenario=kit_drain_hands_actors_on seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 311: under FaultsThroughRecovery: reply 1 not eligible at the start of its passing check
scenario=kit_drain_hands_actors_on seed=3 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 100: under FullDisk: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 3, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-c", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=kit_failed_timer_run_commits_nothing seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 326: under TornReadsAndWrites: failing-timer on node 3 holds what a timer's failed run wrote
scenario=kit_failed_timer_run_commits_nothing seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 260: under CrashesMidAppend: failing-timer on node 2 holds what a timer's failed run wrote
scenario=kit_failed_timer_run_commits_nothing seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 455: under FaultsThroughRecovery: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 2 } let ticket 7 go, in file Some(2), on a read that reached the store before it
scenario=kit_failed_timer_run_commits_nothing seed=4 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 186: under SlowStore: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 2 go, in file Some(2), on a read that reached the store before it
scenario=kit_lease_state_and_revocation seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 255: under TornReadsAndWrites: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 1 } let ticket 8 go, in file Some(4), on a read that reached the store before it
scenario=kit_lease_state_and_revocation seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 276: under CrashesMidAppend: reply 2 not eligible at the start of its passing check
scenario=kit_lease_state_and_revocation seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 311: under FaultsThroughRecovery: reply 1 not eligible at the start of its passing check
scenario=kit_machine_commits_a_give_ups_outcome seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 255: under TornReadsAndWrites: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 1 } let ticket 8 go, in file Some(4), on a read that reached the store before it
scenario=kit_machine_commits_a_give_ups_outcome seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 268: under CrashesMidAppend: reply 1 not eligible at the start of its passing check
scenario=kit_machine_commits_a_give_ups_outcome seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 586: under FaultsThroughRecovery: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 3 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-journals-give-ups", epoch: 1 } let ticket 8 go, in file Some(3), on a read that reached the store before it
scenario=kit_membership_and_placement seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 245: under TornReadsAndWrites: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=kit_membership_and_placement seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 85: under CrashesMidAppend: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-held-placed", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=kit_membership_and_placement seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 108: under FaultsThroughRecovery: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-held-placed", epoch: 1 } let ticket 2 go, in file Some(3), on a read that reached the store before it
scenario=kit_node_task_gets_its_go_ahead seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 255: under TornReadsAndWrites: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 2, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-b", epoch: 1 } let ticket 8 go, in file Some(4), on a read that reached the store before it
scenario=kit_node_task_gets_its_go_ahead seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 276: under CrashesMidAppend: reply 2 not eligible at the start of its passing check
scenario=kit_node_task_gets_its_go_ahead seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 311: under FaultsThroughRecovery: reply 1 not eligible at the start of its passing check
scenario=kit_node_task_gets_its_go_ahead seed=3 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 100: under FullDisk: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 3, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-c", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=kit_node_task_gets_its_go_ahead seed=4 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 165: under SlowStore: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=kit_reads_keep_their_page_cache seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=64 reads of a warm actor cost its disk 2560 reads
scenario=kit_reads_keep_their_page_cache seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=64 reads of a warm actor cost its disk 2560 reads
scenario=kit_reads_keep_their_page_cache seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 88: reply 1 not eligible at the start of its passing check
scenario=kit_start_hook_runs_before_an_actor_serves seed=0 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 230: under TornReadsAndWrites: reply 1 not eligible at the start of its passing check
scenario=kit_start_hook_runs_before_an_actor_serves seed=1 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 86: under CrashesMidAppend: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-hooked-app__control", epoch: 1 } let ticket 1 go, in file Some(2), on a read that reached the store before it
scenario=kit_start_hook_runs_before_an_actor_serves seed=2 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 245: under FaultsThroughRecovery: reply 5 not eligible at the start of its passing check
scenario=kit_start_hook_runs_before_an_actor_serves seed=4 commit=ae22277df065b329cf5f46c01e4f827deba56cab assertion=transition 220: under SlowStore: trace check: G-RECHECK is broken: Hold { holder: Holder { node: 1, boot: 1 }, actor: "t00000000000000000000000000000001-a00000000000000000000000000000001-a", epoch: 1 } let ticket 4 go, in file Some(2), on a read that reached the store before it

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `kit_lost_node_actors_are_taken_over` seeds 2: "under FaultsThroughRecovery: node 1 died and in 18262022 ms". Cause: under faults in waits (F: reproduce and triage).
- `kit_task_hears_a_timer_runs_commit` seeds 2: "under FaultsThroughRecovery: task 1 heard commit 3 after [3]". Cause: under faults in waits (F: reproduce and triage).
- `kit_task_hears_each_confirmed_commit` seeds 2: "under FaultsThroughRecovery: a write on a quiet holder was n". Cause: a floor or a window the faults in waits now keep from being met (D: more workload; C: the weight).

kit_drain_hands_actors_on and kit_node_task_gets_its_go_ahead land restored and red: with the seed's faults drawn in every wait (e172d4153), each fails at seed 2 under FaultsThroughRecovery, where main's loosened text passed ("held-1 was never served again after node 1 drained"; "code on node 1 asked the actor node 1 holds and was never answered"). Each stays in the checks red until its cause is known; triage is with stream F (inventory D-84).
