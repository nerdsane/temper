# Plant round 4 on permitted-follow-ons-held

10 November 2026 (models-round4). An independent round after plant round 3's misses were closed: a fresh agent, given only this model's property list and the SPEC rows it covers, never its code, wrote seven defects (`kind` from its own list: dropped-guard, wrong-rule, off-by-one, reorder, stale-read, wrong-identity, missing-step, liveness). A second fresh agent turned each into an exact edit of this model, keeping to the description, or marked it not expressible with what this model lacks (`plants-round-4.py`, `NOT_EXPRESSIBLE`). `../plant-round-4/plants.py` ran them on workspace-temper-v2-10 through `run/ws-run`, one search thread each, each failing property searched again for its shortest run. A number after a property is that run's length.

All seven are outside what this model can say, so nothing here ran but the control (16, 54 and 177 states at `default`, `revocation` and `comes-back`, every property holding, the witnesses as `RESULTS.md` has them). No catch rate: no plant could act.

| Plant | SPEC | Kind | What this model lacks | Where SPEC's sentence is held instead |
|---|---|---|---|---|
| `a-recovered-timer-fires-as-the-platform` | S-AUTH-07 | wrong-identity | a restart or failover between arming and fire, and a platform identity | `isolation` holds S-AUTH-07's "acts as who armed it" with no crash; across a crash, DST (`docs/MODELS.md`) |
| `a-later-move-overwrites-the-timers-armer` | S-AUTH-07 | other | a move on an armed record besides its fire (`Arm` needs the record idle) | the same |
| `a-refused-fire-takes-another-follow-ons-path` | S-AUTH-06, decision 157 | wrong-rule | two follow-ons on one status; each bundle has one follow-on and one path | none: no model has two follow-ons a status |
| `a-fire-is-decided-under-the-bundle-that-armed-it` | S-AUTH-06, S-AUTH-04, S-POLICY-04 | stale-read | a deploy between arming and fire (the README: the policy doesn't change between them) | none of the models named for S-AUTH-06 |
| `a-fire-reads-a-grant-not-yet-committed` | S-POLICY-04 | reorder | a grant change apart from its commit: `GiveBack` is one step | `grants-held`'s `what_a_node_decides_under_is_in_the_log`, for a node's decisions |
| `admission-explores-one-move-deep` | S-AUTH-06 | off-by-one | an admission that searches states: here it checks the arming and passing statements, and every timer state is one move from idle | admission's proof, S-AUTH-06's own route |
| `a-fire-that-committed-fires-again-after-a-crash` | S-AUTH-07 | missing-step | a crash, and a timer apart from the fire | `checks/49-a-fire-applies-once` |
