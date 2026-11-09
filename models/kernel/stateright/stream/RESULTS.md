# Results of the stream model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 4,794 | 14,574 | 21 | 0.1 | 10 hold | `a_client_is_told_to_read_the_list_again`, `a_preview_stops_at_a_lost_holder`, `a_later_page_is_read_after_a_commit` |
| `--size=reconnect` | 132 | 290 | 12 | 0.0 | 10 hold | `an_item_is_refused_at_delivery`, `two_actors_items_cross`, `a_wait_answers_after_its_revocation_with_nothing`, `a_preview_stops_at_a_lost_holder`, `a_later_page_is_read_after_a_commit` |
| `--size=pages` | 772 | 1,624 | 15 | 0.0 | 10 hold | `two_actors_items_cross`, `a_client_is_told_to_read_the_list_again`, `a_preview_stops_at_a_lost_holder` |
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
