# What ties the platform model to the kernel's platform logs

`src/main.rs` compiles the platform model's own `model.rs` and `props.rs`, from `kernel/stateright/platform-held` (the platform model with PL-1 to PL-3 at the same states; the first `platform` was retired on 13 November, decision 204 (b)), with `temper-kernel`, takes seeded walks of the model's steps, and asks each step of the kernel's platform logs: the cluster's and one per tenant, each the machine a host runs for it, `PlatformMachine`, over rows in memory at the seam (`Txn`), asked as the authorizer asks them. A boot is a `NodeStarts` from the kernel, asking the cluster's log until it has nothing more to ask. At each step the two must agree on whether it wrote, which tenant holds the pair and which has it bound, whether an app's id is new or one given before, what a vault's compare-and-set says, whether the platform issuer is recorded, and whether a read names the position of each log it read. If the model's types or the machine's change, it stops compiling, and that fails `checks/79-models-of-the-rest` too.

It holds `a_pair_is_claimed_from_the_clusters_log`, `a_decision_names_what_it_read`, `an_id_is_never_reused`, `a_first_start_records_once` and `a_vault_key_is_written_by_compare_and_set`, the rules `checks/models-of-the-rest/walks.txt` names for it, which the check hands it as `platform-tie walk <rules>`. Once its walks agree, it walks again with each of those taken out of the model in turn, and some walk must then differ from the machine, or it exits 1 saying the rule isn't walked. It's not a scenario, draws no faults of the simulator's and proves nothing about a node: `a_pair_is_bound_in_one_tenant`, `first_start_records_the_platform_issuer_once` and `ids_are_the_kernels_and_never_come_back` are what hold the kernel's logs under faults.

## How each step is asked

| Model step | What the code is asked | What must agree |
|---|---|---|
| `AskClaim(t)` | `claim_pair` of the one pair for tenant `t`, in the cluster's log, as the platform | whether it wrote; then who holds the pair, by `resolve_issuer` |
| `Bind(t)` | `bind_issuer` in `t`'s log, naming the claim's position, once the authorizer has heard its claim granted | whether it wrote; then which tenants have the pair bound, by `read_binding` |
| `Rotate(t)` | `rotate_keys` of `t`'s own pair, the one its people sign in under | that it wrote; then that the binding holds the newest key |
| `Verify(n, t)` | what the authenticator reads on the way to verifying a credential: `resolve_issuer` in the cluster's log, then `read_binding` in `t`'s | that each names the last position of the log it read, and writes nothing |
| `NewApp` | `create_app` by a person, in the first tenant the model hasn't deleted, or one more tenant past them | that the id is new exactly when the model's is, and the same one when the model gives one again |
| `DeleteTenant(t)` | `delete_tenant` in `t`'s log, as the platform | that it wrote |
| `Boot` | a node's life, `NodeStarts::booted_on`, its asks answered by the cluster's log until it asks nothing | whether it wrote; then whether `read_platform_issuer` finds the issuer |
| `VaultWrite { t, read }` | `write_vault_key` by a person, expecting the version the model's `read` stands for | whether it wrote; the new version, or `StaleVersion` with the key's version |

Before a walk, the cluster's log makes each tenant, and each has its own pair claimed and bound with people signed in, and one app made for its vault, so a person can make apps and write the vault. The model's versions start at 0 and the machine's are positions in the tenant's log, so the walk keeps which is which. A step the model refuses for its size and not by a rule, such as a boot past its bound, isn't asked.

## What it doesn't reach

- `a_binding_commits_only_holding_its_claim`: nothing releases a claim on `main` (`docs/NOT-WIRED.md`), so the model's `Abandon` isn't walked, and without it a tenant that heard its claim always holds it. A binding names its claim's position as the authorizer heard it, and a tenant's log can't read the cluster's to check it (S-LOG-01).
- `a_rotation_waits_for_every_node`: `rotate_keys` is one commit and is answered at once, and the authorizer asks the tenant's log for the binding on each verification (`caller.rs`), so no node holds keys of its own to be behind with. Nothing on `main` waits for every node to adopt a rotation, so `Adopt` and `Answer` aren't walked. A rotation is walked as a commit whose newest key the binding then holds.
- After a tenant's delete, the walk takes none of that tenant's steps. The model leaves out a delete's walls and lets a deleted tenant go on, and its log refuses everything as `Gone`. `isolation` holds those walls.
- One node, one holder per log and no restart: a log's epoch, which an id is also drawn from, stays the same.

## Whether it can fail

Walks that reached too little fail too: fewer than 200 claims refused while another tenant held the pair, 100 bindings, 1,000 reads by the authorizer, 200 apps made after a delete, 200 boots after the first, or 10 stale vault writes. The walks are seeded, so the same commit reaches the same counts. On 9 November the 1,800 walks took 108,000 steps and reached 784, 492, 6,765, 1,085, 600 and 39 of those.

From the model, on each run: with each rule taken out, the first walk that differs, as the walk prints it:

| Rule taken out of the model | Where a walk first differs |
|---|---|
| `a_pair_is_claimed_from_the_clusters_log` | `default seed 1: AskClaim(0): the model wrote and the machine wrote nothing`, after `AskClaim(1)` |
| `a_decision_names_what_it_read` | `default seed 1: Verify(1, 0): the model's decision named no position and the machine's named the position it read` |
| `an_id_is_never_reused` | `default seed 1: NewApp: the model gave id 0 again, which the machine gave as 1ee7d76c68d95ab0c46d53eaff8f3b7b, and the machine gave 4c2fdcfdb617c6a6cbecce4a316c63e6, a new one`, after `DeleteTenant(0)` |
| `a_first_start_records_once` | `default seed 1: Boot: the model wrote and the machine wrote nothing`, at the second boot |
| `a_vault_key_is_written_by_compare_and_set` | `default seed 1: VaultWrite { tenant: 1, read: 0 }: the model wrote and the machine wrote nothing`, at the second write that read 0 |

From the code, on a scratch commit over this tie that was never pushed, each rule's guard taken out of the kernel's code, one rule at a time, and the walk run, on `workspace-temper-v2-4` on 9 November:

| Rule | Taken out of the code | What the walk printed |
|---|---|---|
| `a_pair_is_claimed_from_the_clusters_log` | `claim_pair`'s refusal of a pair with a claim, `PairClaimed` | `default seed 1: AskClaim(1): the model wrote nothing and the machine wrote`, tenant 1 asking again for the pair it holds |
| `a_decision_names_what_it_read` | `Facts::read_by_a_decision` returning no position | `default seed 1: Verify(1, 0): the model's decision named the position it read and the machine's named no position: it said it read [] and []` |
| `an_id_is_never_reused` | the position, in what `create_app` draws an app's id from | `default seed 1: NewApp: the model gave a new id, 0, and the machine gave 17cf75e7aae218ac7ee99d9ba28f2cb9 again` |
| `a_first_start_records_once` | all three of the first start's guards: `FirstStart` reading before it records, its one key for every node, and `record_platform_issuer`'s `AlreadyRecorded` | `default seed 1: Boot: the model wrote nothing and the machine wrote`, at the second boot |
| `a_vault_key_is_written_by_compare_and_set` | `write_vault_key`'s compare, `StaleVersion` | `default seed 7: VaultWrite { tenant: 1, read: 0 }: the model wrote nothing and the machine wrote` |

With `AlreadyRecorded` alone taken out, the walk agrees and exits 0, with the same counts: a booting node reads before it records, and every node records under one key, so either holds a boot to one record. The other two weren't tried alone, and by the code each holds it while either other stands. So the walk holds a first start's path as a whole, not `AlreadyRecorded` alone. Two nodes booting at once, which would ask more of each, is no step of the model.
