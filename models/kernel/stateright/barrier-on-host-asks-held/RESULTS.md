# barrier-on-host-asks-held: runs

> The first `barrier-on-host-asks`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `barrier-on-host-asks` or `../barrier-on-host-asks`, it means that copy as it stood at main `12d937200`.

10 November 2026, on workspace-temper-v2-5 through `run/ws-run`, under a 12 to 14 GB address-space cap: the searches, `cycles` and `races` at `35a45c890` (08:15 to 08:22 UTC), the plants at `11cf88283` (08:27 to 09:01 UTC; the two commits differ only in README files and `docs/MODELS.md`). Nothing here is a proof. "holds" means the search finished with the property holding at that size. Every search below ran to its end, and every witness was reached unless its row says not. No check runs this model until its `79` rows land, which wait on Sesh's words (branch `work/models-held-c-pins`).

## The checks' size

`default` is `../barrier-on-host-asks`'s: 3 lives (two up, one that may join at any moment), c and b, 1 change with 2 tries, 1 move, 1 handler read, 1 task reply, 1 steal, no crash, 1 hand-off.

| Run | States | s | Result |
|---|---:|---|---|
| `check --size=default` | 10,021,714 | 79.4, BFS, 4 threads | every property holds, every witness reached, `a_fenced_handler_runs_across_its_nodes_adoption` with them |
| `cycles --size=default` | 10,021,714 | 230.2, one thread | no state reaches itself, so every run ends and `each_change_is_eventually_answered` is exact here |
| `races` | | | 18 races, 0 not as required |

`../barrier-on-host-asks` has 9,962,652 states at `default`. The 59,062 more come from a fenced activation's handler still running, which that model folded into the fence's step.

## Each rule, taken out

Each race is a shortest run, breadth first on one thread, to the first property its rule names failing. `race` is `base` with no crash.

| Rule | Size | Fails | Steps | States searched |
|---|---|---|---:|---:|
| `only_a_checked_change_moves_the_pointer` | race | nothing takes effect before its commit | 7 | 2,571 |
| `a_node_adopts_only_what_the_pointer_names` | race | nothing takes effect before its commit | 7 | 2,990 |
| `a_claim_reads_the_pointer_before_it_serves` | race | moves | 17 | 239,800 |
| `the_ack_waits_for_running_handlers` | race | moves | 14 | 86,712 |
| `the_ack_waits_for_writes_on_the_wire` | race-steal2-notask-noread | moves | 16 | 131,045 |
| `the_ack_waits_for_replies_to_be_checked` | race | replies | 13 | 58,524 |
| `a_count_needs_the_owners_stored_snapshot` | race | moves | 14 | 73,093 |
| `a_count_needs_the_owners_ack` | race | moves | 11 | 25,538 |
| `a_hand_off_waits_for_its_write` | race | moves | 14 | 104,342 |
| `no_count_or_answer_before_the_swap` | race | moves | 17 | 294,859 |
| `a_reply_checks_the_owner` | race | replies | 14 | 74,579 |
| `a_reply_waits_until_what_it_covers_is_stored` | race | moves | 15 | 507,287 |
| `a_reply_joins_no_check_already_passed` | race-slow-nomove | reads | 17 | 63,841 |
| `a_task_reply_checks_the_owner` | race | reads | 13 | 34,974 |
| `a_life_stores_its_record_before_it_claims` | race-join-nomove-notask | replies (moves hold there: no move at that size) | 18 | 313,999 |
| `the_list_is_read_after_the_swap` | race-join-nomove-notask | replies (moves hold there) | 18 | 217,924 |
| `the_list_keeps_every_life` | base | moves | 12 | 130,356 |
| `the_ack_waits_for_fenced_handlers` (new, BA-1) | race | moves | 17 | 225,523 |

Each of the 17 old rules fails what it failed in `../barrier-on-host-asks`, at the same length but one: `the_ack_waits_for_writes_on_the_wire` takes 16 steps, not 15, since a fenced handler's write now needs its own step to go on the wire. The new rule's run, in words (printed by `races --race=the_ack_waits_for_fenced_handlers` at `1dc934e6`, 09:09 UTC): n0 steals b and writes a change on c. n1, still serving b at the old epoch under the old rules, starts a move and decides a task reply; its reply check finds n0 named and fences n1's activation, with the move still running. The change is stored and checked, the pointer moves, n0 recovers b (its snapshot sent, not stored) and acks, lists, and n1 adopts and, without the rule, acks. The answer goes. Then the fenced handler returns and its write lands in b's old area under the old rules, which the restore still carries, since the new owner's snapshot isn't stored. It is the round's probe run, at the round's 17 steps.

## Other sizes

Depth first, four threads.

| Run | States | s | Result |
|---|---:|---|---|
| `race` (no crash) | 919,493 | 5.4 | holds; the round's `control-orphan-split` probe had this count exactly |
| `base` (2 lives, a crash) | 5,307,409 | 23.2 | holds |
| `race-join-nomove-notask` | 390,289 | 2.7 | holds (`../barrier-on-host-asks`'s count: with no move nothing is orphaned) |
| `race-steal2-notask-noread` | 1,079,909 | 6.6 | holds |
| `race-slow-nomove` | 168,220 | 1.0 | holds, `a_reply_leaves_after_the_answer_for_older_rules` reached |
| `one` (the single-node form) | 52,599 | 0.3 | holds; not reached, as the round's BA-3 says for `../barrier-on-host-asks`: `a_stale_read_is_decided_after_the_answer`, `a_stale_task_reply_is_decided_after_the_answer`, `a_written_unreplied_move_is_open_after_the_answer`, `a_life_starts_after_the_list`, and the new `a_fenced_handler_runs_across_its_nodes_adoption` (no steal, so no fence with a handler running) |

The round's bounds lifted, each as its control (BFS, four threads): `race-join-join-nomove-notask` 4,173,223, `race-join-two-nomove-notask` 30,565,753 and `race-two-nohandoff-notask-noread` 767,458 states, each holding, with `a_fenced_handler_runs_across_its_nodes_adoption` not reached at the last (no task and no read, so no reply check fails under a running move). Each is the round's count on `../barrier-on-host-asks`.

## The second plant round's plants

`plants.py`, by the round's harness: each property that fails, with its shortest run (the small crate's `--stop`).

| Plant | Size | On `../barrier-on-host-asks` (the round) | Here |
|---|---|---|---|
| `the-list-is-kept-across-changes` | `race-join-two-nomove-notask` | replies (23), reads (23) | the same (23, 23) |
| `the-answer-waits-only-for-listed-lives-still-up` | `base` | moves (12) | moves (12) |
| `a-restart-overwrites-the-older-lifes-record` | `one` | moves (15) | moves (15) |
| `an-adopt-never-reaches-a-joiner` | `race-join-nomove-notask` | `each_change_is_eventually_answered` (21), under the steal bound (the round's BA-4) | the same (21) |
| `the-ack-skips-a-running-read` | `race` | replies (14) | replies (14) |
| `drain-reads-only-one-change-back` | `race-two-nohandoff-notask-noread` | moves (14), replies (15) | the same (14, 15) |
| `a-fenced-handler-stops-being-tracked-before-it-sends` (BA-1) | `race` | moves (17), only with the round's probe step in; with no such step the model couldn't say it | moves (17): this model's step, its ack's read taken out |
| `the-ack-skips-a-waiting-task-reply` | `race` | replies (13) | replies (13) |
| `a-task-decided-before-the-claims-pointer-read` | `race` | replies (16), reads (16) | the same (16, 16) |
| `a-batch-with-no-write-skips-the-owner-check` | `race` | replies (14), reads (14) | the same (14, 14) |
| `a-task-reply-joins-a-passed-check` | `race-slow-nomove` | reads (17) | reads (17) |
| `a-fence-flushes-a-waiting-task-reply` | `race` | replies (14), reads (14) | the same (14, 14) |

"moves" is `no_move_written_after_the_answer_under_old_rules_can_commit`, "replies" `no_reply_under_old_rules_passes_its_check_after_the_answer`, "reads" `each_read_decided_after_the_answer_uses_the_new_rules`. Every plant of the round's file is caught, each by the same property at the same length as on `../barrier-on-host-asks`, and BA-1's is now a plant of this model's own step rather than of a probe. The controls, at every size a plant uses, are in the two tables above.

## Not run

`base-spare` (more than 66 million states at 900 s on `../barrier-on-host-asks`), `default-two-nohandoff`, `base-n3-nocrash`, `base-g-nocrash`, three changes, a second crash; any plant at `default`; `cycles` on any plant, so `an-adopt-never-reaches-a-joiner`'s catch by `each_change_is_eventually_answered` is a dead end at that size, not a cycle check (the round's BA-4); anything on an object store's bucket or in the simulator. The new rule and witness were chosen and raced by the agent that wrote this copy, which wrote none of `../barrier-on-host-asks` nor the round's plants, so no independent round has tried them.
