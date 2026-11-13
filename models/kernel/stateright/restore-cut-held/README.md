# The restore-cut-held model

> The first `restore-cut`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `restore-cut` or `../restore-cut`, it means that copy as it stood at main `12d937200`.

> On 13 November (decision 204 (b)), two properties that held by construction with every rule in, and their rules, were taken out (the README's own paragraph below says which), and `copies_go_out_at_the_stated_interval`'s race is judged by `a_loss_loses_only_the_moves_of_the_last_interval`, read off the logs, in place of `a_loss_costs_at_most_one_interval_of_moves`, which restates the Tick guard. `docs/MODELS.md` lists this model's remaining races that only show a rule's switch exists.

`../restore-cut` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, `## restore-cut`, RX-1) found, beside it as C-11's default puts anything new. `../restore-cut` is unchanged. What it holds: S-LOG-12's move-back. A restore across an app's actors takes each at the latest it committed by then, moved back as far as needed so that no actor keeps a move resting on what another actor's restored log never sent, granted or reached. It is checked to a stated size and proves nothing for any size.

## What it is

As `../restore-cut`: actors commit, and any commit can rest on a position of another actor's log. Copies go out one actor at a time, so they aren't one moment. A loss of the store can come at any state, so each property asks what a restore then would hold. `restore` moves each actor back in a loop. `greatest_cut` in `props.rs` works out what that should be by trying every cut.

What changed, for RX-1. In `../restore-cut`, what a copy holds was measured only against the copy itself. `a_loss_costs_at_most_one_interval_of_moves` reads each copy's age, and `a_restore_keeps_all_that_the_move_back_allows` measures the restore against the copies' own `log_to`. So a copy that dropped its newest entry, or was recorded and not stored, lost moves from before the last copy, and every property held. Here:

- a ghost, `log_at_copy`, holds how long each actor's log was when its copy was last taken. `RestoreCut::observe` sets it after every step, from any change to a copy, whatever branch made it;
- `each_copy_holds_its_actors_log_as_it_stood_when_taken` reads the ghost. It is the round's stronger form, and covers commits in the copy's own tick;
- `a_copy_reaches_every_move_before_it_was_taken` is the round's probe as proposed: every commit made at a tick before the copy lies within it;
- `a_loss_loses_only_the_moves_of_the_last_interval` is S-LOG-12's words read off the logs: every commit made more than one interval ago is in its actor's copy;
- a rule, `a_copy_holds_its_actors_whole_log`, whose removal is a copy that leaves out the newest entry, so the race shows the new property is what reads it.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `the_copy_holds_the_log_past_its_snapshot` | S-LOG-12 (v1's stale restore) | `a_restore_keeps_all_that_the_move_back_allows` |
| `a_restore_moves_each_actor_back_as_far_as_it_must` | S-LOG-12 | `no_restored_move_rests_on_what_was_not_restored` |
| `a_restore_moves_each_actor_back_no_further` | S-LOG-12 | `a_restore_keeps_all_that_the_move_back_allows` |
| `copies_go_out_at_the_stated_interval` | S-LOG-12 | `a_loss_costs_at_most_one_interval_of_moves` |
| `a_copy_holds_its_actors_whole_log` (new, RX-1) | S-LOG-12 | `each_copy_holds_its_actors_log_as_it_stood_when_taken` |

The first four are the author's. Two more were taken out on 13 November (decision 204 (b)), with their properties: `a_restore_destroys_each_listed_key_first`, whose `no_restore_brings_back_an_erased_value` read the rule's own switch and not the state, and `a_restore_builds_a_new_app`, whose `the_live_log_only_grows` read a flag only the rule-out step set. Each held by construction with its rule in. The model has no destroyed-key list and no restore in place, so it states neither promise; `docs/MODELS.md` lists S-LOG-08's restore as not yet built. The `erasure` size, its sealed commits and its Erase step, which only the first of those read, went with it. One witness is new, `a_copy_holds_a_commit_of_its_own_tick`: a copy that holds what only the stronger property reads.

## What it leaves out

As `../restore-cut`: a commit resting on several things, an export, the re-pin of an importing app, and a chosen time earlier than the last copy. The round's RX-2 is not taken up here. That finding was argued, not run: `no_restore_brings_back_an_erased_value` reads the rule, not the state, since the keys' own copies are `erasure`'s. `../erasure-held` holds the restore of a key at the seam the two share.

## How the code is tied

Nothing on `main` restores (`docs/NOT-WIRED.md`, unit `restore-and-export`), so nothing is tied.

## Runs

```sh
cargo run --release --offline --locked -- check             # three actors, four commits
cargo run --release --offline --locked -- check --size=small
cargo run --release --offline --locked -- races
python3 -I plants.py   # the round's plants; on a workspace
```
