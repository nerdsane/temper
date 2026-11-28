# What ties the adoption model to the code's pointers turn

`src/main.rs` compiles `kernel/stateright/adoption-held`'s own `model.rs` and `props.rs` with `temper-host`, `temper-kernel`
and `temperd-execution`, and drives production's `temper_host::pointers::PointerTurns` exactly as `keep_the_pointers` does
(crates/temper-serve/src/bin/temper-serve.rs:806-848): a turn begins on the rows of a real
`temperd_execution::actor::NodeBoard`, its work is taken one item at a time, puts and removes go to that board, and each ask
for the pointer is answered and handed back with `heard`. No node is in memory. What a turn reads of the node (`NodeFacts`)
is the model's state: what is open, which actors this life holds, which an owner record names, and how each stands, with a
listing that fails naming none (as `temperd_execution::facts::stored_under` does). Between a turn's read and its work, the
model's other steps write the board as the control actor's handler does: Wants naming the head while the pointer row is
behind it, and Counts while the barrier row is behind the deploy asked about. Those two tells are written here as
`run_control` and `answer_of` write them (control.rs:2487, :2247-2258); the control actor itself is not run. An ask that
ends `NoReply` hands back nothing or a reply of another kind (`ControlReply::Waiting`), in turn.

After every step the two must agree on the board's four rows (pointer, barrier, wants, counts), on whether the turn still
has work, and on what the code's `Pointers` keeps for the app, read off its `Debug`: adopted, wants, passed, the drain and the
older life.

- `walk.sh walk [rule ...]`: 400 seeded walks at each of five sizes, 80 steps each, of the model with its three fixes out,
  which must agree with the code on every step; then the walks with each fix put back alone, which must find the two apart
  (the code lacks it); then with each rule named taken out as well, which must find them apart (the code holds it).
- `walk.sh stalls`: each liveness and answer property's shortest counterexample in the model at main, at `default`,
  `restart` and `two-deploys`, replayed step by step through the code, which must agree at each step; then the code alone
  takes 200 more turns, a retry's wait apart, every work item done and every ask answered, and the tie prints what the code
  owes at the end. Exit 1 if any is red in the code.

## What it doesn't reach

- The control actor: its replies and tells are written here from the model's journal head, not run through
  `run_control`. `models/board-row-tie` runs them.
- The runtime under the board: a handler's write lands on the board when the model says, and the walk chooses where among
  the turn's work it lands. How wide that window is on a real node is not measured here.
- Status waits, the background pass, faults of the store other than a failed listing, more than one app or node.
