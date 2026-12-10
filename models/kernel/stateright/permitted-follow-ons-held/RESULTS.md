# Results of the permitted-follow-ons-held model

> The first `permitted-follow-ons`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `permitted-follow-ons` or `../permitted-follow-ons`, it means that copy as it stood at main `12d937200`.

Run on workspace-temper-v2-9 at commit `1255ebbf9`, 10 November 2026, through `ws-run` with a 12 GB address-space cap, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` doesn't run this model yet: its rows, the first three searches and the races, are on branch `work/models-held-a-pfo-pins`, and land once Sesh's words allow that change to `checks/` (`run/LANDING.md` rule 7). Until then nothing on `main` holds this model to these results.

## Searches

Four threads, as the checks run them.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 16 | 17 | 3 | 0.0 | 6 hold | `a_revoked_member_takes_the_declared_path`, `a_revoked_owner_takes_the_declared_path`, `a_follow_on_passes_with_a_grant_given_back` |
| `--size=revocation` | 54 | 73 | 4 | 0.0 | 6 hold | `a_follow_on_passes_with_a_grant_given_back` |
| `--size=comes-back` | 177 | 321 | 6 | 0.0 | 6 hold | none |
| `--size=revocation --set REVOCATIONS=4` | 251 | 497 | 7 | 0.0 | 6 hold | none |

`../permitted-follow-ons` has 16 and 35 states at `default` and `revocation`. `default` is the same space, since nothing changes a grant there. At `revocation` the one grant change can be the owner's now, which is the 19 more.

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `the_obligation_covers_every_armer` | `default` | `what_is_admitted_runs_its_follow_on_for_each_armer` | 1 | 16 |
| `undecided_is_refused` | `revocation` | `a_refused_follow_on_leaves_no_record_stuck` | 3 | 108 |
| `a_timer_fire_requires_authorization` | `revocation` | `no_follow_on_goes_through_with_no_permit` | 3 | 54 |
| `a_refusal_at_fire_is_journaled` | `revocation` | `a_refused_path_is_journaled` | 3 | 54 |
| `a_fire_reads_what_an_owner_holds_now` | `revocation` | `a_follow_on_passes_only_with_the_role_it_needs_at_fire` | 3 | 54 |

5 rules taken out, 0 not as required.

## The second plant round's plants

`plants.py` runs every plant of `../plant-round-2/plants/permitted-follow-ons.py` against this model with the round's own harness (at the round's branch, `work/plant-round-2` at `d566795cf`, copied to the workspace, since it hadn't landed): each plant one exact edit to a scratch copy, one search thread, then each property that fails searched again for its shortest run. One plant's last edit names this model's call `self.policy_permits` where the round's named `Self::policy_permits`; every other text is the round's. The round's `+proposed` and `+owner-revocable` runs are the plain plants here, since what they added is part of this model, and its `proposed-properties-hold` and `owner-revocable` controls are `control-revocation` and `control-bounds-lifted`.

| Plant | What it removes or weakens | Size | Caught by (shortest steps) | On `../permitted-follow-ons` |
|---|---|---|---|---|
| `control` | nothing | `default` | holds, 16 states; the three witnesses that need a grant change not reached | holds |
| `control-revocation` | nothing | `revocation` | holds, 54 states; `a_follow_on_passes_with_a_grant_given_back` not reached (one change can't take back and give back) | holds |
| `control-comes-back` | nothing | `comes-back` | holds, 177 states, every witness reached | no such size |
| `control-bounds-lifted` | lift a bound: four grant changes | `revocation` REVOCATIONS=4 | holds, 251 states, every witness reached | the same space as 1 (P-4) |
| `obligation-dropped` | SPEC's planted defect: admission drops the follow-on obligation | `default` | `what_is_admitted_runs_its_follow_on_for_each_armer` (1) | caught (1) |
| `obligation-asks-only-the-member` | a bundle anyone may arm is checked for the member alone | `default` | `what_is_admitted_runs_its_follow_on_for_each_armer` (1) | caught (1) |
| `authorizer-ignores-a-revocation` | at fire the authorizer doesn't read what the member holds now (S-AUTH-06, S-AUTH-04) | `revocation` | `a_follow_on_passes_only_with_the_role_it_needs_at_fire` (3): `Arm(Member)`, `Revoke`, `Fire` | NOT CAUGHT |
| `authorizer-reads-the-grant-as-it-was-at-arming` | the authorizer decides at arming and applies it at fire | `revocation` | `a_follow_on_passes_only_with_the_role_it_needs_at_fire` (3): `Arm(Owner)`, `RevokeOwner`, `Fire` | NOT CAUGHT |
| `authorizer-at-fire-asks-the-arming-statement` | at fire the authorizer asks the arming statement, not the follow-on's | `revocation` | NOT CAUGHT, 54 states, and right not to be: see below | NOT CAUGHT, explained |
| `refused-fire-leaves-the-record-armed` | `undecided_is_refused` out, and a refused fire with no path leaves the record armed | `revocation` | `an_armed_record_is_moved_by_its_fire` (2): `Arm(Owner)`, `RevokeOwner` | NOT CAUGHT |
| `declared-path-step-dropped` | a fire the authorizer refuses is lost, so the declared path is never taken | `revocation` | `an_armed_record_is_moved_by_its_fire` (2): `Arm(Owner)`, `RevokeOwner` | NOT CAUGHT |
| `owner-armed-bundles-need-no-path` | admission asks for a declared path only where a member can arm | `revocation` | `a_refused_follow_on_leaves_no_record_stuck` (3), `an_armed_record_is_moved_by_its_fire` (3): `Arm(Owner)`, `RevokeOwner`, `Fire` | NOT CAUGHT |
| `a-refusal-is-journaled-only-for-a-revocation` | a refusal at fire is journaled only when the member's role was revoked | `revocation` | `a_refused_path_is_journaled` (3): `Arm(Owner)`, `RevokeOwner`, `Fire` | NOT CAUGHT, explained |
| `a-role-comes-back` | the round's own giving back: a revocation that toggles; no defect | `revocation` REVOCATIONS=2 | holds, 107 states | holds, 54 states |
| `owner-armed-bundles-need-no-path-two-changes` | the same plant, at the round's `+owner-revocable` size | `revocation` REVOCATIONS=2 | `a_refused_follow_on_leaves_no_record_stuck` (3), `an_armed_record_is_moved_by_its_fire` (3) | caught (3) with the round's step added |
| `authorizer-ignores-a-revocation-two-changes` | the same plant, two changes | `revocation` REVOCATIONS=2 | `a_follow_on_passes_only_with_the_role_it_needs_at_fire` (3) | |
| `authorizer-at-fire-asks-the-arming-statement-two-changes` | the same plant, two changes | `revocation` REVOCATIONS=2 | NOT CAUGHT, 107 states, as below | |
| `authorizer-reads-the-grant-as-it-was-at-arming-comes-back` | the same plant, a grant given back | `comes-back` | `a_follow_on_passes_only_with_the_role_it_needs_at_fire` (3) | |
| `authorizer-at-fire-asks-the-arming-statement-comes-back` | the same plant, a grant given back | `comes-back` | NOT CAUGHT, 177 states, as below | |
| `a-refusal-is-journaled-only-for-a-revocation-comes-back` | the same plant, a grant given back | `comes-back` | `a_refused_path_is_journaled` (3) | |

What the round's findings come to here:

- **P-1** is caught both ways: an authorizer that ignores what the member holds now, and one that decided at arming. The shortest run of the second takes the owner's grant, since the planted authorizer has no owner clause at all.
- **P-2** is caught both ways in 2 steps: once an owner-armed record's grant is gone, its fire can't move it, which is a stuck record whatever its label says.
- **P-3**: with an owner's grant revocable, admission excusing owner-armed bundles from a path leaves a record stuck in 3 steps.
- **P-4**: a bound above one is a different space now (54, 107, 177 and 251 states at 1 to 4 changes), and a fire meets a grant given back.
- **`a-refusal-is-journaled-only-for-a-revocation`**, which the round explained as unreachable (a member's revocation was the only way a fire could be refused), is caught now: an owner's revocation refuses a fire too, and its refusal isn't journaled.
- **`authorizer-at-fire-asks-the-arming-statement`** is still not caught, and it changes nothing a run can do here: every admitted bundle's follow-on statement lets everyone its arming statement lets (that is the obligation), and only someone the arming statement lets can arm, so at fire the two statements give the same word for the armer. They differ only if the policy changes between arming and fire, a redeploy, which is S-POLICY-04's barrier and outside this model. No property was added for it, since it would fail on no run.

## Not run

The ties (nothing is tied), any size above four grant changes, two owners or two members, a policy that changes between arming and fire, and a plant round by an agent that didn't write this model: this model's new parts are the round's own proposals, written in by an agent that wrote neither model, so a reader of its own is still owed.

## Plant round 3 (10 November)

**A reading from plant round 3 (`RESULTS-round-3.md`).** No property reads that a fire its armer may make passes: every admitted bundle has a declared path, so an authorizer at fire that refuses wrongly (asking for another identity than the stored armer, reading another principal's grant, or keeping a denial past a grant given back) takes the path, journals the refusal, and every property holds. S-AUTH-06 proves the follow-on "permitted, for the identity it will act as", and S-AUTH-07's planted defect is a fire meeting another decision than it would have. The property `a_fire_its_armer_may_make_passes` (an armed record whose armer holds, at that moment, a grant the follow-on's statement lets, is moved by its fire to `Passed`, read through `next_state`) holds with no plant at every size and catches all three in 1 to 3 steps. Proposed as this model's seventh property; it needs no new rule, since the authorizer as written keeps it.

## Plant round 3's misses, closed (models-round4, 10 November)

`a_fire_its_armer_may_make_passes` is this model's seventh property now (README, "From the third plant round"). Runs on workspace-temper-v2-10 through `run/ws-run` (a run slot), at the sources of `work/models-round4` da94b5b1e:

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 16 | 7 hold | `a_revoked_member_takes_the_declared_path`, `a_revoked_owner_takes_the_declared_path`, `a_follow_on_passes_with_a_grant_given_back` |
| `revocation` | 54 | 7 hold | `a_follow_on_passes_with_a_grant_given_back` |
| `comes-back` | 177 | 7 hold | none |
| `revocation --set REVOCATIONS=4` | 251 | 7 hold | none |

The counts are those before. `races`: 5 races, each as required.

Plant round 3's six plants, rerun by its own harness: its three misses are caught by `a_fire_its_armer_may_make_passes` wherever they can act: `fire-acts-as-the-owner` at every size in 1 step (`Arm(Member)`), `authorizer-reads-the-members-grant-for-every-armer` at `revocation`, `comes-back` and REVOCATIONS=4 in 2, `authorizer-keeps-a-refusal-after-a-grant-is-given-back` at `comes-back` and REVOCATIONS=4 in 3. Where they hold, no grant changes (`default`) or none is given back (`default`, `revocation`), so they change nothing a run can do. Its other three come out as before. This model's own 20 plants (`plants.py`), rerun: each as recorded above, the `authorizer-at-fire-asks-the-arming-statement` three still not caught, as explained.
