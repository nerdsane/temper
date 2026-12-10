# Plant round 3 on entity-groups-held

10 November 2026. Plants by an agent that wrote none of this model, chosen from S-COMMIT-04 and S-LOG-01 and written (`f24140259`) before this model's `plants.py` was read. Each is an exact edit of this folder on a scratch copy, run by `../plant-round-3/plants.py` with `plants-round-3.py`, one thread per search, under an 8G address-space cap, on workspace-temper-v2-2 through `run/ws-run` (a run slot each time): the plants at `f24140259`, the `fix-` runs at `03e14e798`, both with this model's source as on `main` at `b417d8485`. Every search ran to its end, at each size the README lists: `default` (4 turns, 2 values), `small` (3 turns, 1 value, no third root) and `long` (5 turns). A length is the small crate's shortest-run search (`--stop`) at that size. "Holds" is a finished search at that size, not a proof.

## Sanity

With no plant, every property holds at each size: 397 states at `default`, 44 at `small`, 1,512 at `long`, as `RESULTS.md` says. Every witness is reached at `default` and at `long`; at `small`, `a_conflict_is_named` is not (one value and no third root, as `RESULTS.md` says). So no property holds for want of a run.

## The plants

| Plant | What it does (SPEC) | default | small | long |
|---|---|---|---|---|
| `a-create-onto-an-existing-root-opens-it-afresh` | a create onto an existing root starts it again from blank, its moves lost (S-COMMIT-04: a create onto an existing id is refused as a typed conflict and leaves every record untouched; L2-066) | **NOT CAUGHT**, 494 states | **NOT CAUGHT** | **NOT CAUGHT** |
| `a-spawn-onto-an-existing-child-makes-it-again` | a spawn onto an existing child's id claims its value and replaces the child, so the old value stays claimed by no record (S-COMMIT-04; L2-113) | `a_conflict_names_who_holds_the_value` (4) | not caught: with one value the claim refuses first, so the plant can't act | the same (4) |
| `a-spawn-by-a-parent-nobody-made` | a root nobody opened runs its spawn and makes a child in the actor its id names (S-COMMIT-04: any action on an absent id is refused as not found) | **NOT CAUGHT**, 2,305 states | **NOT CAUGHT** | **NOT CAUGHT**, 9,600 |
| `a-refused-request-moves-the-groups-root` | a request on an absent child is refused as not found, and its group's root takes the move (S-COMMIT-04; S-COMMIT-02: a refusal writes nothing) | **NOT CAUGHT**, 499 states | **NOT CAUGHT** | **NOT CAUGHT** |
| `a-move-lands-on-the-first-record-of-its-actor` | a group's actor applies every move to its first record, its root, whichever record the move names | **NOT CAUGHT** by a property; the witness `a_child_moves` goes unreached | the same | the same |
| `a-claim-released-once-its-move-commits` | the registry forgets a value once the move that claimed it commits (S-COMMIT-04: a value stays held until a move gives it up) | `a_value_is_held_by_one_record` (4), `a_move_giving_a_held_value_leaves_every_record_untouched` (4) | not caught: three turns can't open two roots and spawn twice | the same two (4, 4) |
| `a-send-to-a-root-skips-its-digest` | a send spells a root's actor name itself, without the actor name encoder's digest for an id with a dot (S-WORK-05, S-IR-05) | `a_message_lands_where_its_record_is` (3) | the same (3) | the same (3) |
| `a-claim-its-own-actor-holds-is-granted-again` | a value its own group's actor claimed is taken as this move's claim, so two children of one group can give one value (S-COMMIT-04: a grant for one slot is never taken for a move on another) | **NOT CAUGHT**, 397 states | **NOT CAUGHT** | **NOT CAUGHT** |
| `size-two-parts-with-the-own-claim-plant` | the plant before, with a third part `y`, so a parent can make two children | `a_value_is_held_by_one_record` (3), `a_move_giving_a_held_value_leaves_every_record_untouched` (3) | | |
| `size-two-parts` (no defect) | that size alone | holds, 895 states | holds, 62 | |
| `a-get-or-create-on-a-group` | a request on an absent child of a live group makes the child (S-COMMIT-04's planted defect, L2-066, on a group) | `a_record_exists_only_by_its_initial_action` (2) | the same (2) | the same (2) |
| `a-message-to-an-absent-id-makes-it` | a message landing on an id nobody made makes the record (S-COMMIT-04's planted defect, by the message path) | **NOT CAUGHT**: no step sends to such an id | **NOT CAUGHT** | **NOT CAUGHT** |
| `a-message-to-an-absent-id-makes-it-with-the-send` | the plant before, with a record's move able to send to any id the size has words for | `a_record_exists_only_by_its_initial_action` (2) | the same (2) | the same (2) |
| `fix-a-message-to-an-absent-id-is-refused` (no defect) | that send, with its landing on an absent id refused as not found | holds, 8,788 states | holds, 315 | holds, 70,940 |

The shortest runs:

- `a-spawn-onto-an-existing-child-makes-it-again`: Open("a"), Spawn a.x 0, Spawn a.x 1, Spawn a.x 0. The third spawn replaces `a.x` with value 1, the registry still holds 0 for `Parent-a`, and the fourth hears a conflict that names no record. It is caught only by that side effect, a step after the defect.
- `a-claim-released-once-its-move-commits`: Open("a"), Spawn a.x 0, Open("a.b"), Spawn a.b.x 0.
- `a-send-to-a-root-skips-its-digest`: Open("a.b"), Send((Parent, "a.b")), Land(0).
- `size-two-parts-with-the-own-claim-plant`: Open("a"), Spawn a.x 0, Spawn a.y 0.
- `a-get-or-create-on-a-group`: Open("a"), Request((Child, "a.x")).
- `a-message-to-an-absent-id-makes-it-with-the-send`: Send((Parent, "a")), Land(0).

## The author's plants, read after these were written

`a-conflict-names-the-first-record-of-the-claiming-actor` was the same edit as the author's `conflict-names-the-groups-root`. It ran, caught by `a_conflict_names_who_holds_the_value` (4), the author's result, and it's not counted here. `a-get-or-create-on-a-group` is narrower than the author's `get-or-create-on-a-request`: only a child, and only in a live group's actor. The author's plant catches in 1 step; this one in 2, by the same property. No other plant of this round is one of the author's.

## What wasn't caught, and why

Six plants change what a run does and aren't caught at any size the README lists. Five are findings: the model is missing a property or a step. The sixth, `a-spawn-onto-an-existing-child-makes-it-again` at `small`, can't act at that size. None is behaviour SPEC allows.

- **EG3-1. Nothing reads that a child's parent existed.** `a_record_exists_only_by_its_initial_action` reads that each child is in `made`, so a spawn counts as the child's initial action whether or not its parent exists. A spawn is the parent's move, and S-COMMIT-04 refuses "any other action on an absent id" as not found. `a-spawn-by-a-parent-nobody-made` makes `a.x` in `Parent-a` with no `a`, and every property holds.
- **EG3-2. Nothing reads that a move changes only the record it names.** The properties read where each record lives, never which record a move changed. So a refused request that still moves the group's root passes (`a-refused-request-moves-the-groups-root`; S-COMMIT-02: a refusal "writes nothing of its own"; S-COMMIT-04: refused as not found). So does a group's actor that applies every move to its root (`a-move-lands-on-the-first-record-of-its-actor`). That one shows only as the witness `a_child_moves` going unreached, which no property fails on.
- **EG3-3. A create or spawn onto an existing id isn't a step.** `Open` and `Spawn` return no next state when the id is held. So S-COMMIT-04's "a move that would give a record an id ... that another record already holds (a create or spawn onto an existing id included) is refused as a typed conflict ... and leaves every record untouched" is never read. E-2's property reads only a spawn whose value is held. A create that restarts its root passes (`a-create-onto-an-existing-root-opens-it-afresh`).
- **EG3-4. No size lets a group make two children.** The parts are `x` and `b.x`, and `b.x` makes no child, so each parent has at most one. A unique value given twice inside one group can't happen. `a-claim-its-own-actor-holds-is-granted-again` (a claim its own actor holds taken again, as a claim id without its slot would) holds at every size, and is caught in 3 steps once a third part is in the size. That size holds alone (895 states at `default`).
- **EG3-5. No message goes to an id nobody made.** The README leaves this out, and `RESULTS.md` lists it as not run. So S-COMMIT-04's planted defect can't act by the message path ("the simulator sends a non-initial action to an absent id"). With the send in, the plant is caught in 2 steps, and the send with its not-found landing holds at all three sizes.

What the findings ask for, run here as `fix-` plants. These are additions to show what the model would read, not edits made to it:

| Run | default | small | long |
|---|---|---|---|
| `fix-readings`: three properties, `a_child_is_made_only_by_a_parent_that_exists` (EG3-1), `a_move_changes_only_the_record_it_names` (EG3-2, by a ghost that compares each record but the named one across a request or a landing) and `a_create_onto_a_held_id_leaves_every_record_untouched` (EG3-3, by a ghost); and a create or spawn onto a held id as a step refused with nothing written | holds, 494 states | holds, 55 | holds, 1,892 |
| with `a-spawn-by-a-parent-nobody-made` | `a_child_is_made_only_by_a_parent_that_exists` (1): Spawn a.x 0 | the same (1) | the same (1) |
| with `a-refused-request-moves-the-groups-root` | `a_move_changes_only_the_record_it_names` (2): Open("a"), Request((Child, "a.x")) | the same (2) | the same (2) |
| with `a-move-lands-on-the-first-record-of-its-actor` | `a_move_changes_only_the_record_it_names` (2), the same run | the same (2) | the same (2) |
| with `a-create-onto-an-existing-root-opens-it-afresh` | `a_create_onto_a_held_id_leaves_every_record_untouched` (3): Open("a"), Request((Parent, "a")), Open("a") | the same (3) | the same (3) |
| with `a-spawn-onto-an-existing-child-makes-it-again` | `a_create_onto_a_held_id_leaves_every_record_untouched` (3): Open("a"), Spawn a.x 0, Spawn a.x 1; and `a_conflict_names_who_holds_the_value` (4) | not caught: it can't act at one value | the same (3, 4) |

## For RESULTS.md (held for Sesh)

The text below is for this model's `RESULTS.md`, as a new section. Adding it modifies a file that's on `main`, so it waits on branch `work/plant-round-3-held` with a row in `run/held-for-sesh.md` (LANDING.md rule 7).

> ## Plant round 3 (10 November)
>
> An independent round (`RESULTS-round-3.md`, `plants-round-3.py`) ran 12 plants of its own (and one the author had) at `default`, `small` and `long` on workspace-temper-v2-2. It found five things this model doesn't read. Each comes with a reading that holds with no plant at all three sizes (494, 55 and 1,892 states, the three together) and catches its plant:
>
> - EG3-1: a spawn by a parent nobody opened passes. Reading: `a_child_is_made_only_by_a_parent_that_exists` (1 step).
> - EG3-2: a refused request that moves another record, or a move applied to the group's root and not the record it names, passes. Reading: `a_move_changes_only_the_record_it_names` (2 steps each).
> - EG3-3: a create or spawn onto a held id is no step, so "refused as a typed conflict ... and leaves every record untouched" for an id is never read, and a create that restarts its root passes. Step: the create or spawn offered and refused. Reading: `a_create_onto_a_held_id_leaves_every_record_untouched` (3 steps).
> - EG3-4: no size gives a group two children, so one value given twice inside a group can't happen. A size with a third part holds alone (895 states) and catches it in 3 steps.
> - EG3-5: no message goes to an id nobody made, so S-COMMIT-04's planted defect by the message path can't act. Step: the send, and its landing refused as not found (8,788, 315 and 70,940 states). With it, a landing that makes the record is caught in 2 steps.
