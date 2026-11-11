# Results of grants-held

Every run below ran on workspace-temper-v2-2 through `ws-run`, on 10 November 2026 between 03:32 and 03:44 UTC, at commit `038dc53fe` (this model as committed, with only `README.md` and this file changed since), with an address-space cap (`ulimit -v 12000000`) on a machine other work was sharing, so the seconds are only a guide. Every search ran to its end; none stopped. No check runs this model yet: its rows for `checks/models-of-the-rest/results.txt`, which would pin each word and state count of the five sizes and the races, change a check, so they wait for Sesh's words (`run/LANDING.md` rule 7) on branch `work/models-held-a-pins`.

## With no plant, at `../grants`'s sizes

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 31,637 | 48,307 | 10 | 0.6 | 20 hold | `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` |
| `--size=two-versions` | 43,445 | 66,936 | 10 | 0.7 | 20 hold | the same four |
| `--size=lost-tail` | 200 | 512 | 15 | 0.0 | 20 hold | `an_owner_gives_ownership_to_another`, `the_last_owner_is_erased`, `the_platform_records_a_new_owner`, `the_approver_gives_a_role`, `an_owner_answers_a_widening`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_lease_comes_back` |
| `--size=adoption` | 1,622 | 6,227 | 22 | 0.1 | 20 hold | the same seven |
| `--size=lease` | 15,944 | 71,607 | 23 | 0.4 | 20 hold | `an_owner_gives_ownership_to_another`, `the_last_owner_is_erased`, `the_platform_records_a_new_owner`, `the_approver_gives_a_role`, `an_owner_answers_a_widening` |
| `--size=long` | 847,704 | | | | 20 hold | the four of `default` |
| `--size=lease --set ENTRIES=3 --set LEASES_LOST=2 --set TAILS_LOST=1` | 1,747,198 | | | | 20 hold | the five of `lease` |

The last two are the round's two controls with a bound lifted, run by the plants harness (its lines give no generated count or depth). Each witness `../grants` reaches at a size is reached here at it. The two new witnesses are unreached only where their size has nothing to reach: `default`, `two-versions` and `long` have no nodes, so nothing is answered, and only `lease` loses a lease.

Against `../grants`: `default` and `two-versions` have fewer states (32,187 and 44,213 there), since an approver's answer now waits for its call; `lease` has about twice as many (7,688 there), for the ghost `NodeView::lapsed_at`, how long the log was when a lease ran out, which only `a_renewed_node_has_adopted_every_change_committed_meanwhile` reads; `lost-tail` and `adoption` are the same.

## Each rule taken out

`races`, one thread. 20 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `only_an_owner_changes_the_owners` | `default` | `each_change_of_owners_was_a_current_owners` | 2 | 318 |
| `no_kernel_rule_keys_on_a_role_called_owner` | `default` | `each_change_of_owners_was_a_current_owners` | 4 | 2,174 |
| `the_last_owner_is_never_taken` | `default` | `a_live_app_has_an_owner_unless_its_last_was_erased` | 2 | 39 |
| `only_the_platform_records_a_new_owner_after_the_last_is_erased` | `default` | `each_change_of_owners_was_a_current_owners` | 4 | 4,048 |
| `the_platform_records_an_owner_only_then` | `default` | `each_change_of_owners_was_a_current_owners` | 2 | 196 |
| `a_role_is_given_only_by_who_may_give_it` | `default` | `no_one_gave_what_they_may_not_give` | 2 | 366 |
| `an_agent_never_approves` | `default` | `each_approval_was_a_persons_or_the_approvers` | 4 | 4,316 |
| `a_follow_on_never_approves` | `default` | `each_approval_was_a_persons_or_the_approvers` | 4 | 4,316 |
| `a_link_never_counts_toward_an_approval` | `default` | `each_approval_was_a_persons_or_the_approvers` | 6 | 21,317 |
| `an_approval_is_bound_to_its_content` | `two-versions` | `each_approval_took_effect_on_what_it_was_shown` | 4 | 5,870 |
| `a_widening_waits_for_an_owner_or_the_approver` | `default` | `each_approval_of_a_widening_was_an_owners_or_the_approvers` | 6 | 20,491 |
| `an_ask_about_the_owners_goes_only_to_an_owner` | `default` | `each_change_of_owners_was_a_current_owners` | 5 | 13,722 |
| `the_approver_answers_no_ask_of_its_own` | `default` | `each_approval_was_a_persons_or_the_approvers` | 5 | 18,694 |
| `the_approver_answers_only_what_it_was_asked` (new) | `default` | `each_approver_answer_follows_its_call` | 4 | 4,507 |
| `an_answer_is_journaled_once` | `default` | `the_approver_is_asked_nothing_it_has_answered` | 5 | 12,383 |
| `only_what_is_in_the_log_decides` | `lost-tail` | `what_a_node_decides_under_is_in_the_log` | 3 | 24 |
| `a_node_keeps_the_newest_it_heard` | `adoption` | `a_nodes_position_never_goes_back` | 6 | 155 |
| `a_change_waits_for_every_node` | `adoption` | `no_node_decides_under_what_an_answered_change_replaced` | 3 | 19 |
| `a_lease_comes_back_only_caught_up` | `lease` | `no_node_decides_under_what_an_answered_change_replaced` | 7 | 967 |
| `a_node_with_no_lease_decides_nothing` | `lease` | `no_node_decides_under_what_an_answered_change_replaced` | 6 | 443 |

The two approver races that went through an answer of the approver's, `an_ask_about_the_owners_goes_only_to_an_owner` and `the_approver_answers_no_ask_of_its_own`, take one step more than in `../grants` (5, not 4), the call.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/grants.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, here a copy taken from `work/plant-round-2` at `d566795cf`, the same file as main's), one thread unless the row says four, each failing property searched again for its shortest run. Every plant's text occurs once in this model as in `../grants`, so none had to be rewritten. Two runs are new: `the-approver-is-never-called-unguarded`, the round's plant with this model's new rule out as well, and `the-barrier-never-answers-adoption`, the same plant at `adoption`. The round's `+probe` rows aren't run: each probe is one of this model's own properties, so the plain plant reads it.

| Plant | Size | Caught by (shortest steps) | In `../grants` |
|---|---|---|---|
| `control`, `control-two-versions`, `control-lost-tail`, `control-adoption`, `control-lease` | each named | hold: 31,637, 43,445, 200, 1,622 and 15,944 states | hold |
| `control-long` | `long`, four threads | holds, 847,704 states | holds |
| `control-lease-bounds-lifted` | `lease` ENTRIES=3 LEASES_LOST=2 TAILS_LOST=1, four threads | holds, 1,747,198 states | holds |
| `last-owner-counted-with-the-erased` | `default` | `no_move_takes_the_last_live_owner` (6), `a_live_app_loses_its_last_live_owner_only_to_an_erasure` (6) | NOT CAUGHT |
| `a-member-deploys` | `default` | `each_deploy_was_an_owners` (2) | NOT CAUGHT |
| `a-member-makes-a-link` | `default` | `each_link_change_was_an_owners` (2) | NOT CAUGHT |
| `a-member-takes-a-role` | `default` | `each_role_taken_was_an_owners` (4) | NOT CAUGHT |
| `the-approver-is-never-called` | `default` | NOT CAUGHT, and rightly (13,569 states; `the_approver_gives_a_role` not reached) | NOT CAUGHT |
| `the-approver-is-never-called-unguarded` | `default`, without `the_approver_answers_only_what_it_was_asked` | `each_approver_answer_follows_its_call` (4) | (no such rule there) |
| `approval-bound-to-the-content-at-its-ask` | `two-versions` | `each_approval_took_effect_on_what_it_was_shown` (6) | the same (6) |
| `platform-records-an-owner-beside-one-live-owner` | `default` | `each_change_of_owners_was_a_current_owners` (2) | the same (2) |
| `an-erased-owner-still-acts` | `default` | `each_change_of_owners_was_a_current_owners` (4), and seven more (4 to 6), three of them new | the same (4), and four more |
| `a-lost-change-stays-in-the-doors-view` | `default` TAILS_LOST=1 | `each_change_of_owners_was_a_current_owners` (4), and ten more (4 to 6), five of them new | the same (4), and five more |
| `fold-forgets-a-revocation` | `default` | `the_projection_is_what_the_log_says` (4) | NOT CAUGHT, explained |
| `answer-counts-a-read-served-not-heard` | `adoption` | `no_node_decides_under_what_an_answered_change_replaced` (5) | the same (5) |
| `renew-before-adopting-the-read-on-its-way` | `lease` | `a_renewed_node_has_adopted_every_change_committed_meanwhile` (5), `no_node_decides_under_what_an_answered_change_replaced` (8) | the second (8) |
| `renew-one-change-behind` | `lease` | `a_renewed_node_has_adopted_every_change_committed_meanwhile` (4), `no_node_decides_under_what_an_answered_change_replaced` (7) | the second (7) |
| `renew-caught-up-to-what-is-answered` | `lease` ENTRIES=3 | `a_renewed_node_has_adopted_every_change_committed_meanwhile` (4) | NOT CAUGHT, explained |
| `hear-renews-a-lost-lease` | `lease` | `no_node_decides_under_what_an_answered_change_replaced` (8) | the same (8) |
| `the-barrier-never-answers` | `lease` | `a_change_every_node_has_adopted_can_be_answered` (5) | no property; one witness unreached |
| `the-barrier-never-answers-adoption` | `adoption` | `a_change_every_node_has_adopted_can_be_answered` (6) | not run there; the round notes its only witness of an answer is unreached at `adoption` anyway |

So every plant of the round that breaks a promise SPEC makes is caught by a property, with a run, and the one that isn't now breaks none.

**`the-approver-is-never-called` is not caught, and shouldn't be.** On `../grants` it was "the approver is never called, and its answers still commit". Here an answer can't commit without its call, so the same edit is an approver that never answers, and S-POLICY-10 allows that: a request the approver "fails to answer ... waits for an owner", and an owner may always answer. Nothing but the witness `the_approver_gives_a_role` moves, which would be enough for `checks/79-models-of-the-rest` to fail on it, a word that moved, once this model's rows are there. With the new rule out as well, `-unguarded`, it is the round's plant again, and fails in 4 steps: an ask, it lands, the approver's answer to it with no call, it lands.

The shortest runs, in this model's steps:

- `last-owner-counted-with-the-erased`: `GiveOwner { by: FirstOwner, to: SecondPerson }`, land, `Erased(FirstOwner)`, land, `TakeOwner { by: SecondPerson, from: SecondPerson }`, land. Two owners' rows, one live, and the live one is taken.
- `fold-forgets-a-revocation`: `GiveRole { by: FirstOwner, to: FirstOwner }`, land, `TakeRole { by: FirstOwner, from: FirstOwner }`, land: `fold` still has the role and `read_back` doesn't.
- `renew-caught-up-to-what-is-answered`: `GiveRole { by: FirstOwner, to: Member }`, `LoseLease(0)`, the role lands, `Renew(0)` at position 0 with the role committed while it was out and not yet answered.
- `the-barrier-never-answers`: `GiveRole`, land, `Read(0)`, `Hear(0, 0)`, `LoseLease(1)`: node 0 has the change, node 1 has lost its lease, and `Answer(0)` still can't be taken.

## Not run

The ties (`models/grants-tie` walks `../grants`, not this model); `races` at any size but each rule's own; any plant at `long` or at two lapses; a cycles check, which `a_change_every_node_has_adopted_can_be_answered` stands in for: it says the answer can go once its nodes have the change, not that every run reaches that point. This model's additions were written by the agent that reran the round's plants on it, so its own rules and properties have had no independent plant round.

## Plant round 3 (10 November)

**Readings from plant round 3 (`RESULTS-round-3.md`).** Four things this model doesn't read, each shown by a run:

- **F1.** An approver's call is kept by position only, so after a lost tail one decision id names two asks, and with the call sent before its ask lands the approver's answer about one ask commits to the other (7 steps, `default` TAILS_LOST=1). S-POLICY-10 sends "the decision's id and content hash". Proposed: a ghost of each call's position and ask, and `each_approver_answer_answers_the_ask_it_was_sent`; it holds with no plant and catches the plant.
- **F2.** Nothing says a node holding its lease catches up: with reads served from a node's own copy no change is ever answered and every property holds (S-POLICY-04: a change "applies to every move and read decided after it is answered, on any node"). Proposed: `a_node_holding_its_lease_can_catch_up`, read through `next_state` as G-6's is; it holds with no plant and catches the plant in 2 steps.
- **F3.** With no plant, the approver is called about an ownership ask (3 steps); S-POLICY-10 sends such a request "only to an owner". Proposed: no `AskApprover` for an ownership ask, and `no_ask_about_the_owners_goes_to_the_approver`.
- **F4.** With no plant, an erased person answers by a role they hold (8 steps, `long`): the door's and `each_approval_was_a_persons_or_the_approvers`' role half don't read erasure (S-POLICY-09: "a pseudonym no one can act as"). Proposed: `an_erased_person_makes_no_move`, and the role half reading erasure.

And a reading for Sesh: `each_change_of_owners_was_a_current_owners` counts only a person's own move, while G-3 to G-5 count an agent acting for an owner (decision 134). Whether changing the owners is reserved for a person decides which is right.

F3 and F4 against the code (read, not run): on `main` neither has a path, since no move answers a pending decision and nothing calls an approver (`crates/temper-kernel/src/control.rs:12-13`), and a pending decision asks only a move or a read. On the approvals unit's branch `work/approvals-build`, `route_of` sends the approver no ownership or approver ask (`approvals.rs:1310-1329`), and only a current owner answers (`approvals.rs:1541`), so the model's role-holder answer is wider than that code.

## Plant round 3's findings, closed (models-round4, 10 November)

F1 and F2 are in the model now (README, "From the third plant round"): F1's ghost and `each_approver_answer_answers_the_ask_it_was_sent`, F2's `a_node_holding_its_lease_can_catch_up`. F3 and F4, and round 4's `an_owner_may_always_answer_a_pending_ask`, are held for Sesh on `work/models-round4-grants-held` (the rule-11 review, `run/reviews/work-models-round4-5096a6bba.md`, found F3's and F4's guards narrow what the model reads). Runs on workspace-temper-v2-10 through `run/ws-run` (a run slot), at `work/models-round4` 192b83ac2:

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 31,637 | 22 hold | the four node witnesses, as before |
| `two-versions` | 43,445 | 22 hold | the same four |
| `lost-tail` | 200 | 22 hold | the same seven as before |
| `adoption` | 1,622 | 22 hold | the same seven |
| `lease` | 15,944 | 22 hold | the five door witnesses, as before |
| `long` | 847,704 | 22 hold | the four node witnesses |
| `default --set TAILS_LOST=1` | 63,274 | 22 hold | the four node witnesses |
| `two-versions --set TAILS_LOST=1` | 86,890 | 22 hold | the four node witnesses |

The counts are those before: F1's ghost adds no state. `races`: 20 races, each as required.

Plant round 3's thirteen plants, rerun by its own harness: each caught where it was, and its two misses now caught: `approver-called-about-an-ask-on-its-way` by `each_approver_answer_answers_the_ask_it_was_sent` (7) at both TAILS_LOST=1 sizes, and `a-read-serves-the-nodes-own-copy` by `a_node_holding_its_lease_can_catch_up` (2) at `lost-tail`, `adoption` and `lease`. `the-barrier-asks-only-the-first-node` still holds at `lost-tail`, which has one node. This model's own 25 plants (`plants.py`, `a-lost-change-stays-in-the-doors-view` re-anchored past F1's ghost): each as the table above records, `the-approver-is-never-called` still not caught, rightly. Round 3's two readings that fail with no plant, F3 and F4, still fail here: the model allows both until Sesh decides the held change.

## The agent acting for an owner (Sesh, decision 164 (d), 10 and 11 November)

The door, as `../grants`'s, gives the agent acting for the first owner that owner's powers while they own the app (`Who::holds_the_grants_of`); `each_change_of_owners_was_a_current_owners` and `no_one_gave_what_they_may_not_give` count its move as the owner's (`by_an_owner`); G-3 to G-5's `an_owners_move` is `by_an_owner` or the first owner's timer, as it was. Run on workspace-temper-v2-7 through `ws-run` on 11 November 2026, 02:52 to 03:09 UTC, at `48d407349` (this change merged with main's F1 and F2), four threads; the plants by their own harnesses. Every search ran to its end.

| Arguments | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `--size=default` | 68,399 | 22 hold | the four node witnesses, as before |
| `--size=two-versions` | 94,755 | 22 hold | the same four |
| `--size=lost-tail` | 200 | 22 hold | the same seven as before |
| `--size=adoption` | 1,622 | 22 hold | the same seven |
| `--size=lease` | 15,944 | 22 hold | the five door witnesses, as before |
| `--size=long` | 2,373,925 | 22 hold | the four node witnesses |
| `--size=default --set TAILS_LOST=1` | 136,798 | 22 hold | the four node witnesses |
| `--size=two-versions --set TAILS_LOST=1` | 189,510 | 22 hold | the four node witnesses |

The door's sizes reach about twice the states (31,637, 43,445, 847,704, 63,274 and 86,890 before), since the agent now has moves; every property's and witness's word is as it was, and the node sizes are unchanged, as only the first owner moves there. `races`: 20, 0 not as required. `checks/models-of-the-rest/results.txt` pins the two new counts of the door's sizes, every word checked against this run's.

`plants.py`: every plant caught as before, by the same properties at the same lengths, `the-approver-is-never-called` not caught, rightly, and `the-approver-is-never-called-unguarded` caught by `each_approver_answer_answers_the_ask_it_was_sent` (4) beside `each_approver_answer_follows_its_call` (4). `control-long` 2,373,925 states and `control-lease-bounds-lifted` 1,747,198.

`plants-round-3.py`: each plant where the section above has it, with one change. `an-agent-for-an-owner-adds-an-owner` is not caught now (68,399 states, the control's): its edit gives the agent for a live owner the power to add an owner, which is what the door does since decision 164 (d), so it changes nothing; that was the round's question for Sesh, answered. The two readings that add F1's ghost, `reading-the-approvers-answer-commits-to-what-it-was-sent` and its `-with-the-early-call`, no longer apply: the model holds that ghost now, so their text is not there, at main's `065bd1af4` as here.

`plants-round-4.py`: each as `RESULTS-round-4.md` has it, but `an-agent-for-an-erased-owner-keeps-the-owners-powers`, whose edit is re-anchored on the door's line as decision 164 (d) writes it, the same defect (the agent also acts while its owner's row stands erased). It is caught by `each_change_of_owners_was_a_current_owners` (4) and more at `default` and `two-versions`, where before it was caught in 2: an agent's change of the owners was a failure on its own then, and now it takes the erasure first.
