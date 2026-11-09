# The restore-cut model

S-LOG-12's move-back: a restore across an app's actors takes each at the latest it committed by then, moved back as far as needed so that no actor keeps a move resting on what another actor's restored log never sent, granted or reached. No other model reads this. It is checked to a stated size and proves nothing for any size.

## What it is

Actors commit, and any commit can rest on a position of another actor's log, which stands for a message, a claim's grant or a control position alike. Copies go out one actor at a time, so they aren't one moment. A loss of the store can come at any state, so each property asks what a restore then would hold.

`restore` moves each actor back in a loop until nothing kept rests on what wasn't kept. `greatest_cut` in `props.rs` works out what that should be by trying every cut, with no loop of moving back, so the two can differ.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `the_copy_holds_the_log_past_its_snapshot` | S-LOG-12 (v1's stale restore) | `a_restore_keeps_all_that_the_move_back_allows` |
| `a_restore_moves_each_actor_back_as_far_as_it_must` | S-LOG-12 | `no_restored_move_rests_on_what_was_not_restored` |
| `a_restore_moves_each_actor_back_no_further` | S-LOG-12 | `a_restore_keeps_all_that_the_move_back_allows` |
| `copies_go_out_at_the_stated_interval` | S-LOG-12 | `a_loss_costs_at_most_one_interval_of_moves` |
| `a_restore_destroys_each_listed_key_first` | S-LOG-12, S-LOG-08 | `no_restore_brings_back_an_erased_value` |
| `a_restore_builds_a_new_app` | S-LOG-12, B-01 | `the_live_log_only_grows` |

The rules are the author's own. No plant agent has tried this model.

## What it leaves out

What a commit rests on is one thing per commit, where a real one can rest on several, a claim and a control position at once. An export. The re-pin of an app that imported the old one. A chosen time earlier than the last copy, which is the same cut from older copies. The keys' own copies are `erasure`'s and `no_restore_brings_back_an_erased_value` reads only the list.

## How the code is tied

Nothing on `main` restores (`docs/NOT-WIRED.md`: `tenant_bucket_prefix`, `app_bucket_prefix`, unit `restore-and-export`), so nothing is tied. `restore` is written to be read against that unit's move-back, and no scenario under S-LOG-12 exists yet.

## Runs

```sh
cargo run --release --offline --locked -- check             # three actors, four commits
cargo run --release --offline --locked -- check --size=erasure
cargo run --release --offline --locked -- races
```
