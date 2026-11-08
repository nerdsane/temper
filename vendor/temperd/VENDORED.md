# The pinned runtime

A copy of temperd, private until the swap. How it ships in the public repo is settled before then.

## What it is

One merge, with three parents, of these commits of `upstream/temperd`:

| Branch | Commit |
| --- | --- |
| main | 52b9a62391ead0b9a7161d7f831f99234731ccb5 |
| durable-timers | 641b9410a6ba9d8daa8326a06b801840d9f1dd4e |
| messaging | 25eb7c8b16119c37ae6e90500c51ba2bd01fe91b |

The merge is commit bd9a7342ca81452986ed57b739b7a28f0fef4402 of a scratch clone, never pushed. This
tree starts as that merge's tree, with no `.git`.

## What the merge had to settle

Every line below is in the merge itself, so a patch list starts clean.

- Where both branches added to one list, both stay: the workspace members and `scripts/check.sh`,
  `IoId`, `Step`, the harness's journals, the soak commands, the swarm's kinds, the docs' tables.
- `temperd-timers` joins the crate lists of `scripts/run_tests.py` and `scripts/check_fast.py`.
- `Output::Held` carries an optional message and the entries it retires, so Messaging's harness and
  journal read it that way. Their tuning and bucket reads take the new fields and `Delete`.
- The harness's mailbox check, new with timers, reads through a router's names for messages.
- A wake loops back to its own node on a node with Messaging too, as the timers branch left it.
- `NEVER_TAKEN` is an exact list. The timer storm's gains the seven give-up probes, since only
  Messaging gives up a record. The messaging storm's loses "give-up asked of a node not live", which
  it now takes.

Its quick tests pass on the merge: `scripts/run_tests.py --lane free`, 479 tests, 0 failed, 1 ignored.

## Patches

Each is one commit on this repo's history, small enough to offer back.

| Commit subject | Files | Why |
| --- | --- | --- |
