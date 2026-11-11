# Results of grants-held

Every run below ran on workspace-temper-v2-7 through `ws-run`, on 11 November 2026 at about 5:10 pm New York, at commit
`185c6d1dd` (this model as committed on `work/owners-spec-models`, with only `README.md` and this file changed since), with an
address-space cap (`ulimit -v 12000000`) on a machine other work was sharing, so the seconds are only a guide. Every search ran
to its end; none stopped. No check runs this model yet.

This is the model after decision 191 (l) took owners out (README). The results of the model before it, and of its plant rounds,
are in this file's history at `038dc53fe` and in `RESULTS-round-3.md` and `RESULTS-round-4.md`.

## With no plant

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 105,104 | 145,117 | 10 | 0.4 | 22 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `a_member_deploys_where_the_policy_lets_anyone`, `a_caller_the_policy_permits_answers_a_widening`, `an_agent_answers_where_the_policy_lets_it`, `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |
| `--size=two-versions` | 136,359 | 190,613 | 10 | 0.4 | 22 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `an_agent_answers_where_the_policy_lets_it`, `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |
| `--size=p2` | 135,551 | 189,549 | 10 | 0.5 | 22 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |
| `--size=install` | 25,143 | 40,905 | 10 | 0.1 | 22 hold, 0 fail | `an_agent_answers_where_the_policy_lets_it`, `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |
| `--size=lost-tail` | 200 | 512 | 15 | 0.0 | 22 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `the_role_the_app_calls_owner_passes_to_another`, `a_role_holder_is_erased`, `the_platform_gives_a_role`, `a_member_deploys_where_the_policy_lets_anyone`, `the_approver_gives_a_role`, `a_caller_the_policy_permits_answers_a_widening`, `an_agent_answers_where_the_policy_lets_it`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_lease_comes_back` |
| `--size=adoption` | 1,622 | 6,227 | 19 | 0.0 | 22 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `the_role_the_app_calls_owner_passes_to_another`, `a_role_holder_is_erased`, `the_platform_gives_a_role`, `a_member_deploys_where_the_policy_lets_anyone`, `the_approver_gives_a_role`, `a_caller_the_policy_permits_answers_a_widening`, `an_agent_answers_where_the_policy_lets_it`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_lease_comes_back` |
| `--size=lease` | 15,944 | 71,607 | 23 | 0.1 | 22 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `the_role_the_app_calls_owner_passes_to_another`, `a_role_holder_is_erased`, `the_platform_gives_a_role`, `a_member_deploys_where_the_policy_lets_anyone`, `the_approver_gives_a_role`, `a_caller_the_policy_permits_answers_a_widening`, `an_agent_answers_where_the_policy_lets_it` |

Every witness is reached at some size. Each is unreached only where its size has nothing to reach: `default` serves one
version, so no member deploys and no widening is answered; only `install` starts with no bundle; only `p2` lets an agent
answer; the sizes with no nodes answer nothing; and the node sizes make only plain changes.

`lost-tail`, `adoption` and `lease` reach exactly the states the model reached before decision 191 (l) (200, 1,622 and
15,944): their plain change is the maker's, as the first owner's was, and nothing about nodes changed. `default` and
`two-versions` have more than before (31,637 and 43,445), since the app now has two roles and two kinds of version, and the
install's two entries start the log.

## Each rule taken out

`races`, one thread. 21 races, 0 not as required. Each is the shortest run to the first property its rule names. The first
four rows come from `races --race=<rule>`, the rest from one `races` run.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `the_door_asks_the_served_policy` | `default` | `each_change_was_permitted_by_the_policy_it_was_decided_under` | 2 | 667 |
| `no_kernel_rule_keys_on_a_role_called_owner` | `two-versions` | `each_change_was_permitted_by_the_policy_it_was_decided_under` | 4 | 11,040 |
| `an_apps_forbid_overrides_the_built_ins` | `two-versions` | `each_change_was_permitted_by_the_policy_it_was_decided_under` | 6 | 98,630 |
| `only_a_person_or_their_agent_deploys` | `two-versions` | `only_a_person_or_their_agent_deployed` | 4 | 10,982 |
| `the_maker_brings_the_first_bundle` | `install` | `the_first_bundle_was_its_makers` | 2 | 86 |
| `a_grant_names_a_declared_role` | `install` | `no_grant_came_before_a_bundle_declared_it` | 2 | 127 |
| `an_agent_never_approves` | `default` | `each_approval_was_a_persons_or_the_approvers` | 4 | 22,779 |
| `a_follow_on_never_approves` | `default` | `each_approval_was_a_persons_or_the_approvers` | 4 | 22,779 |
| `no_one_answers_their_own_ask` | `p2` | `no_one_answered_their_own_ask` | 4 | 27,784 |
| `a_link_never_counts_toward_an_approval` | `two-versions` | `no_link_answered` | 6 | 101,302 |
| `an_approval_is_bound_to_its_content` | `two-versions` | `each_approval_took_effect_on_what_it_was_shown` | 4 | 28,243 |
| `a_callers_approval_is_one_the_policy_permits` | `default` | `each_callers_approval_was_one_the_policy_permits` | 4 | 22,737 |
| `the_approver_gives_no_grant_that_reaches_it` | `default` | `no_approver_answer_gave_a_grant_that_reaches_it` | 5 | 58,827 |
| `the_approver_answers_no_ask_of_its_own` | `default` | `the_approver_answered_no_ask_of_its_own` | 5 | 73,884 |
| `the_approver_answers_only_what_it_was_asked` | `default` | `each_approver_answer_follows_its_call` | 4 | 24,214 |
| `an_answer_is_journaled_once` | `default` | `the_approver_is_asked_nothing_it_has_answered` | 5 | 57,126 |
| `only_what_is_in_the_log_decides` | `lost-tail` | `what_a_node_decides_under_is_in_the_log` | 3 | 24 |
| `a_node_keeps_the_newest_it_heard` | `adoption` | `a_nodes_position_never_goes_back` | 6 | 155 |
| `a_change_waits_for_every_node` | `adoption` | `no_node_decides_under_what_an_answered_change_replaced` | 3 | 19 |
| `a_lease_comes_back_only_caught_up` | `lease` | `no_node_decides_under_what_an_answered_change_replaced` | 7 | 967 |
| `a_node_with_no_lease_decides_nothing` | `lease` | `no_node_decides_under_what_an_answered_change_replaced` | 6 | 443 |

What three of the shortest runs are, read from `races --race`:
- `the_door_asks_the_served_policy`: the second person, who holds no role, takes the maker's role owner.
- `no_kernel_rule_keys_on_a_role_called_owner`: the maker deploys content 2, whose statements give the role owner nothing,
  and then takes a role as if holding owner still counted.
- `an_apps_forbid_overrides_the_built_ins`: the maker takes the editor role, deploys content 2, and the platform takes the
  role back, which content 2 forbids.
