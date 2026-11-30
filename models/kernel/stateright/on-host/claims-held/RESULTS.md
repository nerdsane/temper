# The claims model, held: results

10 November 2026. `README.md` says what this model adds to `../claims`; `../claims/RESULTS.md` holds every result of that model, all of which this one keeps, since it changes no step. Every run here was on workspace-temper-v2-7 through `run/ws-run` (its run slots), under `ulimit -v 12000000`, from branch `work/models-held-c-mc` and a run checkout of it: the sizes and races at `8e69d3c90` (08:26 UTC) and the sizes again at `f49eecc61` for the check rows (10:36), the same model source as the plants', the plants at `0352847ea` (08:29 to 10:33 UTC, in two batches), which changes the model's source only in the first-failure table's length (`src/search.rs`). A stopped search or a memory cap is no result, and none counts as a catch or a miss.

## With no plant, at the sizes checks 75 and 76 pin

Each is DFS with symmetry over nodes on four threads, as those checks run it, and each count is `../claims`'s at that size: the new properties and witness add no state.

| Size | States | s | What it says |
|---|---:|---:|---|
| `reply-gonly` (check 75's row) | 1,022,423 | 20.0 | every property as `../claims`'s row says, and U-5 checked; S-2h vacuous (no exists conflict at one claimer); W-U5 reached |
| `reply-gonly`, quiescence (check 75's row) | 1,022,423 | 29.6 | L-1, L-2, L-6, L-8, Q checked, every goal witness reached |
| `reply-slice` CRASHES=0 DROPS=0 (check 76's) | 249,352 | 9.8 | as `../claims`'s row, U-1 to U-5 checked; S-2h vacuous |
| `reply-uslice` CRASHES=0 DROPS=0 | 249,352 | 10.2 | as `../claims`'s row, U-2 to U-5 checked |
| `reply-vagain` CRASHES=0 DROPS=0 | 8,014 | 0.4 | as `../claims`'s row, U-5 and S-2h checked (W-S2e reached) |
| `reply-gclose` CRASHES=0 DROPS=0 | 23,600 | 1.2 | as `../claims`'s row, U-5 checked |
| `reply-vagain` CRASHES=0 DROPS=0 LAPSES=1 | 32,056 | 1.0 | as `../claims`'s row, LS-1, U-5 and S-2h checked |
| `reply-slice` CRASHES=0 DROPS=0 STEALS=2 RELOADS=0 (new) | 25,102,272 | 940.9 | every property holds, the search complete: the size where GrantClaim's G-FRESH is needed (CL-2) |

`../claims`'s table of first failures had 34 places, for its 24 properties, 3 diagnostics and 7 goals; with U-5 and S-2h it needs 36, and before that was fixed the liveness search panicked at its first goal (index 34). It is 36 now, with a check at build time.

Races (`races/`, four threads): 21 of 21 as required. The two new ones:

| Race | With its rule | With it out |
|---|---|---|
| `grant_answers_taken_only_from_a_fresh_view` (CL-2) | holds, 25 states, every witness reached | `every_taken_answer_names_who_the_log_holds_the_slot_for` fails in 7 steps |
| `claim_id_names_its_position` (CL-3) | holds, 34 states, every witness reached | `a_new_attempt_is_decided_as_new` fails in 5 steps, `at_rest_the_new_attempt_has_committed` in 6 |

## The round's plants, aimed at this model

`plants.py` runs every plant of `../../plant-round-2/plants/on-host-claims.py` with the round's own judge, the probe rows left out since U-5 is this model's own. Lengths are DFS's shortened runs, upper bounds, as the round's are. The plain C0D0 rows ran on one thread.

| Plant | Size | Caught by (at most, steps) | The round's |
|---|---|---|---|
| `check-never-answers-bound` | `reply-slice` C0D0 | S-1a (10), U-1 (13), U-4 (13) | the same |
| `one-holder-per-slot-taken-out` | `reply-slice` C0D0 | S-1a (10), U-1 (13) | the same |
| `give-up-applies-twice` | `reply-gclose` C0D0 | SC-3 (21), S-1a (21), M-1 (21), M-3 (23) | the same |
| `settle-releases-a-bound-claim` | `reply-slice` C0D0 | U-1 (11), U-4 (11) | the same |
| **`settle-binds-an-abandoned-claim`** | `reply-slice` C0D0 | **U-5 (14)** | NOT CAUGHT by safety; U-1, U-3, U-4 vacuous (CL-1) |
| `settle-binds-an-abandoned-claim`, quiescence | `reply-gonly`; `reply-slice` | L-8 (19); L-8 (22) | the same |
| `got-claim-takes-another-attempts-abandoned-grant` | `reply-slice` C0D0 | S-1a (15), U-1 (17), U-3 (15), U-4 (17) | the same, found before the round's 600 s limit; complete here |
| **`grant-answers-taken-from-a-stale-view`** | `reply-slice` C0D0 | NOT CAUGHT (249,432 states) | NOT CAUGHT (CL-2) |
| **`grant-answers-taken-from-a-stale-view-two-steals-no-reload`** | the new size, until its first failure | **S-2d (20)** | at two steals with a reload S-2d (20), at a size whose search did not end |
| `give-up-sent-when-the-close-is-staged` | `reply-gclose` C0D0 | M-4 (8), U-1 (15) | the same |
| **`claim-asked-before-the-repeat-test`** | `reply-vagain` C0D0 | **S-2h (8)**; SC-3 and S-2(a) to (c) still vacuous, since the repeat is answered `exists` now, never with its first receipt | NOT CAUGHT, explained, the same four vacuous (CL-4) |
| `check-is-never-asked` | `reply-gonly` quiescence C0D0 | L-2 (10), L-6 (12), L-8 (10), Q (10) | the same |
| `give-up-is-never-delivered` | `reply-gclose` quiescence C0D0 | L-4 (19), L-9 (19) | the same |
| `claim-answer-lost-with-no-resend` | `reply-gonly` quiescence CRASHES=0 | L-2 (7), L-6 (10), L-8 (7), Q (7) | the same |
| `claim-id-without-its-epoch` | `reply-slice` C0D0; `reply-gonly` quiescence | NOT CAUGHT by safety (69,520 states); L-2 (21), L-6 (21), L-8 (21), Q (21) | the same |
| `claim-id-without-its-epoch-and-position-gonly-quiescence` | `reply-gonly` quiescence | L-2 (17), L-6 (11), L-8 (17), Q (17) | the same |
| **`claim-id-without-its-position`** | `reply-vagain`; `-answers-kept`; `-slice` (new: `reply-slice` C0D0); quiescence at `reply-gonly` and `reply-slice` | NOT CAUGHT: 6,070; 6,082; 103,552; 1,660; 40,840 states | NOT CAUGHT (CL-3): the main model can't end an attempt at its epoch with no fault, and race `claim_id_names_its_position` is where the rule is needed |
| `abandon-valid-ignores-a-carried-claim` | `reply-slice` C0D0 | NOT CAUGHT (249,352), explained as the round did: AnswerCheck reads the same view in the same step and answers `bound` first | explained |
| `carry-an-abandoned-claim` | `reply-slice` C0D0 | NOT CAUGHT (249,352), explained: GotClaim takes only its own attempt's answer, and AnswerCheck abandons only a dead attempt | explained |
| `got-claim-takes-another-attempts-grant` | `reply-slice` C0D0 | NOT CAUGHT (1,299,976), explained, as the round | explained |
| `claim-resend-skips-the-recheck` | `reply-slice` C0D0 | NOT CAUGHT (249,352, its control's count), explained: no reachable state has a replaced holder of the claimer with its request off the wire | explained |
| `check-abandons-a-live-attempt-and-it-is-carried` | `reply-slice` C0D0, one thread | no result: the harness's limit | no result |
| `check-abandons-a-live-attempt-and-it-is-carried-until-failure` | `reply-slice` C0D0, four threads, until its first failure | S-1a (14), U-1 (16), U-3 (14), U-4 (16) | the same |
| `check-abandons-a-live-attempt-until-failure` | `reply-slice` C0D0, until its first failure | NOT CAUGHT, explained, complete (7,930,896 states): AnswerCheck's guard is backed by G-CLAIM's | the same |
| `grant-answers-taken-from-a-stale-view-two-steals` | `reply-slice` C0D0 STEALS=2, until its first failure | S-2d (20) | the same |
| `got-claim-takes-another-attempts-abandoned-grant-answers-kept` | `reply-slice` C0D0, answers kept | S-1a (46), U-1 (48), U-3 (46), U-4 (48), found before the model's 600 s limit stopped the search at 13,707,086 states | the same |
| `got-claim-takes-another-attempts-grant-answers-kept` | the same | no result: stopped at the model's 600 s limit, 11,926,264 states, every property holding so far | NOT CAUGHT, complete at 12,529,024 states |
| `claim-id-without-its-epoch-answers-kept` | `reply-slice` C0D0, answers kept | NOT CAUGHT by safety (342,248 states), as the round; caught by liveness above | the same |
| `claim-id-without-its-position-gonly-two-rounds` | `reply-gonly` quiescence ROUNDS=2 | NOT CAUGHT, complete (668,180 states) | the same (CL-3) |
| `claim-id-without-its-position-review-size` | `reply-slice` quiescence DROPS=0 ROUNDS=2, the 1 November review's size | L-8 (62), found before the search stopped at 18,679,557 states; not judged, since the size fails with no plant (below) | the same |
| `claim-resend-skips-the-recheck-one-drop` | `reply-slice` CRASHES=0, one drop | NOT CAUGHT (1,551,924 states, its control's count), explained as above | the same |
| `max-log-lifted-with-two-rounds` | `reply-vagain` C0D0 MAX_LOG=10 ROUNDS=2 | holds, 8,014 states, as the round: lifts nothing here | the same |

With no plant at the review's size, `control-review-size`, L-8 fails in 87 steps, found before the search stopped at 23,594,742 states: `../claims`'s finding 13, its L-8 bookkeeping across a restore that shrinks, which this model leaves as it is. So no plant is judged there.

Controls in the same runs, each the round's count: `control-slice` 249,352, `control-uslice` 249,352, `control-gclose` 23,600, `control-vagain` 8,014, `control-gonly-quiescence` 1,998, `control-slice-quiescence` 54,368, `control-slice-answers-kept` 995,312, `control-vagain-answers-kept` 8,194, `control-gonly-quiescence-every-fault` 1,022,423, `control-vagain-every-fault` 6,170,236 and `control-gclose-a-crash` 4,053,224 (each with D-S3 failing, the diagnostic of `../claims`'s finding 10), `control-slice-one-drop` 1,551,924, `control-gonly-two-rounds` 1,022,423.

## What did not run

The three-node sizes (`v3`, `u3`), `usame`, `w`, `f10` and `f10v` with any plant; `--check=fair`; any BFS rerun, so every length above is DFS's shortened run; the comparison designs under the fence at the store. Not rerun here, since each was no result in the round and is the same search: `control-gclose-every-fault`, `control-slice-two-steals` (with a reload), `check-abandons-a-live-attempt` and its quiescence form.
