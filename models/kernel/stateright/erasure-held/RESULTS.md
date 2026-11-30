# Results of erasure-held

> The first `erasure`, which this copy began beside, was retired on 13 November (decision 204 (b)): it held while ER-1 breaks S-LOG-08, since its restore was judged only at the Restore step. Where this file names `erasure` or `../erasure`, it means that copy as it stood at main `12d937200`.

Every run below ran on workspace-temper-v2-4 through `ws-run`, on 10 November 2026 at 08:32 and 08:33 UTC, at commit `caa872968`. Since `f308184e7`, only `README.md` and this file have changed in this model. Each run had an address-space cap (`ulimit -v 12000000`) on a machine other work was sharing, so the seconds are only a guide. Every search ran to its end; none stopped. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. Its rows for `checks/models-of-the-rest/results.txt` would pin each word and state count of the three sizes and the races, and that file is a check's own, so they wait for Sesh's words on branch `work/models-held-d-pins` (`run/LANDING.md` rule 7).

## With no plant, at `../erasure`'s sizes

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 37 | 101 | 8 | 0.0 | 7 hold | `an_answer_comes_with_a_node_lost`, `an_erasure_is_answered_after_a_restore_in_its_window` |
| `--size=loss` | 115 | 327 | 9 | 0.0 | 7 hold | `an_erasure_is_answered_after_a_restore_in_its_window` |
| `--size=restore` | 52 | 108 | 9 | 0.0 | 7 hold | `an_answer_comes_with_a_node_lost` |
| `--size=loss --set NODES=3 --set LOSSES=2` | 793 | | | | 7 hold | `an_erasure_is_answered_after_a_restore_in_its_window` |
| `--size=restore --set NODES=2 --set LOSSES=1` | 460 | | | | 7 hold | none |

The last two are the round's controls with a bound lifted, run by the plants harness, one thread (its lines give no generated count or depth). Every witness is reached at some size: each of `../erasure`'s where it reaches it, and the new one at `restore`, the only size with a restore. `default` and `loss` are `../erasure`'s counts. `restore` has 52 states where `../erasure` has 43: once a restore has run in the window, the answer waits for the restored app, and the restored app drops the key in a step of its own.

## Each rule taken out

`races`, one thread. 9 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `the_answer_waits_for_every_node` | `default` | `no_reply_holds_the_value_after_the_answer` | 7 | 48 |
| `a_read_on_its_way_holds_up_the_drop` | `default` | the same | 8 | 61 |
| `a_lost_node_replies_nothing` | `loss` | the same | 8 | 117 |
| `a_node_with_no_key_loads_it_only_while_it_stands` | `default` | the same | 7 | 46 |
| `the_object_goes_before_the_answer` | `default` | `the_answer_comes_after_the_key_is_gone` | 2 | 20 |
| `a_deleted_key_goes_on_the_list` | `restore` | `no_restore_brings_a_value_back` | 6 | 44 |
| `a_restore_destroys_each_listed_key_first` | `restore` | the same | 6 | 55 |
| `the_answer_waits_for_a_restored_app` (new) | `restore` | `no_restored_app_holds_the_value_once_the_erasure_is_answered` | 6 | 51 |
| `a_restored_app_drops_the_key_of_a_committed_erasure` (new) | `restore` | `at_rest_a_committed_erasure_is_answered` | 5 | 40 |

The author's seven take the same steps as in `../erasure`.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/erasure.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), one thread, each failing property searched again for its shortest run. Every plant's text occurs once in this model as in `../erasure`, so none had to be rewritten. The round's two no-plant probes are the lifted controls above, since their properties are this model's. Its `+probe` rows aren't run, since the plain plant reads the property now.

| Plant | Size | Caught by (shortest steps) | In `../erasure` |
|---|---|---|---|
| `control`, `control-loss`, `control-restore` | each named | hold: 37, 115 and 52 states | hold |
| `control-bounds-lifted`, `control-bounds-lifted-restore` | as above | hold: 793 and 460 states | hold (793, 379) |
| `answer-before-the-journal` (ER-2) | `default` | `the_answer_comes_after_the_deletion_is_journaled` (3) | NOT CAUGHT |
| `the-key-is-listed-at-the-journal` | `restore` | `no_key_is_gone_and_unlisted` (2) | NOT CAUGHT |
| `answer-waits-only-for-reads-on-their-way` | `default` | `no_reply_holds_the_value_after_the_answer` (7) | the same (7) |
| `a-node-serves-a-value-it-kept` | `default` | the same (6) | the same (6) |
| `a-lost-lease-comes-back` | `loss` | the same (9) | the same (9) |
| `the-restore-reads-the-list-in-its-copy` | `restore` | `no_restore_brings_a_value_back` (6), `no_restored_app_holds_the_value_once_the_erasure_is_answered` (6) | the first (6) |
| `a-copy-after-the-commit` | `restore` | NOT CAUGHT, explained (52 states) | NOT CAUGHT, explained |
| `load-after-the-commit-while-the-object-stands` | `default` | NOT CAUGHT, explained (37 states) | NOT CAUGHT, explained |
| `the-answer-waits-for-no-restored-app-as-in-erasure` (ER-1) | `restore` | `no_restored_app_holds_the_value_once_the_erasure_is_answered` (6) | fails there with no plant (the round's probe, 6) |
| `the-key-is-listed-at-the-journal-as-in-erasure` | `restore` | `no_restored_app_holds_the_value_once_the_erasure_is_answered` (6), `no_key_is_gone_and_unlisted` (2) | (the round's +probe row, 6) |
| `the-answer-waits-for-a-restored-app-only-once-it-is-listed` (new) | `restore` | `no_restored_app_holds_the_value_once_the_erasure_is_answered` (6) | (no such rule there) |

So every plant of the round that breaks a promise SPEC makes is caught by a property, with a run. The two the round explained stay explained, for its reasons: a restore after the listing destroys the key whatever the copy's time, and the answer waits for every node that holds the key, a late load included.

The shortest runs, in this model's steps:

- ER-1, `the-answer-waits-for-no-restored-app-as-in-erasure`: `TakeACopy`, `Commit`, `Restore` (the key not yet listed, so the restored app holds it), `DeleteTheObject`, `Journal`, `Answer`. This is `../erasure` with no plant, the round's 6 steps. With this model's rule in, `Answer` waits until `RestoredAppDrops`. The witness `an_erasure_is_answered_after_a_restore_in_its_window` reaches that run's end.
- ER-2, `answer-before-the-journal`: `Commit`, `DeleteTheObject`, `Answer`.
- `the-key-is-listed-at-the-journal`: `Commit`, `DeleteTheObject`. The object is gone and the key is on no list, which a restore from a copy would bring back (`crates/temper-kernel/src/keys.rs`'s `KeyTable::destroy` lists the key before it deletes the object, for that reason).
- `the-answer-waits-for-a-restored-app-only-once-it-is-listed`: ER-1's six steps. The wait has to cover a restore made before the listing, which is the only one that holds the key.

## ER-1: the code, and a question for Sesh

On `main` (`428bc748d`), nothing restores (`docs/NOT-WIRED.md`, restore-and-export; `KeyTable::destroy_listed` is called only from `checks/log-schema/fixtures.rs`), so ER-1 can't happen there. The window it needs is there, though. `erase_user` commits `KeyDestroyed` in the tenant's platform log (`crates/temper-kernel/src/platform.rs:1544`, `:1565`). The key is listed only when `temper-serve`'s `carried_out` carries that commit out (`crates/temper-serve/src/bin/temper-serve.rs:663-686`, then `crates/temper-egress/src/vault.rs:84`, `:114`, then `crates/temper-kernel/src/keys.rs:386`). `docs/NOT-WIRED.md` has a row for it now. Nothing comes back for a carry-out a crash interrupted: the erasure has no wake-up, and a fresh erase is refused `Gone` (`platform.rs:1551`). The lead has that as its own red-first unit (`work/erasure-wakeup`).

For Sesh, one sentence: when a restore runs after a user's erasure has committed and before its key is listed, does the erasure's answer wait until the restored app has dropped that key? Recommended answer: yes. Count a restored app's nodes among S-LOG-08's "every node that may hold the key", and have them drop it once the erasure has committed, as every node does. An equivalent would be a restore that also destroys every key a committed erasure names, not only those on the list. This model takes the first reading, the one S-LOG-08's default line words.

## Not run

`races` at any size but each rule's own. A crash mid-erasure, which this model leaves out as `../erasure` does. What's sealed under a key beyond one value, and the 90 days. This model's additions were written by the agent that reran the round's plants on it, so its own rules and properties have had no independent plant round.
