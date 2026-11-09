# The upload model

S-READ-08: a file's bytes go first under an unnamed prefix with their upload time, a move names them by hash, the holder moves them to their name as pending work, and a sweep removes what has outlasted the dedup window. No other model reads this. It is checked to a stated size and proves nothing for any size.

## What it is

Time is whole windows' parts: `WINDOW` is what a sweep waits and `DEADLINE` is a request's, which must be shorter. An upload stores its bytes and starts a move. The move commits, or never does. The move to a name is one object-store move. A sweep lists only the unnamed prefix, at most once a window. A read by hash stands for every way of reading bytes before a commit names them.

## Promises and what fails without each rule

| Rule | Promise it keeps |
|---|---|
| `a_move_runs_inside_its_deadline` | `a_commit_names_only_bytes_the_store_has` |
| `the_sweep_waits_out_the_window` | `a_commit_names_only_bytes_the_store_has` |
| `the_sweep_lists_only_the_unnamed_prefix` | `named_bytes_stay_readable` |
| `moved_only_after_the_naming_commit` | `what_stands_under_a_name_has_a_commit` |
| `a_sweep_a_window` | `at_most_one_sweep_a_window` |
| `served_only_when_a_commit_names_them` | `bytes_no_commit_names_are_never_read` |
| `a_read_finds_bytes_where_they_stand` | `a_committed_upload_can_be_read` |
| `different_bytes_under_one_key_conflict` | `one_key_names_one_thing` |

`unnamed_bytes_do_not_stay_for_good` is at rest. The rules are the author's own. No plant agent has tried this model.

## Finding F-1, for Sesh

`x_a_committed_uploads_bytes_are_never_swept` **fails, on purpose, and is pinned that way.** The sweep lists only the unnamed prefix and reads no record (S-READ-08's default, "a sweep lists only the unnamed prefix"), so it can't tell a committed upload whose move to its name hasn't run from bytes no commit names. Shortest run: upload, commit, two ticks with the move still waiting, sweep. The record then names bytes the store no longer has.

The window is 30 days, so this takes a move to a name that hasn't run for 30 days: an actor that failed (S-TENANT-05) or an app held (S-EVOLVE-15) for that long, which SPEC allows. S-READ-08 says bytes no committed move names are removed, and says nothing of what the sweep may do with bytes one does name. Three ways out, each a SPEC change: the naming commit moves the bytes before it answers, which puts a bucket move on the answer path (S-LOG-05 refuses that); the sweep skips what the app's index says a record names, which makes it read; or a hold on the sweep while any actor of the app has failed. Which is Sesh's. Until then the property keeps it in sight, and the word moves when a rule lands.

## What it leaves out

Sealing and erasure (S-LOG-08), the size budget, the door and its caller, a second record naming the same bytes (one size, `two-records`, has it), and a replaced holder's late write naming bytes past the window: a request's deadline is what stops a commit that late, and a write on the wire isn't bound by it.

## How the code is tied

Nothing on `main` serves an upload (`docs/NOT-WIRED.md`: "Blob bytes", no unit named), so nothing is tied.

## Runs

```sh
cargo run --release --offline --locked -- check            # under a second
cargo run --release --offline --locked -- races
cargo run --release --offline --locked -- check --stop=x_a_committed_uploads_bytes_are_never_swept
```
