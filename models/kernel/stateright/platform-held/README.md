# The platform-held model

> The first `platform`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy has its states with PL-1 to PL-3 added, so it stays in its place and `models/platform-tie` walks it. Where this file names `platform` or `../platform`, it means that copy as it stood at main `12d937200`.

> On 13 November (decision 204 (b)), a reading found that `no_id_is_given_twice_ever` (PL-1) says what `no_id_is_given_twice` says, since `ever_given` and `ids` are pushed together, and that no race names it. It stays: it is the only catch of plants of the second round (`RESULTS.md`). It is caught by planted bugs (round 2), not by a race. `a_binding_commits_only_holding_its_claim`'s race is judged now by `a_pair_is_bound_in_one_tenant`, a count of bound tenants, in place of `no_binding_commits_with_no_claim_it_holds`, whose ghost is the guard's own test.

`../platform` with what the second plant round (`../plant-round-2/RESULTS-2.md`, its PL-1 to PL-3) found it doesn't read, beside it as C-11's default puts anything new. `../platform` is unchanged. What's particular to the platform logs: a pair claimed across tenants, a rotation decided after its barrier, ids that never come back, a vault's compare-and-set and a cluster's one first start. That's S-LOG-11, S-AUTH-02, S-TENANT-09, S-DOOR-03 and S-CLUSTER-02. It is small, checked to a stated size, and proves nothing for any size.

`claims` holds what a fence does to a claim's steps, on a registry actor, and platform logs use those steps. Each commit here lands in one step.

## What is new against `../platform`

Three ghosts of what happened, each set where it happens and never in a rule's own branch, and three properties:

| Property | Finding | SPEC | Ghost |
|---|---|---|---|
| `no_id_is_given_twice_ever` | PL-1 | S-TENANT-09: each id "never reused", a delete retires it "for good, so no later tenant or app can take them" (L2-010) | `ever_given`, appended where an id is given, never cleared |
| `the_first_start_records_the_issuer` | PL-2 | S-CLUSTER-02: "a cluster's very first start ... records the platform issuer ... as one journaled move, and no later start adds that move" | `issuer_first_recorded_at_boot`, the boot at which the record was made |
| `no_vault_write_commits_on_a_stale_read` | PL-3 | S-DOOR-03: vault keys are written "by compare-and-set" | `wrote_on_a_stale_read`, set at every write from the version it read, before its guard |

`../platform`'s `no_id_is_given_twice` read the allocator's list, which a delete that forgets what it gave also clears; `the_first_start_is_recorded_once` read at most one record, so a first start that records nothing passed; `no_vault_write_loses_another` read a ghost only the rule's removed branch set, as that README said. Each is kept as it was, and each new one reads what happened. `each_decision_names_the_position_it_read` keeps the shape its README names: the model has no position for a weakened guard to get wrong, so no plant reaches it, as the round said, and it is left as it is. With every ghost a function of what the steps did, the searches have `../platform`'s state counts.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `a_pair_is_claimed_from_the_clusters_log` | S-AUTH-02, S-LOG-11 | `a_pair_is_bound_in_one_tenant` |
| `a_binding_commits_only_holding_its_claim` | S-AUTH-02, S-COMMIT-04 | `no_binding_commits_with_no_claim_it_holds` |
| `a_rotation_waits_for_every_node` | S-POLICY-04, S-LOG-11 | `no_node_verifies_by_a_key_an_answered_rotation_replaced` |
| `a_decision_names_what_it_read` | S-LOG-11 | `each_decision_names_the_position_it_read` |
| `an_id_is_never_reused` | S-TENANT-09 | `no_id_is_given_twice` |
| `a_first_start_records_once` | S-CLUSTER-02 | `the_first_start_is_recorded_once` |
| `a_vault_key_is_written_by_compare_and_set` | S-DOOR-03 | `no_vault_write_loses_another` |

The rules are `../platform`'s author's. `../plant-round-2` planted that model; `plants.py` here runs its plants against this one, and `RESULTS.md` says what each found. This model's additions were written by the agent that reran them, so they have had no independent plant round.

## What it leaves out

What `../platform` leaves out: the fence, leases, what a credential verifies, who may do what in a platform log, an app's delete, and readable names. `isolation` holds a delete's walls.

## How the code is tied

Not tied. `models/platform-tie` walks `../platform`'s own source against the kernel's platform logs, not this model's, and `checks/79-models-of-the-rest` runs it there.

## Runs

On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=claims
cargo run --release --offline --locked -- check --size=rotation
cargo run --release --offline --locked -- races
python3 -I plants.py
```

`--size=ids`, `--size=boots` and `--size=vault` are each one rule's own size; they hold too (`RESULTS.md`).
