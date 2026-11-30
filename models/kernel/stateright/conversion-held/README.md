# The conversion-held model

> The first `conversion`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `conversion` or `../conversion`, it means that copy as it stood at main `12d937200`.

`../conversion` with what the second plant round (`../plant-round-2/RESULTS-2.md`, its CV-1 to CV-5) found it doesn't read, beside it as C-11's default puts anything new. `../conversion` is unchanged. How a record, a timer, an intent and an outcome cross a deploy: converters, Quarantine, and the shape of what S-EVOLVE-02 must refuse. That's S-EVOLVE-02, 03, 10 and 15, with S-COMMIT-05 and S-IR-01's status field. It is checked to a stated size and proves nothing for any size. S-EVOLVE-02's route is admission's proof of each bundle, which no check covers yet, and a model can't stand for that: this holds what that proof has to keep.

## What it is

One record, its timer, an intent to it and an outcome for it. Three versions in a fixed table: the first serves, the second merges Shipped into Paid, and the third holds no Paid and sends a Paid record to Quarantine. A proposed version that drops Paid and says nothing of it is what `--size=stranding` offers. A conversion is its own journaled step, one version at a time, ahead of the next move on the record. A read sees the record as the converters map it. `props.rs` reads the record and the log.

## What is new against `../conversion`

- **Each version declares its states** (`Version::states`, S-IR-01: "one status field of a payload-free sum"), and its moves are drawn from them: a move starts and ends only in statuses its version declares, as the loader holds for an action's sources and the skin's typechecker for what its effects write. So version 1, which merges Shipped into Paid, has no Ship, and version 2, which holds no Paid, has no Pay and ships from Open. In `../conversion` version 1 shipped a Paid record and version 2 paid an Open one, writing states their own versions don't hold (CV-4, which failed there with no plant).
- **Admission reads every deploy** (`ConversionModel::admits`, under the author's rule `a_version_is_checked_against_the_old`): each status the old version declares goes to one the new version declares or to Quarantine, and the timer's action is one the new version has or maps (S-EVOLVE-02). In `../conversion` only the stranding version was checked; the table's versions all pass, so the searches don't change for it.
- **Properties**, each reading the log or the versions, never a flag set for the rule it keeps:

| Property | Finding | SPEC |
|---|---|---|
| `no_pending_timer_names_an_action_its_version_lacks` | CV-1 | S-EVOLVE-02: "a pending timer or intent names an action the new version lacks" |
| `each_fire_and_intent_runs_on_a_record_of_its_own_version` | CV-2 | S-EVOLVE-10: "handled by the served version as its converter maps it" |
| `each_conversion_is_its_versions_converter` | CV-3 | S-EVOLVE-10: "through each later version's converter in turn" |
| `each_written_state_is_one_its_version_holds` | CV-4 | S-EVOLVE-02: "after conversion its state is not declared"; "every move is checked" |
| `at_rest_no_intent_waits_on_a_quarantined_record` | CV-5 | S-EVOLVE-15: "refuses every intent or message addressed to it" |
| `each_outcome_for_a_quarantined_record_is_journaled` | CV-5 | S-EVOLVE-15: "an outcome that arrives for it is journaled and held" |

The last reads a ghost, `outcome_came_while_quarantined`, set where the outcome arrives from whether the record stood in Quarantine then. Every property of `../conversion` is kept as it was.

**CV-4's reading.** The round asked which reading of version 1 is meant: that it holds Shipped and its comment misleads, or that a move writes a state its version doesn't declare and nothing sees it. SPEC's words settle it: a version's actions are typed against its own status sum (S-IR-01), and "because every move is checked (D34), stored records are valid states of their version" (S-EVOLVE-02's why). So "merges Shipped into Paid" means version 1 holds no Shipped, and no move under it writes one. That is the reading here.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `a_version_is_checked_against_the_old` | S-EVOLVE-02 | `no_record_stands_where_its_version_says_nothing` |
| `a_move_converts_first` | S-EVOLVE-03, S-EVOLVE-10 | `each_move_runs_on_a_record_of_its_own_version` |
| `each_converter_in_turn` | S-EVOLVE-10 | `each_conversion_goes_one_version_at_a_time` |
| `a_deploy_writes_no_record` | S-EVOLVE-03 | `no_deploy_wrote_a_record` |
| `a_read_writes_nothing` | S-EVOLVE-03, S-READ-02 | `no_read_wrote` |
| `quarantine_holds_moves`, `quarantine_holds_timers`, `quarantine_refuses_intents` | S-EVOLVE-15, S-WORK-03 | `a_quarantined_record_takes_nothing_but_its_release` |
| `a_release_lands_in_a_valid_state` | S-EVOLVE-15 | `a_release_lands_in_a_state_of_the_served_version` |
| `a_late_fire_is_handled_by_the_served_version` | S-EVOLVE-10 | `each_fire_runs_under_what_is_served` |

The rules are `../conversion`'s author's. `../plant-round-2` planted that model; `plants.py` here runs its plants against this one, and `RESULTS.md` says what each found. This model's additions were written by the agent that reran them, so they have had no independent plant round.

## What it leaves out

What `../conversion` leaves out: a converter's own proof, and a rule of the new version false for a record, which are admission's; parents and entity groups changing, and new unique keys; the background pass as its own step (`Convert` stands for it and for the conversion before a move); a calling module's run crossing a deploy, which `module-run` touches; faults. An intent's action, which no version names, so CV-1's property reads the timer's only. A held outcome handed to the served version's handler after release (CV-5's last note), which no step does. The version table is one table, so "any version" is not what this searched.

## How the code is tied

Not tied. The conversion move and the background pass are on `main` (`temper_step::one_move`'s `converted`, `temper_host::pointers`), Quarantine isn't (`docs/NOT-WIRED.md`, unit `quarantine`), and a new version over a deployed one is refused at its route (`new_version_not_checked_yet`). `RESULTS.md` says what CV-4 found in the code.

## Runs

On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=stranding
cargo run --release --offline --locked -- races
python3 -I plants.py
```
