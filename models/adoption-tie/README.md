# What ties the adoption model to the code's pointers turn

`src/main.rs` compiles `kernel/stateright/adoption-held`'s own `model.rs` and `props.rs` with `temper-host`, `temper-kernel`
and `temperd-execution`, and drives production's `temper_host::pointers::PointerTurns` exactly as `keep_the_pointers` does
(crates/temper-serve/src/bin/temper-serve.rs:806-848): a turn begins on the rows of a real
`temperd_execution::actor::NodeBoard`, its work is taken one item at a time, puts and removes go to that board, and each ask
for the pointer is answered and handed back with `heard`. No node is in memory. What a turn reads of the node (`NodeFacts`)
is the model's state: what is open, which actors this life holds, and which an owner record names, with a listing that fails
naming none (as `temperd_execution::facts::stored_under` does). Between a turn's read and its work, the
model's other steps write the board as the control actor's handler does: Wants naming the head while the pointer row is
behind it, and Counts while the barrier row is behind the deploy asked about. Those two tells are written here as
`run_control` and `answer_of` write them (control.rs:2487, :2247-2258); the control actor itself is not run. An ask that
ends `NoReply` hands back nothing or a reply of another kind (`ControlReply::Waiting`), in turn.

After every step the two must agree on the board's four rows (pointer, barrier, wants, counts), on whether the turn still
has work, and on what the code's `Pointers` keeps for the app, read off its `Debug`: adopted, wants, passed and the drain.

## The older life is not this tie's

Since t-v2-evolve-never-scans-actors (Option B) the code looks at no actor of an older life: each life waits once, on its
clock, until no write an older life signed can still land (`Pointers::older_life_ends_ms`). `kernel/stateright/board-fence-held`
states that wait and `models/board-row-tie` walks the code against it. This model's older life is the look the code had
before: a listing, a load of each actor still `Older`, and a settle once none is. None of that is in the code now. So:

- the model is walked with `the_answer_waits_for_the_older_life` taken out, and each life of the code (the walk's first, and
  each after a `Restart`) begins with its driver's first turn on an empty board and a whole wait before the walk's next step,
  so the code's wait has always ended;
- the model's look is its own: its `Load` work items, and a load the runtime turns away, are model steps the code is asked
  nothing of, and whether the turn still has work counts the model's other items only; what the model's look settles is not
  compared;
- the rules about the look are not walked: `the_older_life_is_looked_at_again_each_turn`, `a_failed_listing_settles_nothing`
  and `a_look_loads_what_is_still_named` have no subject in the code (no look, no listing, no load for an older life), and
  `the_answer_waits_for_the_older_life` is board-row-tie's, against the fence model. `walks.txt` names the three whose
  subject is still the code's: `a_turn_takes_off_only_the_rows_it_read` (`told_key`), `a_node_behind_takes_its_turn_on_an_empty_board`
  (`PointerTurns::begin`) and `the_answer_waits_for_the_drain` (`give_the_answer`). The first two are not in
  `board-fence-held`, which has no driver of `PointerTurns`, so the tie stays on this model for them; the drain is in both,
  and here it is walked through `PointerTurns` on a real `NodeBoard`.

## What it runs

- `walk.sh walk [rule ...]`: 400 seeded walks at each of five sizes, 80 steps each, of the held model, which must agree with
  the code on every step; then with each rule named taken out, which must find the two apart. checks/79 runs it from its
  row in checks/models-of-the-rest/walks.txt. On every turn it also holds the code to reading nothing of the bucket before its
  work, since its ask and its swap wait on each read (on a production node a turn's owner reads, one for each of 24,000 actors, held the
  row 6 minutes behind a deploy). It was at most `OLDER_LIFE_READS_PER_TURN` while the code looked; with no look it is none.
- `walk.sh pass-listing`, which `walk` runs too: a conversion pass for an adopted deploy whose listing never comes back
  whole lists once over a `POINTER_ASK_AGAIN` of 50 ms turns, not on each turn (each listing pages the store, and the
  turn's asks wait on it).
- `walk.sh two-apps`, which `walk` runs too: two apps on one node, X's control actor failing every pointer ask and Y
  adopted with its answer asked, the node's wait for an older life over. Y's answer must come within ten
  `POINTER_ASK_AGAIN`s, though X stays behind: an app backing off after a failed ask holds no other app's answer. The model
  holds one app, so this is the tie's alone.

`long-look` (each turn's reads for the older life within `OLDER_LIFE_READS_PER_TURN`, every actor still loaded) and `stalls`
(the model's counterexamples at main 2a48059b22 replayed through the code) went with the look: the limit is gone from
`temper-ir`, the code loads nothing for an older life, and the stalls they replayed were the look's. `RESULTS.md` keeps what
they found.

## What it doesn't reach

- The control actor: its replies and tells are written here from the model's journal head, not run through
  `run_control`. `models/board-row-tie` runs them.
- The runtime under the board: a handler's write lands on the board when the model says, and the walk chooses where among
  the turn's work it lands. How wide that window is on a real node is not measured here.
- Status waits, the background pass, faults of the store other than a failed listing, more than one app or node.
- The older life: see above. board-row-tie walks it.
