# Plant round 4 on entity-groups-held

10 November 2026 (models-round4). An independent round after plant round 3's misses were closed: a fresh agent, given only this model's property list and the SPEC rows it covers, never its code, wrote seven defects (`kind` from its own list: dropped-guard, wrong-rule, off-by-one, reorder, stale-read, wrong-identity, missing-step, liveness). A second fresh agent turned each into an exact edit of this model, keeping to the description, or marked it not expressible with what this model lacks (`plants-round-4.py`, `NOT_EXPRESSIBLE`). `../plant-round-4/plants.py` ran them on workspace-temper-v2-10 through `run/ws-run`, one search thread each, each failing property searched again for its shortest run. A number after a property is that run's length.

One of the seven could be written here, and it is caught. Control: 29,992, 812 and 333,330 states at `default`, `small` and `long`, every property holding.

| Plant | SPEC | Kind | Result |
|---|---|---|---|
| `a-childs-own-part-may-hold-a-dot` | S-COMMIT-04's default, S-IR-05 | dropped-guard | caught at every size: `what_the_step_made_is_reached_by_its_id` (2), and at `default` and `long` `a_record_is_in_one_log` and `no_two_makings_give_one_id` (4). It is the race of `an_own_part_holds_no_dot` |
| `a-copy-of-a-make-is-decided-again` | S-WORK-05 | missing-step | not expressible: no make messages, receiver dedup or redelivered copies (lost copies are `messages`') |
| `there-already-takes-the-senders-rejection-path` | S-WORK-05, decision 164 (s) | wrong-rule | not expressible: no make if missing, and no sender with declared paths |
| `a-make-names-its-actor-by-id-alone` | S-COMMIT-04 | wrong-identity | not expressible: no id names records of two types at any size |
| `a-conflict-names-a-holder-the-caller-may-not-read` | S-COMMIT-04, S-READ-01 | dropped-guard | not expressible: every caller may read every holder here |
| `an-idless-create-draws-a-fresh-id-each-attempt` | S-COMMIT-04 | wrong-identity | not expressible: a create names its id, with no idempotency key or retry |
| `a-claim-is-released-at-its-deadline-while-its-move-can-commit` | S-COMMIT-04 | reorder | not expressible: the registry takes a value in the spawn's one step (the claim protocol is `claims`') |

Catch rate: 1 of 1 written. Three of the six not written are decision 164 (s)'s make message, which no model holds yet (`docs/MODELS.md` names none for it); DST-FINDINGS 155's red holds the spawn's other half (a spawn under another root's id), which the code lacks.
