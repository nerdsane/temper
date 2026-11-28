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

Since adopt-fix the code holds the model's six fixes, so the tie walks the held model:

- `walk.sh walk [rule ...]`: 400 seeded walks at each of five sizes, 80 steps each, of the held model, which must agree with
  the code on every step; then with each rule named taken out, which must find the two apart. checks/79 runs it from its
  row in checks/models-of-the-rest/walks.txt. On every step it also holds the code to what the model counts no cost for: a
  turn that hands out the pointer ask or moves the pointer row made no store read for the older life first (on a production node a
  turn's owner reads, one for each of 24,000 actors, held the row 6 minutes behind a deploy).
- `walk.sh long-look`, which `walk` runs first: an older life naming three times the actors a turn may read, the answer
  asked, and a deploy told while the first look reads. Every turn's store reads for the older life must stay within
  `OLDER_LIFE_READS_PER_TURN` (every app's swap waits on them), the deploy's ask must come on the next turn, and the looks
  must still load every actor. The model counts no reads, so this holds the code to what a production node showed: 24,000 actors
  read in one go held the row 6 minutes behind a deploy.
  It counts the facts' calls, not store requests: the tie's facts are the model's state, not `FactsOf` over a store, so
  an actor's standing is one read here and 2 requests in production, which the limit's reason counts.
- `walk.sh pass-listing`, which `walk` runs too: a conversion pass for an adopted deploy whose listing never comes back
  whole lists once over a `POINTER_ASK_AGAIN` of 50 ms turns, not on each turn (each listing pages the store, and the
  turn's asks wait on it).
- `walk.sh two-apps`, which `walk` runs too: two apps on one node, X's control actor failing every pointer ask and Y
  adopted with its answer asked. Y's answer must come within ten `POINTER_ASK_AGAIN`s, though X stays behind: an app backing
  off after a failed ask holds no other app's look. The model holds one app, so this is the tie's alone.
- `walk.sh stalls`: each liveness and answer property's shortest counterexample in the model at main, and each fix's own,
  replayed step by step through the held model and the code, which must agree at each step the held model can take; then
  the code alone takes 200 more turns, a retry's wait apart, and the tie prints what the code owes at the end. Exit 1 if any
  is red in the code or the two differ.

## What it doesn't reach

- The control actor: its replies and tells are written here from the model's journal head, not run through
  `run_control`. `models/board-row-tie` runs them.
- The runtime under the board: a handler's write lands on the board when the model says, and the walk chooses where among
  the turn's work it lands. How wide that window is on a real node is not measured here.
- Status waits, the background pass, faults of the store other than a failed listing, more than one app or node.
