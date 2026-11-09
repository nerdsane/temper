# The effect-slots model

Whose turn an outside effect waits for, across one actor's records: S-WORK-07's "at most one effect per record is in flight ... a second effect waiting as a durable intent in log order", and its default that a child record "has its own slot". `calls` has one record, so it can't tell a record from an actor. It is checked to a stated size and proves nothing for any size.

`docs/NOT-WIRED.md` asks for this: "One effect in flight per actor, not per record ... `EffectsSoFar` keeps one in flight per log ... No scenario has two records of one actor ask a call, and the calls model has not grown to it (C-11)", with the unit waiting on "the model and a scenario" to say how.

## What it is

An actor holding a parent and a child. The parent's two effects and the child's one are asked in any order by commits, and each attempt begins, may hang as long as it likes, and ends. A crash leaves a start with no end, which a later holder journals unknown.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `one_in_flight_per_record` | S-WORK-07 | `at_most_one_effect_is_in_flight_per_record` |
| `each_record_has_its_own_slot` | S-WORK-07's default | `a_stuck_call_delays_only_its_own_record` |
| `a_records_effects_go_in_log_order` | S-WORK-07 | `a_records_effects_start_in_log_order` |
| `a_start_with_no_end_ends_unknown` | S-WORK-07 | `at_rest_every_effect_has_ended` |

The rules are the author's own. No plant agent has tried this model.

## What it answers

- **Without `each_record_has_its_own_slot` is what `main` does**: `EffectsSoFar::first` is one queue for the log, so a child waits behind its parent's stuck call, and `a_stuck_call_delays_only_its_own_record` fails. S-WORK-07's default says a port can rely on a child's slot, and on `main` it can't. Its fix is a queue per record.
- **`calls`' X-3 and its finding F3**, that a later effect can start before an earlier one ends, hold here for the rule SPEC states. `EffectsSoFar` is a queue, so the code keeps it, and only the protocol's 4.6 has G-ONE alone. So the choice `models-on-host-every-rule/results.txt` leaves to Sesh has, on the evidence here, SPEC and the code on one side and the protocol's text on the other.

## What it leaves out

What a call does on the wire, its key, its query and its retries, which `calls` holds. Taking turns across destinations on one node, which needs a fairness this model has no way to state, and which `NOT-WIRED` says isn't built. A calling module's run, which counts as one effect.

## How the code is tied

`crates/temper-kernel/src/effects.rs` holds `EffectsSoFar`. No check walks this model against it, and no scenario on `main` has two records of one actor ask a call.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=crash
cargo run --release --offline --locked -- races
```
