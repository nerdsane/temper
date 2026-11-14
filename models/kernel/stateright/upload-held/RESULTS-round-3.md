# Plant round 3 on upload-held

10 November 2026. Plants by an agent that wrote none of this model and none of `../upload`, chosen from S-READ-08, S-COMMIT-03 and decision 157 item 21 and from what a host's upload, sweep and moves to names could get wrong, written and committed (`f24fc6227`) before this model's `plants.py` was read. `plants-round-3.py` holds them; `../plant-round-3/plants.py` runs them, each an exact edit to a scratch copy of `models/kernel/stateright`, built afresh, searched to the end on one thread, and each property that fails searched again with `../small`'s shortest-run search (`--stop`), whose length is the one given.

Sizes: the README's `default`, `two-records` and `three-uploads` (the sweep as built), `pause` (Sesh's pause) and `pause-and-a-window`. `pause` fails with no plant in, by design (the README's P-1): `a_committed_uploads_bytes_are_never_swept` (6) and `at_rest_every_committed_upload_stands_under_its_name` (9). There a plant counts only by a property the control doesn't fail, and the tables say so.

What ran: through `run/ws-run` (a run slot), on workspace-temper-v2-4, under `ulimit -v 40000000` and an 8G cap per search, three plants at a time. Run 1 at `f24fc6227` (the control, seven plants kept, and the three dropped below); run 2 at `3c876f395` (`a-recovery-loses-the-actors-moves-to-names` and the four `finding-` plants). Outputs on that workspace: `~/.local/state/plant-round-3/out/upload-held/<plant>.txt`, and `~/plant-round-3-upload-held.log`. Every search ran to its end; none hit a cap or the timeout.

## Sanity

| Size | Control |
|---|---|
| `default` | every property holds, 45,162 states, every witness reached |
| `two-records` | every property holds, 249,588 states, every witness reached |
| `three-uploads` | every property holds, 272,018 states, every witness reached |
| `pause` | P-1's two fail, as pinned: `a_committed_uploads_bytes_are_never_swept` (6), `at_rest_every_committed_upload_stands_under_its_name` (9); witness `a_sweep_passes_a_committed_uploads_bytes_still_unmoved` not reached |
| `pause-and-a-window` | every property holds, 103,552 states; the same witness not reached |

The counts are `RESULTS.md`'s. The one witness unreached at the pause sizes is the one `RESULTS.md` explains (a pause never meets such bytes), and it is reached at each built-sweep size, so no property of this model holds for want of a run that could break it.

## Plants

Steps are the shortest run's, at the first size listed; where another size differs it says so.

| Plant | What it does, and the SPEC row | Caught? | Property (shortest steps), size | Shortest run |
|---|---|---|---|---|
| `the-sweep-asks-the-log-by-hash-not-the-objects-actor` | wrong rule: the sweep keeps an object while any commit names its hash, not while its own actor's committed move waits. S-READ-08 | caught, at `two-records` only (one record can't show it) | `unnamed_bytes_do_not_stay_for_good` (9) | Upload{r0,h0,k0}, Upload{r1,h0,k0}, CommitTheMove(0), DropTheMove(0), MoveToItsName{r0,h0}, Tick, Tick, Tick, Tick |
| `a-held-actor-answers-that-nothing-waits` | wrong rule: under a hold an actor answers the ask from the pending work it would run now, none. S-READ-08 as built, S-EVOLVE-15's default | caught at each built-sweep size | `a_committed_uploads_bytes_are_never_swept` (6); `at_rest_every_committed_upload_stands_under_its_name` (9; 8 at `three-uploads`) | Upload{r0,h0,k0}, CommitTheMove(0), Tick, Hold, Tick, Sweep |
| `the-actor-answers-from-its-latest-commit-only` | wrong rule: the actor answers from its record's current blob, so an earlier committed move's bytes go. S-READ-08 | caught at each built-sweep size | `a_committed_uploads_bytes_are_never_swept` (8); the at-rest property (12; 11 at `three-uploads`) | Upload{r0,h0,k0}, Upload{r0,h1,k1}, CommitTheMove(0), CommitTheMove(0), Tick, Hold, Tick, Sweep |
| `bytes-stored-under-the-first-actors-prefix` | wrong rule: every upload's bytes go under one actor's unnamed prefix. S-READ-08, S-COMMIT-04 | caught, at `two-records` only | `a_commit_names_only_bytes_the_store_has` (2); the at-rest property (6) | Upload{r1,h0,k0}, CommitTheMove(0) |
| `a-sweep-records-its-cutoff-as-its-time` | wrong rule: the sweep stores the cutoff it listed to (now less a window) as when it ran, so it may run again a tick later. S-READ-08, B-07 | **not caught** at any size (`default` 45,162 states, `two-records` 249,588, `three-uploads` 272,186) | | finding UR3-1 |
| `the-sweep-takes-only-what-is-a-tick-past-the-window` | wrong bound, the safe way: the sweep takes an object a tick after its window | caught, but only at the size's last tick: a false alarm by SPEC's words, finding UR3-2 | `unnamed_bytes_do_not_stay_for_good` (6; 5 at `three-uploads`); at `pause` also, beyond P-1's two | Tick, Tick, Upload{r0,h0,k0}, DropTheMove(0), Tick, Tick |
| `a-commit-goes-through-while-the-app-is-held` | dropped guard: the naming move commits under a hold. S-EVOLVE-15's default | **not caught** (45,162, 249,588 and 272,138 states) | | outside this model's promises (below) |
| `a-recovery-loses-the-actors-moves-to-names` | missing step: a recovered actor doesn't arm again the moves to names its commits left pending. S-READ-08, S-WORK-01, S-TENANT-05 | caught at every size, `pause-and-a-window` included | `at_rest_every_committed_upload_stands_under_its_name` (5); `unnamed_bytes_do_not_stay_for_good` (6) at the built-sweep sizes | Upload{r0,h0,k0}, CommitTheMove(0), Tick, Fail(0), Recover(0) |

Six of eight caught; one of the six only at the size's last tick, which SPEC doesn't ask for.

At `pause`, no plant but `the-sweep-takes-only-what-is-a-tick-past-the-window` adds a failing property to P-1's two. At `pause-and-a-window`, the plants on the ask (`the-sweep-asks-...`, `a-held-actor-...`, `the-actor-answers-...`) hold, as they should: that sweep asks nothing.

**Dropped as the author's, once `plants.py` was read** (moved to `DUPLICATES` in `plants-round-3.py`, not run again; each ran once in run 1, before the author's file was read, and gave the author's result): `a-second-upload-of-the-same-bytes-keeps-the-first-time` is `second-upload-keeps-the-first-upload-time` (`a_commit_names_only_bytes_the_store_has` 6, the at-rest property 9); `a-read-serves-bytes-whose-move-is-still-on-its-way` is `read-serves-bytes-of-a-move-on-its-way`, the same edit (`bytes_no_commit_names_are_never_read` 2); `a-key-is-read-across-the-app` is `key-scoped-to-the-app`, the same edit (`a_key_reused_on_another_actor_is_a_different_write` 4, at `two-records`). `a-sweep-records-its-cutoff-as-its-time` is not the author's `sweep-twice-in-a-window-by-one`: that one weakens the guard and leaves the time the guard and the property read true, so it is caught (7); this one keeps the guard and makes the time wrong.

**`a-commit-goes-through-while-the-app-is-held`.** S-EVOLVE-15's default refuses moves under a hold, but that is not a promise this model claims (its rows are S-READ-08 and S-COMMIT-03; `docs/MODELS.md` has S-EVOLVE-15 under `conversion`). The hold is here as the world the sweep runs in. And a commit under a hold leaves no state a commit just before the hold doesn't: the counts at `default` and `two-records` are the control's. So nothing for this model; not a finding.

## Finding UR3-1: the once-a-window bound is read from the sweep's own bookkeeping

`at_most_one_sweep_a_window` reads `swept_early`, which the sweep's step sets from `due`, computed from `last_sweep`, the same time the guard reads. A sweep that keeps that time wrong breaks S-READ-08's "at most once per window, counted in B-07" and the property can't see it: with `last_sweep` set to the cutoff (now less a window), the sweep runs at time 2 and again at time 3, each taking an object, and every property holds. That is the shape of a slip an implementation could make, a sweep that records how far it listed rather than when it ran.

Run 2 shows the proposal works. `finding-sweep-ghost-*` add a ghost, `swept_at`, set in `next_state` at each sweep that runs, and the property `no_two_sweeps_in_one_window`, which reads it:

| Plant | `default` | `two-records` | `three-uploads` | `pause` | `pause-and-a-window` |
|---|---|---|---|---|---|
| `finding-sweep-ghost-alone` | holds, 45,162 | holds, 249,588 | holds, 272,018 | P-1's two only | holds, 103,552 |
| `finding-sweep-ghost-with-the-cutoff-as-the-time` | `no_two_sweeps_in_one_window` (7) | (7) | (7) | (7), beyond P-1's two | (7) |

Shortest run: Upload{r0,h0,k0}, Tick, Upload{r0,h0,k0}, Tick, Sweep, Tick, Sweep. The ghost adds no states.

## Finding UR3-2: unnamed_bytes_do_not_stay_for_good is read at the size's last tick

The property is read at rest, and the size's last tick (MAX_TIME) is a rest that time cannot pass. So bytes whose window ends exactly at the last tick count as kept for good, though the next tick's sweep would take them. A sweep that takes bytes a tick after their window fails it (6 steps: two ticks, an upload, its move dropped, two ticks). SPEC asks only that bytes no move names are "removed off the answer path once the dedup window has passed" by a sweep "at most once per window", which allows a lag of up to a window, as `RESULTS.md` says itself in explaining `an-empty-sweep-counts`. So this catch is a false alarm of the time horizon, not of a broken sweep.

Run 2: `finding-horizon-*` read the property with time able to go on one tick (an object whose window ends at the last tick is excused there). The tick-late sweep then holds at `default` (36,556 states), `two-records` (201,484), `three-uploads` (206,428) and `pause-and-a-window` (85,454), every witness reached at the built-sweep sizes; at `pause` it adds nothing to P-1's two. And `the-sweep-asks-the-log-by-hash-not-the-objects-actor`, which keeps bytes for good, is still caught by it at `two-records` (9). `compaction-held`'s `at_rest_nothing_outlasts_the_window_in_the_log` is read the same way (its round-3 results).

## For RESULTS.md (held for Sesh)

The text below is proposed for this model's `RESULTS.md`, as a new section. That file exists, so changing it is a protected modification and waits for Sesh's words (run/LANDING.md rule 7); the model's source is not changed here either.

> ### Plant round 3 (10 November): UR3-1 and UR3-2
>
> An independent round's plants (`plants-round-3.py`, `RESULTS-round-3.md`) found two things this model doesn't read.
>
> **UR3-1, a plant.** `a-sweep-records-its-cutoff-as-its-time` stores the cutoff a sweep listed to as the time it ran, so the sweep runs again a tick later, against S-READ-08's "at most once per window". It is not caught at any size: `at_most_one_sweep_a_window` reads `swept_early`, which the step sets from the same `last_sweep` its guard reads. Proposed: a ghost of when each sweep ran, set in `next_state` and read by `no_two_sweeps_in_one_window`. With it in, the control holds with its own state counts and the plant is caught in 7 steps at every size.
>
> **UR3-2, a reading.** `unnamed_bytes_do_not_stay_for_good` is read at the size's last tick, where time can't go on, so a sweep that takes bytes a tick after their window fails it, though SPEC (removed once the window has passed, a sweep at most once a window) allows a lag up to a window. Proposed: excuse there an object whose window ends at the last tick. With that, the tick-late sweep holds at every built-sweep size and a sweep that keeps bytes for good is still caught (9 steps at `two-records`).
>
> Not in the model yet: changing `src/` is C-11's new-beside-old question for the lead and Sesh.
