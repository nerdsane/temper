# The entity-groups model, held to what the second plant round found

> The first `entity-groups`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `entity-groups` or `../entity-groups`, it means that copy as it stood at main `12d937200`.

S-COMMIT-04's default and S-LOG-01: a child's id says which group's actor holds it, and the step, the actor name encoder and a send have to read that id as one, and a unique value is held by one record. `../entity-groups` is this model as it stood when the second independent plant round (`../plant-round-2/RESULTS.md`, 10 November, on `work/plant-round-2` until it lands) found three things it can't read. C-11's default keeps that model's logic as it is and puts anything new beside it, so this is a copy with those three added. It is checked to a stated size and proves nothing for any size.

## What it is

As in `../entity-groups`: a parent set and a child set. Callers name roots, a dot in one included, and a parent's move makes a child in its own log under an id the step writes. A request reaches a record by what the actor name encoder reads from the id alone, and a message by what a send reads from it, each landing in the log it reached. A child gives a value of a unique key, and a second move under that value hears who holds it. `props.rs` reads the logs, and reads no rule.

## What is new here

| Finding | What the round showed on `../entity-groups` | Here |
|---|---|---|
| E-1 | With the unique value checked only in the claiming group's own actor (SPEC's planted variant), two groups each made a child holding one value, and every property held | `a_value_is_held_by_one_record`, read over every log, never from the registry the steps read |
| E-2 | With the child committed before its claim was answered, a conflict left the child made, and at the default size nothing failed | `a_move_giving_a_held_value_leaves_every_record_untouched`: a spawn that meets a value some record already holds changes no log. Which record holds a value is read from the logs |
| E-3 | SPEC's get-or-create defect (L2-066) could not act, since a request named only records that exist | A caller may also name any id the size has words for, a root or a root's child by a part, that nobody made. It is refused as not found. `a_record_exists_only_by_its_initial_action` reads that each record a log holds was opened by a caller's first move or made by its parent's spawn. A ghost keeps which roots were opened |

A request on an id nobody made is "missed" only if the record exists somewhere: `a_message_lands_where_its_record_is` is unchanged for every record that exists. Nothing else changed from `../entity-groups`.

## From the third plant round

The third independent round (`RESULTS-round-3.md`) found five things this model didn't read (EG3-1 to EG3-5). Each is read now, and the model holds more steps and a wider size for it:

| Finding | Here |
|---|---|
| EG3-1. A spawn by a parent nobody opened passed | `a_child_is_made_only_by_a_parent_that_exists`: each child was made by a parent a caller had opened |
| EG3-2. A refused request that moved another record, or a group's actor applying each move to its root, passed | `a_move_changes_only_the_record_it_names`, off a ghost comparing every record but the named one across a request or a landing (S-COMMIT-02: a refusal writes nothing) |
| EG3-3. A create or spawn onto a held id was no step at all, so "refused as a typed conflict ... and leaves every record untouched" was never read | Both are steps now, refused with nothing written; `a_create_onto_a_held_id_leaves_every_record_untouched` reads it, witness `a_create_onto_a_held_id_is_refused` |
| EG3-4. No size let a group make two children | The parts are `x`, `y` and `b.x`, so a parent makes two; witness `a_parent_has_two_children` |
| EG3-5. No message went to an id nobody made, so S-COMMIT-04's planted defect couldn't act by the message path | A record's move may send to any id the size has words for; the landing on an id nobody made is refused as not found, witness `a_message_to_an_id_nobody_made_is_refused` |

And one step from the code. The IR's spawn takes any id expression, and the step writes what it is given, so a parent can spawn a child under another root's id, or under a root nobody made, and the child goes into the spawner's actor, where no request naming it reaches it, beside any record that already holds that id. This model's `Spawn` wrote the child's id itself and couldn't show that. `SpawnAs` is that step, and the rule `a_spawn_makes_only_its_own_child` refuses it (S-COMMIT-04: a record is "committed in the actor its id names"); without the rule, `what_the_step_made_is_reached_by_its_id` fails. With the rule in, `SpawnAs` adds no state. The code at f793732b2 has no such rule (`check_spawn` in `crates/temper-check/src/loader_checks.rs` checks only the group, `Effect::Spawn` in `crates/temper-step/src/interpret.rs` only the spawner's own table): DST-FINDINGS 155, red on `work/models-round4-red155`.

The wider steps and size make the counts larger (`RESULTS.md`). A round-3 plant still holds only where it can't act: `a-spawn-onto-an-existing-child-makes-it-again` at `small`, whose one value is refused first.


## Plant round 4

A fourth independent round wrote seven plants from this model's property list and SPEC rows alone (`RESULTS-round-4.md`). The one this model can express, an own part holding a dot, is caught. The other six need what it leaves out: the make message and make if missing (decision 164 (s)), which no model holds yet, two types under one id, who may read a conflict's holder, a create with no id, and the claim protocol, which is `claims`'.

## Promises and what fails without each rule

| Rule | Promise it keeps |
|---|---|
| `a_childs_id_matches_its_actor_name` | `what_the_step_made_is_reached_by_its_id` |
| `actor_name_parsing_starts_from_the_right` | the same, for a root whose id holds a dot |
| `an_own_part_holds_no_dot` | `no_two_makings_give_one_id` |
| `a_spawn_makes_only_its_own_child` (models-round4) | `what_the_step_made_is_reached_by_its_id`, for a spawn whose id names another root's child |
| `a_send_goes_to_the_groups_actor` | `a_message_lands_where_its_record_is` |
| `a_name_is_one_to_one` | `an_actor_holds_one_group` |
| `a_conflict_asks_the_actor_who_holds_it` | `a_conflict_names_who_holds_the_value` |

The rules are `../entity-groups`'s, as they were. E-1 to E-3 are properties, not rules: the model already keeps them, and what was missing is a property that would see them go. `plants.py` holds the round's plants for `../entity-groups`, each moved onto this model's text where it moved. RESULTS.md says what each came to.

## What it leaves out

As in `../entity-groups`: crashes and lost copies, which `messages` owns; who may read what; a chain of parents beyond one; a claim's own protocol, which `claims` holds; a child of exactly one per parent. A message to an id nobody made is not sent here, only a caller's request. An action declared opening (S-COMMIT-04's default) is not modelled: every request here is a move on a record that must exist.

## How the code is tied

As for `../entity-groups`: `OpaqueId::child` and `parent_of_child` for the id, `root_of`, `actor_name_of` and `actor_name` in `crates/temper-kernel/src/claims.rs` for the actor name encoder, `name_to_send_to` for a send, and `WhoHolds` for a conflict, with the scenarios `checks/models-of-the-rest/ties.txt` names for `entity-groups`. None is named for this model, and nothing walks it against the program. E-3's defect is DST's by its route: S-COMMIT-04's planted defect has the simulator send a non-initial action to an absent id.

## Runs

On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check                # 4 turns, 2 values
cargo run --release --offline --locked -- check --size=small   # 3 turns, 1 value, no third root
cargo run --release --offline --locked -- check --size=long    # 5 turns
cargo run --release --offline --locked -- races
python3 -I plants.py                                           # the round's plants, each on a scratch copy
```
