# The board model with Option B's settle

`../board-held` with one change, the older life's settle (task t-v2-evolve-never-scans-actors; decision in the Forum,
a Forum post). Everything else, steps, rules and properties, is board-held's, so its README holds here but for what
this one says.

## Why

board-held's node answers a deploy only once each actor an older life of the process still names has been claimed and its
first snapshot stored (`OlderLifeSettles`, `the_answer_waits_for_the_older_life`). That keeps the strict rule,
`no_move_lands_under_old_rules_after_the_answer`, but it is a listing and a load of every such actor before the first
answer: 67 minutes for 29,055 actors on a production node. Option B keeps the rule with one time fence per node life and no actor read.

## What changed

- **Time.** A clock `now` in whole ticks, moved by `Tick`. Every write on the wire carries the tick it was signed at. The
  storage provider lands it only up to `WINDOW + FLIGHT` ticks after that (the signed request's validity window, plus the
  time an accepted request may take to land), and never later: `Tick` drops what can no longer land
  (`the_provider_refuses_an_expired_signature`). A write of this life's own still on its way when its window ends is signed
  again, as a retry is, and that is a new signing.
- **The fence.** Each life keeps `fence_until`. A process that dies (`Restart`) leaves its last signing plus
  `WINDOW + FLIGHT` plus one, or the fence it was itself left if that is later (`an_unclean_end_sets_the_fence`,
  `the_fence_covers_the_whole_window`). A clean end (`CleanStop`, taken only with nothing of its own on the wire) leaves no
  fence of its own, but carries any older fence it had not waited out (`a_clean_end_keeps_an_older_fence`).
- **The settle.** `OlderLifeSettles` claims and loads nothing, and waits to be asked by no app: the life settles once
  `now >= fence_until`. `the_answer_waits_for_the_older_life` now means that wait.
- **For comparison.** `CLAIMS=1` (sizes `restart-claims`, `zombie-claims`) puts board-held's claims back as the settle, on
  the same clock.
- **The assumption.** `ZOMBIE=1` (sizes `zombie`, `zombie-claims`): the process of the life before this one still runs after
  the node began again, and signs one more put of a move it decided under its row (`ZombieSigns`).

New witnesses: `an_older_lifes_write_lands_in_a_later_life` (it lands before the answer, by the clock alone),
`the_fence_holds_an_answer_back`, and `a_life_after_a_clean_end_answers_at_once`.

## What it shows

See `RESULTS.md`. In short: with the fence, the strict rule holds at every size here without a claim of any actor; each of
the fence's rules taken out breaks it; and with a dead life's process still signing, the fence breaks it while board-held's
claims keep it.

## The assumption Option B rests on

The fence bounds what a process that has *stopped signing* can still land. A process that still runs and can still sign,
a stalled or partitioned one that the node took for dead, is fenced only by claims: board-held's claim puts a later life's
snapshot in front of its writes (section 0's restore cut), whatever the time. The `zombie` size states this; it does not
make it hold. Option B needs the code to make sure an older process cannot sign once a new life begins (one process per
node, and a dead one really dead), or to keep claims for that case.

What the model leaves to the code:

- **Counted from the last signing.** The model's new life knows the dead life's last signing exactly. The code can't read a
  dead process, so it counts from something no earlier: a durable record of the last signing, or its own start. Any later
  count is only a longer wait.
- **Every signing counts.** A retry is a new signing, and so is a control actor's write.
- **A clean end carries an older fence.** A life that ends clean before its own fence has passed must hand that fence on.
- **The bound is the provider's.** `WINDOW + FLIGHT` must be what the provider enforces on a signed put, end to end, not
  just at the request's start.

## Runs

```sh
cargo run --release --offline --locked -- check --size=restart
cargo run --release --offline --locked -- check --size=two-restarts
cargo run --release --offline --locked -- check --size=zombie           # expected to FAIL: the assumption
cargo run --release --offline --locked -- check --size=zombie-claims    # board-held's claims, same zombie: holds
cargo run --release --offline --locked -- races
```

On a workspace, never the laptop.
