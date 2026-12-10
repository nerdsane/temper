# Results of grants-held

Every run below ran on workspace-temper-v2-7 through `ws-run`, on 11 November 2026 on 11 November 2026, finishing at 7:45 pm New York (the log's time, by `TZ=America/New_York`),
at commit `7955324fe` on `work/owners-spec-tie` (this model as committed, with only `README.md` and this file changed
since), with an address-space cap (`ulimit -v 12000000`) on a machine other work was sharing, so the seconds are only a guide.
Every search ran to its end; none stopped. `checks/models-of-the-rest/results.txt`'s rows for this model were taken from the
same runs, with `SM_LOG` as check 79 sets it.

This is the model after decisions 191 (l), (p) and (q) took owners out (README). The results of the model before them, and of
its plant rounds, are in this file's history at `038dc53fe` and in `RESULTS-round-3.md` and `RESULTS-round-4.md`.

## With no plant

Four threads each. `long` is `default` with four entries after the install.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 101,995 | 141,071 | 10 | 2.0 | 24 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `the_role_owner_does_nothing_where_the_version_gives_it_nothing`, `a_member_deploys_where_the_policy_lets_anyone`, `a_caller_the_policy_permits_answers_a_widening`, `an_agent_answers_where_the_policy_lets_it`, `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |
| `--size=two-versions` | 132,017 | 185,042 | 10 | 2.7 | 24 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |
| `--size=install` | 23,179 | 38,217 | 10 | 0.2 | 24 hold, 0 fail | `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |
| `--size=second` | 63,672 | 92,715 | 10 | 1.4 | 24 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |
| `--size=lost-tail` | 200 | 512 | 15 | 0.0 | 24 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `the_role_the_app_calls_owner_passes_to_another`, `a_role_holder_is_erased`, `the_platform_gives_a_role`, `the_role_owner_does_nothing_where_the_version_gives_it_nothing`, `a_member_deploys_where_the_policy_lets_anyone`, `the_approver_gives_a_role`, `a_caller_the_policy_permits_answers_a_widening`, `an_agent_answers_where_the_policy_lets_it`, `the_platform_gives_owner_again_once_no_one_holds_it`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_lease_comes_back` |
| `--size=adoption` | 1,622 | 6,227 | 19 | 0.1 | 24 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `the_role_the_app_calls_owner_passes_to_another`, `a_role_holder_is_erased`, `the_platform_gives_a_role`, `the_role_owner_does_nothing_where_the_version_gives_it_nothing`, `a_member_deploys_where_the_policy_lets_anyone`, `the_approver_gives_a_role`, `a_caller_the_policy_permits_answers_a_widening`, `an_agent_answers_where_the_policy_lets_it`, `the_platform_gives_owner_again_once_no_one_holds_it`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_lease_comes_back` |
| `--size=lease` | 15,944 | 71,607 | 23 | 0.3 | 24 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `the_role_the_app_calls_owner_passes_to_another`, `a_role_holder_is_erased`, `the_platform_gives_a_role`, `the_role_owner_does_nothing_where_the_version_gives_it_nothing`, `a_member_deploys_where_the_policy_lets_anyone`, `the_approver_gives_a_role`, `a_caller_the_policy_permits_answers_a_widening`, `an_agent_answers_where_the_policy_lets_it`, `the_platform_gives_owner_again_once_no_one_holds_it` |
| `--size=long` | 3,816,007 | 5,897,066 | 13 | 89.6 | 24 hold, 0 fail | `the_maker_deploys_the_first_bundle`, `the_role_owner_does_nothing_where_the_version_gives_it_nothing`, `a_member_deploys_where_the_policy_lets_anyone`, `a_caller_the_policy_permits_answers_a_widening`, `an_agent_answers_where_the_policy_lets_it`, `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |

Every witness is reached at some size. Each is unreached only where its size has nothing to reach: `default` and `long`
serve one version, so no member deploys, no widening is answered and no agent answers; only `install` starts with no bundle;
the sizes with no nodes answer nothing; and the node sizes make only plain changes.

`lost-tail`, `adoption` and `lease` reach exactly the states the model reached before decision 191 (l) (200, 1,622 and
15,944): their plain change is the maker's, as the first owner's was, and nothing about nodes changed.

## Each rule taken out

`races`, one thread. 20 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `the_authorizer_uses_the_served_policy` | `default` | `each_change_was_permitted_by_the_policy_it_was_decided_under` | 2 | 667 |
| `no_kernel_rule_keys_on_a_role_called_owner` | `two-versions` | `each_change_was_permitted_by_the_policy_it_was_decided_under` | 4 | 10,920 |
| `a_forbid_overrides_a_permit` | `two-versions` | `each_change_was_permitted_by_the_policy_it_was_decided_under` | 4 | 10,854 |
| `only_a_person_or_their_agent_deploys` | `two-versions` | `only_a_person_or_their_agent_deployed` | 4 | 10,862 |
| `the_maker_brings_the_first_bundle` | `install` | `the_first_bundle_was_its_makers` | 2 | 86 |
| `a_grant_names_a_declared_role` | `install` | `no_grant_came_before_a_bundle_declared_it` | 2 | 127 |
| `no_one_answers_their_own_ask` | `default` | `no_one_answered_their_own_ask` | 4 | 22,152 |
| `an_erased_person_makes_no_move` | `two-versions` | `no_erased_person_moved` | 4 | 27,117 |
| `a_link_never_counts_toward_an_approval` | `two-versions` | `no_link_answered` | 6 | 98,398 |
| `an_approval_is_bound_to_its_content` | `two-versions` | `each_approval_took_effect_on_what_it_was_shown` | 4 | 30,830 |
| `a_callers_approval_is_one_the_policy_permits` | `default` | `each_callers_approval_was_one_the_policy_permits` | 4 | 23,076 |
| `nothing_the_approver_answers_reaches_it` | `default` | `no_approver_answer_reached_the_approver` | 5 | 57,590 |
| `the_approver_answers_no_ask_of_its_own` | `default` | `the_approver_answered_no_ask_of_its_own` | 5 | 71,917 |
| `the_approver_answers_only_what_it_was_asked` | `default` | `each_approver_answer_follows_its_call` | 4 | 23,814 |
| `an_answer_is_journaled_once` | `default` | `the_approver_is_asked_nothing_it_has_answered` | 5 | 60,957 |
| `only_what_is_in_the_log_decides` | `lost-tail` | `what_a_node_decides_under_is_in_the_log` | 3 | 24 |
| `a_node_keeps_the_newest_it_heard` | `adoption` | `a_nodes_position_never_goes_back` | 6 | 155 |
| `a_change_waits_for_every_node` | `adoption` | `no_node_decides_under_what_an_answered_change_replaced` | 3 | 19 |
| `a_lease_comes_back_only_caught_up` | `lease` | `no_node_decides_under_what_an_answered_change_replaced` | 7 | 967 |
| `a_node_with_no_lease_decides_nothing` | `lease` | `no_node_decides_under_what_an_answered_change_replaced` | 6 | 443 |
