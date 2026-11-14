# Plant round 3 on compaction-held

10 November 2026. Plants by an agent that wrote none of this model and none of `../compaction`, chosen from S-LOG-10 and S-COMMIT-03 and from what a host's compaction could get wrong, written and committed (`f24fc6227`) before this model's `plants.py` was read. This model's `RESULTS.md`, which names that file's plants, was read for its results first. `plants-round-3.py` holds them; `../plant-round-3/plants.py` runs them, each an exact edit to a scratch copy of `models/kernel/stateright`, built afresh, searched to the end on one thread at both sizes the README lists, `default` (MOVES 2, WINDOW 2, MAX_TIME 3, CRASHES 1) and `three-moves`, and each property that fails searched again with `../small`'s shortest-run search (`--stop`), whose length is the one given.

What ran: through `run/ws-run` (a run slot), on workspace-temper-v2-4, under `ulimit -v 40000000` and an 8G cap per search, three plants at a time. Run 1 at `f24fc6227` (the control and the eleven plants); run 2 at `3c876f395` (the three `finding-` plants). Outputs on that workspace: `~/.local/state/plant-round-3/out/compaction-held/<plant>.txt`, and `~/plant-round-3-compaction-held.log`. Every search ran to its end; none hit a cap or the timeout.

## Sanity

The control holds every property at `default` (23,678 states) and at `three-moves` (598,322 states), as `RESULTS.md` says, and reaches every witness at both: `an_entry_goes_behind_both`, `a_crash_loses_a_snapshot_on_its_way`, `a_repeat_past_the_window_is_new`, `a_repeat_is_answered_from_the_index_of_a_snapshot`, `a_load_compacts`. So no property holds for want of a run that could break it.

## Plants

Shortest steps are the same at both sizes for every plant here; the run is the `default` one.

| Plant | What it does, and the SPEC row | Caught? | Property (shortest steps) | Shortest run |
|---|---|---|---|---|
| `a-load-takes-one-entry-at-a-time` | wrong rule: a load compacts only the oldest entry it may. S-LOG-10 | caught | `a_load_compacts_what_may_go` (9) | Commit(0), Commit(1), Tick, Tick, BeginSnapshot, FinishSnapshot, BeginColumnar, FinishColumnar, Load |
| `a-new-snapshot-indexes-only-what-it-adds` | wrong rule: a snapshot's dedup index holds only the keys past the last stored snapshot. S-COMMIT-03, S-LOG-10 | caught | `a_repeat_in_the_window_gets_its_first_receipt` (7) | Commit(0), BeginSnapshot, Commit(1), FinishSnapshot, BeginSnapshot, FinishSnapshot, Repeat(0) |
| `a-crash-forgets-the-snapshots-index` | missing durability: the index is the holder's memory, and a crash loses it while the stored snapshot covers its positions. S-COMMIT-03 | caught | `a_repeat_in_the_window_gets_its_first_receipt` (5) | Commit(0), BeginSnapshot, FinishSnapshot, Crash, Repeat(0) |
| `the-index-keeps-a-keys-first-receipt` | wrong rule: dedup finds a key's first entry, not its latest, so a key committed again past its window is judged by its expired receipt. S-COMMIT-03 | caught | `a_repeat_in_the_window_gets_its_first_receipt` (5) | Commit(0), Tick, Tick, Repeat(0), Repeat(0) |
| `compaction-waits-a-tick-past-the-window` | wrong bound, the safe way: compaction takes an entry a tick after its window ends. S-LOG-10 | caught, at the window's edge (below) | `a_load_compacts_what_may_go` (8), `at_rest_nothing_outlasts_the_window_in_the_log` (8) | Commit(0), Tick, Tick, BeginSnapshot, FinishSnapshot, BeginColumnar, FinishColumnar, Load |
| `a-load-ignores-the-window` | dropped guard on one path: the load checks the snapshot and the copy, not the window. S-LOG-10, decision 157's reading, S-READ-05 | caught | `a_move_in_the_window_reads_from_the_log` (7) | Commit(0), BeginSnapshot, FinishSnapshot, BeginColumnar, FinishColumnar, Load, ReadHistory(0) |
| `a-snapshot-names-the-length-at-its-finish` | wrong rule: a stored snapshot names the log's length at its finish, not what it folded at its start. S-LOG-10, section 4 | **not caught** (23,678 and 598,322 states, the control's own) | | finding CR3-1 |
| `the-copy-names-the-length-at-its-seal` | wrong rule: the sealed copy names the log's length at its seal, not what it copied. S-LOG-10 | **not caught** (23,678 and 598,322 states) | | finding CR3-1 |
| `a-load-clears-the-wake-up` | missing step: a load that compacts sets no wake-up for the oldest entry left. S-LOG-10, S-WORK-01, B-07 | caught | `at_rest_nothing_outlasts_the_window_in_the_log` (10) | Commit(0), Tick, Commit(1), Tick, BeginSnapshot, FinishSnapshot, BeginColumnar, FinishColumnar, Load, Tick |
| `a-repeat-reads-the-tail-past-the-snapshot-on-its-way` | wrong rule: dedup reads the log only past a snapshot not yet stored. S-COMMIT-03 | caught | `a_repeat_in_the_window_gets_its_first_receipt` (3) | Commit(0), BeginSnapshot, Repeat(0) |
| `a-load-compacts-behind-the-snapshot-on-its-way` | dropped guard on one path: the load counts a snapshot being written as durable. S-LOG-10 | caught | `every_confirmed_move_reads_from_the_log_or_a_snapshot` (7) | Commit(0), Tick, Tick, BeginSnapshot, BeginColumnar, FinishColumnar, Load |

Nine of eleven caught.

**Against the author's plants**, read after the above were committed: none is the same edit. `a-load-compacts-behind-the-snapshot-on-its-way` is the author's `compact-behind-the-snapshot-on-its-way` narrowed to the load's path (the author's weakens the guard both paths share); it was kept and shows the load's path alone is guarded. `compaction-waits-a-tick-past-the-window` is the author's `history-window-one-tick-short` the other way.

**The window's edge.** `compaction-waits-a-tick-past-the-window` is caught because `may_go_to` and the at-rest property read an entry as past its window at `now == at + WINDOW`, while the plant reads it so a tick later. Decision 157's reading gives only a lower bound ("no sooner than its window ends"), and the README leaves how the edge reads to DST (S-READ-05's typed mark). So this catch is the model's own convention at the edge, not a defect SPEC names; it is listed so a host that reads the edge the other way isn't taken for a broken one. The at-rest half of it is read at the size's last tick (MAX_TIME 3), as `upload-held`'s round-3 results say of its at-rest property.

## Finding CR3-1: a snapshot or a copy is known only by the position it names

Both plants change what the stored snapshot and the sealed copy say they hold, and leave the model's reachable states exactly as they were: 23,678 and 598,322, the control's counts. A snapshot whose write began at length 1 and that names length 2 at its finish is, in this model's state, the same as one whose write began at length 2, since nothing keeps what a write read when it began. So no property here can see a snapshot or a copy that names more than it holds, and compaction behind one loses the entries between (S-LOG-10: "only once a durable snapshot covers its position and the columnar copy holds it"; section 4: every snapshot or copy "names, for each actor it holds, the log position it reflects"). C-1 kept the bucket's word apart from the holder's; this is the next step, keeping what the bucket's object holds apart from what it is labelled.

That is a slip an implementation could well make: a snapshot or a copy that records the log's length at its finish, or the position of the newest commit when it seals, while it folded or copied what it read at its start.

Run 2 shows the proposal works. The `finding-` plants add two ghosts, what a snapshot and a copy read when their write began (kept across the write, cleared by a crash), and two properties, `a_stored_snapshot_holds_what_it_names` (`snapshot_stored_to <= snapshot_holds_to`) and `the_sealed_copy_holds_what_it_names` (`columnar_sealed_to <= columnar_holds_to`):

| Plant | `default` | `three-moves` | Shortest run |
|---|---|---|---|
| `finding-ghosts-alone` (the ghosts and properties, no plant) | holds, 23,678 states | holds, 598,322 states | |
| `finding-ghosts-with-a-snapshot-named-at-its-finish` | `a_stored_snapshot_holds_what_it_names` (4) | the same (4) | Commit(0), BeginSnapshot, Commit(1), FinishSnapshot |
| `finding-ghosts-with-the-copy-named-at-its-seal` | `the_sealed_copy_holds_what_it_names` (4) | the same (4) | Commit(0), BeginColumnar, Commit(1), FinishColumnar |

The ghosts add no states (the counts are the control's), every witness is reached with them in, and each plant is caught in four steps, at its finish, before any compaction.

## For RESULTS.md (held for Sesh)

The text below is proposed for this model's `RESULTS.md`, as a new section. That file exists, so changing it is a protected modification and waits for Sesh's words (run/LANDING.md rule 7); the model's source is not changed here either.

> ### Plant round 3 (10 November): CR3-1, a snapshot or copy known only by the position it names
>
> An independent round's plants `a-snapshot-names-the-length-at-its-finish` and `the-copy-names-the-length-at-its-seal` (`plants-round-3.py`, `RESULTS-round-3.md`) have the stored snapshot, or the sealed copy, name the log's length at its finish while it folded what it read at its start. Neither is caught at `default` or `three-moves`, and neither changes the reachable states (23,678 and 598,322): nothing here keeps what a write read when it began, so a snapshot or copy that names more than it holds is the same state as one begun later. S-LOG-10 lets an entry go only once a durable snapshot covers its position and the columnar copy holds it, and section 4 has each name the position it reflects. Proposed: a ghost of what each write read at its start, kept to its finish and cleared by a crash, and properties `a_stored_snapshot_holds_what_it_names` and `the_sealed_copy_holds_what_it_names`. With them in, the control holds with its own state counts and each plant is caught (RESULTS-round-3.md, run 2). Not in the model yet: changing `src/` is C-11's new-beside-old question for the lead and Sesh.
