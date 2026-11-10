# The erasure model

Destroying a key across nodes, by S-LOG-08's default line and S-TENANT-09's delete: the holder deletes the key's object, journals that, and answers once every node that may hold the key has dropped it or can no longer reply, and a restore destroys every listed key first. It is checked to a stated size and proves nothing for any size. No other model reads this.

## What it is

One key and up to two nodes. A node can load the key, decide a read with it and later let that read's reply leave. An erasure commits, the object goes, and each node drops the key once the read it decided has left. A lost node can reply nothing. A copy taken before the erasure can be restored later. `props.rs` reads ghosts set at each reply and at the restore, not in a rule's branch.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `the_answer_waits_for_every_node` | S-LOG-08's default, S-TENANT-09 | `no_reply_holds_the_value_after_the_answer` |
| `a_read_on_its_way_holds_up_the_drop` | S-LOG-08 | the same |
| `a_lost_node_replies_nothing` | S-CLUSTER-01 | the same |
| `a_node_with_no_key_loads_it_only_while_it_stands` | S-LOG-08 | the same |
| `the_object_goes_before_the_answer` | S-LOG-08's default | `the_answer_comes_after_the_key_is_gone` |
| `a_deleted_key_goes_on_the_list` | S-LOG-04 | `no_restore_brings_a_value_back` |
| `a_restore_destroys_each_listed_key_first` | S-LOG-08, S-LOG-12 | the same |

`a_read_on_its_way_holds_up_the_drop` is `board`'s F-1 in another place: an ack of a drop has to come after what was decided with the key has left. The rules are the author's own. No plant agent has tried this model.

## What it leaves out

What's sealed under a key: fields, digests and journals, all of which S-LOG-08 lists, are one value here. The 90 days. Index entries that keep a keyed digest. The columnar copy, which reads as nothing without its key. A person signing in again. Whose request it was. A crash mid-erasure: the wake-up S-LOG-08's default names comes back for it, which `timers` holds.

## How the code is tied

`a_delete_destroys_each_key_once` holds a delete's keys on the real machine, and `crates/temper-kernel/src/keys.rs` holds what a key table decides. No node drops a key on an erasure yet, and no scenario covers S-LOG-08 (`docs/MODELS.md`). No check walks this model against any of it.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=loss
cargo run --release --offline --locked -- check --size=restore
cargo run --release --offline --locked -- races
```
