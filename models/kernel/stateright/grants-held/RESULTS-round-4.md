# Plant round 4 on grants-held

10 November 2026 (models-round4). An independent round after plant round 3's misses were closed: a fresh agent, given only this model's property list and the SPEC rows it covers, never its code, wrote seven defects (`kind` from its own list: dropped-guard, wrong-rule, off-by-one, reorder, stale-read, wrong-identity, missing-step, liveness). A second fresh agent turned each into an exact edit of this model, keeping to the description, or marked it not expressible with what this model lacks (`plants-round-4.py`, `NOT_EXPRESSIBLE`). `../plant-round-4/plants.py` ran them on workspace-temper-v2-10 through `run/ws-run`, one search thread each, each failing property searched again for its shortest run. A number after a property is that run's length. Run 1 is the model as plant round 3 left it (`work/models-round4` 6788bf942); run 2 is the model with round 4's properties in (8abca00d7).

| Plant | SPEC | Kind | Run 1 | Run 2 |
|---|---|---|---|---|
| `giving-a-held-role-writes-a-second-row` | S-POLICY-03 as decision 157 reads it | missing-step | `the_projection_is_what_the_log_says` (6) at `default` and `two-versions`. At `adoption`, `lease` and `lost-tail` it can't act: two entries, and the defect needs a give, a give and a take | the same |
| `an-owner-is-refused-while-the-approver-holds-the-ask` | S-POLICY-10 ("an owner may always approve or revoke directly") | liveness | **not caught** at `default` and `two-versions` | `an_owner_may_always_answer_a_pending_ask` (3) at both |
| `an-agent-for-an-erased-owner-keeps-the-owners-powers` | S-POLICY-09, decision 134 | wrong-identity | `each_change_of_owners_was_a_current_owners` (2), `a_live_app_has_an_owner_unless_its_last_was_erased` (4) and more, at both | the same |
| `an-approval-checks-the-decisions-hash-not-the-served-version` | S-POLICY-05 | stale-read | `each_approval_took_effect_on_what_it_was_shown` (6) at both | the same |
| `the-approvers-yes-is-committed-outside-its-envelope` | S-POLICY-10 | dropped-guard | not expressible: the approver's grant carries no envelope here (kinds of approval, consequence classes, budget, expiry) | |
| `a-node-acknowledges-before-its-older-work-has-landed` | S-CLUSTER-01 | reorder | not expressible: a node here decides nothing that lands (the barrier models hold the acknowledgement, `docs/MODELS.md`) | |
| `a-node-decides-from-a-cache-adoption-does-not-clear` | S-POLICY-04 | stale-read | not expressible: a node's authority is the fold of its adopted prefix, with no decision store | |

Catch rate: run 1, 3 of the 4 written; run 2, 4 of 4. No property said an owner can still answer while the approver holds an ask; the new one reads the steps the model offers, as G-6 does. The approver's envelope is held by neither `grants` nor this model, the two `docs/MODELS.md` names for S-POLICY-10.
