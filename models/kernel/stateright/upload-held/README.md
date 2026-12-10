# The upload model, held to what the second plant round found, with the sweep chosen

> The first `upload`, which this copy began beside, was retired on 13 November (decision 204 (b)): it modelled the sweep from before decision 164 (f). Where this file names `upload` or `../upload`, it means that copy as it stood at main `12d937200`.

> On 13 November (decision 204 (b)), a reading found that `a_commit_names_the_bytes_its_upload_stored` (U-1) holds with every rule in or out: the step stores the same hash it later compares. It stays: it is the only catch of a plant of the second round (`RESULTS.md`). It is caught by planted bugs (round 2), not by a race.

S-READ-08: a file's bytes go first under an unnamed prefix with their upload time, a move names them by hash, the holder moves them to their name as pending work, and a sweep removes what has outlasted the dedup window. `../upload` is this model as it stood when the second independent plant round (`../plant-round-2/RESULTS.md`, 10 November, on `work/plant-round-2` until it lands) found three things it can't read, and while its finding F-1 waited for Sesh. C-11's default keeps that model's logic as it is and puts anything new beside it, so this is a copy with those findings, and with both answers to F-1: Sesh's pause and the sweep that was built. It is checked to a stated size and proves nothing for any size.

## What it is

As in `../upload`, and more. Time is whole windows' parts: `WINDOW` is what a sweep waits and `DEADLINE` is a request's, which must be shorter. An upload stores its bytes, under its actor, and starts a move. The move commits, or never does. The move to a name is one object-store move, and it is the actor's own pending work. A record is its own actor here. An actor can fail (S-TENANT-05) and recover, and the app can be held (S-EVOLVE-15's default: moves are refused and outside work waits until the release), each once at the sizes below. A failed actor or a held app takes no upload and commits no move, and its moves to names wait.

The size picks the sweep:

| Size | Sweep |
|---|---|
| `default`, `two-records`, `three-uploads` | **As built.** Past the window it asks each object's actor, and keeps the bytes while a committed move waits to name them, or while the actor doesn't answer, as a failed one doesn't. A held app's actor answers, since reads go on under a hold |
| `pause` | **Sesh's, decision 157 item 21 (a).** It pauses for the app while any of its actors has failed, and reads nothing |
| `pause-and-a-window` | Not SPEC's. The pause, also while the app is held, and for a window after the last recovery or release |

One more rule is the host's, and only a pause needs it: `an_up_actor_moves_its_bytes_inside_the_window`. An actor that runs moves committed bytes to their name before their window ends, or, if it comes back after their window, before time goes on. It is what lets "pauses while any of its actors has failed" mean "never swept". The built sweep holds without it.

## From the third plant round

The third independent round (`RESULTS-round-3.md`) caught six of its eight plants. Of the two it missed:

- **UR3-1, the once-a-window bound read from the sweep's own bookkeeping.** `at_most_one_sweep_a_window` reads `swept_early`, which the sweep's step sets from the same `last_sweep` its guard reads, so a sweep that records its cutoff as its time ran twice in a window and passed. A ghost `swept_at`, set in `next_state` from the clock at each sweep that runs, and `no_two_sweeps_in_one_window` read it (S-READ-08). It adds no state. The built sweep on `work/files-land` stores the time its go-ahead commits and holds the next until that time plus the window (`crates/temper-kernel/src/control.rs` there), so it has no such hole.
- **`a-commit-goes-through-while-the-app-is-held`, outside this model's promises.** S-EVOLVE-15's default refuses moves under a hold, but that is `conversion`'s row (`docs/MODELS.md`), not this one's; the hold is here as the world the sweep runs in, and a commit just under a hold leaves no state one just before it doesn't.

UR3-2 is left as it stands. `unnamed_bytes_do_not_stay_for_good` is read at the size's last tick, so a sweep that takes bytes a tick after their window fails it, which SPEC allows. Excusing an object whose window ends at the last tick would narrow what the property reads, so it waits for Sesh's words.


## Plant round 4

A fourth independent round wrote seven plants from this model's property list and SPEC rows alone (`RESULTS-round-4.md`). Three could be written here; two were caught as the model stood. The third, a sweep that stops at the first old object whose actor doesn't answer, takes nothing here, so it is no step at all, and no property read after a sweep or at rest could see it. **`a_sweep_takes_each_old_object_its_actor_lets_go`** reads it now, through `next_state`: while a sweep is due and not paused, it can run and takes each object past its window whose actor answers and whose actor's log names nothing of it (S-READ-08's ask of each old object's actor; S-TENANT-05: a failure delays no other actor). The other four need what this model leaves out: a typed failure apart from silence, two uploads of one hash on one actor kept apart, the move to the name's wake-up, and an answer kept for the caller.

## What is new here

| Finding | What the round showed on `../upload` | Here |
|---|---|---|
| U-1 | L2-012, a move naming the caller's hash, was caught only when no bytes stood under that hash. Naming another file's bytes already under their name passed | Each upload keeps the hash of the bytes it stored, as a ghost, and `a_commit_names_the_bytes_its_upload_stored` reads it at each commit |
| U-2 | F-1's pinned failure, which read every loss of committed bytes, hid a lost wake-up and a move to the name that loses its copy | Each loss of the last copy of bytes a commit names says which step took it: `a_committed_uploads_bytes_are_never_swept` reads the sweep's, which is F-1, and `no_other_step_loses_a_committed_uploads_bytes` every other step's. `at_rest_every_committed_upload_stands_under_its_name` reads that the move to the name ran |
| U-3 | `one_key_names_one_thing` read keys across the app, and a kernel that scoped a key to its actor, as S-COMMIT-03 says, failed it: a false alarm | A key is its actor's. The kernel here dedups per actor, `one_key_names_one_thing` reads per actor, and `a_key_reused_on_another_actor_is_a_different_write` reads S-COMMIT-03's other half |
| F-1 | Pinned failing, for Sesh | Both answers, by the size, and which holds: RESULTS.md |

A record's bytes are there for it when they stand under their name or under the unnamed prefix as its own upload left them, since an unnamed object is its actor's. At one record, which the default size has, that is what `../upload` read.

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
| `different_bytes_under_one_key_conflict` | `one_key_names_one_thing`, now on its actor |
| `the_sweep_keeps_what_a_committed_move_names` (built) | `a_committed_uploads_bytes_are_never_swept` |
| `the_sweep_keeps_what_an_unanswering_actor_holds` (built) | the same |
| `the_sweep_pauses_while_an_actor_has_failed` (Sesh's) | the same, at `pause-and-a-window` |
| `the_sweep_pauses_while_the_app_is_held` | the same, at `pause-and-a-window` |
| `the_sweep_waits_a_window_past_a_recovery` | the same, at `pause-and-a-window` |
| `an_up_actor_moves_its_bytes_inside_the_window` | the same, at `pause-and-a-window` |

`unnamed_bytes_do_not_stay_for_good` is at rest, with every actor back and no hold. `plants.py` holds the round's plants for `../upload`, each moved onto this model's text. RESULTS.md says what each came to. This model's author wrote none of `../upload` and none of the round's plants, but chose its own additions, so no independent round has tried them.

## Findings, for Sesh and the lead

**P-1. Sesh's pause, as SPEC words it, does not keep the promise, and the sweep as built does** (RESULTS.md, "Which sweep holds the promise"). The pause fails two ways. A hold on the app (S-EVOLVE-15's default) stops the moves to names while no actor has failed, so the sweep goes on and takes them (6 steps). And the pause lifts at a recovery, so the sweep can come before the recovered actor's move to its name (7 steps). The pause also rests on a timing rule, that an actor that runs moves its committed bytes within the window, which the built sweep doesn't need. A pause that also waits out a hold and a window past each end holds at the default size. That is a SPEC change, and it still needs the app to learn of each failure across nodes, which isn't built. Which sweep stands is Sesh's (FOR-SESH-SHORT item 30). Nothing here says the built code is wrong. No walk ties this model to it.

## What it leaves out

As in `../upload`: sealing and erasure (S-LOG-08), the size budget, the authorizer and its caller, and a replaced holder's late write naming bytes past the window. A sweep here is one step, so an actor that fails while a sweep runs is not modelled; under the built sweep its object's ask then goes unanswered and the object is kept. The control actor failing, which fails its app and stops the sweep with it, is not modelled apart. How the app learns that an actor has failed, which the pause needs and which no code has across nodes (records, `unit-notes/files-land.md`), is not modelled: the pause here reads it for free.

## How the code is tied

The built sweep is on `work/files-land`, not on `main` yet: `sweep` and `swept` in `crates/temper-host/src/node_task.rs` ask `ObjectAsk::Names` of each past-window object's actor, which `crates/temper-kernel/src/commit/files.rs` answers from that actor's pending moves, and keep the object when the answer says a move waits or when no answer comes. Nothing walks this model against it. `docs/NOT-WIRED.md` on that branch names Sesh's pause as not built.

## Runs

On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check                       # the sweep as built
cargo run --release --offline --locked -- check --size=pause          # Sesh's pause
cargo run --release --offline --locked -- check --size=pause-and-a-window
cargo run --release --offline --locked -- races
python3 -I plants.py                                                  # the round's plants, each on a scratch copy
```
