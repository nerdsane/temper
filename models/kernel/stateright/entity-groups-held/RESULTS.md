# Results of the entity-groups-held model

> The first `entity-groups`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `entity-groups` or `../entity-groups`, it means that copy as it stood at main `12d937200`.

10 November 2026, one thread for each search, under a 10G address-space cap, by plain ssh since every run slot in the pool was taken. The searches and races ran on workspace temper-v2-10 at `0d1207904`, and the plants on temper-v2-4 at `af2f8242e`, which has the same model source. Every search below ran to its end. "holds" means the search finished with the property holding at that size; nothing here is a proof. `checks/79-models-of-the-rest` pins each word and each state count of the three check rows.

## Searches

| Arguments | States | Depth | Properties | Witnesses not reached |
|---|---:|---:|---|---|
| `--size=default` | 397 | 5 | 9 hold | none |
| `--size=small` | 44 | 4 | 9 hold | `a_conflict_is_named`: one value and no third root, as in `../entity-groups` |
| `--size=long` | 1,512 | 6 | 9 hold | none |
| `--size=default --set TURNS=6 --set VALUES=3` | 9,609 | 7 | 9 hold | none |

`../entity-groups` has 296, 30 and 1,115 states at the first three. The rise is the requests on ids nobody made.

## Each rule taken out

`races`, at `default`: the six rules of `../entity-groups`, unchanged.

| Rule | What fails | Steps | States searched |
|---|---|---:|---:|
| `a_childs_id_matches_its_actor_name` | `what_the_step_made_is_reached_by_its_id` | 2 | 24 |
| `actor_name_parsing_starts_from_the_right` | `what_the_step_made_is_reached_by_its_id` | 2 | 59 |
| `an_own_part_holds_no_dot` | `no_two_makings_give_one_id` | 4 | 895 |
| `a_send_goes_to_the_groups_actor` | `a_message_lands_where_its_record_is` | 3 | 358 |
| `a_name_is_one_to_one` | `an_actor_holds_one_group` | 2 | 73 |
| `a_conflict_asks_the_actor_who_holds_it` | `a_conflict_names_who_holds_the_value` | 4 | 397 |

6 rules taken out, 0 not as required.

## The second plant round's plants

`plants.py`, each plant on a scratch copy of this folder and `../small`, one thread. A full search finds what fails, and each failing property is searched again for its shortest run, which is the length shown. The round's results on `../entity-groups` are in `../plant-round-2/RESULTS.md`.

| Plant | Size | Round, on `../entity-groups` | Here (shortest steps) |
|---|---|---|---|
| `control`, `control-small`, `control-long` | each named | holds | holds: 397, 44 and 1,512 states |
| `control-bounds-lifted` | `default` TURNS 6, VALUES 3 | holds, 7,314 | holds, 9,609 states |
| `spawn-onto-an-existing-id` | `default` | caught (3) | `a_record_is_in_one_log` (3) |
| `unique-value-checked-in-its-own-actor` (E-1) | `default` | **NOT CAUGHT**, a witness unreached | `a_value_is_held_by_one_record` (4), `a_move_giving_a_held_value_leaves_every_record_untouched` (4) |
| `unique-value-checked-in-its-own-actor-under-a-dotted-root` (E-1) | `default` | **NOT CAUGHT** | the same two (4, 4) |
| `child-committed-before-its-claim` (E-2) | `default` | **NOT CAUGHT** | `a_value_is_held_by_one_record` (4), `a_move_giving_a_held_value_leaves_every_record_untouched` (4), `a_record_exists_only_by_its_initial_action` (4) |
| `child-committed-before-its-claim-larger` (E-2) | `default` TURNS 6, VALUES 3 | caught only indirectly (6) | the same three (4, 4, 4), and `a_conflict_names_who_holds_the_value` (6) as in the round |
| `conflict-names-the-groups-root` | `default` | caught (4) | `a_conflict_names_who_holds_the_value` (4) |
| `registry-names-the-childs-own-actor` | `default` | caught (4) | `a_conflict_names_who_holds_the_value` (4) |
| `registry-names-the-actor-by-its-raw-id` | `default` | caught (4) | `a_conflict_names_who_holds_the_value` (4) |
| `actor name encoder-reads-a-roots-id-from-the-right-too` | `default` | caught (2) | `what_the_step_made_is_reached_by_its_id` (2), `an_actor_holds_one_group` (2), `a_message_lands_where_its_record_is` (3) |
| `send-reads-the-id-from-the-left` | `default` | caught (4) | `a_message_lands_where_its_record_is` (4) |
| `own-part-with-a-dot-under-a-plain-root` | `default` | caught (2) | `what_the_step_made_is_reached_by_its_id` (2), `a_record_is_in_one_log` (4), `no_two_makings_give_one_id` (4), `a_message_lands_where_its_record_is` (3) |
| `a-message-is-dropped` | `default` | not caught, explained | not caught, 494 states: as the round explained, the README leaves a message's loss to the `messages` model, and nothing here reads that a message sent lands |
| `get-or-create-on-a-request` (E-3) | `default` | not caught: it can't act | `a_record_exists_only_by_its_initial_action` (1); the witness `a_request_on_an_id_nobody_made_is_refused` goes unreached, as it should |

Each plant the round caught is caught here by the same property in the same number of steps. The three findings' plants are each caught by the property the finding asked for.

The shortest runs:

- **E-1**, `unique-value-checked-in-its-own-actor`: Open("a"), Spawn { parent: "a", part: "x", value: 0 }, Open("a.b"), Spawn { parent: "a.b", part: "x", value: 0 }. The second group's actor finds no claim of its own on value 0 and makes `a.b.x` with it, so `a.x` and `a.b.x` both hold it. The dotted-root form is the same run.
- **E-2**, `child-committed-before-its-claim`: the same four steps. The second spawn writes `a.b.x` and then hears value 0 is held, so the conflict leaves a record made, holding a value `a.x` holds, and with no initial action that committed.
- **E-3**, `get-or-create-on-a-request`: Request((Parent, "a")). A request on a root nobody opened creates it.

## Not run

Any size larger than the lifted bounds above, a chain of parents beyond one, a message to an id nobody made, and anything against code: nothing walks this model against the program.

## Plant round 3 (10 November)

An independent round (`RESULTS-round-3.md`, `plants-round-3.py`) ran 12 plants of its own (and one the author had) at `default`, `small` and `long` on workspace-temper-v2-2. It found five things this model doesn't read. Each comes with a reading that holds with no plant at all three sizes (494, 55 and 1,892 states, the three together) and catches its plant:

- EG3-1: a spawn by a parent nobody opened passes. Reading: `a_child_is_made_only_by_a_parent_that_exists` (1 step).
- EG3-2: a refused request that moves another record, or a move applied to the group's root and not the record it names, passes. Reading: `a_move_changes_only_the_record_it_names` (2 steps each).
- EG3-3: a create or spawn onto a held id is no step, so "refused as a typed conflict ... and leaves every record untouched" for an id is never read, and a create that restarts its root passes. Step: the create or spawn offered and refused. Reading: `a_create_onto_a_held_id_leaves_every_record_untouched` (3 steps).
- EG3-4: no size gives a group two children, so one value given twice inside a group can't happen. A size with a third part holds alone (895 states) and catches it in 3 steps.
- EG3-5: no message goes to an id nobody made, so S-COMMIT-04's planted defect by the message path can't act. Step: the send, and its landing refused as not found (8,788, 315 and 70,940 states). With it, a landing that makes the record is caught in 2 steps.

## Plant round 3's findings, closed (models-round4, 10 November)

EG3-1 to EG3-5 are in the model now, and the step `SpawnAs` with its rule `a_spawn_makes_only_its_own_child` (README, "From the third plant round"). Runs on workspace-temper-v2-10 through `run/ws-run` (a run slot), at `work/models-round4` d6d098e0f:

| Size | States | Before | Properties | Witnesses not reached |
|---|---:|---:|---|---|
| `default` | 29,992 | 397 | 12 hold | none |
| `small` | 812 | 44 | 12 hold | `a_parent_has_two_children` (one value, so a second child's spawn meets a held value) |
| `long` | 333,330 | 1,512 | 12 hold | none |
| `default --set TURNS=6 --set VALUES=3` (the own plants' `control-bounds-lifted`) | 4,001,307 | 9,609 | 12 hold | none |

The counts grow with the new steps (a create or spawn onto a held id, a send to an id nobody made) and the part `y`; `SpawnAs` adds none, since its rule refuses every spawn it would add. At `small`, `a_conflict_is_named` is reached now, which it wasn't before. `races`: 7 races, each as required; without `a_spawn_makes_only_its_own_child`, `Open("a")` and `SpawnAs { parent: "a", id: "a.b.x", value: 0 }` break `what_the_step_made_is_reached_by_its_id` in 2 steps.

Plant round 3's plants, rerun by its own harness (its guards and landing re-anchored onto the text EG3-3 and EG3-5 wrote, the same wrong changes): every finding's plant is caught now, at each size: `a-spawn-by-a-parent-nobody-made` by `a_child_is_made_only_by_a_parent_that_exists` (1); `a-refused-request-moves-the-groups-root` and `a-move-lands-on-the-first-record-of-its-actor` by `a_move_changes_only_the_record_it_names` (2); `a-create-onto-an-existing-root-opens-it-afresh` by `a_create_onto_a_held_id_leaves_every_record_untouched` (3); `a-claim-its-own-actor-holds-is-granted-again` by `a_value_is_held_by_one_record` and `a_move_giving_a_held_value_leaves_every_record_untouched` (3), at `small` too now; `a-message-to-an-absent-id-makes-it` by `a_record_exists_only_by_its_initial_action` (2). `a-spawn-onto-an-existing-child-makes-it-again` is caught at `default` and `long` (`a_create_onto_a_held_id_leaves_every_record_untouched`, 3) and still can't act at `small`. The round's two size plants and its plant with the send no longer apply: the model has what they added. This model's own 17 plants (`plants.py`, `spawn-onto-an-existing-id` and `a-message-is-dropped` re-anchored): each as the table above records, at the new counts, `a-message-is-dropped` still not caught, as explained.
