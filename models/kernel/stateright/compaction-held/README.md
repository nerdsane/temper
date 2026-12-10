# The compaction model, held to what the second plant round found

> The first `compaction`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `compaction` or `../compaction`, it means that copy as it stood at main `12d937200`.

> On 13 November (decision 204 (b)), a reading found that CR3-1's two properties, `a_stored_snapshot_holds_what_it_names` and `the_sealed_copy_holds_what_it_names`, hold with every rule in or out: each pair of fields they compare is written with one value, so no rule taken out makes them fail. They stay: they state SPEC's promise, and they are the only catch of plant round 3's CR3-1 plants (`RESULTS-round-3.md`). They are caught by planted bugs (round 3), not by a race.

S-LOG-10's order among its steps: an entry leaves the log only behind a durable snapshot and the columnar copy, after its window, with a wake-up to bring an idle actor back and a load that compacts too. `../compaction` is this model as it stood when the second independent plant round (`../plant-round-2/RESULTS.md`, 10 November, on `work/plant-round-2` until it lands) found three things it can't read. C-11's default keeps that model's logic as it is and puts anything new beside it, so this is a copy with those three added. The route is a proof, and `checks/77-proof-on-host-keeps-compaction` holds that every move stays readable for any size. That proof's host has one area and no columnar copy or window, so this holds those, checked to a stated size. It proves nothing for any size.

## What is new here

| Finding | What the round showed on `../compaction` | Here |
|---|---|---|
| C-1 | A copy counted as held from the start of its write, before it is sealed, passed: `the_columnar_copy_holds_what_left_the_log` read `columnar_to`, the holder's own belief | The bucket's sealed copy is `columnar_sealed_to`, set only when the copy is sealed and kept across a crash, and the property reads it. A rule for the copy like the snapshot's, `what_is_sealed_is_what_a_crash_leaves`. The snapshot's property had the same gap, and now reads `snapshot_stored_to`, what the bucket holds, not `snapshot_to`. The round didn't plant it: on `../compaction` the snapshot counted at its start fails only `a_repeat_in_the_window_gets_its_first_receipt`, by the index it never stored, while `every_confirmed_move_reads_from_the_log_or_a_snapshot` holds (RESULTS.md) |
| C-2 | Dedup answering a repeat from its first receipt forever passed. The witness `a_repeat_past_the_window_is_new` read no repeat | `Repeat` is enabled past the window. A repeat there is decided as new and commits again, and `a_repeat_past_the_window_is_treated_as_new` reads that none is answered from its first receipt. The witness reads a repeat that was taken as new. Rule `past_the_window_a_repeat_is_new` |
| C-3 | A load that never compacts passed, since only the wake-up was read | A load is a step of its own, `Load`, taken even when it finds nothing to take. `a_load_compacts_what_may_go` reads that after a load no entry is left that the stored snapshot covers, the sealed copy holds and the window has passed. Rule `a_load_compacts` |

**C-3 is a promise.** S-LOG-10's bold text says "compaction runs when an actor next loads, or by a wake-up set when its oldest entry passes the window (S-WORK-01), so an actor due for compaction is not idle (B-07)". Both triggers are in the promise itself, not in its why or its status, so a host that never compacts on a load breaks it as written. The wake-up is what keeps an idle actor's log bounded (B-07). The load is what keeps a busy one's bounded when its wake-up comes late. This model reads the load as SPEC says it, at the load: what may go is gone once the load is done. If Sesh means the load only as a cost to save, the rule and its property go.

Each repeat now finds its key's latest receipt, since a key committed again past its window has two. A history read names a position, not a key. Nothing else changed from `../compaction`.

## From the third plant round

The third independent round (`RESULTS-round-3.md`) caught nine of its eleven plants. The two it missed were one finding, CR3-1: a snapshot or copy was known only by the position it names. A snapshot that names the log's length at its finish, having folded what it read at its start, was the same state as one begun later, so nothing could see it name more than it holds. Now two ghosts keep what each write read when it began, kept to its finish and cleared by a crash (`snapshot_folding`, `snapshot_holds_to`, `columnar_copying`, `columnar_holds_to`), and two properties read them: `a_stored_snapshot_holds_what_it_names` and `the_sealed_copy_holds_what_it_names` (S-LOG-10; section 4: each names "the log position it reflects"). The ghosts add no state.

`compaction-waits-a-tick-past-the-window` is caught by this model's own reading of the window's edge (an entry is past its window at `now == at + WINDOW`); decision 157's reading gives only a lower bound, so a host that reads the edge a tick later is not a broken one. Nothing on `main` compacts. The vendored runtime's one snapshot, the capturer's file, names the sequence read in the same read transaction it serializes (`vendor/temperd/crates/storage/src/db.rs`, `begin_read`), so it names what it holds.


## Plant round 4

A fourth independent round wrote seven plants from this model's property list and SPEC rows alone (`RESULTS-round-4.md`). The one this model can express, dedup and compaction reading the window's last tick two ways, is caught. The other six need what it leaves out: a write's action, params and principal (a fingerprint), history pages, a columnar copy per period, a time of an index entry's own, a wake-up armed apart from its commit, and a second holder.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `compact_behind_a_durable_snapshot` | S-LOG-10 | `every_confirmed_move_reads_from_the_log_or_a_snapshot` |
| `what_is_durable_is_what_a_crash_leaves` | S-LOG-10 | the same |
| `compact_behind_the_columnar_copy` | S-LOG-10 | `the_columnar_copy_holds_what_left_the_log` |
| `what_is_sealed_is_what_a_crash_leaves` (new) | S-LOG-10 | the same |
| `an_entry_stays_for_its_window` | S-LOG-10, S-READ-05 | `a_move_in_the_window_reads_from_the_log` |
| `a_snapshot_keeps_the_dedup_index` | S-LOG-10, S-COMMIT-03 | `a_repeat_in_the_window_gets_its_first_receipt` |
| `one_window_for_dedup_and_history` | S-LOG-10, S-COMMIT-03 | the same |
| `past_the_window_a_repeat_is_new` (new) | S-COMMIT-03, S-LOG-10 | `a_repeat_past_the_window_is_treated_as_new` |
| `a_wake_up_behind_the_oldest_entry` | S-LOG-10, S-WORK-01 | `at_rest_nothing_outlasts_the_window_in_the_log` |
| `a_load_compacts` (new) | S-LOG-10 | `a_load_compacts_what_may_go` |

`plants.py` holds the round's plants for `../compaction`, each moved onto this model's text, and one more the round didn't plant: the snapshot's twin of C-1. RESULTS.md says what each came to. This model's author wrote none of `../compaction` and none of the round's plants, but chose its own additions, so no independent round has tried them.

## A reading, for Sesh

As in `../compaction`, and now in SPEC as decision 157's reading: an entry stays in the log for its whole window, since a history read through the read authorizer can't reach the columnar copy (`an_entry_stays_for_its_window`).

C-2 reads S-COMMIT-03's "after which a repeat is treated as new and may apply again" as a promise that it is treated as new: answered from the first receipt past the window would break it. If Sesh reads it as only allowed, the property goes and the witness stays.

## What it leaves out

As in `../compaction`: the fence, restores, epochs and a cached snapshot, which the log model's race models hold. Sealing the copy and its one object per period. S-LOG-10's rule for any size, which is the proof's. How the window's edge reads (S-READ-05's typed mark), which is DST's. A load here compacts in its own step. One that starts the compaction and serves before it ends is not modelled.

## How the code is tied

Nothing on `main` compacts (`docs/NOT-WIRED.md`, `HandlerTxn::delete`, unit `compaction`), so nothing is tied, as for `../compaction`. When compaction is built, its load path is what `a_load_compacts` asks of it.

## Runs

On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=three-moves
cargo run --release --offline --locked -- races
python3 -I plants.py              # the round's plants, each on a scratch copy of this folder and ../small
```
