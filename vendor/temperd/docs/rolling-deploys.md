# Rolling deploys

During a deploy, nodes on two releases share one bucket. This page says what the library does about that, and the one rule it leaves to you.

## The rule

**A deploy that adds a field to anything saved rolls out in two releases. The first reads the field. The second writes it.**

Finish the first release on every node before you start the second.

Saved means two things here:

- **Saved values**, such as what `ctx.kv().put` stores.
- **Timer payloads.** A timer's payload is saved with the actor. A handler that sets a timer again rebuilds its payload from the type it knows, so an old handler drops a field the same way an old save does.

## If you break it

**An old node erases the field, silently.** It loads the value, and `prost` drops every field the release does not know. It saves the value, and the field is gone from the bucket.

- Nothing reports it. No error, no refusal, no metric and no log line. The handler succeeded, and its caller heard a reply.
- `buf breaking` does not catch it, because adding a field is a compatible change.
- It can show up much later, as a wrong balance. By then, nothing says which node did it or when.
- It takes one old node and one actor moving to it. Any restart in a rolling deploy can move an actor, and so can a rollback.
- A rollback can break it too. Going from the second release back to the first is safe, because the first reads the field and keeps it. Going back past the first erases the field on each actor an older node then saves.

This is the risk the project accepted when it chose not to put a version in the ownership record (decision 7, option c). Nothing in the library stops it. `crates/testing/tests/releases.rs` shows it happening, with no refusal anywhere, in `an_old_node_erases_a_field_it_does_not_know_and_nothing_says_so`.

Renaming or reusing a field number is a different mistake, and it is one `buf breaking` does catch.

## What the library does

A lease lists the actor types its node runs, and Messaging checks each message and each wake before any claim or handler. Both checks read only the address and the message's name. A refusal proves no handler ran, so a retry is safe.

| A node has | Is it the owner? | It says | The sender |
| --- | --- | --- | --- |
| No handler for this message | It holds the actor, or the record names it | `WrongRelease` | Waits, if it has a budget, because this node may be the only one allowed to run the actor. A client with none ends at once. |
| No handler for this message | No, and the actor is free | `CannotRun` | Goes to another node. |
| No such actor type | The record names it | `CannotRun`, after giving up the record | Goes to another node. |
| No such actor type | No | `CannotRun` | Goes to another node. |

A node with no such actor type never claims the actor, so nothing is restored or uploaded.

A timer's payload is different, since it is not refused. A firing whose payload this release cannot name is set again for 60 s later with its retries unspent, and `UnknownNames::timers` counts it. It runs when a node that knows it holds the actor.

### Choosing a node

The sender keeps nodes whose lease lists the actor type, and skips every node that has refused this send. A lease from a node on an older library lists nothing, and counts as able to run anything.

| What it finds | What happens |
| --- | --- |
| No node can run it | A send with a budget waits and reads the leases again. Any other ends as never-ran, with `CannotRun`, even if nothing refused it. |
| Nodes can run it, and none shows room | The message may wait on one of them. |
| Each capable node has refused for lack of room | One last send that may wait. |

A wake does none of the waiting. It ends, its entry stays, and a later scan sends it again.

### What can still end in never-ran with a capable node running

Each of these is safe to retry, because no handler ran.

- **A new message from a full sender.** Leases do not list message names, so three old nodes can use up the limit of three refusals.
- **An owner that keeps moving.** A `Moved` answer counts toward the limit.
- **Stale copies of the leases.** A copy is at most a second old, and a node that just went back a release can still look able.

And one case where nothing ends: **a timer only a new node can name, on an actor an old node holds.** A wake does not read a payload's name, and nothing stops an old node taking an actor a new node ran. The old node sets the timer again every minute and keeps the actor, so the timer does not run for as long as that node stays up, with a new node running beside it. Its retries stay, and it runs after that node restarts on the new release. A deploy that finishes ends this. A deploy that stops halfway does not.

### A new actor type's timers

A timer of a type only the new release has needs a new node to run on. If the node that scans for due timers is old, the scan's wake goes to a new node from the leases, so it does not have to wait for the scanner to upgrade.

With a new node up when the timer came due, it ran 1 to 60 s after that, in 60 runs on the simulator. With a new node coming up after it was due, it ran 56 to 115 s after the node came up. Both are at default settings, where a scan comes once a minute. With no node that can run it, it waits, and its entry stays.

## A rollback

After a rollback, an actor of a type only the newer release has cannot run anywhere. Its messages end as never-ran. Its timers and wake entries stay, and run when a node that can run it returns. Any node named in its record gives the record up the first time something reaches it.

Actors of a type both releases have keep working. There is no version to stop them, which is what makes the rule above matter.
