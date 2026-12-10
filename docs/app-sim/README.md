# temper-sim-app: one simulation request, run apart from serving

A what-if run of one Temper V2 app's moves (S-READ-10, docs/design/sim-anywhere.md): the node's route
`POST /apps/{app}/simulations` reads the bundle, the grants and each actor the run reaches itself, and hands them with
the caller's moves to `temper-sim-app simulate`, which its shell runs as a process of its own, never on a serving thread
(C-15). The program is `crates/temper-simulate`'s `answer`, which the simulator's front runs in process, so DST runs
the same program.

Each move goes through what a node's actor machine runs for it: the kernel's `move_of`, the policy's `asked_first`, the
read authorizer's check of what its guard reads (`guard_may_read`), the one step and `authorize`. What a commit leaves
runs as the node runs it: intents, messages and how they ended, makes, timers on a virtual clock, and module calls by
temper-wasm's own runner on what admission compiled. Nothing leaves: a module's egress call or an outside call hears the
request's stated reply for its destination, in order, or `refused`. A grant, a move to another app, a give-up and a
minted make are named in `pending`, never guessed. The answer holds only what the read authorizer mints for the route's
caller over each run's end.

## Standard input and output

`temper-sim-app simulate < request.json` prints the answer. Both are JSON, in the forms section 8 of the design gives:
the request holds the caller's body (`asked`, section 7), the serving verdict's text and its modules' artefacts, the
caller as the route resolved it, the control actor's grants reply, whether the caller may read the app's grants, the
route's clock and each actor's snapshot (`SnapshotAsk`'s answer, as hex). The answer is `{"needs": [...]}`, the actors a
run reached that the request did not carry, or `{"status": ..., "body": ...}`, which the route answers as it is.

`temper-sim-app run <request.json>` and `replay <request.json> <journal.jsonl>` run on the same world, every actor
starting with no records under the request's grants: a module's egress call to a destination the request names an oracle
is made at the oracle's `url` (by default where the app declares the destination), at most `budget` times, heard as a
node's request handler tells a module, and journaled, and `replay` answers it from the journal and calls nothing
(`checks/44-app-sim-replay`). To a destination that names no signing module the program sends the call itself, as the
module made it. To one that names a signing module the call goes as a node's does: signed at send time by the app's own
signer, at the virtual clock's time, through the node's egress over the bundle's own destinations, whose checks and
reply scrub are the node's: it goes only to the declared endpoint and reaches no private address, so an oracle whose
`url` is elsewhere is refused it, with nothing sent. The program reads no vault and holds no key, so a signed destination
that lists a key is refused `no_key`, with nothing sent. `checks/44-app-sim` holds `run` to a real node.

The request files here (`*.request.json`) are moves `tools/first-run/app-sim.sh` makes on a real node.
