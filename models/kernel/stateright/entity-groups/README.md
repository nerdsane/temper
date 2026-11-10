# The entity-groups model

S-COMMIT-04's default and S-LOG-01: a child's id says which group's actor holds it, and the step, the door and a send have to read that id as one. `docs/MODELS.md` said spawned children in an entity group were in no model. It is checked to a stated size and proves nothing for any size.

## What it is

A parent set and a child set. Callers name roots, a dot in one included, and a parent's move makes a child in its own log under an id the step writes. A request reaches a record by what the door reads from the id alone, and a message by what a send reads from it, each landing in the log it reached. So a wrong reading shows as a record no request can reach, a record in two logs, two roots in one log, or a message refused beside a record that exists. A child gives a value of a unique key, and a second move under that value hears who holds it. `props.rs` reads the logs, and reads no rule.

## Promises and what fails without each rule

| Rule | Promise it keeps |
|---|---|
| `a_childs_id_is_written_as_the_door_reads_it` | `what_the_step_made_is_reached_by_its_id`. Without it the step writes what `main` wrote before this: `<length>:<parent><own>` |
| `the_door_reads_from_the_right` | the same, for a root whose id holds a dot |
| `an_own_part_holds_no_dot` | `no_two_makings_give_one_id` |
| `a_send_goes_to_the_groups_actor` | `a_message_lands_where_its_record_is` |
| `a_name_is_one_to_one` | `an_actor_holds_one_group`. Without it an id that can't stand in an actor's name loses what can't, and `a.b` and `ab` share an actor |
| `a_conflict_asks_the_actor_who_holds_it` | `a_conflict_names_who_holds_the_value`. Without it a conflict reads its holder's id from an actor's name, as `main` did, which names a child to no one |

The rules are the author's own. No plant agent has tried this model.

## What it leaves out

Crashes and lost copies: a message lands once here, and `messages` owns the rest. Who may read what: a caller here may read every record, and `policy-first` and the read door's scenarios own a caller who may not. A chain of parents beyond one: reading from the right is one rule at each level. A claim's own protocol, which `claims` holds. A child of exactly one per parent, which has no mark in the IR yet.

## How the code is tied

`OpaqueId::child` and `parent_of_child` for the id, `root_of`, `actor_at_the_door` and `name_at_the_door` in `crates/temper-kernel/src/claims.rs` for the door, `name_to_send_to` for a send, and `WhoHolds` for a conflict. The scenarios that hold the program to these rules are named in `checks/models-of-the-rest/ties.txt`: `a_child_is_reached_by_its_id`, `any_id_names_one_actor`, `a_message_reaches_a_child_of_another_group` and `a_conflict_names_the_child_that_holds_a_value`. Nothing walks this model against the program.

## Runs

```sh
cargo run --release --offline --locked -- check                # 4 turns, 2 values
cargo run --release --offline --locked -- check --size=small   # 3 turns, 1 value, no third root
cargo run --release --offline --locked -- races
```
