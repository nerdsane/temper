# Results of the grants model

Run on a workspace at commit `e8618871a`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 32,187 | 49,163 | 10 | 1.0 | 11 hold | `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost` |
| `--size=two-versions` | 44,213 | 68,135 | 10 | 1.0 | 11 hold | `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost` |
| `--size=lost-tail` | 200 | 512 | 15 | 0.1 | 11 hold | `an_owner_gives_ownership_to_another`, `the_last_owner_is_erased`, `the_platform_records_a_new_owner`, `the_approver_gives_a_role`, `an_owner_answers_a_widening`, `a_change_is_answered_with_a_node_behind_it_lost` |
| `--size=adoption` | 1,622 | 6,227 | 22 | 0.2 | 11 hold | `an_owner_gives_ownership_to_another`, `the_last_owner_is_erased`, `the_platform_records_a_new_owner`, `the_approver_gives_a_role`, `an_owner_answers_a_widening`, `a_change_is_answered_with_a_node_behind_it_lost` |
| `--size=lease` | 7,688 | 35,303 | 22 | 0.1 | 11 hold | `an_owner_gives_ownership_to_another`, `the_last_owner_is_erased`, `the_platform_records_a_new_owner`, `the_approver_gives_a_role`, `an_owner_answers_a_widening` |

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

## Walked against the code

`models/grants-tie` walks this model's own source against the control actor and two nodes' `FollowedGrants` on `main`, in `checks/79-models-of-the-rest`. Run on a workspace at commit `baffc67c5`, 9 November 2026, in 46 s of wall clock on a shared machine, and again at `6a032f126`, once main's control actor answered on its node's rows, in 56 s, with the same line:

```
grants-tie: walks at [("default", 3000), ("long", 3000), ("lost-tail", 400), ("adoption", 400)], 82627 steps, 22600 rows landed, 8858 refusals, 4673 changes of owners, 6484 roles given, 85 last owners kept, 192 platform records refused, 311 refusals of a role called owner, 304 tails lost, 269 older answers heard, 10992 answers decided under, the model and the machine at one on each, and with each of the 6 rules taken out of the model a walk finds the machine keeping it
```

The six are `only_an_owner_changes_the_owners`, `no_kernel_rule_keys_on_a_role_called_owner`, `the_last_owner_is_never_taken`, `the_platform_records_an_owner_only_then`, `a_role_is_given_only_by_who_may_give_it` and `a_node_keeps_the_newest_it_heard`. Each guard they stand for, taken out of `control.rs` or `grants.rs` on a scratch commit, made the walk exit 1 too. The tie's README has the line each printed, both ways.

It found the model and the code at one on each rule it walks. They differ on two moves SPEC says nothing of, which the walk leaves out: a giving of what its holder already holds, which this model's door refuses as no change and the code writes as a second row, read back as the same holders, and the role given to a guest, whom the kernel has as a person and this model as a link alone. Neither is a finding against SPEC.

## The agent acting for an owner (Sesh, decision 164 (d), 10 November)

With "Everything an owner can", the door gives the agent acting for the first owner that owner's powers while they own the app (`Who::holds_the_grants_of`), and `each_change_of_owners_was_a_current_owners` and `no_one_gave_what_they_may_not_give` count its move as the owner's. Run on workspace-temper-v2-7 through `ws-run`, 10 November 2026, at `ea8fc5af0` and again by the plants harness at `d1bebf68f` (the same model source), four threads. Every search ran to its end.

| Arguments | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `--size=default` | 69,111 | 11 hold | `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost` |
| `--size=two-versions` | 95,751 | 11 hold | the same two |
| `--size=lost-tail` | 200 | 11 hold | as before |
| `--size=adoption` | 1,622 | 11 hold | as before |
| `--size=lease` | 7,688 | 11 hold | as before |

The door's sizes reach about twice the states (32,187 and 44,213 before), since the agent now has moves; every property's and witness's word is as it was, and the node sizes are unchanged, as only the first owner moves there. `races`: 19, 0 not as required. `checks/models-of-the-rest/results.txt` pins the two new counts.

`plant-round-2/plants.py grants` (its harness and plants as on main): each plant is caught or not caught as the round found it, at the same lengths (`approval-bound-to-the-content-at-its-ask` 6, `platform-records-an-owner-beside-one-live-owner` 2, `an-erased-owner-still-acts` and `a-lost-change-stays-in-the-doors-view` 4 to 6, `answer-counts-a-read-served-not-heard` 5, `renew-before-adopting-the-read-on-its-way` 8, `renew-one-change-behind` 7, `hear-renews-a-lost-lease` 8; the four `+probe` rows and `control+probes` as before), and the eight it found not caught are still not caught here, the findings `../grants-held` answers. `control-long` holds at 2,417,579 states (873,559 before) and `control-lease-bounds-lifted` at 289,814.

`models/grants-tie` walked this source against the code at `ea8fc5af0` (control.rs's `is_owner` reading `holds_the_grants_of`), exit 0:

```
grants-tie: walks at [("default", 3000), ("long", 3000), ("lost-tail", 400), ("adoption", 400)], 81825 steps, 22600 rows landed, 8056 refusals, 6013 changes of owners, 7684 roles given, 175 last owners kept, 161 platform records refused, 311 refusals of a role called owner, 304 tails lost, 269 older answers heard, 10992 answers decided under, the model and the machine at one on each, and with each of the 6 rules taken out of the model a walk finds the machine keeping it
```
