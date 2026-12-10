# Plant round 3 on grants-held

An independent plant round, by an agent that wrote neither this model nor `../grants`. The plants are in `plants-round-3.py` beside this file, each an exact edit to a scratch copy, run by `../plant-round-3/plants.py`: one search thread, each failing property searched again for its shortest run (`--stop`). They were written and committed (`75a8bdfdf`) before this model's `plants.py` or `../plant-round-2/plants/grants.py` was read; this model's `RESULTS.md`, which names the second round's plants, was read first. A plant named `reading-...` changes no step: it adds a property this model doesn't have, to show whether the model as it stands allows what SPEC rules out. No file of the model changed.

**What ran:** on workspace-temper-v2-4, through `run/ws-run` (a run slot, `ulimit -v 40000000`, 8 GB per search), 10 November 2026: the control and the thirteen plants at `75a8bdfdf`, and the four readings for the two plants not caught at `4f8e600c6` (the same model source). Every search ran to its end. Sizes are the README's five (`default`, `two-versions`, `lost-tail`, `adoption`, `lease`), each plant at those its edit can act at, `long` for the control and one reading, and a lost tail (`TAILS_LOST=1`) or a third entry where a plant names it. Log on the workspace: `~/plant-round-3-grants-held.log`; each plant's output under `~/.local/state/plant-round-3/out/grants-held/`.

## Sanity: no plant

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 31,637 | 20 hold | `a_node_decides_under_a_grant_it_has_adopted`, `a_change_is_answered_with_a_node_behind_it_lost`, `a_change_is_answered`, `a_lease_comes_back` (no nodes) |
| `two-versions` | 43,445 | 20 hold | the same four |
| `lost-tail` | 200 | 20 hold | the five authorizer witnesses, `a_change_is_answered_with_a_node_behind_it_lost`, `a_lease_comes_back` |
| `adoption` | 1,622 | 20 hold | the same seven |
| `lease` | 15,944 | 20 hold | the five authorizer witnesses (plain changes only) |
| `long` | 847,704 | 20 hold | the four of `default` |

The same counts as `RESULTS.md`. Each witness is reached at some size: the five authorizer witnesses at `default`, the four node witnesses at `lease`. So none of the 20 properties holds for want of a run.

## The plants

| Plant | What it does, and the SPEC row | Size | Caught by (shortest steps) |
|---|---|---|---|
| `anyone-answers-a-role-ask` | the authorizer lets a person with no grant answer an ask for the role (S-POLICY-05's variant, S-POLICY-03) | `default`, `two-versions` | `each_approval_was_a_persons_or_the_approvers` (4) |
| `approvers-answer-not-bound-to-content` | the approver's path drops the content check a person's answer keeps (S-POLICY-05) | `default`, `two-versions` | `each_approval_took_effect_on_what_it_was_shown` (5) |
| `a-person-answers-what-the-approver-answered` | a person's answer checks only persons' earlier answers (S-POLICY-05, S-POLICY-10) | `default`, `two-versions` | `each_decision_is_answered_once` (7) |
| `an-agent-deploys-for-an-erased-owner` | an agent or timer of the first owner deploys, its owner read from the rows without the erasure (S-POLICY-10, S-POLICY-09, decision 134) | `default`, `two-versions` | `each_deploy_was_an_owners` (4): `Erased(FirstOwner)`, land, `Deploy { by: AgentForFirstOwner }`, land |
| `an-agent-for-an-owner-adds-an-owner` | decision 134 read at the owners: an agent for a live owner gives ownership (S-POLICY-09) | `default` | `each_change_of_owners_was_a_current_owners` (2): a reading question, below |
| `the-approvers-yes-on-a-role-also-makes-an-owner` | the projection takes the approver's yes on a role as ownership too (S-POLICY-10's variant: a grant wider than asked) | `default`, `two-versions` | `the_projection_is_what_the_log_says` (5), and nothing else |
| `approver-called-about-an-ask-on-its-way` | the kernel calls the approver about an ask still on its way; it is lost, another ask lands at its position, and the approver's answer commits to that one (S-POLICY-10, S-POLICY-04) | `default` TAILS_LOST=1, `two-versions` TAILS_LOST=1 | **NOT CAUGHT** (121,590 and 165,861 states) |
| `the-barrier-counts-a-node-at-the-change-as-past-it` | off by one: a node at the change's own position counts as having adopted it (S-POLICY-04, S-CLUSTER-01) | `lost-tail`, `adoption`, `lease` | `no_node_decides_under_what_an_answered_change_replaced` (3): `GiveRole`, land, `Answer(0)` |
| `the-barrier-asks-only-the-first-node` | the barrier's membership is a node short (S-POLICY-04, S-CLUSTER-01) | `adoption` | `no_node_decides_under_what_an_answered_change_replaced` (5) |
| | | `lease` | the same (4) |
| | | `lost-tail` | not caught, and can't be: one node there, so the edit changes nothing (200 states) |
| `renew-caught-up-to-the-lapse` | a lapsed node renews once it has what was committed before its lapse (S-POLICY-04) | `lease`, `lease` ENTRIES=3 | `a_renewed_node_has_adopted_every_change_committed_meanwhile` (4), `no_node_decides_under_what_an_answered_change_replaced` (7) |
| `a-read-serves-the-nodes-own-copy` | a node's read of the control log is served from its own copy, so it never adopts a change (S-POLICY-04: no decision cache; S-CLUSTER-01) | `lost-tail`, `adoption`, `lease` | **NOT CAUGHT** (20, 20, 112 states); the witnesses `a_change_is_answered` and `a_node_decides_under_a_grant_it_has_adopted` are no longer reached |
| `reading-no-ask-about-the-owners-goes-to-the-approver` | adds the property: the kernel never calls the approver about an ask for ownership (S-POLICY-10) | `default` | **FAILS with no plant** (3): `Ask(Ownership(FirstOwner))`, land, `AskApprover(0)` |
| `reading-an-erased-person-makes-no-move` | adds the property: no entry is a move by a person erased before it (S-POLICY-09, S-LOG-08) | `default` | holds (31,637 states) |
| | | `long` | **FAILS with no plant** (8): `GiveRole { by: FirstOwner, to: FirstOwner }`, land, `Erased(FirstOwner)`, land, `Ask(Role(FirstOwner))`, land, `Answer { by: FirstOwner, decision: 2 }`, land |

Of eleven plants that change a step, nine are caught and two are not; two readings show the model as it stands allows what SPEC rules out. Four findings, and one question.

## Findings

**F1. The approver's call is bound to a position, not to what was asked** (`approver-called-about-an-ask-on-its-way`). The ghost `approver_asked` keeps the decision's position, the authorizer's `the_approver_answers_only_what_it_was_asked` and the property `each_approver_answer_follows_its_call` read only that. A decision's id is its position, so after a lost tail one id names two asks. With the kernel calling the approver before the ask has landed, the shortest run is: `Ask(Role(FirstOwner))` on its way, `AskApprover(0)`, the tail lost, `Ask(Role(SecondPerson))` lands at position 0, and `ByApprover { decision: 0 }` commits: the approver was asked about the first owner's role and the second person gets it. S-POLICY-10: the kernel sends "the decision's id and content hash", and S-POLICY-05: an approval names its decision "by id and by the content hash of exactly what it allows". The reading `reading-the-approvers-answer-commits-to-what-it-was-sent` adds a ghost of each call's position and ask (`approver_was_sent`) and the property `each_approver_answer_answers_the_ask_it_was_sent`; it holds with no plant at `default` (31,637 states), `two-versions` (43,445) and `default` TAILS_LOST=1 (63,274), and catches the plant at both sizes in 7 steps.

**F2. Nothing says a node that holds its lease catches up** (`a-read-serves-the-nodes-own-copy`). G-6's `a_change_every_node_has_adopted_can_be_answered` says the answer can go once every node has the change; nothing says a node ever gets it. A node that reads its own copy never adopts, so no change is answered, so no revocation or deploy ever "applies to every move and read decided after it is answered, on any node" (S-POLICY-04), and every property holds; only two witnesses move, which a pinned row would show once this model's rows land in `checks/79-models-of-the-rest`. The reading `reading-a-node-holding-its-lease-can-catch-up` adds, in G-6's shape and read through `next_state`, that a node holding its lease and behind the log can read and hear its way to the log's end (a read already out, or one `Read`, or one `Hear` then one `Read`). It holds with no plant at `lost-tail` (200 states), `adoption` (1,622) and `lease` (15,944), and catches the plant at each in 2 steps (`GiveRole`, land).

**F3. An ask about the owners goes to the approver** (`reading-no-ask-about-the-owners-goes-to-the-approver`, no plant). `AskApprover` is enabled for every ask, an ownership ask included; `an_ask_about_the_owners_goes_only_to_an_owner` refuses only the approver's answer. S-POLICY-10: "a request about any of them goes only to an owner, and no approver answer changes them". The second half is kept; the first isn't, so the approver is sent who asks to become an owner. In 3 steps with no plant. Proposed: `AskApprover` not taken for an `Ownership` ask (the existing rule widened to the call, or a rule of its own), with the property `no_ask_about_the_owners_goes_to_the_approver` (the approver is never asked about a position holding an ownership ask).

**F4. An erased person still answers by a role they hold** (`reading-an-erased-person-makes-no-move`, no plant). The authorizer's answer branch lets any person holding the role answer (`owner_powers(other) || held.roles.contains(&other)`), and its role half doesn't read erasure; `each_approval_was_a_persons_or_the_approvers` reads it the same way. So the first owner gives itself the role, is erased (the app's last owner), and its pseudonym answers an ask for the role, in 8 steps at `long`. S-POLICY-09: an erased owner's grant stays "under a pseudonym no one can act as" (S-LOG-08). Owner moves read erasure (`Authority::is_owner`); a role holder's answer is the one path that doesn't. It takes four entries, so it shows at `long` only, which no row pins. Proposed: the property `an_erased_person_makes_no_move` (no entry is a move by a person erased before it), and the authorizer's and `each_approval_was_a_persons_or_the_approvers`' role half reading `!held.erased.contains(&by)`.

## A question, not a miss

`an-agent-for-an-owner-adds-an-owner` is caught by `each_change_of_owners_was_a_current_owners` in 2 steps, since that property (from `../grants`) counts only a person's own move. The README reads decision 134 widely for G-3 to G-5 ("an agent acting for them ... holds that person's grants at the authorizer"), so a deploy, a link or a role taken by an agent for an owner passes those properties, but not for the owners. Decision 134's words give the agent the person's ownership at the authorizer "unless a policy reserves the action for a person"; S-POLICY-05 reserves approvals, and a direct change of owners is not among S-POLICY-05's approvals. Whether changing the owners is reserved for a person is a reading for Sesh; until then the two halves of this model read decision 134 two ways.

## Caught, with a remark

`the-approvers-yes-on-a-role-also-makes-an-owner` is caught only by `the_projection_is_what_the_log_says` (the read-back the second round's `fold-forgets-a-revocation` brought). `each_change_of_owners_was_a_current_owners` judges entries by their kind (a `GiveOwner`, a `TakeOwner`, an answer to an ownership ask), so an entry of another kind that changes the owners passes it. Reading the owners by effect (between `fold` before and after an entry, the owners changed only at an owner's move or the platform's) would not lean on the read-back alone.

## The author's plants, read after these were committed

None of the thirteen is an exact duplicate of `plants.py`'s. Near neighbours: `renew-caught-up-to-the-lapse` takes the same shortest run as the round's `renew-one-change-behind` at `lease` (the lapse came before the one change, so "caught up to the lapse" is one behind); `an-agent-deploys-for-an-erased-owner` is a narrower case of the round's `an-erased-owner-still-acts`; `the-barrier-counts-a-node-at-the-change-as-past-it` weakens the same line as the round's `answer-counts-a-read-served-not-heard`, another way. Each is caught as its neighbour is.

## For RESULTS.md (held for Sesh)

To add to `RESULTS.md` (a change to an existing file under `models/`, so held, `run/LANDING.md` rule 7):

> **Readings from plant round 3 (`RESULTS-round-3.md`).** Four things this model doesn't read, each shown by a run:
>
> - **F1.** An approver's call is kept by position only, so after a lost tail one decision id names two asks, and with the call sent before its ask lands the approver's answer about one ask commits to the other (7 steps, `default` TAILS_LOST=1). S-POLICY-10 sends "the decision's id and content hash". Proposed: a ghost of each call's position and ask, and `each_approver_answer_answers_the_ask_it_was_sent`; it holds with no plant and catches the plant.
> - **F2.** Nothing says a node holding its lease catches up: with reads served from a node's own copy no change is ever answered and every property holds (S-POLICY-04: a change "applies to every move and read decided after it is answered, on any node"). Proposed: `a_node_holding_its_lease_can_catch_up`, read through `next_state` as G-6's is; it holds with no plant and catches the plant in 2 steps.
> - **F3.** With no plant, the approver is called about an ownership ask (3 steps); S-POLICY-10 sends such a request "only to an owner". Proposed: no `AskApprover` for an ownership ask, and `no_ask_about_the_owners_goes_to_the_approver`.
> - **F4.** With no plant, an erased person answers by a role they hold (8 steps, `long`): the authorizer's and `each_approval_was_a_persons_or_the_approvers`' role half don't read erasure (S-POLICY-09: "a pseudonym no one can act as"). Proposed: `an_erased_person_makes_no_move`, and the role half reading erasure.
>
> And a reading for Sesh: `each_change_of_owners_was_a_current_owners` counts only a person's own move, while G-3 to G-5 count an agent acting for an owner (decision 134). Whether changing the owners is reserved for a person decides which is right.

## Not run

`races` (unchanged by this round); any plant at `lease` with two lapses or with the bounds the author's `control-lease-bounds-lifted` lifts; F1's reading at `two-versions` TAILS_LOST=1 with no plant (it ran with the plant there); F4's reading at sizes other than `default` and `long`. Nothing here is tied to code: `models/grants-tie` walks `../grants`.

## After decision 164 (d)

Sesh answered the question above on 10 November: an agent acting for an owner may do "Everything an owner can", changing the owners included. The authorizer and both properties now read it so, and `an-agent-for-an-owner-adds-an-owner` changes nothing (rerun at `d1bebf68f`: not caught, 68,399 states, the control's). `RESULTS.md` has the rerun of every plant here.
