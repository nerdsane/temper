# Results of platform-held

> The first `platform`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy has its states with PL-1 to PL-3 added (PL-1 went later the same day; see the README), so it stays in its place and `models/platform-tie` walks it. Where this file names `platform` or `../platform`, it means that copy as it stood at main `12d937200`.

Every run below ran on workspace-temper-v2-2 through `ws-run`, on 10 November 2026 at about 08:14 to 08:18 UTC, at commit `d7be12827` (this model as committed then; only `README.md` and this file have changed in this folder since), with an address-space cap (`ulimit -v 12000000`) on a machine other work was sharing, so the seconds are only a guide. Every search ran to its end; none stopped. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/models-of-the-rest/results.txt`, which would pin each word and state count of the six sizes and the races, change a check, so they wait for Sesh's words (`run/LANDING.md` rule 7) on branch `work/models-held-d-cop-pins`.

## With no plant, at `../platform`'s sizes

Four threads each. `../platform`'s README and RESULTS list `default`, `claims` and `rotation`; `ids`, `boots` and `vault` are its rules' own sizes, run here too.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 113,724 | 711,505 | 22 | 1.1 | 10 hold | none |
| `--size=claims` | 39 | 63 | 6 | 0.0 | 10 hold | `a_rotation_is_answered`, `a_node_is_behind_a_rotation_not_yet_answered` |
| `--size=rotation` | 12 | 19 | 6 | 0.0 | 10 hold | `one_tenant_binds_after_another_gave_up` |
| `--size=ids` | 8 | 11 | 5 | 0.0 | 10 hold | all three |
| `--size=boots` | 6 | 8 | 4 | 0.0 | 10 hold | all three |
| `--size=vault` | 6 | 8 | 4 | 0.0 | 10 hold | all three |
| `--size=claims --set TENANTS=3` | 184 | | | | 10 hold | as `claims` |
| `--size=rotation --set NODES=3 --set ROTATIONS=2` | 92 | | | | 10 hold | as `rotation` |

The last two are the round's controls with a bound lifted, run by the plants harness, one thread (its lines give no generated count or depth). Every witness is reached at `default`. Each count is `../platform`'s: every new ghost is a function of what the steps did, `ever_given` is the allocator's list while nothing clears it, and the other two are fixed by the boots and by a write that can't commit stale.

## Each rule taken out

`races`, one thread. 7 races, 0 not as required. Each is the shortest run to the first property its rule names, and each is `../platform`'s.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `a_pair_is_claimed_from_the_clusters_log` | `claims` | `a_pair_is_bound_in_one_tenant` | 4 | 61 |
| `a_binding_commits_only_holding_its_claim` | `claims` | `no_binding_commits_with_no_claim_it_holds` | 3 | 31 |
| `a_rotation_waits_for_every_node` | `rotation` | `no_node_verifies_by_a_key_an_answered_rotation_replaced` | 3 | 19 |
| `a_decision_names_what_it_read` | `rotation` | `each_decision_names_the_position_it_read` | 1 | 9 |
| `an_id_is_never_reused` | `ids` | `no_id_is_given_twice` | 3 | 11 |
| `a_first_start_records_once` | `boots` | `the_first_start_is_recorded_once` | 2 | 6 |
| `a_vault_key_is_written_by_compare_and_set` | `vault` | `no_vault_write_loses_another` | 2 | 8 |

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/platform.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), one thread, each failing property searched again for its shortest run. Every plant's text occurs once in this model as in `../platform`, so none had to be rewritten. The round's `+probe` rows and `probe-holds` aren't run: each probe is one of this model's own properties, so the plain plant reads it. One run is new, this model's own.

| Plant | Size | Caught by (shortest steps) | In `../platform` |
|---|---|---|---|
| `control`, `control-claims`, `control-rotation`, `control-ids`, `control-boots`, `control-vault` | each named | hold: 113,724, 39, 12, 8, 6 and 6 states | the same |
| `control-bounds-lifted-claims` | `claims` TENANTS=3 | holds, 184 states | the same |
| `control-bounds-lifted-rotation` | `rotation` NODES=3 ROTATIONS=2 | holds, 92 states | the same |
| `a-delete-forgets-the-ids-it-gave` | `ids` | `no_id_is_given_twice_ever` (3) | NOT CAUGHT |
| `the-first-start-records-nothing` | `boots` | `the_first_start_records_the_issuer` (1) | NOT CAUGHT |
| `a-vault-write-accepts-a-read-one-behind` | `vault` | `no_vault_write_commits_on_a_stale_read` (2) | NOT CAUGHT |
| `a-bound-tenant-abandons-and-releases-the-pair` | `claims` | `a_pair_is_bound_in_one_tenant` (5) | the same (5) |
| `a-restarted-node-forgets-its-adopted-key` | `rotation` | `no_node_verifies_by_a_key_an_answered_rotation_replaced` (6) | the same (6) |
| `answer-checks-the-nodes-one-rotation-behind` | `rotation` ROTATIONS=2 | `no_node_verifies_by_a_key_an_answered_rotation_replaced` (3) | the same (3) |
| `a-rotation-answered-before-it-commits` | `rotation` ROTATIONS=2 | `no_node_verifies_by_a_key_an_answered_rotation_replaced` (5) | the same (5) |
| `a-delete-gives-back-the-newest-id` (new) | `ids` | `no_id_is_given_twice_ever` (3) | (not run there) |

So every plant of the round is caught by a property, with a run.

The shortest runs, in this model's steps:

- `a-delete-forgets-the-ids-it-gave`: `NewApp`, `DeleteTenant(0)`, `NewApp`: id 0 given twice, while the allocator's list, cleared at the delete, holds it once.
- `the-first-start-records-nothing`: `Boot`: one boot has run and the issuer isn't recorded.
- `a-vault-write-accepts-a-read-one-behind`: `VaultWrite { tenant: 0, read: 0 }` twice: the second writes on a read of version 0 when the key is at 1.
- `a-delete-gives-back-the-newest-id`: `NewApp`, `DeleteTenant(0)`, `NewApp`: the delete takes back the newest id and hands it out again.

## Not run

`models/platform-tie` walks `../platform`, not this model; `races` at any size but each rule's own; sizes past three tenants, or three nodes and two rotations. `each_decision_names_the_position_it_read` keeps the shape `../platform`'s README names, a ghost the rule's own branch sets, since the model has no position a weakened guard could get wrong. This model's additions were written by the agent that reran the round's plants on it, so its own properties have had no independent plant round.
