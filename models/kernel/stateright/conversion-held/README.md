# The conversion model

How a record, a timer, an intent and an outcome cross a deploy: converters, Quarantine, and the shape of what S-EVOLVE-02 must refuse. That's S-EVOLVE-02, 03, 10 and 15, with S-COMMIT-05. It is checked to a stated size and proves nothing for any size. S-EVOLVE-02's route is admission's proof of each bundle, which no check covers yet, and a model can't stand for that: this holds what that proof has to keep.

`board` and `barrier-on-host` hold when a move runs under a new bundle. Neither has a record's state in it.

## What it is

One record, its timer, an intent to it and an outcome for it. Three versions in a fixed table: the first serves, the second merges one status into another, and the third sends what it can't hold to Quarantine. A proposed version that drops a status and says nothing of it is what `--size=stranding` offers. A conversion is its own journaled step, one version at a time, ahead of the next move on the record. A read sees the record as the converters map it. `props.rs` reads the record and the log.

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

The rules are the author's own. No plant agent has tried this model.

## What it leaves out

A converter's own proof, and a rule of the new version false for a record, which are admission's. Parents and entity groups changing, and new unique keys (S-EVOLVE-02's refusals). The background pass as its own step: `Convert` stands for it and for the conversion before a move. A calling module's run crossing a deploy, which `module-run` touches. Faults: each step is one commit. The version table is one table, so "any version" is not what this searched.

## How the code is tied

`Conversion` moves and the background pass are on `work/deploy-board`, in `temper_host::pointers` and `MoveMachine`, and Quarantine isn't on `main` (`docs/NOT-WIRED.md`, unit `quarantine`). No check walks this model against either.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=stranding
cargo run --release --offline --locked -- races
```
