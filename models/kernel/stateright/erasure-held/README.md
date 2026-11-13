# The erasure-held model

> The first `erasure`, which this copy began beside, was retired on 13 November (decision 204 (b)): it held while ER-1 breaks S-LOG-08, since its restore was judged only at the Restore step. Where this file names `erasure` or `../erasure`, it means that copy as it stood at main `12d937200`.

`../erasure` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, `## erasure`, ER-1 and ER-2) found, beside it as C-11's default puts anything new. `../erasure` is unchanged. What it holds: destroying a key across nodes, by S-LOG-08's default line and S-TENANT-09's delete. The holder deletes the key's object, journals that, and answers once every node that may hold the key has dropped it or can no longer reply; a restore destroys every listed key first. It is checked to a stated size and proves nothing for any size.

## What it is

As `../erasure`: one key and up to two nodes. A node can load the key, decide a read with it and later let that read's reply leave. An erasure commits, the object goes, and each node drops the key once the read it decided has left. A lost node can reply nothing. A copy taken before the erasure can be restored later.

What changed:

- **ER-1.** With no plant, `../erasure` lets this happen: a copy is taken, the erasure commits, a restore builds a new app from the copy before the key is listed, then the object goes, the deletion is journaled and the erasure is answered (6 steps), while the restored app holds the key. `no_restore_brings_a_value_back` reads a ghost set only at the restore, and only if the answer came first. So a restore that ran inside the window was never judged once the answer came. Here `no_restored_app_holds_the_value_once_the_erasure_is_answered` reads the state as it stands, whenever the restore ran. Two rules close the window. `the_answer_waits_for_a_restored_app`: a restored app that holds the key is a holder the answer waits for. `a_restored_app_drops_the_key_of_a_committed_erasure`: it drops the key once the erasure has committed, as a node does, with a step of its own, `RestoredAppDrops`.
- **ER-2.** `the_answer_comes_after_the_deletion_is_journaled` (`!answered || journaled`). `the_answer_comes_after_the_key_is_gone` read only that the object was deleted.
- **S-LOG-04's order.** `no_key_is_gone_and_unlisted` (`!object_deleted || listed`): "deleting a key deletes its object and adds its id to the destroyed-key list". The round's `the-key-is-listed-at-the-journal` was caught on `../erasure` only through ER-1's window. With that window closed, this property is what reads the plant.

## Reading

ER-1 is a design question SPEC doesn't settle, and the round left it for Sesh (`RESULTS.md` has the question). This model takes the reading S-LOG-08's own default line supports. The holder answers "once every node that may hold the key has dropped it or can no longer reply", and a restored app that holds the key is such a holder. It drops the key as every node does, once the erasure has committed. S-LOG-12's "never bringing back an erased value" and S-LOG-08's "after erasure no reader ... returns those values" then hold at the answer, which is where `../erasure` already reads them for the nodes.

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
| `the_answer_waits_for_a_restored_app` (new, ER-1) | S-LOG-08's default, S-LOG-12 | `no_restored_app_holds_the_value_once_the_erasure_is_answered` |
| `a_restored_app_drops_the_key_of_a_committed_erasure` (new, ER-1) | S-LOG-08, S-LOG-12 | `at_rest_a_committed_erasure_is_answered` |

The first seven are the author's. One witness is new, `an_erasure_is_answered_after_a_restore_in_its_window`, which reaches ER-1's run and answers it.

## What it leaves out

As `../erasure`: what's sealed under a key beyond one value, the 90 days, index entries, the columnar copy, a person signing in again, and whose request it was. It also leaves out a crash mid-erasure. On `main` nothing comes back for that, since the erasure has no wake-up behind it (see "How the code is tied"). Another unit holds that change.

## How the code is tied

`erase_user` (`crates/temper-kernel/src/platform.rs`) commits `KeyDestroyed` in the tenant's platform log. `temper-serve`'s `carried_out` then carries the commit out before the answer, through `Vault::destroy_key` and `KeyTable::destroy` (`crates/temper-kernel/src/keys.rs`): the id on the list, then the object deleted. No restore exists on `main` (`docs/NOT-WIRED.md`, restore-and-export), so ER-1's window is latent. `docs/NOT-WIRED.md` now has a row for it. No node drops a key on an erasure yet, and no check walks this model against the code.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=loss
cargo run --release --offline --locked -- check --size=restore
cargo run --release --offline --locked -- races
python3 -I plants.py   # the round's plants; on a workspace
```
