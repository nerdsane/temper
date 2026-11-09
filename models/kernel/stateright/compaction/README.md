# The compaction model

S-LOG-10's order among its steps: an entry leaves the log only behind a durable snapshot and the columnar copy, after its window, with a wake-up to bring an idle actor back. The route is a proof, and `checks/77-proof-on-host-keeps-compaction` holds that every move stays readable for any size. That proof's host has one area and no columnar copy or window, so this holds those, checked to a stated size. It proves nothing for any size, and a check for S-LOG-10 by its route is the proof's.

## What it is

One actor. A snapshot and a columnar copy are each written off the answer path, in two steps, so a crash can lose one on its way. A start reads only the log past its latest snapshot, so a repeat that finds no entry there looks in the index the snapshot holds. A history read through the read door reads the log. Compaction runs on a wake-up or on any load. `props.rs` reads `truth`, every commit ever confirmed, and what's durable.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `compact_behind_a_durable_snapshot` | S-LOG-10 | `every_confirmed_move_reads_from_the_log_or_a_snapshot` |
| `what_is_durable_is_what_a_crash_leaves` | S-LOG-10 | the same |
| `compact_behind_the_columnar_copy` | S-LOG-10 | `the_columnar_copy_holds_what_left_the_log` |
| `an_entry_stays_for_its_window` | S-LOG-10, S-READ-05 | `a_move_in_the_window_reads_from_the_log` |
| `a_snapshot_keeps_the_dedup_index` | S-LOG-10, S-COMMIT-03 | `a_repeat_in_the_window_gets_its_first_receipt` |
| `one_window_for_dedup_and_history` | S-LOG-10, S-COMMIT-03 | the same |
| `a_wake_up_behind_the_oldest_entry` | S-LOG-10, S-WORK-01 | `at_rest_nothing_outlasts_the_window_in_the_log` |

The rules are the author's own. No plant agent has tried this model.

## A reading, for Sesh

S-LOG-10 says a move stays readable in the window with "history from the log or the columnar copy", and that the columnar copy is "read only by the operator's tool", with "no API" reading it. Those two fit only if an entry stays in the log for its whole window, since a history read through the read door can't reach the copy. S-LOG-10 doesn't say so: its rule is "only once a durable snapshot covers its position and the columnar copy holds it". This model takes the reading that fits (`an_entry_stays_for_its_window`), and without it `a_move_in_the_window_reads_from_the_log` fails in 7 steps. If Sesh would rather have compaction run earlier, the read door has to reach the copy, and that's a SPEC change.

An early draft cleared the wake-up when it found nothing it could take yet, and an idle actor's entries then stayed past the window for good. The rule is that it stays set until there's something to take.

## What it leaves out

The fence, restores, epochs and a cached snapshot, which the log model's race models hold. Sealing the copy and its one object per period. S-LOG-10's rule for any size, which is the proof's. How the window's edge reads (S-READ-05's typed mark), which is DST's.

## How the code is tied

Nothing on `main` compacts (`docs/NOT-WIRED.md`, `HandlerTxn::delete`, unit `compaction`), so nothing is tied. The window is on `main`: `a_page_at_the_windows_edge_says_so` holds history's edge, and `a_key_belongs_to_the_actor_it_reaches` holds a key to its actor.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=three-moves
cargo run --release --offline --locked -- races
```
