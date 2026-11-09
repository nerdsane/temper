# Results of the grants model

Run on a the upstream team workspace at commit `96acf22f`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 32,187 | 49,163 | 10 | 0.6 | 11 hold | `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost` |
| `--size=two-versions` | 44,213 | 68,135 | 10 | 0.6 | 11 hold | `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost` |
| `--size=lost-tail` | 200 | 512 | 15 | 0.0 | 11 hold | `an_owner_gives_ownership_to_another`, `the_last_owner_is_erased`, `the_platform_records_a_new_owner`, `the_approver_gives_a_role`, `an_owner_answers_a_widening`, `a_change_is_answered_with_a_node_behind_it_lost` |
| `--size=adoption` | 1,622 | 6,227 | 22 | 0.1 | 11 hold | `an_owner_gives_ownership_to_another`, `the_last_owner_is_erased`, `the_platform_records_a_new_owner`, `the_approver_gives_a_role`, `an_owner_answers_a_widening`, `a_change_is_answered_with_a_node_behind_it_lost` |
| `--size=lease` | 7,688 | 35,303 | 23 | 0.2 | 11 hold | `an_owner_gives_ownership_to_another`, `the_last_owner_is_erased`, `the_platform_records_a_new_owner`, `the_approver_gives_a_role`, `an_owner_answers_a_widening` |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `each_change_of_owners_was_a_current_owners` | 2 | 318 |
| `default` | `each_change_of_owners_was_a_current_owners` | 4 | 2,190 |
| `default` | `a_live_app_has_an_owner_unless_its_last_was_erased` | 2 | 39 |
| `default` | `each_change_of_owners_was_a_current_owners` | 4 | 4,083 |
| `default` | `each_change_of_owners_was_a_current_owners` | 2 | 196 |
| `default` | `no_one_gave_what_they_may_not_give` | 2 | 366 |
| `default` | `each_approval_was_a_persons_or_the_approvers` | 4 | 4,362 |
| `default` | `each_approval_was_a_persons_or_the_approvers` | 4 | 4,362 |
| `default` | `each_approval_was_a_persons_or_the_approvers` | 6 | 21,783 |
| `two-versions` | `each_approval_took_effect_on_what_it_was_shown` | 4 | 6,053 |
| `default` | `each_approval_of_a_widening_was_an_owners_or_the_approvers` | 6 | 20,957 |
| `default` | `each_change_of_owners_was_a_current_owners` | 4 | 4,942 |
| `default` | `each_approval_was_a_persons_or_the_approvers` | 4 | 7,429 |
| `default` | `the_approver_is_asked_nothing_it_has_answered` | 5 | 12,647 |
| `lost-tail` | `what_a_node_decides_under_is_in_the_log` | 3 | 24 |
| `adoption` | `a_nodes_position_never_goes_back` | 6 | 155 |
| `adoption` | `no_node_decides_under_what_an_answered_change_replaced` | 3 | 19 |
| `lease` | `no_node_decides_under_what_an_answered_change_replaced` | 7 | 598 |
| `lease` | `no_node_decides_under_what_an_answered_change_replaced` | 6 | 313 |

19 rules taken out, 0 not as required.
