# Results of the stream model

Run on a workspace at commit `e8618871a`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 4,794 | 14,574 | 21 | 0.1 | 10 hold | `a_client_is_told_to_read_the_list_again`, `a_preview_stops_at_a_lost_holder`, `a_later_page_is_read_after_a_commit` |
| `--size=reconnect` | 132 | 290 | 12 | 0.1 | 10 hold | `an_item_is_refused_at_delivery`, `two_actors_items_cross`, `a_wait_answers_after_its_revocation_with_nothing`, `a_preview_stops_at_a_lost_holder`, `a_later_page_is_read_after_a_commit` |
| `--size=pages` | 772 | 1,624 | 15 | 0.1 | 10 hold | `two_actors_items_cross`, `a_client_is_told_to_read_the_list_again`, `a_preview_stops_at_a_lost_holder` |
| `--size=preview` | 48 | 117 | 9 | 0.0 | 10 hold | `an_item_is_refused_at_delivery`, `two_actors_items_cross`, `a_client_is_told_to_read_the_list_again`, `a_wait_answers_after_its_revocation_with_nothing`, `a_later_page_is_read_after_a_commit` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `no_item_leaves_after_an_answered_revocation` | 7 | 477 |
| `default` | `no_item_leaves_after_an_answered_revocation` | 6 | 375 |
| `default` | `each_actors_items_come_in_its_log_order` | 8 | 580 |
| `default` | `no_item_is_delivered_before_it_is_confirmed` | 3 | 64 |
| `reconnect` | `no_client_misses_an_item_untold` | 5 | 55 |
| `reconnect` | `no_client_misses_an_item_untold` | 5 | 65 |
| `default` | `a_wait_answers_only_what_may_be_read_at_its_position` | 5 | 195 |
| `pages` | `no_page_runs_past_its_decision` | 2 | 17 |
| `pages` | `no_page_goes_out_after_an_answered_revocation` | 6 | 174 |
| `preview` | `no_preview_leaves_after_an_answered_revocation` | 5 | 37 |
| `preview` | `no_preview_leaves_from_a_node_that_cannot_reply` | 3 | 30 |
| `preview` | `a_preview_commits_nothing` | 2 | 14 |

12 rules taken out, 0 not as required.

## Walked against the code

`models/stream-tie` walked this model's history steps against the code's record actor, control actor and node's grants, built at commit `83b9c6878`, which has main up to `0d854aeba` in it, on `workspace-temper-v2-4`, 9 November 2026. `stream-tie walk`, reading its two rules from `checks/models-of-the-rest/walks.txt`, printed the same as it had at `8772dd60a` before that merge:

```
stream-tie: 300 walks at each of 3 sizes, 36000 steps, 3000 moves written and 3000 landed, 1482 pages that held a move (991 after a cursor), 2727 pages refused (681 with a cursor, 2682 after the answer), 2736 empty pages, 192 of a record not there, 647 read with a write on its way, 600 grants taken and 3167 takes refused, the model and the machine at one on each
stream-tie: without a_page_stops_at_its_decision: pages seed 4: the model's page holds the move at Some((0, 0)), and the machine said Absent { .. }
stream-tie: without each_page_is_decided_again: pages seed 2: the model's page holds the move at Some((0, 2)), and the machine said Refused { .. }
```

So the model and the code agreed on every step walked, and nothing here is a fault of either. Taken out of the model, `an_item_is_decided_at_delivery` parts the walks too, since a page goes through the same egress (`pages seed 2: the model's page holds the move at Some((0, 2)), and the machine said Refused`), and `a_change_waits_for_what_delivers` doesn't (`the walks found the model and the machine at one`), since the barrier that answers a change isn't on `main`. Neither is named in `walks.txt`: the first stands for a stream's delivery and the second for the barrier, and neither is on `main`.

One thing the walk found of the code, which is no fault: `AuthorizedRead::as_left_by`'s cut at the decision's position is never what stops a page. A page and its decision are read from one transaction, so no commit it lists is past where its decision was made, and with that cut taken out the walks still agree. `models/stream-tie/README.md` has that try and the others.
