# Results of conversion-held

> The first `conversion`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `conversion` or `../conversion`, it means that copy as it stood at main `12d937200`.

Every run below ran on workspace-temper-v2-2 through `ws-run`, on 10 November 2026 at about 08:14 to 08:18 UTC, at commit `d7be12827` (this model as committed then; only `README.md` and this file have changed in this folder since), with an address-space cap (`ulimit -v 12000000`) on a machine other work was sharing, so the seconds are only a guide. Every search ran to its end; none stopped. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/models-of-the-rest/results.txt`, which would pin each word and state count of both sizes and the races, change a check, so they wait for Sesh's words (`run/LANDING.md` rule 7) on branch `work/models-held-d-cop-pins`.

## With no plant, at `../conversion`'s sizes

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 1,526 | 2,113 | 11 | 0.0 | 15 hold | none |
| `--size=stranding` | 70 | 104 | 6 | 0.0 | 15 hold | `a_record_crosses_two_versions`, `a_record_goes_to_quarantine`, `an_intent_is_refused_naming_quarantine`, `an_outcome_is_held`, `a_quarantined_record_is_released`, `a_read_sees_a_record_as_mapped` |
| `--size=default --set MOVES=4` | 1,719 | | | | 15 hold | none |

The last is the round's control with a bound lifted, run by the plants harness, one thread (its lines give no generated count or depth). Every witness is reached at `default`, and `stranding` leaves unreached the six `../conversion` leaves there.

Against `../conversion`: `default` has 1,526 states, not 2,274, since a move here writes only a state its version declares: version 1 has no Ship and version 2 no Pay, so the runs where version 1 shipped a Paid record, or version 2 paid an Open one, are gone. Those were CV-4's: with no plant, `../conversion` wrote Shipped under version 1, which merges Shipped into Paid. `stranding` is the same 70.

## Each rule taken out

`races`, one thread. 10 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `a_version_is_checked_against_the_old` | `stranding` | `no_record_stands_where_its_version_says_nothing` | 2 | 25 |
| `a_move_converts_first` | `default` | `each_move_runs_on_a_record_of_its_own_version` | 2 | 26 |
| `each_converter_in_turn` | `default` | `each_conversion_goes_one_version_at_a_time` | 3 | 64 |
| `a_deploy_writes_no_record` | `default` | `no_deploy_wrote_a_record` | 1 | 6 |
| `a_read_writes_nothing` | `default` | `no_read_wrote` | 2 | 31 |
| `quarantine_holds_moves` | `default` | `a_quarantined_record_takes_nothing_but_its_release` | 6 | 491 |
| `quarantine_holds_timers` | `default` | `a_quarantined_record_takes_nothing_but_its_release` | 6 | 491 |
| `quarantine_refuses_intents` | `default` | `a_quarantined_record_takes_nothing_but_its_release` | 6 | 489 |
| `a_release_lands_in_a_valid_state` | `default` | `a_release_lands_in_a_state_of_the_served_version` | 6 | 493 |
| `a_late_fire_is_handled_by_the_served_version` | `default` | `each_fire_runs_under_what_is_served` | 3 | 69 |

Each takes the steps it takes in `../conversion`; the searches are smaller for the smaller space.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/conversion.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), one thread, each failing property searched again for its shortest run. Every plant's text occurs once in this model as in `../conversion`, so none had to be rewritten. The round's `+probe` rows and `probe-holds` aren't run: each probe is one of this model's own properties, so the plain plant reads it, and the round's `probe-declared-states` is the plain control now. Four runs are new: two for the timer's action with this model's admission weakened, and two of this model's own aimed at the declared states.

| Plant | Size | Caught by (shortest steps) | In `../conversion` |
|---|---|---|---|
| `control`, `control-stranding` | each named | hold: 1,526 and 70 states | hold, 2,274 and 70 |
| `control-bounds-lifted` | `default` MOVES=4 | holds, 1,719 states | holds, 2,934 |
| `version-drops-the-timers-action` | `default` | NOT CAUGHT, and rightly: admission refuses version 1 (70 states; the six witnesses past a deploy not reached) | NOT CAUGHT |
| `version-drops-the-timers-action-unguarded` | `default`, admission reading only the statuses | `no_pending_timer_names_an_action_its_version_lacks` (1) | (no such check there) |
| `version-drops-the-timers-action-without-admission` | `default`, without `a_version_is_checked_against_the_old` | `no_pending_timer_names_an_action_its_version_lacks` (1) | (not run there) |
| `a-fire-on-a-record-not-yet-converted` | `default` | `each_fire_and_intent_runs_on_a_record_of_its_own_version` (2) | NOT CAUGHT |
| `an-intent-applied-before-its-records-conversion` | `default` | `each_fire_and_intent_runs_on_a_record_of_its_own_version` (2) | NOT CAUGHT |
| `an-intent-to-a-quarantined-record-waits` | `default` | `at_rest_no_intent_waits_on_a_quarantined_record` (6) | NOT CAUGHT; one witness |
| `a-held-outcome-is-not-journaled` | `default` | `each_outcome_for_a_quarantined_record_is_journaled` (6) | no property; one witness (CV-5) |
| `a-conversion-applies-the-served-versions-converter` | `default` | `each_conversion_is_its_versions_converter` (4), `each_written_state_is_one_its_version_holds` (5) | NOT CAUGHT |
| `a-conversions-row-is-lost` | `default` | `each_move_runs_on_a_record_of_its_own_version` (3), `each_fire_and_intent_runs_on_a_record_of_its_own_version` (3) | the first (3) |
| `a-release-keeps-the-records-old-version` | `default` | NOT CAUGHT, explained (1,526 states, the control's) | NOT CAUGHT, explained |
| `a-move-writes-a-state-its-version-lacks` (new) | `default` | `each_written_state_is_one_its_version_holds` (4), `each_fire_and_intent_runs_on_a_record_of_its_own_version` (5) | (this is `../conversion`'s own table) |
| `a-converter-lands-where-its-version-declares-nothing` (new) | `default` | `each_written_state_is_one_its_version_holds` (4), `each_fire_and_intent_runs_on_a_record_of_its_own_version` (5) | (no declared states there) |

So every plant of the round that breaks a promise SPEC makes is caught by a property, with a run, and the two that aren't break none here.

**`version-drops-the-timers-action` is not caught, and shouldn't be.** On `../conversion` it was "version 1 drops the timer's action and admission lets it through". Here admission reads the timer's action at every deploy (S-EVOLVE-02: a record strands when "a pending timer or intent names an action the new version lacks"), so the same edit is a version admission refuses, and nothing past the first version is ever served. Only the witnesses past a deploy move, which `checks/79-models-of-the-rest` would fail on once this model's rows are there. With admission weakened to read only the statuses (`-unguarded`), or with its rule out, it is the round's plant again, and fails in 1 step: version 1 deployed with the timer pending.

**`a-release-keeps-the-records-old-version` is explained**, as the round explained it: a record is quarantined only by the served version's converter, which writes it under the served version, so a release that keeps that version changes nothing at this table of three.

The shortest runs, in this model's steps:

- `version-drops-the-timers-action-unguarded`: `Deploy(1)`, with the timer still pending and version 1 naming no action for it.
- `a-fire-on-a-record-not-yet-converted`: `Deploy(1)`, `Fire`: the fire runs under version 1 on a record version 0 last wrote. `an-intent-applied-before-its-records-conversion` is the same with `DeliverIntent`.
- `an-intent-to-a-quarantined-record-waits`: `Deploy(1)`, `Convert`, `Pay`, `Deploy(2)`, `Convert` (Paid to Quarantine), `OutcomeArrives`: nothing is left to do and the intent still waits.
- `a-held-outcome-is-not-journaled`: the same six steps, and the outcome that came while the record stood in Quarantine has no `OutcomeHeld` row.
- `a-conversion-applies-the-served-versions-converter`: `Pay`, `Deploy(1)`, `Deploy(2)`, `Convert`: the conversion from version 0 to 1 applies version 2's converter, sending a Paid record to Quarantine that version 1's converter keeps Paid.
- `a-move-writes-a-state-its-version-lacks`: `Deploy(1)`, `Convert`, `Pay`, `Ship`: the record stands Shipped under version 1, CV-4's run in `../conversion` with no plant.
- `a-converter-lands-where-its-version-declares-nothing`: `Pay`, `Ship`, `Deploy(1)`, `Convert`: version 1's converter keeps Shipped, which version 1 doesn't declare.

## CV-4 in the code

`../conversion` failed CV-4's property with no plant, so the round asked which reading of version 1 is meant. The reading here, a version's moves write only what it declares, is SPEC's (`README.md`). Main's code at `428bc748d`, read for the same path:

- **A move** can't write a status its version doesn't declare: a version's actions are typed against its own status sum by the skin's typechecker (`crates/temper-quint/src/typecheck.rs`, a sum's variants at about lines 433 to 444, a closed row), and the loader checks an action's source statuses are declared (`crates/temper-check/src/loader_checks.rs:914`). The loader itself doesn't type an effect's value (`loader_checks.rs:8`, "the skin's typechecker holds those"; `check_effects` at `:960` checks only that the field exists).
- **A conversion** can. `evolution::compare`'s `strands_of` (`crates/temper-check/src/evolution.rs:179`) takes any converter that sets the status field (`converts`, `:118`) as taking every old status to one the new version declares, and the step's `converted` (`crates/temper-step/src/one_move.rs:129`) writes what the converter computes, with no check that the status is one the new version declares. A converter's reads name the old version's fields, which the skin can't type (`crates/temper-ir/src/kinds/converter.rs:21`), and S-IR-01's converter obligation ("the obligation over the old and new IR plus a run through the step on the touched records") isn't on `main`.
- **Not reachable on `main` today**: a new version over a deployed one is refused at its route, `new_version_not_checked_yet` (`crates/temper-api/src/lib.rs:2130`; `docs/NOT-WIRED.md`, the `evolution::compare` row). So this is not a production bug now. It goes live with the evolution route, and is a red-first DST candidate for the unit that opens it: version 2 drops a status version 1 holds, with a converter that sets the status but keeps that one (`status: this.status`); a record in that status under version 1; deploy version 2; its next move converts it, and it stands in a status version 2 doesn't declare, with the comparison naming no strand.

## Not run

`models/conversion-tie` doesn't exist, so nothing walks this model against code; `races` at any size but each rule's own; any size past three versions (the table has three); two deploys from one base; a cycles check. This model's additions were written by the agent that reran the round's plants on it, so its own properties and the admission at a deploy have had no independent plant round.
