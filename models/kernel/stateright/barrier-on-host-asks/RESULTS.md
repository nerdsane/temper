# barrier-on-host-asks: runs

10 November 2026, on workspaces temper-v2-4 (the gate's rows and the calibration) and temper-v2-9 (the other sizes), through `./results.sh`, on this folder as committed. Each run's line is in `runs.log`, which git leaves out. Nothing here is a proof. "holds" means the search finished with the property holding at that size. "no result" means the search stopped, which is never a pass. Every witness was reached in every run below, unless its row says not.

## The gate's size

`default` is 3 lives (two up, one that may join at any moment), the control actor c and one actor b, 1 change with 2 tries, 1 move, 1 handler read, 1 task reply, 1 steal, no crash and 1 hand-off. `checks/79-models-of-the-rest` pins these three rows.

| Run | States | s | Result |
|---|---|---|---|
| `check --size=default` | 9,962,652 | 89.5, BFS, 4 threads | every property holds, every witness reached |
| `cycles --size=default` | 9,962,652 | 174.5, one thread | no state reaches itself, so every run ends and `each_change_is_eventually_answered` is exact here |
| `races` | | | 17 races, 0 not as required |

## Each rule, taken out

Each race is a shortest run, breadth first on one thread, to the first property its rule names failing. `race` is `base` with no crash.

| Rule | Size | Fails | Steps | States searched |
|---|---|---|---|---|
| `only_a_checked_change_moves_the_pointer` | race | nothing takes effect before its commit | 7 | 2,557 |
| `a_node_adopts_only_what_the_pointer_names` | race | nothing takes effect before its commit | 7 | 2,976 |
| `a_claim_reads_the_pointer_before_it_serves` | race | moves | 17 | 237,382 |
| `the_ack_waits_for_running_handlers` | race | moves | 14 | 85,812 |
| `the_ack_waits_for_writes_on_the_wire` | race-steal2-notask-noread | moves | 15 | 87,607 |
| `the_ack_waits_for_replies_to_be_checked` | race | replies | 13 | 57,991 |
| `a_count_needs_the_owners_stored_snapshot` | race | moves | 14 | 72,300 |
| `a_count_needs_the_owners_ack` | race | moves | 11 | 25,339 |
| `a_hand_off_waits_for_its_write` | race | moves | 14 | 103,396 |
| `no_count_or_answer_before_the_swap` | race | moves | 17 | 291,602 |
| `a_reply_checks_the_owner` | race | replies | 14 | 74,311 |
| `a_reply_waits_until_what_it_covers_is_stored` | race | moves | 15 | 502,270 |
| `a_reply_joins_no_check_already_passed` | race-slow-nomove | reads | 17 | 63,841 |
| `a_task_reply_checks_the_owner` | race | reads | 13 | 34,605 |
| `a_life_stores_its_record_before_it_claims` | race-join-nomove-notask | replies (moves hold there: no move at that size) | 18 | 313,999 |
| `the_list_is_read_after_the_swap` | race-join-nomove-notask | replies (moves hold there) | 18 | 217,924 |
| `the_list_keeps_every_life` | base | moves | 12 | 126,583 |

`the_list_keeps_every_life` first ran at `race` and was not as required: with no crash every listed life is up, so the rule has nothing to keep. It runs at `base`, which has a crash.

What the runs show, in words:

- **A handler running across the adopt (must-change 2).** A handler starts on b under the old rules. Its node adopts the change and, without the rule, acks. The answer goes, the handler returns, and its write lands under the old rules in an area a restore carries.
- **The list's two orders (must-change 1).** A life joins, claims b and reads the pointer before it moves. The holder's list leaves that life out, either because its record wasn't stored yet or because the list was read before the swap. The other lives ack, the answer goes, and the joiner answers a read of b under the old rules.
- **A task's reply (must-change 4).** A replaced node, never on the new rules, answers a stream page under the old rules after the answer, because the page left without the owner check.
- **G-RELEASED.** Its races name `nothing_takes_effect_before_its_commit`, S-POLICY-04's promise of that name, and it fails in 7 steps. These races didn't search for the three promises without it. In `../barrier-on-host` those held without it, even at two changes with hand-offs cut (the review's runs, `../barrier-on-host/RESULTS.md`), because a change's id is never reused there. A build that names changes by a position a dropped change can leave free to reuse has no such cover (the older model's P4).

## Other sizes

| Run | States | s | Result |
|---|---|---|---|
| `race` (no crash) | 912,493 | 7.1, DFS | holds |
| `base` (2 lives, a crash) | 5,030,088 | 21.3, DFS | holds |
| `race-join-nomove-notask` | 390,289 | 2.8, DFS | holds |
| `race-steal2-notask-noread` | 1,009,618 | 7.5, DFS | holds |
| `race-slow-nomove` (the reply in its own step) | 168,220 | 1.3, DFS | holds, `a_reply_leaves_after_the_answer_for_older_rules` reached |
| `base-spare` (a restart after a crash) | more than 66,023,224 | 900.1, DFS | stopped at its limit: no result. No property failed in the states it reached |

## Not run

Two changes at all (`default-two-nohandoff` was still running when this landed), three nodes up (`base-n3-nocrash`) and a third actor (`base-g-nocrash`), likewise still running; `base-spare` to its end; two changes with hand-offs, which `../barrier-on-host` checks in full; three changes; a second crash; any size with every word at once; anything on a real bucket or in the simulator. This model's rules were chosen and raced by the agent that wrote it, which also reviewed `../barrier-on-host`, so no independent plant round has run on it.
