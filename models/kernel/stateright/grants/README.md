# The grants model

An app's grants and owners, as entries of its control actor's log: who may give what, what an approval is bound to, who may approve, and what a node may decide under. That is S-POLICY-03, 04, 05, 09, 10 and 11. It is checked to a stated size and proves nothing for any size.

`isolation` has one owner rule and a revoke, in one atomic step, with no approvals. `claims` holds one spend per use of a budget. `barrier-on-host` holds when a change is answered. None of them says what a change may be, or who may make it.

## What it is

Nine callers: two people who can become owners and a member, an agent acting for the first owner, a timer armed by that owner, the app's approver, a guest with only a link, the app, and the platform. Each move is one entry, which lands or is lost, and a node reads the log and decides under the position it heard. A decision a caller asks for is an entry too, answered by a person's move or by the approver's journaled answer.

The agent holds the first owner's grants at the door (decision 134), so while that person owns the app it makes every move they may, changing the owners and giving and taking the role included (Sesh, decision 164 (d), "Everything an owner can"), and the properties count its move as the owner's. It answers no decision: an approval is a person's own (S-POLICY-05). The timer makes no owner's move.

`door` (`Grants::refuses`) is under test. `props.rs` walks the log one entry at a time and judges each on `fold` of what came before it. `fold` is shared with the door, so a mistake in what an entry means is on both sides, and it's kept to a line per entry so it can be read against SPEC.

The door and the nodes are searched apart: `default` and `two-versions` have no nodes and every caller, and `lost-tail`, `adoption` and `lease` have one simple change and nodes. Together the search of 16 million states stopped at 120 s, and it would say nothing more, since no rule here reads both.

## Promises and what fails without each rule

`grants-model rules` lists them, and `races` takes each out and prints the shortest run. All 19 are as required, each the author's own. No plant agent has tried this model.

| Rule | SPEC | What fails without it |
|---|---|---|
| `only_an_owner_changes_the_owners` | S-POLICY-09 | `each_change_of_owners_was_a_current_owners` |
| `no_kernel_rule_keys_on_a_role_called_owner` | S-POLICY-09 | the same |
| `the_last_owner_is_never_taken` | S-POLICY-09 | `a_live_app_has_an_owner_unless_its_last_was_erased` |
| `only_the_platform_records_a_new_owner_after_the_last_is_erased` | S-POLICY-09 | `each_change_of_owners_was_a_current_owners` |
| `the_platform_records_an_owner_only_then` | S-POLICY-09, S-AUTH-03 | the same |
| `a_role_is_given_only_by_who_may_give_it` | S-POLICY-03 | `no_one_gave_what_they_may_not_give` |
| `an_agent_never_approves`, `a_follow_on_never_approves`, `a_link_never_counts_toward_an_approval`, `the_approver_answers_no_ask_of_its_own` | S-POLICY-05, S-POLICY-11 | `each_approval_was_a_persons_or_the_approvers` |
| `an_approval_is_bound_to_its_content` | S-POLICY-05 | `each_approval_took_effect_on_what_it_was_shown` |
| `a_widening_waits_for_an_owner_or_the_approver` | S-POLICY-05, S-POLICY-10 | `each_approval_of_a_widening_was_an_owners_or_the_approvers` |
| `an_ask_about_the_owners_goes_only_to_an_owner` | S-POLICY-10 | `each_change_of_owners_was_a_current_owners` |
| `an_answer_is_journaled_once` | S-POLICY-10 | `the_approver_is_asked_nothing_it_has_answered` |
| `only_what_is_in_the_log_decides` | S-POLICY-04 | `what_a_node_decides_under_is_in_the_log` |
| `a_node_keeps_the_newest_it_heard` | S-POLICY-04 | `a_nodes_position_never_goes_back` |
| `a_change_waits_for_every_node` | S-POLICY-04, S-CLUSTER-01 | `no_node_decides_under_what_an_answered_change_replaced` |
| `a_lease_comes_back_only_caught_up` | S-CLUSTER-01, S-POLICY-04 | the same |
| `a_node_with_no_lease_decides_nothing` | S-POLICY-04 | the same |

An early draft let a read begun before a lease was lost renew that lease: its position could be older than a change answered meanwhile, and the search showed a node deciding under the replaced grant. That is the draft's bug and not SPEC's, whose words are "only once it has adopted every change committed", and `a_lease_comes_back_only_caught_up` is the rule.

## What it leaves out

- **The fence.** A lost entry is a lost tail, with no restore window. `claims` and the log model hold that, and a grant's commit is an ordinary move of the control actor.
- **The barrier's own steps.** A node adopts or it has lost its lease. `barrier-on-host` holds what those are on a host that fences at the reply.
- **Budgets on a grant, and expiry.** U-1 to U-4 under `claims` hold a use. No clock here.
- **An envelope.** The approver may answer a role and a widening, and no ownership. What it may give past that, its kinds, classes and largest budget, isn't here.
- **Raising in general.** S-POLICY-03 is proved per bundle, by `checks/49-no-raising`. A role is one role here, and an app's own action giving a grant by a library follow-on isn't a separate path.
- **An answer's words,** how to revoke it, or how an owner is told.

## How the code is tied

`models/grants-tie` compiles this model's own source and walks it against the code on `main`, in `checks/79-models-of-the-rest`: the control actor's `give`, `take`, `record_owner` and `ask_decision` in `crates/temper-kernel/src/control.rs`, read back by `owners_in`, `grants_in` and `pending_decisions`, and `FollowedGrants` in `crates/temper-kernel/src/grants.rs`, whose `heard` is `a_node_keeps_the_newest_it_heard`. It holds the code to six rules: `only_an_owner_changes_the_owners`, `no_kernel_rule_keys_on_a_role_called_owner`, `the_last_owner_is_never_taken`, `the_platform_records_an_owner_only_then`, `a_role_is_given_only_by_who_may_give_it` and `a_node_keeps_the_newest_it_heard`. Each taken out of this model, and each guard taken out of the code, fails it. Its README says what it doesn't reach and why.

Of the other 13, 12 stand on code that isn't on `main`: `owner_erased` and `accept_diff` are on `work/grants-route` (`docs/NOT-WIRED.md`), nothing answers a pending decision yet and `approvals` is its own unit, no grant is a link's yet, and the barrier and a node's lease are `cluster-and-barrier`'s. The 13th, `only_what_is_in_the_log_decides`, is the host's fence at the reply, which no guard of ours makes. No scenario names a rule of this model. `docs/MODELS.md` says the same for each model.

## Runs

```sh
cargo run --release --offline --locked -- check                     # the door, every caller
cargo run --release --offline --locked -- check --size=two-versions # a version moving under an approval
cargo run --release --offline --locked -- check --size=adoption     # what two nodes do with a change
cargo run --release --offline --locked -- check --size=lease        # and with a lapse
cargo run --release --offline --locked -- check --size=lost-tail    # a commit that never lands
cargo run --release --offline --locked -- races
```
